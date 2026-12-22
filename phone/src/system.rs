//! Machines, Controls and Jobs: both computers through `duo`, by way of apportd-server.
//! The server sends the state every two seconds while one of these pages is open.

use super::ui::*;
use super::*;
use rune::{Drag, Icon, Phase, ScrollSpec, Spring, icon};
use serde_json::Value;
use std::time::Instant;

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
pub struct Gpu {
    pub name: String,
    pub busy: Option<f32>,
    pub mem_used: Option<f32>,
    pub mem: Option<f32>,
    pub temp: Option<f32>,
}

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
    pub cpu: Option<f32>,
    pub cores: u32,
    pub mem: Option<f32>,
    pub mem_free: Option<f32>,
    pub disk: Option<f32>,
    pub disk_free: Option<f32>,
    pub gpus: Vec<Gpu>,
    pub plugged_in: Option<bool>,
    pub battery: Option<f32>,
    pub uptime: Option<f64>,
    pub chats: Vec<String>,
    /// volume, mute, screen, brightness, as the computer reports them ("60", "off", ...).
    pub settings: Vec<(String, String)>,
    pub jobs: Vec<Job>,
    pub recent: Vec<Job>,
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
    let machines = v["machines"].as_array()?.iter().map(|m| Machine {
        name: s(&m["name"]),
        online: m["online"].as_bool().unwrap_or(false),
        why: s(&m["why"]),
        cpu: f(&m["cpu"]),
        cores: m["cores"].as_u64().unwrap_or(0) as u32,
        mem: f(&m["mem"]),
        mem_free: f(&m["mem_free"]),
        disk: f(&m["disk"]),
        disk_free: f(&m["disk_free"]),
        gpus: m["gpus"].as_array().into_iter().flatten().map(|g| Gpu {
            name: s(&g["name"]), busy: f(&g["busy"]), mem_used: f(&g["mem_used"]), mem: f(&g["mem"]), temp: f(&g["temp"]),
        }).collect(),
        plugged_in: m["plugged_in"].as_bool(),
        battery: f(&m["battery"]),
        uptime: m["uptime"].as_f64(),
        chats: m["chats"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_owned)).collect(),
        settings: m["settings"].as_object().into_iter().flatten()
            .map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_owned))).collect(),
        jobs: m["jobs"].as_array().into_iter().flatten().map(job).collect(),
        recent: m["recent"].as_array().into_iter().flatten().map(job).collect(),
    }).collect();
    Some(Snapshot { machines, at: v["at"].as_f64().unwrap_or(0.0), got: Instant::now() })
}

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
    /// The server is sending the state to this phone.
    pub watching: bool,
    pub target: Target,
    pub pending: Vec<Pending>,
    /// A slider being dragged: (what, value when the finger went down).
    pub sliding: Option<(&'static str, f32)>,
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

    /// The machine whose settings the Controls page shows.
    fn showing(&self) -> &'static str { if self.target == Target::Acephos { "acephos" } else { "omace" } }

    /// The newest snapshot replaces the old; changes the computers have made are now in it.
    pub fn take(&mut self, snap: Snapshot) {
        self.pending.retain(|p| !p.done && p.sent.elapsed().as_secs() < 8);
        self.snap = Some(snap);
        self.trouble = None;
        if let Some(id) = &self.stopping && !self.job_by_id(id).is_some_and(|j| active(&j.state)) { self.stopping = None; }
    }

    pub fn job_by_id(&self, id: &str) -> Option<&Job> {
        self.snap.as_ref()?.machines.iter().flat_map(|m| m.jobs.iter().chain(&m.recent)).find(|j| j.id == id)
    }
}

pub fn active(state: &str) -> bool { matches!(state, "syncing" | "queued" | "cores" | "running") }

impl Apportd {
    /// Changes a setting on the chosen computer(s), showing it at once.
    pub fn sys_set(&mut self, what: &'static str, value: String) {
        let sys = &self.deck.sys;
        let who = match (what, sys.target) {
            ("brightness", _) => "acephos",
            (_, Target::Both) if !sys.online("acephos") => "omace",
            (_, t) => t.word(),
        };
        if sys.shown(sys.showing(), what).as_deref() == Some(value.as_str()) && what != "media" { return; }
        let sys = &mut self.deck.sys;
        if what != "media" {
            sys.pending.retain(|p| !(p.who == who && p.what == what));
            sys.pending.push(Pending { who: who.to_owned(), what, value: value.clone(), sent: Instant::now(), done: false });
        }
        self.send(format!("C {who} {what} {value}"));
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
                self.sys_set(what, format!("{to}"));
            },
            Phase::Up => self.deck.sys.sliding = None,
        }
    }
}

// ---------------------------------------------------------------- words

fn span(secs: f64) -> String {
    let s = secs.max(0.0);
    if s < 10.0 { format!("{s:.1}s") } else if s < 90.0 { format!("{}s", s as u64) } else if s < 5400.0 {
        format!("{}m {}s", s as u64 / 60, s as u64 % 60)
    } else if s < 172_800.0 { format!("{}h {}m", s as u64 / 3600, s as u64 % 3600 / 60) } else { format!("{}d {}h", s as u64 / 86_400, s as u64 % 86_400 / 3600) }
}

fn up(secs: f64) -> String {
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

fn gb(n: f32) -> String { if n < 10.0 { format!("{n:.1}") } else { format!("{n:.0}") } }

// ---------------------------------------------------------------- pages

fn top(name: impl Into<String>, back: Route, w: f32) -> El {
    row().w(w).h(52.0).items_center().gap(14.0)
        .child(glyph_on::<Apportd>(0, "sys_back", "Back", &icons::LEFT, (52.0, 52.0), move |s, tx| { s.route = back; tx.instant(); }))
        .child(title(name.into()).w(w - 66.0).truncate())
}

fn section(name: &str) -> El {
    text(name.to_uppercase()).font(TextStyle::new(12.5, 600.0).lh(16.0)).color(dim()).pl(8.0)
}

/// Until the first state arrives, or when it can't.
fn waiting(s: &Apportd, w: f32) -> Option<El> {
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

fn meter(frac: f32, w: f32) -> El {
    let full = (w * frac.clamp(0.0, 1.0)).round();
    el().w(w).h(4.0).radius(2.0).fill(raised()).child(el().size(full, 4.0).radius(2.0).fill(ink()).motion(Spring::new(0.3, 0.0)))
}

fn metric(name: impl Into<String>, value: String, detail: String, frac: Option<f32>, w: f32) -> El {
    col().w(w).gap(5.0)
        .child(small(name.into(), dim()))
        .child(row().w(w).items_center().justify_between()
            .child(text(value).font(TextStyle::new(19.0, 700.0).lh(24.0)).color(ink()))
            .child(text(detail).font(TextStyle::new(12.5, 500.0).lh(16.0)).color(dim()).truncate()))
        .children(frac.map(|f| meter(f, w)))
}

fn machine_card(m: &Machine, w: f32) -> El {
    let iw = w - 32.0;
    let mut c = col().w(w).radius(24.0).continuous_corners().fill(card()).px(16.0).py(16.0).gap(16.0)
        .child(col().w(iw).gap(2.0)
            .child(heading(m.name.clone()))
            .child(small(if m.online { m.uptime.map_or_else(|| "Online".into(), up) } else { "Away".into() }, if m.online { dim() } else { ink() })));
    if !m.online {
        let mut why = if m.why.is_empty() { "No answer".to_owned() } else { m.why.clone() };
        if let Some(first) = why.get(..1) { why.replace_range(..1, &first.to_uppercase()); }
        return c.child(body(why, dim()).w(iw).wrap())
            .child(body("Shut or out of reach. Its jobs wait, and new ones go to the other computer.", dim()).w(iw).wrap());
    }
    if let Some(cpu) = m.cpu {
        c = c.child(metric("Processor", format!("{cpu:.0}%"), format!("{} threads", m.cores), Some(cpu / 100.0), iw));
    }
    if let (Some(mem), Some(free)) = (m.mem, m.mem_free) {
        c = c.child(metric("Memory", format!("{} GB", gb(mem - free)), format!("of {} GB", gb(mem)), Some((mem - free) / mem.max(0.1)), iw));
    }
    for g in &m.gpus {
        let detail = match (g.mem_used, g.mem, g.temp) {
            (Some(u), Some(t), Some(c)) => format!("{} of {} GB · {c:.0}°C", gb(u), gb(t)),
            (Some(u), Some(t), None) => format!("{} of {} GB", gb(u), gb(t)),
            _ => String::new(),
        };
        c = c.child(metric(g.name.clone(), g.busy.map_or_else(|| "—".into(), |b| format!("{b:.0}%")), detail, g.busy.map(|b| b / 100.0), iw));
    }
    if let (Some(disk), Some(free)) = (m.disk, m.disk_free) {
        c = c.child(metric("Disk", format!("{} GB free", gb(free)), format!("of {}", gb(disk)), Some((disk - free) / disk.max(1.0)), iw));
    }
    c = c.child(match m.battery {
        Some(b) => metric("Battery", format!("{b:.0}%"), (if m.plugged_in == Some(true) { "Plugged in" } else { "On battery" }).into(), Some(b / 100.0), iw),
        None => metric("Power", "Mains".into(), String::new(), None, iw),
    });
    let (running, waiting) = (m.jobs.iter().filter(|j| j.state == "running").count(), m.jobs.iter().filter(|j| j.state != "running").count());
    let mut doing: Vec<String> = m.chats.clone();
    if running > 0 { doing.push(format!("{running} job{} running", if running == 1 { "" } else { "s" })); }
    if waiting > 0 { doing.push(format!("{waiting} waiting")); }
    if doing.is_empty() { doing.push("Nothing".into()); }
    c.child(col().w(iw).gap(4.0)
        .child(small("Doing", dim()))
        .children(doing.into_iter().map(|d| static_label(d, ink()).w(iw).truncate())))
}

pub fn machines_view(s: &Apportd, w: f32, h: f32) -> El {
    let head = top("Machines", Route::Home, w);
    let content = match (&s.deck.sys.snap, waiting(s, w)) {
        (_, Some(e)) => e,
        (Some(snap), None) => {
            let half = (w - GAP) / 2.0;
            row().w(w).gap(GAP).items_start().children(snap.machines.iter().map(|m| machine_card(m, half)))
        }
        (None, None) => el(),
    };
    page(head, content, w, h)
}

fn slider(key: &'static str, name: &str, words: String, level: f32, w: f32, h: f32, what: &'static str, low: f32) -> El {
    let line = |c: Color| row().size(w, h).px(20.0).items_center().justify_between()
        .child(static_label(name.to_owned(), c)).child(static_label(words.clone(), c)).absolute(0.0, 0.0);
    let full = (w * level.clamp(0.0, 100.0) / 100.0).round();
    el().key(key).role("slider").label(format!("{name} {words}")).size(w, h).radius(20.0).continuous_corners().clip_rounded(20.0)
        .fill(raised()).press_scale(0.985).child(line(ink()))
        .child(el().key(format!("{key}_level")).size(full, h).absolute(0.0, 0.0).clip_rounded(0.0).fill(ink())
            .motion(Spring::new(0.08, 0.0)).child(line(black())))
        .on_drag(move |s: &mut Apportd, d: &mut Drag, tx: &mut Tx| s.slide(what, low, d, tx)).touch_drags_at_once()
}

fn toggle(key: &'static str, words: &str, ic: &'static Icon, lit: bool, w: f32, h: f32, f: impl Fn(&mut Apportd, &mut Tx) + 'static) -> El {
    let (fill, fg) = if lit { (ink(), black()) } else { (raised(), ink()) };
    surface(press_on::<Apportd>(key, words, f), fill).size(w, h).radius(20.0).continuous_corners()
        .child(row().items_center().gap(9.0).child(icon(ic, 20.0).color(fg)).child(static_label(words.to_owned(), fg)))
}

pub fn controls_view(s: &Apportd, w: f32, h: f32) -> El {
    let sys = &s.deck.sys;
    let head = top("Controls", Route::Home, w);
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
    let away = |name: &str| !sys.online(name);
    if sys.target == Target::Acephos && away("acephos") {
        return page(head, c.child(row().w(w).h(120.0).center().child(body("acephos is away", dim()))), w, h);
    }
    let shown = sys.showing();
    let volume = sys.shown(shown, "volume").and_then(|v| v.parse::<f32>().ok());
    let muted = sys.shown(shown, "mute").as_deref() == Some("on");
    let screen_off = sys.shown(shown, "screen").as_deref() == Some("off");
    let half = (w - GAP) / 2.0;
    let note = match sys.target { Target::Both if away("acephos") => Some("acephos is away: changes go to omace only"), Target::Both => Some("Shows omace; changes go to both"), _ => None };
    c = c.children(note.map(|n| small(n, dim()).pl(8.0)));
    c = c.child(slider("sys_volume", "Volume", match volume { None => "No speaker".into(), Some(_) if muted => "Muted".into(), Some(v) => format!("{v:.0}%") },
        if muted { 0.0 } else { volume.unwrap_or(0.0) }, w, 60.0, "volume", 0.0));
    c = c.child(row().w(w).gap(GAP)
        .child(toggle("sys_mute", if muted { "Muted" } else { "Mute" }, if muted { &icons::MUTED } else { &icons::SOUND }, muted, half, 60.0,
            move |s, tx| { s.sys_set("mute", (if muted { "off" } else { "on" }).into()); tx.instant(); }))
        .child(toggle("sys_screen", if screen_off { "Screen off" } else { "Screen on" }, &icons::DESKTOP, screen_off, half, 60.0,
            move |s, tx| { s.sys_set("screen", (if screen_off { "on" } else { "off" }).into()); tx.instant(); })));
    if sys.target != Target::Omace && !away("acephos") {
        let bright = sys.shown("acephos", "brightness").and_then(|v| v.parse::<f32>().ok());
        let name = if sys.target == Target::Both { "Laptop brightness" } else { "Brightness" };
        c = c.child(slider("sys_brightness", name, bright.map_or_else(|| "—".into(), |b| format!("{b:.0}%")), bright.unwrap_or(0.0), w, 60.0, "brightness", 1.0));
    }
    let media = |key: &'static str, words: &'static str, ic: &'static Icon, value: &'static str| {
        surface(press_on::<Apportd>(key, words, move |s: &mut Apportd, tx: &mut Tx| { s.sys_set("media", value.into()); tx.haptic(Haptic::Impact(ImpactStrength::Light)); }), raised())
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
        Route::Machines => match snap.machines.iter().filter(|m| !m.online).map(|m| m.name.as_str()).collect::<Vec<_>>().as_slice() {
            [] => "Both online".into(),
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
