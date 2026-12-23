//! Machines: does anything need the owner, is something being looked into, how are both computers.
//! Each computer opens to every reading it has, by the question it answers: the few that answer it,
//! then the rest behind "More". `duo` names and judges the readings: this page knows no limits, and
//! shows a section or row it has never seen like any other. Colour means trouble and nothing else.

use super::system::{Machine, SysState, gb, job_words, top, up, waiting};
use super::ui::*;
use super::*;
use rune::{LineCap, ScrollSpec, Shape, Spring, canvas_with, icon};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

/// How far back the graphs go; a page just opened starts with the shorter time and stretches.
const PAST: Duration = Duration::from_secs(180);
const PAST_AT_FIRST: f32 = 45.0;
/// Fewer readings than this are not drawn yet.
const ENOUGH: usize = 5;
/// Readings further apart than this are not joined: the page was closed in between.
const GAP_IN_TIME: f32 = 12.0;
/// Something that has righted itself stays listed this long, so the page doesn't jump when a
/// reading hovers around its limit.
const LINGER: Duration = Duration::from_secs(20);
const PAD: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Debug)]
pub enum Level {
    #[default]
    Ok,
    Watch,
    Bad,
}

impl Level {
    fn read(v: &Value) -> Self {
        match v.as_str() { Some("bad") => Self::Bad, Some("watch") => Self::Watch, _ => Self::Ok }
    }
    /// Its colour, where a calm reading has `calm`.
    fn color(self, calm: Color) -> Color {
        match self { Self::Ok => calm, Self::Watch => orange(), Self::Bad => red() }
    }
}

#[derive(Clone, Default)]
pub struct Reading {
    pub id: String,
    pub label: String,
    pub value: String,
    pub unit: String,
    pub level: Level,
    pub num: Option<f32>,
    /// 0 to 1, for a bar.
    pub share: Option<f32>,
    pub more: String,
    pub why: String,
    /// What to do about it, by the owner (`mine`) or by the Doctor chat, and since when it stands.
    pub act: String,
    pub mine: bool,
    pub since: Option<f64>,
    /// High right now, though nobody has to act: a colour on this reading, and why.
    pub tone: Level,
    pub note: String,
    pub cores: Vec<f32>,
    pub list: Vec<(String, String)>,
}

impl Reading {
    fn new(id: &str, label: &str, value: String, unit: &str) -> Self {
        Self { id: id.into(), label: label.into(), num: value.parse().ok(), value, unit: unit.into(), ..Self::default() }
    }
    fn share(mut self, share: f32) -> Self { self.share = Some(share); self }
    fn more(mut self, more: String) -> Self { self.more = more; self }

    /// The colour it has.
    fn shade(&self) -> Level { self.level.max(self.tone) }

    /// Value and unit as one would say them.
    fn words(&self) -> String { format!("{}{}{}", self.value, self.space(), self.unit) }
    fn space(&self) -> &'static str { if self.unit.is_empty() || matches!(self.unit.as_str(), "%" | "°C") { "" } else { " " } }

    /// A number that keeps its scale from one reading to the next: the bar's share, or a rate in
    /// bytes, whatever unit it was written in.
    fn height(&self) -> Option<f32> {
        if self.share.is_some() { return self.share; }
        let scale = match self.unit.get(..1) { Some("K") => 1e3, Some("M") => 1e6, Some("G") => 1e9, _ => 1.0 };
        self.num.map(|n| if self.unit.ends_with("B/s") { n * scale } else { n })
    }
}

#[derive(Clone, Default)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub level: Level,
    pub rows: Vec<Reading>,
}

impl Section {
    fn new(id: &str, title: &str, rows: Vec<Reading>) -> Self { Self { id: id.into(), title: title.into(), level: Level::Ok, rows } }
    fn row(&self, id: &str) -> Option<&Reading> { self.rows.iter().find(|r| r.id == id) }
    fn is_disk(&self) -> bool { self.id.starts_with("disk") }
}

/// A machine's sections from `duo status --json --full`.
pub fn sections(vitals: &Value) -> Vec<Section> {
    let s = |v: &Value| v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, str::to_owned);
    let n = |v: &Value| v.as_f64().map(|n| n as f32);
    vitals.as_array().into_iter().flatten().map(|sec| Section {
        id: s(&sec["id"]),
        title: s(&sec["title"]),
        level: Level::read(&sec["level"]),
        rows: sec["rows"].as_array().into_iter().flatten().map(|r| Reading {
            id: s(&r["id"]), label: s(&r["label"]), value: s(&r["value"]), unit: s(&r["unit"]), level: Level::read(&r["level"]),
            num: n(&r["num"]), share: n(&r["share"]), more: s(&r["more"]), why: s(&r["why"]),
            act: s(&r["act"]), mine: r["who"] != "doctor", since: r["since"].as_f64(), tone: Level::read(&r["tone"]), note: s(&r["note"]),
            cores: r["cores"].as_array().into_iter().flatten().filter_map(n).collect(),
            list: r["list"].as_array().into_iter().flatten().map(|p| (s(&p[0]), s(&p[1]))).collect(),
        }).collect(),
    }).collect()
}

/// The same from an older duo, which sends the main readings and doesn't judge them.
pub fn plain_sections(m: &Value) -> Vec<Section> {
    let n = |k: &str| m[k].as_f64().map(|n| n as f32);
    let percent = |id: &str, label: &str, v: f32| Reading::new(id, label, format!("{v:.0}"), "%").share(v / 100.0);
    let mut out = Vec::new();
    if let Some(cpu) = n("cpu") {
        out.push(Section::new("processor", "Processor", vec![percent("use", "In use", cpu).more(format!("{} threads", m["cores"]))]));
    }
    if let (Some(all), Some(free)) = (n("mem"), n("mem_free")) {
        out.push(Section::new("memory", "Memory", vec![Reading::new("use", "In use", gb(all - free), "GB").share((all - free) / all.max(0.1)).more(format!("of {} GB", gb(all)))]));
    }
    let mut gpus: Vec<&Value> = m["gpus"].as_array().into_iter().flatten().collect();
    gpus.sort_by_key(|g| g["kind"] != "iGPU");
    for g in gpus {
        let (name, kind, of) = (g["name"].as_str().unwrap_or("Graphics"), g["kind"].as_str(), |k: &str| g[k].as_f64().map(|n| n as f32));
        let mut rows: Vec<_> = of("busy").map(|b| percent("use", "In use", b).more(kind.map(|_| name.to_owned()).unwrap_or_default())).into_iter().collect();
        rows.extend(of("temp").map(|t| Reading::new("temp", "Temperature", format!("{t:.0}"), "°C")));
        rows.extend(of("mem_used").zip(of("mem")).map(|(u, all)| Reading::new("memory", "Memory in use", gb(u), "GB").share(u / all.max(0.1)).more(format!("of {} GB", gb(all)))));
        out.push(Section::new(kind.unwrap_or(name), kind.unwrap_or(name), rows));
    }
    let mut disk: Vec<_> = n("disk_busy").map(|b| percent("use", "Active", b).more("reading or writing".into())).into_iter().collect();
    for (id, label, key) in [("read", "Reading", "disk_read"), ("write", "Writing", "disk_write")] {
        disk.extend(n(key).map(|v| Reading::new(id, label, if v < 9.95 { format!("{v:.1}") } else { format!("{v:.0}") }, "MB/s")));
    }
    disk.extend(n("disk").zip(n("disk_free")).map(|(all, free)| {
        Reading::new("used", "Space used", gb(all - free), "GB").share((all - free) / all.max(1.0)).more(format!("of {} GB", gb(all)))
    }));
    out.push(Section::new("disk", "Disk", disk));
    let mains = m["plugged_in"].as_bool() != Some(false);
    out.push(Section::new("power", "Power", vec![match n("battery") {
        Some(b) => percent("charge", "Battery", b).more((if mains { "plugged in" } else { "on battery" }).into()),
        None => Reading::new("mains", "Power", "Mains".into(), ""),
    }]));
    if let Some(secs) = m["uptime"].as_f64() { out.push(Section::new("system", "System", vec![Reading::new("uptime", "On for", up(secs).trim_start_matches("Up ").to_owned(), "")])); }
    out.retain(|s| !s.rows.is_empty());
    out
}

/// Something that stands on a computer and that somebody must act on, or that did a moment ago.
struct Trouble {
    machine: String,
    section: String,
    row: String,
    /// The worst it has been while listed: its place doesn't change when it eases.
    worst: Level,
    /// The owner's to act on; the rest is being looked into by the Doctor chat.
    mine: bool,
    seen: Instant,
}

/// What this page remembers between readings.
#[derive(Default)]
pub struct Look {
    /// The computer whose own page is open.
    pub page: Option<String>,
    /// Groups that are open, and those that show all they have, by title: the other computer shows
    /// the same ones.
    open: HashSet<&'static str>,
    more: HashSet<&'static str>,
    troubles: Vec<Trouble>,
    /// Whether what the Doctor looks into is listed.
    doctor: bool,
    /// The row a trouble led to, marked for a moment.
    found: Option<(String, Instant)>,
    past: HashMap<String, VecDeque<(Instant, f32)>>,
}

impl Look {
    /// Adds the newest readings to the graphs and brings the list of troubles up to date.
    pub fn take(&mut self, machines: &[Machine], at: Instant) {
        for m in machines.iter().filter(|m| m.online) {
            for s in &m.sections {
                for r in s.rows.iter().filter(|r| graphed(s, r)) {
                    let past = self.past.entry(format!("{}/{}/{}", m.name, s.id, r.id)).or_default();
                    past.extend(r.height().map(|h| (at, h)));
                    while past.front().is_some_and(|(t, _)| at.duration_since(*t) > PAST) { past.pop_front(); }
                }
                for r in s.rows.iter().filter(|r| r.level > Level::Ok) {
                    match self.troubles.iter_mut().find(|t| t.machine == m.name && t.section == s.id && t.row == r.id) {
                        Some(t) => (t.worst, t.mine, t.seen) = (t.worst.max(r.level), r.mine, at),
                        None => self.troubles.push(Trouble { machine: m.name.clone(), section: s.id.clone(), row: r.id.clone(), worst: r.level, mine: r.mine, seen: at }),
                    }
                }
            }
        }
        let place = |t: &Trouble| {
            let m = machines.iter().position(|m| m.online && m.name == t.machine)?;
            let s = machines[m].sections.iter().position(|s| s.id == t.section)?;
            Some((std::cmp::Reverse(t.worst), m, s, machines[m].sections[s].rows.iter().position(|r| r.id == t.row)?))
        };
        self.troubles.retain(|t| at.duration_since(t.seen) < LINGER && place(t).is_some());
        self.troubles.sort_by_key(|t| place(t));
    }

    /// Leaves a computer's own page. Returns whether one was open.
    pub fn back(&mut self) -> bool { self.page.take().is_some() }
}

/// What stands right now for the owner to act on, and what the Doctor looks into.
pub fn needs<'a>(machines: impl IntoIterator<Item = &'a Machine>) -> (usize, usize) {
    machines.into_iter().filter(|m| m.online).flat_map(|m| &m.sections).flat_map(|s| &s.rows).filter(|r| r.level > Level::Ok)
        .fold((0, 0), |(you, doctor), r| if r.mine { (you + 1, doctor) } else { (you, doctor + 1) })
}

/// What gets a graph: how busy a part is, and what comes in and goes out.
fn graphed(s: &Section, r: &Reading) -> bool {
    (r.id == "use" && r.share.is_some() && !s.is_disk()) || (matches!(r.id.as_str(), "down" | "up") && r.unit.ends_with("B/s"))
}

// ---------------------------------------------------------------- what goes where

const BUSY: &str = "How busy it is";
const WARM: &str = "How warm it is";
const FULL: &str = "How full its disks are";
const LINKED: &str = "How well it is connected";
const POWERED: &str = "Its power";
const HEALTHY: &str = "Its health";
const OTHER: &str = "More about it";
const GROUPS: [&str; 7] = [BUSY, WARM, FULL, LINKED, POWERED, HEALTHY, OTHER];

/// The question a reading answers, and whether it is one of the few that answer it.
fn place(s: &Section, r: &Reading) -> (&'static str, bool) {
    let row = r.id.as_str();
    let part = if s.is_disk() { "disk" } else { s.id.as_str() };
    match (part, row) {
        ("processor" | "igpu" | "dgpu", "temp") | ("cooling", _) => (WARM, row == "temp" || row.starts_with("fan")),
        (_, "slowed") => (WARM, false),
        ("processor" | "memory" | "igpu" | "dgpu", _) => (BUSY, row == "use"),
        ("disk", _) => (FULL, row == "used"),
        ("network", _) => (LINKED, matches!(row, "down" | "up" | "to-internet" | "signal")),
        ("power", _) => (POWERED, true),
        ("system", _) => (HEALTHY, matches!(row, "services" | "crashes" | "backup" | "restart" | "uptime")),
        ("safety", _) => (HEALTHY, true),
        _ => (OTHER, true),
    }
}

/// A part's name as one would say it: "RTX 3060" for the dGPU, "AMD graphics" for the iGPU.
fn part(s: &Section) -> String {
    let maker = s.row("use").map(|r| r.more.as_str()).filter(|m| !m.is_empty());
    match (s.id.as_str(), maker) { ("dgpu", Some(m)) => m.to_owned(), ("igpu", Some(m)) => format!("{m} graphics"), _ => s.title.clone() }
}

/// What a reading is called away from its section.
fn name(s: &Section, r: &Reading, first: bool) -> String {
    match r.id.as_str() {
        "use" | "used" if first => part(s),
        "temp" if first => part(s),
        "to-internet" => "Delay to the internet".into(),
        "warnings" | "mains" | "charge" => r.label.clone(),
        _ => r.label.clone(),
    }
}

/// A size in bytes, from "121 GB".
fn bytes(words: &str) -> Option<f64> {
    let (n, unit) = words.split_once(' ')?;
    let scale = match unit { "B" => 1.0, "KB" => 1e3, "MB" => 1e6, "GB" => 1e9, "TB" => 1e12, _ => return None };
    Some(n.parse::<f64>().ok()? * scale)
}

/// What is left of something partly used: "78 GB" of a disk that has 43 of 121 GB in use.
fn left(r: &Reading) -> Option<String> {
    let free = (bytes(r.more.strip_prefix("of ")?)? - bytes(&r.words())?).max(0.0) / 1e9;
    Some(if free >= 1000.0 { format!("{:.1} TB", free / 1e3) } else if free < 9.95 { format!("{free:.1} GB") } else { format!("{free:.0} GB") })
}

// ---------------------------------------------------------------- drawing

/// Digits that all have one width, so a changing number holds still.
fn digits(size: f32, weight: f32) -> TextStyle { TextStyle::new(size, weight).lh((size * 1.32).round()).features("'tnum' 1") }

fn fine(words: impl Into<String>, c: Color) -> El { text(words.into()).font(digits(13.5, 500.0)).color(c) }

/// Between a value and its small print.
fn soft() -> Color { Color::srgb(0xc9c9ce) }
/// The bar of a calm reading.
fn calm() -> Color { Color::srgb(0x8b8b93) }
/// The empty part of a bar.
fn groove() -> Color { Color::srgb(0x2a2a2f) }

fn hairline(w: f32) -> El { el().size(w, 1.0).fill(raised()) }

fn sheet(w: f32) -> El { col().w(w).radius(20.0).continuous_corners().fill(card()) }

/// A value with its unit smaller beside it.
fn amount(value: &str, unit: &str, size: f32, c: Color, unit_c: Color) -> El {
    let e = row().items_baseline().child(text(value.to_owned()).font(digits(size, 650.0)).color(c));
    if unit.is_empty() { return e; }
    e.gap(if matches!(unit, "%" | "°C") { 1.0 } else { 4.0 }).child(text(unit.to_owned()).font(digits((size * 0.75).max(12.5), 600.0)).color(unit_c))
}

fn bar(share: f32, c: Color, w: f32, h: f32) -> El {
    let full = (w * share.clamp(0.0, 1.0)).round();
    el().size(w, h).radius(h / 2.0).fill(groove()).child(el().size(full, h).radius(h / 2.0).fill(c).motion(Spring::new(0.3, 0.0)))
}

/// Seconds a graph covers from edge to edge.
fn reach(past: &VecDeque<(Instant, f32)>) -> f32 {
    let span = past.front().zip(past.back()).map_or(0.0, |(a, b)| b.0.duration_since(a.0).as_secs_f32());
    span.clamp(PAST_AT_FIRST, PAST.as_secs_f32())
}

/// The last minutes as a line, newest at the right edge, on a scale from nothing to `most`.
fn graph(past: &VecDeque<(Instant, f32)>, most: f32, c: Color) -> El {
    let (newest, reach) = (past.back().map(|p| p.0), reach(past));
    let points: Vec<(f32, f32)> = past.iter()
        .map(|(t, h)| (newest.map_or(0.0, |n| n.duration_since(*t).as_secs_f32()), (h / most).clamp(0.0, 1.0))).collect();
    canvas_with(move |[w, h], _| {
        let mut shape = Shape::new();
        for run in points.chunk_by(|a, b| a.0 - b.0 < GAP_IN_TIME) {
            let line: Vec<[f32; 2]> = run.iter().map(|(ago, v)| [w - ago / reach * w, h - 1.5 - v * (h - 3.0)]).collect();
            let (Some(first), Some(last)) = (line.first().copied(), line.last().copied()) else { continue };
            if line.len() < 2 { continue; }
            let mut under = line.clone();
            under.extend([[last[0], h], [first[0], h]]);
            shape = shape.fill(under, c.alpha(0.10)).stroke_with(line, false, 1.5, LineCap::Round, c);
        }
        shape
    })
}

fn sentence(words: &str) -> String {
    let mut c = words.trim().chars();
    let mut out: String = c.next().into_iter().flat_map(char::to_uppercase).chain(c).collect();
    if out.ends_with(|c: char| c.is_alphanumeric()) { out.push('.'); }
    out
}

/// "2 hours".
fn lasted(secs: f64) -> String {
    let n = |n: f64, unit: &str| { let n = n as u64; format!("{n} {unit}{}", if n == 1 { "" } else { "s" }) };
    match secs { s if s < 3600.0 => n((s / 60.0).max(1.0), "minute"), s if s < 86400.0 => n(s / 3600.0, "hour"), s => n(s / 86400.0, "day") }
}

fn turn(open: bool) -> El { el().size(14.0, 14.0).rotate(if open { std::f32::consts::PI } else { 0.0 }).child(icon(&icons::DOWN, 14.0).color(dim())) }

/// Is anything wrong? One sentence, then what the owner has to act on, then what is being looked into.
fn answer(sys: &SysState, machines: &[Machine], now: f64, w: f32) -> Option<El> {
    let look = &sys.look;
    let said: Vec<&Machine> = machines.iter().filter(|m| m.online && m.judged).collect();
    let iw = w - PAD * 2.0;
    let (you, doctor) = needs(machines);
    let worst = said.iter().flat_map(|m| &m.sections).flat_map(|s| &s.rows).filter(|r| r.mine).map(|r| r.level).max().unwrap_or_default();
    let words = match (you, said.as_slice()) {
        (_, []) => return None,
        (0, [one]) if machines.len() > 1 => format!("{} is fine", one.name),
        (0, _) if doctor > 0 => "Nothing needs you".into(),
        (0, _) => "Everything is fine".into(),
        (1, _) => "1 thing needs you".into(),
        (n, _) => format!("{n} things need you"),
    };
    let find = |t: &Trouble| {
        let s = machines.iter().find(|m| m.name == t.machine)?.sections.iter().find(|s| s.id == t.section)?;
        Some((s, s.row(&t.row)?))
    };
    let lead = |t: &Trouble, s: &Section, r: &Reading| {
        let why = if r.level == Level::Ok { "Fine again".to_owned() } else if r.why.is_empty() { format!("{}: {}", r.label, r.words()) } else { r.why.clone() };
        (format!("{}, {}", t.machine, part(s)), why)
    };
    let to = |t: &Trouble, at: &str, why: &str| {
        let (key, machine) = (format!("{}/{}", t.section, t.row), t.machine.clone());
        let title = find(t).map(|(s, r)| place(s, r).0);
        press_on::<Apportd>(format!("trouble/{machine}/{key}"), format!("{at}. {why}"), move |s, tx| {
            let look = &mut s.deck.sys.look;
            look.open.extend(title);
            look.page = Some(machine.clone());
            look.found = Some((key.clone(), Instant::now()));
            tx.instant();
            tx.scroll_center(format!("row/{key}"));
        })
    };
    let mut c = col().w(w).gap(8.0).child(row().w(w).pt(10.0).pb(8.0).px(4.0).child(text(words).font(digits(27.0, 700.0)).color(if you > 0 { worst.color(ink()) } else { ink() }).w(w - 8.0).wrap()));
    for t in look.troubles.iter().filter(|t| t.mine) {
        let Some((s, r)) = find(t) else { continue };
        let (place, why) = lead(t, s, r);
        c = c.child(surface(to(t, &place, &why), raised()).w(w).radius(20.0).continuous_corners().px(PAD).py(14.0).items_start().justify_start()
            .child(row().w(iw).gap(12.0).items_center()
                .child(col().grow(1.0).shrink().gap(3.0)
                    .child(fine(place, dim()))
                    .child(text(why).font(digits(18.0, 650.0)).color(ink()).wrap())
                    .children((r.level > Level::Ok && !r.act.is_empty()).then(|| text(r.act.clone()).font(digits(15.0, 500.0)).color(soft()).wrap())))
                .child(icon(&icons::RIGHT, 14.0).color(dim()))));
    }
    let theirs: Vec<&Trouble> = look.troubles.iter().filter(|t| !t.mine).collect();
    if theirs.is_empty() { return Some(c); }
    let words = match doctor { 0 => "What the Doctor looked into is fine again".to_owned(), 1 => "The Doctor is looking into 1 thing".into(), n => format!("The Doctor is looking into {n} things") };
    let mut d = sheet(w).items_center().child(
        press_on::<Apportd>("doctor", words.clone(), |s, tx| { s.deck.sys.look.doctor ^= true; tx.instant(); }).press_scale(1.0)
            .size(iw, 52.0).justify_between().child(static_label(words, soft()).truncate()).child(turn(look.doctor)));
    if look.doctor {
        for t in theirs {
            let Some((s, r)) = find(t) else { continue };
            let (place, why) = lead(t, s, r);
            let place = match r.since { Some(at) if r.level > Level::Ok => format!("{place}, for {}", lasted(now - at)), _ => place };
            d = d.child(hairline(iw)).child(to(t, &place, &why).w(iw).py(11.0).items_start().justify_start()
                .child(col().w(iw).gap(2.0).child(static_label(sentence(&why), ink()).w(iw).wrap()).child(fine(place, dim()).w(iw).wrap())));
        }
        d = d.pb(4.0);
    }
    Some(c.child(d))
}

/// The chats and jobs at work, in one line.
fn at_work(m: &Machine) -> String {
    let jobs = match m.jobs.len() { 0 => None, 1 => Some("1 job".to_owned()), n => Some(format!("{n} jobs")) };
    let mut all = if m.chats.len() > 3 { vec![format!("{} chats", m.chats.len())] } else { m.chats.clone() };
    all.extend(jobs);
    match all.as_slice() { [] => "Nothing at work".into(), [one] => format!("At work: {one}"), [most @ .., last] => format!("At work: {} and {last}", most.join(", ")) }
}

/// One computer at a glance: what it does, how busy, how warm, how full. All of it opens its page.
fn glance(m: &Machine, w: f32) -> El {
    let iw = w - PAD * 2.0;
    let (name, id) = (m.name.clone(), m.name.clone());
    let unplugged = m.section("power").and_then(|s| s.row("charge")).filter(|_| m.section("power").and_then(|s| s.row("mains")).is_some_and(|r| r.value != "Plugged in"));
    let head = row().w(iw).gap(12.0).items_center()
        .child(text(name.clone()).font(digits(20.0, 700.0)).color(ink()).grow(1.0).shrink().truncate())
        .children(unplugged.map(|r| fine(format!("On battery, {}", r.words()), r.shade().color(dim()))))
        .child(icon(&icons::RIGHT, 14.0).color(dim()));
    let mut c = col().w(iw).child(head).child(fine(at_work(m), dim()).w(iw).wrap().max_lines(2).pb(10.0));
    let (label_w, value_w) = (104.0, 104.0);
    for s in m.glanced() {
        let Some(r) = s.row("use").filter(|_| !s.is_disk()).or_else(|| s.row("used")) else { continue };
        let line = row().w(iw).h(31.0).items_center()
            .child(text(part(s)).font(digits(14.5, 500.0)).color(soft()).w(label_w).truncate())
            .child(bar(r.share.unwrap_or(0.0), r.shade().color(calm()), iw - label_w - value_w - 8.0, 4.0))
            .child(el().w(8.0));
        let value = |words: String, w: f32, r: &Reading| row().w(w).justify_end().child(text(words).font(digits(14.5, 600.0)).color(r.shade().color(ink())));
        c = c.child(match (left(r), s.row("temp")) {
            (Some(free), _) => line.child(value(format!("{free} free"), value_w, r)),
            (None, Some(t)) => line.child(value(r.words(), 44.0, r)).child(value(t.words(), value_w - 44.0, t)),
            (None, None) => line.child(value(r.words(), 44.0, r)),
        });
    }
    surface(press_on::<Apportd>(format!("machine_{name}"), format!("{name}. {}", at_work(m)), move |s, tx| {
        s.deck.sys.look.page = Some(id.clone());
        s.deck.sys.look.found = None;
        tx.instant();
    }), card()).w(w).radius(20.0).continuous_corners().px(PAD).pt(14.0).pb(9.0).items_start().justify_start().child(c)
}

/// A computer that doesn't answer.
fn away(m: &Machine, w: f32) -> El {
    sheet(w).px(PAD).py(16.0).gap(4.0)
        .child(text(format!("{} is away", m.name)).font(digits(20.0, 700.0)).color(ink()))
        .child(fine(if m.why.is_empty() { "No answer.".to_owned() } else { sentence(&m.why) }, dim()).w(w - PAD * 2.0).wrap())
        .child(fine("Shut or out of reach. Its jobs wait, and new ones go to the other computer.", dim()).w(w - PAD * 2.0).wrap())
}

/// The chats and jobs at work on it.
fn doing(m: &Machine, now: f64, w: f32) -> El {
    let iw = w - PAD * 2.0;
    let line = |name: &str, what: String| row().w(iw).gap(12.0).items_center()
        .child(static_label(name.to_owned(), ink()).grow(1.0).shrink().truncate()).child(fine(what, dim()));
    let mut c = sheet(w).px(PAD).py(14.0).gap(9.0).child(text(if m.chats.is_empty() && m.jobs.is_empty() { "Nothing at work" } else { "What it is doing" }).font(digits(17.0, 650.0)).color(ink()));
    for chat in &m.chats { c = c.child(line(chat, "Chat".into())); }
    for j in &m.jobs { c = c.child(line(&j.name, job_words(j, now))); }
    c
}

fn reading(look: &Look, m: &Machine, s: &Section, r: &Reading, first: bool, w: f32) -> El {
    let shade = r.shade();
    let past = |id: &str| look.past.get(&format!("{}/{}/{id}", m.name, s.id)).filter(|p| p.len() >= ENOUGH);
    let disk = if first && r.id == "used" { left(r).map(|free| (free, format!("{} {} used", r.words(), r.more))) } else { None };
    let mut print: Vec<(String, Color)> = Vec::new();
    if !r.why.is_empty() { print.push((sentence(&r.why), ink())); }
    if !r.note.is_empty() { print.push((sentence(&r.note), shade.color(soft()))); }
    match &disk {
        Some((_, used)) => {
            print.push((used.clone(), dim()));
            if let Some(b) = s.row("use") { print.push((if b.num == Some(0.0) { "Resting".into() } else { format!("Working {} of the time", b.words()) }, b.shade().color(dim()))); }
        }
        None if !r.more.is_empty() && !(first && matches!(s.id.as_str(), "igpu" | "dgpu")) => print.push((r.more.clone(), dim())),
        None => {}
    }
    let value = match &disk { Some((free, _)) => Some(amount(&format!("{free} free"), "", 16.5, shade.color(ink()), dim())), None => (!r.value.is_empty()).then(|| amount(&r.value, &r.unit, 16.5, shade.color(ink()), shade.color(dim()))) };
    let mut c = col().w(w).py(8.0).gap(7.0).child(row().w(w).gap(14.0).items_start()
        .child(col().grow(1.0).shrink().gap(1.0)
            .child(text(name(s, r, first)).font(TextStyle::new(15.0, 500.0).lh(22.0)).color(soft()).wrap())
            .children(print.into_iter().map(|(t, c)| fine(t, c).wrap())))
        .children(value));
    if first && graphed(s, r) {
        // Room for the graph from the start: nothing moves once there is one.
        let scale = if r.share.is_some() { 1.0 } else { [past("down"), past("up")].iter().flatten().flat_map(|p| p.iter()).fold(1e5, |a, p| p.1.max(a)) };
        c = c.child(el().size(w, 34.0).children(past(&r.id).map(|p| graph(p, scale, shade.color(calm())).size(w, 33.0).absolute(0.0, 0.0))).child(el().size(w, 1.0).fill(groove()).absolute(0.0, 33.0)));
    } else if let Some(share) = r.share { c = c.child(bar(share, shade.color(calm()), w, 3.0)); }
    if !r.cores.is_empty() {
        let (n, gap) = (r.cores.len() as f32, if r.cores.len() > 16 { 2.0 } else { 5.0 });
        let each = (w - gap * (n - 1.0)) / n;
        c = c.child(row().w(w).h(34.0).gap(gap).children(r.cores.iter().map(|p| {
            let full = (34.0 * (p / 100.0).clamp(0.0, 1.0)).max(2.0);
            el().size(each, 34.0).radius(3.0).fill(groove()).child(el().size(each, full).radius(3.0).fill(calm()).absolute(0.0, 34.0 - full))
        })));
    }
    c.children(r.list.iter().map(|(name, value)| row().w(w).gap(14.0).items_center()
        .child(fine(name.clone(), ink()).grow(1.0).shrink().truncate())
        .child(fine(value.clone(), dim()))))
}

/// A question's answer in a few words, with the colour of the worst in it.
fn gist(title: &str, first: &[(&Section, &Reading, bool)]) -> (String, Level) {
    let worst = first.iter().map(|(_, r, _)| r.shade()).max().unwrap_or_default();
    let tells = |r: &Reading| match title {
        _ if worst > Level::Ok => r.shade() == worst,
        HEALTHY => matches!(r.id.as_str(), "crashes" | "backup" | "warnings"),
        LINKED => matches!(r.id.as_str(), "to-internet" | "signal"),
        _ => !r.value.is_empty(),
    };
    let one = |s: &Section, r: &Reading, leads: bool| {
        if r.id == "mains" { return r.value.clone(); }
        let words = left(r).filter(|_| r.id == "used" || s.id == "memory").map_or_else(|| r.words(), |free| format!("{free} free"));
        format!("{}{} {words}", name(s, r, leads), if r.num.is_none() && r.id != "used" { ":" } else { "" })
    };
    let mut all: Vec<String> = first.iter().filter(|(_, r, _)| tells(r)).take(2).map(|(s, r, leads)| one(s, r, *leads)).collect();
    if all.is_empty() { all.extend(first.iter().take(2).map(|(s, r, leads)| one(s, r, *leads))); }
    for w in all.iter_mut().skip(1) { if w.get(1..2).is_some_and(|c| c.chars().all(char::is_lowercase)) && !["Intel", "Wi-Fi"].iter().any(|k| w.starts_with(k)) && let Some(c) = w.get_mut(..1) { c.make_ascii_lowercase(); } }
    (all.join(", "), worst)
}

/// The readings that answer one question: the answer in a line, which opens to the few that matter,
/// and the rest behind "More".
fn group(look: &Look, m: &Machine, title: &'static str, w: f32) -> Option<El> {
    let iw = w - PAD * 2.0;
    let (mut first, mut rest) = (Vec::new(), Vec::new());
    for s in &m.sections {
        for r in &s.rows {
            let (at, leads) = place(s, r);
            if at != title { continue; }
            // Said with the disk's space, in the same row.
            if s.is_disk() && r.id == "use" && s.row("used").is_some() { continue; }
            if leads || r.level > Level::Ok { first.push((s, r, leads)); } else { rest.push((s, r)); }
        }
    }
    if first.is_empty() { first.extend(rest.drain(..).map(|(s, r)| (s, r, false))); }
    if first.is_empty() { return None; }
    let marked = |s: &Section, r: &Reading| look.found.as_ref().is_some_and(|(key, at)| at.elapsed() < Duration::from_secs(4) && *key == format!("{}/{}", s.id, r.id));
    let line = |s: &Section, r: &Reading, leads: bool| el().key(format!("row/{}/{}", s.id, r.id)).w(w).px(PAD).fill(if marked(s, r) { Color::srgb(0x2e2e34) } else { card() }).child(reading(look, m, s, r, leads, iw));
    let drawn = first.iter().filter(|(s, r, _)| graphed(s, r)).filter_map(|(s, r, _)| look.past.get(&format!("{}/{}/{}", m.name, s.id, r.id))).find(|p| p.len() >= ENOUGH);
    let time = drawn.map(|p| match (reach(p) / 60.0).round() { m if m <= 1.0 => "last minute".to_owned(), m => format!("last {m:.0} minutes") });
    let open = look.open.contains(title);
    let (answer, worst) = gist(title, &first);
    let mut c = sheet(w).key(format!("group/{title}")).items_center().child(
        press_on::<Apportd>(format!("open/{title}"), format!("{title}. {answer}"), move |s, tx| {
            let open = &mut s.deck.sys.look.open;
            if !open.remove(title) { open.insert(title); }
            tx.instant();
        }).press_scale(1.0).w(w).px(PAD).py(13.0).items_center().justify_between()
            .child(col().w(iw - 30.0).gap(2.0).child(text(title).font(digits(16.5, 650.0)).color(ink()))
                .children(if open { time } else { Some(answer) }.map(|t| fine(t, if open { dim() } else { worst.color(dim()) }).w(iw - 30.0).truncate())))
            .child(turn(open)));
    if !open { return Some(c); }
    for (s, r, leads) in &first { c = c.child(line(s, r, *leads)); }
    if rest.is_empty() { return Some(c.pb(8.0)); }
    let open = look.more.contains(title);
    let mut hint: Vec<String> = Vec::new();
    for (s, r) in &rest { let n = name(s, r, false).to_lowercase(); if !hint.contains(&n) { hint.push(n); } }
    c = c.child(press_on::<Apportd>(format!("more/{title}"), format!("More, {title}"), move |s, tx| {
        let open = &mut s.deck.sys.look.more;
        if !open.remove(title) { open.insert(title); }
        tx.instant();
    }).press_scale(1.0).size(iw, 50.0).justify_between()
        .child(row().gap(10.0).items_center().child(static_label("More", ink())).child(fine(if open { String::new() } else { hint.join(", ") }, dim()).w(iw - 80.0).truncate()))
        .child(turn(open)));
    if open {
        let mut under = "";
        for (s, r) in rest {
            if under != s.id { under = &s.id; if !matches!(title, LINKED | HEALTHY) { c = c.child(hairline(iw)).child(fine(part(s), ink()).w(iw).pt(12.0).pb(2.0)); } }
            c = c.child(line(s, r, false));
        }
        c = c.pb(8.0);
    }
    Some(c)
}

fn page(key: String, head: El, c: El, w: f32, h: f32) -> El {
    col().w(w).h(h).gap(GAP).child(head)
        .child(col().key(key).w(w).h(h - 52.0 - GAP).scroll(ScrollSpec::default()).scroll_anchor().scroll_margin(60.0).child(c))
}

fn one(s: &Apportd, m: &Machine, now: f64, w: f32, h: f32) -> El {
    let look = &s.deck.sys.look;
    let head = row().w(w).h(52.0).items_center().gap(14.0)
        .child(glyph_on::<Apportd>(0, "machine_back", "Back", &icons::LEFT, (52.0, 52.0), |s, tx| { s.deck.sys.look.back(); tx.instant(); }))
        .child(title(m.name.clone()).w(w - 66.0).truncate());
    let laptop = m.name == "acephos";
    let mut c = col().w(w).gap(8.0).pb(24.0).children(if laptop { game::on_machine(&s.game, w) } else { None });
    if m.online || !m.jobs.is_empty() { c = c.child(doing(m, now, w)); }
    if m.online { c = c.children(GROUPS.iter().filter_map(|g| group(look, m, g, w))); } else if !(laptop && s.game.away()) { c = c.child(away(m, w)); }
    page(format!("machine_scroll/{}", m.name), head, c, w, h)
}

pub fn view(s: &Apportd, w: f32, h: f32) -> (&'static str, El) {
    let sys = &s.deck.sys;
    let ready = sys.snap.as_ref().filter(|snap| snap.machines.iter().any(|m| !m.sections.is_empty()));
    // acephos that is away on purpose says nothing about itself: what it said last is over.
    let hidden = ready.filter(|_| s.game.away()).map(|snap| system::Snapshot { at: snap.at, got: snap.got, machines: snap.machines.iter().cloned().map(|m| if m.name == "acephos" { Machine { online: false, ..m } } else { m }).collect() });
    let Some(snap) = hidden.as_ref().or(ready) else {
        return ("machines", col().w(w).h(h).gap(GAP).child(top("Machines", Route::Home, w))
            .child(waiting(s, w).unwrap_or_else(|| row().w(w).h(120.0).center().child(body("Asking both computers", dim())))));
    };
    if let Some(m) = sys.look.page.as_ref().and_then(|name| snap.machine(name)) { return ("machine", one(s, m, snap.now(), w, h)); }
    let mut c = col().w(w).gap(8.0).pb(24.0).children(answer(sys, &snap.machines, snap.now(), w));
    if s.game.away() || game::machine_words(&s.game).is_some() { c = c.children(game::on_machine(&s.game, w)); }
    for m in &snap.machines {
        if m.online { c = c.child(glance(m, w)); } else if !(m.name == "acephos" && s.game.away()) { c = c.child(away(m, w)); }
    }
    ("machines", page("machines_scroll".into(), top("Machines", Route::Home, w), c, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn machine(name: &str, sections: Vec<Section>) -> Machine { Machine { name: name.into(), online: true, judged: true, sections, ..Machine::default() } }

    fn heat(level: &str, value: f32) -> Vec<Section> {
        sections(&json!([{"id": "igpu", "title": "iGPU", "level": level, "rows": [
            {"id": "use", "label": "In use", "value": "41", "unit": "%", "level": "ok", "num": 41, "share": 0.41},
            {"id": "temp", "label": "Temperature", "value": value.to_string(), "unit": "°C", "level": level, "num": value, "why": "Close to its limit"}]}]))
    }

    #[test]
    fn a_trouble_lingers_and_keeps_its_place() {
        let (mut look, t0) = (Look::default(), Instant::now());
        look.take(&[machine("a", heat("watch", 93.0)), machine("b", heat("bad", 104.0))], t0);
        let names = |l: &Look| l.troubles.iter().map(|t| t.machine.clone()).collect::<Vec<_>>();
        assert_eq!(names(&look), ["b", "a"]);
        // It eases, then rights itself: the list holds still, then lets go.
        look.take(&[machine("a", heat("watch", 93.0)), machine("b", heat("watch", 98.0))], t0 + Duration::from_secs(3));
        look.take(&[machine("a", heat("watch", 93.0)), machine("b", heat("ok", 80.0))], t0 + Duration::from_secs(6));
        assert_eq!(names(&look), ["b", "a"]);
        look.take(&[machine("a", heat("watch", 93.0)), machine("b", heat("ok", 80.0))], t0 + Duration::from_secs(30));
        assert_eq!(names(&look), ["a"]);
        // A computer that goes away takes its troubles with it.
        look.take(&[Machine { name: "a".into(), ..Machine::default() }], t0 + Duration::from_secs(33));
        assert!(look.troubles.is_empty());
    }

    #[test]
    fn rates_keep_their_scale_and_the_past_is_short() {
        let net = |v: &str, unit: &str| Reading::new("down", "Receiving", v.into(), unit);
        assert_eq!((net("22", "KB/s").height(), net("1.5", "MB/s").height()), (Some(22e3), Some(1.5e6)));
        let (mut look, t0) = (Look::default(), Instant::now());
        for i in 0..200 { look.take(&[machine("a", heat("ok", 50.0))], t0 + Duration::from_secs(i * 3)); }
        assert_eq!(look.past.len(), 1);
        assert!(look.past["a/igpu/use"].len() <= 61);
    }

    #[test]
    fn a_disk_says_what_is_left_of_it() {
        let r = |value: &str, unit: &str, more: &str| left(&Reading::new("used", "Space used", value.into(), unit).more(more.into()));
        assert_eq!([r("191", "GB", "of 256 GB"), r("33", "GB", "of 1.0 TB"), r("1.0", "TB", "of 4.0 TB"), r("7.4", "GB", "of 7.6 GB")].map(Option::unwrap), ["65 GB", "967 GB", "3.0 TB", "0.2 GB"]);
        assert_eq!((r("33", "GB", ""), r("41", "%", "Intel")), (None, None));
    }

    #[test]
    fn who_must_act_and_what_is_only_high() {
        let s = sections(&json!([{"id": "disk-a", "title": "Main disk", "level": "watch", "rows": [
            {"id": "used", "label": "Space used", "value": "250", "unit": "GB", "level": "watch", "who": "you", "why": "Almost full", "act": "Delete something big."},
            {"id": "files", "label": "File errors", "value": "2", "level": "bad", "who": "doctor", "why": "2 files are damaged", "act": "The Doctor chat looks into it.", "since": 100},
            {"id": "temp", "label": "Temperature", "value": "66", "unit": "°C", "level": "ok", "tone": "watch", "note": "Warm"}]}]));
        assert_eq!((s[0].rows[2].level, s[0].rows[2].shade(), s[0].rows[1].since), (Level::Ok, Level::Watch, Some(100.0)));
        let mut off = machine("b", s.clone());
        off.online = false;
        assert_eq!(needs(&[machine("a", s), off]), (1, 1));
        assert_eq!((sentence("almost full"), sentence("Fine!"), lasted(59.0), lasted(7300.0)), ("Almost full.".into(), "Fine!".into(), "1 minute".into(), "2 hours".into()));
    }

    #[test]
    fn every_reading_has_a_place_and_trouble_is_never_behind_more() {
        let s = sections(&json!([
            {"id": "processor", "title": "Processor", "rows": [{"id": "use", "label": "In use", "value": "4", "unit": "%", "share": 0.04, "num": 4}, {"id": "load", "label": "Load", "value": "1"}]},
            {"id": "disk-a", "title": "Main disk", "rows": [{"id": "used", "label": "Space used", "value": "4", "unit": "GB", "more": "of 9 GB"}, {"id": "errors", "label": "Damaged spots", "value": "9", "num": 9, "level": "bad"}]},
            {"id": "tide", "title": "Tide", "rows": [{"id": "x", "label": "Height", "value": "3"}]}]));
        assert_eq!(place(&s[0], &s[0].rows[1]), (BUSY, false));
        assert_eq!(place(&s[2], &s[2].rows[0]), (OTHER, true));
        let few = |i: usize| s[i].rows.iter().map(|r| (&s[i], r, true)).collect::<Vec<_>>();
        assert_eq!((gist(BUSY, &few(0)[..1]), gist(FULL, &few(1)).0), (("Processor 4%".into(), Level::Ok), "Damaged spots 9".into()));
        let m = machine("a", s);
        let mut app = Apportd::default();
        app.deck.sys.take(system::Snapshot { machines: vec![m], at: 1.0, got: Instant::now() });
        app.deck.sys.look.page = Some("a".into());
        let mut rt = rune::Runtime::new(app, |s: &Apportd, _: &mut Cx<Apportd>| view(s, 380.0, 1400.0).1, (380.0, 1400.0), rune::Env::new(true, 1.0));
        rt.update(|s, _| s.deck.sys.look.open.extend(GROUPS));
        while rt.frame(1.0 / 60.0) {}
        let shown = |rt: &rune::Runtime<Apportd>, key: &str| (0..1400).any(|y| rt.elements_at(20.0, y as f32).iter().any(|e| e.key() == Some(key)));
        assert_eq!([shown(&rt, "row/processor/use"), shown(&rt, "row/processor/load"), shown(&rt, "row/disk-a/errors"), shown(&rt, "row/tide/x")], [true, false, true, true]);
        rt.update(|s, _| { s.deck.sys.look.more.insert(BUSY); });
        while rt.frame(1.0 / 60.0) {}
        assert!(shown(&rt, "row/processor/load"));
    }

    #[test]
    fn unknown_sections_and_odd_rows_are_still_read() {
        let s = sections(&json!([{"id": "tide", "title": "Tide", "level": "new-word", "rows": [
            {"id": "x", "label": "Height", "value": 3, "unit": "m"}, {}, {"id": "l", "label": "Boats", "value": "", "list": [["Ann", 2]]}]}]));
        assert_eq!((s[0].level, s[0].rows[0].words().as_str(), s[0].rows[2].list[0].1.as_str()), (Level::Ok, "3 m", "2"));
        assert!(sections(&json!(null)).is_empty());
    }

    #[test]
    fn an_older_duo_still_fills_the_page() {
        let old = json!({"cpu": 36, "cores": 4, "mem": 7.6, "mem_free": 4.2, "disk": 111, "disk_free": 73, "battery": null, "plugged_in": null, "uptime": 90.0,
            "gpus": [{"name": "RTX 3060", "busy": 46, "mem_used": 0.4, "mem": 6.0, "temp": 87}]});
        let titles = |v: &Value| plain_sections(v).iter().map(|s| s.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&old), ["Processor", "Memory", "RTX 3060", "Disk", "Power", "System"]);
        let mut newer = old.clone();
        newer["disk_busy"] = json!(7);
        newer["gpus"] = json!([{"name": "RTX 3060", "kind": "dGPU", "busy": 46}, {"name": "AMD graphics", "kind": "iGPU", "busy": 21, "temp": null}]);
        assert_eq!(titles(&newer)[2..5], ["iGPU", "dGPU", "Disk"]);
        assert_eq!((plain_sections(&old)[3].rows[0].words().as_str(), plain_sections(&newer)[4].rows[0].words().as_str()), ("38 GB", "7%"));
    }

    /// How long a tap takes from the finger to the finished layout: `STATE=file cargo test --release --lib taps -- --ignored --nocapture`.
    #[test]
    #[ignore = "it measures"]
    fn taps_take() {
        let mut app = Apportd::default();
        let text = std::fs::read_to_string(std::env::var("STATE").unwrap()).unwrap();
        for i in 0..60 { app.deck.sys.look.take(&system::parse(&text).unwrap().machines, Instant::now() - Duration::from_secs(180 - i * 3)); }
        app.deck.sys.take(system::parse(&text).unwrap());
        app.route = Route::Machines;
        app.link.gate = connect::Gate::Open;
        let mut rt = rune::Runtime::new(app, |s: &Apportd, cx: &mut Cx<Apportd>| super::super::view(s, cx), (412.0, 890.0), rune::Env::new(true, 1.0));
        while rt.frame(1.0 / 60.0) {}
        assert!((0..890).any(|y| rt.elements_at(200.0, y as f32).iter().any(|e| e.key() == Some("machine_acephos"))), "the page is there");
        type Step<'a> = &'a dyn Fn(&mut Apportd);
        let mut time = |name: &str, f: Step, back: Step| {
            let mut all: Vec<f32> = (0..200).map(|_| {
                let at = Instant::now();
                rt.update(|s, tx| { f(s); tx.instant(); });
                rt.frame(1.0 / 120.0);
                let took = at.elapsed().as_secs_f32() * 1e3;
                rt.update(|s, tx| { back(s); tx.instant(); });
                while rt.frame(1.0 / 60.0) {}
                took
            }).collect();
            all.sort_by(f32::total_cmp);
            println!("{name}: {:.2} ms, slowest of 200 {:.2} ms", all[100], all[199]);
        };
        let open = |s: &mut Apportd| s.deck.sys.look.page = Some("acephos".into());
        let shut = |s: &mut Apportd| { s.deck.sys.look.back(); };
        time("nothing", &|_| {}, &|_| {});
        time("open a computer", &open, &shut);
        time("back to both", &|s| shut(s), &open);
        time("open a group", &|s| { s.deck.sys.look.open.insert(BUSY); }, &|s| { s.deck.sys.look.open.remove(BUSY); });
        time("show all, with all open", &|s| { s.deck.sys.look.open.extend(GROUPS); s.deck.sys.look.more.extend(GROUPS); }, &|s| { s.deck.sys.look.open.clear(); s.deck.sys.look.more.clear(); });
        time("open Machines from home", &|s| { shut(s); s.route = Route::Machines; }, &|s| s.route = Route::Home);
    }

    /// The page in a runtime without a window, showing `words` as troubles of one computer.
    fn state(words: &[&str]) -> system::Snapshot {
        let rows = |sec: usize| (0..9).map(|i| {
            let why = words.get(i).filter(|_| sec == 0);
            json!({"id": format!("r{i}"), "label": format!("Reading {i}"), "value": "7", "unit": "GB", "level": if why.is_some() { "bad" } else { "ok" }, "why": why, "share": 0.5, "more": "of 9 GB"})
        }).collect::<Vec<_>>();
        let vitals: Vec<_> = (0..6).map(|i| json!({"id": format!("s{i}"), "title": format!("Section {i}"), "level": "ok", "rows": rows(i)})).collect();
        system::parse(&json!({"at": 1, "full": true, "machines": [{"name": "a", "online": true, "vitals": vitals}]}).to_string()).unwrap()
    }

    #[test]
    fn the_page_holds_still_under_changing_troubles() {
        let long = "a reason that is long enough to need a second line on a phone, and then some more";
        let mut app = Apportd::default();
        app.deck.sys.take(state(&[]));
        app.deck.sys.look.page = Some("a".into());
        app.deck.sys.look.open.insert(OTHER);
        let mut rt = rune::Runtime::new(app, |s: &Apportd, _: &mut Cx<Apportd>| view(s, 380.0, 700.0).1, (380.0, 700.0), rune::Env::new(true, 1.0));
        let settle = |rt: &mut rune::Runtime<Apportd>| while rt.frame(1.0 / 60.0) {}; // as a phone does: no frame more than asked for
        let place = |rt: &rune::Runtime<Apportd>| {
            (240..2800).map(|q| q as f32 / 4.0).find(|y| rt.elements_at(20.0, *y).iter().any(|e| e.key() == Some("row/s1/r2"))).expect("the row is in view")
        };
        settle(&mut rt);
        rt.update(|_, tx| tx.scroll_to_instant("machine_scroll/a", 0.0, 820.0));
        settle(&mut rt);
        let was = place(&rt);
        for words in [&[long, "short"][..], &["short"], &[long, long], &[], &[long], &[long, "x", long, "x", long, long, long], &[]] {
            rt.update(|s, _| s.deck.sys.take(state(words)));
            settle(&mut rt);
            assert!((place(&rt) - was).abs() < 0.6, "{words:?} moved it by {}", place(&rt) - was);
        }
    }
}
