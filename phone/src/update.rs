//! apportd updating itself. This side downloads the APK the computer serves, carries on after a
//! dropped link, checks its size and SHA-256, and shows it all. The Android side
//! (android/Updater.kt) installs it. They talk through files in apportd's `update` folder:
//! `apportd.apk` and `go` from here, `status` back, and `waiting` while the user is at Android's
//! "Allow from this source" switch (Android may end apportd when that is turned on).

use super::ui::*;
use super::*;
use rune::icon;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Error, Read, Seek, SeekFrom, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

/// Tries in a row that bring nothing before the download gives up.
const TRIES: u32 = 8;
/// How long Android's side may stay silent before something must be wrong.
const HANDOVER: f64 = 15.0;
const LOOK_AGAIN: f64 = 0.4;

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Step {
    #[default]
    Idle,
    Fetching,
    /// The link dropped; the download carries on when it is back.
    Stalled,
    /// Handed to Android.
    Installing,
    /// Android wants "Allow from this source" turned on, once.
    Allow,
    /// Android is asking "Update this app?".
    Confirm,
    Cancelled,
    Failed(String),
}

enum News {
    Got(u64, u64),
    Stalled,
    Ready,
    Failed(String),
}

#[derive(Default)]
pub struct Updater {
    pub step: Step,
    pub got: u64,
    pub total: u64,
    inbox: Option<Receiver<News>>,
    /// When Android's side was last asked for something; infinity until the next poll stamps it.
    asked: f64,
    /// Said once on the home screen after an update.
    pub done: Option<String>,
    done_ends: f64,
}

fn folder() -> Option<PathBuf> { Some(rune::dirs::AppDirs::new(FOLDER)?.data().join("update")) }

impl Updater {
    /// Something is under way, so its page shows even while the computer can't be reached.
    pub fn busy(&self) -> bool { self.step != Step::Idle }
    pub fn fetching(&self) -> bool { matches!(self.step, Step::Fetching | Step::Stalled) }

    /// How far the download is, 0 to 1.
    pub fn part(&self) -> f32 { if self.total == 0 { 0.0 } else { (self.got as f64 / self.total as f64) as f32 } }

    pub fn leave(&mut self) { if !self.fetching() { self.step = Step::Idle; } }

    /// Picks up after a restart: true when an update was waiting for Android's switch.
    pub fn resume(&mut self) -> bool {
        let Some(dir) = folder() else { return false };
        if let Some(was) = fs::read_to_string(dir.join("from")).ok().and_then(|v| v.trim().parse::<u32>().ok()) && was < VERSION {
            let _ = fs::remove_dir_all(&dir);
            (self.done, self.done_ends) = (Some(format!("Updated to {VERSION_NAME}")), f64::INFINITY);
            return false;
        }
        let recent = |f: &Path| fs::metadata(f).and_then(|m| m.modified()).ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|d| d < Duration::from_secs(1800));
        if !recent(&dir.join("waiting")) { return false; }
        (self.step, self.asked) = (Step::Allow, f64::INFINITY);
        true
    }

    pub fn start(&mut self, host: &str, wake: Option<Waker>) {
        if self.fetching() { return; }
        let (Some(dir), Some(wake)) = (folder(), wake) else { return };
        let (news, inbox) = channel();
        (self.step, self.got, self.inbox) = (Step::Fetching, 0, Some(inbox));
        let host = host.split(':').next().unwrap_or(host).to_owned();
        std::thread::spawn(move || {
            let end = match fetch(&host, &dir, &|n| { let _ = news.send(n); wake(); }) { Ok(()) => News::Ready, Err(why) => News::Failed(why) };
            let _ = news.send(end);
            wake();
        });
    }

    /// Asks Android's side to install what was downloaded.
    pub fn hand_over(&mut self) {
        let Some(dir) = folder() else { return };
        let _ = fs::remove_file(dir.join("status"));
        let asked = fs::write(dir.join("from"), VERSION.to_string())
            .and_then(|()| fs::write(dir.join("go.new"), "install")).and_then(|()| fs::rename(dir.join("go.new"), dir.join("go")));
        (self.step, self.asked) = match asked {
            Ok(()) => (Step::Installing, f64::INFINITY),
            Err(e) => (Step::Failed(format!("The update couldn't be saved on this phone ({e}).")), 0.0),
        };
    }

    pub fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let (was, had) = (self.step.clone(), self.got);
        for n in self.inbox.iter().flat_map(Receiver::try_iter).collect::<Vec<_>>() {
            match n {
                News::Got(got, total) => (self.step, self.got, self.total) = (Step::Fetching, got, total),
                News::Stalled => self.step = Step::Stalled,
                News::Ready => { self.inbox = None; self.hand_over(); }
                News::Failed(why) => { self.inbox = None; self.step = Step::Failed(why); }
            }
        }
        if matches!(self.step, Step::Installing | Step::Allow | Step::Confirm) {
            if self.asked == f64::INFINITY { self.asked = clock; }
            let said = folder().and_then(|d| fs::read_to_string(d.join("status")).ok());
            if let Some(step) = said.as_deref().and_then(heard) { self.step = step; }
            else if self.step == Step::Installing && said.is_none() && clock - self.asked > HANDOVER {
                self.step = Step::Failed("Android didn't start the install.".into());
            }
            tx.wake_at(clock + LOOK_AGAIN);
        }
        let mut changed = was != self.step || had != self.got;
        if self.done.is_some() {
            if self.done_ends == f64::INFINITY { self.done_ends = clock + 8.0; }
            if clock >= self.done_ends { self.done = None; changed = true; } else { tx.wake_at(self.done_ends); }
        }
        if was != self.step { tx.animated(); }
        changed
    }
}

/// What Android's side says in `status`.
fn heard(said: &str) -> Option<Step> {
    let said = said.trim();
    Some(match said {
        "installing" => Step::Installing,
        "allow" => Step::Allow,
        "confirm" => Step::Confirm,
        "cancelled" => Step::Cancelled,
        _ => Step::Failed(said.strip_prefix("failed ")?.to_owned()),
    })
}

/// Downloads the APK into `dir/apportd.apk`, or says plainly why not.
fn fetch(host: &str, dir: &Path, tell: &dyn Fn(News)) -> Result<(), String> {
    let save = |e: Error| if e.kind() == std::io::ErrorKind::StorageFull { "There isn't enough free space on this phone.".to_owned() } else { format!("The update couldn't be saved on this phone ({e}).") };
    fs::create_dir_all(dir).map_err(save)?;
    let (mut tries, mut again) = (0, false);
    loop {
        // Asked again each time: the computer may have built a newer one meanwhile.
        let brought = about(host).and_then(|(size, sha)| {
            let part = dir.join(format!("{}.part", &sha[..16]));
            // Downloaded before, when Android's question was cancelled: nothing to fetch.
            let apk = dir.join("apportd.apk");
            if fs::metadata(&apk).is_ok_and(|m| m.len() == size) && hash(&apk).is_ok_and(|h| h == sha) { fs::rename(&apk, &part)?; }
            for old in fs::read_dir(dir)?.flatten().map(|f| f.path()).filter(|f| *f != part && f.extension().is_some_and(|e| e == "part")) { let _ = fs::remove_file(old); }
            let had = fs::metadata(&part).map_or(0, |m| m.len());
            let end = bring(host, &part, size, tell);
            let has = fs::metadata(&part).map_or(0, |m| m.len());
            Ok((part, size, sha, has > had, end))
        });
        let wrong = match brought {
            Ok((part, size, sha, _, Ok(()))) => {
                if fs::metadata(&part).map_or(0, |m| m.len()) == size && hash(&part).map_err(save)? == sha {
                    return fs::rename(&part, dir.join("apportd.apk")).map_err(save);
                }
                let _ = fs::remove_file(&part);
                if again { return Err("The download arrived damaged twice.".into()); }
                again = true;
                continue;
            }
            Ok((.., Err(e))) if e.kind() == std::io::ErrorKind::StorageFull => return Err(save(e)),
            Ok((_, _, _, more, Err(e))) => { if more { tries = 0; } e }
            Err(e) => e,
        };
        tries += 1;
        if tries >= TRIES { return Err(gave_up(&wrong)); }
        tell(News::Stalled);
        std::thread::sleep(Duration::from_millis(400 * u64::from(tries)).min(Duration::from_secs(3)));
    }
}

/// Why the download gave up, in plain words.
fn gave_up(e: &Error) -> String {
    if e.kind() == std::io::ErrorKind::Other { format!("The computer sent {e}.") }
    else { "The computer stopped answering. What arrived so far is kept.".into() }
}

/// Sends a request; its status and headers, and the body still to be read.
fn ask(host: &str, path: &str, from: u64) -> std::io::Result<(u16, Vec<String>, BufReader<TcpStream>)> {
    let to = (host, deck_net::PORT).to_socket_addrs()?.next().ok_or(std::io::ErrorKind::NotFound)?;
    let mut stream = TcpStream::connect_timeout(&to, Duration::from_secs(6))?;
    stream.set_read_timeout(Some(Duration::from_secs(20)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let range = if from > 0 { format!("Range: bytes={from}-\r\n") } else { String::new() };
    stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n{range}Connection: close\r\n\r\n").as_bytes())?;
    let mut r = BufReader::with_capacity(1 << 16, stream);
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        if r.read_line(&mut line)? == 0 { return Err(std::io::ErrorKind::UnexpectedEof.into()); }
        if line.trim().is_empty() { break; }
        lines.push(line.trim().to_owned());
        if lines.len() > 64 { return Err(Error::other("an answer that isn't apportd's")); }
    }
    let status = lines.first().filter(|l| l.starts_with("HTTP/1.")).and_then(|l| l.split(' ').nth(1)).and_then(|c| c.parse().ok())
        .ok_or_else(|| Error::other("an answer that isn't apportd's"))?;
    Ok((status, lines, r))
}

/// The size and SHA-256 of the APK the computer serves.
fn about(host: &str) -> std::io::Result<(u64, String)> {
    let (status, _, r) = ask(host, "/apportd.json", 0)?;
    let mut body = String::new();
    r.take(4096).read_to_string(&mut body)?;
    let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
    match (status, v["size"].as_u64(), v["sha256"].as_str()) {
        (200, Some(size), Some(sha)) if sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()) => Ok((size, sha.to_owned())),
        _ => Err(Error::other("no update")),
    }
}

/// Adds what is missing to `part`.
fn bring(host: &str, part: &Path, size: u64, tell: &dyn Fn(News)) -> std::io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(part)?;
    let mut got = file.metadata()?.len();
    if got > size { file.set_len(0)?; got = 0; }
    tell(News::Got(got, size));
    if got == size { return Ok(()); }
    let (status, _, mut r) = ask(host, "/apportd.apk", got)?;
    match status {
        206 => {}
        200 => { file.set_len(0)?; file.seek(SeekFrom::Start(0))?; got = 0; }
        s => return Err(Error::other(format!("an error ({s})"))),
    }
    let (mut buf, mut told) = (vec![0u8; 1 << 16], Instant::now());
    while got < size {
        let most = buf.len().min((size - got) as usize);
        let n = r.read(&mut buf[..most])?;
        if n == 0 { return Err(std::io::ErrorKind::UnexpectedEof.into()); }
        file.write_all(&buf[..n])?;
        got += n as u64;
        if told.elapsed() > Duration::from_millis(80) || got == size { told = Instant::now(); tell(News::Got(got, size)); }
    }
    file.sync_all()
}

fn hash(file: &Path) -> std::io::Result<String> {
    let (mut f, mut h, mut buf) = (File::open(file)?, Sha256::new(), vec![0u8; 1 << 16]);
    loop {
        match f.read(&mut buf)? { 0 => break, n => h.update(&buf[..n]) }
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The update's page.
pub fn view(s: &Apportd, w: f32, h: f32) -> El {
    let u = &s.update;
    let mb = |b: u64| format!("{:.1}", b as f64 / 1e6);
    let (head, help, tint) = match &u.step {
        Step::Fetching if u.total == 0 => ("Updating apportd", "Asking the computer".to_owned(), dim()),
        Step::Fetching if u.got >= u.total => ("Updating apportd", "Checking the download".into(), dim()),
        Step::Fetching => ("Updating apportd", format!("{} of {} MB", mb(u.got), mb(u.total)), dim()),
        Step::Stalled => ("Updating apportd", "The link dropped. The download carries on by itself.".into(), orange()),
        Step::Installing => ("Installing", "apportd closes when it's done. Open it again to use the new version.".into(), dim()),
        Step::Allow => ("Allow updates once", "Turn on \"Allow from this source\" for apportd, then come back here.".into(), dim()),
        Step::Confirm => ("Android asks first", "Tap Update in Android's question.".into(), dim()),
        Step::Cancelled => ("Update cancelled", "Nothing was changed.".into(), dim()),
        Step::Failed(why) => ("The update didn't work", why.clone(), orange()),
        Step::Idle => ("apportd is up to date", String::new(), dim()),
    };
    let back = row().w(w).h(52.0).child(glyph_on::<Apportd>(0, "close_update", "Back", &icons::LEFT, (52.0, 52.0), |s, tx| s.leave_update(tx)));
    let words = col().items_center().gap(8.0).child(title(head)).child(centred(body(help, tint), w - 40.0));
    let mut page = col().w(w).items_center().gap(26.0).child(icon(&deck::IC_UPDATE, 56.0).color(ink())).child(words);
    if u.fetching() {
        page = page.child(el().w(w).h(6.0).radius(3.0).fill(raised()).clip_rounded(3.0).key("got").role("progressbar").label("Download")
            .child(el().w((w * u.part()).max(6.0)).h(6.0).radius(3.0).fill(ink())));
    }
    let again = match u.step {
        Step::Allow => Some("Open the switch"),
        Step::Confirm => Some("Ask again"),
        Step::Cancelled | Step::Failed(_) => Some("Try again"),
        _ => None,
    };
    if let Some(name) = again {
        page = page.child(plain_on::<Apportd>("update_again", name, (w, 54.0), true, |s, tx| s.update_again(tx)));
    }
    col().w(w).h(h).gap(h * 0.1 - 26.0).child(back).child(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn androids_words_are_understood() {
        assert_eq!(heard("confirm\n"), Some(Step::Confirm));
        assert_eq!(heard("failed No room."), Some(Step::Failed("No room.".into())));
        assert_eq!(heard(""), None);
    }

    /// A computer that cuts the first download half way, and one byte wrong if `damaged`.
    fn computer(at: &str, apk: Vec<u8>, sha: String) -> std::thread::JoinHandle<Vec<String>> {
        let l = std::net::TcpListener::bind((at, deck_net::PORT)).unwrap();
        std::thread::spawn(move || {
            let mut asked = Vec::new();
            let mut cut = true;
            for s in l.incoming() {
                let mut s = s.unwrap();
                let (mut r, mut lines) = (BufReader::new(s.try_clone().unwrap()), Vec::new());
                loop { let mut l = String::new(); r.read_line(&mut l).unwrap(); if l.trim().is_empty() { break; } lines.push(l.trim().to_owned()); }
                if lines[0].contains("/end") { return asked; }
                if lines[0].contains(".json") {
                    let b = format!("{{\"code\":9,\"size\":{},\"sha256\":\"{sha}\"}}", apk.len());
                    let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{b}", b.len());
                    continue;
                }
                let from = lines.iter().find_map(|l| l.strip_prefix("Range: bytes=")).map_or(0, |v| v.trim_end_matches('-').parse::<usize>().unwrap());
                asked.push(from.to_string());
                let end = if cut { apk.len() / 2 } else { apk.len() };
                cut = false;
                let _ = write!(s, "HTTP/1.1 {}\r\n\r\n", if from > 0 { "206 Partial Content" } else { "200 OK" });
                let _ = s.write_all(&apk[from.min(end)..end]);
            }
            asked
        })
    }

    fn run(at: &str, damaged: bool) -> (Result<(), String>, Vec<String>, bool) {
        let dir = std::env::temp_dir().join(format!("apportd-update-{at}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let apk: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let mut sha: String = Sha256::digest(&apk).iter().map(|b| format!("{b:02x}")).collect();
        if damaged { sha.replace_range(..1, if sha.starts_with('0') { "1" } else { "0" }); }
        let serving = computer(at, apk.clone(), sha);
        let end = fetch(at, &dir, &|_| {});
        let whole = fs::read(dir.join("apportd.apk")).is_ok_and(|b| b == apk);
        let _ = ask(at, "/end", 0);
        let asked = serving.join().unwrap();
        let _ = fs::remove_dir_all(dir);
        (end, asked, whole)
    }

    #[test]
    fn a_cut_download_carries_on_where_it_stopped() {
        assert_eq!(run("127.0.0.41", false), (Ok(()), vec!["0".into(), "150000".into()], true));
    }

    #[test]
    fn a_damaged_download_is_never_installed() {
        let (end, _, whole) = run("127.0.0.42", true);
        assert_eq!((end, whole), (Err("The download arrived damaged twice.".into()), false));
    }
}
