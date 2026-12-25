//! YouTube Music mini-app for apportd.
//! Plays out of omace's speaker via `apportd-music` (port 7667 over Tailscale).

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
pub struct BrowseDetail {
    pub id: String,
    pub title: String,
    pub sub: String,
    pub art: String,
    pub tracks: Vec<Track>,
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
    pub pos_ms: i64,
    pub dur_ms: i64,
    pub got_at: Option<Instant>,
    pub vol: i64,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: String,
    pub idx: i64,
    pub len: usize,
    pub can_prev: bool,
    pub can_next: bool,
    pub err: String,
}

impl PlayState {
    /// Interpolated playback position in milliseconds for smooth seek bar & lyrics tracking.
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
    pub state: PlayState,
    pub queue: Vec<Track>,
    pub shelves: Vec<Shelf>,
    pub playlists: Vec<PlaylistCard>,
    pub detail: Option<BrowseDetail>,
    pub detail_loading: bool,

    pub search_edit: TextEdit,
    pub search_query: String,
    pub search_items: Vec<ShelfItem>,
    pub search_loading: bool,
    search_dirty_at: Option<Instant>,
    req_seq: u32,
    pending_search_id: String,
    pending_browse_id: String,

    pub lyrics_vid: String,
    pub lyrics_synced: bool,
    pub lyrics: Vec<LyricLine>,
    pub lyrics_loading: bool,

    pub add_track: Option<Track>,
    pub toast: Option<(String, Instant)>,

    // Optimistic seek/volume drag state
    pub seek_drag: Option<f32>,
    pub vol_drag: Option<f32>,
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
            state: PlayState { vol: 50, stopped: true, ..PlayState::default() },
            queue: Vec::new(),
            shelves: Vec::new(),
            playlists: Vec::new(),
            detail: None,
            detail_loading: false,
            search_edit: TextEdit::new(""),
            search_query: String::new(),
            search_items: Vec::new(),
            search_loading: false,
            search_dirty_at: None,
            req_seq: 0,
            pending_search_id: String::new(),
            pending_browse_id: String::new(),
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

/// Checks if shared text contains a YouTube / YouTube Music link.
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
        if self.art_asked.len() > 240 {
            self.art_asked.clear();
            self.art_images.clear();
        }
        self.art_asked.insert(key);
        if let Some(tx) = &self.art_want {
            let _ = tx.send((url.to_owned(), size));
        }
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
                    for pl in self.playlists.iter().take(12) {
                        if !pl.art.is_empty() { urls.push((pl.art.clone(), 240)); }
                    }
                    for sh in self.shelves.iter().take(4) {
                        for it in sh.items.iter().take(10) {
                            if !it.art.is_empty() { urls.push((it.art.clone(), 240)); }
                            if it.kind == "song" && preload_ids.len() < 4 { preload_ids.push(it.id.clone()); }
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
            Page::Lyrics => {}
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

    pub fn open_shared(&mut self, text: &str, tx: &mut Tx) {
        self.prev_page = Page::Browse;
        self.page = Page::Player;
        self.state.loading = true;
        self.state.playing = true;
        self.state.stopped = false;
        self.send(format!("PLAY_URL {}", text.trim().replace('\n', " ")));
        tx.instant();
    }

    pub fn play_track(&mut self, t: Track, tx: &mut Tx) {
        // Optimistic UI update so the player responds on the very next frame!
        self.state.id = t.id.clone();
        self.state.title = t.title.clone();
        self.state.artist = t.artist.clone();
        self.state.album = t.album.clone();
        self.state.art = t.art.clone();
        self.state.liked = t.liked;
        self.state.dur_ms = (t.dur * 1000) as i64;
        self.state.pos_ms = 0;
        self.state.got_at = Some(Instant::now());
        self.state.playing = true;
        self.state.loading = true;
        self.state.stopped = false;
        self.state.err.clear();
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
            // Simple deterministic-free Fisher-Yates using clock nanos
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
        self.state.id = cur.id.clone();
        self.state.title = cur.title.clone();
        self.state.artist = cur.artist.clone();
        self.state.album = cur.album.clone();
        self.state.art = cur.art.clone();
        self.state.liked = cur.liked;
        self.state.dur_ms = (cur.dur * 1000) as i64;
        self.state.pos_ms = 0;
        self.state.got_at = Some(Instant::now());
        self.state.playing = true;
        self.state.loading = true;
        self.state.stopped = false;
        self.state.err.clear();
        let q: Vec<Value> = list.iter().take(100).map(track_to_json).collect();
        let body = json!({ "queue": q, "index": idx.min(99) });
        self.send(format!("PLAY {body}"));
        tx.instant();
    }

    pub fn play_queue_at(&mut self, idx: usize, tx: &mut Tx) {
        if let Some(cur) = self.queue.get(idx) {
            self.state.id = cur.id.clone();
            self.state.title = cur.title.clone();
            self.state.artist = cur.artist.clone();
            self.state.album = cur.album.clone();
            self.state.art = cur.art.clone();
            self.state.liked = cur.liked;
            self.state.dur_ms = (cur.dur * 1000) as i64;
            self.state.pos_ms = 0;
            self.state.got_at = Some(Instant::now());
            self.state.playing = true;
            self.state.loading = true;
            self.state.stopped = false;
            self.state.idx = idx as i64;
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
        if let Some(t) = self.queue.get(next_i) {
            self.state.id = t.id.clone();
            self.state.title = t.title.clone();
            self.state.artist = t.artist.clone();
            self.state.art = t.art.clone();
            self.state.liked = t.liked;
            self.state.dur_ms = (t.dur * 1000) as i64;
            self.state.pos_ms = 0;
            self.state.got_at = Some(Instant::now());
            self.state.idx = next_i as i64;
        }
        self.send("NEXT".into());
        tx.instant();
    }

    pub fn prev_track(&mut self, tx: &mut Tx) {
        if self.state.live_pos_ms() <= 3000 && self.state.idx > 0 {
            let prev_i = (self.state.idx - 1) as usize;
            if let Some(t) = self.queue.get(prev_i) {
                self.state.id = t.id.clone();
                self.state.title = t.title.clone();
                self.state.artist = t.artist.clone();
                self.state.art = t.art.clone();
                self.state.liked = t.liked;
                self.state.dur_ms = (t.dur * 1000) as i64;
                self.state.idx = prev_i as i64;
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
        let verb = if self.state.liked { "like" } else { "none" };
        self.send(format!("LIKE {} {verb}", self.state.id));
        tx.instant();
    }

    pub fn open_browse(&mut self, id: String, title: String, art: String, tx: &mut Tx) {
        self.req_seq = self.req_seq.wrapping_add(1);
        let rid = format!("b{}", self.req_seq);
        self.pending_browse_id = rid.clone();
        self.detail = Some(BrowseDetail { id: id.clone(), title, sub: String::new(), art, tracks: Vec::new() });
        self.detail_loading = true;
        self.page = Page::Detail;
        self.send(format!("BROWSE {rid} {id}"));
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

    pub fn submit_search(&mut self, tx: &mut Tx) {
        let q = self.search_edit.text.trim().to_owned();
        self.search_dirty_at = None;
        if q.is_empty() {
            self.search_query.clear();
            self.search_items.clear();
            self.search_loading = false;
            tx.instant();
            return;
        }
        if q == self.search_query && !self.search_items.is_empty() { return; }
        self.search_query = q.clone();
        self.req_seq = self.req_seq.wrapping_add(1);
        let rid = format!("s{}", self.req_seq);
        self.pending_search_id = rid.clone();
        self.search_loading = true;
        self.send(format!("SEARCH {rid} {q}"));
        tx.instant();
    }

    pub fn back(&mut self, tx: &mut Tx) -> bool {
        match self.page {
            Page::Browse => {
                if !self.search_edit.text.is_empty() {
                    self.search_edit = TextEdit::new("");
                    self.search_query.clear();
                    self.search_items.clear();
                    self.search_loading = false;
                    tx.instant();
                    return true;
                }
                false
            }
            Page::Detail => { self.page = Page::Browse; tx.instant(); true }
            Page::Player => { self.page = self.prev_page; tx.instant(); true }
            Page::Lyrics => { self.page = Page::Player; tx.instant(); true }
            Page::AddToPlaylist => { self.page = self.prev_page; tx.instant(); true }
        }
    }

    pub fn set_volume_drag(&mut self, pct: f32, final_drop: bool, tx: &mut Tx) {
        let v = (pct.clamp(0.0, 1.0) * 90.0).round() as i64;
        self.state.vol = v;
        self.state.muted = v == 0;
        let due = self.last_vol_send.is_none_or(|t| t.elapsed() >= Duration::from_millis(35));
        if final_drop || due {
            self.last_vol_send = Some(Instant::now());
            self.send(format!("VOL {v}"));
        }
        tx.instant();
    }

    pub fn poll(&mut self, shown: bool, tx: &mut Tx) -> bool {
        let mut changed = false;

        // Check search text changes (debounced 260 ms)
        let cur_q = self.search_edit.text.trim().to_owned();
        if cur_q != self.search_query {
            if cur_q.is_empty() {
                self.search_query.clear();
                self.search_items.clear();
                self.search_loading = false;
                self.search_dirty_at = None;
                changed = true;
            } else if let Some(at) = self.search_dirty_at {
                if at.elapsed() >= Duration::from_millis(260) {
                    self.submit_search(tx);
                    changed = true;
                } else {
                    tx.wake_after_key(SEARCH_DEBOUNCE, Duration::from_millis(260).saturating_sub(at.elapsed()));
                }
            } else {
                self.search_dirty_at = Some(Instant::now());
                tx.wake_after_key(SEARCH_DEBOUNCE, Duration::from_millis(260));
            }
        }

        // Expire transient toast after 2.5 s
        if let Some((_, at)) = &self.toast && at.elapsed() >= Duration::from_secs(2) {
            self.toast = None;
            changed = true;
        }

        // Drain network messages
        let msgs: Vec<News> = self.inbox.iter().flat_map(Receiver::try_iter).collect();
        for msg in msgs {
            changed = true;
            match msg {
                News::Online => self.online = true,
                News::Offline => self.online = false,
                News::State(v, at) => {
                    let prev_id = self.state.id.clone();
                    parse_state(&v, at, &mut self.state, self.vol_drag.is_some());
                    if self.page == Page::Lyrics && !self.state.id.is_empty() && self.state.id != prev_id {
                        self.lyrics_vid = self.state.id.clone();
                        self.lyrics.clear();
                        self.lyrics_loading = true;
                        self.send(format!("LYRICS {}", self.state.id));
                    }
                }
                News::Queue(v) => self.queue = parse_tracks(&v),
                News::Home(v) => self.shelves = parse_shelves(&v),
                News::Playlists(v) => self.playlists = parse_playlists(&v),
                News::Answer(rid, v) => {
                    if rid == self.pending_search_id {
                        self.search_loading = false;
                        self.search_items = parse_shelf_items(&v["items"]);
                    } else if rid == self.pending_browse_id {
                        self.detail_loading = false;
                        self.detail = Some(BrowseDetail {
                            id: jstr(&v["id"]),
                            title: jstr(&v["title"]),
                            sub: jstr(&v["sub"]),
                            art: jstr(&v["art"]),
                            tracks: parse_tracks(&v["tracks"]),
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

        // Drain fetched JPEG cover art into Rune's ImageCache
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

fn parse_shelves(v: &Value) -> Vec<Shelf> {
    v["shelves"].as_array().into_iter().flatten().map(|s| Shelf {
        title: jstr(&s["title"]),
        layout: jstr(&s["layout"]),
        items: parse_shelf_items(&s["items"]),
    }).filter(|s| !s.items.is_empty()).collect()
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
    st.pos_ms = v["pos"].as_i64().unwrap_or(0);
    st.dur_ms = v["dur"].as_i64().unwrap_or(0);
    st.got_at = Some(at);
    if !dragging_vol {
        st.vol = v["vol"].as_i64().unwrap_or(st.vol);
        st.muted = v["muted"] == true;
    }
    st.shuffle = v["shuffle"] == true;
    st.repeat = jstr(&v["repeat"]);
    st.idx = v["idx"].as_i64().unwrap_or(-1);
    st.len = v["len"].as_u64().unwrap_or(0) as usize;
    st.can_prev = v["can_prev"] == true;
    st.can_next = v["can_next"] == true;
    st.err = jstr(&v["err"]);
}
