//! apportd Stream Deck home UI — matching Doom's OLED-black, borderless-squircle,
//! sliding-capsule, solid-active-tile, swipeable-stage-card design system.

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
static IC_WALLS: Icon = Icon {
    name: "tab-walls",
    view: 256.0,
    body: r##"<rect x="32" y="44" width="66" height="168" rx="14" fill="none" stroke="currentColor" stroke-width="20"/><rect x="118" y="76" width="106" height="104" rx="14" fill="none" stroke="currentColor" stroke-width="20"/>"##,
};
static IC_DOOM: Icon = Icon {
    name: "tab-doom",
    view: 256.0,
    body: r##"<rect x="52" y="28" width="152" height="200" rx="24" fill="none" stroke="currentColor" stroke-width="20"/><path d="M92,92 L164,92 M92,132 L164,132 M92,172 L136,172" stroke="currentColor" stroke-width="20" stroke-linecap="round"/>"##,
};
static IC_HOST: Icon = Icon {
    name: "deck-host",
    view: 256.0,
    body: r##"<circle cx="128" cy="128" r="26" fill="none" stroke="currentColor" stroke-width="20"/><path d="M128,42 L128,68 M128,188 L128,214 M42,128 L68,128 M188,128 L214,128 M68,68 L86,86 M170,170 L188,188 M188,68 L170,86 M86,170 L68,188" stroke="currentColor" stroke-width="18" stroke-linecap="round"/>"##,
};
static IC_RIGHT: Icon = Icon {
    name: "caret-right-bold",
    view: 256.0,
    body: r##"<path d="M184.49,136.49l-80,80a12,12,0,0,1-17-17L159,128,87.51,56.49a12,12,0,0,1,17-17l80,80A12,12,0,0,1,184.49,136.49Z" fill="currentColor"/>"##,
};

pub const WALLS: [WallSpec; 8] = [
    WallSpec { id: "clockwork", name: "Clockwork", short: "Clockwork", detail: "Brass pendulum shaft on omace driving a bridging escapement gear & celestial orrery on acephos.", accent: 0xe6b355, icon: &IC_CLOCKWORK },
    WallSpec { id: "prism", name: "Optical Prism", short: "Prism", detail: "Collimated white laser through floating lenses into a bezel crystal dispersing 8 live spectral rays.", accent: 0x5eb0ff, icon: &IC_PRISM },
    WallSpec { id: "mercury", name: "Mercury Lake", short: "Mercury", detail: "Liquid-mercury cascade pouring through the bezel into a bioluminescent ripple lake with floating lanterns.", accent: 0x3dd6d0, icon: &IC_MERCURY },
    WallSpec { id: "tectonic", name: "Tectonic Rift", short: "Tectonic", detail: "Live vertical seismograph fault-line tearing into 18 rolling 3D volcanic topographic ridges.", accent: 0xffa23a, icon: &IC_TECTONIC },
    WallSpec { id: "synapse", name: "Glass Spine", short: "Synapse", detail: "Translucent glass spinal column firing kick action potentials across a 6-branch neural canopy.", accent: 0xb48cff, icon: &IC_SYNAPSE },
    WallSpec { id: "ribbons", name: "Silk Ribbons", short: "Ribbons", detail: "Eight 3D acoustic silk ribbons pouring down omace and streaming across acephos with every beat.", accent: 0xefa443, icon: &IC_RIBBONS },
    WallSpec { id: "eyes", name: "Eyes Skin", short: "Eyes", detail: "Unsettling living skin of eyes and mouths tracking glowing thread bugs across both monitors.", accent: 0xff3b5f, icon: &IC_EYES },
    WallSpec { id: "calm", name: "Calm Painting", short: "Calm", detail: "Original painted dual-monitor canvas with ambient dust, album halo, and soft acoustic strings.", accent: 0x32d583, icon: &IC_CALM },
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
    pub taps: u32,
    pub pull_x: f32,
    pub out: Option<Sender<String>>,
    pub inbox: Option<Receiver<deck_net::DeckNews>>,
}

impl DeckState {
    pub fn new(host: String) -> Self {
        Self {
            host_edit: TextEdit::new(&host),
            host,
            online: false,
            look: String::from("ribbons"),
            last_rtt_ms: None,
            taps: 0,
            pull_x: 0.0,
            out: None,
            inbox: None,
        }
    }

    pub fn current_spec(&self) -> &'static WallSpec {
        WALLS.iter().find(|w| w.id == self.look).unwrap_or(&WALLS[5])
    }

    pub fn step_id(&self, by: isize) -> &'static str {
        let idx = WALLS.iter().position(|w| w.id == self.look).unwrap_or(5);
        let len = WALLS.len() as isize;
        let next = ((idx as isize + by).rem_euclid(len)) as usize;
        WALLS[next].id
    }
}

fn on_fill_color(c: Color) -> Color {
    if c == red() { ink() } else { black() }
}

/// Top pill switcher identical to Doom's `X | Instagram` sliding white capsule.
fn deck_switch(w: f32, h: f32) -> El {
    let part = (w - 8.0) / 2.0;
    let thumb = el()
        .key("deck_thumb")
        .size(part, h - 8.0)
        .radius((h - 8.0) / 2.0)
        .continuous_corners()
        .fill(ink())
        .absolute(4.0, 4.0)
        .offset_motion(MOVE);

    el().key("deck_switch")
        .size(w, h)
        .radius(h / 2.0)
        .fill(raised())
        .child(thumb)
        .child(
            press("tab_walls", "Walls", |_, _| {})
                .size(part, h - 8.0)
                .absolute(4.0, 4.0)
                .child(
                    row().items_center().gap(8.0)
                        .child(icon(&IC_WALLS, 18.0).color(black()))
                        .child(label("Walls", black())),
                ),
        )
        .child(
            press("tab_doom", "Doom", |s, tx| {
                s.route = Route::Doom;
                tx.instant();
            })
            .size(part, h - 8.0)
            .absolute(4.0 + part, 4.0)
            .child(
                row().items_center().gap(8.0)
                    .child(icon(&IC_DOOM, 18.0).color(dim()))
                    .child(label("Doom", dim())),
            ),
        )
}

/// One 4-across squircle wall pad — matches Doom's `Like | Repost | Following | Send to T3` tiles.
fn wall_tile(s: &Remote, spec: &'static WallSpec, w: f32, h: f32) -> El {
    let active = s.deck.look == spec.id;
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
        press(format!("wall:{id}"), spec.name, move |s, tx| {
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

/// Wide pill button matching Doom's `Background | Quit` and `Thread | Open` rows.
fn pill_btn(
    key: &'static str,
    name: &'static str,
    ic: &'static Icon,
    tint: Color,
    w: f32,
    h: f32,
    f: impl Fn(&mut Remote, &mut Tx) + 'static,
) -> El {
    surface(press(key, name, f), raised())
        .size(w, h)
        .radius(20.0)
        .child(
            row().items_center().gap(9.0)
                .child(icon(ic, 20.0).color(tint))
                .child(label(name, tint)),
        )
}

pub fn view(s: &Remote, w: f32, h: f32) -> El {
    let dk = &s.deck;
    let cur = dk.current_spec();
    let acc = Color::srgb(cur.accent);

    // 1. Top bar: sliding `[ Walls | Doom ]` capsule + Host settings squircle
    let sw_w = w - (52.0 + GAP);
    let top = row().w(w).h(52.0).gap(GAP)
        .child(deck_switch(sw_w, 52.0))
        .child(glyph(s, "deck_host", "Host", &IC_HOST, (52.0, 52.0), |s, tx| {
            s.deck.host_edit = TextEdit::new(&s.deck.host);
            s.route = Route::Host;
            tx.instant();
        }));

    // 2. Quick row: Prev Wall | Next Wall (matches Doom's Background | Quit pill row)
    let half = (w - GAP) / 2.0;
    let nav_row = row().w(w).h(54.0).gap(GAP)
        .child(pill_btn("prev_wall", "Prev wall", &icons::LEFT, ink(), half, 54.0, |s, tx| {
            let id = s.deck.step_id(-1);
            s.select_wall(id, tx);
        }))
        .child(pill_btn("next_wall", "Next wall", &IC_RIGHT, ink(), half, 54.0, |s, tx| {
            let id = s.deck.step_id(1);
            s.select_wall(id, tx);
        }));

    // 3. Two 4-across squircle rows for ALL 8 walls (identical geometry to Doom's Like/Repost/Following/Send)
    let tile_w = (w - GAP * 3.0) / 4.0;
    let tile_h = 84.0;
    let mut row1 = row().w(w).h(tile_h).gap(GAP);
    for spec in &WALLS[0..4] {
        row1 = row1.child(wall_tile(s, spec, tile_w, tile_h));
    }
    let mut row2 = row().w(w).h(tile_h).gap(GAP);
    for spec in &WALLS[4..8] {
        row2 = row2.child(wall_tile(s, spec, tile_w, tile_h));
    }

    // 4. Doom app quick-launch pill row (matches Doom's Thread | Open row)
    let doom_label = if !s.online {
        "Doom · offline"
    } else if !s.status.open {
        "Open Doom"
    } else if s.status.source == "ig" {
        "Doom · Instagram"
    } else {
        "Doom · X"
    };
    let status_lbl = if dk.online {
        match dk.last_rtt_ms {
            Some(ms) => format!("Live · {} ms", ms.max(1)),
            None => "Live · synced".into(),
        }
    } else {
        "Reconnecting…".into()
    };
    let doom_row = row().w(w).h(54.0).gap(GAP)
        .child(
            surface(
                press("launch_doom", "Open Doom", |s, tx| {
                    s.route = Route::Doom;
                    tx.instant();
                }),
                raised(),
            )
            .size(half, 54.0)
            .radius(20.0)
            .child(
                row().items_center().gap(9.0)
                    .child(icon(&IC_DOOM, 20.0).color(ink()))
                    .child(label(doom_label, ink())),
            ),
        )
        .child(
            surface(
                press("sync_status", "Host", |s, tx| {
                    s.deck.host_edit = TextEdit::new(&s.deck.host);
                    s.route = Route::Host;
                    tx.instant();
                }),
                raised(),
            )
            .size(half, 54.0)
            .radius(20.0)
            .child(
                row().items_center().gap(9.0)
                    .child(el().size(9.0, 9.0).radius(5.0).fill(if dk.online { green() } else { orange() }))
                    .child(label(status_lbl, if dk.online { ink() } else { dim() })),
            ),
        );

    // 5. Large bottom Hero Stage Card (matches Doom's bottom tweet card — swipe left/right to cycle walls!)
    let used = 52.0 + 54.0 + tile_h + tile_h + 54.0 + GAP * 5.0;
    let card_h = (h - used).max(180.0);
    let inner_w = w - 44.0;
    let idx = WALLS.iter().position(|x| x.id == cur.id).unwrap_or(0) + 1;

    let stage_card = el()
        .key("deck_stage")
        .size(w, card_h)
        .radius(28.0)
        .continuous_corners()
        .fill(card())
        .offset(dk.pull_x, 0.0)
        .offset_motion(Spring::new(0.28, 0.1))
        .on_drag(|s: &mut Remote, d: &mut Drag, tx: &mut Tx| {
            match d.phase {
                Phase::Down => s.deck.pull_x = 0.0,
                Phase::Move => s.deck.pull_x = 36.0 * (d.dx / 140.0).tanh(),
                Phase::Up => {
                    s.deck.pull_x = 0.0;
                    if !d.cancelled && d.dx.abs() > 36.0 {
                        let by = if d.dx < 0.0 { 1 } else { -1 };
                        let id = s.deck.step_id(by);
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
                    col().w(inner_w).gap(10.0)
                        .child(
                            row().w(inner_w).items_center().justify_between()
                                .child(
                                    col().gap(3.0)
                                        .child(title(cur.name))
                                        .child(text(format!("omace + acephos · #{idx} of 8")).font(TextStyle::new(14.5, 500.0).lh(19.0)).color(dim())),
                                )
                                .child(
                                    el().size(48.0, 48.0)
                                        .radius(16.0)
                                        .continuous_corners()
                                        .fill(acc)
                                        .center()
                                        .child(icon(cur.icon, 24.0).color(on_fill_color(acc))),
                                ),
                        )
                        .child(el().h(6.0))
                        .child(body(cur.detail, ink().alpha(0.88)).w(inner_w).wrap())
                        .child(el().h(4.0))
                        .child(
                            text(format!("apportd · {}", dk.host))
                                .font(TextStyle::new(14.0, 600.0).lh(18.0))
                                .color(dim()),
                        ),
                )
                .child(
                    row().w(inner_w).items_center().justify_center().gap(8.0)
                        .child(icon(&IC_WALLS, 15.0).color(dim()))
                        .child(text("Swipe left or right to cycle walls").font(TextStyle::new(13.5, 500.0).lh(18.0)).color(dim())),
                ),
        );

    col().w(w).h(h).gap(GAP)
        .child(top)
        .child(nav_row)
        .child(row1)
        .child(row2)
        .child(doom_row)
        .child(stage_card)
}

pub fn host_sheet(s: &Remote, w: f32, h: f32) -> El {
    let top = row()
        .w(w)
        .h(52.0)
        .items_center()
        .justify_between()
        .child(title("Host"))
        .child(glyph(s, "close_host", "Back", &icons::CLOSE, (52.0, 52.0), |s, tx| {
            s.route = Route::Deck;
            tx.instant();
        }));

    let input = text_input(&s.deck.host_edit, TextStyle::new(17.0, 600.0).lh(22.0))
        .single_line()
        .key("host_field")
        .placeholder("THE-COMPUTER", dim())
        .color(ink())
        .w(w - 32.0)
        .h(48.0)
        .on_edit(|s: &mut Remote| &mut s.deck.host_edit)
        .on_submit(|s: &mut Remote, tx: &mut Tx| {
            let next = s.deck.host_edit.text.trim().to_owned();
            if !next.is_empty() {
                s.set_host(next);
                s.route = Route::Deck;
                tx.instant();
            }
        });

    let field_box = el()
        .w(w)
        .h(58.0)
        .radius(20.0)
        .continuous_corners()
        .fill(raised())
        .center()
        .child(input);

    let save = plain("save_host", "Connect", (w, 54.0), true, |s, tx| {
        let next = s.deck.host_edit.text.trim().to_owned();
        if !next.is_empty() {
            s.set_host(next);
            s.route = Route::Deck;
            tx.instant();
        }
    });

    col()
        .w(w)
        .h(h)
        .gap(16.0)
        .child(top)
        .child(body("Tailscale IP of omace (walls on :7668, Doom on :7666).", dim()).w(w).wrap())
        .child(field_box)
        .child(save)
}
