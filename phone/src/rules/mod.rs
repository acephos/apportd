//! The rules and skills of both computers: read them, change them, and answer the changes the
//! agents propose. omace keeps everything; the phone shows what it has at once and asks for the rest.
//! What the messages mean is in `~/Projects/rules/APP.md`.

mod bell;
pub mod care;
mod diff;
mod edit;
mod kept;
mod md;
mod net;
mod view;

use super::*;
pub use edit::{Draft, Notes};
pub use view::{IC_RULES, pad_words, view};
use net::News;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// How long a request may stay without an answer before the page says so.
pub const PATIENCE: Duration = Duration::from_secs(45);
const TICK: WakeKey = WakeKey::new(0x7275_6c65);
const REST: WakeKey = WakeKey::new(0x7275_6c66);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind { Rule, Skill, Guide, Lock }

#[derive(Clone, PartialEq, Debug)]
pub struct Doc {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub about: String,
    /// What it does, or when it is used, in one sentence for the owner; and the group it belongs to.
    pub says: String,
    pub purpose: String,
    pub place: Vec<String>,
    pub agents: Vec<String>,
    pub by: String,
    pub edit: bool,
    pub main: String,
    pub rev: String,
    pub count: u64,
    pub changed: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Change {
    pub id: String,
    pub version: String,
    pub state: String,
    pub title: String,
    /// What will be different, in one sentence for the owner.
    pub says: String,
    pub why: String,
    pub own: bool,
    pub at: String,
    pub plus: u64,
    pub minus: u64,
    pub docs: Vec<String>,
    pub undo: bool,
    pub stopped: Option<String>,
    pub anyway: Option<String>,
    pub waits: Vec<String>,
}

impl Doc { pub fn gist(&self) -> &str { if self.says.is_empty() { &self.about } else { &self.says } } }
impl Change { pub fn gist(&self) -> &str { if self.says.is_empty() { &self.title } else { &self.says } } }

#[derive(Clone, PartialEq, Debug)]
pub struct File { pub path: String, pub size: u64, pub text: bool, pub rev: String }

pub struct Changed { pub doc: Option<String>, pub name: String, pub path: String, pub place: Vec<String>, pub before: Option<String>, pub after: Option<String>, pub text: bool }
pub struct Said { pub at: String, pub message: String, pub lines: Vec<(String, u64, String)> }

/// A change with everything it does.
pub struct Detail { pub change: Change, pub files: Vec<Changed>, pub tests: Vec<[String; 3]>, pub notes: Vec<Said> }

pub struct Version { pub rev: Option<String>, pub at: String, pub title: String, pub own: bool }

pub struct Hit { pub doc: String, pub path: String, pub line: usize, pub text: String }

#[derive(Clone, PartialEq, Debug)]
pub enum Page {
    List,
    /// The rules, or the skills, that are for one thing; `by` narrows it to those one app brings.
    Group { skills: bool, name: String, by: String },
    Text { doc: String, path: String },
    Files(String),
    Versions { doc: String, path: String },
    /// An earlier version, beside the text it was followed by.
    Old { doc: String, path: String, rev: String, title: String },
    Edit { doc: String, path: String },
    NewFile(String),
    Commit,
    Review(String),
    /// Words with an answer: ask for changes, or turn it down.
    Reply { id: String, no: bool },
    Search,
    Recent,
}

impl Page {
    /// The list a page scrolls, by the name the view gives it.
    fn list(&self) -> Option<&'static str> {
        Some(match self {
            Self::List => "rules_list",
            Self::Group { by, .. } => if by.is_empty() { "rules_group" } else { "rules_by" },
            Self::Text { .. } => "rules_text",
            Self::Files(_) => "rules_files",
            Self::Versions { .. } | Self::Recent => "rules_past",
            Self::Old { .. } => "rules_old",
            Self::Commit => "rules_commit",
            Self::Review(_) => "rules_review",
            Self::Search => "rules_hits",
            Self::Edit { .. } | Self::NewFile(_) | Self::Reply { .. } => return None,
        })
    }
}

/// What a request was for.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    Read { doc: String, path: String, on: Option<String> },
    Rev(String),
    Files(String),
    Versions(String, String),
    Find(String),
    Change(String, String),
    Commit(Vec<(String, String)>),
    Approve(String),
    Reply(String, bool),
    Undo(String),
}

impl Ask {
    /// Whether it does something, rather than fetch.
    fn acts(&self) -> bool { matches!(self, Self::Commit(_) | Self::Approve(_) | Self::Reply(..) | Self::Undo(_)) }
}

struct Waiting { id: String, ask: Ask, line: String, since: Instant }

/// Why something was refused, and the word that lets it go on anyway.
#[derive(Clone, PartialEq, Debug)]
pub struct Refusal { pub why: String, pub anyway: Option<String> }

pub struct Rules {
    out: Option<Sender<String>>,
    inbox: Option<Receiver<News>>,
    host: String,
    pub online: bool,
    /// Why omace has nothing to say about rules, if so.
    pub trouble: Option<String>,
    /// How many changes wait, as the home page heard.
    pub told: Option<usize>,
    pub docs: Vec<Doc>,
    hash: String,
    /// Whether the lists came from omace since the app started, not only from what was kept.
    pub fresh: bool,
    /// A change just made here, whose list has yet to come.
    pub coming: String,
    pub changes: Vec<Change>,
    /// Texts by the name of exactly that text; `None` when the phone has no copy.
    texts: RefCell<HashMap<String, Option<Rc<str>>>>,
    pub files: HashMap<String, Vec<File>>,
    /// The computers whose texts of a file differ, first the one that shows, with the names of those
    /// texts as far as known. Empty: the same everywhere.
    pub apart: HashMap<(String, String), Vec<(String, Option<String>)>>,
    pub details: HashMap<String, Rc<Detail>>,
    pub versions: HashMap<(String, String), Vec<Version>>,
    asked: Vec<Waiting>,
    /// Fetches that failed, until the page is opened again.
    pub failed: HashMap<Ask, String>,
    /// What was refused, by what was asked.
    pub refused: HashMap<Ask, Refusal>,
    me: String,
    next: u64,
    pub stack: Vec<Page>,
    pub drafts: Vec<Draft>,
    pub notes: HashMap<String, Notes>,
    /// The field on screen: a file, a message, a note, or a search.
    pub field: TextEdit,
    /// The line a note is being written to.
    pub noting: Option<edit::Spot>,
    pub message: TextEdit,
    pub hits: Rc<Vec<Hit>>,
    pub found: String,
    /// How far down each page under this one was.
    places: Vec<Option<rune::ScrollAnchor>>,
    /// What the search field held when a hit was opened from it.
    pub sought: String,
    pub bell: bell::Bell,
    /// Folded stretches that were opened: file, first line.
    pub unfolded: HashSet<(String, usize)>,
    /// The line a search led to.
    goal: Option<usize>,
    pub lit: Option<usize>,
    /// Which computer's text shows, where they differ.
    pub on: Option<String>,
    cache: RefCell<view::Cache>,
    disk: kept::Disk,
    unsaved: Option<Instant>,
    pub care: care::Care,
    /// The review a newer version came in for while it was on screen.
    pub newer: String,
    /// The changes that wait, as they came, so a review opens at once after a restart too.
    whole: HashMap<String, Value>,
    /// What is in the commit now under way.
    sent: Vec<Draft>,
}

impl Default for Rules {
    fn default() -> Self {
        use std::hash::{BuildHasher, Hasher};
        let disk = kept::Disk::new();
        let (hash, docs, changes, drafts, notes) = disk.load();
        let whole = disk.whole();
        let details = whole.iter().filter_map(|(id, v)| Some((id.clone(), Rc::new(detail(v)?)))).collect();
        Self {
            out: None, inbox: None, host: String::new(), online: true, trouble: None, told: Some(changes.iter().filter(|c| c.state == "waiting").count()), docs, hash, fresh: false, coming: String::new(), changes,
            texts: RefCell::default(), files: HashMap::new(), apart: HashMap::new(), details, versions: HashMap::new(),
            asked: Vec::new(), failed: HashMap::new(), refused: HashMap::new(),
            me: format!("{:x}", std::hash::RandomState::new().build_hasher().finish()), next: 0,
            stack: vec![Page::List], drafts, notes,
            field: TextEdit::new(""), noting: None, message: TextEdit::new(""), hits: Rc::default(), found: String::new(), sought: String::new(), places: Vec::new(), bell: bell::Bell::default(),
            unfolded: HashSet::new(), goal: None, lit: None, on: None, cache: RefCell::default(), disk, unsaved: None, care: care::Care::default(), newer: String::new(), whole, sent: Vec::new(),
        }
    }
}

impl Rules {
    /// Starts the line to the computer, once there is something to show or a change waits.
    pub fn connect(&mut self, host: &str, wake: Waker) {
        if host.is_empty() || (self.out.is_some() && self.host == host) { return; }
        if !self.host.is_empty() && self.host != host { self.fresh = false; }
        let ((out, commands), (news, inbox)) = (channel(), channel());
        (self.out, self.inbox, self.host) = (Some(out), Some(inbox), host.to_owned());
        let host = host.to_owned();
        std::thread::spawn(move || net::run(host, commands, news, wake));
    }

    /// What the home page's line learned about the computer, before this one is open or has noticed.
    pub fn reached(&mut self, yes: bool) { if !yes || self.out.is_none() { self.online = yes; } }

    pub fn front(&mut self, front: bool) {
        if let Some(out) = &self.out { let _ = out.send(if front { lane::FRONT } else { lane::BACK }.to_owned()); }
        if !front { self.save_now(); }
    }

    pub fn page(&self) -> &Page { self.stack.last().unwrap_or(&Page::List) }
    pub fn doc(&self, id: &str) -> Option<&Doc> { self.docs.iter().find(|d| d.id == id) }
    pub fn change(&self, id: &str) -> Option<&Change> { self.changes.iter().find(|c| c.id == id) }
    pub fn waiting(&self) -> impl Iterator<Item = &Change> { self.changes.iter().filter(|c| c.state == "waiting") }
    pub fn asking(&self, ask: &Ask) -> bool { self.asked.iter().any(|w| w.ask == *ask) }
    pub fn acting(&self) -> bool { self.asked.iter().any(|w| w.ask.acts()) }

    /// The text named `rev`, from memory or the phone's own copy.
    pub fn text(&self, rev: &str) -> Option<Rc<str>> {
        self.texts.borrow_mut().entry(rev.to_owned()).or_insert_with(|| self.disk.text(rev).map(Rc::from)).clone()
    }

    fn keep_text(&mut self, rev: &str, text: &str) {
        let mut texts = self.texts.borrow_mut();
        if texts.values().flatten().map(|t| t.len()).sum::<usize>() > 12 << 20 { texts.clear(); }
        texts.insert(rev.to_owned(), Some(Rc::from(text)));
        self.disk.keep_text(rev, text);
    }

    /// The name of a file's present text, as far as the phone knows.
    pub fn rev(&self, doc: &str, path: &str) -> Option<String> {
        if let Some(on) = &self.on && let Some(at) = self.apart.get(&(doc.to_owned(), path.to_owned())) { return at.iter().find(|a| a.0 == *on)?.1.clone(); }
        let d = self.doc(doc)?;
        if path == d.main { return Some(d.rev.clone()); }
        self.files.get(doc)?.iter().find(|f| f.path == path).map(|f| f.rev.clone())
    }

    fn send(&mut self, ask: Ask, request: &Value) {
        if self.asking(&ask) { return; }
        self.next += 1;
        let id = format!("{}-{}", self.me, self.next);
        let line = format!("Q {id} {request}");
        if let Some(out) = &self.out { let _ = out.send(line.clone()); }
        self.asked.push(Waiting { id, ask, line, since: Instant::now() });
    }

    fn fetch(&mut self, ask: Ask) {
        if self.failed.contains_key(&ask) || self.asking(&ask) { return; }
        let request = match &ask {
            Ask::Read { doc, path, on } => match on { Some(on) => json!({"read": doc, "path": path, "on": on}), None => json!({"read": doc, "path": path}) },
            Ask::Rev(rev) => json!({"read": rev}),
            Ask::Files(doc) => json!({"files": doc}),
            Ask::Versions(doc, path) => json!({"versions": doc, "path": path}),
            Ask::Find(words) => json!({"find": words}),
            Ask::Change(id, _) => json!({"change": id}),
            _ => return,
        };
        self.send(ask, &request);
    }

    /// Asks for what the page on screen lacks. Everything it already has shows meanwhile.
    fn want(&mut self) {
        match self.page().clone() {
            Page::List | Page::Group { .. } | Page::Recent | Page::Commit | Page::NewFile(_) => {}
            Page::Text { doc, path } => self.want_text(&doc, &path),
            Page::Edit { doc, path } => if !self.drafts.iter().any(|d| d.is(&doc, &path)) { self.want_text(&doc, &path); },
            Page::Files(doc) => self.want_files(&doc),
            Page::Versions { doc, path } => if !self.versions.contains_key(&(doc.clone(), path.clone())) { self.fetch(Ask::Versions(doc, path)); },
            Page::Old { doc, path, rev, .. } => { if self.text(&rev).is_none() { self.fetch(Ask::Rev(rev)); } self.want_text(&doc, &path); }
            Page::Review(id) | Page::Reply { id, .. } => self.want_change(&id),
            Page::Search => {}
        }
        // What the owner is likely to open next.
        if self.fresh && self.asked.is_empty() {
            let waiting = self.waiting().map(|c| c.id.clone()).collect::<Vec<_>>();
            for id in waiting { self.want_change(&id); }
            let ours: Vec<String> = self.docs.iter().filter(|d| d.edit).map(|d| d.rev.clone()).collect();
            for rev in ours { if self.text(&rev).is_none() { self.fetch(Ask::Rev(rev)); } }
        }
    }

    fn want_files(&mut self, doc: &str) {
        if !self.files.contains_key(doc) && self.doc(doc).is_some() { self.fetch(Ask::Files(doc.to_owned())); }
    }

    fn want_text(&mut self, doc: &str, path: &str) {
        let Some((main, both, many)) = self.doc(doc).map(|d| (d.main == path, !d.edit && d.place.len() > 1, d.count > 1)) else { return };
        if !main || many { self.want_files(doc); }
        match self.rev(doc, path) {
            Some(rev) if self.text(&rev).is_some() => {}
            Some(rev) => self.fetch(Ask::Rev(rev)),
            None if main => self.fetch(Ask::Read { doc: doc.into(), path: path.into(), on: None }),
            None => {}
        }
        // A file its app updates by itself can differ between the computers: only a read by place says so.
        if both && !self.apart.contains_key(&(doc.to_owned(), path.to_owned())) { self.fetch(Ask::Read { doc: doc.into(), path: path.into(), on: None }); }
        if self.on.is_some() && self.rev(doc, path).is_none() { self.fetch(Ask::Read { doc: doc.into(), path: path.into(), on: self.on.clone() }); }
    }

    fn want_change(&mut self, id: &str) {
        let Some(c) = self.change(id) else { return };
        let version = format!("{} {}", c.version, c.state);
        if self.details.get(id).is_none_or(|d| format!("{} {}", d.change.version, d.change.state) != version) { self.fetch(Ask::Change(id.to_owned(), version)); }
    }

    pub fn open(&mut self, page: Page, tx: &mut Tx) {
        // Where the page being left stands, for the way back to it.
        let depth = self.stack.len();
        self.places.truncate(depth);
        self.places.resize(depth, None);
        if let Some(list) = self.page().list() {
            tx.read_anchors(format!("{list}/rows"), 1, move |s: &mut Apportd, at, tx| {
                if let (Some(place), Some(at)) = (s.rules.places.get_mut(depth - 1), at.into_iter().next()) { *place = Some(at); }
                tx.live_only();
            });
        }
        self.leave_field(tx);
        (self.lit, self.goal, self.on) = (None, None, None);
        self.newer.clear();
        self.failed.clear();
        if let Page::Reply { id, .. } = &page { self.field = TextEdit::new(self.notes.get(id).map_or("", |n| n.message.as_str())); }
        if matches!(page, Page::NewFile(_)) { self.field = TextEdit::new(""); }
        if page == Page::Search { self.sought.clear(); }
        self.stack.push(page);
        self.start_page(tx);
    }

    fn start_page(&mut self, tx: &mut Tx) {
        match self.page().clone() {
            Page::Edit { doc, path } => {
                self.start_edit(&doc, &path);
                if self.field.text.is_empty() && self.drafts.iter().any(|d| d.is(&doc, &path)) { tx.focus_when_shown("rules_field", false); }
            }
            // Coming back from a hit, the search is as it was left.
            Page::Search => {
                self.field = TextEdit::new(self.sought.as_str());
                if self.sought.is_empty() {
                    (self.found, self.hits) = (String::new(), Rc::default());
                    self.fetch(Ask::Find(String::new()));
                    tx.focus_when_shown("rules_search", false);
                }
            }
            Page::Reply { .. } => tx.focus_when_shown("rules_reply", false),
            Page::NewFile(_) => tx.focus_when_shown("rules_path", false),
            _ => {}
        }
        self.want();
        self.stepped(tx);
        tx.instant();
    }

    /// One page back; false when there is none.
    pub fn back(&mut self, tx: &mut Tx) -> bool {
        if self.noting.take().is_some() { self.stepped(tx); tx.instant(); return true; }
        if self.stack.len() < 2 { return false; }
        self.leave_field(tx);
        self.stack.pop();
        (self.lit, self.goal) = (None, None);
        self.refused.clear();
        self.start_page(tx);
        let place = self.places.get(self.stack.len() - 1).cloned().flatten();
        if let (Some(list), Some(at)) = (self.page().list(), place) { tx.scroll_to_anchor(rune::ScrollAnchor::new(format!("{list}/{}", at.key), at.local_offset)); }
        true
    }

    /// Opens a document at a line.
    pub fn open_at(&mut self, doc: String, path: String, line: usize, tx: &mut Tx) {
        self.open(Page::Text { doc, path }, tx);
        self.goal = Some(line);
    }

    /// From a notification or the home page: a change, on top of the list.
    pub fn show_change(&mut self, id: &str, tx: &mut Tx) {
        if self.page() == &Page::Review(id.to_owned()) { return; }
        self.leave_field(tx);
        self.noting = None;
        self.stack.truncate(1);
        self.open(Page::Review(id.to_owned()), tx);
    }

    pub fn try_again(&mut self, tx: &mut Tx) {
        self.failed.clear();
        self.want();
        tx.instant();
    }

    pub fn poll(&mut self, shown: bool, tx: &mut Tx) -> bool {
        let mut changed = false;
        for news in self.inbox.iter().flat_map(Receiver::try_iter).collect::<Vec<_>>() {
            changed = true;
            match news {
                News::Up => {
                    self.online = true;
                    let Some(out) = &self.out else { continue };
                    let _ = out.send(format!("R {}", if self.docs.is_empty() { "-" } else { self.hash.as_str() }));
                    // An answer that was on its way when the line broke is asked for again; nothing happens twice.
                    for w in &self.asked { let _ = out.send(w.line.clone()); }
                }
                News::Down => self.online = false,
                News::Trouble(why) => self.trouble = Some(why),
                News::Docs(hash, list) => {
                    (self.online, self.trouble) = (true, None);
                    if let Some(list) = list { self.take_docs(hash, &list); }
                }
                News::Changes(list) => self.take_changes(&list),
                News::Answer(id, answer) => self.take(&id, &answer, tx),
            }
        }
        if let Some(late) = self.asked.iter().position(|w| w.since.elapsed() > PATIENCE) {
            let w = self.asked.remove(late);
            let why = "No answer from omace. Nothing you wrote is lost.".to_owned();
            if w.ask.acts() { self.refused.insert(w.ask, Refusal { why, anyway: None }); } else { self.failed.insert(w.ask, why); }
            changed = true;
        }
        if shown {
            if self.page() == &Page::List { changed |= self.bell.look(); }
            changed |= self.look_for(tx);
            self.follow_field(tx);
            if changed { self.want(); }
            changed |= self.reach_goal(tx);
            // Last, when everything that came is taken in: the next tap meets what is drawn from this.
            let (offer, now) = (self.offer(), Instant::now());
            changed |= self.care.see(offer, now);
            let was = self.care.dim();
            if let Some(left) = self.care.left(now) { tx.wake_after_key(REST, left); }
            changed |= was != self.care.dim();
        }
        if self.unsaved.is_some_and(|at| at.elapsed() >= edit::REST) { self.save_now(); }
        if !self.asked.is_empty() || self.unsaved.is_some() { tx.wake_after_key(TICK, if self.unsaved.is_some() { edit::REST } else { Duration::from_secs(5) }); }
        changed
    }

    fn take_docs(&mut self, hash: String, list: &Value) {
        let docs: Vec<Doc> = list.as_array().into_iter().flatten().filter_map(doc).collect();
        // A document whose files changed: what was known of them is over.
        let same: HashSet<&str> = docs.iter().filter(|d| self.doc(&d.id).is_some_and(|o| o.rev == d.rev && o.changed == d.changed && o.count == d.count)).map(|d| d.id.as_str()).collect();
        self.files.retain(|id, _| same.contains(id.as_str()));
        self.versions.retain(|k, _| same.contains(k.0.as_str()));
        self.apart.retain(|k, _| same.contains(k.0.as_str()));
        self.disk.keep("docs", &format!("{hash}\n{list}"));
        (self.docs, self.hash) = (docs, hash);
        self.settle_drafts();
    }

    fn take_changes(&mut self, list: &Value) {
        self.fresh = true;
        self.changes = list.as_array().into_iter().flatten().filter_map(change).collect();
        self.disk.keep("changes", &list.to_string());
        let open: HashSet<&str> = self.changes.iter().filter(|c| matches!(c.state.as_str(), "waiting" | "asked" | "stopped")).map(|c| c.id.as_str()).collect();
        self.notes.retain(|id, n| open.contains(id.as_str()) && !n.is_empty());
        let waiting: HashSet<String> = self.waiting().map(|c| c.id.clone()).collect();
        if self.whole.keys().any(|id| !waiting.contains(id)) { self.whole.retain(|id, _| waiting.contains(id)); self.keep_whole(); }
        self.save_soon();
    }

    /// Shows an answer, and what follows from it.
    fn take(&mut self, id: &str, answer: &Value, tx: &mut Tx) {
        let Some(at) = self.asked.iter().position(|w| w.id == id) else { return };
        let ask = self.asked.remove(at).ask;
        if answer["ok"] != true {
            let why = word(answer, "why");
            if ask.acts() {
                tx.haptic(Haptic::Impact(ImpactStrength::Medium));
                self.refused.insert(ask, Refusal { why, anyway: answer["anyway"].as_str().map(str::to_owned) });
            } else { self.failed.insert(ask, why); }
            return;
        }
        match ask {
            Ask::Read { doc, path, on } => {
                let (rev, text) = (word(answer, "rev"), word(answer, "text"));
                self.keep_text(&rev, &text);
                let at = self.apart.entry((doc, path)).or_insert_with(|| list(&answer["where"]).into_iter().map(|h| (h, None)).collect());
                if let Some(a) = at.iter_mut().find(|a| on.as_ref().is_none_or(|on| a.0 == *on)) { a.1 = Some(rev); }
            }
            Ask::Rev(rev) => self.keep_text(&rev, answer["text"].as_str().unwrap_or_default()),
            Ask::Files(doc) => { self.files.insert(doc, answer["files"].as_array().into_iter().flatten().map(file).collect()); }
            Ask::Versions(doc, path) => {
                let list = answer["versions"].as_array().into_iter().flatten().map(|v| Version { rev: v["rev"].as_str().map(str::to_owned), at: word(v, "at"), title: word(v, "title"), own: v["from"] == "owner" });
                self.versions.insert((doc, path), list.collect());
            }
            Ask::Find(words) => if !words.is_empty() && matches!(self.page(), Page::Search) {
                let hit = |h: &Value| Hit { doc: word(h, "doc"), path: word(h, "path"), line: h["line"].as_u64().unwrap_or(0) as usize, text: word(h, "text") };
                (self.hits, self.found) = (Rc::new(answer["hits"].as_array().into_iter().flatten().map(hit).collect()), words);
            },
            Ask::Change(id, _) => if let Some(d) = detail(answer) {
                self.follow_version(&id, &d);
                if d.change.state == "waiting" { self.whole.insert(id.clone(), answer.clone()); self.keep_whole(); }
                self.details.insert(id, Rc::new(d));
            },
            Ask::Commit(_) => {
                self.committed();
                let id = word(answer, "id");
                self.coming = id.clone();
                // Shows where it landed, unless the owner has gone on to something else.
                if self.page() == &Page::Commit {
                    self.stack.pop();
                    while matches!(self.page(), Page::Edit { .. } | Page::NewFile(_)) { self.stack.pop(); }
                    self.open(Page::Review(id), tx);
                }
                tx.haptic(Haptic::Impact(ImpactStrength::Medium));
            }
            Ask::Reply(id, no) => {
                self.notes.remove(&id);
                self.save_now();
                self.said(&id, if no { "declined" } else { "asked" });
                if matches!(self.page(), Page::Reply { .. }) { self.stack.pop(); self.leave_field(tx); }
            }
            Ask::Approve(id) => self.said(&id, "approved"),
            Ask::Undo(_) => {}
        }
        tx.instant();
    }

    fn keep_whole(&self) { self.disk.keep("whole", &json!(self.whole).to_string()); }

    /// What an answer means for a change, until the list says it too.
    fn said(&mut self, id: &str, state: &str) {
        if let Some(c) = self.changes.iter_mut().find(|c| c.id == id && c.state == "waiting") { state.clone_into(&mut c.state); }
    }

    fn look_for(&mut self, _tx: &mut Tx) -> bool {
        if !matches!(self.page(), Page::Search) { return false; }
        let words = self.field.text.trim().to_owned();
        if words.is_empty() {
            let had = !self.found.is_empty();
            (self.found, self.hits) = (String::new(), Rc::default());
            return had;
        }
        // One search at a time; the newest words go out when the one before is back.
        if words != self.found && !self.asked.iter().any(|w| matches!(&w.ask, Ask::Find(f) if !f.is_empty())) { self.fetch(Ask::Find(words)); }
        false
    }

    /// Scrolls to the line a search led to, once its text is there.
    fn reach_goal(&mut self, tx: &mut Tx) -> bool {
        let (Some(line), Page::Text { doc, path }) = (self.goal, self.page().clone()) else { return false };
        let Some(text) = self.rev(&doc, &path).and_then(|r| self.text(&r)) else { return false };
        self.goal = None;
        let key = self.row_of(&path, &text, line);
        self.lit = Some(key);
        tx.scroll_center_in_instant("rules_text", format!("r{key}"));
        true
    }

    /// Everything the buttons that decide stand for on this page. Two offers that differ are two questions.
    fn offer(&self) -> String {
        match self.page() {
            Page::Review(id) if self.noting.is_some() || !self.details.contains_key(id) => String::new(),
            Page::Review(id) => format!("{:?} {:?} {:?} {:?}", self.change(id).map(|c| (&c.id, &c.state, &c.version, &c.stopped, &c.anyway, c.undo)),
                self.details.get(id).map(|d| &d.change.version), self.refused.get(&Ask::Approve(id.clone())), self.refused.get(&Ask::Undo(id.clone()))),
            Page::Reply { id, no } => format!("{id} {no} {:?} {:?} {:?}", self.change(id).map(|c| (&c.state, &c.version)), self.details.get(id).map(|d| &d.change.version), self.refused.get(&Ask::Reply(id.clone(), *no))),
            Page::Commit => format!("{:?} {:?}", self.commit_ask(), self.commit_refused()),
            _ => String::new(),
        }
    }

    /// After a step of the owner's own: the buttons that show now are new to them.
    pub fn stepped(&mut self, tx: &mut Tx) {
        let now = Instant::now();
        self.care.opened(self.offer(), now);
        if let Some(left) = self.care.left(now) { tx.wake_after_key(REST, left); }
    }

    /// Whether this tap was meant for what the button stands for now. Asked first by everything that decides.
    pub fn meant(&mut self, tx: &mut Tx) -> bool {
        let now = Instant::now();
        self.care.see(self.offer(), now);
        let yes = self.care.tap(now);
        if let Some(left) = self.care.left(now) { tx.wake_after_key(REST, left); tx.instant(); }
        yes
    }

    /// Yes to exactly what the button was drawn with: this version, and past these reasons if it said so.
    pub fn approve(&mut self, id: &str, version: &str, anyway: Option<&str>, tx: &mut Tx) {
        if !self.meant(tx) { return; }
        let ask = Ask::Approve(id.to_owned());
        let mut request = json!({"approve": id, "version": version});
        if let Some(token) = anyway { request["anyway"] = token.into(); }
        self.refused.remove(&ask);
        self.send(ask, &request);
        tx.instant();
    }

    pub fn undo(&mut self, id: &str, tx: &mut Tx) {
        if !self.meant(tx) || !self.change(id).is_some_and(|c| c.undo) { return; }
        let ask = Ask::Undo(id.to_owned());
        self.refused.remove(&ask);
        self.send(ask, &json!({"undo": id}));
        tx.instant();
    }
}

fn word(v: &Value, k: &str) -> String { v[k].as_str().unwrap_or_default().to_owned() }
fn list(v: &Value) -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect() }

fn doc(v: &Value) -> Option<Doc> {
    let kind = match v["kind"].as_str()? { "rule" => Kind::Rule, "skill" => Kind::Skill, "guide" => Kind::Guide, "lock" => Kind::Lock, _ => return None };
    Some(Doc {
        id: v["id"].as_str()?.to_owned(), kind, name: word(v, "name"), about: word(v, "about"), says: word(v, "says"), purpose: word(v, "for"), place: list(&v["where"]), agents: list(&v["agents"]), by: word(v, "by"),
        edit: v["edit"] == true, main: word(v, "main"), rev: word(v, "rev"), count: v["count"].as_u64().unwrap_or(1), changed: word(v, "changed"),
    })
}

fn change(v: &Value) -> Option<Change> {
    Some(Change {
        id: v["id"].as_str()?.to_owned(), version: word(v, "version"), state: v["state"].as_str()?.to_owned(), title: word(v, "title"), says: word(v, "says"), why: word(v, "why"), own: v["from"] == "owner",
        at: word(v, "at"), plus: v["plus"].as_u64().unwrap_or(0), minus: v["minus"].as_u64().unwrap_or(0), docs: list(&v["docs"]), undo: v["undo"] == true,
        stopped: v["stopped"].as_str().map(str::to_owned), anyway: v["anyway"].as_str().map(str::to_owned), waits: list(&v["waits"]),
    })
}

fn file(v: &Value) -> File { File { path: word(v, "path"), size: v["size"].as_u64().unwrap_or(0), text: v["text"] == true, rev: word(v, "rev") } }

fn detail(v: &Value) -> Option<Detail> {
    let side = |f: &Value, k: &str| f[k].as_str().map(str::to_owned);
    Some(Detail {
        change: change(v)?,
        files: v["files"].as_array().into_iter().flatten().map(|f| Changed {
            doc: side(f, "doc"), name: word(f, "name"), path: word(f, "path"), place: list(&f["where"]), before: side(f, "before"), after: side(f, "after"), text: f["text"] != false,
        }).collect(),
        tests: v["tests"].as_array().into_iter().flatten().map(|t| [word(t, "job"), word(t, "old"), word(t, "new")]).collect(),
        notes: v["notes"].as_array().into_iter().flatten().map(|n| Said {
            at: word(n, "at"), message: word(n, "message"),
            lines: n["lines"].as_array().into_iter().flatten().map(|l| (word(l, "path"), l["line"].as_u64().unwrap_or(0), word(l, "text"))).collect(),
        }).collect(),
    })
}
