//! apportd: a stream deck for this setup. Each mini-app is its own crate (Doom is
//! `doom-phone` in the doomscroller repo); this app holds them, draws the home grid and moves
//! between them. Rune hands each mini-app's handlers their own part of the state (`parts`).

#![forbid(unsafe_code)]

mod connect;
mod deck;
mod deck_net;
mod game;
mod machines;
mod music;
mod rules;
mod system;
mod update;
mod youtube;

use deck::DeckState;
use deck_net::DeckNews;
use doom_phone::{Remote as Doom, icons, ui};
use rune::{
    App, AppSpec, Color, Cx, El, Haptic, ImpactStrength, Key, KeyEvent, TextEdit,
    TextStyle, Tx, WakeKey, Waker, col, el, row, text,
};
use std::any::{Any, TypeId};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// This build's versionCode and versionName, from AndroidManifest.xml.
pub const VERSION: u32 = parse(env!("APPORTD_CODE"));
pub const VERSION_NAME: &str = env!("APPORTD_NAME");

const fn parse(s: &str) -> u32 {
    let (b, mut n, mut i) = (s.as_bytes(), 0, 0);
    while i < b.len() { n = n * 10 + (b[i] - b'0') as u32; i += 1; }
    n
}
/// The folder apportd keeps its files in; Doom keeps its address and layouts there too.
const FOLDER: &str = "apportd";

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Route {
    #[default]
    Home,
    Wall,
    Music,
    YouTube,
    Doom,
    Host,
    Game,
    Machines,
    Controls,
    Jobs,
    Job,
    Rules,
    Update,
}

impl Route {
    /// What the server sends while this page is open: nothing, both computers' state, or the
    /// state with every reading.
    pub fn watches(self) -> u8 {
        match self { Self::Machines => 2, Self::Controls | Self::Jobs | Self::Job => 1, _ => 0 }
    }
    /// The same, with the home page asking now and then: it says whether something needs the owner,
    /// and Machines opens with what is already here.
    fn asks(self, snap: Option<&system::Snapshot>, tx: &mut Tx) -> u8 {
        if self != Self::Home { return self.watches(); }
        let left = snap.map_or(Duration::ZERO, |s| HOME_ASKS.saturating_sub(s.got.elapsed()));
        if left.is_zero() { return 2; }
        tx.wake_after_key(HOME, left);
        0
    }
}

/// How old the home page lets the computers' state get.
const HOME_ASKS: Duration = Duration::from_secs(30);
const HOME: rune::WakeKey = rune::WakeKey::new(0x686f_6d65);

pub struct Apportd {
    pub route: Route,
    pub deck: DeckState,
    pub music: music::Music,
    pub yt: youtube::YouTube,
    pub doom: Doom,
    last_vol_target: &'static str,
    pub rules: rules::Rules,
    pub game: game::Game,
    /// The page the one for gaming was opened from.
    pub game_from: Route,
    images: Option<rune::ImageCache>,
    /// Whether the computer answers, and so whether the pages show.
    pub link: connect::Link,
    pub update: update::Updater,
    wake: Option<Waker>,
}

impl Default for Apportd {
    fn default() -> Self {
        let mut doom = Doom::default();
        doom.leading = Some(deck::to_deck);
        let host = saved_host().unwrap_or_default();
        Self { route: Route::Home, deck: DeckState::new(host), music: music::Music::default(), yt: youtube::YouTube::default(), doom, last_vol_target: "", rules: rules::Rules::default(), game: game::Game::default(), game_from: Route::Home, images: None, link: connect::Link::starting(), update: update::Updater::default(), wake: None }
    }
}

impl Apportd {
    pub fn select_wall(&mut self, id: &'static str, tx: &mut Tx) {
        if self.game.plays() { self.game.wall = id.to_owned(); } else { self.deck.look = id.to_owned(); }
        self.deck.taps = self.deck.taps.wrapping_add(1);
        (self.deck.asked, self.deck.asked_at) = (self.deck.asked + 1, Some(Instant::now()));
        tx.wake_after_key(WALLS_SAID, UNSAID);
        if let Some(out) = &self.deck.out {
            let _ = out.send(format!("L {id}"));
        }
        tx.instant();
    }

    /// True when the computer serves a newer apportd than this one.
    pub fn update_ready(&self) -> bool { self.deck.latest.is_some_and(|v| v > VERSION) }

    /// Shows the update's page, and starts the update unless it is already under way.
    pub fn get_update(&mut self, tx: &mut Tx) {
        if !self.update.busy() { self.update.start(&self.deck.host, self.wake.clone()); }
        self.route = Route::Update;
        tx.instant();
    }

    pub fn update_again(&mut self, tx: &mut Tx) {
        match self.update.step {
            update::Step::Allow | update::Step::Confirm => self.update.hand_over(),
            _ => self.update.start(&self.deck.host, self.wake.clone()),
        }
        tx.animated();
    }

    /// Back home; a download carries on, anything else is over.
    pub fn leave_update(&mut self, tx: &mut Tx) {
        self.update.leave();
        self.route = Route::Home;
        tx.instant();
    }

    /// Makes `host` the computer's address for every mini-app at once, and keeps it.
    pub fn set_host(&mut self, host: String) {
        self.deck.host_edit = TextEdit::new(&host);
        if host == self.deck.host && self.link.answered { return; }
        save_host(&host);
        self.deck.host = host.clone();
        (self.link.answered, self.link.down_at) = (false, f64::INFINITY);
        self.connect_deck(host.clone());
        if let Some(wake) = self.wake.clone() {
            self.music.connect(&host, wake.clone());
            self.yt.connect(&host, wake);
        }
        self.doom.follow(host);
    }

    fn connect_deck(&mut self, host: String) {
        let Some(wake) = self.wake.clone() else { return };
        let ((out, commands), (news, inbox)) = (channel(), channel());
        self.deck.out = Some(out);
        self.deck.inbox = Some(inbox);
        // An address that worked before starts with what showed last time; the computer's word, or
        // the news that it is away, follows within moments.
        let last = kept().filter(|k| k.0 == host);
        self.link.answered = last.is_some();
        self.deck.online = last.is_some();
        self.deck.asked = 0;
        self.game.lost();
        if let Some((_, look, latest, game)) = last {
            (self.deck.look, self.deck.latest) = (look, latest);
            // Time went on since; omace says how it stands in a moment.
            if !self.game.known() && let Some(mut said) = game::read(&game) {
                said.at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(said.at, |d| d.as_secs_f64());
                self.game.hear(said, false);
                self.game.wall.clone_from(&self.game.said_wall);
            }
        }
        std::thread::spawn(move || deck_net::run(host, commands, news, wake));
    }
}

/// How long a wall tapped here shows without the computer having said so.
const UNSAID: Duration = Duration::from_millis(1500);
const WALLS_SAID: WakeKey = WakeKey::new(0x7761_6c6c);

fn last_file() -> Option<PathBuf> { Some(rune::dirs::AppDirs::new(FOLDER)?.data().join("last")) }

/// The address that last answered, the wall it had on, the version it served, and how gaming stood.
fn kept() -> Option<(String, String, Option<u32>, String)> {
    let text = std::fs::read_to_string(last_file()?).ok()?;
    let mut lines = text.lines();
    Some((lines.next()?.to_owned(), lines.next()?.to_owned(), lines.next().and_then(|v| v.parse().ok()), lines.next().unwrap_or_default().to_owned()))
}

fn keep(dk: &DeckState, game: &game::Game) {
    if let Some(f) = last_file() {
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(f, format!("{}\n{}\n{}\n{}\n", dk.host, dk.look, dk.latest.map_or_else(String::new, |v| v.to_string()), game.raw()));
    }
}

fn on_focus(s: &mut Apportd, front: bool, _: &mut Tx) {
    s.send(if front { lane::FRONT } else { lane::BACK }.to_owned());
    s.music.front(front);
    s.yt.front(front);
    s.doom.front(front);
    s.rules.front(front);
    if !front {
        save_vol_target("");
        s.last_vol_target = "";
        if s.link.answered { keep(&s.deck, &s.game); }
    }
}

fn save_vol_target(target: &str) {
    if let Some(d) = rune::dirs::AppDirs::new(FOLDER) {
        let p = d.data().join("vol_target");
        let _ = p.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(p, target);
    }
}

fn host_file() -> Option<PathBuf> { Some(rune::dirs::AppDirs::new(FOLDER)?.data().join("address")) }

fn saved_host() -> Option<String> {
    std::fs::read_to_string(host_file()?).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

fn save_host(host: &str) {
    if let Some(f) = host_file() {
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(f, host);
    }
}

fn view(s: &Apportd, cx: &mut Cx<Apportd>) -> El {
    let ([top, right, bottom, left], (width, height)) = (cx.safe_area(), cx.window_size());
    let (w, h) = (width - left - right - ui::EDGE * 2.0, height - top - bottom - ui::EDGE * 1.5);
    let (name, page) = if s.link.gate != connect::Gate::Open && !(s.route == Route::Update && s.update.busy()) { ("connect", connect::view(s, w, h)) } else { match s.route {
        Route::Home => ("deck", deck::home_view(s, w, h)),
        Route::Wall => ("wall", deck::wall_view(s, w, h)),
        Route::Music => music::view(s, w, h, (cx.keyboard_inset() - bottom).max(0.0)),
        Route::YouTube => youtube::view(s, w, h, (cx.keyboard_inset() - bottom).max(0.0)),
        Route::Host => ("host", deck::host_sheet(s, w, h)),
        Route::Game => ("game", game::view(s, w, h)),
        Route::Machines => machines::view(s, w, h),
        Route::Controls => ("controls", system::controls_view(s, w, h)),
        Route::Jobs => ("jobs", system::jobs_view(s, w, h)),
        Route::Job => ("job", system::job_view(s, w, h)),
        Route::Update => ("update", update::view(s, w, h)),
        Route::Rules => rules::view(s, w, h, (cx.keyboard_inset() - bottom).max(0.0)),
        Route::Doom => doom_phone::page(&s.doom, w, h, (cx.keyboard_inset() - bottom).max(0.0)),
    } };
    el().w_full().h_full().fill(ui::black()).child(ui::screen(name, page).absolute(left + ui::EDGE, top + ui::EDGE * 0.75))
}

fn setup(s: &mut Apportd, wake: Waker) {
    s.wake = Some(wake.clone());
    s.doom.attach(wake);
    if s.update.resume() { s.route = Route::Update; }
    let host = s.deck.host.clone();
    if host.is_empty() { return; }
    s.connect_deck(host.clone());
    if let Some(wake) = s.wake.clone() {
        s.music.connect(&host, wake.clone());
        s.yt.connect(&host, wake);
    }
    s.doom.follow(host);
}

fn poll(s: &mut Apportd, clock: f64, tx: &mut Tx) -> bool {
    s.doom.shown = s.route == Route::Doom;
    let mut changed = doom_phone::poll(&mut s.doom, clock, tx);
    let watch = if s.deck.online { s.route.asks(s.deck.sys.snap.as_ref(), tx) } else { 0 };
    if watch != s.deck.sys.watching {
        // What went wrong earlier says nothing about now.
        if s.deck.sys.watching == 0 { s.deck.sys.trouble = None; }
        s.deck.sys.watching = watch;
        s.send(format!("W {watch}"));
    }
    for news in s.deck.inbox.iter().flat_map(Receiver::try_iter).collect::<Vec<_>>() {
        let dk = &mut s.deck;
        match news {
            DeckNews::Online => {
                changed |= !dk.online;
                (dk.online, dk.sys.watching) = (true, 0);
                // It says what is on before it gets to the taps that come again.
                if dk.asked > 0 { dk.asked += 1; }
                s.rules.reached(true);
            }
            DeckNews::Offline => if dk.online {
                (dk.online, dk.sys.watching, dk.asked, s.link.down_at) = (false, 0, 0, f64::INFINITY);
                s.rules.reached(false);
                s.game.lost();
                changed = true;
            },
            DeckNews::State(snap) => {
                dk.sys.take(snap);
                let open = dk.sys.job.clone().filter(|_| s.route == Route::Job);
                if let Some(id) = open && !dk.sys.log_asked && dk.sys.job_by_id(&id).is_some_and(|j| system::active(&j.state)) {
                    dk.sys.log_asked = true;
                    if let Some(out) = &dk.out { let _ = out.send(format!("G {id}")); }
                }
                changed = true;
            }
            DeckNews::Game(said) => { s.game.hear(said, true); changed = true; }
            DeckNews::Wished(id, answer) => changed |= s.game.answered(&id, answer),
            DeckNews::Waiting(n) => { changed |= s.rules.told != Some(n); s.rules.told = Some(n); }
            DeckNews::Trouble(why) => { dk.sys.trouble = Some(why); changed = true; }
            DeckNews::Done(who, what, ok) => if dk.sys.done(&who, &what, ok) { changed = true; },
            DeckNews::Stopped(id, ok) => if !ok && dk.sys.stopping.as_deref() == Some(id.as_str()) { dk.sys.stopping = None; changed = true; },
            DeckNews::Log(id, text) => { dk.sys.log = Some((id, text)); dk.sys.log_asked = false; changed = true; }
            DeckNews::Version(v) => {
                if !std::mem::replace(&mut s.link.answered, true) { keep(dk, &s.game); }
                if dk.latest != Some(v) { dk.latest = Some(v); changed = true; tx.animated(); }
            }
            // Of a few quick taps only the last one's answer counts: the others are already past.
            DeckNews::Look(look, at) => {
                s.link.answered = true;
                if s.game.walls.iter().any(|w| w.id == look) { s.game.said_wall = look; } else { dk.said = look; }
                dk.asked = dk.asked.saturating_sub(1);
                if dk.asked == 0 && let Some(asked) = dk.asked_at.take() {
                    dk.last_rtt_ms = Some(at.saturating_duration_since(asked).as_millis().min(9999) as u16);
                    changed = true;
                }
            }
        }
    }
    let dk = &mut s.deck;
    if dk.asked_at.is_some_and(|at| at.elapsed() >= UNSAID) { (dk.asked, dk.asked_at) = (0, None); }
    if dk.asked == 0 && !dk.said.is_empty() && dk.said != dk.look { dk.look.clone_from(&dk.said); changed = true; }
    if s.deck.asked == 0 && s.game.said_wall != s.game.wall { s.game.wall.clone_from(&s.game.said_wall); changed = true; }
    changed |= s.poll_game(tx);
    changed |= s.pace_changes(tx);
    let vt = match s.route {
        Route::Music => "music",
        Route::YouTube => "yt",
        _ if s.yt.state.active && s.yt.state.playing => "yt",
        _ if s.music.state.playing && !s.music.state.stopped => "music",
        _ => "",
    };
    if vt != s.last_vol_target {
        s.last_vol_target = vt;
        save_vol_target(vt);
    }
    changed |= s.music.poll(s.route == Route::Music, tx);
    changed |= s.yt.poll(s.route == Route::YouTube, tx);
    // What waits is fetched before its page opens.
    if (s.route == Route::Rules || s.rules.told.is_some_and(|n| n > 0)) && s.link.answered && let Some(wake) = &s.wake { s.rules.connect(&s.deck.host, wake.clone()); }
    changed |= s.rules.poll(s.route == Route::Rules, tx);
    let fetching = s.update.fetching();
    changed |= s.update.poll(clock, tx);
    // Android is about to ask something: show why.
    if fetching && !s.update.fetching() && s.route != Route::Update { s.route = Route::Update; changed = true; }
    changed |= s.link.settle(&s.deck.host, s.deck.online, clock, tx);
    changed
}

/// Something shared to apportd from another app: YouTube Music links play on omace;
/// Instagram and X links open in Doom on the monitor.
fn on_share(s: &mut Apportd, content: rune::SharedContent, tx: &mut Tx) {
    let text = content.text.as_deref().unwrap_or_default();
    if music::is_ytm_share(text) {
        s.route = Route::Music;
        s.music.open_shared(text, tx);
    } else if music::is_youtube_share(text) {
        s.route = Route::YouTube;
        s.yt.open_shared(text, tx);
    } else {
        s.route = Route::Doom;
        s.doom.open_shared(text, tx);
    }
}

/// `apportd:music`, `apportd:review/ID`, `apportd:machines`, `apportd:game` from notifications.
fn on_open_url(s: &mut Apportd, url: &str, tx: &mut Tx) {
    if url == "apportd:music" {
        s.route = Route::Music;
        if !s.music.state.id.is_empty() && !s.music.state.stopped {
            s.music.open_player(tx);
        } else {
            tx.instant();
        }
        return;
    }
    if url == "apportd:machines" { s.deck.sys.look.back(); s.route = Route::Machines; return tx.instant(); }
    if url == "apportd:game" { return s.open_game(Route::Home, tx); }
    if !url.starts_with("apportd:r") { return; }
    s.route = Route::Rules;
    if let Some(id) = url.strip_prefix("apportd:review/") { s.rules.show_change(id, tx); }
}

fn on_key(s: &mut Apportd, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.route == Route::Update && event.key == Key::Escape { s.leave_update(tx); return true; }
    if s.link.gate != connect::Gate::Open { return false; }
    match s.route {
        Route::Doom if doom_phone::on_key(&mut s.doom, event, tx) => true,
        Route::Music if event.key == Key::Escape && s.music.back(tx) => true,
        Route::YouTube if event.key == Key::Escape && s.yt.back(tx) => true,
        Route::Home => false,
        Route::Rules if event.key == Key::Escape && s.rules.back(tx) => true,
        Route::Game if event.key == Key::Escape => { s.route = s.game_from; tx.instant(); true }
        Route::Job if event.key == Key::Escape => { s.route = Route::Jobs; tx.instant(); true }
        Route::Machines if event.key == Key::Escape && s.deck.sys.look.back() => { tx.instant(); true }
        _ if event.key == Key::Escape => { s.route = Route::Home; tx.instant(); true }
        _ => false,
    }
}

/// Rune asks this for a mini-app's own state when one of its handlers runs.
fn part(app: &mut dyn Any, ty: TypeId) -> Option<&mut dyn Any> {
    let a = app.downcast_mut::<Apportd>()?;
    (ty == TypeId::of::<Doom>()).then_some(&mut a.doom as &mut dyn Any)
}

fn part_ref(app: &dyn Any, ty: TypeId) -> Option<&dyn Any> {
    let a = app.downcast_ref::<Apportd>()?;
    (ty == TypeId::of::<Doom>()).then_some(&a.doom as &dyn Any)
}

pub fn start() {
    doom_phone::use_folder(FOLDER);
    rune::set_parts(part, part_ref);
    let spec = AppSpec {
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("apportd", (412.0, 915.0), Apportd::default, view)
    };
    App::new(spec).app_id("apportd").on_share(on_share).on_open_url(on_open_url).on_focus(on_focus).run();
}

rune::android_main!(start);
