//! The rules and skills of both computers, for apportd's Rules pages. One `rules app` stays open and
//! answers everything; `~/Projects/rules/APP.md` says what it takes and tells.
//!
//! From a phone, on a connection of its own so a long text never holds up a wall or a control:
//! `R HASH` (the list it has), then `Q ID {request}`. To it: `D HASH [docs]`, or `D HASH` when it has
//! them, `C [changes]`, `A ID {answer}`, and `E why` while there is no `rules app`.
//! What the owner decides (everything but reading) counts only from a phone of theirs, by what Tailscale
//! says the connection comes from: a program on either computer, or a page in its browser, is refused.
//! Every deck client, and whoever says `N`, hears `N [{id, version, title}]`: what waits for the owner.

use lane::Conn;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::IpAddr;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// A request without an answer for this long: the program hangs, and is started anew.
const HUNG: Duration = Duration::from_secs(60);
/// How many answers to the owner's decisions are kept, for a phone that lost the line meanwhile.
const KEPT: usize = 64;
const STOPPED: &str = "The rules program on omace stopped before it answered. Look at what is there now, then try again.";
const MISSING: &str = "The rules program on omace is not running";

const NOT_YOU: &str = "Only your phone can decide about rules. This came from a computer, so nothing was done.";
const UNSURE: &str = "omace could not check that this comes from your phone, so nothing was done. Try again.";
/// All a request that only reads can hold.
const READS: &[&str] = &["files", "read", "path", "on", "versions", "find", "change", "n"];

/// Tells whether an address is a phone of the owner's; `None` when that can't be told.
type Phones = fn(IpAddr) -> Option<bool>;

pub struct Rules { program: PathBuf, phones: Phones, now: Mutex<Now> }

struct Asked { id: String, conn: Weak<Conn>, at: Instant }

#[derive(Default)]
struct Now {
    child: Option<Child>,
    ask: Option<Sender<String>>,
    n: u64,
    asked: HashMap<u64, Asked>,
    /// The owner's decisions by the phone's own number for them, so one asked twice happens once.
    decided: VecDeque<(String, Option<String>)>,
    docs: Option<(String, String)>,
    changes: Option<String>,
    waiting: String,
    readers: Vec<Arc<Conn>>,
    watchers: Vec<Arc<Conn>>,
}

impl Rules {
    pub fn new(program: PathBuf, phones: Phones) -> Self { Self { program, phones, now: Mutex::default() } }

    /// Keeps `rules app` open for as long as the server runs.
    pub fn run(&self) {
        let mut wait = Duration::from_secs(1);
        loop {
            let began = Instant::now();
            if let Err(e) = self.serve() { eprintln!("{}: {e}", self.program.display()); }
            let mut now = self.now.lock().unwrap();
            now.ask = None;
            if let Some(mut child) = now.child.take() { let _ = child.kill(); let _ = child.wait(); }
            let lost: Vec<Asked> = now.asked.drain().map(|a| a.1).collect();
            for a in lost { now.answer(&a, &json!({"ok": false, "why": STOPPED}).to_string()); }
            now.readers.retain(|c| c.say(format!("E {MISSING}")));
            drop(now);
            wait = if began.elapsed() > Duration::from_secs(60) { Duration::from_secs(1) } else { (wait * 2).min(Duration::from_secs(60)) };
            std::thread::sleep(wait);
        }
    }

    fn serve(&self) -> std::io::Result<()> {
        let mut child = Command::new(&self.program).arg("app").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else { return Ok(()) };
        // A long text may have to wait for the program; the phones' other lines don't.
        let (ask, lines) = channel::<String>();
        std::thread::spawn(move || for l in lines { if input.write_all(l.as_bytes()).is_err() { return; } });
        { let mut now = self.now.lock().unwrap(); (now.child, now.ask) = (Some(child), Some(ask)); }
        for line in BufReader::new(output).lines() { self.now.lock().unwrap().hear(&line?); }
        Ok(())
    }

    /// A phone opened its line for the Rules pages. `has` names the list it kept.
    pub fn join(&self, conn: &Arc<Conn>, has: &str) {
        let mut now = self.now.lock().unwrap();
        if let Some((hash, docs)) = &now.docs { conn.say(if hash == has { format!("D {hash}") } else { format!("D {hash} {docs}") }); }
        if let Some(changes) = &now.changes { conn.say(format!("C {changes}")); }
        if now.ask.is_none() { conn.say(format!("E {MISSING}")); }
        now.readers.push(conn.clone());
    }

    /// Tells `conn` what waits for the owner, now and on every change.
    pub fn watch(&self, conn: &Arc<Conn>) {
        let mut now = self.now.lock().unwrap();
        if now.changes.is_some() { conn.say(format!("N {}", now.waiting)); }
        if !now.watchers.iter().any(|c| Arc::ptr_eq(c, conn)) { now.watchers.push(conn.clone()); }
    }

    pub fn leave(&self) {
        let mut now = self.now.lock().unwrap();
        now.readers.retain(|c| !c.over());
        now.watchers.retain(|c| !c.over());
    }

    /// `ID {request}` on a connection from `from`.
    pub fn ask(self: &Arc<Self>, conn: &Arc<Conn>, from: Option<IpAddr>, words: &str) {
        let Some((id, request)) = words.split_once(' ') else { return };
        let Ok(Value::Object(request)) = serde_json::from_str::<Value>(request) else { return };
        if request.keys().all(|k| READS.contains(&k.as_str())) { return self.pass(conn, id, request, false); }
        // Looking up who asks takes a moment, and this thread must not wait.
        let (rules, conn, id) = (self.clone(), conn.clone(), id.to_owned());
        std::thread::spawn(move || {
            let why = match from.and_then(rules.phones) { Some(true) => return rules.pass(&conn, &id, request, true), Some(false) => NOT_YOU, None => UNSURE };
            conn.say(format!("A {id} {}", json!({"ok": false, "why": why})));
        });
    }

    /// Hands a request on. One asked again after a drop is not done again.
    fn pass(&self, conn: &Arc<Conn>, id: &str, mut request: serde_json::Map<String, Value>, decides: bool) {
        let mut guard = self.now.lock().unwrap();
        let now = &mut *guard;
        if let Some(a) = now.asked.values_mut().find(|a| a.id == id) { a.conn = Arc::downgrade(conn); return; }
        if let Some((_, Some(answer))) = now.decided.iter().find(|d| d.0 == id) { conn.say(format!("A {id} {answer}")); return; }
        let Some(ask) = &now.ask else { conn.say(format!("A {id} {}", json!({"ok": false, "why": MISSING}))); return };
        if now.asked.values().any(|a| a.at.elapsed() > HUNG) && let Some(child) = &mut now.child { let _ = child.kill(); }
        if decides {
            now.decided.retain(|d| d.0 != id);
            now.decided.push_back((id.to_owned(), None));
            if now.decided.len() > KEPT { now.decided.pop_front(); }
        }
        now.n += 1;
        request.insert("n".into(), now.n.into());
        let _ = ask.send(format!("{}\n", Value::Object(request)));
        now.asked.insert(now.n, Asked { id: id.to_owned(), conn: Arc::downgrade(conn), at: Instant::now() });
    }
}

impl Now {
    fn answer(&mut self, to: &Asked, words: &str) {
        if let Some(d) = self.decided.iter_mut().find(|d| d.0 == to.id) { d.1 = Some(words.to_owned()); }
        if let Some(conn) = to.conn.upgrade() { conn.say(format!("A {} {words}", to.id)); }
    }

    /// One line from `rules app`.
    fn hear(&mut self, line: &str) {
        let Ok(said) = serde_json::from_str::<Value>(line) else { return };
        if let Some(n) = said["n"].as_u64() {
            if let Some(to) = self.asked.remove(&n) { self.answer(&to, line); }
            return;
        }
        if said["docs"].is_array() {
            let docs = said["docs"].to_string();
            let mut h = DefaultHasher::new();
            docs.hash(&mut h);
            let hash = format!("{:016x}", h.finish());
            if self.docs.as_ref().is_none_or(|d| d.0 != hash) {
                self.readers.retain(|c| c.say(format!("D {hash} {docs}")));
                self.docs = Some((hash, docs));
            } else {
                // Also says that the program is back.
                self.readers.retain(|c| c.say(format!("D {hash}")));
            }
        }
        if said["changes"].is_array() {
            let changes = said["changes"].to_string();
            self.readers.retain(|c| c.say(format!("C {changes}")));
            let waiting = waiting(&said["changes"]);
            if self.changes.is_none() || waiting != self.waiting {
                self.watchers.retain(|c| c.say(format!("N {waiting}")));
                self.waiting = waiting;
            }
            self.changes = Some(changes);
        }
    }
}

/// Whether Tailscale knows `from` as a phone or tablet of the user this computer belongs to.
pub fn a_phone(from: IpAddr) -> Option<bool> {
    if from.is_loopback() { return Some(false); }
    let out = Command::new("timeout").args(["3", "tailscale", "status", "--json"]).output().ok().filter(|o| o.status.success())?;
    Some(among(&serde_json::from_slice(&out.stdout).ok()?, from))
}

/// For a server that was given pretend rules: everything counts, so they can be tried without a phone.
pub fn anyone(_: IpAddr) -> Option<bool> { Some(true) }

fn among(status: &Value, from: IpAddr) -> bool {
    let from = from.to_canonical().to_string();
    status["Peer"].as_object().into_iter().flat_map(|p| p.values())
        .any(|p| p["TailscaleIPs"].as_array().is_some_and(|l| l.iter().any(|ip| *ip == from.as_str()))
            && matches!(p["OS"].as_str(), Some("android" | "iOS")) && p["UserID"].is_u64() && p["UserID"] == status["Self"]["UserID"])
}

fn waiting(changes: &Value) -> String {
    let list = changes.as_array().into_iter().flatten().filter(|c| c["state"] == "waiting")
        .map(|c| json!({"id": c["id"], "version": c["version"], "title": c["title"]}));
    Value::Array(list.collect()).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::{TcpListener, TcpStream};

    const HERE: Option<IpAddr> = Some(IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));

    fn phone() -> (Arc<Conn>, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let phone = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        phone.set_read_timeout(Some(Duration::from_millis(1500))).unwrap();
        (Conn::new(listener.accept().unwrap().0, |_| {}).unwrap(), phone)
    }

    /// The next line that starts with `tag`.
    fn hears(phone: &mut TcpStream, tag: &str) -> String {
        loop {
            let (mut line, mut b) = (Vec::new(), [0u8]);
            while phone.read_exact(&mut b).is_ok() && b[0] != b'\n' { line.push(b[0]); }
            let line = String::from_utf8(line).unwrap();
            assert!(!line.is_empty(), "nothing with {tag}");
            if line.starts_with(tag) { return line; }
        }
    }

    /// A program that tells a list and a change, counts what it is asked, and stops when told to.
    fn stand_in(name: &str, phones: Phones) -> Arc<Rules> {
        use std::os::unix::fs::PermissionsExt;
        let file = std::env::temp_dir().join(format!("apportd-rules-{}-{name}", std::process::id()));
        std::fs::write(&file, r#"#!/bin/bash
echo '{"docs":[{"id":"rule:a"}]}'
echo '{"changes":[{"id":"c1","version":"v1","state":"waiting","title":"T","why":"secret words"},{"id":"c0","state":"applied"}]}'
k=0
while read -r line; do
  k=$((k+1)); n=${line##*\"n\":}; n=${n%%[,\}]*}
  case $line in *stop*) exit;; *quiet*) continue;; esac
  echo "{\"n\":$n,\"ok\":true,\"count\":$k}"
done
"#).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        let rules = Arc::new(Rules::new(file, phones));
        let running = rules.clone();
        std::thread::spawn(move || running.run());
        while rules.now.lock().unwrap().changes.is_none() { std::thread::sleep(Duration::from_millis(5)); }
        rules
    }

    #[test]
    fn a_phone_gets_the_list_once_and_a_decision_happens_once() {
        let rules = stand_in("once", anyone);
        let (conn, mut tcp) = phone();
        rules.join(&conn, "");
        let list = hears(&mut tcp, "D ");
        let hash = list.split(' ').nth(1).unwrap().to_owned();
        assert!(list.ends_with(r#"[{"id":"rule:a"}]"#), "{list}");
        rules.ask(&conn, HERE, r#"p-1 {"approve":"c1"}"#);
        assert_eq!(hears(&mut tcp, "A "), r#"A p-1 {"n":1,"ok":true,"count":1}"#);
        // The line dropped before the answer came: the phone asks again on the next one.
        let (conn, mut tcp) = phone();
        rules.join(&conn, &hash);
        assert_eq!(hears(&mut tcp, "D "), format!("D {hash}"));
        rules.ask(&conn, HERE, r#"p-1 {"approve":"c1"}"#);
        assert!(hears(&mut tcp, "A ").contains(r#""count":1"#), "approved twice");
        rules.ask(&conn, HERE, r#"p-2 {"read":"rule:a"}"#);
        assert!(hears(&mut tcp, "A ").contains(r#""count":2"#));
    }

    #[test]
    fn only_a_phone_decides_and_everybody_reads() {
        const COMPUTER: Phones = |_| Some(false);
        const UNKNOWN: Phones = |_| None;
        for (name, phones, why) in [("computer", COMPUTER, NOT_YOU), ("unknown", UNKNOWN, UNSURE)] {
            let rules = stand_in(name, phones);
            let (conn, mut tcp) = phone();
            for (i, request) in [r#"{"approve":"c1","version":"v1"}"#, r#"{"commit":[]}"#, r#"{"undo":"c1"}"#, r#"{"notes":"c1"}"#, r#"{"decline":"c1"}"#, r#"{"read":"rule:a","approve":"c1"}"#, r#"{"something":"new"}"#].iter().enumerate() {
                rules.ask(&conn, HERE, &format!("p-{i} {request}"));
                assert!(hears(&mut tcp, "A ").contains(why), "{request}");
            }
            rules.ask(&conn, HERE, r#"p-9 {"read":"rule:a"}"#);
            assert_eq!(hears(&mut tcp, "A "), r#"A p-9 {"n":1,"ok":true,"count":1}"#, "a refused request reached the program");
        }
    }

    #[test]
    fn a_phone_is_known_by_its_address_its_kind_and_its_owner() {
        let peer = |ip: &str, os: &str, user: u64| json!({"TailscaleIPs": [ip, "fd7a::9"], "OS": os, "UserID": user});
        let status = json!({"Self": {"TailscaleIPs": ["100.64.0.1"], "OS": "linux", "UserID": 7},
            "Peer": {"a": peer("100.64.0.2", "linux", 7), "b": peer("100.64.0.3", "android", 7), "c": peer("100.64.0.4", "android", 8)}});
        let is = |ip: &str| among(&status, ip.parse().unwrap());
        assert!(is("100.64.0.3") && is("::ffff:100.64.0.3"));
        for ip in ["100.64.0.1", "100.64.0.2", "100.64.0.4", "192.168.1.5", "127.0.0.1"] { assert!(!is(ip), "{ip}"); }
        assert_eq!(a_phone("127.0.0.1".parse().unwrap()), Some(false));
    }

    #[test]
    fn what_waits_is_told_without_the_reason_and_a_stop_is_answered() {
        let rules = stand_in("stop", anyone);
        let (conn, mut tcp) = phone();
        rules.watch(&conn);
        assert_eq!(hears(&mut tcp, "N "), r#"N [{"id":"c1","title":"T","version":"v1"}]"#);
        rules.join(&conn, "");
        rules.ask(&conn, HERE, r#"p-1 {"read":"quiet"}"#);
        rules.ask(&conn, HERE, r#"p-2 {"read":"stop"}"#);
        for _ in 0..2 { assert!(hears(&mut tcp, "A ").contains(STOPPED)); }
        assert!(hears(&mut tcp, "E ").contains(MISSING));
    }
}
