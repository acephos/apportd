//! apportd: a stream deck for this setup. Each mini-app is its own crate (Doom is
//! `doom-phone` in the doomscroller repo); this app holds them, draws the home grid and moves
//! between them. Rune hands each mini-app's handlers their own part of the state (`parts`).

#![forbid(unsafe_code)]

mod deck;
mod deck_net;
mod system;

use deck::DeckState;
use deck_net::DeckNews;
use doom_phone::{Remote as Doom, icons, ui};
use rune::{
    App, AppSpec, Color, Cx, El, Haptic, ImpactStrength, Key, KeyEvent, TextEdit,
    TextStyle, Tx, Waker, col, el, row, text,
};
use std::any::{Any, TypeId};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

/// The computer's address, set when building (`APPORTD_HOST`); without it the app asks.
const DEFAULT_HOST: Option<&str> = option_env!("APPORTD_HOST");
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
    Doom,
    Host,
    Machines,
    Controls,
    Jobs,
    Job,
}

impl Route {
    /// Pages that show both computers: the server sends their state while one is open.
    pub fn watches(self) -> bool { matches!(self, Self::Machines | Self::Controls | Self::Jobs | Self::Job) }
}

pub struct Apportd {
    pub route: Route,
    pub deck: DeckState,
    pub doom: Doom,
    wake: Option<Waker>,
}

impl Default for Apportd {
    fn default() -> Self {
        let mut doom = Doom::default();
        doom.leading = Some(deck::to_deck);
        let host = saved_host().or(DEFAULT_HOST.map(str::to_owned)).unwrap_or_default();
        let route = if host.is_empty() { Route::Host } else { Route::Home };
        Self { route, deck: DeckState::new(host), doom, wake: None }
    }
}

impl Apportd {
    pub fn select_wall(&mut self, id: &'static str, tx: &mut Tx) {
        self.deck.look = id.to_owned();
        self.deck.taps = self.deck.taps.wrapping_add(1);
        if let Some(out) = &self.deck.out {
            let _ = out.send(format!("L {id}"));
        }
        tx.instant();
    }

    /// True when the computer serves a newer apportd than this one.
    pub fn update_ready(&self) -> bool { self.deck.latest.is_some_and(|v| v > VERSION) }

    /// Opens the newer apportd's download; Android then offers to install it.
    pub fn get_update(&self, tx: &mut Tx) {
        let host = self.deck.host.split(':').next().unwrap_or(&self.deck.host).to_owned();
        let _ = tx.open_url(&format!("http://{host}:{}/apportd.apk", deck_net::PORT));
    }

    pub fn set_host(&mut self, host: String) {
        let clean = host.trim().to_owned();
        self.deck.host = clean.clone();
        self.connect_deck(clean.clone());
        self.doom.move_to(clean);
    }

    fn connect_deck(&mut self, host: String) {
        let Some(wake) = self.wake.clone() else { return };
        let ((out, commands), (news, inbox)) = (channel(), channel());
        self.deck.out = Some(out);
        self.deck.inbox = Some(inbox);
        self.deck.online = false;
        std::thread::spawn(move || deck_net::run(host, commands, news, wake));
    }
}

fn saved_host() -> Option<String> {
    let file: PathBuf = rune::dirs::AppDirs::new(FOLDER)?.data().join("address");
    std::fs::read_to_string(file).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

fn view(s: &Apportd, cx: &mut Cx<Apportd>) -> El {
    let ([top, right, bottom, left], (width, height)) = (cx.safe_area(), cx.window_size());
    let (w, h) = (width - left - right - ui::EDGE * 2.0, height - top - bottom - ui::EDGE * 1.5);
    let (name, page) = match s.route {
        Route::Home => ("deck", deck::home_view(s, w, h)),
        Route::Wall => ("wall", deck::wall_view(s, w, h)),
        Route::Host => ("host", deck::host_sheet(s, w, h)),
        Route::Machines => ("machines", system::machines_view(s, w, h)),
        Route::Controls => ("controls", system::controls_view(s, w, h)),
        Route::Jobs => ("jobs", system::jobs_view(s, w, h)),
        Route::Job => ("job", system::job_view(s, w, h)),
        Route::Doom => doom_phone::page(&s.doom, w, h, (cx.keyboard_inset() - bottom).max(0.0)),
    };
    el().w_full().h_full().fill(ui::black()).child(ui::screen(name, page).absolute(left + ui::EDGE, top + ui::EDGE * 0.75))
}

fn setup(s: &mut Apportd, wake: Waker) {
    s.wake = Some(wake.clone());
    s.doom.attach(wake);
    let host = s.deck.host.clone();
    if host.is_empty() { return; }
    s.connect_deck(host.clone());
    s.doom.begin(Some(host));
}

fn poll(s: &mut Apportd, clock: f64, tx: &mut Tx) -> bool {
    s.doom.shown = s.route == Route::Doom;
    let mut changed = doom_phone::poll(&mut s.doom, clock, tx);
    let watch = s.route.watches() && s.deck.online;
    if watch != s.deck.sys.watching {
        s.deck.sys.watching = watch;
        s.send(format!("W {}", u8::from(watch)));
    }
    for news in s.deck.inbox.iter().flat_map(Receiver::try_iter).collect::<Vec<_>>() {
        let dk = &mut s.deck;
        match news {
            DeckNews::Online => if !dk.online { dk.online = true; dk.sys.watching = false; changed = true; },
            DeckNews::Offline => if dk.online { dk.online = false; dk.sys.watching = false; changed = true; },
            DeckNews::State(snap) => {
                dk.sys.take(snap);
                let open = dk.sys.job.clone().filter(|_| s.route == Route::Job);
                if let Some(id) = open && !dk.sys.log_asked && dk.sys.job_by_id(&id).is_some_and(|j| system::active(&j.state)) {
                    dk.sys.log_asked = true;
                    if let Some(out) = &dk.out { let _ = out.send(format!("G {id}")); }
                }
                changed = true;
            }
            DeckNews::Trouble(why) => { dk.sys.trouble = Some(why); changed = true; }
            DeckNews::Done(who, what) => {
                for p in dk.sys.pending.iter_mut().filter(|p| p.who == who && p.what == what) { p.done = true; }
            }
            DeckNews::Stopped(id, ok) => if !ok && dk.sys.stopping.as_deref() == Some(id.as_str()) { dk.sys.stopping = None; changed = true; },
            DeckNews::Log(id, text) => { dk.sys.log = Some((id, text)); dk.sys.log_asked = false; changed = true; }
            DeckNews::Version(v) => if dk.latest != Some(v) { dk.latest = Some(v); changed = true; tx.animated(); },
            DeckNews::Look(look, rtt) => {
                if dk.look != look || !dk.online || rtt.is_some() {
                    dk.online = true;
                    dk.look = look;
                    if let Some(ms) = rtt { dk.last_rtt_ms = Some(ms); }
                    changed = true;
                }
            }
        }
    }
    changed
}

fn on_key(s: &mut Apportd, event: &KeyEvent, tx: &mut Tx) -> bool {
    match s.route {
        Route::Doom if doom_phone::on_key(&mut s.doom, event, tx) => true,
        Route::Home => false,
        Route::Job if event.key == Key::Escape => { s.route = Route::Jobs; tx.instant(); true }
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
    App::new(spec).app_id("apportd").run();
}

rune::android_main!(start);
