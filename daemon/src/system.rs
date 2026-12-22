//! Both computers through `duo`: their state while a phone has a system page open, a fixed set
//! of controls, and jobs. Every call goes through one worker, one at a time, and the phone's
//! words are checked against fixed lists before they become arguments (never a shell).

use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// How often the state is asked for while a phone watches, and with every reading, which costs more.
const EVERY: Duration = Duration::from_secs(2);
const EVERY_FULL: Duration = Duration::from_secs(3);
/// Jobs that ended, kept per computer.
const RECENT: usize = 6;
/// The end of a job's log that the phone gets.
const LOG_LINES: usize = 80;
const LOG_BYTES: usize = 6000;

#[derive(Default)]
struct Work {
    /// `duo set` asks, the latest per computer and control (except media, where every press counts).
    sets: Vec<[String; 3]>,
    stops: Vec<String>,
    /// (client, job id)
    logs: Vec<(u64, String)>,
    /// Ask for the state now, not at the next tick.
    fresh: bool,
}

#[derive(Default)]
pub struct System {
    /// (client, its stream, whether it wants every reading)
    watchers: Mutex<Vec<(u64, TcpStream, bool)>>,
    work: Mutex<Work>,
    wake: Condvar,
    /// Jobs in the last state: (id, still running or waiting).
    jobs: Mutex<Vec<(String, bool)>>,
}

impl System {
    /// One line from a phone. Returns false when it is not a system verb.
    pub fn take(&self, client: u64, stream: &TcpStream, line: &str) -> bool {
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        match words.as_slice() {
            ["W", how @ ("1" | "2")] => {
                if let Ok(w) = stream.try_clone() {
                    let mut list = self.watchers.lock().unwrap();
                    list.retain(|(id, ..)| *id != client);
                    list.push((client, w, *how == "2"));
                }
                self.ask(|w| w.fresh = true);
            }
            ["W", "0"] => self.leave(client),
            ["C", who, what, value] => {
                if let Some(set) = control(who, what, value) {
                    self.ask(|w| {
                        if set[1] != "media" { w.sets.retain(|s| s[..2] != set[..2]); }
                        w.sets.push(set);
                    });
                }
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
        self.watchers.lock().unwrap().retain(|(id, ..)| *id != client);
    }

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
        let full = list.iter().any(|w| w.2);
        (!list.is_empty()).then_some((if full { EVERY_FULL } else { EVERY }, full))
    }

    fn send(&self, line: &str, only: Option<u64>) {
        let mut list = self.watchers.lock().unwrap();
        list.retain_mut(|(id, s, _)| only.is_some_and(|o| o != *id) || s.write_all(line.as_bytes()).is_ok());
    }

    /// The worker: one `duo` call at a time, controls first, the state every few seconds while watched.
    pub fn run(&self) {
        let mut asked = Instant::now() - EVERY;
        loop {
            enum Task { Set([String; 3]), Stop(String), Log(u64, String), State(bool) }
            let task = {
                let mut w = self.work.lock().unwrap();
                loop {
                    if !w.sets.is_empty() { break Task::Set(w.sets.remove(0)); }
                    if let Some(id) = w.stops.pop() { break Task::Stop(id); }
                    if let Some((c, id)) = w.logs.pop() { break Task::Log(c, id); }
                    let watched = self.watched();
                    if let Some((every, full)) = watched && (w.fresh || asked.elapsed() >= every) { w.fresh = false; break Task::State(full); }
                    let wait = watched.map_or(Duration::from_secs(3600), |(every, _)| every.saturating_sub(asked.elapsed()));
                    w = self.wake.wait_timeout(w, wait).unwrap().0;
                }
            };
            match task {
                Task::Set([who, what, value]) => {
                    let ok = duo(&["set", &who, &what, &value], Duration::from_secs(10)).is_some();
                    self.send(&format!("R {who} {what} {}\n", if ok { "ok" } else { "no" }), None);
                    self.work.lock().unwrap().fresh = true;
                }
                Task::Stop(id) => {
                    let ok = duo(&["stop", &id], Duration::from_secs(15)).is_some();
                    self.send(&format!("K {id} {}\n", if ok { "ok" } else { "no" }), None);
                    self.work.lock().unwrap().fresh = true;
                }
                Task::Log(client, id) => {
                    let log = duo(&["log", &id], Duration::from_secs(8)).map(|out| tail(&out)).unwrap_or_default();
                    self.send(&format!("O {}\n", json!({ "id": id, "log": log })), Some(client));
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
                            state["full"] = full.into();
                            self.send(&format!("D {state}\n"), None);
                        }
                        None => self.send("E duo didn't answer\n", None),
                    }
                }
            }
        }
    }
}

/// The phone's control, checked word by word: `duo set WHO WHAT VALUE`.
fn control(who: &str, what: &str, value: &str) -> Option<[String; 3]> {
    if !["omace", "acephos", "both"].contains(&who) { return None; }
    let number = |low: u32| value.len() <= 3 && value.parse::<u32>().is_ok_and(|n| (low..=100).contains(&n));
    let fits = match what {
        "volume" => number(0),
        "brightness" => number(1),
        "mute" | "screen" => matches!(value, "on" | "off"),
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
        for (who, what, value) in [
            ("omace", "volume", "101"), ("omace", "volume", "-1"), ("omace", "volume", "4O"), ("omace", "brightness", "0"),
            ("omace", "mute", "yes"), ("omace", "wall", "restart"), ("omace", "power", "off"), ("everyone", "volume", "4"),
            ("omace", "volume", "0040"), ("omace;rm", "volume", "4"), ("omace", "media", "next;ls"),
        ] {
            assert!(control(who, what, value).is_none(), "{who} {what} {value}");
        }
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
