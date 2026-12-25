//! Full YouTube mini-app for apportd.
//! Plays fullscreen YouTube videos on EITHER `acephos` (1440p) OR `omace` (1080p) via `apportd-yt` (port 7671).

mod net;
mod view;

use net::News;
use rune::{Image, ImageCache, TextEdit, Tx, WakeKey, Waker};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

pub use view::{IC_YOUTUBE, pad_words, view};

const YT_TICK: WakeKey = WakeKey::new(0x7974_746b);
const YT_SEARCH_DEBOUNCE: WakeKey = WakeKey::new(0x7974_7372);

#[derive(Clone, Debug, Default)]
pub struct VideoCard {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub views: String,
    pub dur: String,
    pub thumb: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default)]
pub struct Chapter {
    pub title: String,
    pub ms: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Caption {
    pub lang: String,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct YtState {
    pub display: String, // "acephos" | "omace"
    pub active: bool,
    pub playing: bool,
    pub loading: bool,
    pub id: String,
    pub title: String,
    pub channel: String,
    pub channel_id: String,
    pub thumb: String,
    pub subscribed: bool,
    pub liked: bool,
    pub disliked: bool,
    pub wl: bool,
    pub pos_ms: i64,
    pub dur_ms: i64,
    pub got_at: Option<Instant>,
    pub vol: i64,
    pub muted: bool,
    pub quality: u32,
    pub height: u32,
    pub heights: Vec<u32>,
    pub speed: i64, // 75..200
    pub caption: i64,
    pub captions: Vec<Caption>,
    pub sb: bool,
    pub sponsor_count: usize,
    pub chapters: Vec<Chapter>,
    pub err: String,
}

impl YtState {
    pub fn live_pos_ms(&self) -> i64 {
        let base = self.pos_ms.max(0);
        if !self.playing || self.loading || !self.active {
            return base;
        }
        let elapsed = self.got_at.map_or(0, |at| (at.elapsed().as_millis() as i64 * self.speed.max(50)) / 100);
        let p = base + elapsed;
        if self.dur_ms > 0 { p.min(self.dur_ms) } else { p }
    }

    pub fn current_chapter(&self) -> Option<&str> {
        let pos = self.live_pos_ms();
        self.chapters.iter().rfind(|c| c.ms <= pos + 500).map(|c| c.title.as_str())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Page {
    #[default]
    Browse,
    Playlist,
    Player,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum FeedTab {
    #[default]
    Home,
    Subs,
    WatchLater,
    History,
    Playlists,
}

pub struct YouTube {
    pub host: String,
    pub online: bool,
    pub page: Page,
    pub prev_page: Page,
    pub tab: FeedTab,
    pub state: YtState,

    pub home: Vec<VideoCard>,
    pub subs: Vec<VideoCard>,
    pub lib_items: Vec<VideoCard>,
    pub lib_loading: bool,
    pub playlist_title: String,
    pub playlist_items: Vec<VideoCard>,
    pub playlist_loading: bool,
    pub related: Vec<VideoCard>,

    pub search_edit: TextEdit,
    pub search_query: String,
    pub search_items: Vec<VideoCard>,
    pub search_suggestions: Vec<String>,
    pub search_loading: bool,
    pub show_suggestions: bool,
    search_dirty_at: Option<Instant>,

    req_seq: u32,
    pending_search_id: String,
    pending_suggest_id: String,
    pending_lib_id: String,
    pending_pl_id: String,

    pub toast: Option<(String, Instant)>,
    pub seek_drag: Option<(f32, f32)>,
    pub vol_drag: Option<(f32, f32)>,
    last_vol_send: Option<Instant>,

    out: Option<Sender<String>>,
    inbox: Option<Receiver<News>>,
    thumb_want: Option<Sender<String>>,
    thumb_done: Option<Receiver<(String, Vec<u8>)>>,
    thumb_asked: HashSet<String>,
    thumb_images: HashMap<String, Image>,
    images: Option<ImageCache>,
    wake: Option<Waker>,
}

impl Default for YouTube {
    fn default() -> Self {
        Self {
            host: String::new(),
            online: false,
            page: Page::Browse,
            prev_page: Page::Browse,
            tab: FeedTab::Home,
            state: YtState { display: "acephos".into(), vol: 50, quality: 1440, speed: 100, caption: -1, sb: true, ..YtState::default() },
            home: Vec::new(),
            subs: Vec::new(),
            lib_items: Vec::new(),
            lib_loading: false,
            playlist_title: String::new(),
            playlist_items: Vec::new(),
            playlist_loading: false,
            related: Vec::new(),
            search_edit: TextEdit::new(""),
            search_query: String::new(),
            search_items: Vec::new(),
            search_suggestions: Vec::new(),
            search_loading: false,
            show_suggestions: false,
            search_dirty_at: None,
            req_seq: 0,
            pending_search_id: String::new(),
            pending_suggest_id: String::new(),
            pending_lib_id: String::new(),
            pending_pl_id: String::new(),
            toast: None,
            seek_drag: None,
            vol_drag: None,
            last_vol_send: None,
            out: None,
            inbox: None,
            thumb_want: None,
            thumb_done: None,
            thumb_asked: HashSet::new(),
            thumb_images: HashMap::new(),
            images: None,
            wake: None,
        }
    }
}

impl YouTube {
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

        let ((tw_tx, tw_rx), (td_tx, td_rx)) = (channel(), channel());
        self.thumb_want = Some(tw_tx);
        self.thumb_done = Some(td_rx);
        self.thumb_asked.clear();
        self.thumb_images.clear();
        let h2 = host.to_owned();
        std::thread::spawn(move || net::run_thumbs(h2, tw_rx, td_tx, wake));
    }

    pub fn send(&self, cmd: String) {
        if let Some(out) = &self.out {
            let _ = out.send(cmd);
        }
    }

    pub fn front(&mut self, front: bool) {
        self.send(if front { lane::FRONT } else { lane::BACK }.to_owned());
    }

    pub fn thumb_image(&self, url: &str) -> Option<&Image> {
        if url.is_empty() { return None; }
        self.thumb_images.get(url).filter(|img| img.size().is_some())
    }

    fn request_thumb(&mut self, url: &str) {
        if url.is_empty() || self.thumb_asked.contains(url) { return; }
        if self.thumb_asked.len() > 220 {
            self.thumb_asked.clear();
            self.thumb_images.clear();
        }
        self.thumb_asked.insert(url.to_owned());
        if let Some(tx) = &self.thumb_want {
            let _ = tx.send(url.to_owned());
        }
    }

    fn warm_thumbs(&mut self) {
        let mut urls: Vec<String> = Vec::new();
        if !self.state.thumb.is_empty() { urls.push(self.state.thumb.clone()); }
        match self.page {
            Page::Browse => {
                let list = if !self.search_edit.text.trim().is_empty() {
                    &self.search_items
                } else {
                    match self.tab {
                        FeedTab::Home => &self.home,
                        FeedTab::Subs => &self.subs,
                        FeedTab::WatchLater | FeedTab::History | FeedTab::Playlists => &self.lib_items,
                    }
                };
                for c in list.iter().take(16) {
                    if !c.thumb.is_empty() { urls.push(c.thumb.clone()); }
                }
            }
            Page::Playlist => {
                for c in self.playlist_items.iter().take(16) {
                    if !c.thumb.is_empty() { urls.push(c.thumb.clone()); }
                }
            }
            Page::Player => {
                for c in self.related.iter().take(10) {
                    if !c.thumb.is_empty() { urls.push(c.thumb.clone()); }
                }
            }
            Page::Settings => {}
        }
        for u in urls { self.request_thumb(&u); }
    }

    fn next_req(&mut self, prefix: &str) -> String {
        self.req_seq = self.req_seq.wrapping_add(1);
        format!("{prefix}{}", self.req_seq)
    }

    pub fn set_display(&mut self, target: &str, tx: &mut Tx) {
        if self.state.display == target { return; }
        self.state.display = target.to_owned();
        self.send(format!("DISPLAY {target}"));
        self.toast = Some((format!("Display: {target}"), Instant::now()));
        tx.instant();
    }

    pub fn select_tab(&mut self, tab: FeedTab, tx: &mut Tx) {
        self.tab = tab;
        match tab {
            FeedTab::Home => if self.home.is_empty() { self.send("HOME".into()); },
            FeedTab::Subs => if self.subs.is_empty() { self.send("SUBS".into()); },
            FeedTab::WatchLater => self.load_lib("wl"),
            FeedTab::History => self.load_lib("history"),
            FeedTab::Playlists => self.load_lib("playlists"),
        }
        tx.instant();
    }

    fn load_lib(&mut self, kind: &str) {
        let rid = self.next_req("yl");
        self.pending_lib_id = rid.clone();
        self.lib_loading = true;
        self.lib_items.clear();
        self.send(format!("LIB {rid} {kind}"));
    }

    pub fn open_playlist(&mut self, id: String, title: String, tx: &mut Tx) {
        let rid = self.next_req("yp");
        self.pending_pl_id = rid.clone();
        self.playlist_title = title;
        self.playlist_items.clear();
        self.playlist_loading = true;
        self.prev_page = self.page;
        self.page = Page::Playlist;
        self.send(format!("PLAYLIST {rid} {id}"));
        tx.instant();
    }

    pub fn play_card(&mut self, c: &VideoCard, tx: &mut Tx) {
        if c.kind == "playlist" {
            self.open_playlist(c.id.clone(), c.title.clone(), tx);
            return;
        }
        self.state.id = c.id.clone();
        self.state.title = c.title.clone();
        self.state.channel = c.channel.clone();
        self.state.thumb = c.thumb.clone();
        self.state.active = true;
        self.state.playing = true;
        self.state.loading = true;
        self.state.pos_ms = 0;
        self.state.got_at = Some(Instant::now());
        self.state.err.clear();
        if self.page != Page::Player { self.prev_page = self.page; }
        self.page = Page::Player;
        self.send(format!("PLAY {}", c.id));
        tx.instant();
    }

    pub fn open_shared(&mut self, text: &str, tx: &mut Tx) {
        self.prev_page = Page::Browse;
        self.page = Page::Player;
        self.state.active = true;
        self.state.playing = true;
        self.state.loading = true;
        self.send(format!("PLAY_URL {}", text.trim().replace('\n', " ")));
        tx.instant();
    }

    pub fn open_player(&mut self, tx: &mut Tx) {
        if self.page != Page::Player { self.prev_page = self.page; }
        self.page = Page::Player;
        tx.instant();
    }

    pub fn toggle_play(&mut self, tx: &mut Tx) {
        if !self.state.active { return; }
        self.state.pos_ms = self.state.live_pos_ms();
        self.state.got_at = Some(Instant::now());
        self.state.playing = !self.state.playing;
        self.send("TOGGLE".into());
        tx.instant();
    }

    pub fn close_video(&mut self, tx: &mut Tx) {
        self.state.active = false;
        self.state.playing = false;
        self.state.loading = false;
        self.send("CLOSE".into());
        self.page = Page::Browse;
        tx.instant();
    }

    pub fn seek_rel(&mut self, delta_ms: i64, tx: &mut Tx) {
        let next = (self.state.live_pos_ms() + delta_ms).max(0);
        self.state.pos_ms = if self.state.dur_ms > 0 { next.min(self.state.dur_ms) } else { next };
        self.state.got_at = Some(Instant::now());
        self.send(format!("SEEK_REL {delta_ms}"));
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
        let rid = self.next_req("ys");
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
                    self.search_suggestions.clear();
                    self.show_suggestions = false;
                    tx.instant();
                    return true;
                }
                false
            }
            Page::Playlist | Page::Player => { self.page = self.prev_page; tx.instant(); true }
            Page::Settings => { self.page = Page::Player; tx.instant(); true }
        }
    }

    pub fn poll(&mut self, shown: bool, tx: &mut Tx) -> bool {
        let mut changed = false;

        let cur_q = self.search_edit.text.trim().to_owned();
        if cur_q != self.search_query {
            if cur_q.is_empty() {
                self.search_query.clear();
                self.search_items.clear();
                self.search_suggestions.clear();
                self.show_suggestions = false;
                self.search_dirty_at = None;
                changed = true;
            } else if let Some(at) = self.search_dirty_at {
                if at.elapsed() >= Duration::from_millis(240) {
                    let rid = self.next_req("yg");
                    self.pending_suggest_id = rid.clone();
                    self.show_suggestions = true;
                    self.send(format!("SUGGEST {rid} {cur_q}"));
                    self.submit_search(tx);
                    changed = true;
                } else {
                    tx.wake_after_key(YT_SEARCH_DEBOUNCE, Duration::from_millis(240).saturating_sub(at.elapsed()));
                }
            } else {
                self.search_dirty_at = Some(Instant::now());
                tx.wake_after_key(YT_SEARCH_DEBOUNCE, Duration::from_millis(240));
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
                News::State(v, at) => parse_state(&v, at, &mut self.state, self.vol_drag.is_some()),
                News::Home(v) => self.home = parse_cards(&v),
                News::Subs(v) => self.subs = parse_cards(&v),
                News::Related(v) => self.related = parse_cards(&v),
                News::Answer(rid, v) => {
                    if rid == self.pending_search_id {
                        self.search_loading = false;
                        self.search_items = parse_cards(&v["items"]);
                    } else if rid == self.pending_suggest_id {
                        self.search_suggestions = v["suggestions"].as_array().into_iter().flatten()
                            .filter_map(|x| x.as_str().map(str::to_owned)).collect();
                    } else if rid == self.pending_lib_id {
                        self.lib_loading = false;
                        self.lib_items = parse_cards(&v["items"]);
                    } else if rid == self.pending_pl_id {
                        self.playlist_loading = false;
                        self.playlist_items = parse_cards(&v["items"]);
                    }
                }
                News::SponsorToast(msg) | News::Error(msg) => {
                    self.toast = Some((msg, Instant::now()));
                }
            }
        }

        let thumbs: Vec<(String, Vec<u8>)> = self.thumb_done.iter().flat_map(Receiver::try_iter).collect();
        if !thumbs.is_empty() && let Some(wake) = self.wake.clone() {
            let cache = self.images.get_or_insert_with(|| ImageCache::new(wake));
            for (url, bytes) in thumbs {
                if !bytes.is_empty() {
                    self.thumb_images.insert(url, cache.load(bytes));
                    changed = true;
                }
            }
        }

        if shown {
            self.warm_thumbs();
            if self.state.playing && self.state.active && self.page == Page::Player {
                tx.wake_after_key(YT_TICK, Duration::from_millis(300));
                changed = true;
            }
        }
        changed
    }
}

fn jstr(v: &Value) -> String { v.as_str().unwrap_or_default().to_owned() }

fn parse_cards(v: &Value) -> Vec<VideoCard> {
    v.as_array().into_iter().flatten().filter_map(|c| {
        let id = jstr(&c["id"]);
        if id.is_empty() { return None; }
        Some(VideoCard {
            id,
            title: jstr(&c["title"]),
            channel: jstr(&c["channel"]),
            views: jstr(&c["views"]),
            dur: jstr(&c["dur"]),
            thumb: jstr(&c["thumb"]),
            kind: jstr(&c["kind"]),
        })
    }).collect()
}

fn parse_state(v: &Value, at: Instant, st: &mut YtState, dragging_vol: bool) {
    let disp = jstr(&v["display"]);
    if !disp.is_empty() { st.display = disp; }
    st.active = v["active"] == true;
    st.playing = v["playing"] == true;
    st.loading = v["loading"] == true;
    st.id = jstr(&v["id"]);
    st.title = jstr(&v["title"]);
    st.channel = jstr(&v["channel"]);
    st.channel_id = jstr(&v["channel_id"]);
    st.thumb = jstr(&v["thumb"]);
    st.subscribed = v["subscribed"] == true;
    st.liked = v["liked"] == true;
    st.disliked = v["disliked"] == true;
    st.wl = v["wl"] == true;
    st.pos_ms = v["pos"].as_i64().unwrap_or(0);
    st.dur_ms = v["dur"].as_i64().unwrap_or(0);
    st.got_at = Some(at);
    if !dragging_vol {
        st.vol = v["vol"].as_i64().unwrap_or(st.vol);
        st.muted = v["muted"] == true;
    }
    st.quality = v["quality"].as_u64().unwrap_or(1440) as u32;
    st.height = v["height"].as_u64().unwrap_or(0) as u32;
    st.heights = v["heights"].as_array().into_iter().flatten().filter_map(|x| x.as_u64().map(|n| n as u32)).collect();
    st.speed = v["speed"].as_i64().unwrap_or(100);
    st.caption = v["caption"].as_i64().unwrap_or(-1);
    st.captions = v["captions"].as_array().into_iter().flatten().map(|c| Caption {
        lang: jstr(&c["lang"]),
        name: jstr(&c["name"]),
    }).collect();
    st.sb = v["sb"] != false;
    st.sponsor_count = v["sponsors"].as_array().map_or(0, Vec::len);
    st.chapters = v["chapters"].as_array().into_iter().flatten().map(|c| Chapter {
        title: jstr(&c["t"]),
        ms: c["ms"].as_i64().unwrap_or(0),
    }).collect();
    st.err = jstr(&v["err"]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn yt_state_parses_display_chapters_captions_and_sponsors() {
        let v = json!({
            "display": "acephos", "active": true, "playing": false, "loading": false,
            "id": "dQw4w9WgXcQ", "title": "Demo", "channel": "Chan",
            "pos": 45000, "dur": 120000, "vol": 72, "quality": 1440, "height": 1440,
            "heights": [2160, 1440, 1080], "speed": 125, "caption": 0,
            "captions": [{"lang": "en", "name": "English"}],
            "sb": true, "sponsors": [{"cat": "sponsor", "a": 10000, "b": 20000}],
            "chapters": [{"t": "Intro", "ms": 0}, {"t": "Main", "ms": 30000}]
        });
        let mut st = YtState::default();
        parse_state(&v, Instant::now(), &mut st, false);
        assert_eq!(st.display, "acephos");
        assert_eq!(st.height, 1440);
        assert_eq!(st.speed, 125);
        assert_eq!(st.sponsor_count, 1);
        assert_eq!(st.current_chapter(), Some("Main"));
    }
}
