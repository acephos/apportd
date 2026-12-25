//! Full YouTube Music mini-app for apportd.
//! Plays out of omace's speaker via `apportd-music` (port 7670 over Tailscale).

mod net;
mod view;

use net::News;
use rune::{Image, ImageCache, TextEdit, Tx, WakeKey, Waker};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

pub use view::{IC_MUSIC, pad_words, view};

const TICK: WakeKey = WakeKey::new(0x6d75_7369);
const SEARCH_DEBOUNCE: WakeKey = WakeKey::new(0x6d73_7263);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub dur: u64,
    pub art: String,
    pub liked: bool,
    pub set_id: String,
}

#[derive(Clone, Debug, Default)]
pub struct PlaylistCard {
    pub id: String,
    pub title: String,
    pub sub: String,
    pub art: String,
}

#[derive(Clone, Debug, Default)]
pub struct ShelfItem {
    pub kind: String,
    pub id: String,
    pub title: String,
    pub sub: String,
    pub album: String,
    pub dur: u64,
    pub art: String,
    pub liked: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Shelf {
    pub title: String,
    pub layout: String,
    pub items: Vec<ShelfItem>,
}

#[derive(Clone, Debug, Default)]
pub struct Chip {
    pub label: String,
    pub id: String,
    pub params: String,
}

#[derive(Clone, Debug, Default)]
pub struct BrowseDetail {
    pub id: String,
    pub title: String,
    pub sub: String,
    pub art: String,
    pub tracks: Vec<Track>,
    pub sections: Vec<Shelf>,
    pub channel_id: String,
    pub subscribed: bool,
    pub radio_pl: String,
}

#[derive(Clone, Debug, Default)]
pub struct LyricLine {
    pub at: i64,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Page {
    #[default]
    Browse,
    Detail,
    Player,
    Lyrics,
    AddToPlaylist,
    CreatePlaylist,
    Options,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum BrowseTab {
    #[default]
    Home,
    Explore,
    Library,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum LibTab {
    #[default]
    Playlists,
    Songs,
    Albums,
    Artists,
    History,
}

impl LibTab {
    pub fn wire(self) -> &'static str {
        match self {
            Self::Playlists => "playlists",
            Self::Songs => "songs",
            Self::Albums => "albums",
            Self::Artists => "artists",
            Self::History => "history",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Playlists => "Playlists",
            Self::Songs => "Liked",
            Self::Albums => "Albums",
            Self::Artists => "Artists",
            Self::History => "History",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PlayState {
    pub playing: bool,
    pub loading: bool,
    pub stopped: bool,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: String,
    pub liked: bool,
    pub disliked: bool,
    pub bitrate: u32,
    pub source: String,
    pub pos_ms: i64,
    pub dur_ms: i64,
    pub got_at: Option<Instant>,
    pub vol: i64,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: String,
    pub quality: String,
    pub norm: bool,
    pub idx: i64,
    pub len: usize,
    pub can_prev: bool,
    pub can_next: bool,
    pub err: String,
}

impl PlayState {
    pub fn live_pos_ms(&self) -> i64 {
        let base = self.pos_ms.max(0);
        if !self.playing || self.loading || self.stopped {
            return base;
        }
        let elapsed = self.got_at.map_or(0, |at| at.elapsed().as_millis() as i64);
        let p = base + elapsed;
        if self.dur_ms > 0 { p.min(self.dur_ms) } else { p }
    }
}

pub struct Music {
    pub host: String,
    pub online: bool,
    pub page: Page,
    pub prev_page: Page,
    pub tab: BrowseTab,
    pub lib_tab: LibTab,
    pub state: PlayState,
    pub queue: Vec<Track>,

    // Home & Mood Chips
    pub home_chips: Vec<Chip>,
    pub home_shelves: Vec<Shelf>,
    pub active_mood: String,
    pub mood_shelves: Vec<Shelf>,
    pub mood_loading: bool,
    pending_mood_id: String,

    // Explore
    pub explore_navs: Vec<Chip>,
    pub explore_shelves: Vec<Shelf>,
    pub explore_loading: bool,

    // Library
    pub playlists: Vec<PlaylistCard>,
    pub lib_items: Vec<ShelfItem>,
    pub lib_loading: bool,
    pending_lib_id: String,
    pub new_pl_edit: TextEdit,
    pending_create_id: String,

    // Browse Detail (Playlist / Album / Artist)
    pub detail: Option<BrowseDetail>,
    pub detail_loading: bool,
    pending_browse_id: String,

    // Search + Suggestions + Scopes
    pub search_edit: TextEdit,
    pub search_query: String,
    pub search_scope: &'static str,
    pub search_items: Vec<ShelfItem>,
    pub search_suggestions: Vec<String>,
    pub search_loading: bool,
    pub show_suggestions: bool,
    search_dirty_at: Option<Instant>,
    req_seq: u32,
    pending_search_id: String,
    pending_suggest_id: String,

    // Radio chips
    pub radio_chips: Vec<Chip>,
    pub active_radio_chip: String,

    // Lyrics
    pub lyrics_vid: String,
    pub lyrics_synced: bool,
    pub lyrics: Vec<LyricLine>,
    pub lyrics_loading: bool,

    pub add_track: Option<Track>,
    pub toast: Option<(String, Instant)>,

    // Fixed relative-drag state (matches system.rs pattern!)
    pub seek_drag: Option<(f32, f32)>, // (start_frac, current_frac)
    pub vol_drag: Option<(f32, f32)>,  // (start_vol_0_90, current_vol_0_90)
    last_vol_send: Option<Instant>,
    last_preload: String,

    out: Option<Sender<String>>,
    inbox: Option<Receiver<News>>,
    art_want: Option<Sender<(String, u16)>>,
    art_done: Option<Receiver<(String, Vec<u8>)>>,
    art_asked: HashSet<String>,
    art_images: HashMap<String, Image>,
    images: Option<ImageCache>,
    wake: Option<Waker>,
}

impl Default for Music {
    fn default() -> Self {
        Self {
            host: String::new(),
            online: false,
            page: Page::Browse,
            prev_page: Page::Browse,
            tab: BrowseTab::Home,
            lib_tab: LibTab::Playlists,
            state: PlayState { vol: 50, stopped: true, quality: "high".into(), norm: true, ..PlayState::default() },
            queue: Vec::new(),
            home_chips: Vec::new(),
            home_shelves: Vec::new(),
            active_mood: String::new(),
            mood_shelves: Vec::new(),
            mood_loading: false,
            pending_mood_id: String::new(),
            explore_navs: Vec::new(),
            explore_shelves: Vec::new(),
            explore_loading: false,
            playlists: Vec::new(),
            lib_items: Vec::new(),
            lib_loading: false,
            pending_lib_id: String::new(),
            new_pl_edit: TextEdit::new(""),
            pending_create_id: String::new(),
            detail: None,
            detail_loading: false,
            pending_browse_id: String::new(),
            search_edit: TextEdit::new(""),
            search_query: String::new(),
            search_scope: "all",
            search_items: Vec::new(),
            search_suggestions: Vec::new(),
            search_loading: false,
            show_suggestions: false,
            search_dirty_at: None,
            req_seq: 0,
            pending_search_id: String::new(),
            pending_suggest_id: String::new(),
            radio_chips: Vec::new(),
            active_radio_chip: String::new(),
            lyrics_vid: String::new(),
            lyrics_synced: false,
            lyrics: Vec::new(),
            lyrics_loading: false,
            add_track: None,
            toast: None,
            seek_drag: None,
            vol_drag: None,
            last_vol_send: None,
            last_preload: String::new(),
            out: None,
            inbox: None,
            art_want: None,
            art_done: None,
            art_asked: HashSet::new(),
            art_images: HashMap::new(),
            images: None,
            wake: None,
        }
    }
}

/// Checks if shared text is specifically a YouTube Music link.
pub fn is_ytm_share(text: &str) -> bool {
    text.to_ascii_lowercase().contains("music.youtube.com/")
}

/// Checks if shared text contains any YouTube / YouTube Music link.
pub fn is_youtube_share(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("music.youtube.com/")
        || lower.contains("youtube.com/watch")
        || lower.contains("youtu.be/")
        || lower.contains("youtube.com/playlist")
        || lower.contains("youtube.com/shorts/")
}

impl Music {
    pub fn connect(&mut self, host: &str, wake: Waker) {
        if host.is_empty() || (self.host == host && self.out.is_some()) {
            return;
        }
        self.host = host.to_owned();
        self.wake = Some(wake.clone());
        let ((out, cmds), (news_tx, news_rx)) = (channel(), channel());
        self.out = Some(out);
        self.inbox = Some(news_rx);
        let h1 = host.to_owned();
        let w1 = wake.clone();
        std::thread::spawn(move || net::run(h1, cmds, news_tx, w1));

        let ((aw_tx, aw_rx), (ad_tx, ad_rx)) = (channel(), channel());
        self.art_want = Some(aw_tx);
        self.art_done = Some(ad_rx);
        self.art_asked.clear();
        self.art_images.clear();
        let h2 = host.to_owned();
        std::thread::spawn(move || net::run_art(h2, aw_rx, ad_tx, wake));
    }

    pub fn send(&self, cmd: String) {
        if let Some(out) = &self.out {
            let _ = out.send(cmd);
        }
    }

    pub fn front(&mut self, front: bool) {
        self.send(if front { lane::FRONT } else { lane::BACK }.to_owned());
    }

    pub fn art_image(&self, url: &str, size: u16) -> Option<&Image> {
        if url.is_empty() { return None; }
        let key = format!("{size}:{url}");
        self.art_images.get(&key).filter(|img| img.size().is_some())
    }

    fn request_art(&mut self, url: &str, size: u16) {
        if url.is_empty() { return; }
        let key = format!("{size}:{url}");
        if self.art_asked.contains(&key) { return; }
        if self.art_asked.len() > 260 {
            self.art_asked.clear();
            self.art_images.clear();
        }
        self.art_asked.insert(key);
        if let Some(tx) = &self.art_want {
            let _ = tx.send((url.to_owned(), size));
        }
    }

    fn clear_lyrics_for_switch(&mut self, new_id: &str) {
        if self.lyrics_vid != new_id {
            self.lyrics_vid.clear();
            self.lyrics.clear();
            self.lyrics_synced = false;
            self.lyrics_loading = false;
            if self.page == Page::Lyrics && !new_id.is_empty() {
                self.lyrics_vid = new_id.to_owned();
                self.lyrics_loading = true;
                self.send(format!("LYRICS {new_id}"));
            }
        }
    }

    fn next_req(&mut self, prefix: &str) -> String {
        self.req_seq = self.req_seq.wrapping_add(1);
        format!("{prefix}{}", self.req_seq)
    }

    fn warm_visible_art_and_preloads(&mut self) {
        let mut urls: Vec<(String, u16)> = Vec::new();
        let mut preload_ids: Vec<String> = Vec::new();
        if !self.state.art.is_empty() {
            urls.push((self.state.art.clone(), 240));
            if self.page == Page::Player {
                urls.push((self.state.art.clone(), 544));
            }
        }
        match self.page {
            Page::Browse => {
                if !self.search_edit.text.trim().is_empty() {
                    for it in self.search_items.iter().take(12) {
                        if !it.art.is_empty() { urls.push((it.art.clone(), 240)); }
                        if it.kind == "song" && preload_ids.len() < 4 { preload_ids.push(it.id.clone()); }
                    }
                } else {
                    match self.tab {
                        BrowseTab::Home => {
                            for pl in self.playlists.iter().take(12) {
                                if !pl.art.is_empty() { urls.push((pl.art.clone(), 240)); }
                            }
                            let shelves = if self.active_mood.is_empty() { &self.home_shelves } else { &self.mood_shelves };
                            for sh in shelves.iter().take(4) {
                                for it in sh.items.iter().take(10) {
                                    if !it.art.is_empty() { urls.push((it.art.clone(), 240)); }
                                    if it.kind == "song" && preload_ids.len() < 4 { preload_ids.push(it.id.clone()); }
                                }
                            }
                        }
                        BrowseTab::Explore => {
                            for sh in self.explore_shelves.iter().take(4) {
                                for it in sh.items.iter().take(10) {
                                    if !it.art.is_empty() { urls.push((it.art.clone(), 240)); }
                                    if it.kind == "song" && preload_ids.len() < 4 { preload_ids.push(it.id.clone()); }
                                }
                            }
                        }
                        BrowseTab::Library => {
                            if self.lib_tab == LibTab::Playlists {
                                for pl in self.playlists.iter().take(20) {
                                    if !pl.art.is_empty() { urls.push((pl.art.clone(), 240)); }
                                }
                            } else {
                                for it in self.lib_items.iter().take(16) {
                                    if !it.art.is_empty() { urls.push((it.art.clone(), 240)); }
                                    if it.kind == "song" && preload_ids.len() < 4 { preload_ids.push(it.id.clone()); }
                                }
                            }
                        }
                    }
                }
            }
            Page::Detail => {
                if let Some(d) = &self.detail {
                    if !d.art.is_empty() { urls.push((d.art.clone(), 240)); }
                    for t in d.tracks.iter().take(20) {
                        if !t.art.is_empty() { urls.push((t.art.clone(), 240)); }
                        if preload_ids.len() < 4 { preload_ids.push(t.id.clone()); }
                    }
                    for sh in d.sections.iter().take(3) {
                        for it in sh.items.iter().take(8) {
                            if !it.art.is_empty() { urls.push((it.art.clone(), 240)); }
                        }
                    }
                }
            }
            Page::Player => {
                let start = (self.state.idx.max(0) as usize).saturating_add(1);
                for t in self.queue.iter().skip(start).take(10) {
                    if !t.art.is_empty() { urls.push((t.art.clone(), 240)); }
                }
            }
            Page::AddToPlaylist => {
                for pl in self.playlists.iter().take(20) {
                    if !pl.art.is_empty() { urls.push((pl.art.clone(), 240)); }
                }
            }
            Page::Lyrics | Page::CreatePlaylist | Page::Options => {}
        }
        for (u, sz) in urls {
            self.request_art(&u, sz);
        }
        if !preload_ids.is_empty() {
            let line = format!("PRELOAD {}", preload_ids.join(" "));
            if line != self.last_preload {
                self.last_preload = line.clone();
                self.send(line);
            }
        }
    }

    pub fn select_tab(&mut self, tab: BrowseTab, tx: &mut Tx) {
        self.tab = tab;
        if tab == BrowseTab::Explore && self.explore_shelves.is_empty() {
            self.explore_loading = true;
            self.send("EXPLORE".into());
        } else if tab == BrowseTab::Library && self.lib_tab != LibTab::Playlists && self.lib_items.is_empty() {
            self.select_lib_tab(self.lib_tab, tx);
            return;
        }
        tx.instant();
    }

    pub fn select_lib_tab(&mut self, lt: LibTab, tx: &mut Tx) {
        self.lib_tab = lt;
        if lt == LibTab::Playlists {
            if self.playlists.is_empty() { self.send("PLAYLISTS".into()); }
            tx.instant();
            return;
        }
        let rid = self.next_req("lib");
        self.pending_lib_id = rid.clone();
        self.lib_loading = true;
        self.lib_items.clear();
        self.send(format!("LIBRARY {rid} {}", lt.wire()));
        tx.instant();
    }

    pub fn select_mood(&mut self, label: String, params: String, tx: &mut Tx) {
        if label.is_empty() || label == self.active_mood {
            self.active_mood.clear();
            self.mood_shelves.clear();
            self.mood_loading = false;
            tx.instant();
            return;
        }
        self.active_mood = label;
        let rid = self.next_req("mood");
        self.pending_mood_id = rid.clone();
        self.mood_loading = true;
        self.mood_shelves.clear();
        self.send(format!("HOME_CHIP {rid} {params}"));
        tx.instant();
    }

    pub fn open_shared(&mut self, text: &str, tx: &mut Tx) {
        self.prev_page = Page::Browse;
        self.page = Page::Player;
        self.state.loading = true;
        self.state.playing = true;
        self.state.stopped = false;
        self.clear_lyrics_for_switch("");
        self.send(format!("PLAY_URL {}", text.trim().replace('\n', " ")));
        tx.instant();
    }

    pub fn play_track(&mut self, t: Track, tx: &mut Tx) {
        let new_id = t.id.clone();
        self.state.id = new_id.clone();
        self.state.title = t.title.clone();
        self.state.artist = t.artist.clone();
        self.state.album = t.album.clone();
        self.state.art = t.art.clone();
        self.state.liked = t.liked;
        self.state.disliked = false;
        self.state.dur_ms = (t.dur * 1000) as i64;
        self.state.pos_ms = 0;
        self.state.got_at = Some(Instant::now());
        self.state.playing = true;
        self.state.loading = true;
        self.state.stopped = false;
        self.state.err.clear();
        self.clear_lyrics_for_switch(&new_id);
        let body = json!({
            "id": t.id, "title": t.title, "artist": t.artist, "album": t.album,
            "dur": t.dur, "art": t.art, "liked": t.liked, "radio": true
        });
        self.send(format!("PLAY {body}"));
        tx.instant();
    }

    pub fn play_list(&mut self, tracks: &[Track], start_idx: usize, shuffle: bool, tx: &mut Tx) {
        if tracks.is_empty() { return; }
        let mut list: Vec<Track> = tracks.to_vec();
        let mut idx = start_idx.min(list.len() - 1);
        if shuffle && list.len() > 1 {
            let mut seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0x517cc1b7, |d| d.as_nanos() as u64);
            for i in (1..list.len()).rev() {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let j = ((seed >> 33) as usize) % (i + 1);
                list.swap(i, j);
            }
            idx = 0;
        }
        let cur = &list[idx];
        let new_id = cur.id.clone();
        self.state.id = new_id.clone();
        self.state.title = cur.title.clone();
        self.state.artist = cur.artist.clone();
        self.state.album = cur.album.clone();
        self.state.art = cur.art.clone();
        self.state.liked = cur.liked;
        self.state.disliked = false;
        self.state.dur_ms = (cur.dur * 1000) as i64;
        self.state.pos_ms = 0;
        self.state.got_at = Some(Instant::now());
        self.state.playing = true;
        self.state.loading = true;
        self.state.stopped = false;
        self.state.err.clear();
        self.clear_lyrics_for_switch(&new_id);
        let q: Vec<Value> = list.iter().take(100).map(track_to_json).collect();
        let body = json!({ "queue": q, "index": idx.min(99) });
        self.send(format!("PLAY {body}"));
        tx.instant();
    }

    pub fn play_queue_at(&mut self, idx: usize, tx: &mut Tx) {
        if let Some(cur) = self.queue.get(idx).cloned() {
            self.state.id = cur.id.clone();
            self.state.title = cur.title;
            self.state.artist = cur.artist;
            self.state.album = cur.album;
            self.state.art = cur.art;
            self.state.liked = cur.liked;
            self.state.disliked = false;
            self.state.dur_ms = (cur.dur * 1000) as i64;
            self.state.pos_ms = 0;
            self.state.got_at = Some(Instant::now());
            self.state.playing = true;
            self.state.loading = true;
            self.state.stopped = false;
            self.state.idx = idx as i64;
            self.clear_lyrics_for_switch(&cur.id);
        }
        self.send(format!("PLAY_AT {idx}"));
        tx.instant();
    }

    pub fn queue_add(&mut self, next: bool, t: Track, tx: &mut Tx) {
        let mode = if next { "next" } else { "end" };
        self.send(format!("Q_ADD {mode} {}", track_to_json(&t)));
        self.toast = Some((if next { "Playing next".into() } else { "Added to queue".into() }, Instant::now()));
        tx.instant();
    }

    pub fn toggle_play(&mut self, tx: &mut Tx) {
        if self.state.id.is_empty() { return; }
        self.state.pos_ms = self.state.live_pos_ms();
        self.state.got_at = Some(Instant::now());
        self.state.playing = !self.state.playing;
        self.state.stopped = false;
        self.send("TOGGLE".into());
        tx.instant();
    }

    pub fn next_track(&mut self, tx: &mut Tx) {
        let next_i = (self.state.idx + 1) as usize;
        if let Some(t) = self.queue.get(next_i).cloned() {
            self.state.id = t.id.clone();
            self.state.title = t.title;
            self.state.artist = t.artist;
            self.state.art = t.art;
            self.state.liked = t.liked;
            self.state.disliked = false;
            self.state.dur_ms = (t.dur * 1000) as i64;
            self.state.pos_ms = 0;
            self.state.got_at = Some(Instant::now());
            self.state.idx = next_i as i64;
            self.clear_lyrics_for_switch(&t.id);
        }
        self.send("NEXT".into());
        tx.instant();
    }

    pub fn prev_track(&mut self, tx: &mut Tx) {
        if self.state.live_pos_ms() <= 3000 && self.state.idx > 0 {
            let prev_i = (self.state.idx - 1) as usize;
            if let Some(t) = self.queue.get(prev_i).cloned() {
                self.state.id = t.id.clone();
                self.state.title = t.title;
                self.state.artist = t.artist;
                self.state.art = t.art;
                self.state.liked = t.liked;
                self.state.disliked = false;
                self.state.dur_ms = (t.dur * 1000) as i64;
                self.state.idx = prev_i as i64;
                self.clear_lyrics_for_switch(&t.id);
            }
        }
        self.state.pos_ms = 0;
        self.state.got_at = Some(Instant::now());
        self.send("PREV".into());
        tx.instant();
    }

    pub fn toggle_like(&mut self, tx: &mut Tx) {
        if self.state.id.is_empty() { return; }
        self.state.liked = !self.state.liked;
        if self.state.liked { self.state.disliked = false; }
        let verb = if self.state.liked { "like" } else { "none" };
        self.send(format!("RATE {} {verb}", self.state.id));
        tx.instant();
    }

    pub fn toggle_dislike(&mut self, tx: &mut Tx) {
        if self.state.id.is_empty() { return; }
        self.state.disliked = !self.state.disliked;
        if self.state.disliked { self.state.liked = false; }
        let verb = if self.state.disliked { "dislike" } else { "none" };
        self.send(format!("RATE {} {verb}", self.state.id));
        tx.instant();
    }

    pub fn toggle_mute(&mut self, tx: &mut Tx) {
        self.state.muted = !self.state.muted;
        if self.state.muted { self.state.vol = 0; }
        self.send("MUTE toggle".into());
        tx.instant();
    }

    pub fn step_volume(&mut self, delta: i64, tx: &mut Tx) {
        let next = (self.state.vol + delta).clamp(0, 90);
        self.state.vol = next;
        self.state.muted = next == 0;
        self.send(format!("VOL {next}"));
        tx.instant();
    }

    pub fn set_volume_val(&mut self, v: i64, final_drop: bool, tx: &mut Tx) {
        let v = v.clamp(0, 90);
        self.state.vol = v;
        self.state.muted = v == 0;
        let due = self.last_vol_send.is_none_or(|t| t.elapsed() >= Duration::from_millis(35));
        if final_drop || due {
            self.last_vol_send = Some(Instant::now());
            self.send(format!("VOL {v}"));
        }
        tx.instant();
    }

    pub fn open_browse(&mut self, id: String, title: String, art: String, tx: &mut Tx) {
        self.open_browse_params(id, String::new(), title, art, tx);
    }

    pub fn open_browse_params(&mut self, id: String, params: String, title: String, art: String, tx: &mut Tx) {
        let rid = self.next_req("b");
        self.pending_browse_id = rid.clone();
        self.detail = Some(BrowseDetail {
            id: id.clone(), title, sub: String::new(), art, tracks: Vec::new(),
            sections: Vec::new(), channel_id: String::new(), subscribed: false, radio_pl: String::new(),
        });
        self.detail_loading = true;
        self.page = Page::Detail;
        if params.is_empty() {
            self.send(format!("BROWSE {rid} {id}"));
        } else {
            self.send(format!("BROWSE {rid} {id} {params}"));
        }
        tx.instant();
    }

    pub fn open_player(&mut self, tx: &mut Tx) {
        if self.page != Page::Player { self.prev_page = self.page; }
        self.page = Page::Player;
        tx.instant();
    }

    pub fn open_lyrics(&mut self, tx: &mut Tx) {
        if self.state.id.is_empty() { return; }
        self.page = Page::Lyrics;
        if self.lyrics_vid != self.state.id {
            self.lyrics_vid = self.state.id.clone();
            self.lyrics.clear();
            self.lyrics_loading = true;
            self.send(format!("LYRICS {}", self.state.id));
        }
        tx.instant();
    }

    pub fn open_add_playlist(&mut self, t: Track, tx: &mut Tx) {
        self.add_track = Some(t);
        self.prev_page = self.page;
        self.page = Page::AddToPlaylist;
        if self.playlists.is_empty() { self.send("PLAYLISTS".into()); }
        tx.instant();
    }

    pub fn commit_add_playlist(&mut self, pl_id: &str, pl_title: &str, tx: &mut Tx) {
        if let Some(t) = self.add_track.take() {
            self.send(format!("PL_ADD {pl_id} {}", t.id));
            self.toast = Some((format!("Added to {pl_title}"), Instant::now()));
        }
        self.page = self.prev_page;
        tx.instant();
    }

    pub fn submit_create_playlist(&mut self, tx: &mut Tx) {
        let name = self.new_pl_edit.text.trim().to_owned();
        if name.is_empty() { return; }
        let rid = self.next_req("cp");
        self.pending_create_id = rid.clone();
        self.new_pl_edit = TextEdit::new("");
        self.send(format!("PL_CREATE {rid} {name}"));
        self.toast = Some((format!("Creating \"{name}\"..."), Instant::now()));
        self.page = Page::Browse;
        tx.instant();
    }

    pub fn toggle_subscribe(&mut self, tx: &mut Tx) {
        let info = self.detail.as_mut().filter(|d| !d.channel_id.is_empty()).map(|d| {
            d.subscribed = !d.subscribed;
            (d.channel_id.clone(), d.subscribed)
        });
        if let Some((ch, sub)) = info {
            let bit = if sub { "1" } else { "0" };
            self.send(format!("SUBSCRIBE {ch} {bit}"));
            self.toast = Some((if sub { "Subscribed".into() } else { "Unsubscribed".into() }, Instant::now()));
            tx.instant();
        }
    }

    pub fn set_search_scope(&mut self, scope: &'static str, tx: &mut Tx) {
        if self.search_scope == scope { return; }
        self.search_scope = scope;
        self.search_query.clear();
        self.submit_search(tx);
    }

    pub fn pick_suggestion(&mut self, q: String, tx: &mut Tx) {
        self.search_edit = TextEdit::new(&q);
        self.show_suggestions = false;
        self.search_suggestions.clear();
        self.search_query.clear();
        self.submit_search(tx);
    }

    pub fn submit_search(&mut self, tx: &mut Tx) {
        let q = self.search_edit.text.trim().to_owned();
        self.search_dirty_at = None;
        self.show_suggestions = false;
        if q.is_empty() {
            self.search_query.clear();
            self.search_items.clear();
            self.search_suggestions.clear();
            self.search_loading = false;
            tx.instant();
            return;
        }
        if q == self.search_query && !self.search_items.is_empty() { return; }
        self.search_query = q.clone();
        let rid = self.next_req("s");
        self.pending_search_id = rid.clone();
        self.search_loading = true;
        if self.search_scope == "all" {
            self.send(format!("SEARCH {rid} {q}"));
        } else {
            self.send(format!("SEARCH_SCOPE {rid} {} {q}", self.search_scope));
        }
        tx.instant();
    }

    pub fn back(&mut self, tx: &mut Tx) -> bool {
        match self.page {
            Page::Browse => {
                if !self.search_edit.text.is_empty() {
                    self.search_edit = TextEdit::new("");
                    self.search_query.clear();
                    self.search_items.clear();
                    self.search_suggestions.clear();
                    self.show_suggestions = false;
                    self.search_loading = false;
                    tx.instant();
                    return true;
                }
                false
            }
            Page::Detail => { self.page = Page::Browse; tx.instant(); true }
            Page::Player => { self.page = self.prev_page; tx.instant(); true }
            Page::Lyrics | Page::Options => { self.page = Page::Player; tx.instant(); true }
            Page::AddToPlaylist => { self.page = self.prev_page; tx.instant(); true }
            Page::CreatePlaylist => { self.page = Page::Browse; tx.instant(); true }
        }
    }

    pub fn poll(&mut self, shown: bool, tx: &mut Tx) -> bool {
        let mut changed = false;

        // Live autocomplete suggestions + debounced search as user types
        let cur_q = self.search_edit.text.trim().to_owned();
        if cur_q != self.search_query {
            if cur_q.is_empty() {
                self.search_query.clear();
                self.search_items.clear();
                self.search_suggestions.clear();
                self.show_suggestions = false;
                self.search_loading = false;
                self.search_dirty_at = None;
                changed = true;
            } else if let Some(at) = self.search_dirty_at {
                if at.elapsed() >= Duration::from_millis(220) {
                    let rid = self.next_req("sg");
                    self.pending_suggest_id = rid.clone();
                    self.show_suggestions = true;
                    self.send(format!("SUGGEST {rid} {cur_q}"));
                    self.submit_search(tx);
                    changed = true;
                } else {
                    tx.wake_after_key(SEARCH_DEBOUNCE, Duration::from_millis(220).saturating_sub(at.elapsed()));
                }
            } else {
                self.search_dirty_at = Some(Instant::now());
                tx.wake_after_key(SEARCH_DEBOUNCE, Duration::from_millis(220));
            }
        }

        if let Some((_, at)) = &self.toast && at.elapsed() >= Duration::from_secs(2) {
            self.toast = None;
            changed = true;
        }

        let msgs: Vec<News> = self.inbox.iter().flat_map(Receiver::try_iter).collect();
        for msg in msgs {
            changed = true;
            match msg {
                News::Online => self.online = true,
                News::Offline => self.online = false,
                News::State(v, at) => {
                    let prev_id = self.state.id.clone();
                    parse_state(&v, at, &mut self.state, self.vol_drag.is_some());
                    if self.state.id != prev_id {
                        let nid = self.state.id.clone();
                        self.clear_lyrics_for_switch(&nid);
                    }
                }
                News::Queue(v) => self.queue = parse_tracks(&v),
                News::Home(v) => {
                    self.home_chips = parse_chips(&v["chips"]);
                    self.home_shelves = parse_shelves(&v);
                }
                News::Explore(v) => {
                    self.explore_loading = false;
                    self.explore_navs = parse_chips(&v["chips"]);
                    self.explore_shelves = parse_shelves(&v);
                }
                News::Playlists(v) => self.playlists = parse_playlists(&v),
                News::RadioChips(v) => {
                    self.radio_chips = parse_chips(&v);
                    self.active_radio_chip.clear();
                }
                News::Answer(rid, v) => {
                    if rid == self.pending_search_id {
                        self.search_loading = false;
                        self.search_items = parse_shelf_items(&v["items"]);
                    } else if rid == self.pending_suggest_id {
                        self.search_suggestions = v["suggestions"].as_array().into_iter().flatten()
                            .filter_map(|x| x.as_str().map(str::to_owned)).collect();
                    } else if rid == self.pending_mood_id {
                        self.mood_loading = false;
                        self.mood_shelves = parse_shelves(&v);
                    } else if rid == self.pending_lib_id {
                        self.lib_loading = false;
                        self.lib_items = parse_shelf_items(&v["items"]);
                    } else if rid == self.pending_create_id {
                        if v["ok"] == true {
                            self.toast = Some(("Playlist created".into(), Instant::now()));
                            self.send("PLAYLISTS".into());
                        } else {
                            self.toast = Some(("Could not create playlist".into(), Instant::now()));
                        }
                    } else if rid == self.pending_browse_id {
                        self.detail_loading = false;
                        self.detail = Some(BrowseDetail {
                            id: jstr(&v["id"]),
                            title: jstr(&v["title"]),
                            sub: jstr(&v["sub"]),
                            art: jstr(&v["art"]),
                            tracks: parse_tracks(&v["tracks"]),
                            sections: parse_shelves_arr(&v["sections"]),
                            channel_id: jstr(&v["channel_id"]),
                            subscribed: v["subscribed"] == true,
                            radio_pl: jstr(&v["radio_pl"]),
                        });
                    }
                }
                News::Lyrics(vid, v) => {
                    if vid == self.lyrics_vid {
                        self.lyrics_loading = false;
                        self.lyrics_synced = v["synced"] == true;
                        self.lyrics = v["lines"].as_array().into_iter().flatten().map(|l| LyricLine {
                            at: l["at"].as_i64().unwrap_or(0),
                            text: jstr(&l["text"]),
                        }).collect();
                    }
                }
                News::Error(e) => {
                    self.toast = Some((e, Instant::now()));
                }
            }
        }

        let arts: Vec<(String, Vec<u8>)> = self.art_done.iter().flat_map(Receiver::try_iter).collect();
        if !arts.is_empty() && let Some(wake) = self.wake.clone() {
            let cache = self.images.get_or_insert_with(|| ImageCache::new(wake));
            for (key, bytes) in arts {
                if !bytes.is_empty() {
                    self.art_images.insert(key, cache.load(bytes));
                    changed = true;
                }
            }
        }

        if shown {
            self.warm_visible_art_and_preloads();
            if self.state.playing && !self.state.loading && matches!(self.page, Page::Player | Page::Lyrics) {
                tx.wake_after_key(TICK, Duration::from_millis(250));
                changed = true;
            }
        }
        changed
    }
}

fn jstr(v: &Value) -> String { v.as_str().unwrap_or_default().to_owned() }

fn track_to_json(t: &Track) -> Value {
    json!({
        "id": t.id, "title": t.title, "artist": t.artist, "album": t.album,
        "dur": t.dur, "art": t.art, "liked": t.liked, "set_id": t.set_id
    })
}

fn parse_track(v: &Value) -> Option<Track> {
    let id = jstr(&v["id"]);
    if id.is_empty() { return None; }
    Some(Track {
        id,
        title: jstr(&v["title"]),
        artist: jstr(&v["artist"]),
        album: jstr(&v["album"]),
        dur: v["dur"].as_u64().unwrap_or(0),
        art: jstr(&v["art"]),
        liked: v["liked"] == true,
        set_id: jstr(&v["set_id"]),
    })
}

fn parse_tracks(v: &Value) -> Vec<Track> {
    v.as_array().into_iter().flatten().filter_map(parse_track).collect()
}

fn parse_playlists(v: &Value) -> Vec<PlaylistCard> {
    v.as_array().into_iter().flatten().filter_map(|p| {
        let id = jstr(&p["id"]);
        if id.is_empty() { return None; }
        Some(PlaylistCard { id, title: jstr(&p["title"]), sub: jstr(&p["sub"]), art: jstr(&p["art"]) })
    }).collect()
}

fn parse_chips(v: &Value) -> Vec<Chip> {
    v.as_array().into_iter().flatten().filter_map(|c| {
        let label = jstr(&c["label"]);
        if label.is_empty() { return None; }
        Some(Chip { label, id: jstr(&c["id"]), params: jstr(&c["params"]) })
    }).collect()
}

fn parse_shelf_items(v: &Value) -> Vec<ShelfItem> {
    v.as_array().into_iter().flatten().filter_map(|it| {
        let id = jstr(&it["id"]);
        if id.is_empty() { return None; }
        Some(ShelfItem {
            kind: jstr(&it["kind"]),
            id,
            title: jstr(&it["title"]),
            sub: jstr(&it["sub"]),
            album: jstr(&it["album"]),
            dur: it["dur"].as_u64().unwrap_or(0),
            art: jstr(&it["art"]),
            liked: it["liked"] == true,
        })
    }).collect()
}

fn parse_shelves_arr(v: &Value) -> Vec<Shelf> {
    v.as_array().into_iter().flatten().map(|s| Shelf {
        title: jstr(&s["title"]),
        layout: jstr(&s["layout"]),
        items: parse_shelf_items(&s["items"]),
    }).filter(|s| !s.items.is_empty()).collect()
}

fn parse_shelves(v: &Value) -> Vec<Shelf> {
    parse_shelves_arr(&v["shelves"])
}

fn parse_state(v: &Value, at: Instant, st: &mut PlayState, dragging_vol: bool) {
    st.playing = v["playing"] == true;
    st.loading = v["loading"] == true;
    st.stopped = v["stopped"] == true;
    st.id = jstr(&v["id"]);
    st.title = jstr(&v["title"]);
    st.artist = jstr(&v["artist"]);
    st.album = jstr(&v["album"]);
    st.art = jstr(&v["art"]);
    st.liked = v["liked"] == true;
    st.disliked = v["disliked"] == true;
    st.bitrate = v["bitrate"].as_u64().unwrap_or(0) as u32;
    st.source = jstr(&v["source"]);
    st.pos_ms = v["pos"].as_i64().unwrap_or(0);
    st.dur_ms = v["dur"].as_i64().unwrap_or(0);
    st.got_at = Some(at);
    if !dragging_vol {
        st.vol = v["vol"].as_i64().unwrap_or(st.vol);
        st.muted = v["muted"] == true;
    }
    st.shuffle = v["shuffle"] == true;
    st.repeat = jstr(&v["repeat"]);
    let q = jstr(&v["quality"]);
    if !q.is_empty() { st.quality = q; }
    if v.get("norm").is_some() { st.norm = v["norm"] == true; }
    st.idx = v["idx"].as_i64().unwrap_or(-1);
    st.len = v["len"].as_u64().unwrap_or(0) as usize;
    st.can_prev = v["can_prev"] == true;
    st.can_next = v["can_next"] == true;
    st.err = jstr(&v["err"]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_routing_separates_ytm_and_youtube() {
        assert!(is_ytm_share("https://music.youtube.com/watch?v=jvDZEoEdjzo"));
        assert!(is_youtube_share("https://music.youtube.com/watch?v=jvDZEoEdjzo"));
        assert!(!is_ytm_share("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert!(is_youtube_share("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert!(is_youtube_share("https://youtu.be/dQw4w9WgXcQ"));
        assert!(!is_youtube_share("https://x.com/user/status/123"));
    }

    #[test]
    fn switching_song_clears_stale_lyrics() {
        let mut m = Music::default();
        m.lyrics_vid = "old_track_id".into();
        m.lyrics_synced = true;
        m.lyrics.push(LyricLine { at: 1000, text: "old line".into() });
        m.clear_lyrics_for_switch("new_track_id");
        assert!(m.lyrics.is_empty());
        assert!(m.lyrics_vid.is_empty());
        assert!(!m.lyrics_synced);
    }

    #[test]
    fn state_parser_tracks_quality_bitrate_and_disliked() {
        let v = json!({
            "playing": true, "loading": false, "stopped": false,
            "id": "jvDZEoEdjzo", "title": "BLOOD.", "artist": "Kendrick Lamar",
            "liked": false, "disliked": true, "bitrate": 295, "source": "web_remix",
            "vol": 65, "muted": false, "quality": "high", "norm": true
        });
        let mut st = PlayState::default();
        parse_state(&v, Instant::now(), &mut st, false);
        assert_eq!(st.bitrate, 295);
        assert_eq!(st.source, "web_remix");
        assert_eq!(st.vol, 65);
        assert!(st.disliked);
        assert_eq!(st.quality, "high");
        assert!(st.norm);
    }
}
