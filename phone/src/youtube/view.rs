//! Full OLED-black YouTube mini-app UI for apportd (targets `acephos` OR `omace`).

use super::{FeedTab, Page, VideoCard, YouTube};
use crate::ui::*;
use crate::{Apportd, Route, icons};
use rune::{
    Color, Drag, El, Haptic, Icon, ImpactStrength, KeyboardDismissMode, Phase, ScrollSpec, Spring,
    SurfaceFit, TextStyle, Tx, col, el, icon, row, text, text_input,
};

pub static IC_YOUTUBE: Icon = Icon {
    name: "app-youtube",
    view: 256.0,
    body: r##"<rect x="28" y="56" width="200" height="144" rx="34" fill="none" stroke="currentColor" stroke-width="20"/><polygon points="106,96 106,160 166,128" fill="currentColor"/>"##,
};
static IC_FIND: Icon = Icon {
    name: "yt-find",
    view: 24.0,
    body: r##"<circle cx="11" cy="11" r="6.5" fill="none" stroke="currentColor" stroke-width="2"/><path d="M16 16l4.5 4.5" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"##,
};
static IC_PLAY: Icon = Icon {
    name: "yt-play",
    view: 24.0,
    body: r##"<path d="M7.5 4.5v15l12-7.5z" fill="currentColor"/>"##,
};
static IC_PAUSE: Icon = Icon {
    name: "yt-pause",
    view: 24.0,
    body: r##"<rect x="5.5" y="4.5" width="4.5" height="15" rx="1.5" fill="currentColor"/><rect x="14" y="4.5" width="4.5" height="15" rx="1.5" fill="currentColor"/>"##,
};
static IC_NEXT: Icon = Icon {
    name: "yt-next",
    view: 24.0,
    body: r##"<path d="M5.5 5l9 7-9 7z" fill="currentColor"/><rect x="16" y="5" width="2.8" height="14" rx="1" fill="currentColor"/>"##,
};
static IC_CLOSE: Icon = Icon {
    name: "yt-close",
    view: 24.0,
    body: r##"<path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>"##,
};
static IC_DOWN: Icon = Icon {
    name: "yt-down",
    view: 24.0,
    body: r##"<path d="M5 9l7 7 7-7" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>"##,
};
static IC_VOL: Icon = Icon {
    name: "yt-vol",
    view: 24.0,
    body: r##"<path d="M4 9v6h4l5 4V5L8 9z" fill="currentColor"/><path d="M16 8.5a5 5 0 010 7" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>"##,
};
static IC_MUTE: Icon = Icon {
    name: "yt-mute",
    view: 24.0,
    body: r##"<path d="M4 9v6h4l5 4V5L8 9z" fill="currentColor"/><path d="M16 9l5 6M21 9l-5 6" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>"##,
};
static IC_PLUS: Icon = Icon {
    name: "yt-plus",
    view: 24.0,
    body: r##"<path d="M12 5v14M5 12h14" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>"##,
};
static IC_MINUS: Icon = Icon {
    name: "yt-minus",
    view: 24.0,
    body: r##"<path d="M5 12h14" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>"##,
};
static IC_GEAR: Icon = Icon {
    name: "yt-gear",
    view: 24.0,
    body: r##"<circle cx="12" cy="12" r="3" fill="none" stroke="currentColor" stroke-width="2"/><path d="M12 2v3M12 19v3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M2 12h3M19 12h3M4.9 19.1L7 17M17 7l2.1-2.1" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"##,
};

const SEARCH_BG: u32 = 0x1a1a1f;
const MINI_BG: u32 = 0x232329;
const DIVIDER: u32 = 0x232329;

pub fn pad_words(s: &Apportd) -> String {
    let y = &s.yt;
    if !y.online { return "Offline".into(); }
    if y.state.active && !y.state.title.is_empty() {
        return format!("{} · {}", y.state.display, y.state.title);
    }
    format!("Ready · {}", y.state.display)
}

fn fmt_time(ms: i64) -> String {
    let secs = (ms.max(0) / 1000) as u64;
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

fn chip(key: impl Into<String>, label: &str, active: bool, on_tap: impl Fn(&mut Apportd, &mut Tx) + 'static) -> El {
    let (bg, fg) = if active { (ink(), black()) } else { (raised(), ink()) };
    surface(press_on::<Apportd>(key.into(), label.to_owned(), on_tap), bg)
        .h(34.0).px(13.0).radius(17.0).continuous_corners()
        .child(text(label.to_owned()).font(TextStyle::new(13.0, 600.0).lh(16.0)).color(fg))
}

fn display_switcher(cur: &str) -> El {
    row().gap(6.0)
        .child(chip("yt_disp_ace", "acephos", cur == "acephos", |s, tx| s.yt.set_display("acephos", tx)))
        .child(chip("yt_disp_oma", "omace", cur == "omace", |s, tx| s.yt.set_display("omace", tx)))
}

fn thumb_box(y: &YouTube, url: &str, w: f32, h: f32, radius: f32, dur: &str) -> El {
    let mut box_el = el().size(w, h).radius(radius).continuous_corners().clip_rounded(radius).fill(Color::srgb(0x1b1b22));
    if let Some(img) = y.thumb_image(url) {
        box_el = box_el.pixels_fit(img.pixels(), SurfaceFit::Fill);
    } else {
        box_el = box_el.center().child(icon(&IC_YOUTUBE, (h * 0.35).min(38.0)).color(dim()));
    }
    if !dur.is_empty() {
        box_el = box_el.child(
            el().px(6.0).py(2.0).radius(6.0).fill(black().alpha(0.78))
                .child(text(dur.to_owned()).font(TextStyle::new(11.0, 650.0).lh(14.0)).color(ink()))
                .absolute((w - 52.0).max(6.0), (h - 24.0).max(4.0)),
        );
    }
    box_el
}

fn video_card_el(y: &YouTube, c: &VideoCard, key: String, w: f32) -> El {
    let card_c = c.clone();
    let th_h = (w * 9.0 / 16.0).round();
    let meta = if !c.channel.is_empty() && !c.views.is_empty() {
        format!("{} · {}", c.channel, c.views)
    } else if !c.channel.is_empty() {
        c.channel.clone()
    } else {
        c.views.clone()
    };
    press_on::<Apportd>(key, c.title.clone(), move |s, tx| s.yt.play_card(&card_c, tx))
        .w(w).radius(18.0).continuous_corners().fill(card())
        .child(
            col().w(w).gap(10.0).pb(12.0)
                .child(thumb_box(y, &c.thumb, w, th_h, 18.0, &c.dur))
                .child(
                    col().w(w).px(12.0).gap(3.0)
                        .child(text(c.title.clone()).font(TextStyle::new(15.5, 650.0).lh(20.0)).color(ink()).w(w - 24.0).wrap())
                        .children((!meta.is_empty()).then(|| text(meta).font(TextStyle::new(13.0, 500.0).lh(17.0)).color(dim()).w(w - 24.0).truncate())),
                ),
        )
}

fn compact_video_row(y: &YouTube, c: &VideoCard, key: String, w: f32, divided: bool) -> El {
    let card_c = c.clone();
    let row_el = press_on::<Apportd>(key, c.title.clone(), move |s, tx| s.yt.play_card(&card_c, tx))
        .w(w).h(76.0).px(10.0)
        .child(
            row().w(w - 20.0).items_center().gap(12.0)
                .child(thumb_box(y, &c.thumb, 104.0, 58.0, 10.0, &c.dur))
                .child(
                    col().w((w - 140.0).max(80.0)).gap(3.0)
                        .child(text(c.title.clone()).font(TextStyle::new(14.0, 600.0).lh(18.0)).color(ink()).truncate())
                        .child(text(c.channel.clone()).font(TextStyle::new(12.5, 500.0).lh(16.0)).color(dim()).truncate()),
                ),
        );
    if divided {
        col().w(w).child(el().w(w - 20.0).h(1.0).ml(10.0).fill(Color::srgb(DIVIDER))).child(row_el)
    } else {
        row_el
    }
}

fn mini_bar(s: &Apportd, w: f32) -> Option<El> {
    let st = &s.yt.state;
    if !st.active || st.id.is_empty() { return None; }
    let play_ic = if st.playing { &IC_PAUSE } else { &IC_PLAY };
    Some(
        el().key("yt_mini").w(w).h(62.0).radius(20.0).continuous_corners().fill(Color::srgb(MINI_BG))
            .px(10.0).items_center()
            .child(
                row().w(w - 20.0).h(62.0).items_center().justify_between()
                    .child(
                        press_on::<Apportd>("yt_open_pl", "Open YouTube remote", |s, tx| s.yt.open_player(tx))
                            .w(w - 116.0).h(54.0).radius(14.0)
                            .child(
                                row().w(w - 116.0).items_center().gap(10.0)
                                    .child(thumb_box(&s.yt, &st.thumb, 64.0, 38.0, 8.0, ""))
                                    .child(
                                        col().w((w - 196.0).max(70.0)).gap(1.0)
                                            .child(text(if st.title.is_empty() { st.id.clone() } else { st.title.clone() })
                                                .font(TextStyle::new(14.5, 600.0).lh(18.0)).color(ink()).truncate())
                                            .child(text(format!("{} · {}p", st.display, if st.height > 0 { st.height } else { st.quality }))
                                                .font(TextStyle::new(12.0, 500.0).lh(16.0)).color(dim()).truncate()),
                                    ),
                            ),
                    )
                    .child(
                        row().items_center().gap(4.0)
                            .child(
                                press_on::<Apportd>("yt_mini_tg", "Play or pause", |s, tx| s.yt.toggle_play(tx))
                                    .size(40.0, 40.0).radius(20.0).child(icon(play_ic, 21.0).color(ink())),
                            )
                            .child(
                                press_on::<Apportd>("yt_mini_x", "Close video", |s, tx| s.yt.close_video(tx))
                                    .size(40.0, 40.0).radius(20.0).child(icon(&IC_CLOSE, 18.0).color(dim())),
                            ),
                    ),
            ),
    )
}

pub fn view(s: &Apportd, w: f32, h: f32, kb: f32) -> (&'static str, El) {
    let y = &s.yt;
    let body_el = match y.page {
        Page::Browse => browse_view(s, w, h, kb),
        Page::Playlist => playlist_view(s, w, h),
        Page::Player => player_view(s, w, h),
        Page::Settings => settings_view(s, w, h),
    };
    let wrapped = if let Some((msg, _)) = &y.toast {
        el().w(w).h(h)
            .child(body_el)
            .child(
                el().px(16.0).py(10.0).radius(16.0).continuous_corners().fill(Color::srgb(0x282830))
                    .child(small(msg.clone(), ink()))
                    .absolute((w - 220.0).max(0.0) / 2.0, 62.0),
            )
    } else {
        body_el
    };
    let name = match y.page {
        Page::Browse => "yt_browse",
        Page::Playlist => "yt_playlist",
        Page::Player => "yt_player",
        Page::Settings => "yt_settings",
    };
    (name, wrapped)
}

fn browse_view(s: &Apportd, w: f32, h: f32, kb: f32) -> El {
    let y = &s.yt;
    let top = row().w(w).h(52.0).items_center().justify_between()
        .child(
            row().items_center().gap(12.0)
                .child(glyph_on::<Apportd>(0, "yt_back", "Back", &icons::LEFT, (52.0, 52.0), |s, tx| {
                    s.route = Route::Home;
                    tx.instant();
                }))
                .child(title("YouTube")),
        )
        .child(display_switcher(&y.state.display));

    let has_q = !y.search_edit.text.is_empty();
    let search_bar = row().w(w).h(48.0).radius(14.0).continuous_corners().fill(Color::srgb(SEARCH_BG))
        .px(13.0).items_center().gap(10.0)
        .child(icon(&IC_FIND, 19.0).color(dim()))
        .child(
            text_input(&y.search_edit, TextStyle::new(15.5, 500.0))
                .single_line()
                .key("yt_search")
                .label("Search YouTube")
                .placeholder("Search YouTube", dim())
                .color(ink())
                .w(w - if has_q { 92.0 } else { 54.0 }).h(44.0).py(12.0)
                .on_edit(|s: &mut Apportd| &mut s.yt.search_edit)
                .on_submit(|s: &mut Apportd, tx: &mut Tx| s.yt.submit_search(tx)),
        )
        .children(has_q.then(|| {
            press_on::<Apportd>("yt_clr_s", "Clear", |s, tx| {
                s.yt.search_edit = rune::TextEdit::new("");
                s.yt.search_query.clear();
                s.yt.search_items.clear();
                s.yt.search_suggestions.clear();
                s.yt.show_suggestions = false;
                tx.instant();
            }).size(34.0, 34.0).radius(17.0).child(icon(&IC_CLOSE, 16.0).color(dim()))
        }));

    let tabs = row().key("yt_tabs").w(w).h(38.0).scroll_x().child(
        row().gap(8.0).pr(12.0)
            .child(chip("yt_t_home", "Home", y.tab == FeedTab::Home, |s, tx| s.yt.select_tab(FeedTab::Home, tx)))
            .child(chip("yt_t_subs", "Subscriptions", y.tab == FeedTab::Subs, |s, tx| s.yt.select_tab(FeedTab::Subs, tx)))
            .child(chip("yt_t_wl", "Watch Later", y.tab == FeedTab::WatchLater, |s, tx| s.yt.select_tab(FeedTab::WatchLater, tx)))
            .child(chip("yt_t_hist", "History", y.tab == FeedTab::History, |s, tx| s.yt.select_tab(FeedTab::History, tx)))
            .child(chip("yt_t_pl", "Playlists", y.tab == FeedTab::Playlists, |s, tx| s.yt.select_tab(FeedTab::Playlists, tx))),
    );

    let mini = mini_bar(s, w);
    let mini_h = if mini.is_some() { 72.0 } else { 0.0 };
    let scroll_h = (h - 52.0 - 48.0 - 38.0 - 36.0 - mini_h - kb).max(140.0);

    let mut content = col().w(w).gap(14.0).pb(20.0);
    if !y.search_edit.text.trim().is_empty() {
        if y.show_suggestions && !y.search_suggestions.is_empty() {
            let sugs = row().gap(8.0).pr(12.0).children(y.search_suggestions.iter().take(6).enumerate().map(|(i, sg)| {
                let q = sg.clone();
                surface(press_on::<Apportd>(format!("ysug:{i}"), q.clone(), move |s, tx| s.yt.pick_suggestion(q.clone(), tx)), card())
                    .h(32.0).px(12.0).radius(14.0).continuous_corners().child(small(sg.clone(), dim()))
            }));
            content = content.child(row().key("yt_sugs").w(w).h(34.0).scroll_x().child(sugs));
        }
        if y.search_loading && y.search_items.is_empty() {
            content = content.child(body("Searching YouTube...", dim()).pl(4.0));
        } else if y.search_items.is_empty() {
            content = content.child(body("No results", dim()).pl(4.0));
        } else {
            for (i, c) in y.search_items.iter().enumerate() {
                content = content.child(video_card_el(y, c, format!("ysr:{i}:{}", c.id), w));
            }
        }
    } else {
        let items = match y.tab {
            FeedTab::Home => &y.home,
            FeedTab::Subs => &y.subs,
            FeedTab::WatchLater | FeedTab::History | FeedTab::Playlists => &y.lib_items,
        };
        if items.is_empty() {
            let msg = if !y.online { "Connecting to omace..." } else if y.lib_loading { "Loading..." } else { "Loading feed..." };
            content = content.child(body(msg, dim()).pl(4.0));
        } else {
            for (i, c) in items.iter().enumerate() {
                content = content.child(video_card_el(y, c, format!("yf:{i}:{}", c.id), w));
            }
        }
    }

    col().w(w).h(h).gap(10.0)
        .child(top)
        .child(search_bar)
        .child(tabs)
        .child(
            col().key("yt_browse_scroll").w(w).h(scroll_h)
                .scroll(ScrollSpec::default())
                .keyboard_dismiss_mode(KeyboardDismissMode::OnDrag)
                .child(content),
        )
        .children(mini)
}

fn playlist_view(s: &Apportd, w: f32, h: f32) -> El {
    let y = &s.yt;
    let top = row().w(w).h(52.0).items_center().gap(12.0)
        .child(glyph_on::<Apportd>(0, "yt_pl_back", "Back", &icons::LEFT, (52.0, 52.0), |s, tx| {
            s.yt.page = Page::Browse;
            tx.instant();
        }))
        .child(text(y.playlist_title.clone()).font(TextStyle::new(20.0, 700.0).lh(26.0)).color(ink()).w(w - 70.0).truncate());
    let mut content = col().w(w).gap(14.0).pb(20.0);
    if y.playlist_loading && y.playlist_items.is_empty() {
        content = content.child(body("Loading playlist...", dim()).pl(4.0));
    } else {
        for (i, c) in y.playlist_items.iter().enumerate() {
            content = content.child(video_card_el(y, c, format!("ypl:{i}:{}", c.id), w));
        }
    }
    col().w(w).h(h).gap(10.0)
        .child(top)
        .child(col().key("yt_pl_scroll").w(w).h((h - 62.0).max(200.0)).scroll(ScrollSpec::default()).child(content))
}

fn player_view(s: &Apportd, w: f32, h: f32) -> El {
    let y = &s.yt;
    let st = &y.state;
    let top = row().w(w).h(48.0).items_center().justify_between()
        .child(glyph_on::<Apportd>(0, "ytp_back", "Back", &IC_DOWN, (48.0, 48.0), |s, tx| {
            s.yt.page = s.yt.prev_page;
            tx.instant();
        }))
        .child(display_switcher(&st.display))
        .child(
            row().items_center().gap(4.0)
                .child(glyph_on::<Apportd>(0, "ytp_cfg", "Quality & Speed", &IC_GEAR, (44.0, 44.0), |s, tx| {
                    s.yt.page = Page::Settings;
                    tx.instant();
                }))
                .child(glyph_on::<Apportd>(0, "ytp_close", "Close video", &IC_CLOSE, (44.0, 44.0), |s, tx| {
                    s.yt.close_video(tx);
                })),
        );

    let th_h = (w * 9.0 / 16.0).min(198.0).round();
    let preview = thumb_box(y, &st.thumb, w, th_h, 18.0, "");

    let quality_lbl = if st.height > 0 { format!("{}p", st.height) } else { format!("{}p", st.quality) };
    let speed_lbl = if st.speed == 100 { "1×".into() } else { format!("{:.2}×", st.speed as f32 / 100.0) };
    let cap_lbl = if st.caption >= 0 { "CC On" } else { "CC Off" };

    let title_block = col().w(w).gap(4.0)
        .child(text(if st.title.is_empty() { "Loading video...".into() } else { st.title.clone() })
            .font(TextStyle::new(18.0, 700.0).lh(23.0)).color(ink()).w(w).wrap())
        .child(
            row().w(w).items_center().justify_between()
                .child(text(if !st.err.is_empty() { st.err.clone() } else if st.loading { format!("Starting on {}...", st.display) } else { st.channel.clone() })
                    .font(TextStyle::new(13.5, 500.0).lh(18.0)).color(if !st.err.is_empty() { red() } else { dim() }).w(w - 110.0).truncate())
                .children((!st.channel_id.is_empty()).then(|| {
                    let ch = st.channel_id.clone();
                    let next_sub = !st.subscribed;
                    chip("ytp_sub", if st.subscribed { "Subscribed" } else { "Subscribe" }, st.subscribed, move |s, tx| {
                        s.yt.state.subscribed = next_sub;
                        s.yt.send(format!("SUBSCRIBE {ch} {}", if next_sub { 1 } else { 0 }));
                        tx.instant();
                    })
                })),
        );

    // Seek bar (with live chapter name!)
    let dur = st.dur_ms.max(1) as f32;
    let live_frac = (st.live_pos_ms() as f32 / dur).clamp(0.0, 1.0);
    let frac = y.seek_drag.map_or(live_frac, |(_, cur)| cur);
    let shown_pos = (frac * st.dur_ms.max(0) as f32) as i64;
    let seek_fill = (w * frac).round().max(4.0);
    let seek_bar = el().key("yt_seek").role("slider").size(w, 28.0).radius(14.0).continuous_corners().clip_rounded(14.0)
        .fill(raised())
        .child(el().key("yt_seek_fill").size(seek_fill, 28.0).absolute(0.0, 0.0).fill(red()))
        .child(
            row().size(w, 28.0).px(12.0).items_center().justify_between().absolute(0.0, 0.0)
                .child(text(fmt_time(shown_pos)).font(TextStyle::new(11.5, 650.0).lh(14.0)).color(ink()))
                .child(text(fmt_time(st.dur_ms)).font(TextStyle::new(11.5, 650.0).lh(14.0)).color(ink().alpha(0.85))),
        )
        .on_drag(move |s: &mut Apportd, d: &mut Drag, tx: &mut Tx| {
            match d.phase {
                Phase::Down => {
                    let dur_f = s.yt.state.dur_ms.max(1) as f32;
                    let cur = (s.yt.state.live_pos_ms() as f32 / dur_f).clamp(0.0, 1.0);
                    s.yt.seek_drag = Some((cur, cur));
                    tx.instant();
                }
                Phase::Move => {
                    if let Some((start, _)) = s.yt.seek_drag {
                        let next = (start + d.dx / d.w.max(1.0)).clamp(0.0, 1.0);
                        s.yt.seek_drag = Some((start, next));
                        tx.instant();
                    }
                }
                Phase::Up => {
                    let fp = s.yt.seek_drag.take().map(|(_, c)| c);
                    if !d.cancelled && let Some(p) = fp && s.yt.state.dur_ms > 0 {
                        let ms = (p * s.yt.state.dur_ms as f32) as i64;
                        s.yt.state.pos_ms = ms;
                        s.yt.state.got_at = Some(std::time::Instant::now());
                        s.yt.send(format!("SEEK {ms}"));
                    }
                    tx.instant();
                }
            }
        }).touch_drags_at_once();

    // Transport controls (-10s | Play/Pause | +10s | Next)
    let play_ic = if st.playing { &IC_PAUSE } else { &IC_PLAY };
    let transport = row().w(w).h(62.0).items_center().justify_between().px(10.0)
        .child(
            surface(press_on::<Apportd>("yt_rw", "Back 10 seconds", |s, tx| s.yt.seek_rel(-10_000, tx)), raised())
                .size(64.0, 46.0).radius(18.0).continuous_corners().child(small("-10s", ink())),
        )
        .child(
            surface(press_on::<Apportd>("yt_tg", "Play or pause", |s, tx| s.yt.toggle_play(tx)), ink())
                .size(62.0, 62.0).radius(31.0).child(icon(play_ic, 28.0).color(black())),
        )
        .child(
            surface(press_on::<Apportd>("yt_ff", "Forward 10 seconds", |s, tx| s.yt.seek_rel(10_000, tx)), raised())
                .size(64.0, 46.0).radius(18.0).continuous_corners().child(small("+10s", ink())),
        )
        .child(
            surface(press_on::<Apportd>("yt_nxt", "Next video", |s, tx| { s.yt.send("NEXT".into()); tx.instant(); }), raised())
                .size(48.0, 46.0).radius(18.0).continuous_corners().child(icon(&IC_NEXT, 22.0).color(ink())),
        );

    // Volume bar for active display (acephos OR omace!)
    let shown_vol = y.vol_drag.map_or(st.vol as f32, |(_, c)| c).clamp(0.0, 90.0);
    let vol_pct = (shown_vol / 90.0).clamp(0.0, 1.0);
    let vol_words = if st.muted || shown_vol <= 0.5 { "Muted".into() } else { format!("{}%", shown_vol.round() as i64) };
    let bar_w = (w - 132.0).max(120.0);
    let bar_h = 46.0;
    let vol_fill = (bar_w * vol_pct).round();
    let disp_lbl = st.display.clone();
    let vol_line = |c: Color| row().size(bar_w, bar_h).px(14.0).items_center().justify_between()
        .child(static_label(disp_lbl.clone(), c)).child(static_label(vol_words.clone(), c)).absolute(0.0, 0.0);

    let vol_slider = el().key("yt_vol").role("slider").size(bar_w, bar_h).radius(18.0).continuous_corners().clip_rounded(18.0)
        .fill(raised()).press_scale(0.985)
        .child(vol_line(ink()))
        .child(
            el().key("yt_vol_fill").size(vol_fill, bar_h).absolute(0.0, 0.0).clip_rounded(0.0).fill(ink())
                .motion(Spring::new(0.08, 0.0)).child(vol_line(black())),
        )
        .on_drag(move |s: &mut Apportd, d: &mut Drag, tx: &mut Tx| {
            match d.phase {
                Phase::Down => {
                    let start = s.yt.state.vol as f32;
                    s.yt.vol_drag = Some((start, start));
                    tx.instant();
                }
                Phase::Move => {
                    if let Some((from, _)) = s.yt.vol_drag && d.dx.abs() > 2.0 {
                        let to = (from + d.dx / d.w.max(1.0) * 90.0).round().clamp(0.0, 90.0);
                        if to == 0.0 || to == 90.0 { tx.haptic(Haptic::Impact(ImpactStrength::Light)); }
                        s.yt.vol_drag = Some((from, to));
                        s.yt.set_volume_val(to as i64, false, tx);
                    }
                }
                Phase::Up => {
                    let fv = s.yt.vol_drag.take().map(|(_, c)| c);
                    if !d.cancelled && let Some(v) = fv { s.yt.set_volume_val(v as i64, true, tx); }
                    tx.instant();
                }
            }
        }).touch_drags_at_once();

    let vol_row = row().w(w).h(bar_h).items_center().gap(6.0)
        .child(
            surface(press_on::<Apportd>("yt_mute", "Mute", |s, tx| { s.yt.send("MUTE".into()); tx.instant(); }), if st.muted { ink() } else { raised() })
                .size(40.0, bar_h).radius(16.0).continuous_corners()
                .child(icon(if st.muted { &IC_MUTE } else { &IC_VOL }, 19.0).color(if st.muted { black() } else { ink() })),
        )
        .child(
            surface(press_on::<Apportd>("yt_vdn", "Volume down", |s, tx| s.yt.step_volume(-5, tx)), raised())
                .size(38.0, bar_h).radius(16.0).continuous_corners().child(icon(&IC_MINUS, 17.0).color(ink())),
        )
        .child(vol_slider)
        .child(
            surface(press_on::<Apportd>("yt_vup", "Volume up", |s, tx| s.yt.step_volume(5, tx)), raised())
                .size(38.0, bar_h).radius(16.0).continuous_corners().child(icon(&IC_PLUS, 17.0).color(ink())),
        );

    // Quick action pills (Like | Watch Later | Quality | Speed | CC | Listen in Music)
    let vid_like = st.id.clone();
    let vid_wl = st.id.clone();
    let vid_mus = st.id.clone();
    let next_like = !st.liked;
    let next_wl = !st.wl;
    let quick_pills = row().key("yt_pills").w(w).h(38.0).scroll_x().child(
        row().gap(8.0).pr(12.0)
            .child(chip("ytp_like", if st.liked { "Liked" } else { "Like" }, st.liked, move |s, tx| {
                s.yt.state.liked = next_like;
                s.yt.send(format!("RATE {vid_like} {}", if next_like { "like" } else { "none" }));
                tx.instant();
            }))
            .child(chip("ytp_wl", if st.wl { "Saved" } else { "Watch Later" }, st.wl, move |s, tx| {
                s.yt.state.wl = next_wl;
                s.yt.send(format!("WATCH_LATER {vid_wl} {}", if next_wl { 1 } else { 0 }));
                tx.instant();
            }))
            .child(chip("ytp_q", &quality_lbl, false, |s, tx| { s.yt.page = Page::Settings; tx.instant(); }))
            .child(chip("ytp_sp", &speed_lbl, st.speed != 100, |s, tx| { s.yt.page = Page::Settings; tx.instant(); }))
            .child(chip("ytp_cc", cap_lbl, st.caption >= 0, |s, tx| { s.yt.page = Page::Settings; tx.instant(); }))
            .child(chip("ytp_sb", if st.sb { "SB On" } else { "SB Off" }, st.sb, |s, tx| {
                let n = !s.yt.state.sb;
                s.yt.state.sb = n;
                s.yt.send(format!("SPONSORBLOCK {}", if n { "on" } else { "off" }));
                tx.instant();
            }))
            .children((!vid_mus.is_empty()).then(|| {
                chip("ytp_mus", "Listen in Music", false, move |s, tx| {
                    s.yt.close_video(tx);
                    s.route = Route::Music;
                    s.music.open_shared(&format!("https://music.youtube.com/watch?v={vid_mus}"), tx);
                })
            })),
    );

    let mut content = col().w(w).gap(12.0).pb(24.0)
        .child(preview)
        .child(title_block)
        .children(st.current_chapter().map(|ch| small(format!("Chapter: {ch}"), dim())))
        .child(seek_bar)
        .child(transport)
        .child(vol_row)
        .child(quick_pills);

    // Chapters list
    if !st.chapters.is_empty() {
        let ch_cards = row().gap(8.0).pr(12.0).children(st.chapters.iter().enumerate().map(|(i, ch)| {
            let ms = ch.ms;
            chip(format!("ych:{i}"), &format!("{} · {}", fmt_time(ms), ch.title), false, move |s, tx| {
                s.yt.state.pos_ms = ms;
                s.yt.state.got_at = Some(std::time::Instant::now());
                s.yt.send(format!("SEEK {ms}"));
                tx.instant();
            })
        }));
        content = content.child(
            col().w(w).gap(8.0)
                .child(text("Chapters").font(TextStyle::new(16.0, 650.0).lh(20.0)).color(ink()))
                .child(row().key("yt_chaps").w(w).h(36.0).scroll_x().child(ch_cards)),
        );
    }

    // Related Up Next videos
    if !y.related.is_empty() {
        let rel_box = col().w(w).radius(18.0).continuous_corners().fill(card())
            .children(y.related.iter().take(12).enumerate().map(|(i, c)| compact_video_row(y, c, format!("yrel:{i}:{}", c.id), w, i > 0)));
        content = content.child(
            col().w(w).gap(8.0)
                .child(text("Up next").font(TextStyle::new(16.0, 650.0).lh(20.0)).color(ink()))
                .child(rel_box),
        );
    }

    col().w(w).h(h).gap(8.0)
        .child(top)
        .child(col().key("yt_player_scroll").w(w).h((h - 56.0).max(240.0)).scroll(ScrollSpec::default()).child(content))
}

fn settings_view(s: &Apportd, w: f32, h: f32) -> El {
    let st = &s.yt.state;
    let top = row().w(w).h(52.0).items_center().gap(12.0)
        .child(glyph_on::<Apportd>(0, "ytcfg_back", "Back", &icons::LEFT, (52.0, 52.0), |s, tx| {
            s.yt.page = Page::Player;
            tx.instant();
        }))
        .child(title("Video Settings"));

    let heights: Vec<u32> = if st.heights.is_empty() { vec![2160, 1440, 1080, 720, 480] } else { st.heights.clone() };
    let q_row = row().key("yt_q_row").w(w).h(38.0).scroll_x().child(
        row().gap(8.0).pr(12.0).children(heights.iter().map(|&qh| {
            chip(format!("ytq:{qh}"), &format!("{qh}p"), st.quality == qh, move |s, tx| {
                s.yt.state.quality = qh;
                s.yt.send(format!("QUALITY {qh}"));
                s.yt.page = Page::Player;
                tx.instant();
            })
        })),
    );

    let speeds: [i64; 6] = [75, 100, 125, 150, 175, 200];
    let sp_row = row().key("yt_sp_row").w(w).h(38.0).scroll_x().child(
        row().gap(8.0).pr(12.0).children(speeds.iter().map(|&sp| {
            let lbl = if sp == 100 { "1×".into() } else { format!("{:.2}×", sp as f32 / 100.0) };
            chip(format!("ytsp:{sp}"), &lbl, st.speed == sp, move |s, tx| {
                s.yt.state.speed = sp;
                s.yt.send(format!("SPEED {sp}"));
                tx.instant();
            })
        })),
    );

    let mut cap_row = row().gap(8.0).pr(12.0)
        .child(chip("ytcap_off", "Off", st.caption < 0, |s, tx| {
            s.yt.state.caption = -1;
            s.yt.send("CAPTION off".into());
            tx.instant();
        }));
    for (i, c) in st.captions.iter().enumerate() {
        let idx = i as i64;
        cap_row = cap_row.child(chip(format!("ytcap:{i}"), &c.name, st.caption == idx, move |s, tx| {
            s.yt.state.caption = idx;
            s.yt.send(format!("CAPTION {idx}"));
            tx.instant();
        }));
    }

    col().w(w).h(h).gap(16.0)
        .child(top)
        .child(col().w(w).gap(8.0).child(heading("Quality")).child(q_row))
        .child(col().w(w).gap(8.0).child(heading("Playback speed")).child(sp_row))
        .child(col().w(w).gap(8.0).child(heading("Captions")).child(row().key("yt_cap_row").w(w).h(38.0).scroll_x().child(cap_row)))
        .child(
            row().w(w).h(58.0).radius(18.0).continuous_corners().fill(card()).px(16.0).items_center().justify_between()
                .child(
                    col().gap(2.0)
                        .child(body("SponsorBlock", ink()))
                        .child(small(format!("Auto-skip sponsors ({} found)", st.sponsor_count), dim())),
                )
                .child(chip("ytcfg_sb", if st.sb { "On" } else { "Off" }, st.sb, |s, tx| {
                    let n = !s.yt.state.sb;
                    s.yt.state.sb = n;
                    s.yt.send(format!("SPONSORBLOCK {}", if n { "on" } else { "off" }));
                    tx.instant();
                })),
        )
}
