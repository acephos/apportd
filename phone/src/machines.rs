//! Machines: every reading of both computers. What needs a look leads, for both at once; then one
//! computer's sections, each a line that opens. `duo` names, judges and orders the readings: this
//! page knows no limits, and draws a section or row it has never seen like any other. Colour
//! means trouble and nothing else.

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
/// Troubles listed before "Show all".
const FIRST: usize = 4;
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
    pub cores: Vec<f32>,
    pub list: Vec<(String, String)>,
}

impl Reading {
    fn new(id: &str, label: &str, value: String, unit: &str) -> Self {
        Self { id: id.into(), label: label.into(), num: value.parse().ok(), value, unit: unit.into(), ..Self::default() }
    }
    fn share(mut self, share: f32) -> Self { self.share = Some(share); self }
    fn more(mut self, more: String) -> Self { self.more = more; self }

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
    /// The reading its line leads with.
    fn lead(&self) -> Option<&Reading> { self.rows.iter().find(|r| !r.value.is_empty()) }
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

/// A reading that isn't right, or was a moment ago.
struct Trouble {
    machine: String,
    section: String,
    row: String,
    /// The worst it has been while listed: its place doesn't change when it eases.
    worst: Level,
    seen: Instant,
}

/// What this page remembers between readings.
#[derive(Default)]
pub struct Look {
    /// The computer shown; empty for the first.
    chosen: String,
    /// Opened sections, by id: the other computer opens the same ones.
    open: HashSet<String>,
    troubles: Vec<Trouble>,
    all_troubles: bool,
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
                        Some(t) => (t.worst, t.seen) = (t.worst.max(r.level), at),
                        None => self.troubles.push(Trouble { machine: m.name.clone(), section: s.id.clone(), row: r.id.clone(), worst: r.level, seen: at }),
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
        if self.troubles.len() <= FIRST { self.all_troubles = false; }
    }
}

/// A section's leading reading gets a graph when it is a share or a rate; so does its companion.
fn graphed(s: &Section, r: &Reading) -> bool {
    let leads = s.lead().is_some_and(|l| l.id == r.id);
    (leads && r.id == "use" && r.share.is_some()) || (r.unit.ends_with("B/s") && s.lead().is_some_and(|l| l.unit.ends_with("B/s")) && (leads || r.id == "up"))
}

// ---------------------------------------------------------------- drawing

/// Digits that all have one width, so a changing number holds still.
fn digits(size: f32, weight: f32) -> TextStyle { TextStyle::new(size, weight).lh((size * 1.32).round()).features("'tnum' 1") }

fn fine(words: impl Into<String>, c: Color) -> El { text(words.into()).font(digits(13.0, 500.0)).color(c) }

/// Between a value and its small print.
fn soft() -> Color { Color::srgb(0xc9c9ce) }
/// The bar of a calm reading.
fn calm() -> Color { Color::srgb(0x8b8b93) }

fn hairline(w: f32) -> El { el().size(w, 1.0).fill(raised()) }

/// A value with its unit smaller beside it.
fn amount(r: &Reading, size: f32) -> El {
    let c = r.level.color(ink());
    let mut e = row().items_baseline().child(text(r.value.clone()).font(digits(size, 700.0)).color(c));
    if !r.unit.is_empty() {
        e = e.gap(if r.space().is_empty() { 1.0 } else { 4.0 })
            .child(text(r.unit.clone()).font(digits((size * 0.7).max(12.5), 600.0)).color(r.level.color(dim())));
    }
    e
}

fn bar(share: f32, c: Color, w: f32) -> El {
    let full = (w * share.clamp(0.0, 1.0)).round();
    el().size(w, 3.0).radius(1.5).fill(raised()).child(el().size(full, 3.0).radius(1.5).fill(c).motion(Spring::new(0.3, 0.0)))
}

/// Seconds a graph covers from edge to edge.
fn reach(past: &VecDeque<(Instant, f32)>) -> f32 {
    let span = past.front().zip(past.back()).map_or(0.0, |(a, b)| b.0.duration_since(a.0).as_secs_f32());
    span.clamp(PAST_AT_FIRST, PAST.as_secs_f32())
}

/// The last minutes as a line, newest at the right edge, on a scale from nothing to `most`.
fn graph(past: &VecDeque<(Instant, f32)>, most: f32, c: Color, filled: bool) -> El {
    let (newest, reach) = (past.back().map(|p| p.0), reach(past));
    let points: Vec<(f32, f32)> = past.iter()
        .map(|(t, h)| (newest.map_or(0.0, |n| n.duration_since(*t).as_secs_f32()), (h / most).clamp(0.0, 1.0))).collect();
    canvas_with(move |[w, h], _| {
        let mut shape = Shape::new();
        for run in points.chunk_by(|a, b| a.0 - b.0 < GAP_IN_TIME) {
            let line: Vec<[f32; 2]> = run.iter().map(|(ago, v)| [w - ago / reach * w, h - 1.5 - v * (h - 3.0)]).collect();
            let (Some(first), Some(last)) = (line.first().copied(), line.last().copied()) else { continue };
            if line.len() < 2 { continue; }
            if filled {
                let mut under = line.clone();
                under.extend([[last[0], h], [first[0], h]]);
                shape = shape.fill(under, c.alpha(0.10));
            }
            shape = shape.stroke_with(line, false, 1.5, LineCap::Round, c);
        }
        shape
    })
}

/// The top of a graph's scale: a share fills to 1; rates fit the highest shown, and a trickle stays low.
fn most(r: &Reading, runs: &[Option<&VecDeque<(Instant, f32)>>]) -> f32 {
    if r.share.is_some() { return 1.0; }
    runs.iter().flatten().flat_map(|p| p.iter()).fold(1e5, |a, p| p.1.max(a))
}

/// One computer's half of the switch, with how it is doing.
fn choice(m: &Machine, plays: Option<&str>, on: bool, w: f32) -> El {
    let rows = || m.sections.iter().flat_map(|s| &s.rows).filter(|r| r.level > Level::Ok);
    let (words, c) = if let Some(plays) = plays { (plays.to_owned(), dim()) } else if !m.online { ("Away".to_owned(), dim()) } else {
        match rows().count() {
            0 => (if m.judged { "All fine" } else { "Online" }.to_owned(), dim()),
            n => (format!("{n} to look at"), rows().map(|r| r.level).max().unwrap_or_default().color(dim())),
        }
    };
    let name = m.name.clone();
    press_on::<Apportd>(format!("machine_{name}"), format!("{name}, {words}"), move |s, tx| { s.deck.sys.look.chosen = name.clone(); tx.instant(); })
        .size(w, 48.0).radius(16.0).fill(if on { Color::srgb(0x2e2e34) } else { card() })
        .child(col().items_center().child(static_label(m.name.clone(), if on { ink() } else { dim() })).child(fine(words, c)))
}

/// What needs a look on either computer, or one line that nothing does.
fn troubles(sys: &SysState, machines: &[Machine], w: f32) -> Option<El> {
    let look = &sys.look;
    let iw = w - PAD * 2.0;
    let said: Vec<&Machine> = machines.iter().filter(|m| m.online && m.judged).collect();
    if said.is_empty() { return None; }
    let now = machines.iter().filter(|m| m.online).flat_map(|m| &m.sections).flat_map(|s| &s.rows).filter(|r| r.level > Level::Ok).count();
    let head = match (now, said.as_slice()) {
        (0, [one]) if machines.len() > 1 => format!("{} is fine", one.name),
        (0, _) => "Nothing needs a look".into(),
        (1, _) => "1 thing needs a look".into(),
        (n, _) => format!("{n} things need a look"),
    };
    let head = row().w(iw).h(50.0).items_center().child(text(head).font(digits(17.0, 650.0)).color(ink()));
    let mut c = col().w(w).radius(20.0).continuous_corners().fill(card()).px(PAD).child(head);
    let shown = if look.all_troubles || look.troubles.len() <= FIRST + 1 { look.troubles.len() } else { FIRST };
    for t in &look.troubles[..shown] {
        let Some((s, r)) = machines.iter().find(|m| m.name == t.machine).and_then(|m| m.sections.iter().find(|s| s.id == t.section))
            .and_then(|s| Some((s, s.row(&t.row)?))) else { continue };
        let why = if r.level == Level::Ok { "Fine again" } else { r.why.as_str() };
        let place = format!("{} {}", t.machine, s.title);
        let (key, machine, section) = (format!("{}/{}", t.section, t.row), t.machine.clone(), t.section.clone());
        c = c.child(hairline(iw)).child(
            press_on::<Apportd>(format!("trouble/{machine}/{key}"), format!("{machine}, {}, {}, {}. {why}", s.title, r.label, r.words()), move |s, tx| {
                let look = &mut s.deck.sys.look;
                look.chosen = machine.clone();
                look.open.insert(section.clone());
                look.found = Some((key.clone(), Instant::now()));
                tx.instant();
                tx.scroll_center(format!("row/{key}"));
            }).w(iw).py(11.0)
                .child(row().w(iw).gap(12.0).items_start()
                    .child(col().grow(1.0).shrink().gap(2.0)
                        .child(static_label(r.label.clone(), ink()).wrap())
                        .child(fine(if why.is_empty() { place } else { format!("{place} · {why}") }, soft()).wrap()))
                    .child(amount(r, 17.0))));
    }
    if shown < look.troubles.len() {
        c = c.child(hairline(iw)).child(
            press_on::<Apportd>("all_troubles", "Show all", |s, tx| { s.deck.sys.look.all_troubles = true; tx.instant(); })
                .size(iw, 48.0).child(static_label("Show all", dim())));
    }
    Some(c)
}

/// A disk's space, used of all: "191 / 256 GB".
fn used(r: &Reading) -> String {
    let Some(all) = r.more.strip_prefix("of ") else { return format!("{} used", r.words()) };
    let same = all.strip_suffix(&r.unit).is_some_and(|n| n.ends_with(' '));
    format!("{} / {all}", if same { r.value.clone() } else { r.words() })
}

/// The small lines beside a section's leading value: under its title, and under the value.
fn asides(s: &Section, lead: &Reading) -> ((String, Color), Option<(String, Color)>) {
    let said = |r: &Reading, words: String| (r.id.clone(), words, r.level.color(dim()));
    let room = s.row("used").filter(|r| r.id != lead.id).map(|r| said(r, used(r)));
    let second = room.or_else(|| s.row("temp").filter(|r| r.id != lead.id).map(|r| said(r, r.words())))
        .or_else(|| s.row("up").map(|r| said(r, format!("{} {}", r.label, r.words()))));
    // Trouble that the line would not show otherwise goes first.
    let hidden = s.rows.iter().filter(|r| r.level > Level::Ok && r.id != lead.id && second.as_ref().is_none_or(|(id, ..)| *id != r.id)).max_by_key(|r| r.level);
    let about = if lead.id == "use" || lead.label == s.title { &lead.more } else { &lead.label };
    let left = hidden.map_or_else(|| (about.clone(), dim()), |r| (format!("{}: {}", r.label, r.words()), r.level.color(dim())));
    let right = second.map(|(_, words, c)| (words, c)).or_else(|| (!lead.more.is_empty() && left.0 != lead.more).then(|| (lead.more.clone(), dim())));
    (left, right)
}

fn section_card(sys: &SysState, m: &Machine, s: &Section, w: f32) -> El {
    let look = &sys.look;
    let iw = w - PAD * 2.0;
    let open = look.open.contains(&s.id);
    let past = |id: &str| look.past.get(&format!("{}/{}/{id}", m.name, s.id));
    let id = s.id.clone();
    let Some(lead) = s.lead().or(s.rows.first()) else { return el() };
    let ((left, left_c), right) = asides(s, lead);
    let drawn = if graphed(s, lead) { past(&lead.id).filter(|p| p.len() >= ENOUGH) } else { None };
    let companion = s.row("up").filter(|r| drawn.is_some() && graphed(s, r));
    let line = row().w(iw).h(66.0).items_center().gap(12.0)
        .child(col().grow(1.0).shrink().gap(1.0)
            .child(static_label(s.title.clone(), ink()).truncate())
            .child(fine(left, left_c).truncate()))
        .children(drawn.filter(|_| !open && left_c == dim() && s.title.chars().count() < 15).map(|p| graph(p, most(lead, &[Some(p)]), lead.level.color(dim()), false).size(76.0, 26.0)))
        .child(col().min_w(112.0).items_end().gap(1.0)
            .child(amount(lead, if lead.value.chars().count() > 10 { 15.0 } else { 19.0 }))
            .children(right.map(|(words, c)| fine(words, c).max_w(150.0).truncate())))
        .child(el().size(14.0, 14.0).rotate(if open { std::f32::consts::PI } else { 0.0 }).child(icon(&icons::DOWN, 14.0).color(dim())));
    let mut c = col().key(format!("section/{}", s.id)).w(w).radius(20.0).continuous_corners().fill(card()).items_center()
        .child(press_on::<Apportd>(format!("open/{}", s.id), format!("{}, {}", s.title, lead.words()), move |s, tx| {
            let open = &mut s.deck.sys.look.open;
            if !open.remove(&id) { open.insert(id.clone()); }
            tx.instant();
        }).press_scale(1.0).w(w).child(line));
    if !open { return c; }
    if let Some(p) = drawn {
        let other = companion.and_then(|r| past(&r.id));
        let scale = most(lead, &[Some(p), other]);
        let time = match (reach(p) / 60.0).round() { m if m <= 1.0 => "the last minute".to_owned(), m => format!("the last {m:.0} minutes") };
        let words = match companion {
            Some(r) => format!("{}, and {} in grey, over {time}", lead.label, r.label.to_lowercase()),
            None => { let mut t = time.clone(); t.replace_range(..1, "T"); t }
        };
        c = c.child(col().w(iw).gap(6.0).pb(12.0)
            .child(el().size(iw, 56.0)
                .children(other.map(|o| graph(o, scale, dim().alpha(0.6), false).size(iw, 55.0).absolute(0.0, 0.0)))
                .child(graph(p, scale, lead.level.color(ink()), true).size(iw, 55.0).absolute(0.0, 0.0))
                .child(hairline(iw).absolute(0.0, 55.0)))
            .child(fine(words, dim())));
    }
    for r in &s.rows {
        let marked = look.found.as_ref().is_some_and(|(key, at)| at.elapsed() < Duration::from_secs(4) && *key == format!("{}/{}", s.id, r.id));
        c = c.child(el().key(format!("row/{}/{}", s.id, r.id)).w(w).px(PAD).fill(if marked { Color::srgb(0x2e2e34) } else { card() }).child(reading(r, iw)));
    }
    c.pb(8.0)
}

fn reading(r: &Reading, w: f32) -> El {
    let small_print = [(&r.why, ink()), (&r.more, dim())].into_iter().filter(|(t, _)| !t.is_empty()).map(|(t, c)| fine(t.clone(), c).wrap());
    let mut c = col().w(w).py(9.0).gap(7.0).child(row().w(w).gap(14.0).items_start()
        .child(col().grow(1.0).shrink().gap(1.0)
            .child(text(r.label.clone()).font(TextStyle::new(15.0, 500.0).lh(21.0)).color(soft()).wrap())
            .children(small_print))
        .children((!r.value.is_empty()).then(|| amount(r, 16.0))));
    if let Some(share) = r.share { c = c.child(bar(share, r.level.color(calm()), w)); }
    if !r.cores.is_empty() {
        let (n, gap) = (r.cores.len() as f32, if r.cores.len() > 16 { 2.0 } else { 5.0 });
        let each = (w - gap * (n - 1.0)) / n;
        c = c.child(row().w(w).h(34.0).gap(gap).children(r.cores.iter().map(|p| {
            let full = (34.0 * (p / 100.0).clamp(0.0, 1.0)).max(2.0);
            el().size(each, 34.0).radius(3.0).fill(raised()).child(el().size(each, full).radius(3.0).fill(calm()).absolute(0.0, 34.0 - full))
        })));
    }
    c.children(r.list.iter().map(|(name, value)| row().w(w).gap(14.0).items_center()
        .child(fine(name.clone(), ink()).grow(1.0).shrink().truncate())
        .child(fine(value.clone(), dim()))))
}

/// The chats and jobs at work on it.
fn doing(m: &Machine, now: f64, w: f32) -> El {
    let iw = w - PAD * 2.0;
    let line = |name: &str, what: String| row().w(iw).gap(12.0).items_center()
        .child(static_label(name.to_owned(), ink()).grow(1.0).shrink().truncate()).child(fine(what, dim()));
    let mut c = col().w(w).radius(20.0).continuous_corners().fill(card()).px(PAD).py(14.0).gap(9.0)
        .child(fine(if m.chats.is_empty() && m.jobs.is_empty() { "Nothing at work here" } else { "At work here" }, dim()));
    for chat in &m.chats { c = c.child(line(chat, "Chat".into())); }
    for j in &m.jobs { c = c.child(line(&j.name, job_words(j, now))); }
    c
}

pub fn view(s: &Apportd, w: f32, h: f32) -> El {
    let sys = &s.deck.sys;
    let ready = sys.snap.as_ref().filter(|snap| snap.machines.iter().any(|m| !m.sections.is_empty()));
    // acephos that is away on purpose says nothing about itself: what it said last is over.
    let hidden = ready.filter(|_| s.game.away()).map(|snap| system::Snapshot { at: snap.at, got: snap.got, machines: snap.machines.iter().cloned().map(|m| if m.name == "acephos" { Machine { online: false, ..m } } else { m }).collect() });
    let Some(snap) = hidden.as_ref().or(ready) else {
        return col().w(w).h(h).gap(GAP).child(top("Machines", Route::Home, w))
            .child(waiting(s, w).unwrap_or_else(|| row().w(w).h(120.0).center().child(body("Asking both computers", dim()))));
    };
    let look = &sys.look;
    let m = snap.machine(&look.chosen).unwrap_or(&snap.machines[0]);
    let count = snap.machines.len() as f32;
    let whole = w - 52.0 - GAP;
    let half = (whole - 4.0) / count;
    let head = row().w(w).h(52.0).gap(GAP)
        .child(glyph_on::<Apportd>(0, "sys_back", "Back", &icons::LEFT, (52.0, 52.0), |s, tx| { s.route = Route::Home; tx.instant(); }))
        .child(row().size(whole, 52.0).radius(18.0).continuous_corners().fill(card()).px(2.0).items_center()
            .children(snap.machines.iter().map(|each| choice(each, game::machine_words(&s.game).filter(|_| each.name == "acephos"), each.name == m.name, half))));
    let plays = m.name == "acephos" && s.game.away();
    let mut c = col().w(w).gap(8.0).pb(24.0).children(troubles(sys, &snap.machines, w).filter(|_| !plays)).children(if m.name == "acephos" { game::on_machine(&s.game, w) } else { None });
    if m.online {
        c = c.children(m.sections.iter().map(|section| section_card(sys, m, section, w)));
    } else if !plays {
        let mut why = if m.why.is_empty() { "No answer".to_owned() } else { m.why.clone() };
        if let Some(first) = why.get(..1) { why.replace_range(..1, &first.to_uppercase()); }
        c = c.child(col().w(w).radius(20.0).continuous_corners().fill(card()).px(PAD).py(16.0).gap(6.0)
            .child(static_label(format!("{} is away", m.name), ink()))
            .child(fine(why, dim()).wrap())
            .child(fine("Shut or out of reach. Its jobs wait, and new ones go to the other computer.", dim()).wrap()));
    }
    if m.online || !m.jobs.is_empty() { c = c.child(doing(m, snap.now(), w)); }
    col().w(w).h(h).gap(GAP).child(head)
        .child(col().key("machines_scroll").w(w).h(h - 52.0 - GAP).scroll(ScrollSpec::default()).scroll_anchor().scroll_margin(60.0).child(c))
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
    fn a_disk_says_what_is_used_of_all() {
        let r = |value: &str, unit: &str, more: &str| used(&Reading::new("used", "Space used", value.into(), unit).more(more.into()));
        assert_eq!([r("191", "GB", "of 256 GB"), r("33", "GB", "of 1.0 TB"), r("33", "GB", "")], ["191 / 256 GB", "33 GB / 1.0 TB", "33 GB used"]);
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
        assert_eq!((plain_sections(&old)[3].lead().unwrap().words().as_str(), plain_sections(&newer)[4].lead().unwrap().words().as_str()), ("38 GB", "7%"));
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
        app.deck.sys.look.open.extend(["s0".to_owned(), "s1".to_owned(), "s2".to_owned()]);
        let mut rt = rune::Runtime::new(app, |s: &Apportd, _: &mut Cx<Apportd>| view(s, 380.0, 700.0), (380.0, 700.0), rune::Env::new(true, 1.0));
        let settle = |rt: &mut rune::Runtime<Apportd>| while rt.frame(1.0 / 60.0) {}; // as a phone does: no frame more than asked for
        let place = |rt: &rune::Runtime<Apportd>| {
            (240..2800).map(|q| q as f32 / 4.0).find(|y| rt.elements_at(20.0, *y).iter().any(|e| e.key() == Some("row/s1/r2"))).expect("the row is in view")
        };
        settle(&mut rt);
        rt.update(|_, tx| tx.scroll_to_instant("machines_scroll", 0.0, 820.0));
        settle(&mut rt);
        let was = place(&rt);
        for words in [&[long, "short"][..], &["short"], &[long, long], &[], &[long], &[long, "x", long, "x", long, long, long], &[]] {
            rt.update(|s, _| s.deck.sys.take(state(words)));
            settle(&mut rt);
            assert!((place(&rt) - was).abs() < 0.6, "{words:?} moved it by {}", place(&rt) - was);
        }
    }
}
