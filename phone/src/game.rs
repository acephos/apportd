//! Gaming: acephos restarts into Windows, and everything here knows that it does. `game app` on
//! omace carries it out and says how it stands (`~/Projects/duo/game/APP.md`); this shows a tap at once
//! and settles on what that says. A wish goes out once: after a lost line the state is read, never
//! the wish repeated.

use super::deck::{GAMING, WallSpec, IC_WALLS};
use super::rules::care::Care;
use super::ui::*;
use super::*;
use rune::{Icon, Image, WakeKey, icon};
use serde_json::Value;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Without an answer for this long the wish didn't arrive, or omace's side hangs.
const ANSWER: Duration = Duration::from_secs(8);
/// A wish that was granted shows this long before the state has to agree.
const AGREES: Duration = Duration::from_millis(1500);
/// How old a wish may be when a line that broke is back: older, the owner has looked at something else since.
pub const FRESH: Duration = Duration::from_secs(3);
const CLOCK: WakeKey = WakeKey::new(0x6761_6d65);
const REST: WakeKey = WakeKey::new(0x6761_7265);

pub static IC_GAME: Icon = Icon {
    name: "app-game",
    view: 256.0,
    body: r##"<path d="M84,70 L172,70 C204,70 218,92 226,134 C232,168 228,194 206,194 C186,194 178,164 158,164 L98,164 C78,164 70,194 50,194 C28,194 24,168 30,134 C38,92 52,70 84,70 Z" fill="none" stroke="currentColor" stroke-width="18" stroke-linejoin="round"/><path d="M92,98 L92,134 M74,116 L110,116" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><circle cx="154" cy="126" r="10" fill="currentColor"/><circle cx="178" cy="104" r="10" fill="currentColor"/>"##,
};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Phase {
    /// acephos runs Omarchy, or is just shut or away.
    #[default]
    Home,
    Waiting,
    Leaving,
    Gaming,
    Coming,
}

/// Something at work on acephos.
#[derive(Clone, PartialEq, Debug)]
pub struct Work { what: String, who: String, left: Option<f64> }

#[derive(Clone, Default, Debug)]
pub struct State {
    pub phase: Phase,
    began: f64,
    busy: Vec<Work>,
    /// Whether the laptop itself runs, as far as omace can tell.
    pc: Option<bool>,
    pub why: String,
    undo: bool,
    walls: Vec<String>,
    wall: String,
    last: Option<f64>,
}

/// What `M` said: when, and the state, or that omace's side doesn't run.
pub struct Said { pub at: f64, pub state: Option<State>, pub raw: String }

/// The answer to a wish.
#[derive(Debug)]
pub enum Answer { Yes, Ask(Vec<Work>), No(String) }

fn works(v: &Value) -> Vec<Work> {
    let s = |v: &Value| v.as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
    v.as_array().into_iter().flatten().map(|b| Work { what: s(&b["what"]), who: s(&b["who"]), left: b["left"].as_f64() }).collect()
}

/// `NOW {state}` or `NOW null`.
pub fn read(rest: &str) -> Option<Said> {
    let (at, words) = rest.split_once(' ')?;
    let v: Value = serde_json::from_str(words).ok()?;
    let n = |v: &Value| v.as_f64().unwrap_or(0.0);
    let state = if v.is_null() { None } else {
        Some(State {
            phase: match v["state"].as_str()? { "waiting" => Phase::Waiting, "leaving" => Phase::Leaving, "gaming" => Phase::Gaming, "coming" => Phase::Coming, _ => Phase::Home },
            began: n(&v["began"]), busy: works(&v["busy"]), pc: match v["pc"].as_str() { Some("on") => Some(true), Some("off") => Some(false), _ => None },
            why: v["why"].as_str().unwrap_or_default().to_owned(), undo: v["undo"] == true,
            walls: v["walls"].as_array().into_iter().flatten().filter_map(|w| w.as_str().map(str::to_owned)).collect(),
            wall: v["wall"].as_str().unwrap_or_default().to_owned(),
            last: v["last"]["began"].as_f64().zip(v["last"]["ended"].as_f64()).map(|(b, e)| e - b).filter(|s| *s >= 60.0),
        })
    };
    Some(Said { at: at.parse().ok()?, state, raw: rest.to_owned() })
}

/// `ID {answer}`.
pub fn read_answer(rest: &str) -> Option<(String, Answer)> {
    let (id, words) = rest.split_once(' ')?;
    let v: Value = serde_json::from_str(words).ok()?;
    let why = v["why"].as_str().filter(|w| !w.is_empty());
    Some((id.to_owned(), match (v["ok"] == true, v["ask"] == true) {
        (true, _) => Answer::Yes,
        (_, true) => Answer::Ask(works(&v["busy"])),
        _ => Answer::No(why.unwrap_or("That didn't work").to_owned()),
    }))
}

struct Wish { what: &'static str, id: String, at: Instant, granted: Option<Instant> }

/// What shows: the state, or what it will be after the owner's last tap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face { Missing, Start, Ask, Waiting, Ready, Leaving, Gaming, Coming }

#[derive(Default)]
pub struct Game {
    /// The last word; none until omace has said anything about gaming.
    said: Option<Said>,
    got: Option<Instant>,
    /// Whether it was said on the line that is open now.
    live: bool,
    wish: Option<Wish>,
    /// What runs on acephos, while the owner is asked about it.
    ask: Option<Vec<Work>>,
    /// Why the last wish didn't come true.
    note: Option<String>,
    care: Care,
    count: u32,
    name: String,
    pub walls: Vec<&'static WallSpec>,
    /// The gaming wall that shows, and the one omace said last.
    pub wall: String,
    pub said_wall: String,
    /// The picture of the wall that is on, by its name.
    pub picture: Option<(&'static str, Image)>,
}

impl Game {
    fn state(&self) -> Option<&State> { self.said.as_ref()?.state.as_ref() }

    /// omace's clock now, in unix seconds.
    fn now(&self) -> f64 { self.said.as_ref().map_or(0.0, |s| s.at) + self.got.map_or(0.0, |g| g.elapsed().as_secs_f64()) }

    /// Seconds since the gaming began, or 0.
    fn played(&self) -> f64 { self.state().filter(|s| s.began > 0.0).map_or(0.0, |s| (self.now() - s.began).max(0.0)) }

    pub fn known(&self) -> bool { self.said.is_some() }

    pub fn raw(&self) -> &str { self.said.as_ref().map_or("", |s| &s.raw) }

    /// What omace says is so, whatever the owner has tapped since.
    pub fn phase(&self) -> Phase { self.state().map_or(Phase::Home, |s| s.phase) }

    /// Whether the walls are those for gaming.
    pub fn plays(&self) -> bool { self.phase() != Phase::Home && !self.walls.is_empty() }

    /// Whether acephos is away on purpose.
    pub fn away(&self) -> bool { matches!(self.phase(), Phase::Gaming | Phase::Coming) }

    pub fn wall_spec(&self) -> Option<&'static WallSpec> { self.walls.iter().find(|w| w.id == self.wall).or(self.walls.first()).copied() }

    pub fn face(&self) -> Face {
        match self.wish.as_ref().map(|w| w.what) {
            Some("go" | "now") => return Face::Ready,
            Some("after") => return Face::Waiting,
            Some(_) => return Face::Start,
            None => {}
        }
        let Some(s) = self.state() else { return Face::Missing };
        match s.phase {
            Phase::Home if self.ask.is_some() => Face::Ask,
            Phase::Home => Face::Start,
            Phase::Waiting => Face::Waiting,
            Phase::Leaving => Face::Leaving,
            Phase::Gaming => Face::Gaming,
            Phase::Coming => Face::Coming,
        }
    }

    /// What the buttons stand for.
    fn offer(&self) -> String {
        match self.face() {
            Face::Ready => "cancel".into(),
            Face::Leaving => if self.state().is_some_and(|s| s.undo) { "cancel".into() } else { String::new() },
            Face::Gaming => if self.state().is_some_and(|s| s.pc == Some(true)) { String::new() } else { "home".into() },
            Face::Missing | Face::Coming => String::new(),
            f => format!("{f:?}"),
        }
    }

    /// Whether the last wish is so.
    fn agrees(&self) -> bool {
        let phase = self.phase();
        match self.wish.as_ref().map(|w| w.what) {
            Some("go" | "now") => matches!(phase, Phase::Leaving | Phase::Gaming),
            Some("after") => matches!(phase, Phase::Waiting | Phase::Leaving | Phase::Gaming),
            Some(_) => phase == Phase::Home,
            None => true,
        }
    }

    /// omace said how it stands.
    pub fn hear(&mut self, said: Said, live: bool) {
        let was = self.phase();
        if let Some(s) = &said.state {
            self.said_wall.clone_from(&s.wall);
            if self.walls.iter().map(|w| w.id).ne(s.walls.iter().map(String::as_str)) { self.walls = s.walls.iter().map(|w| spec(w)).collect(); }
        }
        (self.said, self.got, self.live) = (Some(said), Some(Instant::now()), live);
        if self.phase() != was { (self.ask, self.note) = (None, None); }
        // Until a wish is answered, a state may be one from before it.
        if self.wish.as_ref().is_some_and(|w| w.granted.is_some()) && self.agrees() { self.wish = None; }
    }

    pub fn lost(&mut self) { self.live = false; }

    /// Returns whether there is something new to show.
    pub fn answered(&mut self, id: &str, answer: Answer) -> bool {
        if self.wish.as_ref().is_none_or(|w| w.id != id) { return false; }
        match answer {
            Answer::Yes => {
                if self.agrees() { self.wish = None; } else if let Some(w) = &mut self.wish { w.granted = Some(Instant::now()); }
            }
            Answer::Ask(work) => (self.wish, self.ask) = (None, Some(work)),
            Answer::No(why) => (self.wish, self.note) = (None, Some(why)),
        }
        // The owner's own tap led here: enough of a rest for the second half of a double tap.
        self.care.opened(self.offer(), Instant::now());
        true
    }

    /// Whatever is due. `shown` while a page shows any of this.
    fn poll(&mut self, shown: bool, tx: &mut Tx) -> bool {
        let (mut changed, mut next) = (false, Duration::MAX);
        if let Some(w) = &self.wish {
            let (since, long) = w.granted.map_or((w.at, ANSWER), |g| (g, AGREES));
            match long.checked_sub(since.elapsed()).filter(|l| !l.is_zero()) {
                Some(left) => next = left,
                None => {
                    if w.granted.is_none() { self.note = Some("omace didn't answer. Look at what is so now, then try again".into()); }
                    (self.wish, changed) = (None, true);
                }
            }
        }
        let now = Instant::now();
        changed |= self.care.see(self.offer(), now);
        let was = self.care.dim();
        if let Some(left) = self.care.left(now) { tx.wake_after_key(REST, left); }
        changed |= was != self.care.dim();
        if shown && self.phase() == Phase::Gaming {
            next = next.min(Duration::from_secs_f64(60.05 - self.played() % 60.0));
        }
        if next < Duration::MAX { tx.wake_after_key(CLOCK, next + Duration::from_millis(2)); }
        changed
    }
}

/// A gaming wall by its name; one this version doesn't know shows with its name alone.
fn spec(id: &str) -> &'static WallSpec {
    if let Some(known) = GAMING.iter().find(|w| w.id == id) { return known; }
    let mut name = id.replace(['-', '_'], " ");
    if let Some(c) = name.get_mut(..1) { c.make_ascii_uppercase(); }
    let (id, name): (&'static str, &'static str) = (Box::leak(id.to_owned().into_boxed_str()), Box::leak(name.into_boxed_str()));
    Box::leak(Box::new(WallSpec { id, name, short: name, detail: "", accent: 0xf5f5f7, icon: &IC_WALLS, picture: None }))
}

impl Apportd {
    pub fn poll_game(&mut self, tx: &mut Tx) -> bool {
        let shown = matches!(self.route, Route::Home | Route::Game | Route::Machines);
        // Read while the page is still to be opened, so that it opens with it.
        if self.game.plays() && let (Some(wall), Some(wake)) = (self.game.wall_spec(), &self.wake) && self.game.picture.as_ref().is_none_or(|(id, _)| *id != wall.id) {
            let images = self.images.get_or_insert_with(|| rune::ImageCache::new(wake.clone()));
            self.game.picture = wall.picture.map(|jpeg| (wall.id, images.load(jpeg)));
        }
        self.game.poll(shown, tx)
    }

    /// One of the buttons: it counts when the owner had time to see what it stands for.
    fn wish(&mut self, what: &'static str, tx: &mut Tx) {
        let (g, now) = (&mut self.game, Instant::now());
        if !g.live { return; }
        g.care.see(g.offer(), now);
        if !g.care.tap(now) { if let Some(left) = g.care.left(now) { tx.wake_after_key(REST, left); } return; }
        if g.name.is_empty() { g.name = format!("{:x}", SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64)); }
        g.count += 1;
        let id = format!("{}-{}", g.name, g.count);
        let line = format!("M {id} {what}");
        g.wish = Some(Wish { what, id, at: now, granted: None });
        (g.ask, g.note) = (None, None);
        g.care.opened(g.offer(), now);
        self.send(line);
        tx.instant();
    }

    pub fn open_game(&mut self, from: Route, tx: &mut Tx) {
        self.game_from = from;
        // A question left open earlier is asked anew: what runs has changed since.
        if self.route != Route::Game { (self.game.ask, self.game.note) = (None, None); }
        self.game.care.opened(self.game.offer(), Instant::now());
        self.route = Route::Game;
        tx.instant();
    }
}

// ---------------------------------------------------------------- words

/// "1 h 12 min".
fn span(secs: f64) -> String {
    let m = (secs.max(0.0) / 60.0) as u64;
    if m < 60 { format!("{m} min") } else { format!("{} h {} min", m / 60, m % 60) }
}

fn sentence(s: &str) -> String { if s.ends_with(['.', '!', '?']) { s.to_owned() } else { format!("{s}.") } }

/// The line under the name on the home page and in Machines.
pub fn words(g: &Game) -> String {
    let s = g.state();
    match g.face() {
        Face::Missing => "Not available".into(),
        Face::Start if s.is_some_and(|s| !s.why.is_empty()) => "It didn't work last time".into(),
        Face::Start => "Restart acephos into Windows".into(),
        Face::Ask => "acephos is still working".into(),
        Face::Waiting => match s.map(|s| s.busy.as_slice()) {
            Some([one]) if !one.what.is_empty() => format!("Starts after {}", one.what),
            _ => "Starts once acephos is done".into(),
        },
        Face::Ready => "Getting ready".into(),
        Face::Leaving => "Restarting acephos".into(),
        Face::Gaming if s.is_some_and(|s| s.pc == Some(false)) => "The laptop is off or asleep".into(),
        Face::Gaming => match g.played() { p if p < 60.0 => "Playing".into(), p => format!("Playing for {}", span(p)) },
        Face::Coming => "acephos is back".into(),
    }
}

/// In place of "Away" for acephos; none while it is as usual.
pub fn machine_words(g: &Game) -> Option<&'static str> {
    match g.phase() { Phase::Home | Phase::Waiting => None, Phase::Leaving => Some("Restarting"), Phase::Gaming => Some("Gaming"), Phase::Coming => Some("Coming back") }
}

// ---------------------------------------------------------------- drawing

fn button(g: &Game, key: &'static str, name: &'static str, what: &'static str, w: f32, strong: bool) -> El {
    let ready = g.live && !g.care.dim();
    plain_on::<Apportd>(key, name, (w, 56.0), strong && ready, move |s, tx| s.wish(what, tx)).opacity(if ready { 1.0 } else { 0.5 })
}

fn list(work: &[Work], w: f32) -> El {
    col().w(w).gap(10.0).children(work.iter().take(6).map(|b| {
        let left = b.left.map(|l| if l < 60.0 { "under a minute".to_owned() } else { format!("about {}", span(l + 30.0)) });
        let under = [Some(b.who.clone()).filter(|w| !w.is_empty()), left].into_iter().flatten().collect::<Vec<_>>().join(", ");
        col().w(w).gap(1.0).child(static_label(if b.what.is_empty() { "Something".to_owned() } else { let mut c = b.what.chars(); c.next().into_iter().flat_map(char::to_uppercase).chain(c).collect() }, ink()).truncate())
            .children((!under.is_empty()).then(|| text(under).font(TextStyle::new(13.5, 500.0).lh(18.0)).color(dim()).truncate()))
    })).children((work.len() > 6).then(|| small(format!("and {} more", work.len() - 6), dim())))
}

/// How it stands, with what the owner can do about it.
pub fn panel(g: &Game, w: f32) -> El {
    let iw = w - 44.0;
    let half = (iw - GAP) / 2.0;
    let none = State::default();
    let s = g.state().unwrap_or(&none);
    let face = g.face();
    let words = |t: &str| body(t, dim()).w(iw).wrap();
    let head = |t: &str| col().w(iw).gap(6.0).child(heading(t));
    let note = |c: El, why: &str| c.child(body(sentence(why), orange()).w(iw).wrap());
    let mut c = col().w(w).px(22.0).py(22.0).gap(20.0).radius(28.0).continuous_corners().fill(card());
    c = c.child(match face {
        Face::Missing => head("Play on acephos").child(words("omace's gaming program isn't running, so nothing can be started from here.")),
        Face::Start => head("Play on acephos").child(words("Restarts acephos into Windows. What runs there is put away first, and goes on when you are back."))
            .children(s.last.map(|l| words(&format!("Last time you played {}.", span(l))))),
        Face::Ask => head("acephos is still working").child(words("If you go now, this goes on when you are back.")),
        Face::Waiting => head("Gaming starts after this").child(words("No new work starts there until then.")),
        Face::Ready => head("Getting ready").child(words("Looking at what runs on acephos.")),
        Face::Leaving => head("Restarting into Windows").child(words(if s.undo { "Putting acephos's work away." } else { "Too late to cancel. It takes about a minute." })),
        Face::Gaming => {
            let played = g.played();
            col().w(iw).gap(6.0).child(body(if s.pc == Some(false) { "Gaming mode is on" } else { "You are playing" }, dim()))
                .child(text(if played < 60.0 { "Just started".to_owned() } else { span(played) }).font(TextStyle::new(40.0, 700.0).lh(48.0).features("'tnum' 1")).color(ink()))
                .child(words(match s.pc {
                    Some(true) => "Restart Windows when you are done. acephos comes back by itself.",
                    Some(false) => "The laptop is off or asleep. This stays on until it is back.",
                    None => "Restart Windows when you are done. omace can't tell right now whether the laptop is on.",
                }))
        }
        Face::Coming => head("Welcome back").child(words("acephos is up again and goes on with its work.")),
    });
    match face {
        Face::Ask => c = c.child(list(g.ask.as_deref().unwrap_or_default(), iw)),
        Face::Waiting if !s.busy.is_empty() => c = c.child(list(&s.busy, iw)),
        _ => {}
    }
    if let Some(why) = &g.note { c = note(c, why); } else if face == Face::Start && g.wish.is_none() && !s.why.is_empty() { c = note(c, &s.why); }
    let pair = |a: El, b: El| row().w(iw).gap(GAP).child(a).child(b);
    let buttons = match face {
        Face::Start => Some(button(g, "game_go", "Start gaming", "go", iw, true)),
        Face::Ask => Some(col().w(iw).gap(GAP).child(button(g, "game_after", "After this finishes", "after", iw, true))
            .child(pair(button(g, "game_now", "Go now", "now", half, false), button(g, "game_not", "Not now", "cancel", half, false)))),
        Face::Waiting => Some(pair(button(g, "game_now", "Go now", "now", half, false), button(g, "game_cancel", "Cancel", "cancel", half, false))),
        Face::Ready => Some(button(g, "game_cancel", "Cancel", "cancel", iw, false)),
        Face::Leaving if s.undo => Some(button(g, "game_cancel", "Cancel", "cancel", iw, false)),
        Face::Gaming if s.pc != Some(true) => Some(button(g, "game_home", "Leave gaming mode", "home", iw, false)),
        _ => None,
    };
    c.children(buttons)
}

/// The line on Machines and home that leads to the page.
fn line(g: &Game, key: &'static str, w: f32, h: f32, from: Route) -> El {
    let on = !matches!(g.face(), Face::Missing | Face::Start | Face::Ask);
    let (fill, fg) = if on { (ink(), black()) } else { (if from == Route::Home { card() } else { raised() }, ink()) };
    surface(press_on::<Apportd>(key, format!("Gaming, {}", words(g)), move |s, tx| s.open_game(from, tx)), if from == Route::Home { raised() } else { card() })
        .size(w, h).radius(if from == Route::Home { 28.0 } else { 20.0 })
        .child(row().w(w - 36.0).items_center().gap(14.0)
            .child(el().size(52.0, 52.0).radius(16.0).continuous_corners().fill(fill).center().child(icon(&IC_GAME, 27.0).color(fg)))
            .child(col().grow(1.0).shrink().gap(2.0)
                .child(text("Gaming").font(TextStyle::new(if from == Route::Home { 20.0 } else { 17.0 }, 700.0).lh(24.0)).color(ink()))
                .child(text(words(g)).font(TextStyle::new(14.0, 500.0).lh(18.0)).color(dim()).truncate())))
}

pub fn pad(g: &Game, w: f32) -> Option<El> { g.known().then(|| line(g, "pad_game", w, 88.0, Route::Home)) }

/// For acephos in Machines: a line that leads here, or all of it once it is under way.
pub fn on_machine(g: &Game, w: f32) -> Option<El> {
    if !g.known() { return None; }
    Some(if g.phase() == Phase::Home { line(g, "machine_game", w, 80.0, Route::Machines) } else { panel(g, w) })
}

pub fn view(s: &Apportd, w: f32, h: f32) -> El {
    let from = s.game_from;
    col().w(w).h(h).gap(GAP).child(system::top("Gaming", from, w))
        .child(col().key("game_scroll").w(w).h(h - 52.0 - GAP).scroll(rune::ScrollSpec::default()).child(panel(&s.game, w)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(state: &str, more: &str) -> Said { read(&format!(r#"1798040100 {{"state":"{state}","since":1798040000,"began":1798036200,"busy":[],"pc":"on","why":"","undo":true,"walls":["arcade","deep-space"],"wall":"arcade"{more}}}"#)).unwrap() }

    /// An app whose words to omace land in the list.
    fn app() -> (Apportd, Receiver<String>) {
        let mut a = Apportd::default();
        let (out, sent) = channel();
        a.deck.out = Some(out);
        a.game.hear(said("home", ""), true);
        (a, sent)
    }
    fn tap(a: &mut Apportd, what: &'static str) { let mut rt = rune::Runtime::new((), |(), _: &mut Cx<()>| el(), (10.0, 10.0), rune::Env::new(true, 1.0)); rt.update(|_, tx| a.wish(what, tx)); }
    fn rested(a: &mut Apportd) { a.game.care = Care::default(); }

    #[test]
    fn a_tap_shows_at_once_and_a_double_tap_is_one_tap() {
        let (mut a, sent) = app();
        rested(&mut a);
        a.game.care.see(a.game.offer(), Instant::now() - Duration::from_secs(9));
        tap(&mut a, "go");
        assert_eq!(a.game.face(), Face::Ready);
        tap(&mut a, "cancel");
        assert_eq!((a.game.face(), sent.try_iter().count()), (Face::Ready, 1), "the second half of a double tap cancelled");
    }

    fn wished(a: &mut Apportd, sent: &Receiver<String>, what: &'static str) -> String {
        rested(a);
        a.game.care.see(a.game.offer(), Instant::now() - Duration::from_secs(9));
        tap(a, what);
        let line = sent.try_iter().last().expect("it goes out");
        line.split(' ').nth(1).unwrap().to_owned()
    }

    #[test]
    fn it_settles_on_what_omace_says() {
        let (mut a, sent) = app();
        let id = wished(&mut a, &sent, "go");
        // An older state crosses the wish; the answer comes before the new one.
        a.game.hear(said("home", r#","pc":"off""#), true);
        assert_eq!(a.game.face(), Face::Ready);
        assert!(a.game.answered(&id, Answer::Yes) && a.game.face() == Face::Ready);
        a.game.hear(said("leaving", ""), true);
        assert!(a.game.wish.is_none() && a.game.face() == Face::Leaving);
        // An answer to something else changes nothing.
        assert!(!a.game.answered("x", Answer::No("no".into())));
        let id = wished(&mut a, &sent, "cancel");
        assert_eq!(a.game.face(), Face::Start);
        a.game.answered(&id, Answer::No("Windows is starting".into()));
        assert_eq!((a.game.face(), a.game.note.as_deref()), (Face::Leaving, Some("Windows is starting")));
        a.game.hear(said("gaming", ""), true);
        assert!(a.game.note.is_none() && words(&a.game) == "Playing for 1 h 5 min", "{}", words(&a.game));
    }

    #[test]
    fn with_work_running_it_asks() {
        let (mut a, sent) = app();
        let id = wished(&mut a, &sent, "go");
        let (_, answer) = read_answer(r#"7 {"id":7,"ok":false,"ask":true,"busy":[{"what":"wall\nbuild","who":"apportd","left":90},{}]}"#).unwrap();
        a.game.answered(&id, answer);
        assert_eq!((a.game.face(), a.game.ask.as_ref().unwrap()[0].what.as_str()), (Face::Ask, "wall build"));
        let id = wished(&mut a, &sent, "after");
        assert_eq!(a.game.face(), Face::Waiting);
        a.game.answered(&id, Answer::Yes);
        a.game.hear(said("waiting", ""), true);
        assert!(a.game.plays() && a.game.wish.is_none());
    }

    #[test]
    fn nothing_goes_out_before_the_state_is_known_on_this_line() {
        let (mut a, sent) = app();
        a.game.lost();
        tap(&mut a, "go");
        assert_eq!((sent.try_iter().count(), a.game.face()), (0, Face::Start));
        let mut old = Game::default();
        assert!(!old.known() && old.offer().is_empty());
        old.hear(read("5 null").unwrap(), true);
        assert_eq!((old.face(), words(&old).as_str()), (Face::Missing, "Not available"));
    }

    #[test]
    fn the_walls_change_while_gaming_and_come_back() {
        let (mut a, _sent) = app();
        assert_eq!((a.walls_now().0.len(), a.walls_now().1.id), (8, "ribbons"));
        a.game.hear(said("gaming", ""), true);
        assert_eq!(a.walls_now().0.iter().map(|w| w.name).collect::<Vec<_>>(), ["Arcade", "Deep space"]);
        assert_eq!((a.step_id(1), a.step_id(-1)), ("deep-space", "deep-space"));
        a.game.hear(said("home", ""), true);
        assert_eq!(a.walls_now().1.id, "ribbons");
    }
}
