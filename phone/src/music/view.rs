//! Full OLED-black YouTube Music UI for apportd.
//! Features: Home (+ mood chips), Explore, full Library (Playlists + Create/Delete, Liked, Albums,
//! Artists, History), Search (+ autocomplete + scope filters), Artist/Album/Playlist detail
//! (+ Subscribe), tactile Volume + Mute + −/+ buttons, Seek bar, Dislike/Like, Quality/Norm
//! options, editable Queue with Radio filter chips, and synced Lyrics.

use super::{BrowseTab, LibTab, Music, Page, PlaylistCard, ShelfItem, Track};
use crate::ui::*;
use crate::{Apportd, Route, icons};
use rune::{
    Color, Drag, El, Haptic, Icon, ImpactStrength, KeyboardDismissMode, Phase, ScrollSpec,
    Spring, SurfaceFit, TextStyle, Tx, col, el, icon, row, text, text_input,
};

pub static IC_MUSIC: Icon = Icon {
    name: "app-music",
    view: 256.0,
    body: r##"<path d="M96,184 V68 L204,44 V160" fill="none" stroke="currentColor" stroke-width="20" stroke-linecap="round" stroke-linejoin="round"/><circle cx="72" cy="184" r="28" fill="none" stroke="currentColor" stroke-width="20"/><circle cx="180" cy="160" r="28" fill="none" stroke="currentColor" stroke-width="20"/>"##,
};
static IC_FIND: Icon = Icon {
    name: "music-find",
    view: 24.0,
    body: r##"<circle cx="11" cy="11" r="6.5" fill="none" stroke="currentColor" stroke-width="2"/><path d="M16 16l4.5 4.5" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"##,
};
static IC_PLAY: Icon = Icon {
    name: "music-play",
    view: 24.0,
    body: r##"<path d="M7.5 4.5v15l12-7.5z" fill="currentColor"/>"##,
};
static IC_PAUSE: Icon = Icon {
    name: "music-pause",
    view: 24.0,
    body: r##"<rect x="5.5" y="4.5" width="4.5" height="15" rx="1.5" fill="currentColor"/><rect x="14" y="4.5" width="4.5" height="15" rx="1.5" fill="currentColor"/>"##,
};
static IC_NEXT: Icon = Icon {
    name: "music-next",
    view: 24.0,
    body: r##"<path d="M5.5 5l9 7-9 7z" fill="currentColor"/><rect x="16" y="5" width="2.8" height="14" rx="1" fill="currentColor"/>"##,
};
static IC_PREV: Icon = Icon {
    name: "music-prev",
    view: 24.0,
    body: r##"<path d="M18.5 5l-9 7 9 7z" fill="currentColor"/><rect x="5.2" y="5" width="2.8" height="14" rx="1" fill="currentColor"/>"##,
};
static IC_DOWN: Icon = Icon {
    name: "music-down",
    view: 24.0,
    body: r##"<path d="M5 9l7 7 7-7" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>"##,
};
static IC_VOL: Icon = Icon {
    name: "music-vol",
    view: 24.0,
    body: r##"<path d="M4 9v6h4l5 4V5L8 9z" fill="currentColor"/><path d="M16 8.5a5 5 0 010 7M18.5 6a8.5 8.5 0 010 12" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"##,
};
static IC_MUTE: Icon = Icon {
    name: "music-mute",
    view: 24.0,
    body: r##"<path d="M4 9v6h4l5 4V5L8 9z" fill="currentColor"/><path d="M16 9l5 6M21 9l-5 6" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>"##,
};
static IC_HEART_OUTLINE: Icon = Icon {
    name: "music-heart-off",
    view: 24.0,
    body: r##"<path d="M12 20.5s-7.5-4.7-7.5-10.3A4.3 4.3 0 0112 7.4a4.3 4.3 0 017.5 2.8c0 5.6-7.5 10.3-7.5 10.3z" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/>"##,
};
static IC_HEART_SOLID: Icon = Icon {
    name: "music-heart-on",
    view: 24.0,
    body: r##"<path d="M12 20.5s-7.5-4.7-7.5-10.3A4.3 4.3 0 0112 7.4a4.3 4.3 0 017.5 2.8c0 5.6-7.5 10.3-7.5 10.3z" fill="currentColor"/>"##,
};
static IC_THUMB_DOWN: Icon = Icon {
    name: "music-thumb-down",
    view: 24.0,
    body: r##"<path d="M17 3H6.5a2 2 0 00-1.9 1.4l-2 7A2 2 0 004.5 14H10l-.8 4.4a1.5 1.5 0 002.6 1.3L17 13V3zm3 0h-2v10h2z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/>"##,
};
static IC_PLUS: Icon = Icon {
    name: "music-plus",
    view: 24.0,
    body: r##"<path d="M12 5v14M5 12h14" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>"##,
};
static IC_MINUS: Icon = Icon {
    name: "music-minus",
    view: 24.0,
    body: r##"<path d="M5 12h14" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>"##,
};
static IC_CLOSE: Icon = Icon {
    name: "music-close",
    view: 24.0,
    body: r##"<path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>"##,
};
static IC_SHUFFLE: Icon = Icon {
    name: "music-shuffle",
    view: 24.0,
    body: r##"<path d="M16 4h4v4M4 18l16-14M16 20h4v-4M4 6l5 5M15 15l5 5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"##,
};
static IC_REPEAT: Icon = Icon {
    name: "music-repeat",
    view: 24.0,
    body: r##"<path d="M17 2l4 4-4 4M3 11V9a4 4 0 014-4h14M7 22l-4-4 4-4M21 13v2a4 4 0 01-4 4H3" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"##,
};
static IC_LYRICS: Icon = Icon {
    name: "music-lyrics",
    view: 24.0,
    body: r##"<path d="M4 6h16M4 11h12M4 16h14M4 20h8" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"##,
};
static IC_MORE: Icon = Icon {
    name: "music-more",
    view: 24.0,
    body: r##"<circle cx="6" cy="12" r="1.8" fill="currentColor"/><circle cx="12" cy="12" r="1.8" fill="currentColor"/><circle cx="18" cy="12" r="1.8" fill="currentColor"/>"##,
};
static IC_UP: Icon = Icon {
    name: "music-up",
    view: 24.0,
    body: r##"<path d="M6 15l6-6 6 6" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>"##,
};

const DIVIDER: u32 = 0x232329;
const SEARCH_BG: u32 = 0x1a1a1f;
const MINI_BG: u32 = 0x232329;
const ACCENTS: [u32; 8] = [0xff5f6d, 0x19c3b2, 0xf6c445, 0x5eb0ff, 0xff5f8f, 0x32d583, 0xb48cff, 0xefa443];

pub fn pad_words(s: &Apportd) -> String {
    let m = &s.music;
    if !m.online { return "Offline".into(); }
    if !m.state.id.is_empty() && !m.state.stopped {
        if !m.state.title.is_empty() { return m.state.title.clone(); }
        return if m.state.playing { "Playing".into() } else { "Paused".into() };
    }
    "Idle".into()
}

fn fmt_time(ms: i64) -> String {
    let secs = (ms.max(0) / 1000) as u64;
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn art_tile(m: &Music, url: &str, size: f32, radius: f32, fetch_sz: u16, seed: &str) -> El {
    let hash = seed.bytes().fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    let bg = Color::srgb(ACCENTS[hash % ACCENTS.len()]).mix(Color::srgb(0x18181f), 0.45);
    let mut tile = el().size(size, size).radius(radius).continuous_corners().clip_rounded(radius).fill(bg);
    if let Some(img) = m.art_image(url, fetch_sz) {
        tile = tile.pixels_fit(img.pixels(), SurfaceFit::Fill);
    } else {
        tile = tile.center().child(icon(&IC_MUSIC, size * 0.42).color(ink().alpha(0.55)));
    }
    tile
}

fn chip_btn(key: impl Into<String>, label: &str, active: bool, on_tap: impl Fn(&mut Apportd, &mut Tx) + 'static) -> El {
    let (bg, fg) = if active { (ink(), black()) } else { (raised(), ink()) };
    surface(press_on::<Apportd>(key.into(), label.to_owned(), on_tap), bg)
        .h(34.0).px(14.0).radius(17.0).continuous_corners()
        .child(text(label.to_owned()).font(TextStyle::new(13.5, 600.0).lh(17.0)).color(fg))
}

pub fn view(s: &Apportd, w: f32, h: f32, kb: f32) -> (&'static str, El) {
    let m = &s.music;
    let body_el = match m.page {
        Page::Browse => browse_view(s, w, h, kb),
        Page::Detail => detail_view(s, w, h),
        Page::Player => player_view(s, w, h),
        Page::Lyrics => lyrics_view(s, w, h),
        Page::AddToPlaylist => add_playlist_view(s, w, h),
        Page::CreatePlaylist => create_playlist_view(s, w, h),
        Page::Options => options_view(s, w, h),
    };
    let wrapped = if let Some((msg, _)) = &m.toast {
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
    let name = match m.page {
        Page::Browse => "music_browse",
        Page::Detail => "music_detail",
        Page::Player => "music_player",
        Page::Lyrics => "music_lyrics",
        Page::AddToPlaylist => "music_add_pl",
        Page::CreatePlaylist => "music_create_pl",
        Page::Options => "music_options",
    };
    (name, wrapped)
}

fn mini_bar(s: &Apportd, w: f32) -> Option<El> {
    let st = &s.music.state;
    if st.id.is_empty() || st.stopped { return None; }
    let sub = if st.loading {
        "Starting on omace..."
    } else if st.playing {
        if st.bitrate >= 240 { "HQ on omace" } else { "Playing on omace" }
    } else {
        "Paused on omace"
    };
    let title_w = (w - 180.0).max(80.0);
    let play_ic = if st.playing { &IC_PAUSE } else { &IC_PLAY };

    Some(
        el().key("music_mini").w(w).h(62.0).radius(20.0).continuous_corners().fill(Color::srgb(MINI_BG))
            .px(10.0).items_center()
            .child(
                row().w(w - 20.0).h(62.0).items_center().justify_between()
                    .child(
                        press_on::<Apportd>("music_open_player", "Open player", |s, tx| s.music.open_player(tx))
                            .w(w - 116.0).h(54.0).radius(14.0)
                            .child(
                                row().w(w - 116.0).items_center().gap(12.0)
                                    .child(art_tile(&s.music, &st.art, 42.0, 11.0, 240, &st.id))
                                    .child(
                                        col().w(title_w).gap(1.0)
                                            .child(text(if st.title.is_empty() { st.id.clone() } else { st.title.clone() })
                                                .font(TextStyle::new(15.0, 600.0).lh(19.0)).color(ink()).truncate())
                                            .child(text(sub).font(TextStyle::new(12.5, 500.0).lh(16.0)).color(dim()).truncate()),
                                    ),
                            ),
                    )
                    .child(
                        row().items_center().gap(4.0)
                            .child(
                                press_on::<Apportd>("mini_toggle", "Play or pause", |s, tx| s.music.toggle_play(tx))
                                    .size(42.0, 42.0).radius(21.0)
                                    .child(icon(play_ic, 23.0).color(ink())),
                            )
                            .child(
                                press_on::<Apportd>("mini_next", "Next track", |s, tx| s.music.next_track(tx))
                                    .size(42.0, 42.0).radius(21.0)
                                    .child(icon(&IC_NEXT, 23.0).color(ink())),
                            ),
                    ),
            ),
    )
}

fn section_head(name: &str) -> El {
    text(name.to_owned()).font(TextStyle::new(17.0, 650.0).lh(22.0)).color(ink()).pl(2.0)
}

fn playlist_card(m: &Music, pl: &PlaylistCard) -> El {
    let (id, t, art) = (pl.id.clone(), pl.title.clone(), pl.art.clone());
    press_on::<Apportd>(format!("pl:{}", pl.id), pl.title.clone(), move |s, tx| {
        s.music.open_browse(id.clone(), t.clone(), art.clone(), tx);
    })
    .w(108.0).radius(14.0)
    .child(
        col().w(108.0).gap(6.0)
            .child(art_tile(m, &pl.art, 108.0, 14.0, 240, &pl.id))
            .child(text(pl.title.clone()).font(TextStyle::new(13.0, 550.0).lh(17.0)).color(ink()).w(108.0).truncate()),
    )
}

fn shelf_card(m: &Music, it: &ShelfItem, key: String) -> El {
    let item = it.clone();
    press_on::<Apportd>(key, it.title.clone(), move |s, tx| {
        if item.kind == "song" {
            s.music.play_track(Track {
                id: item.id.clone(), title: item.title.clone(), artist: item.sub.clone(),
                album: item.album.clone(), dur: item.dur, art: item.art.clone(), liked: item.liked, set_id: String::new(),
            }, tx);
        } else {
            s.music.open_browse(item.id.clone(), item.title.clone(), item.art.clone(), tx);
        }
    })
    .w(108.0).radius(14.0)
    .child(
        col().w(108.0).gap(6.0)
            .child(art_tile(m, &it.art, 108.0, if it.kind == "artist" { 54.0 } else { 14.0 }, 240, &it.id))
            .child(text(it.title.clone()).font(TextStyle::new(13.0, 550.0).lh(17.0)).color(ink()).w(108.0).truncate())
            .children((!it.sub.is_empty()).then(|| text(it.sub.clone()).font(TextStyle::new(11.5, 450.0).lh(15.0)).color(dim()).w(108.0).truncate())),
    )
}

fn item_row(m: &Music, it: &ShelfItem, key: String, w: f32, divided: bool) -> El {
    let item = it.clone();
    let item_q = it.clone();
    let is_song = it.kind == "song";
    let active = is_song && m.state.id == it.id && !m.state.stopped;
    let text_w = (w - if is_song { 122.0 } else { 80.0 }).max(80.0);

    let main_btn = press_on::<Apportd>(key.clone(), it.title.clone(), move |s, tx| {
        if item.kind == "song" {
            s.music.play_track(Track {
                id: item.id.clone(), title: item.title.clone(), artist: item.sub.clone(),
                album: item.album.clone(), dur: item.dur, art: item.art.clone(), liked: item.liked, set_id: String::new(),
            }, tx);
        } else {
            s.music.open_browse(item.id.clone(), item.title.clone(), item.art.clone(), tx);
        }
    })
    .w(w - if is_song { 56.0 } else { 16.0 }).h(58.0).px(10.0)
    .child(
        row().w(w - if is_song { 76.0 } else { 36.0 }).items_center().gap(12.0)
            .child(art_tile(m, &it.art, 44.0, if it.kind == "artist" { 22.0 } else { 9.0 }, 240, &it.id))
            .child(
                col().w(text_w).gap(2.0)
                    .child(text(it.title.clone()).font(TextStyle::new(15.0, 600.0).lh(19.0)).color(if active { red() } else { ink() }).truncate())
                    .child(text(if !it.sub.is_empty() { it.sub.clone() } else { it.kind.clone() })
                        .font(TextStyle::new(13.0, 500.0).lh(17.0)).color(dim()).truncate()),
            ),
    );

    let line = row().w(w).h(60.0).items_center().justify_between()
        .child(main_btn)
        .children(is_song.then(|| {
            press_on::<Apportd>(format!("{key}:q"), "Play next", move |s, tx| {
                s.music.queue_add(true, Track {
                    id: item_q.id.clone(), title: item_q.title.clone(), artist: item_q.sub.clone(),
                    album: item_q.album.clone(), dur: item_q.dur, art: item_q.art.clone(), liked: item_q.liked, set_id: String::new(),
                }, tx);
            })
            .size(44.0, 44.0).radius(12.0).mr(6.0)
            .child(icon(&IC_PLUS, 18.0).color(dim()))
        }));

    if divided {
        col().w(w)
            .child(el().w(w - 24.0).h(1.0).ml(12.0).fill(Color::srgb(DIVIDER)))
            .child(line)
    } else {
        line
    }
}

fn browse_view(s: &Apportd, w: f32, h: f32, kb: f32) -> El {
    let m = &s.music;
    let top = row().w(w).h(52.0).items_center().justify_between()
        .child(
            row().items_center().gap(14.0)
                .child(glyph_on::<Apportd>(0, "music_back", "Back", &icons::LEFT, (52.0, 52.0), |s, tx| {
                    s.route = Route::Home;
                    tx.instant();
                }))
                .child(title("Music")),
        )
        .children((!m.online).then(|| small("Offline", dim())));

    let has_q = !m.search_edit.text.is_empty();
    let search_bar = row().w(w).h(48.0).radius(14.0).continuous_corners().fill(Color::srgb(SEARCH_BG))
        .px(13.0).items_center().gap(10.0)
        .child(icon(&IC_FIND, 19.0).color(dim()))
        .child(
            text_input(&m.search_edit, TextStyle::new(15.5, 500.0))
                .single_line()
                .key("music_search")
                .label("Search songs, artists, albums")
                .placeholder("Search songs, artists, albums", dim())
                .color(ink())
                .w(w - if has_q { 92.0 } else { 54.0 }).h(44.0).py(12.0)
                .on_edit(|s: &mut Apportd| &mut s.music.search_edit)
                .on_submit(|s: &mut Apportd, tx: &mut Tx| s.music.submit_search(tx)),
        )
        .children(has_q.then(|| {
            press_on::<Apportd>("music_clear_search", "Clear search", |s, tx| {
                s.music.search_edit = rune::TextEdit::new("");
                s.music.search_query.clear();
                s.music.search_items.clear();
                s.music.search_suggestions.clear();
                s.music.show_suggestions = false;
                s.music.search_loading = false;
                tx.instant();
            })
            .size(34.0, 34.0).radius(17.0)
            .child(icon(&IC_CLOSE, 16.0).color(dim()))
        }));

    // Top tabs (Home | Explore | Library) when not searching, or Search Scope Pills when searching!
    let tab_bar = if has_q {
        let scopes: [(&'static str, &'static str); 6] = [
            ("all", "All"), ("songs", "Songs"), ("videos", "Videos"),
            ("albums", "Albums"), ("artists", "Artists"), ("playlists", "Playlists"),
        ];
        row().key("music_scopes").w(w).h(38.0).scroll_x().child(
            row().gap(8.0).pr(12.0).children(scopes.iter().map(|&(sc, lbl)| {
                chip_btn(format!("sc:{sc}"), lbl, m.search_scope == sc, move |s, tx| s.music.set_search_scope(sc, tx))
            }))
        )
    } else {
        row().w(w).h(38.0).gap(8.0)
            .child(chip_btn("tab_home", "Home", m.tab == BrowseTab::Home, |s, tx| s.music.select_tab(BrowseTab::Home, tx)))
            .child(chip_btn("tab_explore", "Explore", m.tab == BrowseTab::Explore, |s, tx| s.music.select_tab(BrowseTab::Explore, tx)))
            .child(chip_btn("tab_library", "Library", m.tab == BrowseTab::Library, |s, tx| s.music.select_tab(BrowseTab::Library, tx)))
    };

    let mini = mini_bar(s, w);
    let mini_h = if mini.is_some() { 62.0 + 10.0 } else { 0.0 };
    let scroll_h = (h - 52.0 - 48.0 - 38.0 - 36.0 - mini_h - kb).max(140.0);

    let mut content = col().w(w).gap(16.0).pb(16.0);
    if !m.search_edit.text.trim().is_empty() {
        // Autocomplete suggestions strip
        if m.show_suggestions && !m.search_suggestions.is_empty() {
            let sugs = row().gap(8.0).pr(12.0).children(m.search_suggestions.iter().take(6).enumerate().map(|(i, sg)| {
                let q = sg.clone();
                surface(press_on::<Apportd>(format!("sug:{i}"), q.clone(), move |s, tx| s.music.pick_suggestion(q.clone(), tx)), card())
                    .h(32.0).px(12.0).radius(14.0).continuous_corners()
                    .child(small(sg.clone(), dim()))
            }));
            content = content.child(row().key("music_sugs").w(w).h(34.0).scroll_x().child(sugs));
        }
        if m.search_loading && m.search_items.is_empty() {
            content = content.child(body("Searching...", dim()).pl(4.0));
        } else if m.search_items.is_empty() {
            content = content.child(body("No results", dim()).pl(4.0));
        } else {
            let card_list = col().w(w).radius(20.0).continuous_corners().fill(card())
                .children(m.search_items.iter().enumerate().map(|(i, it)| item_row(m, it, format!("sr:{i}:{}", it.id), w, i > 0)));
            content = content.child(card_list);
        }
    } else {
        match m.tab {
            BrowseTab::Home => {
                // Home mood filter chips
                if !m.home_chips.is_empty() {
                    let chips = row().gap(8.0).pr(16.0)
                        .child(chip_btn("mood_all", "All", m.active_mood.is_empty(), |s, tx| s.music.select_mood(String::new(), String::new(), tx)))
                        .children(m.home_chips.iter().enumerate().map(|(i, c)| {
                            let (lbl, pm) = (c.label.clone(), c.params.clone());
                            chip_btn(format!("mood:{i}"), &c.label, m.active_mood == c.label, move |s, tx| {
                                s.music.select_mood(lbl.clone(), pm.clone(), tx);
                            })
                        }));
                    content = content.child(row().key("music_moods").w(w).h(36.0).scroll_x().child(chips));
                }
                if m.active_mood.is_empty() && !m.playlists.is_empty() {
                    let cards = row().gap(11.0).pr(16.0)
                        .children(m.playlists.iter().map(|pl| playlist_card(m, pl)));
                    content = content.child(
                        col().w(w).gap(10.0)
                            .child(section_head("Your playlists"))
                            .child(row().key("music_pls").w(w).scroll_x().child(cards)),
                    );
                }
                let shelves = if m.active_mood.is_empty() { &m.home_shelves } else { &m.mood_shelves };
                if !m.active_mood.is_empty() && m.mood_loading && shelves.is_empty() {
                    content = content.child(body(format!("Loading {}...", m.active_mood), dim()).pl(4.0));
                }
                for (si, sh) in shelves.iter().enumerate() {
                    if sh.layout == "cards" && si > 0 {
                        let cards = row().gap(11.0).pr(16.0)
                            .children(sh.items.iter().enumerate().map(|(i, it)| shelf_card(m, it, format!("sh:{si}:{i}:{}", it.id))));
                        content = content.child(
                            col().w(w).gap(10.0)
                                .child(section_head(&sh.title))
                                .child(row().key(format!("music_sh_{si}")).w(w).scroll_x().child(cards)),
                        );
                    } else {
                        let card_list = col().w(w).radius(20.0).continuous_corners().fill(card())
                            .children(sh.items.iter().take(12).enumerate().map(|(i, it)| item_row(m, it, format!("shr:{si}:{i}:{}", it.id), w, i > 0)));
                        content = content.child(
                            col().w(w).gap(10.0)
                                .child(section_head(&sh.title))
                                .child(card_list),
                        );
                    }
                }
                if m.playlists.is_empty() && m.home_shelves.is_empty() {
                    content = content.child(body(if m.online { "Loading your YouTube Music..." } else { "Connecting to omace..." }, dim()).pl(4.0));
                }
            }
            BrowseTab::Explore => {
                if !m.explore_navs.is_empty() {
                    let navs = row().gap(8.0).pr(16.0).children(m.explore_navs.iter().take(10).enumerate().map(|(i, n)| {
                        let (id, pm, lbl) = (n.id.clone(), n.params.clone(), n.label.clone());
                        chip_btn(format!("exn:{i}"), &n.label, false, move |s, tx| {
                            s.music.open_browse_params(id.clone(), pm.clone(), lbl.clone(), String::new(), tx);
                        })
                    }));
                    content = content.child(row().key("music_ex_navs").w(w).h(36.0).scroll_x().child(navs));
                }
                if m.explore_loading && m.explore_shelves.is_empty() {
                    content = content.child(body("Loading Explore...", dim()).pl(4.0));
                }
                for (si, sh) in m.explore_shelves.iter().enumerate() {
                    if sh.layout == "cards" {
                        let cards = row().gap(11.0).pr(16.0)
                            .children(sh.items.iter().enumerate().map(|(i, it)| shelf_card(m, it, format!("ex:{si}:{i}:{}", it.id))));
                        content = content.child(
                            col().w(w).gap(10.0)
                                .child(section_head(&sh.title))
                                .child(row().key(format!("music_ex_{si}")).w(w).scroll_x().child(cards)),
                        );
                    } else {
                        let card_list = col().w(w).radius(20.0).continuous_corners().fill(card())
                            .children(sh.items.iter().take(12).enumerate().map(|(i, it)| item_row(m, it, format!("exr:{si}:{i}:{}", it.id), w, i > 0)));
                        content = content.child(
                            col().w(w).gap(10.0)
                                .child(section_head(&sh.title))
                                .child(card_list),
                        );
                    }
                }
            }
            BrowseTab::Library => {
                let ltabs = [LibTab::Playlists, LibTab::Songs, LibTab::Albums, LibTab::Artists, LibTab::History];
                let sub_bar = row().gap(8.0).pr(12.0).children(ltabs.iter().map(|&lt| {
                    chip_btn(format!("lt:{}", lt.wire()), lt.label(), m.lib_tab == lt, move |s, tx| s.music.select_lib_tab(lt, tx))
                }));
                content = content.child(row().key("music_ltabs").w(w).h(36.0).scroll_x().child(sub_bar));

                if m.lib_tab == LibTab::Playlists {
                    content = content.child(
                        row().w(w).justify_between().items_center()
                            .child(section_head("Playlists"))
                            .child(chip_btn("new_pl_btn", "+ New playlist", false, |s, tx| {
                                s.music.new_pl_edit = rune::TextEdit::new("");
                                s.music.page = Page::CreatePlaylist;
                                tx.instant();
                            })),
                    );
                    let list = col().w(w).radius(20.0).continuous_corners().fill(card())
                        .children(m.playlists.iter().enumerate().map(|(i, pl)| {
                            let (id, title_s, art) = (pl.id.clone(), pl.title.clone(), pl.art.clone());
                            let row_el = press_on::<Apportd>(format!("lpl:{i}:{}", pl.id), pl.title.clone(), move |s, tx| {
                                s.music.open_browse(id.clone(), title_s.clone(), art.clone(), tx);
                            })
                            .w(w).h(62.0).px(12.0)
                            .child(
                                row().w(w - 24.0).items_center().gap(12.0)
                                    .child(art_tile(m, &pl.art, 44.0, 9.0, 240, &pl.id))
                                    .child(
                                        col().w(w - 86.0).gap(2.0)
                                            .child(text(pl.title.clone()).font(TextStyle::new(15.0, 600.0).lh(19.0)).color(ink()).truncate())
                                            .child(text(pl.sub.clone()).font(TextStyle::new(13.0, 500.0).lh(17.0)).color(dim()).truncate()),
                                    ),
                            );
                            if i > 0 {
                                col().w(w).child(el().w(w - 24.0).h(1.0).ml(12.0).fill(Color::srgb(DIVIDER))).child(row_el)
                            } else {
                                row_el
                            }
                        }));
                    content = content.child(list);
                } else if m.lib_loading && m.lib_items.is_empty() {
                    content = content.child(body("Loading...", dim()).pl(4.0));
                } else if m.lib_items.is_empty() {
                    content = content.child(body("Nothing here yet.", dim()).pl(4.0));
                } else {
                    let list = col().w(w).radius(20.0).continuous_corners().fill(card())
                        .children(m.lib_items.iter().enumerate().map(|(i, it)| item_row(m, it, format!("lib:{i}:{}", it.id), w, i > 0)));
                    content = content.child(list);
                }
            }
        }
    }

    col().w(w).h(h).gap(10.0)
        .child(top)
        .child(search_bar)
        .child(tab_bar)
        .child(
            col().key("music_browse_scroll").w(w).h(scroll_h)
                .scroll(ScrollSpec::default())
                .keyboard_dismiss_mode(KeyboardDismissMode::OnDrag)
                .child(content),
        )
        .children(mini)
}

fn detail_view(s: &Apportd, w: f32, h: f32) -> El {
    let m = &s.music;
    let det = m.detail.as_ref();
    let title_str = det.map_or_else(|| "Playlist".to_owned(), |d| d.title.clone());
    let top = row().w(w).h(52.0).items_center().gap(14.0)
        .child(glyph_on::<Apportd>(0, "music_det_back", "Back", &icons::LEFT, (52.0, 52.0), |s, tx| {
            s.music.page = Page::Browse;
            tx.instant();
        }))
        .child(text(title_str).font(TextStyle::new(22.0, 700.0).lh(28.0)).color(ink()).w(w - 70.0).truncate());

    let mini = mini_bar(s, w);
    let mini_h = if mini.is_some() { 62.0 + 10.0 } else { 0.0 };
    let scroll_h = (h - 52.0 - 12.0 - mini_h).max(200.0);

    let mut content = col().w(w).gap(16.0).pb(20.0);
    if let Some(d) = det {
        let half = (w - GAP) / 2.0;
        let tracks_play = d.tracks.clone();
        let tracks_shuf = d.tracks.clone();
        let is_artist = !d.channel_id.is_empty();
        let is_user_pl = d.id.starts_with("VLPL") && d.id != "VLLM";
        let del_id = d.id.clone();
        let radio_pl = d.radio_pl.clone();

        content = content
            .child(
                row().w(w).items_center().gap(16.0)
                    .child(art_tile(m, &d.art, 84.0, if is_artist { 42.0 } else { 16.0 }, 240, &d.id))
                    .child(
                        col().w(w - 104.0).gap(4.0)
                            .child(heading(d.title.clone()).w(w - 104.0).truncate())
                            .children((!d.sub.is_empty()).then(|| small(d.sub.clone(), dim()).w(w - 104.0).truncate()))
                            .child(small(format!("{} songs", d.tracks.len()), dim())),
                    ),
            )
            .child(
                row().w(w).h(48.0).gap(GAP)
                    .child(plain_on::<Apportd>("det_play", "Play", (half, 48.0), true, move |s, tx| {
                        s.music.play_list(&tracks_play, 0, false, tx);
                        s.music.open_player(tx);
                    }))
                    .child(plain_on::<Apportd>("det_shuf", "Shuffle", (half, 48.0), false, move |s, tx| {
                        s.music.play_list(&tracks_shuf, 0, true, tx);
                        s.music.open_player(tx);
                    })),
            );

        // Secondary actions row (Subscribe / Radio / Delete playlist)
        if is_artist || !radio_pl.is_empty() || is_user_pl {
            let mut actions = row().w(w).gap(8.0);
            if is_artist {
                let lbl = if d.subscribed { "Subscribed" } else { "Subscribe" };
                actions = actions.child(chip_btn("det_sub", lbl, d.subscribed, |s, tx| s.music.toggle_subscribe(tx)));
            }
            if !radio_pl.is_empty() {
                let rp = radio_pl.clone();
                actions = actions.child(chip_btn("det_radio", "Start radio", false, move |s, tx| {
                    s.music.send(format!("RADIO_PL {rp}"));
                    s.music.toast = Some(("Starting radio...".into(), std::time::Instant::now()));
                    tx.instant();
                }));
            }
            if is_user_pl {
                actions = actions.child(chip_btn("det_del_pl", "Delete playlist", false, move |s, tx| {
                    s.music.send(format!("PL_DELETE {del_id}"));
                    s.music.page = Page::Browse;
                    s.music.toast = Some(("Deleted playlist".into(), std::time::Instant::now()));
                    tx.instant();
                }));
            }
            content = content.child(actions);
        }

        if m.detail_loading && d.tracks.is_empty() {
            content = content.child(body("Loading tracks...", dim()).pl(4.0));
        } else if !d.tracks.is_empty() {
            let all_tracks = d.tracks.clone();
            let list = col().w(w).radius(20.0).continuous_corners().fill(card())
                .children(d.tracks.iter().enumerate().map(|(i, t)| {
                    let tracks_here = all_tracks.clone();
                    let t_add = t.clone();
                    let active = m.state.id == t.id && !m.state.stopped;
                    let text_w = (w - 122.0).max(80.0);
                    let row_el = row().w(w).h(60.0).items_center().justify_between()
                        .child(
                            press_on::<Apportd>(format!("dt:{i}:{}", t.id), t.title.clone(), move |s, tx| {
                                s.music.play_list(&tracks_here, i, false, tx);
                            })
                            .w(w - 56.0).h(58.0).px(10.0)
                            .child(
                                row().w(w - 76.0).items_center().gap(12.0)
                                    .child(art_tile(m, &t.art, 44.0, 9.0, 240, &t.id))
                                    .child(
                                        col().w(text_w).gap(2.0)
                                            .child(text(t.title.clone()).font(TextStyle::new(15.0, 600.0).lh(19.0)).color(if active { red() } else { ink() }).truncate())
                                            .child(text(t.artist.clone()).font(TextStyle::new(13.0, 500.0).lh(17.0)).color(dim()).truncate()),
                                    ),
                            ),
                        )
                        .child(
                            press_on::<Apportd>(format!("dtq:{i}:{}", t.id), "Play next", move |s, tx| {
                                s.music.queue_add(true, t_add.clone(), tx);
                            })
                            .size(44.0, 44.0).radius(12.0).mr(6.0)
                            .child(icon(&IC_PLUS, 18.0).color(dim())),
                        );
                    if i > 0 {
                        col().w(w).child(el().w(w - 24.0).h(1.0).ml(12.0).fill(Color::srgb(DIVIDER))).child(row_el)
                    } else {
                        row_el
                    }
                }));
            content = content.child(list);
        }

        // Artist carousels (Albums, Singles, Fans might also like)
        for (si, sh) in d.sections.iter().enumerate() {
            let cards = row().gap(11.0).pr(16.0)
                .children(sh.items.iter().enumerate().map(|(i, it)| shelf_card(m, it, format!("ds:{si}:{i}:{}", it.id))));
            content = content.child(
                col().w(w).gap(10.0)
                    .child(section_head(&sh.title))
                    .child(row().key(format!("det_sh_{si}")).w(w).scroll_x().child(cards)),
            );
        }
    }

    col().w(w).h(h).gap(12.0)
        .child(top)
        .child(col().key("music_det_scroll").w(w).h(scroll_h).scroll(ScrollSpec::default()).child(content))
        .children(mini)
}

fn player_view(s: &Apportd, w: f32, h: f32) -> El {
    let m = &s.music;
    let st = &m.state;
    let sub_hdr = if st.bitrate >= 240 {
        format!("{}k Opus · omace", st.bitrate)
    } else if st.bitrate > 0 {
        format!("{}k · omace", st.bitrate)
    } else {
        "Playing on omace".into()
    };
    let top = row().w(w).h(48.0).items_center().justify_between()
        .child(glyph_on::<Apportd>(0, "pl_collapse", "Close player", &IC_DOWN, (48.0, 48.0), |s, tx| {
            s.music.page = s.music.prev_page;
            tx.instant();
        }))
        .child(text(sub_hdr).font(TextStyle::new(13.0, 550.0).lh(18.0)).color(dim()))
        .child(
            row().items_center().gap(2.0)
                .child(glyph_on::<Apportd>(0, "pl_lyrics", "Lyrics", &IC_LYRICS, (44.0, 44.0), |s, tx| {
                    s.music.open_lyrics(tx);
                }))
                .child(glyph_on::<Apportd>(0, "pl_opts", "Options", &IC_MORE, (44.0, 44.0), |s, tx| {
                    s.music.page = Page::Options;
                    tx.instant();
                })),
        );

    let art_sz = (w * 0.54).min(210.0).max(164.0);
    let big_art = row().w(w).justify_center().py(2.0)
        .child(art_tile(m, &st.art, art_sz, 22.0, 544, &st.id));

    let cur_track = Track {
        id: st.id.clone(), title: st.title.clone(), artist: st.artist.clone(), album: st.album.clone(),
        dur: (st.dur_ms.max(0) / 1000) as u64, art: st.art.clone(), liked: st.liked, set_id: String::new(),
    };
    let info_row = row().w(w).items_center().justify_between()
        .child(
            col().w(w - 134.0).gap(3.0)
                .child(text(if st.title.is_empty() { "Nothing playing".into() } else { st.title.clone() })
                    .font(TextStyle::new(20.0, 700.0).lh(25.0)).color(ink()).truncate())
                .child(text(if st.loading { "Loading...".into() } else if !st.err.is_empty() { st.err.clone() } else { st.artist.clone() })
                    .font(TextStyle::new(14.0, 500.0).lh(18.0)).color(if !st.err.is_empty() { red() } else { dim() }).truncate()),
        )
        .child(
            row().items_center().gap(2.0)
                .child(
                    press_on::<Apportd>("pl_dislike", "Dislike", |s, tx| s.music.toggle_dislike(tx))
                        .size(42.0, 42.0).radius(21.0)
                        .child(icon(&IC_THUMB_DOWN, 20.0).color(if st.disliked { ink() } else { dim() })),
                )
                .child(
                    press_on::<Apportd>("pl_like", "Like", |s, tx| s.music.toggle_like(tx))
                        .size(42.0, 42.0).radius(21.0)
                        .child(icon(if st.liked { &IC_HEART_SOLID } else { &IC_HEART_OUTLINE }, 21.0).color(if st.liked { red() } else { dim() })),
                )
                .child(
                    press_on::<Apportd>("pl_add", "Add to playlist", move |s, tx| {
                        if !cur_track.id.is_empty() { s.music.open_add_playlist(cur_track.clone(), tx); }
                    })
                    .size(42.0, 42.0).radius(21.0)
                    .child(icon(&IC_PLUS, 21.0).color(dim())),
                ),
        );

    // Seek bar (FIXED: full hit-testable fill + relative d.dx drag matching system.rs!)
    let dur = st.dur_ms.max(1) as f32;
    let live_frac = (st.live_pos_ms() as f32 / dur).clamp(0.0, 1.0);
    let frac = m.seek_drag.map_or(live_frac, |(_, cur)| cur);
    let shown_pos = (frac * st.dur_ms.max(0) as f32) as i64;
    let seek_w = w;
    let seek_fill = (seek_w * frac).round().max(4.0);
    let seek_bar = el().key("music_seek").role("slider").size(seek_w, 28.0).radius(14.0).continuous_corners().clip_rounded(14.0)
        .fill(raised())
        .child(el().key("music_seek_fill").size(seek_fill, 28.0).absolute(0.0, 0.0).fill(ink().alpha(0.88)))
        .child(
            row().size(seek_w, 28.0).px(12.0).items_center().justify_between().absolute(0.0, 0.0)
                .child(text(fmt_time(shown_pos)).font(TextStyle::new(11.5, 650.0).lh(14.0)).color(if frac > 0.14 { black() } else { ink() }))
                .child(text(fmt_time(st.dur_ms)).font(TextStyle::new(11.5, 650.0).lh(14.0)).color(if frac > 0.86 { black() } else { dim() })),
        )
        .on_drag(move |s: &mut Apportd, d: &mut Drag, tx: &mut Tx| {
            match d.phase {
                Phase::Down => {
                    let dur_f = s.music.state.dur_ms.max(1) as f32;
                    let cur = (s.music.state.live_pos_ms() as f32 / dur_f).clamp(0.0, 1.0);
                    s.music.seek_drag = Some((cur, cur));
                    tx.instant();
                }
                Phase::Move => {
                    if let Some((start, _)) = s.music.seek_drag {
                        let next = (start + d.dx / d.w.max(1.0)).clamp(0.0, 1.0);
                        s.music.seek_drag = Some((start, next));
                        tx.instant();
                    }
                }
                Phase::Up => {
                    let final_p = s.music.seek_drag.take().map(|(_, c)| c);
                    if !d.cancelled && let Some(p) = final_p && s.music.state.dur_ms > 0 {
                        let ms = (p * s.music.state.dur_ms as f32) as i64;
                        s.music.state.pos_ms = ms;
                        s.music.state.got_at = Some(std::time::Instant::now());
                        s.music.send(format!("SEEK {ms}"));
                    }
                    tx.instant();
                }
            }
        }).touch_drags_at_once();

    // Transport controls
    let play_ic = if st.playing { &IC_PAUSE } else { &IC_PLAY };
    let rep_color = if st.repeat == "off" || st.repeat.is_empty() { dim() } else { ink() };
    let controls = row().w(w).h(64.0).items_center().justify_between().px(8.0)
        .child(
            press_on::<Apportd>("pl_shuf", "Shuffle", |s, tx| { s.music.state.shuffle = !s.music.state.shuffle; s.music.send("SHUFFLE".into()); tx.instant(); })
                .size(44.0, 44.0).radius(22.0)
                .child(icon(&IC_SHUFFLE, 20.0).color(if st.shuffle { ink() } else { dim() })),
        )
        .child(
            press_on::<Apportd>("pl_prev", "Previous", |s, tx| s.music.prev_track(tx))
                .size(52.0, 52.0).radius(26.0)
                .child(icon(&IC_PREV, 32.0).color(ink())),
        )
        .child(
            surface(press_on::<Apportd>("pl_toggle", "Play or pause", |s, tx| s.music.toggle_play(tx)), ink())
                .size(62.0, 62.0).radius(31.0)
                .child(icon(play_ic, 28.0).color(black())),
        )
        .child(
            press_on::<Apportd>("pl_next", "Next", |s, tx| s.music.next_track(tx))
                .size(52.0, 52.0).radius(26.0)
                .child(icon(&IC_NEXT, 32.0).color(ink())),
        )
        .child(
            press_on::<Apportd>("pl_rep", "Repeat", |s, tx| { s.music.send("REPEAT".into()); tx.instant(); })
                .size(44.0, 44.0).radius(22.0)
                .child(icon(&IC_REPEAT, 20.0).color(rep_color)),
        );

    // Tactile Volume bar (FIXED: exact system.rs slider pattern + tap-to-mute + −/+ step buttons!)
    let shown_vol = m.vol_drag.map_or(st.vol as f32, |(_, c)| c).clamp(0.0, 90.0);
    let vol_pct = (shown_vol / 90.0).clamp(0.0, 1.0);
    let vol_words = if st.muted || shown_vol <= 0.5 { "Muted".into() } else { format!("{}%", shown_vol.round() as i64) };
    let bar_w = (w - 132.0).max(120.0);
    let bar_h = 46.0;
    let vol_fill = (bar_w * vol_pct).round();
    let vol_line = |c: Color| row().size(bar_w, bar_h).px(14.0).items_center().justify_between()
        .child(static_label("omace", c)).child(static_label(vol_words.clone(), c)).absolute(0.0, 0.0);

    let vol_slider = el().key("music_vol").role("slider").label(format!("Volume {vol_words}"))
        .size(bar_w, bar_h).radius(18.0).continuous_corners().clip_rounded(18.0)
        .fill(raised()).press_scale(0.985)
        .child(vol_line(ink()))
        .child(
            el().key("music_vol_fill").size(vol_fill, bar_h).absolute(0.0, 0.0).clip_rounded(0.0).fill(ink())
                .motion(Spring::new(0.08, 0.0)).child(vol_line(black())),
        )
        .on_drag(move |s: &mut Apportd, d: &mut Drag, tx: &mut Tx| {
            match d.phase {
                Phase::Down => {
                    let start = s.music.state.vol as f32;
                    s.music.vol_drag = Some((start, start));
                    tx.instant();
                }
                Phase::Move => {
                    if let Some((from, _)) = s.music.vol_drag && d.dx.abs() > 2.0 {
                        let to = (from + d.dx / d.w.max(1.0) * 90.0).round().clamp(0.0, 90.0);
                        if to == 0.0 || to == 90.0 { tx.haptic(Haptic::Impact(ImpactStrength::Light)); }
                        s.music.vol_drag = Some((from, to));
                        s.music.set_volume_val(to as i64, false, tx);
                    }
                }
                Phase::Up => {
                    let final_v = s.music.vol_drag.take().map(|(_, c)| c);
                    if !d.cancelled && let Some(v) = final_v {
                        s.music.set_volume_val(v as i64, true, tx);
                    }
                    tx.instant();
                }
            }
        }).touch_drags_at_once();

    let vol_row = row().w(w).h(bar_h).items_center().gap(6.0)
        .child(
            surface(press_on::<Apportd>("vol_mute", "Mute", |s, tx| s.music.toggle_mute(tx)), if st.muted { ink() } else { raised() })
                .size(40.0, bar_h).radius(16.0).continuous_corners()
                .child(icon(if st.muted { &IC_MUTE } else { &IC_VOL }, 19.0).color(if st.muted { black() } else { ink() })),
        )
        .child(
            surface(press_on::<Apportd>("vol_dn", "Volume down", |s, tx| s.music.step_volume(-5, tx)), raised())
                .size(38.0, bar_h).radius(16.0).continuous_corners()
                .child(icon(&IC_MINUS, 17.0).color(ink())),
        )
        .child(vol_slider)
        .child(
            surface(press_on::<Apportd>("vol_up", "Volume up", |s, tx| s.music.step_volume(5, tx)), raised())
                .size(38.0, bar_h).radius(16.0).continuous_corners()
                .child(icon(&IC_PLUS, 17.0).color(ink())),
        );

    // Radio filter chips (Familiar / Discover / Popular / Deep cuts)
    let radio_chips_row = (!m.radio_chips.is_empty()).then(|| {
        let chips = row().gap(8.0).pr(12.0).children(m.radio_chips.iter().enumerate().map(|(i, c)| {
            let (lbl, pid, pm) = (c.label.clone(), c.id.clone(), c.params.clone());
            chip_btn(format!("rc:{i}"), &c.label, m.active_radio_chip == c.label, move |s, tx| {
                s.music.active_radio_chip = lbl.clone();
                s.music.send(format!("RADIO_CHIP {pid} {pm}"));
                tx.instant();
            })
        }));
        row().key("music_rchips").w(w).h(36.0).scroll_x().child(chips)
    });

    // Up next (editable queue)
    let start_i = if st.idx >= 0 { (st.idx as usize) + 1 } else { 0 };
    let up_next: Vec<(usize, &Track)> = m.queue.iter().enumerate().skip(start_i).take(25).collect();
    let radio_vid = st.id.clone();
    let queue_head = row().w(w).items_center().justify_between()
        .child(section_head("Up next"))
        .child(
            row().gap(10.0)
                .children((!radio_vid.is_empty()).then(|| {
                    press_on::<Apportd>("q_radio", "Radio", move |s, tx| {
                        s.music.send(format!("RADIO {radio_vid}"));
                        s.music.toast = Some(("Adding similar songs...".into(), std::time::Instant::now()));
                        tx.instant();
                    }).px(10.0).py(5.0).radius(10.0).fill(raised()).child(small("Radio", ink()))
                }))
                .children((!up_next.is_empty()).then(|| {
                    press_on::<Apportd>("q_clear", "Clear", |s, tx| {
                        s.music.send("Q_CLEAR".into());
                        tx.instant();
                    }).px(10.0).py(5.0).radius(10.0).fill(raised()).child(small("Clear", dim()))
                })),
        );

    let queue_box = if up_next.is_empty() {
        col().w(w).radius(20.0).continuous_corners().fill(card()).px(16.0).py(16.0)
            .child(small("Queue is empty — tap Radio for more songs", dim()))
    } else {
        col().w(w).radius(20.0).continuous_corners().fill(card())
            .children(up_next.iter().enumerate().map(|(pos, &(qi, t))| {
                let text_w = (w - 154.0).max(70.0);
                let row_el = row().w(w).h(58.0).items_center().justify_between()
                    .child(
                        press_on::<Apportd>(format!("qp:{qi}:{}", t.id), t.title.clone(), move |s, tx| {
                            s.music.play_queue_at(qi, tx);
                        })
                        .w(w - 86.0).h(56.0).px(10.0)
                        .child(
                            row().w(w - 106.0).items_center().gap(11.0)
                                .child(art_tile(m, &t.art, 42.0, 9.0, 240, &t.id))
                                .child(
                                    col().w(text_w).gap(1.0)
                                        .child(text(t.title.clone()).font(TextStyle::new(14.5, 600.0).lh(18.0)).color(ink()).truncate())
                                        .child(text(t.artist.clone()).font(TextStyle::new(12.5, 500.0).lh(16.0)).color(dim()).truncate()),
                                ),
                        ),
                    )
                    .child(
                        row().items_center().gap(2.0).pr(6.0)
                            .children((pos > 0).then(|| {
                                press_on::<Apportd>(format!("qup:{qi}"), "Move up", move |s, tx| {
                                    s.music.send(format!("Q_MOVE {qi} {}", qi - 1));
                                    tx.instant();
                                }).size(36.0, 36.0).radius(10.0).child(icon(&IC_UP, 16.0).color(dim()))
                            }))
                            .child(
                                press_on::<Apportd>(format!("qdel:{qi}"), "Remove", move |s, tx| {
                                    s.music.send(format!("Q_DEL {qi}"));
                                    tx.instant();
                                }).size(36.0, 36.0).radius(10.0).child(icon(&IC_CLOSE, 15.0).color(dim())),
                            ),
                    );
                if pos > 0 {
                    col().w(w).child(el().w(w - 24.0).h(1.0).ml(12.0).fill(Color::srgb(DIVIDER))).child(row_el)
                } else {
                    row_el
                }
            }))
    };

    let content = col().w(w).gap(12.0).pb(24.0)
        .child(big_art)
        .child(info_row)
        .child(seek_bar)
        .child(controls)
        .child(vol_row)
        .children(radio_chips_row)
        .child(col().w(w).gap(10.0).pt(4.0).child(queue_head).child(queue_box));

    col().w(w).h(h).gap(6.0)
        .child(top)
        .child(col().key("music_player_scroll").w(w).h((h - 54.0).max(240.0)).scroll(ScrollSpec::default()).child(content))
}

fn lyrics_view(s: &Apportd, w: f32, h: f32) -> El {
    let m = &s.music;
    let top = row().w(w).h(52.0).items_center().gap(14.0)
        .child(glyph_on::<Apportd>(0, "ly_back", "Back", &icons::LEFT, (52.0, 52.0), |s, tx| {
            s.music.page = Page::Player;
            tx.instant();
        }))
        .child(text(if m.state.title.is_empty() { "Lyrics".into() } else { m.state.title.clone() })
            .font(TextStyle::new(20.0, 700.0).lh(26.0)).color(ink()).w(w - 70.0).truncate());

    let pos = m.state.live_pos_ms();
    let active_idx = if m.lyrics_synced {
        m.lyrics.iter().rposition(|l| l.at <= pos + 200)
    } else {
        None
    };

    let body_box = if m.lyrics_loading {
        col().w(w).px(16.0).py(16.0).child(body("Loading lyrics...", dim()))
    } else if m.lyrics.is_empty() {
        col().w(w).px(16.0).py(16.0).child(body("No lyrics available for this track.", dim()))
    } else {
        col().w(w).gap(14.0).px(8.0).py(12.0)
            .children(m.lyrics.iter().enumerate().map(|(i, l)| {
                let lit = !m.lyrics_synced || active_idx == Some(i);
                let at = l.at;
                let line_el = text(l.text.clone())
                    .font(TextStyle::new(if lit { 21.0 } else { 18.0 }, if lit { 700.0 } else { 500.0 }).lh(28.0))
                    .color(if lit { ink() } else { dim().alpha(0.65) })
                    .w(w - 16.0).wrap();
                if m.lyrics_synced && at > 0 {
                    press_on::<Apportd>(format!("ly:{i}"), "Seek to line", move |s, tx| {
                        s.music.state.pos_ms = at;
                        s.music.state.got_at = Some(std::time::Instant::now());
                        s.music.send(format!("SEEK {at}"));
                        tx.instant();
                    }).w(w - 16.0).child(line_el)
                } else {
                    line_el
                }
            }))
    };

    col().w(w).h(h).gap(10.0)
        .child(top)
        .child(col().key("music_ly_scroll").w(w).h((h - 62.0).max(200.0)).scroll(ScrollSpec::default()).child(body_box))
}

fn add_playlist_view(s: &Apportd, w: f32, h: f32) -> El {
    let m = &s.music;
    let top = row().w(w).h(52.0).items_center().gap(14.0)
        .child(glyph_on::<Apportd>(0, "addpl_back", "Cancel", &icons::LEFT, (52.0, 52.0), |s, tx| {
            s.music.page = s.music.prev_page;
            tx.instant();
        }))
        .child(title("Add to playlist"));

    let editable: Vec<&PlaylistCard> = m.playlists.iter().filter(|p| p.id != "VLLM" && p.id != "LM").collect();
    let list = col().w(w).radius(20.0).continuous_corners().fill(card())
        .children(editable.iter().enumerate().map(|(i, pl)| {
            let pid = pl.id.clone();
            let pname = pl.title.clone();
            let row_el = press_on::<Apportd>(format!("addpl:{i}:{}", pl.id), pl.title.clone(), move |s, tx| {
                s.music.commit_add_playlist(&pid, &pname, tx);
            })
            .w(w).h(62.0).px(12.0)
            .child(
                row().w(w - 24.0).items_center().gap(12.0)
                    .child(art_tile(m, &pl.art, 44.0, 9.0, 240, &pl.id))
                    .child(
                        col().w(w - 86.0).gap(2.0)
                            .child(text(pl.title.clone()).font(TextStyle::new(15.5, 600.0).lh(20.0)).color(ink()).truncate())
                            .child(text(pl.sub.clone()).font(TextStyle::new(13.0, 500.0).lh(17.0)).color(dim()).truncate()),
                    ),
            );
            if i > 0 {
                col().w(w).child(el().w(w - 24.0).h(1.0).ml(12.0).fill(Color::srgb(DIVIDER))).child(row_el)
            } else {
                row_el
            }
        }));

    col().w(w).h(h).gap(14.0)
        .child(top)
        .child(col().key("music_addpl_scroll").w(w).h((h - 66.0).max(200.0)).scroll(ScrollSpec::default()).child(list))
}

fn create_playlist_view(s: &Apportd, w: f32, h: f32) -> El {
    let m = &s.music;
    let top = row().w(w).h(52.0).items_center().gap(14.0)
        .child(glyph_on::<Apportd>(0, "crpl_back", "Cancel", &icons::LEFT, (52.0, 52.0), |s, tx| {
            s.music.page = Page::Browse;
            tx.instant();
        }))
        .child(title("New playlist"));

    let input = row().w(w).h(52.0).radius(16.0).continuous_corners().fill(Color::srgb(SEARCH_BG))
        .px(16.0).items_center()
        .child(
            text_input(&m.new_pl_edit, TextStyle::new(16.0, 500.0))
                .single_line()
                .key("new_pl_input")
                .label("Playlist name")
                .placeholder("Playlist name", dim())
                .color(ink())
                .w(w - 32.0).h(46.0).py(12.0)
                .on_edit(|s: &mut Apportd| &mut s.music.new_pl_edit)
                .on_submit(|s: &mut Apportd, tx: &mut Tx| s.music.submit_create_playlist(tx)),
        );

    col().w(w).h(h).gap(16.0)
        .child(top)
        .child(input)
        .child(plain_on::<Apportd>("crpl_go", "Create playlist", (w, 52.0), true, |s, tx| s.music.submit_create_playlist(tx)))
}

fn options_view(s: &Apportd, w: f32, h: f32) -> El {
    let st = &s.music.state;
    let top = row().w(w).h(52.0).items_center().gap(14.0)
        .child(glyph_on::<Apportd>(0, "opt_back", "Back", &icons::LEFT, (52.0, 52.0), |s, tx| {
            s.music.page = Page::Player;
            tx.instant();
        }))
        .child(title("Audio & Options"));

    let q_btns = row().w(w).gap(8.0)
        .child(chip_btn("q_high", "High (295k)", st.quality == "high", |s, tx| {
            s.music.state.quality = "high".into();
            s.music.send("QUALITY high".into());
            tx.instant();
        }))
        .child(chip_btn("q_norm", "Normal (160k)", st.quality == "normal", |s, tx| {
            s.music.state.quality = "normal".into();
            s.music.send("QUALITY normal".into());
            tx.instant();
        }))
        .child(chip_btn("q_low", "Low (64k)", st.quality == "low", |s, tx| {
            s.music.state.quality = "low".into();
            s.music.send("QUALITY low".into());
            tx.instant();
        }));

    let norm_row = row().w(w).h(58.0).radius(18.0).continuous_corners().fill(card()).px(16.0).items_center().justify_between()
        .child(
            col().gap(2.0)
                .child(body("Loudness normalization", ink()))
                .child(small("Keep song volume consistent", dim())),
        )
        .child(chip_btn("opt_norm", if st.norm { "On" } else { "Off" }, st.norm, |s, tx| {
            s.music.state.norm = !s.music.state.norm;
            let v = if s.music.state.norm { "on" } else { "off" };
            s.music.send(format!("NORM {v}"));
            tx.instant();
        }));

    col().w(w).h(h).gap(16.0)
        .child(top)
        .child(col().w(w).gap(10.0).child(section_head("Audio quality")).child(q_btns))
        .child(norm_row)
        .child(plain_on::<Apportd>("opt_lyrics", "Open lyrics", (w, 50.0), false, |s, tx| s.music.open_lyrics(tx)))
}
