//! Both computers through `duo`: their state while a phone has a system page open, a fixed set
//! of controls, and jobs. States, logs and stops go through one worker, one at a time. Changes
//! don't wait for it: they go straight to one `duo controls` that stays open. The phone's words
//! are checked against fixed lists before they reach `duo` (never a shell).

use lane::Conn;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// How often the state is asked for while a phone watches, and with every reading, which costs more.
const EVERY: Duration = Duration::from_secs(2);
const EVERY_FULL: Duration = Duration::from_secs(3);
/// Jobs that ended, kept per computer.
const RECENT: usize = 6;
/// The end of a job's log that the phone gets.
const LOG_LINES: usize = 80;
const LOG_BYTES: usize = 6000;
/// Quiet after the last change before the state is asked for again.
const SETTLED: Duration = Duration::from_millis(300);
/// A change with no answer for this long is given up.
const UNANSWERED: Duration = Duration::from_secs(8);
/// How long `duo controls` stays open once no phone watches.
const LINGER: Duration = Duration::from_secs(60);
/// How old a state may be that a page starts with, until the fresh one comes.
const LAST: Duration = Duration::from_secs(600);

#[derive(Default)]
struct Work {
    stops: Vec<String>,
    /// (client, job id)
    logs: Vec<(u64, String)>,
    /// Ask for the state now, not at the next tick.
    fresh: bool,
    /// Ask for it once though nobody watches yet.
    warm: bool,
}

/// The newest value asked of one control, and what is known about it.
struct Change {
    set: [String; 3],
    /// Values sent and not known to be over. `duo` answers only those it made: a value replaced
    /// by a newer one gets no answer, but the newest always does.
    waiting: u32,
    failed: bool,
    /// When it was last asked or answered.
    at: Instant,
}

#[derive(Default)]
struct Changes(Vec<Change>);

impl Changes {
    fn asked(&mut self, set: [String; 3]) {
        let at = Instant::now();
        match self.0.iter_mut().find(|c| c.set[..2] == set[..2]) {
            Some(c) => (c.set, c.waiting, c.failed, c.at) = (set, c.waiting + 1, false, at),
            None => self.0.push(Change { set, waiting: 1, failed: false, at }),
        }
    }

    /// Whether this answers the newest value of that control.
    fn answered(&mut self, who: &str, what: &str, ok: bool) -> bool {
        let Some(c) = self.0.iter_mut().find(|c| c.set[0] == who && c.set[1] == what) else { return true };
        // Every media press is answered. Of other values only the one being made and the newest are left.
        c.waiting = if what == "media" { c.waiting.saturating_sub(1) } else { c.waiting.min(2).saturating_sub(1) };
        (c.failed, c.at) = (!ok, Instant::now());
        c.waiting == 0
    }

    /// Nothing more will be answered: the changes still waiting have failed.
    fn give_up(&mut self) -> Vec<[String; 3]> {
        self.0.iter_mut().filter(|c| c.waiting > 0).map(|c| { (c.waiting, c.failed, c.at) = (0, true, Instant::now()); c.set.clone() }).collect()
    }

    /// How long until the changes have settled; zero when they have.
    fn unsettled(&self) -> Duration {
        self.0.iter().map(|c| if c.waiting > 0 { UNANSWERED } else { SETTLED }.saturating_sub(c.at.elapsed())).max().unwrap_or_default()
    }

    /// A state read since `began` may have looked before a later change was made: it gets the values asked for.
    fn put_in(&mut self, state: &mut Value, began: Instant) {
        self.0.retain(|c| c.at >= began || (c.waiting > 0 && c.at.elapsed() < UNANSWERED));
        self.patch(state, began);
    }

    fn patch(&self, state: &mut Value, began: Instant) {
        for c in self.0.iter().filter(|c| !c.failed && (c.at >= began || c.waiting > 0)) {
            let [who, what, value] = &c.set;
            for m in state["machines"].as_array_mut().into_iter().flatten().filter(|m| who == "both" || m["name"] == who.as_str()) {
                if let Some(now) = m.get_mut("settings").and_then(|s| s.get_mut(what)) {
                    *now = value.parse::<u32>().map_or_else(|_| value.as_str().into(), Value::from);
                }
            }
        }
    }
}

struct Watcher {
    client: u64,
    conn: Arc<Conn>,
    /// It wants every reading.
    full: bool,
}

/// The open `duo controls`: `WHO WHAT VALUE` lines in, `WHO WHAT ok|no` out.
struct Open {
    /// Which one this is, counted from the server's start.
    number: u64,
    child: Child,
    ask: ChildStdin,
}

#[derive(Default)]
pub struct System {
    watchers: Mutex<Vec<Watcher>>,
    controls: Mutex<Option<Open>>,
    opened: AtomicU64,
    changes: Mutex<Changes>,
    work: Mutex<Work>,
    wake: Condvar,
    /// Jobs in the last state: (id, still running or waiting).
    jobs: Mutex<Vec<(String, bool)>>,
    /// The last state read, and when that began.
    last: Mutex<Option<(Value, Instant)>>,
}

impl System {
    /// One line from a phone. Returns false when it is not a system verb.
    pub fn take(self: &Arc<Self>, client: u64, conn: &Arc<Conn>, line: &str) -> bool {
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        match words.as_slice() {
            ["W", how @ ("1" | "2")] => {
                let full = *how == "2";
                let mut list = self.watchers.lock().unwrap();
                if let Some(w) = list.iter_mut().find(|w| w.client == client) {
                    w.full = full;
                } else {
                    // What was last read shows at once; a fresh state is on its way.
                    if let Some(last) = self.last(LAST) { conn.say(last); }
                    list.push(Watcher { client, conn: conn.clone(), full });
                }
                drop(list);
                self.ask(|w| w.fresh = true);
                self.open(&mut self.controls.lock().unwrap());
            }
            ["W", "0"] => self.leave(client),
            ["C", who, what, value] => {
                if let Some(set) = control(who, what, value) { self.change(set); }
            }
            ["X", id] if self.known(id, true) => {
                let id = (*id).to_owned();
                self.ask(|w| if !w.stops.contains(&id) { w.stops.push(id) });
            }
            ["G", id] if self.known(id, false) => {
                let id = (*id).to_owned();
                self.ask(|w| { w.logs.retain(|(c, _)| *c != client); w.logs.push((client, id)) });
            }
            ["W" | "C" | "X" | "G", ..] => {}
            _ => return false,
        }
        true
    }

    pub fn leave(&self, client: u64) {
        self.watchers.lock().unwrap().retain(|w| w.client != client);
    }

    /// Hands a change to `duo controls` at once.
    fn change(self: &Arc<Self>, set: [String; 3]) {
        let line = format!("{}\n", set.join(" "));
        let mut controls = self.controls.lock().unwrap();
        let mut lost = Vec::new();
        for again in [true, false] {
            self.open(&mut controls);
            // Held while writing, so the answer can't come before the change is noted.
            let mut changes = self.changes.lock().unwrap();
            if controls.as_mut().is_some_and(|open| open.ask.write_all(line.as_bytes()).is_ok()) { changes.asked(set); break; }
            lost.extend(changes.give_up());
            drop(changes);
            close(&mut controls);
            if !again { lost.push(set); break; }
        }
        drop(controls);
        self.failed(lost);
    }

    fn failed(&self, lost: Vec<[String; 3]>) {
        if lost.is_empty() { return; }
        for [who, what, _] in lost { self.send(&format!("R {who} {what} no"), None); }
        self.ask(|w| w.fresh = true);
    }

    /// Starts `duo controls` unless it is open. A thread passes its answers on until it ends.
    fn open(self: &Arc<Self>, controls: &mut Option<Open>) {
        if controls.as_mut().is_some_and(|o| matches!(o.child.try_wait(), Ok(None))) { return; }
        close(controls);
        let Ok(mut child) = Command::new("duo").arg("controls").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return };
        let (Some(ask), Some(answers)) = (child.stdin.take(), child.stdout.take()) else { return };
        let number = self.opened.fetch_add(1, Ordering::Relaxed);
        *controls = Some(Open { number, child, ask });
        let (system, began) = (Arc::clone(self), Instant::now());
        std::thread::spawn(move || {
            for line in BufReader::new(answers).lines().map_while(Result::ok) {
                let mut words = line.split(' ');
                if let (Some(who), Some(what), Some(ok)) = (words.next(), words.next(), words.next()) { system.answer(who, what, ok == "ok"); }
            }
            // It ended by itself. What it still had to do is asked once more of a new one, except a media
            // press, which may have been made: a second one would undo it. One that ends at once is broken.
            let mut controls = system.controls.lock().unwrap();
            if controls.as_ref().is_none_or(|o| o.number != number) { return; }
            close(&mut controls);
            let works = began.elapsed() > Duration::from_secs(2);
            if works && system.watched().is_some() { system.open(&mut controls); }
            let lost = system.changes.lock().unwrap().give_up();
            drop(controls);
            let (again, lost): (Vec<_>, Vec<_>) = lost.into_iter().partition(|set| works && set[1] != "media");
            system.failed(lost);
            for set in again { system.change(set); }
        });
    }

    fn answer(&self, who: &str, what: &str, ok: bool) {
        if self.changes.lock().unwrap().answered(who, what, ok) {
            self.send(&format!("R {who} {what} {}", if ok { "ok" } else { "no" }), None);
            self.ask(|w| w.fresh = true);
        }
    }

    /// The last state, if it is younger than `age`, with the changes made since.
    fn last(&self, age: Duration) -> Option<String> {
        let mut last = self.last.lock().unwrap();
        let (state, read) = last.as_mut().filter(|l| l.1.elapsed() < age)?;
        self.changes.lock().unwrap().patch(state, *read);
        Some(format!("D {state}"))
    }

    /// A phone connected: reads the state, so that a page it opens has one.
    pub fn warm(&self) { if self.last(EVERY_FULL).is_none() { self.ask(|w| w.warm = true); } }

    fn ask(&self, f: impl FnOnce(&mut Work)) {
        f(&mut self.work.lock().unwrap());
        self.wake.notify_one();
    }

    /// A job the last state listed; `active` asks for one that is still running or waiting.
    fn known(&self, id: &str, active: bool) -> bool {
        id.len() <= 48
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
            && self.jobs.lock().unwrap().iter().any(|(j, running)| j == id && (*running || !active))
    }

    /// How often to ask, and whether for every reading; None while nobody watches.
    fn watched(&self) -> Option<(Duration, bool)> {
        let list = self.watchers.lock().unwrap();
        let full = list.iter().any(|w| w.full);
        (!list.is_empty()).then_some((if full { EVERY_FULL } else { EVERY }, full))
    }

    fn send(&self, line: &str, only: Option<u64>) {
        self.watchers.lock().unwrap().retain(|w| only.is_some_and(|o| o != w.client) || w.conn.say(line));
    }

    /// The worker: one `duo` call at a time, the state every few seconds while watched and once after the last change.
    pub fn run(&self) {
        let mut asked = Instant::now() - EVERY;
        let mut seen = Instant::now();
        loop {
            enum Task { Stop(String), Log(u64, String), State(bool), Close }
            let task = {
                let mut w = self.work.lock().unwrap();
                loop {
                    if let Some(id) = w.stops.pop() { break Task::Stop(id); }
                    if let Some((c, id)) = w.logs.pop() { break Task::Log(c, id); }
                    if std::mem::take(&mut w.warm) && self.watched().is_none() { break Task::State(true); }
                    let watched = self.watched();
                    let wait = if let Some((every, full)) = watched {
                        seen = Instant::now();
                        let due = every.saturating_sub(asked.elapsed());
                        let wait = if w.fresh { due.min(self.changes.lock().unwrap().unsettled()) } else { due };
                        if wait.is_zero() { w.fresh = false; break Task::State(full); }
                        wait
                    } else if self.controls.lock().unwrap().is_some() {
                        let left = LINGER.saturating_sub(seen.elapsed());
                        if left.is_zero() { break Task::Close; }
                        left
                    } else { Duration::from_secs(3600) };
                    w = self.wake.wait_timeout(w, wait).unwrap().0;
                }
            };
            match task {
                Task::Close => close(&mut self.controls.lock().unwrap()),
                Task::Stop(id) => {
                    let ok = duo(&["stop", &id], Duration::from_secs(15)).is_some();
                    self.send(&format!("K {id} {}", if ok { "ok" } else { "no" }), None);
                    self.work.lock().unwrap().fresh = true;
                }
                Task::Log(client, id) => {
                    let log = duo(&["log", &id], Duration::from_secs(8)).map(|out| tail(&out)).unwrap_or_default();
                    self.send(&format!("O {}", json!({ "id": id, "log": log })), Some(client));
                }
                Task::State(full) => {
                    asked = Instant::now();
                    let read = |args: &[&str]| duo(args, Duration::from_secs(20)).and_then(|o| serde_json::from_str::<Value>(&o).ok());
                    // An older duo doesn't know `--full`.
                    let state = if full { read(&["status", "--json", "--full"]) } else { None };
                    match state.or_else(|| read(&["status", "--json"])) {
                        Some(mut state) => {
                            *self.jobs.lock().unwrap() = job_ids(&state);
                            trim(&mut state);
                            self.changes.lock().unwrap().put_in(&mut state, asked);
                            state["full"] = full.into();
                            self.send(&format!("D {state}"), None);
                            *self.last.lock().unwrap() = Some((state, asked));
                        }
                        None => self.send("E duo didn't answer", None),
                    }
                }
            }
        }
    }
}

/// Ends `duo controls`: it stops when its input closes, and is waited for elsewhere.
fn close(controls: &mut Option<Open>) {
    if let Some(Open { mut child, ask, .. }) = controls.take() {
        drop(ask);
        std::thread::spawn(move || child.wait());
    }
}

/// The phone's control, checked word by word: a `WHO WHAT VALUE` line for `duo controls`.
fn control(who: &str, what: &str, value: &str) -> Option<[String; 3]> {
    if !["omace", "acephos", "both"].contains(&who) { return None; }
    let number = |low: u32| value.len() <= 3 && value.parse::<u32>().is_ok_and(|n| (low..=100).contains(&n));
    let fits = match what {
        "volume" | "fans" => number(0),
        "brightness" => number(1),
        "mute" | "screen" => matches!(value, "on" | "off"),
        "laptop-screen" => who == "acephos" && matches!(value, "on" | "off"),
        "media" => matches!(value, "play-pause" | "next" | "previous"),
        _ => false,
    };
    fits.then(|| [who.to_owned(), what.to_owned(), value.to_owned()])
}

/// Runs `duo` with these arguments; its output when it succeeds in time.
fn duo(args: &[&str], limit: Duration) -> Option<String> {
    let mut child = Command::new("duo").args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || { let mut s = String::new(); let _ = out.read_to_string(&mut s); s });
    let started = Instant::now();
    let status = loop {
        if let Ok(Some(status)) = child.try_wait() { break Some(status); }
        if started.elapsed() > limit { let _ = child.kill(); let _ = child.wait(); break None; }
        std::thread::sleep(Duration::from_millis(20));
    };
    let text = reader.join().unwrap_or_default();
    status.filter(|s| s.success()).map(|_| text)
}

fn job_ids(state: &Value) -> Vec<(String, bool)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for m in state["machines"].as_array().into_iter().flatten() {
        for (list, running) in [("jobs", true), ("recent", false)] {
            for j in m[list].as_array().into_iter().flatten() {
                if let Some(id) = j["id"].as_str() && seen.insert(id.to_owned()) {
                    out.push((id.to_owned(), running));
                }
            }
        }
    }
    out
}

/// Only what the phone shows.
fn trim(state: &mut Value) {
    if let Some(o) = state.as_object_mut() { o.remove("devices"); }
    for m in state["machines"].as_array_mut().into_iter().flatten() {
        let Some(m) = m.as_object_mut() else { continue };
        for k in ["about", "projects", "slots"] { m.remove(k); }
        if let Some(recent) = m.get_mut("recent").and_then(Value::as_array_mut) {
            let extra = recent.len().saturating_sub(RECENT);
            recent.drain(..extra);
        }
        for list in ["jobs", "recent"] {
            for j in m.get_mut(list).and_then(Value::as_array_mut).into_iter().flatten() {
                let Some(j) = j.as_object_mut() else { continue };
                j.remove("project");
                if let Some(cmd) = j.get_mut("cmd") && let Some(s) = cmd.as_str() && s.chars().count() > 160 {
                    *cmd = Value::String(s.chars().take(160).collect::<String>() + "…");
                }
            }
        }
    }
}

/// The end of a log, as plain text: no colour codes, and a line redrawn in place shows only its last drawing.
fn tail(log: &str) -> String {
    let clean = strip_escapes(log);
    let lines: Vec<&str> = clean.lines().map(|l| l.trim_end_matches('\r').rsplit('\r').next().unwrap_or_default()).collect();
    let mut out = lines[lines.len().saturating_sub(LOG_LINES)..].join("\n");
    if out.len() > LOG_BYTES {
        let mut cut = out.len() - LOG_BYTES;
        while !out.is_char_boundary(cut) { cut += 1; }
        out = out[cut..].to_owned();
    }
    out
}

fn strip_escapes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => {
                if chars.peek() == Some(&'[') {
                    chars.next();
                    while let Some(n) = chars.next() { if ('@'..='~').contains(&n) { break; } }
                }
            }
            '\n' | '\r' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fixed_words_become_controls() {
        assert!(control("both", "volume", "40").is_some());
        assert!(control("acephos", "brightness", "1").is_some());
        assert!(control("omace", "media", "next").is_some());
        for (who, value) in [("omace", "0"), ("acephos", "50"), ("both", "100")] { assert!(control(who, "fans", value).is_some()); }
        for value in ["on", "off"] { assert!(control("acephos", "laptop-screen", value).is_some()); }
        for (who, what, value) in [
            ("omace", "laptop-screen", "off"), ("both", "laptop-screen", "off"), ("acephos", "laptop-screen", "toggle"),
            ("omace", "volume", "101"), ("omace", "volume", "-1"), ("omace", "volume", "4O"), ("omace", "brightness", "0"),
            ("omace", "fans", "101"), ("omace", "fans", "-1"), ("omace", "fans", "max"), ("omace", "fans", "7.5"),
            ("omace", "mute", "yes"), ("omace", "wall", "restart"), ("omace", "power", "off"), ("everyone", "volume", "4"),
            ("omace", "volume", "0040"), ("omace;rm", "volume", "4"), ("omace", "media", "next;ls"),
        ] {
            assert!(control(who, what, value).is_none(), "{who} {what} {value}");
        }
    }

    #[test]
    fn a_state_never_undoes_a_later_change() {
        let set = |v: &str| ["both", "fans", v].map(str::to_owned);
        let state = || json!({"machines": [{"name": "omace", "settings": {"fans": 100, "volume": 50}}, {"name": "acephos", "settings": {"fans": 100}}, {"name": "x", "settings": {}}]});
        let mut c = Changes::default();
        let began = Instant::now();
        for v in ["10", "20", "30"] { c.asked(set(v)); }
        // 10 was being made, 20 was replaced and has no answer, 30 is the newest.
        assert!(!c.answered("both", "fans", true) && c.unsettled() > SETTLED);
        assert!(c.answered("both", "fans", true) && c.unsettled() <= SETTLED);
        let mut s = state();
        c.put_in(&mut s, began);
        assert_eq!((&s["machines"][0]["settings"], &s["machines"][1]["settings"]["fans"]), (&json!({"fans": 30, "volume": 50}), &json!(30)));
        assert_eq!(s["machines"][2]["settings"], json!({}));
        // One read after the change is right as it is.
        std::thread::sleep(Duration::from_millis(2));
        let mut s = state();
        c.put_in(&mut s, Instant::now());
        assert_eq!(s, state());
        assert!(c.0.is_empty() && c.unsettled().is_zero());
        // A change that failed shows what the computer says.
        c.asked(set("40"));
        assert!(c.answered("both", "fans", false));
        c.put_in(&mut s, began);
        assert_eq!(s, state());
    }

    #[test]
    fn every_media_press_is_answered() {
        let mut c = Changes::default();
        for _ in 0..3 { c.asked(["omace", "media", "next"].map(str::to_owned)); }
        assert_eq!([0; 3].map(|_| c.answered("omace", "media", true)), [false, false, true]);
    }

    #[test]
    fn logs_lose_colours_and_redraws() {
        assert_eq!(tail("a\r\n\u{1b}[32mok\u{1b}[0m\n10%\r50%\r100%\ndone"), "a\nok\n100%\ndone");
    }

    #[test]
    fn the_state_keeps_what_the_phone_shows() {
        let mut v = json!({"devices": [], "machines": [{"name": "omace", "about": "x", "slots": {}, "projects": [],
            "jobs": [{"id": "a", "project": "p", "cmd": "x".repeat(300)}], "recent": (0..9).map(|i| json!({"id": i.to_string()})).collect::<Vec<_>>()}]});
        assert_eq!(job_ids(&v).len(), 10);
        trim(&mut v);
        let m = &v["machines"][0];
        assert!(v.get("devices").is_none() && m.get("about").is_none() && m["jobs"][0].get("project").is_none());
        assert_eq!(m["recent"].as_array().unwrap().len(), RECENT);
        assert_eq!(m["jobs"][0]["cmd"].as_str().unwrap().chars().count(), 161);
    }
}
