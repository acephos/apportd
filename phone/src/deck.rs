//! apportd Stream Deck home UI + Wall app screen + Settings.
//! Pure OLED-black, borderless-squircle, monochrome-quiet design language matching Doom.

use super::ui::*;
use super::*;
use rune::{Beat, Drag, Easing, Icon, Phase, Sequence, Spring, icon, text_input};

pub struct WallSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub short: &'static str,
    pub detail: &'static str,
    pub accent: u32,
    pub icon: &'static Icon,
    /// What it looks like on the portrait monitor, as a JPEG.
    pub picture: Option<&'static [u8]>,
}

static IC_RIBBONS: Icon = Icon {
    name: "wall-ribbons",
    view: 256.0,
    body: r##"<path d="M40,84 C96,52 160,116 216,84 M40,128 C96,96 160,160 216,128 M40,172 C96,140 160,204 216,172" fill="none" stroke="currentColor" stroke-width="20" stroke-linecap="round"/>"##,
};
static IC_CLOCKWORK: Icon = Icon {
    name: "wall-clockwork",
    view: 256.0,
    body: r##"<circle cx="128" cy="128" r="60" fill="none" stroke="currentColor" stroke-width="18"/><circle cx="128" cy="128" r="18" fill="currentColor"/><path d="M128,36 L128,66 M128,190 L128,220 M36,128 L66,128 M190,128 L220,128 M63,63 L84,84 M172,172 L193,193 M193,63 L172,84 M84,172 L63,193" stroke="currentColor" stroke-width="18" stroke-linecap="round"/>"##,
};
static IC_PRISM: Icon = Icon {
    name: "wall-prism",
    view: 256.0,
    body: r##"<polygon points="128,44 214,194 42,194" fill="none" stroke="currentColor" stroke-width="18" stroke-linejoin="round"/><path d="M128,44 L128,194 M160,128 L226,114 M172,150 L226,158" stroke="currentColor" stroke-width="15" stroke-linecap="round"/>"##,
};
static IC_MERCURY: Icon = Icon {
    name: "wall-mercury",
    view: 256.0,
    body: r##"<path d="M128,36 C128,36 66,112 66,154 A62,62 0 0,0 190,154 C190,112 128,36 128,36 Z" fill="none" stroke="currentColor" stroke-width="18" stroke-linejoin="round"/><path d="M100,158 A28,28 0 0,0 128,186" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round"/>"##,
};
static IC_TECTONIC: Icon = Icon {
    name: "wall-tectonic",
    view: 256.0,
    body: r##"<path d="M28,166 L76,166 L104,96 L132,148 L160,72 L188,166 L228,166 M36,204 L220,204" fill="none" stroke="currentColor" stroke-width="18" stroke-linecap="round" stroke-linejoin="round"/>"##,
};
static IC_SYNAPSE: Icon = Icon {
    name: "wall-synapse",
    view: 256.0,
    body: r##"<circle cx="72" cy="128" r="22" fill="currentColor"/><circle cx="188" cy="72" r="18" fill="currentColor"/><circle cx="196" cy="134" r="16" fill="currentColor"/><circle cx="178" cy="192" r="18" fill="currentColor"/><path d="M90,118 L172,78 M94,129 L180,134 M90,139 L164,184" stroke="currentColor" stroke-width="16" stroke-linecap="round"/>"##,
};
static IC_EYES: Icon = Icon {
    name: "wall-eyes",
    view: 256.0,
    body: r##"<path d="M28,128 C58,72 198,72 228,128 C198,184 58,184 28,128 Z" fill="none" stroke="currentColor" stroke-width="18" stroke-linejoin="round"/><circle cx="128" cy="128" r="28" fill="currentColor"/>"##,
};
static IC_CALM: Icon = Icon {
    name: "wall-calm",
    view: 256.0,
    body: r##"<rect x="44" y="44" width="168" height="168" rx="22" fill="none" stroke="currentColor" stroke-width="18"/><circle cx="100" cy="100" r="16" fill="currentColor"/><path d="M52,180 L108,132 L144,164 L176,136 L206,174" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>"##,
};
pub static IC_WALLS: Icon = Icon {
    name: "app-walls",
    view: 256.0,
    body: r##"<rect x="30" y="38" width="68" height="180" rx="16" fill="none" stroke="currentColor" stroke-width="20"/><rect x="118" y="72" width="108" height="112" rx="16" fill="none" stroke="currentColor" stroke-width="20"/>"##,
};
static IC_DOOM: Icon = Icon {
    name: "app-doom",
    view: 256.0,
    body: r##"<rect x="52" y="28" width="152" height="200" rx="24" fill="none" stroke="currentColor" stroke-width="20"/><path d="M92,92 L164,92 M92,132 L164,132 M92,172 L136,172" stroke="currentColor" stroke-width="20" stroke-linecap="round"/>"##,
};
pub static IC_UPDATE: Icon = Icon {
    name: "update",
    view: 256.0,
    body: r##"<path d="M128,36 L128,150 M80,104 L128,152 L176,104 M44,160 L44,204 L212,204 L212,160" fill="none" stroke="currentColor" stroke-width="22" stroke-linecap="round" stroke-linejoin="round"/>"##,
};
static IC_SETTINGS: Icon = Icon {
    name: "gear-six-bold",
    view: 256.0,
    body: r##"<path d="M237.94,107.21a8,8,0,0,0-3.89-5.4l-29.83-17-.12-33.62a8,8,0,0,0-2.83-6.08,111.91,111.91,0,0,0-36.72-20.67,8,8,0,0,0-6.46.59L128,41.85,97.88,25a8,8,0,0,0-6.47-.6A112.1,112.1,0,0,0,54.73,45.15a8,8,0,0,0-2.83,6.07l-.15,33.65-29.83,17a8,8,0,0,0-3.89,5.4,106.47,106.47,0,0,0,0,41.56,8,8,0,0,0,3.89,5.4l29.83,17,.12,33.62a8,8,0,0,0,2.83,6.08,111.91,111.91,0,0,0,36.72,20.67,8,8,0,0,0,6.46-.59L128,214.15,158.12,231a7.91,7.91,0,0,0,3.9,1,8.09,8.09,0,0,0,2.57-.42,112.1,112.1,0,0,0,36.68-20.73,8,8,0,0,0,2.83-6.07l.15-33.65,29.83-17a8,8,0,0,0,3.89-5.4A106.47,106.47,0,0,0,237.94,107.21ZM128,168a40,40,0,1,1,40-40A40,40,0,0,1,128,168Z" fill="none" stroke="currentColor" stroke-width="18" stroke-linejoin="round"/>"##,
};
static IC_RIGHT: Icon = Icon {
    name: "caret-right-bold",
    view: 256.0,
    body: r##"<path d="M184.49,136.49l-80,80a12,12,0,0,1-17-17L159,128,87.51,56.49a12,12,0,0,1,17-17l80,80A12,12,0,0,1,184.49,136.49Z" fill="currentColor"/>"##,
};

pub const WALLS: [WallSpec; 8] = [
    WallSpec { id: "clockwork", name: "Clockwork", short: "Clockwork", detail: "Coupled escapement pendulum and brass gear train driving a celestial orrery across both screens.", accent: 0xe6b355, icon: &IC_CLOCKWORK, picture: None },
    WallSpec { id: "prism", name: "Optical Prism", short: "Prism", detail: "Collimated white laser through floating lenses into a bezel crystal dispersing eight live spectral rays.", accent: 0x5eb0ff, icon: &IC_PRISM, picture: None },
    WallSpec { id: "mercury", name: "Mercury", short: "Mercury", detail: "Album-tinted liquid mercury pouring across the bezel into a rippled mirror lake with ballistic splashes.", accent: 0x3dd6d0, icon: &IC_MERCURY, picture: None },
    WallSpec { id: "tectonic", name: "Tectonic", short: "Tectonic", detail: "Live vertical seismograph fault-line tearing into eighteen rolling 3D volcanic ridges.", accent: 0xffa23a, icon: &IC_TECTONIC, picture: None },
    WallSpec { id: "synapse", name: "Synapse", short: "Synapse", detail: "Translucent glass spinal column firing action potentials across a six-branch neural canopy.", accent: 0xb48cff, icon: &IC_SYNAPSE, picture: None },
    WallSpec { id: "ribbons", name: "Silk Ribbons", short: "Ribbons", detail: "Eight 3D acoustic silk ribbons pouring down the tall screen and streaming across the wide display.", accent: 0xefa443, icon: &IC_RIBBONS, picture: None },
    WallSpec { id: "eyes", name: "Eyes", short: "Eyes", detail: "Living skin of eyes and mouths tracking glowing agent bugs across both monitors.", accent: 0xff3b5f, icon: &IC_EYES, picture: None },
    WallSpec { id: "calm", name: "Calm", short: "Calm", detail: "Painted dual-monitor canvas with ambient dust, album halo, and soft acoustic strings.", accent: 0x32d583, icon: &IC_CALM, picture: None },
];

/// The walls while gaming that this version knows more of than the name; `game app` says which there are.
pub const GAMING: [WallSpec; 1] = [
    WallSpec { id: "arcade", name: "Arcade", short: "Arcade", detail: "An 8-bit world across both screens, with a portal and a hero.", accent: 0x32d583, icon: &game::IC_GAME, picture: Some(include_bytes!("arcade.jpg")) },
];

static RING_BURST: [Beat; 2] = [
    Beat::new(0.0).scale(0.35).opacity(0.9),
    Beat::new(0.45).scale(1.0).opacity(0.0).easing(Easing::EASE_OUT),
];

pub struct DeckState {
    pub host: String,
    pub host_edit: TextEdit,
    pub online: bool,
    pub look: String,
    pub last_rtt_ms: Option<u16>,
    /// The versionCode of the apportd the computer serves.
    pub latest: Option<u32>,
    pub taps: u32,
    /// Walls tapped here whose answer is still to come, when the last was, and what the computer last said.
    pub asked: u32,
    pub asked_at: Option<Instant>,
    pub said: String,
    pub pull_x: f32,
    pub out: Option<Sender<String>>,
    pub inbox: Option<Receiver<deck_net::DeckNews>>,
    /// Machines, Controls and Jobs.
    pub sys: system::SysState,
}

impl DeckState {
    pub fn new(host: String) -> Self {
        Self {
            host_edit: TextEdit::new(&host),
            host,
            online: false,
            look: String::from("ribbons"),
            last_rtt_ms: None,
            latest: None,
            taps: 0,
            asked: 0,
            asked_at: None,
            said: String::new(),
            pull_x: 0.0,
            out: None,
            inbox: None,
            sys: system::SysState::default(),
        }
    }

    pub fn current_spec(&self) -> &'static WallSpec {
        WALLS.iter().find(|w| w.id == self.look).unwrap_or(&WALLS[5])
    }
}

impl Apportd {
    /// The walls there are now: while gaming those for it, else the usual ones; and which is on.
    pub fn walls_now(&self) -> (Vec<&'static WallSpec>, &'static WallSpec) {
        match self.game.wall_spec().filter(|_| self.game.plays()) {
            Some(on) => (self.game.walls.clone(), on),
            None => (WALLS.iter().collect(), self.deck.current_spec()),
        }
    }

    pub fn step_id(&self, by: isize) -> &'static str {
        let (walls, on) = self.walls_now();
        let at = walls.iter().position(|w| w.id == on.id).unwrap_or(0) as isize;
        walls[(at + by).rem_euclid(walls.len() as isize) as usize].id
    }
}

fn on_fill_color(c: Color) -> Color {
    if c == red() { ink() } else { black() }
}

/// The first button in Doom's top bar: back to the home grid.
pub fn to_deck() -> El {
    glyph_on::<Apportd>(0, "to_deck", "Back to apportd", &icons::LEFT, (52.0, 52.0), |s, tx| { s.route = Route::Home; tx.instant(); })
}

/// Clean Stream Deck app pad — zero floating corner dots, crisp icon badge, calm label.
fn deck_pad(
    key: &'static str,
    name: &'static str,
    sub: String,
    ic: &'static Icon,
    badge_bg: Color,
    badge_fg: Color,
    w: f32,
    h: f32,
    f: impl Fn(&mut Apportd, &mut Tx) + 'static,
) -> El {
    let inner_w = w - 36.0;
    let inner_h = h - 36.0;
    surface(press_on::<Apportd>(key, name, f), raised())
        .size(w, h)
        .radius(28.0)
        .px(18.0)
        .py(18.0)
        .child(
            col().w(inner_w).h(inner_h).justify_between()
                .child(
                    el().size(52.0, 52.0)
                        .radius(16.0)
                        .continuous_corners()
                        .fill(badge_bg)
                        .center()
                        .child(icon(ic, 27.0).color(badge_fg)),
                )
                .child(
                    col().gap(3.0)
                        .child(text(name).font(TextStyle::new(20.0, 700.0).lh(24.0)).color(ink()))
                        .child(text(sub).font(TextStyle::new(14.0, 500.0).lh(18.0)).color(dim()).truncate()),
                ),
        )
}

/// Stream Deck home page: quiet wordmark, clean gear button, tactile app pads.
pub fn home_view(s: &Apportd, w: f32, h: f32) -> El {
    let dk = &s.deck;
    let (_, cur) = s.walls_now();
    let wall_acc = Color::srgb(cur.accent);

    let header = row().w(w).h(52.0).items_center().justify_between()
        .child(title("apportd"))
        .child(
            row().items_center().gap(14.0)
                .children((!dk.online).then(|| small("Offline", dim())))
                .children(s.update.done.as_ref().map(|t| small(t.clone(), dim())))
                .children(s.update_ready().then(|| plain_on::<Apportd>("get_update", &if s.update.fetching() { format!("{:.0}%", s.update.part() * 100.0) } else { "Update".to_owned() }, (96.0, 44.0), true, |s, tx| s.get_update(tx))))
                .child(glyph_on::<Apportd>(0, "deck_settings", "Settings", &IC_SETTINGS, (52.0, 52.0), |s, tx| {
                    s.deck.host_edit = TextEdit::new(&s.deck.host);
                    s.link.bad = None;
                    s.route = Route::Host;
                    tx.instant();
                })),
        );

    let doom_sub = if !s.doom.online() {
        "Standby".into()
    } else if !s.doom.is_open() {
        "Idle".into()
    } else if s.doom.source() == "ig" {
        "Instagram".into()
    } else {
        "X".into()
    };
    let doom_active = s.doom.online() && s.doom.is_open();
    let doom_bg = if doom_active { accent(s.doom.source()) } else { card() };

    let pad_gap = 12.0;
    let pad_w = (w - pad_gap) / 2.0;
    let pad_h = 132.0;
    let go = |route: Route| move |s: &mut Apportd, tx: &mut Tx| { s.route = route; tx.instant(); };

    let music_playing = s.music.online && s.music.state.playing && !s.music.state.stopped;
    let pads = row().w(w).h(pad_h).gap(pad_gap)
        .child(deck_pad(
            "pad_wall",
            "Wall",
            cur.short.into(),
            &IC_WALLS,
            wall_acc,
            on_fill_color(wall_acc),
            pad_w,
            pad_h,
            go(Route::Wall),
        ))
        .child(deck_pad(
            "pad_music",
            "Music",
            music::pad_words(s),
            &music::IC_MUSIC,
            if music_playing { red() } else { card() },
            ink(),
            pad_w,
            pad_h,
            go(Route::Music),
        ));

    let needs = s.deck.sys.snap.as_ref().is_some_and(|snap| machines::needs(&snap.machines).0 > 0);
    let yt_active = s.yt.online && s.yt.state.active;
    let row2 = row().w(w).h(pad_h).gap(pad_gap)
        .child(deck_pad("pad_yt", "YouTube", youtube::pad_words(s), &youtube::IC_YOUTUBE, if yt_active { red() } else { card() }, ink(), pad_w, pad_h, go(Route::YouTube)))
        .child(deck_pad("pad_doom", "Doom", doom_sub, &IC_DOOM, doom_bg, ink(), pad_w, pad_h, go(Route::Doom)));
    let row3 = row().w(w).h(pad_h).gap(pad_gap)
        .child(deck_pad("pad_machines", "Machines", system::pad_words(s, Route::Machines), &system::IC_MACHINES, if needs { orange() } else { card() }, if needs { black() } else { ink() }, pad_w, pad_h, go(Route::Machines)))
        .child(deck_pad("pad_controls", "Controls", system::pad_words(s, Route::Controls), &system::IC_CONTROLS, card(), ink(), pad_w, pad_h, go(Route::Controls)));
    let row4 = row().w(w).h(pad_h).gap(pad_gap)
        .child(deck_pad("pad_jobs", "Jobs", system::pad_words(s, Route::Jobs), &system::IC_JOBS, card(), ink(), pad_w, pad_h, go(Route::Jobs)))
        .child(deck_pad("pad_rules", "Rules", rules::pad_words(s), &rules::IC_RULES, if s.rules.told.is_some_and(|n| n > 0) { ink() } else { card() }, if s.rules.told.is_some_and(|n| n > 0) { black() } else { ink() }, pad_w, pad_h, go(Route::Rules)));

    col().w(w).h(h).gap(18.0)
        .child(header)
        .child(
            col().w(w).gap(pad_gap)
                .child(pads)
                .child(row2)
                .child(row3)
                .child(row4)
                .children(game::pad(&s.game, w)),
        )
}

/// One 4-across squircle wall pad — matches Doom's `Like | Repost | Following | Send` row.
fn wall_tile(s: &Apportd, spec: &'static WallSpec, active: bool, w: f32, h: f32) -> El {
    let acc = Color::srgb(spec.accent);
    let fill = if active { acc } else { raised() };
    let fg = if active { on_fill_color(acc) } else { ink() };
    let sub = if active { on_fill_color(acc) } else { dim() };
    let id = spec.id;
    let taps = s.deck.taps;

    let mut mark = el().size(26.0, 26.0);
    if active && taps > 0 {
        let ring = 26.0 * 2.5;
        let at = (26.0 - ring) / 2.0;
        mark = mark.child(
            el().key(format!("wring:{id}:{taps}"))
                .size(ring, ring)
                .radius(ring / 2.0)
                .border(2.5, fg)
                .absolute(at, at)
                .sequence(Sequence::new(&RING_BURST)),
        );
    }
    mark = mark.child(icon(spec.icon, 26.0).color(fg).absolute(0.0, 0.0));

    surface(
        press_on::<Apportd>(format!("wall:{id}"), spec.name, move |s, tx| {
            s.select_wall(id, tx);
        }),
        fill,
    )
    .size(w, h)
    .radius(24.0)
    .child(
        col().items_center().gap(8.0)
            .child(mark)
            .child(small(spec.short, sub)),
    )
}

fn pill_btn(
    key: &'static str,
    name: &'static str,
    ic: &'static Icon,
    tint: Color,
    w: f32,
    h: f32,
    f: impl Fn(&mut Apportd, &mut Tx) + 'static,
) -> El {
    surface(press_on::<Apportd>(key, name, f), raised())
        .size(w, h)
        .radius(20.0)
        .child(
            row().items_center().gap(9.0)
                .child(icon(ic, 20.0).color(tint))
                .child(label(name, tint)),
        )
}

/// Wall app screen: clean header, Prev/Next pills, 4×2 wall pads, swipeable stage card.
pub fn wall_view(s: &Apportd, w: f32, h: f32) -> El {
    let dk = &s.deck;
    let (walls, cur) = s.walls_now();
    let more = walls.len() > 1;
    let acc = Color::srgb(cur.accent);

    let rtt_text = if !dk.online {
        Some("Offline".to_string())
    } else {
        dk.last_rtt_ms.map(|ms| format!("{} ms", ms.max(1)))
    };

    let top = row().w(w).h(52.0).items_center().justify_between()
        .child(
            row().items_center().gap(14.0)
                .child(glyph_on::<Apportd>(0, "wall_back", "Back", &icons::LEFT, (52.0, 52.0), |s, tx| {
                    s.route = Route::Home;
                    tx.instant();
                }))
                .child(title(if s.game.plays() { "Gaming wall" } else { "Wall" })),
        )
        .children(rtt_text.map(|t| text(t).font(TextStyle::new(14.0, 500.0).lh(18.0)).color(dim()).pr(6.0)));

    let half = (w - GAP) / 2.0;
    let nav_row = row().w(w).h(54.0).gap(GAP)
        .child(pill_btn("prev_wall", "Previous", &icons::LEFT, ink(), half, 54.0, |s, tx| {
            let id = s.step_id(-1);
            s.select_wall(id, tx);
        }))
        .child(pill_btn("next_wall", "Next", &IC_RIGHT, ink(), half, 54.0, |s, tx| {
            let id = s.step_id(1);
            s.select_wall(id, tx);
        }));

    let tile_w = (w - GAP * 3.0) / 4.0;
    let tile_h = 84.0;
    let rows: Vec<El> = walls.chunks(4).filter(|_| more).map(|four| row().w(w).h(tile_h).gap(GAP).children(four.iter().map(|spec| wall_tile(s, spec, spec.id == cur.id, tile_w, tile_h)))).collect();

    let used = 52.0 + if more { 54.0 + GAP } else { 0.0 } + rows.len() as f32 * (tile_h + GAP) + GAP;
    let room = (h - used).max(200.0);
    let picture = s.game.picture.as_ref().filter(|(id, image)| *id == cur.id && image.size().is_some()).map(|(_, image)| {
        let tall = ((w - 44.0) * 16.0 / 9.0).min(room - 44.0 - if more { 164.0 } else { 140.0 }).max(0.0);
        el().pixels_fit(image.pixels(), rune::SurfaceFit::Fill).size(tall * 9.0 / 16.0, tall).radius(16.0).continuous_corners()
    });
    let card_h = if more || picture.is_some() { room } else { 200.0 };
    let inner_w = w - 44.0;
    let idx = walls.iter().position(|x| x.id == cur.id).unwrap_or(0) + 1;

    let stage_card = el()
        .key("deck_stage")
        .size(w, card_h)
        .radius(28.0)
        .continuous_corners()
        .fill(card())
        .offset(dk.pull_x, 0.0)
        .offset_motion(Spring::new(0.28, 0.1))
        .on_drag(|s: &mut Apportd, d: &mut Drag, tx: &mut Tx| {
            match d.phase {
                Phase::Down => s.deck.pull_x = 0.0,
                Phase::Move => s.deck.pull_x = 36.0 * (d.dx / 140.0).tanh(),
                Phase::Up => {
                    s.deck.pull_x = 0.0;
                    if !d.cancelled && d.dx.abs() > 36.0 {
                        let by = if d.dx < 0.0 { 1 } else { -1 };
                        let id = s.step_id(by);
                        tx.haptic(Haptic::Impact(ImpactStrength::Light));
                        s.select_wall(id, tx);
                    }
                }
            }
        })
        .px(22.0)
        .py(22.0)
        .child(
            col().w(inner_w).h(card_h - 44.0).justify_between()
                .child(
                    col().w(inner_w).gap(14.0)
                        .child(
                            row().w(inner_w).items_center().justify_between()
                                .child(
                                    col().gap(3.0)
                                        .child(title(cur.name))
                                        .child(text(if s.game.plays() && !more { "While you play".to_owned() } else { format!("{idx} / {}", walls.len()) }).font(TextStyle::new(14.0, 500.0).lh(18.0)).color(dim())),
                                )
                                .child(
                                    el().size(46.0, 46.0)
                                        .radius(15.0)
                                        .continuous_corners()
                                        .fill(acc)
                                        .center()
                                        .child(icon(cur.icon, 23.0).color(on_fill_color(acc))),
                                ),
                        )
                        .child(body(cur.detail, ink().alpha(0.84)).w(inner_w).wrap())
                        .children(picture.map(|p| row().w(inner_w).justify_center().child(p))),
                )
                .children(more.then(||
                    row().w(inner_w).items_center().justify_center().gap(8.0)
                        .child(icon(&IC_WALLS, 15.0).color(dim()))
                        .child(text("Swipe to switch").font(TextStyle::new(13.5, 500.0).lh(18.0)).color(dim())),
                )),
        );

    col().w(w).h(h).gap(GAP)
        .child(top)
        .children(more.then_some(nav_row))
        .children(rows)
        .child(stage_card)
}

fn info_row(left: &'static str, right: String, w: f32) -> El {
    row().w(w).h(48.0).px(18.0).items_center().justify_between()
        .child(label(left, ink()))
        .child(text(right).font(TextStyle::new(15.0, 500.0).lh(20.0)).color(dim()))
}

/// Clean Settings page: structured sections, vertically-centered field, zero unformatted jargon.
pub fn host_sheet(s: &Apportd, w: f32, h: f32) -> El {
    let dk = &s.deck;
    let top = row().w(w).h(52.0).items_center().gap(14.0)
        .child(glyph_on::<Apportd>(0, "close_host", "Back", &icons::LEFT, (52.0, 52.0), |s, tx| {
            s.route = Route::Home;
            tx.instant();
        }))
        .child(title("Settings"));

    let section = |name: &'static str| {
        text(name)
            .font(TextStyle::new(12.5, 600.0).lh(16.0))
            .color(dim())
            .pl(8.0)
    };

    let input = text_input(&dk.host_edit, TextStyle::new(17.0, 500.0))
        .single_line()
        .key("host_field")
        .label("Computer address")
        .placeholder("100.x.y.z", dim())
        .color(ink())
        .w(w)
        .h(54.0)
        .px(16.0)
        .py(15.0)
        .radius(19.0)
        .continuous_corners()
        .fill(raised())
        .on_edit(|s: &mut Apportd| &mut s.deck.host_edit)
        .on_submit(|s: &mut Apportd, tx: &mut Tx| s.take_typed(tx));

    let save = plain_on::<Apportd>("save_host", "Connect", (w, 54.0), true, |s, tx| s.take_typed(tx));
    let trouble = match s.link.bad {
        Some(connect::Bad::Own) => Some("That is this device's own address. In the Tailscale app, tap the computer in the list and copy the address shown there."),
        Some(connect::Bad::Shape) => Some("That isn't an address. The computer's looks like 100.x.y.z."),
        None => None,
    };

    let wall_status = if dk.online {
        match dk.last_rtt_ms {
            Some(ms) => format!("Connected · {} ms", ms.max(1)),
            None => "Connected".into(),
        }
    } else {
        "Reconnecting".into()
    };
    let doom_status = if s.doom.online() {
        "Connected".into()
    } else {
        "Offline".into()
    };

    let music_status = if s.music.online {
        "Connected".into()
    } else {
        "Offline".into()
    };

    let status_card = col().w(w).radius(22.0).continuous_corners().fill(card()).py(4.0)
        .child(info_row("Wall", wall_status, w))
        .child(el().w(w - 36.0).h(1.0).ml(18.0).fill(Color::srgb(0x232329)))
        .child(info_row("Music", music_status, w))
        .child(el().w(w - 36.0).h(1.0).ml(18.0).fill(Color::srgb(0x232329)))
        .child(info_row("Doom", doom_status, w))
        .child(el().w(w - 36.0).h(1.0).ml(18.0).fill(Color::srgb(0x232329)))
        .child(info_row("Version", match dk.latest {
            Some(v) if v > VERSION => format!("{VERSION_NAME} · update ready"),
            _ => VERSION_NAME.to_owned(),
        }, w));

    col().w(w).h(h).gap(24.0)
        .child(top)
        .child(
            col().w(w).gap(10.0)
                .child(section("COMPUTER"))
                .child(input)
                .children(trouble.map(|t| text(t).font(TextStyle::new(13.0, 500.0).lh(18.0)).color(orange()).w(w).wrap().pl(8.0)))
                .child(save),
        )
        .child(
            col().w(w).gap(10.0)
                .child(section("SERVICES"))
                .child(status_card),
        )
}
