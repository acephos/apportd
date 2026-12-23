//! Machines, Controls and Jobs: both computers through `duo`, by way of apportd-server.
//! The server sends the state every two seconds while one of these pages is open.
//!
//! A change shows at once and goes out while the finger still moves. Its value stays on screen
//! until a state read after it was made arrives, so an older state can't move a bar back; one that
//! wasn't made, or got no answer, says so and the bar goes to what the computer has.

use super::machines::{Look, Section, needs, plain_sections, sections};
use super::ui::*;
use super::*;
use rune::{Align, Drag, Icon, Phase, ScrollSpec, Spring, WakeKey, icon};
use serde_json::Value;
use std::time::{Duration, Instant};

pub static IC_MACHINES: Icon = Icon {
    name: "app-machines",
    view: 256.0,
    body: r##"<rect x="20" y="52" width="104" height="80" rx="14" fill="none" stroke="currentColor" stroke-width="18"/><rect x="138" y="76" width="98" height="104" rx="14" fill="none" stroke="currentColor" stroke-width="18"/><path d="M72,132 L72,176 M44,188 L100,188 M168,148 L206,148" stroke="currentColor" stroke-width="18" stroke-linecap="round"/>"##,
};
pub static IC_CONTROLS: Icon = Icon {
    name: "app-controls",
    view: 256.0,
    body: r##"<path d="M40,76 L216,76 M40,128 L216,128 M40,180 L216,180" stroke="currentColor" stroke-width="18" stroke-linecap="round"/><circle cx="92" cy="76" r="22" fill="currentColor"/><circle cx="168" cy="128" r="22" fill="currentColor"/><circle cx="116" cy="180" r="22" fill="currentColor"/>"##,
};
pub static IC_JOBS: Icon = Icon {
    name: "app-jobs",
    view: 256.0,
    body: r##"<rect x="36" y="36" width="184" height="52" rx="14" fill="none" stroke="currentColor" stroke-width="18"/><rect x="36" y="112" width="184" height="52" rx="14" fill="none" stroke="currentColor" stroke-width="18"/><path d="M48,204 L208,204" stroke="currentColor" stroke-width="18" stroke-linecap="round"/>"##,
};
static IC_PREV: Icon = Icon {
    name: "media-previous",
    view: 256.0,
    body: r##"<rect x="48" y="56" width="26" height="144" rx="10" fill="currentColor"/><path d="M204,66 L204,190 A12,12 0 0,1 185,200 L96,138 A12,12 0 0,1 96,118 L185,56 A12,12 0 0,1 204,66 Z" fill="currentColor"/>"##,
};
static IC_NEXT: Icon = Icon {
    name: "media-next",
    view: 256.0,
    body: r##"<rect x="182" y="56" width="26" height="144" rx="10" fill="currentColor"/><path d="M52,66 L52,190 A12,12 0 0,0 71,200 L160,138 A12,12 0 0,0 160,118 L71,56 A12,12 0 0,0 52,66 Z" fill="currentColor"/>"##,
};
static IC_PLAY_PAUSE: Icon = Icon {
    name: "media-play-pause",
    view: 256.0,
    body: r##"<path d="M28,70 L28,186 A12,12 0 0,0 47,196 L128,138 A12,12 0 0,0 128,118 L47,60 A12,12 0 0,0 28,70 Z" fill="currentColor"/><rect x="158" y="64" width="26" height="128" rx="10" fill="currentColor"/><rect x="204" y="64" width="26" height="128" rx="10" fill="currentColor"/>"##,
};
#[derive(Clone, Default)]
pub struct Job {
    pub id: String,
    pub name: String,
    pub cmd: String,
    pub state: String,
    pub code: Option<i64>,
    pub from: String,
    pub on: String,
    pub cores: u32,
    pub mem: f32,
    pub gpu: bool,
    pub made: f64,
    pub began: Option<f64>,
    pub ended: Option<f64>,
}

#[derive(Clone, Default)]
pub struct Machine {
    pub name: String,
    pub online: bool,
    pub why: String,
    /// Every reading, for the Machines page; empty while another page asks.
    pub sections: Vec<Section>,
    /// Whether duo said which readings are wrong; an older one doesn't.
    pub judged: bool,
    pub chats: Vec<String>,
    /// volume, mute, screen, brightness, as the computer reports them ("60", "off", ...).
    pub settings: Vec<(String, String)>,
    pub jobs: Vec<Job>,
    pub recent: Vec<Job>,
}

impl Machine {
    pub fn section(&self, id: &str) -> Option<&Section> { self.sections.iter().find(|s| s.id == id) }

    /// What says at a glance how it is: its processor, best graphics, memory and main disk.
    pub fn glanced(&self) -> impl Iterator<Item = &Section> {
        let disk = self.sections.iter().find(|s| s.id.starts_with("disk"));
        [self.section("processor"), self.section("dgpu").or_else(|| self.section("igpu")), self.section("memory"), disk].into_iter().flatten()
    }
}

/// The state both computers last reported.
pub struct Snapshot {
    pub machines: Vec<Machine>,
    /// The server's clock when it asked, and when the phone got it.
    pub at: f64,
    pub got: Instant,
}

impl Snapshot {
    /// The server's clock now.
    pub fn now(&self) -> f64 { self.at + self.got.elapsed().as_secs_f64() }
    pub fn machine(&self, name: &str) -> Option<&Machine> { self.machines.iter().find(|m| m.name == name) }
}

pub fn parse(text: &str) -> Option<Snapshot> {
    let v: Value = serde_json::from_str(text).ok()?;
    let f = |v: &Value| v.as_f64().map(|n| n as f32);
    let s = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let job = |j: &Value| Job {
        id: s(&j["id"]), name: s(&j["name"]), cmd: s(&j["cmd"]), state: s(&j["state"]), code: j["code"].as_i64(),
        from: s(&j["from"]), on: s(&j["on"]), cores: j["cores"].as_u64().unwrap_or(0) as u32, mem: f(&j["mem"]).unwrap_or(0.0),
        gpu: j["gpu"].as_bool().unwrap_or(false), made: j["made"].as_f64().unwrap_or(0.0), began: j["began"].as_f64(), ended: j["ended"].as_f64(),
    };
    let full = v["full"] == true;
    let machines = v["machines"].as_array()?.iter().map(|m| Machine {
        name: s(&m["name"]),
        online: m["online"].as_bool().unwrap_or(false),
        why: s(&m["why"]),
        sections: if !full || m["online"] != true { Vec::new() } else if m["vitals"].is_array() { sections(&m["vitals"]) } else { plain_sections(m) },
        judged: m["vitals"].is_array(),
        chats: m["chats"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_owned)).collect(),
        settings: m["settings"].as_object().into_iter().flatten()
            .map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_owned))).collect(),
        jobs: m["jobs"].as_array().into_iter().flatten().map(job).collect(),
        recent: m["recent"].as_array().into_iter().flatten().map(job).collect(),
    }).collect();
    Some(Snapshot { machines, at: v["at"].as_f64().unwrap_or(0.0), got: Instant::now() })
}

/// The least time between two values of a bar being dragged: about a frame.
const PACE: Duration = Duration::from_millis(16);
/// A change with no answer for this long has failed.
pub const ANSWER: Duration = Duration::from_secs(8);
/// How long a failure stays on screen.
const FAILURE: Duration = Duration::from_secs(5);
/// The timer `pace_changes` runs on.
const CHANGES: WakeKey = WakeKey::new(0x6368_616e_6765);

/// A change shown at once and kept until the computer reports it.
pub struct Pending {
    pub who: String,
    pub what: &'static str,
    pub value: String,
    pub sent: Instant,
    pub done: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Target {
    #[default]
    Omace,
    Acephos,
    Both,
}

impl Target {
    fn word(self) -> &'static str {
        match self { Self::Omace => "omace", Self::Acephos => "acephos", Self::Both => "both" }
    }
}

#[derive(Default)]
pub struct SysState {
    pub snap: Option<Snapshot>,
    pub trouble: Option<String>,
    /// What the server is sending this phone: nothing, the state, or the state with every reading.
    pub watching: u8,
    pub look: Look,
    pub target: Target,
    pub pending: Vec<Pending>,
    /// A slider being dragged: (what, value when the finger went down).
    pub sliding: Option<(&'static str, f32)>,
    /// The newest value of the bar being dragged while it waits for its turn, and when the last one went out.
    unsent: Option<String>,
    paced: Option<Instant>,
    /// What couldn't be changed, and when that was known.
    failed: Option<(String, Instant)>,
    /// The job page, its log, and whether a stop is being asked about or was sent.
    pub job: Option<String>,
    pub log: Option<(String, String)>,
    pub log_asked: bool,
    pub confirm: bool,
    pub stopping: Option<String>,
}

impl SysState {
    /// A setting as it will be: the newest change not yet reported, else what the computer said.
    pub fn shown(&self, machine: &str, what: &str) -> Option<String> {
        self.pending.iter().rev().find(|p| p.what == what && (p.who == machine || p.who == "both")).map(|p| p.value.clone())
            .or_else(|| self.snap.as_ref()?.machine(machine)?.settings.iter().find(|(k, _)| k == what).map(|(_, v)| v.clone()))
    }

    pub fn online(&self, machine: &str) -> bool {
        self.snap.as_ref().and_then(|s| s.machine(machine)).is_some_and(|m| m.online)
    }

    /// The chosen computers whose fans can be set.
    fn fans(&self) -> Vec<&'static str> {
        let can = |name: &&str| self.snap.as_ref().and_then(|s| s.machine(name)).is_some_and(|m| m.online && m.settings.iter().any(|(k, _)| k == "fans"));
        let chosen: &[&'static str] = match self.target { Target::Omace => &["omace"], Target::Acephos => &["acephos"], Target::Both => &["omace", "acephos"] };
        chosen.iter().copied().filter(can).collect()
    }

    /// The machine whose settings the Controls page shows.
    fn showing(&self) -> &'static str { if self.target == Target::Acephos { "acephos" } else { "omace" } }

    /// The newest snapshot replaces the old; changes the computers have made are now in it.
    pub fn take(&mut self, mut snap: Snapshot) {
        if snap.machines.iter().any(|m| !m.sections.is_empty()) {
            self.look.take(&snap.machines, snap.got);
        } else {
            // Another page asked: what Machines last showed stays until it is open again.
            for m in snap.machines.iter_mut().filter(|m| m.online) {
                if let Some(was) = self.snap.as_mut().and_then(|s| s.machines.iter_mut().find(|w| w.name == m.name)) {
                    (m.sections, m.judged) = (std::mem::take(&mut was.sections), was.judged);
                }
            }
        }
        // The answer to an earlier value may cross the newest one on its way, hence the half second.
        self.pending.retain(|p| !p.done || p.sent.elapsed() < Duration::from_millis(500) || self.sliding.is_some_and(|(w, _)| w == p.what));
        self.snap = Some(snap);
        self.trouble = None;
        if let Some(id) = &self.stopping && !self.job_by_id(id).is_some_and(|j| active(&j.state)) { self.stopping = None; }
    }

    /// The newest change to a control was made or not. Returns whether there is something new to show.
    pub fn done(&mut self, who: &str, what: &str, ok: bool) -> bool {
        for p in self.pending.iter_mut().filter(|p| p.who == who && p.what == what) { p.done = true; }
        if !ok {
            let off = self.pending.iter().any(|p| p.what == what && p.value == "off");
            self.fail(who, what);
            if what == "laptop-screen" && off { self.failed = Some(("Laptop screen stays on: no other screen is connected".into(), Instant::now())); }
        }
        !ok
    }

    fn fail(&mut self, who: &str, what: &str) {
        if self.sliding.is_none_or(|(w, _)| w != what) { self.pending.retain(|p| !(p.who == who && p.what == what)); }
        let thing = match what { "volume" => "Volume", "mute" => "Mute", "screen" => "Screen", "laptop-screen" => "Laptop screen", "brightness" => "Brightness", "fans" => "Fans", _ => "Media" };
        let place = if who == "both" { "both computers" } else { who };
        self.failed = Some((format!("{thing} didn't change on {place}"), Instant::now()));
    }

    pub fn job_by_id(&self, id: &str) -> Option<&Job> {
        self.snap.as_ref()?.machines.iter().flat_map(|m| m.jobs.iter().chain(&m.recent)).find(|j| j.id == id)
    }
}

pub fn active(state: &str) -> bool { matches!(state, "syncing" | "queued" | "cores" | "running") }

impl Apportd {
    /// Changes a setting on the chosen computer(s), showing it at once.
    pub fn sys_set(&mut self, what: &'static str, value: String, tx: &mut Tx) {
        let sys = &self.deck.sys;
        let who = match (what, sys.target) {
            ("brightness" | "laptop-screen", _) => "acephos",
            (_, Target::Both) if !sys.online("acephos") => "omace",
            (_, t) => t.word(),
        };
        // The laptop's own screen lights by itself at times: Off is sent again even when it says Off.
        if sys.shown(who, what).as_deref() == Some(value.as_str()) && !matches!(what, "media" | "laptop-screen") { return; }
        let sys = &mut self.deck.sys;
        if what != "media" {
            sys.pending.retain(|p| !(p.who == who && p.what == what));
            sys.pending.push(Pending { who: who.to_owned(), what, value: value.clone(), sent: Instant::now(), done: false });
        }
        self.change(format!("C {who} {what} {value}"), tx);
    }

    /// Sends a change at once, or in its turn while a finger drags a bar.
    fn change(&mut self, line: String, tx: &mut Tx) {
        let sys = &mut self.deck.sys;
        sys.failed = None;
        if sys.sliding.is_some() && sys.paced.is_some_and(|t| t.elapsed() < PACE) { sys.unsent = Some(line); tx.wake_after_key(CHANGES, PACE); return; }
        (sys.unsent, sys.paced) = (None, Some(Instant::now()));
        tx.wake_after_key(CHANGES, ANSWER);
        self.send(line);
    }

    /// The finger is up: what it left the bar at goes out now.
    fn let_go(&mut self, tx: &mut Tx) {
        self.deck.sys.sliding = None;
        if let Some(line) = self.deck.sys.unsent.take() { self.change(line, tx); }
    }

    /// Sends the value a dragged bar waits with when its turn has come, and gives up on changes nobody answered.
    pub fn pace_changes(&mut self, tx: &mut Tx) -> bool {
        let sys = &mut self.deck.sys;
        let (mut changed, mut next) = (false, Duration::MAX);
        if let Some(line) = sys.unsent.take() {
            let left = sys.paced.map_or(Duration::ZERO, |t| PACE.saturating_sub(t.elapsed()));
            if left.is_zero() {
                sys.paced = Some(Instant::now());
                if let Some(out) = &self.deck.out { let _ = out.send(line); }
            } else { (sys.unsent, next) = (Some(line), left); }
        }
        if let Some(p) = sys.pending.iter().find(|p| !p.done && p.sent.elapsed() >= ANSWER) {
            let (who, what) = (p.who.clone(), p.what);
            sys.fail(&who, what);
            changed = true;
        }
        for p in sys.pending.iter().filter(|p| !p.done) { next = next.min(ANSWER.saturating_sub(p.sent.elapsed())); }
        if let Some((_, at)) = sys.failed {
            let left = FAILURE.saturating_sub(at.elapsed());
            if left.is_zero() { (sys.failed, changed) = (None, true); } else { next = next.min(left); }
        }
        if next < Duration::MAX { tx.wake_after_key(CHANGES, next + Duration::from_millis(1)); }
        changed
    }

    fn set_fans(&mut self, to: u8, tx: &mut Tx) {
        let sys = &mut self.deck.sys;
        let who = match sys.fans()[..] { [] => return, [one] => one, _ => "both" };
        sys.pending.retain(|p| p.what != "fans");
        sys.pending.push(Pending { who: who.to_owned(), what: "fans", value: to.to_string(), sent: Instant::now(), done: false });
        self.change(format!("C {who} fans {to}"), tx);
    }

    fn slide_fans(&mut self, d: &Drag, tx: &mut Tx) {
        let sys = &self.deck.sys;
        let now = sys.fans().first().and_then(|m| sys.shown(m, "fans")).and_then(|v| v.parse::<f32>().ok());
        match d.phase {
            Phase::Down => self.deck.sys.sliding = now.map(|v| ("fans", v)),
            Phase::Move => if let Some(("fans", from)) = self.deck.sys.sliding && d.dx.abs() > 3.0 {
                let to = settle(from + d.dx / d.w.max(1.0) * 100.0);
                if now == Some(f32::from(to)) { return; }
                if to % 50 == 0 { tx.haptic(Haptic::Impact(ImpactStrength::Light)); }
                self.set_fans(to, tx);
            },
            Phase::Up => self.let_go(tx),
        }
    }

    pub fn send(&self, line: String) {
        if let Some(out) = &self.deck.out { let _ = out.send(line); }
    }

    pub fn open_job(&mut self, id: String, tx: &mut Tx) {
        let sys = &mut self.deck.sys;
        (sys.confirm, sys.log_asked) = (false, true);
        if sys.log.as_ref().is_none_or(|(l, _)| *l != id) { sys.log = None; }
        sys.job = Some(id.clone());
        self.send(format!("G {id}"));
        self.route = Route::Job;
        tx.instant();
    }

    fn slide(&mut self, what: &'static str, low: f32, d: &Drag, tx: &mut Tx) {
        match d.phase {
            Phase::Down => {
                let now = self.deck.sys.shown(if what == "brightness" { "acephos" } else { self.deck.sys.showing() }, what);
                self.deck.sys.sliding = now.and_then(|v| v.parse().ok()).map(|v| (what, v));
            }
            Phase::Move => if let Some((w, from)) = self.deck.sys.sliding && w == what && d.dx.abs() > 3.0 {
                let to = (from + d.dx / d.w.max(1.0) * 100.0).round().clamp(low, 100.0);
                if to == low || to == 100.0 { tx.haptic(Haptic::Impact(ImpactStrength::Light)); }
                self.sys_set(what, format!("{to}"), tx);
            },
            Phase::Up => self.let_go(tx),
        }
    }
}

/// A fan level under the finger: near Quiet, Medium or Max it is that.
fn settle(level: f32) -> u8 {
    let level = level.round().clamp(0.0, 100.0);
    [0.0, 50.0, 100.0].into_iter().find(|m| (level - m).abs() <= 4.0).unwrap_or(level) as u8
}

// ---------------------------------------------------------------- words

fn fan_words(level: f32) -> String {
    match level as u8 { 0 => "Quiet".into(), 50 => "Medium".into(), 100 => "Max".into(), n => format!("{n}%") }
}

fn span(secs: f64) -> String {
    let s = secs.max(0.0);
    if s < 10.0 { format!("{s:.1}s") } else if s < 90.0 { format!("{}s", s as u64) } else if s < 5400.0 {
        format!("{}m {}s", s as u64 / 60, s as u64 % 60)
    } else if s < 172_800.0 { format!("{}h {}m", s as u64 / 3600, s as u64 % 3600 / 60) } else { format!("{}d {}h", s as u64 / 86_400, s as u64 % 86_400 / 3600) }
}

pub fn up(secs: f64) -> String {
    let m = secs as u64 / 60;
    if m < 60 { format!("Up {m}m") } else if m < 1440 { format!("Up {}h {}m", m / 60, m % 60) } else { format!("Up {}d {}h", m / 1440, m % 1440 / 60) }
}

/// What a job is doing or how it ended, with how long.
pub fn job_words(j: &Job, now: f64) -> String {
    let ran = |end: f64| end - j.began.unwrap_or(end);
    match j.state.as_str() {
        "syncing" => format!("Sending files · {}", span(now - j.made)),
        "queued" => format!("Waiting · {}", span(now - j.made)),
        "cores" => format!("Waiting for cores · {}", span(now - j.made)),
        "running" => format!("Running · {}", span(now - j.began.unwrap_or(j.made))),
        "done" if j.code == Some(0) => format!("Done in {}", span(ran(j.ended.unwrap_or(now)))),
        "done" => format!("Failed after {} · exit {}", span(ran(j.ended.unwrap_or(now))), j.code.unwrap_or(-1)),
        "stopped" => format!("Stopped after {}", span(ran(j.ended.unwrap_or(now)))),
        "lost" => "Lost: its computer stopped tracking it".into(),
        other => { let mut w = other.to_owned(); if let Some(c) = w.get_mut(..1) { c.make_ascii_uppercase(); } w }
    }
}

pub fn gb(n: f32) -> String { if n < 10.0 { format!("{n:.1}") } else { format!("{n:.0}") } }

// ---------------------------------------------------------------- pages

pub fn top(name: impl Into<String>, back: Route, w: f32) -> El {
    row().w(w).h(52.0).items_center().gap(14.0)
        .child(glyph_on::<Apportd>(0, "sys_back", "Back", &icons::LEFT, (52.0, 52.0), move |s, tx| { s.route = back; tx.instant(); }))
        .child(title(name.into()).w(w - 66.0).truncate())
}

fn section(name: &str) -> El {
    text(name.to_uppercase()).font(TextStyle::new(12.5, 600.0).lh(16.0)).color(dim()).pl(8.0)
}

/// Until the first state arrives, or when it can't.
pub fn waiting(s: &Apportd, w: f32) -> Option<El> {
    let sys = &s.deck.sys;
    if sys.snap.is_some() { return None; }
    let words = if !s.deck.online { "Can't reach the computer".to_owned() } else { sys.trouble.clone().unwrap_or_else(|| "Asking both computers".into()) };
    Some(row().w(w).h(120.0).center().child(body(words, dim())))
}

fn page(head: El, content: El, w: f32, h: f32) -> El {
    col().w(w).h(h).gap(GAP)
        .child(head)
        .child(col().key("sys_scroll").w(w).h(h - 52.0 - GAP).scroll(ScrollSpec::default()).child(content))
}

fn slider(key: &'static str, name: &str, words: String, level: f32, w: f32, h: f32, slide: impl Fn(&mut Apportd, &Drag, &mut Tx) + 'static) -> El {
    let line = |c: Color| row().size(w, h).px(20.0).items_center().justify_between()
        .child(static_label(name.to_owned(), c)).child(static_label(words.clone(), c)).absolute(0.0, 0.0);
    let full = (w * level.clamp(0.0, 100.0) / 100.0).round();
    el().key(key).role("slider").label(format!("{name} {words}")).size(w, h).radius(20.0).continuous_corners().clip_rounded(20.0)
        .fill(raised()).press_scale(0.985).child(line(ink()))
        .child(el().key(format!("{key}_level")).size(full, h).absolute(0.0, 0.0).clip_rounded(0.0).fill(ink())
            .motion(Spring::new(0.08, 0.0)).child(line(black())))
        .on_drag(move |s: &mut Apportd, d: &mut Drag, tx: &mut Tx| slide(s, d, tx)).touch_drags_at_once()
}

/// The fans of the chosen computers, with the three usual levels under the bar.
fn fans(sys: &SysState, w: f32) -> Option<El> {
    let level = sys.fans().first().and_then(|m| sys.shown(m, "fans"))?.parse::<f32>().ok()?;
    let bar = slider("sys_fans", "Fans", fan_words(level), level, w, 60.0, |s, d, tx| s.slide_fans(d, tx));
    let mark = |to: u8, words: &'static str| {
        let on = level as u8 == to;
        let e = press_on::<Apportd>(format!("fans_{to}"), format!("Fans {words}"), move |s: &mut Apportd, tx: &mut Tx| {
            s.set_fans(to, tx);
            tx.animated();
        }).size(w / 3.0, 44.0).px(20.0).items_center().child(small(words, if on { ink() } else { dim() }));
        match to { 0 => e.justify_start(), 50 => e.justify_center(), _ => e.justify_end() }
    };
    Some(col().w(w).child(bar).child(row().w(w).child(mark(0, "Quiet")).child(mark(50, "Medium")).child(mark(100, "Max"))))
}

fn toggle(key: &'static str, words: &str, ic: &'static Icon, lit: bool, w: f32, h: f32, f: impl Fn(&mut Apportd, &mut Tx) + 'static) -> El {
    let (fill, fg) = if lit { (ink(), black()) } else { (raised(), ink()) };
    surface(press_on::<Apportd>(key, words, f), fill).size(w, h).radius(20.0).continuous_corners()
        .child(row().items_center().gap(9.0).child(icon(ic, 20.0).color(fg)).child(static_label(words.to_owned(), fg)))
}

pub fn controls_view(s: &Apportd, w: f32, h: f32) -> El {
    let sys = &s.deck.sys;
    let head = top("Controls", Route::Home, w)
        .children(sys.failed.as_ref().map(|(words, _)| row().size(w, 52.0).items_center().justify_end().child(small(words.clone(), orange()).w(w - 176.0).wrap().align(Align::End)).absolute(0.0, 0.0)));
    if let Some(e) = waiting(s, w) { return page(head, e, w, h); }
    let third = (w - GAP * 2.0) / 3.0;
    let choice = |t: Target, words: &'static str| {
        let on = sys.target == t;
        let (fill, fg) = if on { (ink(), black()) } else { (raised(), ink()) };
        surface(press_on::<Apportd>(format!("target_{words}"), words, move |s: &mut Apportd, tx: &mut Tx| { s.deck.sys.target = t; tx.instant(); }), fill)
            .size(third, 48.0).radius(18.0).continuous_corners().center().child(static_label(words, fg))
    };
    let targets = row().w(w).gap(GAP).child(choice(Target::Omace, "omace")).child(choice(Target::Acephos, "acephos")).child(choice(Target::Both, "Both"));
    let mut c = col().w(w).gap(GAP).child(targets);
    let away = |name: &str| !sys.online(name) || (name == "acephos" && s.game.away());
    if sys.target == Target::Acephos && away("acephos") {
        return page(head, c.child(row().w(w).h(120.0).center().child(body(if s.game.away() { "acephos is gaming" } else { "acephos is away" }, dim()))), w, h);
    }
    let shown = sys.showing();
    let volume = sys.shown(shown, "volume").and_then(|v| v.parse::<f32>().ok());
    let muted = sys.shown(shown, "mute").as_deref() == Some("on");
    let screen_off = sys.shown(shown, "screen").as_deref() == Some("off");
    let half = (w - GAP) / 2.0;
    let note = match sys.target { Target::Both if away("acephos") => Some(if s.game.away() { "acephos is gaming: changes go to omace only" } else { "acephos is away: changes go to omace only" }), Target::Both => Some("Shows omace; changes go to both"), _ => None };
    c = c.children(note.map(|n| small(n, dim()).pl(8.0)));
    c = c.child(slider("sys_volume", "Volume", match volume { None => "No speaker".into(), Some(_) if muted => "Muted".into(), Some(v) => format!("{v:.0}%") },
        if muted { 0.0 } else { volume.unwrap_or(0.0) }, w, 60.0, |s, d, tx| s.slide("volume", 0.0, d, tx)));
    c = c.child(row().w(w).gap(GAP)
        .child(toggle("sys_mute", if muted { "Muted" } else { "Mute" }, if muted { &icons::MUTED } else { &icons::SOUND }, muted, half, 60.0,
            move |s, tx| { s.sys_set("mute", (if muted { "off" } else { "on" }).into(), tx); tx.instant(); }))
        .child(toggle("sys_screen", match (sys.target, screen_off) {
            (Target::Acephos, true) => "Monitor off", (Target::Acephos, false) => "Monitor on", (_, true) => "Screen off", _ => "Screen on",
        }, &icons::DESKTOP, screen_off, half, 60.0,
            move |s, tx| { s.sys_set("screen", (if screen_off { "on" } else { "off" }).into(), tx); tx.instant(); })));
    let laptop = sys.shown("acephos", "laptop-screen").filter(|_| sys.target != Target::Omace && !away("acephos"));
    if let Some(now) = &laptop {
        let to = |value: &'static str, words: &'static str| {
            let (fill, fg) = if now == value { (ink(), black()) } else { (raised(), ink()) };
            surface(press_on::<Apportd>(format!("laptop_{value}"), format!("Laptop screen {words}"), move |s: &mut Apportd, tx: &mut Tx| {
                s.sys_set("laptop-screen", value.into(), tx);
                tx.haptic(Haptic::Impact(ImpactStrength::Light));
                tx.instant();
            }), fill).size(third, 48.0).radius(18.0).continuous_corners().center().child(static_label(words, fg))
        };
        c = c.child(row().w(w).gap(GAP).items_center().child(static_label("Laptop screen", ink()).w(third).pl(8.0)).child(to("off", "Off")).child(to("on", "On")));
    }
    // With its screen off the laptop refuses a brightness.
    if sys.target != Target::Omace && !away("acephos") && laptop.as_deref() != Some("off") {
        let bright = sys.shown("acephos", "brightness").and_then(|v| v.parse::<f32>().ok());
        let name = if sys.target == Target::Both { "Laptop brightness" } else { "Brightness" };
        c = c.child(slider("sys_brightness", name, bright.map_or_else(|| "—".into(), |b| format!("{b:.0}%")), bright.unwrap_or(0.0), w, 60.0, |s, d, tx| s.slide("brightness", 1.0, d, tx)));
    }
    c = c.children(fans(sys, w));
    let media = |key: &'static str, words: &'static str, ic: &'static Icon, value: &'static str| {
        surface(press_on::<Apportd>(key, words, move |s: &mut Apportd, tx: &mut Tx| { s.sys_set("media", value.into(), tx); tx.haptic(Haptic::Impact(ImpactStrength::Light)); }), raised())
            .size(third, 64.0).radius(20.0).continuous_corners().center().child(icon(ic, 24.0).color(ink()))
    };
    c = c.child(section("Media"))
        .child(row().w(w).gap(GAP)
            .child(media("media_prev", "Previous", &IC_PREV, "previous"))
            .child(media("media_play", "Play or pause", &IC_PLAY_PAUSE, "play-pause"))
            .child(media("media_next", "Next", &IC_NEXT, "next")));
    page(head, c, w, h)
}

/// Jobs from one project share its name, so a row leads with what it runs.
fn job_title(j: &Job) -> String {
    let cmd = j.cmd.split_whitespace().collect::<Vec<_>>().join(" ");
    if cmd.is_empty() { j.name.clone() } else { cmd }
}

fn job_line(j: &Job, now: f64) -> String {
    if job_title(j) == j.name { job_words(j, now) } else { format!("{} · {}", j.name, job_words(j, now)) }
}

fn job_row(j: &Job, now: f64, w: f32) -> El {
    let id = j.id.clone();
    surface(press_on::<Apportd>(format!("job:{}", j.id), j.name.clone(), move |s: &mut Apportd, tx: &mut Tx| s.open_job(id.clone(), tx)), card())
        .w(w).h(64.0).px(18.0).items_center().justify_between()
        .child(col().w(w - 66.0).gap(2.0)
            .child(static_label(job_title(j), ink()).w(w - 66.0).truncate())
            .child(text(job_line(j, now)).font(TextStyle::new(13.0, 500.0).lh(17.0)).color(dim()).w(w - 66.0).truncate()))
        .child(icon(&icons::RIGHT, 16.0).color(dim()))
}

pub fn jobs_view(s: &Apportd, w: f32, h: f32) -> El {
    let head = top("Jobs", Route::Home, w);
    if let Some(e) = waiting(s, w) { return page(head, e, w, h); }
    let Some(snap) = &s.deck.sys.snap else { return page(head, el(), w, h) };
    let now = snap.now();
    let mut c = col().w(w).gap(22.0);
    for m in &snap.machines {
        let mut group = col().w(w).gap(8.0).child(section(&m.name));
        if !m.online {
            group = group.child(row().w(w).h(64.0).px(18.0).radius(20.0).continuous_corners().fill(card()).items_center().child(body("Away", dim())));
        } else {
            let mut list = col().w(w).radius(20.0).continuous_corners().clip_rounded(20.0).gap(1.0).fill(Color::srgb(0x232329));
            if m.jobs.is_empty() {
                list = list.child(row().w(w).h(56.0).px(18.0).fill(card()).items_center().child(body("Nothing running", dim())));
            }
            for j in &m.jobs { list = list.child(job_row(j, now, w)); }
            for j in m.recent.iter().rev().take(4) { list = list.child(job_row(j, now, w)); }
            group = group.child(list);
        }
        c = c.child(group);
    }
    page(head, c, w, h)
}

fn fact(name: &'static str, value: String, w: f32) -> El {
    row().w(w).px(18.0).py(12.0).gap(12.0).items_start()
        .child(static_label(name, dim()).w(92.0))
        .child(body(value, ink()).w(w - 36.0 - 104.0).wrap_anywhere())
}

pub fn job_view(s: &Apportd, w: f32, h: f32) -> El {
    let sys = &s.deck.sys;
    let job = sys.job.as_deref().and_then(|id| sys.job_by_id(id));
    let Some(j) = job else {
        let head = top("Job", Route::Jobs, w);
        return page(head, row().w(w).h(120.0).center().child(body("This job is no longer listed", dim())), w, h);
    };
    let now = sys.snap.as_ref().map_or(0.0, Snapshot::now);
    let head = top(j.name.clone(), Route::Jobs, w);
    let mut needs = vec![format!("{} GB", gb(j.mem))];
    if j.cores > 0 { needs.push(format!("{} cores", j.cores)); }
    if j.gpu { needs.push("the graphics card".into()); }
    let facts = col().w(w).radius(22.0).continuous_corners().fill(card()).py(4.0)
        .child(fact("State", job_words(j, now), w))
        .child(fact("Where", if j.from == j.on || j.from.is_empty() { j.on.clone() } else { format!("{}, sent from {}", j.on, j.from) }, w))
        .child(fact("Needs", needs.join(", "), w))
        .child(fact("Command", j.cmd.clone(), w));
    let mut c = col().w(w).gap(GAP).child(facts);
    if active(&j.state) {
        let id = j.id.clone();
        c = c.child(if sys.stopping.as_deref() == Some(j.id.as_str()) {
            row().w(w).h(54.0).center().child(body("Stopping", dim()))
        } else if sys.confirm {
            let half = (w - GAP) / 2.0;
            col().w(w).gap(GAP)
                .child(body("Stop this job? It can't be resumed.", ink()).w(w).wrap().pl(8.0))
                .child(row().w(w).gap(GAP)
                    .child(plain_on::<Apportd>("keep_job", "Keep running", (half, 54.0), false, |s, tx| { s.deck.sys.confirm = false; tx.instant(); }))
                    .child(surface(press_on::<Apportd>("stop_job_yes", "Stop", move |s: &mut Apportd, tx: &mut Tx| {
                        s.deck.sys.confirm = false;
                        s.deck.sys.stopping = Some(id.clone());
                        s.send(format!("X {id}"));
                        tx.haptic(Haptic::Impact(ImpactStrength::Medium));
                        tx.instant();
                    }), red()).size(half, 54.0).radius(20.0).continuous_corners().center().child(static_label("Stop", black()))))
        } else {
            plain_on::<Apportd>("stop_job", "Stop job", (w, 54.0), false, |s, tx| { s.deck.sys.confirm = true; tx.instant(); })
        });
    }
    let log = match &sys.log {
        Some((id, text)) if *id == j.id => if text.trim().is_empty() { "Nothing yet".to_owned() } else { last_lines(text, 20) },
        _ => "Loading".to_owned(),
    };
    c = c.child(section("End of the log"))
        .child(col().w(w).radius(22.0).continuous_corners().fill(card()).px(16.0).py(14.0)
            .child(text(log).font(TextStyle::new(12.5, 500.0).lh(17.0)).color(ink().alpha(0.86)).w(w - 32.0).wrap_anywhere()));
    page(head, c, w, h)
}

/// The newest lines, so the end of a long log is on screen without scrolling.
fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.trim_end().lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// The words under a home pad, from the last state if there is one.
pub fn pad_words(s: &Apportd, which: Route) -> String {
    let sys = &s.deck.sys;
    let Some(snap) = &sys.snap else {
        return match which { Route::Machines => "Both computers", Route::Controls => "Sound and screens", _ => "Builds and renders" }.into();
    };
    match which {
        Route::Machines if s.game.away() => "acephos is gaming".into(),
        Route::Machines if needs(&snap.machines).0 > 0 => match needs(&snap.machines).0 { 1 => "1 thing needs you".into(), n => format!("{n} things need you") },
        Route::Machines => match snap.machines.iter().filter(|m| !m.online).map(|m| m.name.as_str()).collect::<Vec<_>>().as_slice() {
            [] => "Both are fine".into(),
            [one] => format!("{one} away"),
            _ => "Both away".into(),
        },
        Route::Controls => match (sys.shown("omace", "volume"), sys.shown("omace", "mute").as_deref() == Some("on")) {
            (Some(_), true) => "omace muted".into(),
            (Some(v), false) => format!("omace at {v}%"),
            (None, _) => "Sound and screens".into(),
        },
        _ => {
            let (running, waiting) = snap.machines.iter().flat_map(|m| &m.jobs).fold((0, 0), |(r, w), j| if j.state == "running" { (r + 1, w) } else { (r, w + 1) });
            match (running, waiting) {
                (0, 0) => "Nothing running".into(),
                (r, 0) => format!("{r} running"),
                (0, w) => format!("{w} waiting"),
                (r, w) => format!("{r} running, {w} waiting"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fans_settle_on_the_marks_and_follow_the_choice() {
        assert_eq!([-9.0, 4.0, 5.0, 46.0, 54.4, 70.2, 96.0, 130.0].map(settle), [0, 0, 5, 50, 50, 70, 100, 100]);
        assert_eq!([0.0, 50.0, 70.0, 100.0].map(fan_words), ["Quiet", "Medium", "70%", "Max"]);
        let snap = |a: &str| parse(&format!(r#"{{"at":1,"machines":[{{"name":"omace","online":true,"settings":{{"fans":100}}}},{{"name":"acephos",{a}}}]}}"#));
        let mut sys = SysState { snap: snap(r#""online":true,"settings":{"fans":50}"#), target: Target::Both, ..SysState::default() };
        assert_eq!((sys.fans(), sys.shown("omace", "fans").as_deref()), (vec!["omace", "acephos"], Some("100")));
        sys.snap = snap(r#""online":true,"settings":{"volume":5}"#);
        assert_eq!(sys.fans(), ["omace"]);
        sys.target = Target::Acephos;
        assert!(sys.fans().is_empty());
        sys.snap = snap(r#""online":false"#);
        sys.target = Target::Both;
        assert_eq!(sys.fans(), ["omace"]);
    }

    #[test]
    fn a_change_stays_until_it_is_in_the_state_and_a_failure_shows() {
        let snap = |fans: u8| parse(&format!(r#"{{"at":1,"machines":[{{"name":"omace","online":true,"settings":{{"fans":{fans}}}}}]}}"#)).unwrap();
        let ago = |ms: u64| Instant::now().checked_sub(Duration::from_millis(ms)).unwrap();
        let ask = |sent| Pending { who: "omace".into(), what: "fans", value: "30".into(), sent, done: false };
        let shows = |sys: &SysState| sys.shown("omace", "fans").unwrap();
        let mut sys = SysState::default();
        sys.take(snap(100));
        sys.pending.push(ask(ago(2000)));
        sys.take(snap(100));
        assert_eq!(shows(&sys), "30", "an older state moved the bar back");
        assert!(!sys.done("omace", "fans", true));
        sys.take(snap(30));
        assert!(sys.pending.is_empty() && shows(&sys) == "30");
        // The answer to the value before crossed this one on its way.
        sys.pending.push(ask(ago(0)));
        sys.done("omace", "fans", true);
        sys.take(snap(70));
        assert_eq!(shows(&sys), "30");
        assert!(sys.done("omace", "fans", false));
        assert_eq!((shows(&sys).as_str(), sys.failed.unwrap().0.as_str()), ("70", "Fans didn't change on omace"));
    }
}
