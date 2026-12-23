//! apportd-server: ultra-low-latency dual-monitor deck control daemon.
//!
//! Listens on this computer's Tailscale address (or `APPORTD_BIND`) and loopback, port 7668.
//! - HTTP `GET /apportd.apk` (or `/`) serves the signed Android APK, from an offset with
//!   `Range: bytes=N-`; `GET /apportd.json` gives its versionCode, size and SHA-256 (see `apk`).
//! - Phones stay connected over `lane` (Doomscroller's `lane/`): lines both ways, over TCP and as
//!   datagrams. They start with `S`, answered with the state below.
//! - `L <look>` switches walls on both omace and acephos in <1 frame via link.py (127.0.0.1:7669),
//!   and goes back to every phone.
//! - Clients are told `V <versionCode>` of the APK it serves (from `apportd.version`, written
//!   by phone/build.sh), so the phone can offer the update.
//! - Both computers, through `duo` (see `system`): `W 1`/`W 0` while a system page is open
//!   (`W 2` for every reading), then `D <state json>` every 2 or 3 s; `C WHO WHAT VALUE` changes volume, mute, screen, laptop-screen, brightness, fans or
//!   media at once (answer `R WHO WHAT ok|no`, for the newest value of a control); `X ID` stops a job (`K ID ok|no`); `G ID` asks for the end
//!   of its log (`O {"id","log"}`). `E why` when duo can't answer.
//! - The rules and skills of both computers, through `rules app` (see `rules`): `R HASH` or `R -`
//!   starts it (`D HASH [docs]`, `C [changes]`), `Q ID {request}` asks (`A ID {answer}`;
//!   what decides something counts only from the owner's phone), and `N`
//!   only waits: `N [{"id","version","title"}]` says which changes wait for the owner.

mod apk;
mod rules;
mod system;

use lane::{Conn, Hub};
use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::thread;
use std::time::Duration;

const VALID_LOOKS: &[&str] = &[
    "calm", "eyes", "ribbons", "clockwork", "prism", "mercury", "tectonic", "synapse",
];

struct State {
    look: Mutex<String>,
    clients: Mutex<Vec<Arc<Conn>>>,
    wall_tx: Sender<String>,
    persist_tx: Sender<String>,
    apk: apk::Apk,
    system: Arc<system::System>,
    rules: Arc<rules::Rules>,
}

/// `L <look>` and, when an APK is served, `V <versionCode>`.
fn hello(state: &State) -> Vec<String> {
    let look = format!("L {}", state.look.lock().unwrap());
    std::iter::once(look).chain(state.apk.code().map(|v| format!("V {v}"))).collect()
}

fn home_dir() -> PathBuf {
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/home/acephos".into()))
}

/// Whether this is the program that holds the owner's rules, by whatever name. Their home comes from
/// the system's list of users: a test may say it is elsewhere.
fn real_rules(program: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(me) = fs::metadata("/proc/self").map(|m| m.uid().to_string()) else { return true };
    let users = fs::read_to_string("/etc/passwd").unwrap_or_default();
    let homes = users.lines().map(|l| l.split(':').collect::<Vec<_>>()).filter(|u| u.get(2) == Some(&me.as_str())).filter_map(|u| u.get(5).map(PathBuf::from));
    let Ok(program) = program.canonicalize() else { return true };
    homes.chain([home_dir()]).any(|h| h.join(".local/bin/rules").canonicalize().is_ok_and(|real| real == program))
}

fn read_initial_look(conf_path: &PathBuf) -> String {
    if let Ok(raw) = fs::read_to_string(conf_path)
        && let Some(idx) = raw.find("\"look\"")
    {
        let rest = &raw[idx + 6..];
        if let Some(colon) = rest.find(':') {
            let after = rest[colon + 1..].trim_start();
            if let Some(stripped) = after.strip_prefix('"')
                && let Some(end) = stripped.find('"')
            {
                let candidate = &stripped[..end];
                if VALID_LOOKS.contains(&candidate) {
                    return candidate.to_string();
                }
            }
        }
    }
    "ribbons".into()
}

fn persist_look(conf_path: &PathBuf, look: &str) {
    let raw = match fs::read_to_string(conf_path) {
        Ok(s) => s,
        Err(_) => return,
    };
    let updated = if let Some(idx) = raw.find("\"look\"") {
        let head = &raw[..idx + 6];
        let rest = &raw[idx + 6..];
        if let Some(colon) = rest.find(':') {
            let after = &rest[colon + 1..];
            let trimmed_offset = after.len() - after.trim_start().len();
            let val_part = &after[trimmed_offset..];
            if let Some(stripped) = val_part.strip_prefix('"')
                && let Some(end) = stripped.find('"')
            {
                let tail = &stripped[end + 1..];
                format!("{head}:\"{look}\"{tail}")
            } else {
                raw
            }
        } else {
            raw
        }
    } else if let Some(brace) = raw.rfind('}') {
        let prefix = raw[..brace].trim_end();
        let comma = if prefix.ends_with('{') { "" } else { "," };
        format!("{prefix}{comma}\"look\":\"{look}\"}}")
    } else {
        raw
    };
    let tmp = conf_path.with_extension("json.tmp");
    if fs::write(&tmp, updated).is_ok() {
        let _ = fs::rename(&tmp, conf_path);
    }
}

/// Holds a persistent TCP_NODELAY connection to link.py's local control port (127.0.0.1:7669).
fn run_wall_bridge(rx: mpsc::Receiver<String>) {
    let mut conn: Option<TcpStream> = None;
    for look in rx {
        let payload = format!("L {look}\n");
        let mut sent = false;
        for _ in 0..2 {
            if conn.is_none() {
                if let Ok(s) = TcpStream::connect_timeout(
                    &"127.0.0.1:7669".parse().unwrap(),
                    Duration::from_millis(250),
                ) {
                    let _ = s.set_nodelay(true);
                    let _ = s.set_write_timeout(Some(Duration::from_millis(300)));
                    conn = Some(s);
                }
            }
            if let Some(ref mut s) = conn {
                if s.write_all(payload.as_bytes()).is_ok() {
                    sent = true;
                    break;
                } else {
                    conn = None;
                }
            }
        }
        if !sent {
            // link.py may be restarting; wall.json persistence will still pick it up.
        }
    }
}

fn set_look(state: &State, look: &str) {
    if !VALID_LOOKS.contains(&look) {
        return;
    }
    {
        let mut cur = state.look.lock().unwrap();
        *cur = look.to_string();
    }
    let _ = state.wall_tx.send(look.to_string());
    let _ = state.persist_tx.send(look.to_string());
    state.clients.lock().unwrap().retain(|c| c.say(format!("L {look}")));
}

/// Answers one request. `reader` is the one that read `first_line`: it may hold the headers already.
fn serve_http(mut stream: TcpStream, mut reader: BufReader<TcpStream>, first_line: String, apk: &apk::Apk, look: &Mutex<String>) {
    let mut h = String::new();
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut from = None;
    for _ in 0..48 {
        h.clear();
        match reader.read_line(&mut h) {
            Ok(0) | Err(_) => break,
            Ok(_) if h == "\r\n" || h == "\n" => break,
            _ => from = from.or_else(|| apk::range_from(&h)),
        }
    }

    let path = first_line.split_whitespace().nth(1).unwrap_or("/");
    let head_only = first_line.starts_with("HEAD ");
    if path == "/health" {
        let look = look.lock().unwrap().clone();
        let body = format!("{{\"ok\":true,\"look\":\"{look}\"}}\n");
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            if head_only { "" } else { &body }
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    if path == "/apportd.json" {
        let (status, body) = match apk.info() {
            Some(info) => ("200 OK", info + "\n"),
            None => ("404 Not Found", "{}\n".to_owned()),
        };
        let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}", body.len(), if head_only { "" } else { &body });
        return;
    }

    if path == "/" || path.starts_with("/apportd.apk") {
        apk.send(&mut stream, head_only, from);
        return;
    }
    let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let _ = stream.write_all(resp.as_bytes());
}

#[derive(PartialEq, Debug)]
enum Kind {
    Http,
    Deck,
}

/// How long a new connection may stay silent before it is taken for a deck client anyway.
const FIRST_WORDS: Duration = Duration::from_secs(10);

/// How long the part of the phone app that waits for a review may stay silent.
const WATCHER: Duration = Duration::from_secs(45 * 60);

/// Waits for a new connection's first words instead of guessing from a short silence: over
/// Tailscale a browser's `GET` can take a quarter of a second or more to arrive. Every deck
/// client says `S` as soon as it connects, so deck clients are told apart at once.
fn first_words(stream: &TcpStream) -> Kind {
    let start = std::time::Instant::now();
    let mut buf = [0u8; 5];
    loop {
        let left = FIRST_WORDS.saturating_sub(start.elapsed());
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            return Kind::Deck;
        }
        let n = match stream.peek(&mut buf) {
            Ok(0) | Err(_) => return Kind::Deck,
            Ok(n) => n,
        };
        if let Some(kind) = kind_of(&buf[..n]) {
            return kind;
        }
        // Part of a word that could still be GET or HEAD: wait for the rest.
        thread::sleep(Duration::from_millis(15));
    }
}

/// What the first bytes say, or None while they could still be either.
fn kind_of(bytes: &[u8]) -> Option<Kind> {
    let could = |word: &[u8]| word.starts_with(&bytes[..bytes.len().min(word.len())]);
    if bytes.starts_with(b"GET ") || bytes.starts_with(b"HEAD ") {
        Some(Kind::Http)
    } else if could(b"GET ") || could(b"HEAD ") {
        None
    } else {
        Some(Kind::Deck)
    }
}

/// Whether a line is the first one of an HTTP request: `POST / HTTP/1.1`.
fn a_request(line: &str) -> bool {
    let words: Vec<&str> = line.trim_end().split(' ').collect();
    let [method, _, version] = words[..] else { return false };
    !method.is_empty() && method.bytes().all(|b| b.is_ascii_uppercase())
        && version.strip_prefix("HTTP/").is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
}

fn handle_client(stream: TcpStream, state: Arc<State>, hub: Arc<Hub>) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let client = NEXT.fetch_add(1, Ordering::Relaxed);
    let from = stream.peer_addr().ok().map(|a| a.ip());
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(4)));

    if first_words(&stream) == Kind::Http {
        // A download may stall for a while on a bad mobile link without being over.
        let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
        let mut reader = BufReader::new(match stream.try_clone() {
            Ok(s) => s,
            Err(_) => return,
        });
        let mut first_line = String::new();
        if reader.read_line(&mut first_line).is_ok() {
            serve_http(stream, reader, first_line, &state.apk, &state.look);
        }
        return;
    }

    // A deck client. One that stays silent this long, without even its `p` or `P`, is gone.
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let Ok(reading) = stream.try_clone() else { return };
    let (me, st) = (Arc::new(OnceLock::<Weak<Conn>>::new()), Arc::clone(&state));
    let own = me.clone();
    let Ok(conn) = Conn::new(stream, move |cmd| if let Some(conn) = own.get().and_then(Weak::upgrade) { act(&st, client, from, &conn, cmd); }) else { return };
    let _ = me.set(Arc::downgrade(&conn));
    state.clients.lock().unwrap().push(conn.clone());
    state.system.warm();

    let wait = reading.try_clone();
    for (i, line) in BufReader::new(reading).lines().enumerate() {
        let Ok(line) = line else { break };
        // A web page can make a browser send lines of its own here, but only below a request line.
        // Later lines are the owner's words, and may hold anything.
        if i == 0 && a_request(&line) { break; }
        // Only waits for news, and a sleeping phone is not woken to say it is there.
        if line == "N" && let Ok(s) = &wait { let _ = s.set_read_timeout(Some(WATCHER)); }
        conn.take(&hub, line.trim(), || "lane".into());
        if conn.over() { break; }
    }
    state.system.leave(client);
    conn.end();
    state.rules.leave();
    state.clients.lock().unwrap().retain(|c| !c.over());
}

/// One line from a phone. It must not wait: other phones' lines come on the same thread.
fn act(state: &State, client: u64, from: Option<IpAddr>, conn: &Arc<Conn>, cmd: &str) {
    if let Some(look) = cmd.strip_prefix("L ").or_else(|| cmd.strip_prefix("look ")) {
        set_look(state, look.trim());
    } else if cmd == "S" || cmd == "status" {
        for line in hello(state) { conn.say(line); }
        state.rules.watch(conn);
    } else if let Some(words) = cmd.strip_prefix("Q ") {
        state.rules.ask(conn, from, words);
    } else if let Some(has) = cmd.strip_prefix("R ") {
        state.clients.lock().unwrap().retain(|c| !Arc::ptr_eq(c, conn));
        state.rules.join(conn, has);
    } else if cmd == "N" {
        state.clients.lock().unwrap().retain(|c| !Arc::ptr_eq(c, conn));
        state.rules.watch(conn);
    } else if cmd == "P" || cmd == "ping" {
        conn.say("P");
    } else {
        state.system.take(client, conn, cmd);
    }
}

/// This computer's Tailscale IPv4 address with the port, from `tailscale ip -4`.
fn tailscale_address() -> Option<String> {
    let out = std::process::Command::new("tailscale").args(["ip", "-4"]).output().ok()?;
    let ip = String::from_utf8(out.stdout).ok()?.lines().next()?.trim().to_owned();
    (!ip.is_empty()).then(|| format!("{ip}:7668"))
}

fn spawn_listener(addr: String, state: Arc<State>) {
    thread::spawn(move || loop {
        match TcpListener::bind(&addr) {
            Ok(listener) => {
                eprintln!("apportd-server listening on {addr}");
                let hub = Arc::<Hub>::default();
                if let Err(e) = listener.local_addr().and_then(|at| hub.bind(at)) { eprintln!("Phones get no datagrams on {addr}: {e}"); }
                for stream in listener.incoming().flatten() {
                    let (st, hub) = (Arc::clone(&state), Arc::clone(&hub));
                    thread::spawn(move || handle_client(stream, st, hub));
                }
            }
            Err(e) => {
                eprintln!("apportd-server bind {addr} failed: {e}, retrying...");
                thread::sleep(Duration::from_secs(2));
            }
        }
    });
}

fn main() -> io::Result<()> {
    let home = home_dir();
    let conf_path = home.join(".config/omarchy/wall.json");
    let apk_path = home.join(".local/share/apportd/apportd.apk");
    let initial_look = read_initial_look(&conf_path);

    let (wall_tx, wall_rx) = mpsc::channel::<String>();
    let (persist_tx, persist_rx) = mpsc::channel::<String>();

    thread::spawn(move || run_wall_bridge(wall_rx));
    let conf_for_thread = conf_path.clone();
    thread::spawn(move || {
        for look in persist_rx {
            persist_look(&conf_for_thread, &look);
        }
    });

    let state = Arc::new(State {
        look: Mutex::new(initial_look),
        clients: Mutex::new(Vec::new()),
        wall_tx,
        persist_tx,
        apk: apk::Apk::new(apk_path),
        system: Arc::default(),
        rules: Arc::new(match env::var_os("APPORTD_RULES").map(PathBuf::from).filter(|p| !real_rules(p)) {
            Some(pretend) => rules::Rules::new(pretend, rules::anyone),
            None => rules::Rules::new(home.join(".local/bin/rules"), rules::a_phone),
        }),
    });
    let st = Arc::clone(&state);
    thread::spawn(move || st.rules.run());
    let st = Arc::clone(&state);
    thread::spawn(move || st.system.run());

    // At boot Tailscale may not be up yet: keep asking for its address.
    let st = Arc::clone(&state);
    thread::spawn(move || loop {
        if let Some(addr) = env::var("APPORTD_BIND").ok().or_else(tailscale_address) {
            return spawn_listener(addr, st);
        }
        thread::sleep(Duration::from_secs(2));
    });
    spawn_listener("127.0.0.1:7668".into(), Arc::clone(&state));

    loop {
        thread::sleep(Duration::from_secs(3600));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_words_tell_downloads_from_deck_clients() {
        assert_eq!(kind_of(b"GET /"), Some(Kind::Http));
        assert_eq!(kind_of(b"HEAD "), Some(Kind::Http));
        assert_eq!(kind_of(b"S\n"), Some(Kind::Deck));
        assert_eq!(kind_of(b"L eye"), Some(Kind::Deck));
        assert_eq!(kind_of(b"G"), None);
        assert_eq!(kind_of(b"HE"), None);
        assert_eq!(kind_of(b"GEX"), Some(Kind::Deck));
    }

    #[test]
    fn a_browser_is_told_by_its_first_line() {
        for yes in ["POST / HTTP/1.1", "OPTIONS /x HTTP/1.0\r", "PRI * HTTP/2.0"] { assert!(a_request(yes), "{yes}"); }
        for no in ["S", "N", "R -", "lane a1.b2", "HTTP/1.1", "Q p-1 {\"find\":\"GET / HTTP/1.1\"}", "#3 Q p-1 {\"message\":\"POST / HTTP/1.1\"}"] { assert!(!a_request(no), "{no}"); }
    }

    /// What a client gets for a request sent in one piece, and how long it took.
    fn answer(request: &'static [u8], apk: apk::Apk) -> (Vec<u8>, Duration) {
        use std::io::Read;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut c = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        c.write_all(request).unwrap();
        let (server, _) = listener.accept().unwrap();
        let start = std::time::Instant::now();
        let mut reader = BufReader::new(server.try_clone().unwrap());
        let mut first = String::new();
        reader.read_line(&mut first).unwrap();
        serve_http(server, reader, first, &apk, &Mutex::new("eyes".into()));
        let mut got = Vec::new();
        c.read_to_end(&mut got).unwrap();
        (got, start.elapsed())
    }

    #[test]
    fn a_request_in_one_piece_is_answered_at_once_from_its_offset() {
        let path = env::temp_dir().join(format!("apportd-http-{}.apk", std::process::id()));
        fs::write(&path, b"0123456789").unwrap();
        let (got, took) = answer(b"GET /apportd.apk HTTP/1.1\r\nHost: x\r\nRange: bytes=6-\r\n\r\n", apk::Apk::new(path.clone()));
        let _ = fs::remove_file(path);
        assert!(got.starts_with(b"HTTP/1.1 206") && got.ends_with(b"\r\n\r\n6789"), "{}", String::from_utf8_lossy(&got));
        assert!(took < Duration::from_secs(1), "{took:?}");
    }

    #[test]
    fn a_slow_get_is_still_a_download() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let phone = thread::spawn(move || {
            let mut c = TcpStream::connect(at).unwrap();
            thread::sleep(Duration::from_millis(400));
            c.write_all(b"GE").unwrap();
            thread::sleep(Duration::from_millis(100));
            c.write_all(b"T /apportd.apk HTTP/1.1\r\n\r\n").unwrap();
            c
        });
        let (server, _) = listener.accept().unwrap();
        assert_eq!(first_words(&server), Kind::Http);
        drop(phone.join());
    }
}
