//! The Rules pages.

use super::diff::{Row, Side};
use super::md::{Block, Rich};
use super::*;
use crate::ui::*;
use rune::{Autocapitalize, GrowthSpec, Icon, KeyboardDismissMode, Link, ScrollSpec, Span, Spring, icon, text_input};
use std::borrow::Cow;

static IC_SEARCH: Icon = Icon { name: "rules-search", view: 256.0, body: r##"<circle cx="112" cy="112" r="68" fill="none" stroke="currentColor" stroke-width="22"/><path d="M162,162 L216,216" stroke="currentColor" stroke-width="22" stroke-linecap="round"/>"## };
static IC_PEN: Icon = Icon { name: "rules-pen", view: 256.0, body: r##"<path d="M48,208 L56,164 L168,52 Q180,40 192,52 L204,64 Q216,76 204,88 L92,200 Z M150,70 L186,106" fill="none" stroke="currentColor" stroke-width="20" stroke-linejoin="round" stroke-linecap="round"/>"## };
static IC_UNDO: Icon = Icon { name: "rules-undo", view: 256.0, body: r##"<path d="M84,56 L40,100 L84,144 M40,100 L156,100 A48,48 0 0,1 156,196 L108,196" fill="none" stroke="currentColor" stroke-width="22" stroke-linejoin="round" stroke-linecap="round"/>"## };
static IC_REDO: Icon = Icon { name: "rules-redo", view: 256.0, body: r##"<path d="M172,56 L216,100 L172,144 M216,100 L100,100 A48,48 0 0,0 100,196 L148,196" fill="none" stroke="currentColor" stroke-width="22" stroke-linejoin="round" stroke-linecap="round"/>"## };
pub static IC_RULES: Icon = Icon { name: "app-rules", view: 256.0, body: r##"<path d="M128,72 C104,50 70,46 34,50 L34,196 C70,192 104,196 128,216 C152,196 186,192 222,196 L222,50 C186,46 152,50 128,72 Z M128,72 L128,214" fill="none" stroke="currentColor" stroke-width="20" stroke-linecap="round" stroke-linejoin="round"/>"## };

const BAR: f32 = 52.0;
const CODE: f32 = 12.5;
const CODE_LINE: f32 = 18.0;

/// Texts and changes made ready to draw, by the name of what they are made from.
#[derive(Default)]
pub struct Cache {
    blocks: HashMap<String, Rc<Vec<Block>>>,
    lines: HashMap<String, Rc<(Vec<String>, usize)>>,
    diffs: HashMap<(String, String), Rc<Vec<Row>>>,
}

fn hair() -> Color { Color::srgb(0x232329) }
fn code_fill() -> Color { Color::srgb(0x26262b) }
/// Words in code type.
fn mono(t: String, size: f32, lh: f32) -> El { let all = Span::new(0, t.len()).mono(); text(t).font(TextStyle::new(size, 400.0).lh(lh)).spans(vec![all]) }
fn prose() -> TextStyle { TextStyle::new(16.0, 400.0).lh(24.0) }
fn soft() -> TextStyle { TextStyle::new(13.5, 500.0).lh(19.0) }

fn markdown(path: &str) -> bool { path.ends_with(".md") || path.ends_with(".markdown") }

// ---------------------------------------------------------------- words

/// "omace and acephos", or what stands for both.
fn places(at: &[String]) -> String { if at.len() > 1 { "Both computers".into() } else { at.first().cloned().unwrap_or_default() } }

fn joined(names: &[String]) -> String {
    match names { [] => String::new(), [one] => one.clone(), [most @ .., last] => format!("{} and {last}", most.join(", ")) }
}

fn keeper(d: &Doc) -> String {
    if d.edit { "Yours to change".into() } else if d.by.starts_with("built") { "Built from your rules".into() } else if d.by.starts_with("the ") { format!("Kept in {}", d.by) } else { format!("Updated by {}", d.by) }
}

/// Seconds since 1970 of `2026-12-23T06:54:24Z`.
fn seconds(at: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| at.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let y = if m <= 2 { y - 1 } else { y };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * ((m + 9) % 12) + 2) / 5 + d - 1 - 719_468;
    Some(days * 86400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?)
}

fn ago(at: &str) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    ago_from(at, now)
}

fn ago_from(at: &str, now: i64) -> String {
    let Some(then) = seconds(at) else { return String::new() };
    let some = |n: i64, unit: &str| format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" });
    match (now - then).max(0) {
        s if s < 60 => "just now".into(),
        s if s < 3600 => format!("{} min ago", s / 60),
        s if s < 86400 => some(s / 3600, "hour"),
        s if s < 30 * 86400 => some(s / 86400, "day"),
        _ => {
            const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
            let month = at.get(5..7).and_then(|m| m.parse::<usize>().ok()).and_then(|m| MONTHS.get(m.wrapping_sub(1))).copied().unwrap_or_default();
            format!("{} {month} {}", at.get(8..10).unwrap_or_default().trim_start_matches('0'), at.get(..4).unwrap_or_default())
        }
    }
}

fn size_words(n: u64) -> String { if n < 1000 { format!("{n} bytes") } else { format!("{} KB", n.div_ceil(1000)) } }
fn count_words(n: usize, one: &str) -> String { format!("{n} {one}{}", if n == 1 { "" } else { "s" }) }

/// What became of a change, in one sentence.
fn outcome(c: &Change, at: &[String]) -> String {
    let at = if at.is_empty() { "your computers".to_owned() } else { joined(at) };
    let there: Vec<String> = ["omace", "acephos"].iter().filter(|h| !c.waits.iter().any(|w| w == *h)).map(|h| (*h).to_owned()).collect();
    match c.state.as_str() {
        "waiting" if c.own => "Your own commit was cut off before it went in. Look at it and approve it again.".into(),
        "waiting" => "Waiting for you".into(),
        "approved" if c.own => "Committed. It is being put in place.".into(),
        "approved" => "Approved. It is being put in place.".into(),
        "applied" => format!("In place on {at}"),
        "partly" => format!("In place on {}. {} is away and gets it when it is back.", joined(&there), joined(&c.waits)),
        "asked" => c.stopped.clone().unwrap_or_else(|| "You asked for changes. A new version is being made.".into()),
        "declined" => "You turned this down".into(),
        "undone" => "Undone".into(),
        "stopped" => c.stopped.clone().unwrap_or_else(|| "It could not be put in place".into()),
        other => other.to_owned(),
    }
}

/// The words under the pad on the home page.
pub fn pad_words(s: &Apportd) -> String {
    match (s.rules.told.unwrap_or(0), s.rules.drafts.len()) {
        (0, 0) => "For all agents".into(),
        (0, n) => format!("{} to commit", count_words(n, "file")),
        (1, _) => "1 waits for your yes".into(),
        (n, _) => format!("{n} wait for your yes"),
    }
}

// ---------------------------------------------------------------- parts

fn go(key: impl Into<String>, name: impl Into<String>, page: Page) -> El {
    press_on::<Apportd>(key, name, move |s: &mut Apportd, tx: &mut Tx| s.rules.open(page.clone(), tx))
}

fn bar(name: &str, w: f32, right: Vec<El>, room: f32) -> El {
    row().w(w).h(BAR).items_center().gap(10.0)
        .child(glyph_on::<Apportd>(0, "rules_back", "Back", &icons::LEFT, (BAR, BAR), |s, tx| if !s.rules.back(tx) { s.route = Route::Home; tx.instant(); }))
        .child(text(name.to_owned()).font(if name.chars().count() as f32 * 11.8 > w - BAR - 10.0 - if right.is_empty() { 0.0 } else { room + 10.0 } { TextStyle::new(17.5, 600.0).lh(23.0) } else { TextStyle::new(21.0, 600.0).lh(27.0) }).color(ink()).w(w - BAR - 10.0 - if right.is_empty() { 0.0 } else { room + 10.0 }).truncate())
        .children(right)
}

fn tool(key: &'static str, name: &str, i: &'static Icon, f: impl Fn(&mut Apportd, &mut Tx) + 'static) -> El { glyph_on::<Apportd>(0, key, name, i, (BAR, BAR), f) }

fn strong(key: &'static str, name: &str, w: f32, on: bool, f: impl Fn(&mut Apportd, &mut Tx) + 'static) -> El { plain_on::<Apportd>(key, name, (w, BAR), on, f) }

fn section(name: impl Into<String>) -> El { text(name.into()).font(TextStyle::new(13.0, 600.0).lh(17.0)).color(dim()) }

fn panel(w: f32) -> El { col().w(w).px(16.0).py(14.0).gap(6.0).radius(20.0).continuous_corners().fill(card()) }

fn pages(head: El, content: El, foot: Option<El>, w: f32, h: f32) -> El {
    // What a refusal says may be long, so the foot takes what it needs and the page the rest.
    let content = if foot.is_some() { content.w(w).h(1.0).grow(1.0) } else { content.w(w).h(h - BAR - GAP) };
    col().w(w).h(h).gap(GAP).child(head).child(content).children(foot)
}

/// A long list that builds only what is on screen.
fn long(key: &str, w: f32, count: usize, guess: f32, build: impl Fn(&Apportd, usize) -> El + 'static) -> El {
    col().key(key.to_owned()).scroll(ScrollSpec::default()).keyboard_dismiss_mode(KeyboardDismissMode::OnDrag).child(
        col().key("rows").w(w).growth(GrowthSpec { spring: Spring::NONE, ..GrowthSpec::default() }).virtual_rows(count, guess, |_: &Apportd, i| Cow::Owned(format!("r{i}")), build))
}

/// What shows while a page has nothing yet, or when it can't have it.
fn wait(s: &Rules, ask: Option<&Ask>, w: f32) -> El {
    let failed = ask.and_then(|a| s.failed.get(a));
    let words = failed.cloned().or_else(|| s.trouble.clone()).unwrap_or_else(|| if s.online { "Loading".into() } else { "Can't reach omace. It shows as soon as it answers.".into() });
    let again = failed.is_some();
    col().w(w).pt(90.0).gap(16.0).items_center().child(centred(body(words, dim()), (w - 40.0).min(320.0)))
        .children(again.then(|| strong("rules_again", "Try again", 150.0, false, |s, tx| s.rules.try_again(tx))))
}

/// A line at the top of a page when omace is away or silent.
fn stale(s: &Rules, w: f32) -> Option<El> {
    let words = match (&s.trouble, s.online) { (Some(why), _) => why.clone(), (_, false) => "Can't reach omace. This is what the phone last saw.".into(), _ => return None };
    Some(small(words, orange()).w(w).wrap().px(4.0).pb(10.0))
}

/// Says why a tap did nothing: what the button stands for had just changed.
fn look_first(s: &Rules, w: f32) -> Option<El> {
    s.care.hasty.then(|| text("This just changed. Look at it, then tap again.").font(soft()).color(ink()).w(w).wrap().px(4.0))
}

fn refusal(r: &Refusal, w: f32) -> El {
    col().w(w).px(16.0).py(14.0).radius(20.0).continuous_corners().fill(card()).border(1.5, orange())
        .children(r.why.lines().filter(|l| !l.trim().is_empty()).map(|l| body(l.to_owned(), ink()).w(w - 32.0).wrap()))
}

fn field(s: &Rules, key: &'static str, name: &str, hint: &str, w: f32, h: f32) -> El {
    text_input(&s.field, prose()).wrap_anywhere().key(key).label(name.to_owned()).placeholder(hint.to_owned(), dim()).color(ink()).w(w).h(h).px(16.0).py(14.0)
        .radius(20.0).continuous_corners().fill(raised()).return_inserts_newline(true).on_edit(|s: &mut Apportd| &mut s.rules.field)
}

// ---------------------------------------------------------------- the list

enum Item { Say, Review(String), Asked(String), Bell, Drafts, Find, Groups(bool), Recent, Space(f32) }

/// The order groups come in; one this app has never heard of goes before the last.
const ORDER: [&str; 8] = ["How agents answer you", "How work gets done", "When something is built", "Writing", "Your computers", "Limits for agents", "In one project only", ELSEWHERE];
const ELSEWHERE: &str = "Brought by other apps";

/// What a rule or skill is for: as `rules app` says, or the nearest there is.
fn purpose(d: &Doc) -> &str {
    match d.kind {
        _ if !d.purpose.is_empty() => &d.purpose,
        Kind::Lock => "Limits for agents",
        _ if d.by.starts_with("the ") => "In one project only",
        _ if d.edit || d.by.starts_with("built") => "How work gets done",
        _ => ELSEWHERE,
    }
}

impl Rules {
    fn items(&self) -> Vec<Item> {
        let mut out = vec![Item::Say];
        out.extend(self.waiting().map(|c| Item::Review(c.id.clone())));
        out.extend(self.changes.iter().filter(|c| matches!(c.state.as_str(), "asked" | "stopped" | "partly" | "approved")).map(|c| Item::Asked(c.id.clone())));
        if !self.drafts.is_empty() { out.push(Item::Drafts); }
        if self.bell.state != bell::State::On { out.push(Item::Bell); }
        out.extend([Item::Find, Item::Groups(false), Item::Groups(true)]);
        if !self.changes.is_empty() { out.extend([Item::Space(4.0), Item::Recent]); }
        out.push(Item::Space(24.0));
        out
    }

    /// The groups of rules, or of skills, with what each holds.
    fn groups(&self, skills: bool) -> Vec<(String, Vec<&Doc>)> {
        let mut all: Vec<(String, Vec<&Doc>)> = Vec::new();
        for d in self.docs.iter().filter(|d| (d.kind == Kind::Skill) == skills) {
            let name = purpose(d);
            match all.iter_mut().find(|g| g.0 == name) { Some(g) => g.1.push(d), None => all.push((name.to_owned(), vec![d])) }
        }
        all.sort_by_key(|g| ORDER.iter().position(|o| *o == g.0).map_or(ORDER.len() * 2 - 3, |i| i * 2));
        all
    }

    /// What a group's page lists: its rules or skills, or the apps they come from when many bring them.
    fn within(&self, skills: bool, name: &str, by: &str) -> (Vec<(String, Vec<&Doc>)>, Vec<&Doc>) {
        let docs = self.groups(skills).into_iter().find(|g| g.0 == name).map(|g| g.1).unwrap_or_default();
        if !by.is_empty() { return (Vec::new(), docs.into_iter().filter(|d| d.by == by).collect()); }
        let mut apps: Vec<(String, Vec<&Doc>)> = Vec::new();
        for d in &docs { match apps.iter_mut().find(|a| a.0 == d.by) { Some(a) => a.1.push(*d), None => apps.push((d.by.clone(), vec![*d])) } }
        if apps.len() < 2 || docs.len() < 15 { return (Vec::new(), docs); }
        apps.sort_by_key(|a| std::cmp::Reverse(a.1.len()));
        (apps, Vec::new())
    }
}

/// Lines that each lead to a page with more: a name, what it holds, and how many.
fn lines(groups: &[(String, Vec<&Doc>)], w: f32, page: impl Fn(&str) -> Page) -> El {
    let in_w = w - 32.0;
    let mut c = col().w(w).radius(20.0).continuous_corners().clip_rounded(20.0).fill(card());
    for (i, (name, docs)) in groups.iter().enumerate() {
        if i > 0 { c = c.child(el().w(w).px(16.0).child(el().size(in_w, 1.0).fill(hair()))); }
        // One alone needs no page that lists it.
        let (holds, page) = match docs.as_slice() {
            [d] => (d.gist().to_owned(), Page::Text { doc: d.id.clone(), path: d.main.clone() }),
            _ => (docs.iter().take(12).map(|d| d.name.as_str()).collect::<Vec<_>>().join(", "), page(name)),
        };
        c = c.child(surface(go(format!("group:{name}:{page:?}"), format!("{name}, {}", docs.len()), page), card()).w(w).h(66.0).px(16.0).justify_between()
            .child(col().w(in_w - 58.0).gap(2.0).child(static_label(name.clone(), ink()).font(TextStyle::new(16.0, 600.0).lh(22.0)).w(in_w - 58.0).truncate())
                .child(text(holds).font(soft()).color(dim()).w(in_w - 58.0).truncate()))
            .child(row().gap(10.0).items_center().child(small(docs.len().to_string(), dim())).child(icon(&icons::RIGHT, 14.0).color(dim()))));
    }
    c
}

/// Does anything wait for the owner?
fn say(r: &Rules, w: f32) -> El {
    let words = match r.waiting().count() { 0 => "Nothing waits for you".to_owned(), 1 => "1 change waits for your yes".into(), n => format!("{n} changes wait for your yes") };
    text(words).font(TextStyle::new(27.0, 700.0).lh(34.0)).color(ink()).w(w).wrap().px(4.0).pt(10.0)
}

fn find_line(w: f32) -> El {
    surface(press_on::<Apportd>("rules_find", "Search all rules and skills", |s: &mut Apportd, tx: &mut Tx| s.rules.open(Page::Search, tx)), raised()).w(w).h(BAR).radius(20.0).px(16.0).justify_start().gap(12.0)
        .child(icon(&IC_SEARCH, 19.0).color(dim())).child(text("Search all rules and skills").font(TextStyle::new(16.0, 500.0).lh(22.0)).color(dim()))
}

/// A change in the list: what would be different in one sentence, and why. The rest is on its page.
fn change_card(c: &Change, w: f32, waiting: bool) -> El {
    let id = c.id.clone();
    let in_w = w - 32.0;
    let facts = if waiting { ago(&c.at) } else { outcome(c, &[]) };
    surface(go(format!("change:{id}"), format!("Look at: {}", c.gist()), Page::Review(id)), if waiting { raised() } else { card() }).w(w).radius(20.0).items_start().justify_start()
        .child(col().w(w).px(16.0).py(15.0).gap(5.0)
            .child(text(c.gist().to_owned()).font(if waiting { TextStyle::new(18.0, 650.0).lh(24.0) } else { TextStyle::new(15.0, 600.0).lh(20.0) }).color(ink()).w(in_w).wrap())
            .children((waiting && !c.why.is_empty()).then(|| text(c.why.clone()).font(TextStyle::new(15.0, 500.0).lh(21.0)).color(ink().alpha(0.72)).w(in_w).wrap().max_lines(3)))
            .child(text(facts).font(soft()).color(if c.state == "stopped" { orange() } else { dim() }).w(in_w).wrap()))
}

fn bell_card(state: bell::State, w: f32) -> El {
    let (say, more, go) = if state == bell::State::Off { ("Hear about changes at once", "A notice on this phone when a change waits for you, also with apportd closed.", "Turn on notices") }
        else { ("Notices may come late", "Android holds them back while the phone sleeps, unless apportd may run in the background.", "Let it run") };
    col().w(w).radius(20.0).continuous_corners().fill(card()).px(16.0).py(15.0).gap(5.0)
        .child(static_label(say, ink()).w(w - 32.0).wrap())
        .child(text(more).font(soft()).color(ink().alpha(0.72)).w(w - 32.0).wrap().pb(8.0))
        .child(strong("rules_bell", go, w - 32.0, false, |s, _| s.rules.bell.ask()))
}

fn line_row(key: &'static str, name: String, more: Option<String>, page: Page, w: f32) -> El {
    surface(go(key, name.clone(), page), card()).w(w).h(56.0).px(16.0).justify_between()
        .child(static_label(name, ink()).w(w - 32.0 - 30.0 - if more.is_some() { 110.0 } else { 0.0 }).truncate())
        .child(row().gap(10.0).items_center().children(more.map(|m| small(m, dim()))).child(icon(&icons::RIGHT, 15.0).color(dim()))).radius(20.0)
}

/// A rule or skill in a list: its name, and what it does or when it is used.
fn doc_row(d: &Doc, w: f32) -> El {
    let page = Page::Text { doc: d.id.clone(), path: d.main.clone() };
    let in_w = w - 32.0;
    surface(go(format!("doc:{}", d.id), d.name.clone(), page), card()).w(w).radius(20.0)
        .child(col().w(w).px(16.0).py(13.0).gap(3.0)
            .child(static_label(d.name.clone(), ink()).font(TextStyle::new(16.0, 600.0).lh(22.0)).w(in_w).truncate())
            .children((!d.gist().is_empty()).then(|| text(d.gist().to_owned()).font(TextStyle::new(14.5, 500.0).lh(20.0)).color(ink().alpha(0.66)).w(in_w).wrap().max_lines(2))))
}

fn list_view(s: &Apportd, w: f32, h: f32) -> El {
    let r = &s.rules;
    let head = bar("Rules and skills", w, Vec::new(), 0.0);
    if r.docs.is_empty() { return pages(head, wait(r, None, w), None, w, h); }
    let items = Rc::new(r.items());
    let n = items.len();
    let content = long("rules_list", w, n + 1, 78.0, move |s: &Apportd, i| {
        let r = &s.rules;
        let Some(item) = i.checked_sub(1).and_then(|i| items.get(i)) else { return col().w(w).children(stale(r, w)) };
        let e = match item {
            Item::Say => say(r, w),
            Item::Review(id) | Item::Asked(id) => r.change(id).map_or_else(el, |c| change_card(c, w, c.state == "waiting")),
            Item::Drafts => line_row("rules_drafts", format!("{} changed by you, not committed", count_words(r.drafts.len(), "file")), None, Page::Commit, w),
            Item::Recent => line_row("rules_recent", "Earlier changes".into(), None, Page::Recent, w),
            Item::Find => col().pt(6.0).child(find_line(w)),
            Item::Groups(skills) => {
                let (groups, skills) = (r.groups(*skills), *skills);
                if groups.is_empty() { return el(); }
                let (name, what) = if skills { ("Skills", "Know-how an agent takes up when the work calls for it") } else { ("Rules", "What every agent has to keep to, all the time") };
                col().w(w).pt(16.0).gap(10.0)
                    .child(col().px(4.0).gap(1.0).child(text(name).font(TextStyle::new(20.0, 700.0).lh(26.0)).color(ink())).child(text(what).font(soft()).color(dim()).w(w - 8.0).wrap()))
                    .child(lines(&groups, w, |name| Page::Group { skills, name: name.to_owned(), by: String::new() }))
            }
            Item::Bell => bell_card(r.bell.state, w),
            Item::Space(h) => el().size(w, *h),
        };
        col().w(w).pb(8.0).child(e)
    });
    pages(head, content, None, w, h)
}

/// One group: what it holds, or the apps that bring it.
fn group_view(s: &Apportd, skills: bool, name: &str, by: &str, w: f32, h: f32) -> El {
    let r = &s.rules;
    let head = bar(if by.is_empty() { name } else { by }, w, Vec::new(), 0.0);
    let (apps, docs) = r.within(skills, name, by);
    if apps.is_empty() && docs.is_empty() { return pages(head, col().child(centred(body("Nothing is in here any more", dim()), w).pt(90.0)), None, w, h); }
    if !apps.is_empty() {
        let page = |app: &str| Page::Group { skills, name: name.to_owned(), by: app.to_owned() };
        return pages(head, col().key("rules_group").scroll(ScrollSpec::default()).child(col().key("rows").w(w).pb(24.0).child(lines(&apps, w, page))), None, w, h);
    }
    let ids: Vec<String> = docs.iter().map(|d| d.id.clone()).collect();
    let content = long(if by.is_empty() { "rules_group" } else { "rules_by" }, w, ids.len() + 1, 86.0, move |s: &Apportd, i| {
        ids.get(i).map_or_else(|| el().size(w, 16.0), |id| s.rules.doc(id).map_or_else(el, |d| col().w(w).pb(8.0).child(doc_row(d, w))))
    });
    pages(head, content, None, w, h)
}

fn recent_view(s: &Apportd, w: f32, h: f32) -> El {
    let ids: Vec<String> = s.rules.changes.iter().filter(|c| c.state != "waiting").map(|c| c.id.clone()).collect();
    let head = bar("Earlier changes", w, Vec::new(), 0.0);
    if ids.is_empty() { return pages(head, col().child(centred(body("Nothing was changed yet", dim()), w).pt(90.0)), None, w, h); }
    let content = long("rules_past", w, ids.len(), 96.0, move |s: &Apportd, i| {
        let Some(c) = s.rules.change(&ids[i]) else { return el() };
        let in_w = w - 32.0;
        let who = if c.own { "By you" } else { "By an agent" };
        col().w(w).pb(8.0).child(surface(go(format!("change:{}", c.id), c.title.clone(), Page::Review(c.id.clone())), card()).w(w).radius(20.0)
            .child(col().w(w).px(16.0).py(13.0).gap(3.0)
                .child(static_label(c.title.clone(), ink()).w(in_w).wrap())
                .children((!c.says.is_empty()).then(|| text(c.says.clone()).font(soft()).color(ink().alpha(0.72)).w(in_w).wrap()))
                .child(text(format!("{who}, {}", ago(&c.at))).font(soft()).color(dim()).w(in_w).truncate())
                .children((c.state != "applied").then(|| text(outcome(c, &[])).font(soft()).color(if c.state == "stopped" { orange() } else { dim() }).w(in_w).wrap()))))
    });
    pages(head, content, None, w, h)
}

// ---------------------------------------------------------------- reading

impl Rules {
    fn blocks(&self, rev: &str, text: &str) -> Rc<Vec<Block>> {
        let mut c = self.cache.borrow_mut();
        if c.blocks.len() > 60 { c.blocks.clear(); }
        c.blocks.entry(rev.to_owned()).or_insert_with(|| Rc::new(md::read(text, code_fill(), blue()))).clone()
    }

    /// The lines of a file, and how many letters the longest has.
    fn code(&self, rev: &str, text: &str) -> Rc<(Vec<String>, usize)> {
        let mut c = self.cache.borrow_mut();
        if c.lines.len() > 20 { c.lines.clear(); }
        c.lines.entry(rev.to_owned()).or_insert_with(|| {
            let lines: Vec<String> = text.lines().map(|l| l.replace('\t', "    ")).collect();
            let most = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
            Rc::new((lines, most))
        }).clone()
    }

    fn diff(&self, key: &str, before: &str, after: &str) -> Rc<Vec<Row>> {
        let mut c = self.cache.borrow_mut();
        if c.diffs.len() > 60 { c.diffs.clear(); }
        let sum = { use std::hash::{DefaultHasher, Hash, Hasher}; let mut h = DefaultHasher::new(); (before, after).hash(&mut h); format!("{:x}", h.finish()) };
        c.diffs.entry((key.to_owned(), sum)).or_insert_with(|| Rc::new(diff::rows(before, after))).clone()
    }

    /// The row of a text's page that holds a line.
    pub fn row_of(&self, path: &str, text: &str, line: usize) -> usize {
        if !markdown(path) { return line.max(1); }
        md::read(text, code_fill(), blue()).partition_point(|b| b.line <= line).max(1)
    }
}

/// The name a link gives a heading, as GitHub makes it.
fn anchor(heading: &str) -> String {
    heading.trim().to_lowercase().chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).map(|c| if c == ' ' { '-' } else { c }).collect()
}

fn rich_text(r: &Rich, style: TextStyle, w: f32, doc: Option<&str>) -> El {
    let mut spans = r.spans.clone();
    spans.sort_by_key(|s| s.start);
    let doc = doc.map(str::to_owned);
    let mut e = rune::rich(r.text.clone(), spans).font(style).color(ink().alpha(0.92)).w(w).wrap_anywhere().selectable(true);
    for (from, to, url) in &r.links { e = e.link(Link::new(*from..*to, url.clone())); }
    if r.links.is_empty() { e } else { e.on_link(move |s: &mut Apportd, url: &str, tx: &mut Tx| s.rules.follow_link(doc.as_deref(), url, tx)) }
}

impl Rules {
    /// Scrolls to a heading of the document on screen, by the name links give it.
    fn jump_to(&mut self, doc: &str, path: &str, name: &str, tx: &mut Tx) {
        let Some(text) = self.rev(doc, path).and_then(|r| self.text(&r)) else { return };
        let Some(at) = md::read(&text, code_fill(), blue()).iter().position(|b| matches!(b.kind, md::Kind::Heading(_)) && anchor(&b.rich.text) == name) else { return };
        tx.scroll_to_anchor(rune::ScrollAnchor::new(format!("rules_text/r{}", at + 1), 0.0));
        tx.instant();
    }

    /// A web address opens in the browser, a file of the same skill here.
    fn follow_link(&mut self, doc: Option<&str>, url: &str, tx: &mut Tx) {
        if url.contains("://") || url.starts_with("mailto:") { let _ = tx.open_url(url); return; }
        let (Some(doc), Page::Text { path, .. }) = (doc, self.page().clone()) else { return };
        if let Some(name) = url.strip_prefix('#') { self.jump_to(doc, &path, name, tx); return; }
        let mut at: Vec<&str> = path.split('/').collect();
        at.pop();
        for part in url.split('#').next().unwrap_or_default().split('/') {
            match part { "" | "." => {} ".." => { at.pop(); } p => at.push(p) }
        }
        let path = at.join("/");
        if self.files.get(doc).is_some_and(|f| f.iter().any(|f| f.path == path && f.text)) { self.open(Page::Text { doc: doc.to_owned(), path }, tx); }
    }
}

fn code_box(words: &str, w: f32) -> El {
    let most = words.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
    let need = most * CODE * 0.61 + 32.0;
    let t = mono(words.replace('\t', "    "), CODE, CODE_LINE).color(ink().alpha(0.9)).w(need.max(w) - 32.0).selectable(true);
    el().w(w).radius(16.0).continuous_corners().clip_rounded(16.0).fill(card())
        .child(row().w(w).scroll_x().child(el().px(16.0).py(13.0).child(t)))
}

fn table_box(rows: &[Vec<Rich>], w: f32) -> El {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let wide = |c: usize| rows.iter().filter_map(|r| r.get(c)).map(|x| x.text.chars().count()).max().unwrap_or(0) as f32;
    let mut widths: Vec<f32> = (0..columns).map(|c| (wide(c) * 7.6 + 26.0).clamp(64.0, 250.0)).collect();
    let sum: f32 = widths.iter().sum();
    if sum < w && let Some(last) = widths.last_mut() { *last += w - sum; }
    let all: f32 = widths.iter().sum();
    let mut t = col().w(all).gap(1.0).fill(hair());
    for (i, r) in rows.iter().enumerate() {
        let style = TextStyle::new(14.5, if i == 0 { 600.0 } else { 400.0 }).lh(20.0);
        t = t.child(row().w(all).fill(card()).items_start().children(r.iter().zip(&widths).map(|(c, cw)| el().w(*cw).px(13.0).py(10.0).child(rich_text(c, style, cw - 26.0, None)))));
    }
    el().w(w).radius(16.0).continuous_corners().clip_rounded(16.0).fill(card()).child(row().w(w).scroll_x().child(t))
}

fn block_view(b: &Block, w: f32, doc: &str, lit: bool) -> El {
    let quote = if b.quote { 14.0 } else { 0.0 };
    let sign_w = if b.depth > 0 { if b.sign.as_ref().is_some_and(|s| s.len() > 3) { 32.0 } else { 22.0 } } else { 0.0 };
    let left = quote + sign_w + (b.depth.saturating_sub(1)) as f32 * 20.0;
    let in_w = w - left;
    let (above, below, inner) = match &b.kind {
        md::Kind::Heading(1) => (18.0, 8.0, rich_text(&b.rich, TextStyle::new(24.0, 700.0).lh(30.0), in_w, Some(doc)).color(ink())),
        md::Kind::Heading(2) => (18.0, 6.0, rich_text(&b.rich, TextStyle::new(20.0, 700.0).lh(26.0), in_w, Some(doc)).color(ink())),
        md::Kind::Heading(_) => (12.0, 5.0, rich_text(&b.rich, TextStyle::new(17.0, 700.0).lh(23.0), in_w, Some(doc)).color(ink())),
        md::Kind::Text => (0.0, if b.depth > 0 { 7.0 } else { 13.0 }, rich_text(&b.rich, prose(), in_w, Some(doc))),
        md::Kind::Code => (2.0, 14.0, code_box(&b.rich.text, in_w)),
        md::Kind::Front => (0.0, 14.0, panel(in_w).child(text(b.rich.text.clone()).font(soft()).color(ink().alpha(0.72)).w(in_w - 32.0).wrap_anywhere().selectable(true))),
        md::Kind::Raw => (0.0, 12.0, mono(b.rich.text.clone(), CODE, CODE_LINE).color(dim()).w(in_w).wrap_anywhere()),
        md::Kind::Rule => (8.0, 20.0, el().size(in_w, 1.0).fill(hair())),
        md::Kind::Table(rows) => (2.0, 14.0, table_box(rows, in_w)),
    };
    let mut line = row().w(w).items_start();
    if b.quote { line = line.child(el().w(quote).child(el().size(3.0, 18.0).radius(1.5).fill(dim()).mt(3.0))); }
    let indent = left - quote - sign_w;
    if indent > 0.0 { line = line.child(el().size(indent, 1.0)); }
    if sign_w > 0.0 { line = line.child(text(b.sign.clone().unwrap_or_default()).font(prose()).color(dim()).w(sign_w)); }
    let line = line.child(inner);
    col().w(w).pt(above).pb(below).child(if lit { line.fill(raised()).radius(8.0) } else { line })
}

fn facts(d: &Doc, w: f32) -> El {
    let line = |t: String| text(t).font(soft()).color(dim()).w(w).wrap();
    col().w(w).gap(1.0).child(line(format!("{}  ·  {}", places(&d.place), joined(&d.agents)))).child(line(format!("{}  ·  Changed {}", keeper(d), ago(&d.changed))))
}

fn text_head(s: &Rules, d: &Doc, path: &str, w: f32) -> El {
    let half = (w - GAP) / 2.0;
    let small_go = |key: &'static str, name: String, page: Page, w: f32| surface(go(key, name.clone(), page), raised()).size(w, 44.0).radius(16.0).child(static_label(name, ink()));
    let mut c = col().w(w).pb(14.0).gap(12.0).children(stale(s, w));
    if path == d.main {
        c = c.children((!d.says.is_empty()).then(|| text(d.says.clone()).font(TextStyle::new(18.0, 600.0).lh(25.0)).color(ink()).w(w).wrap())).child(facts(d, w));
        let history = Page::Versions { doc: d.id.clone(), path: path.to_owned() };
        c = c.child(if d.count > 1 {
            row().gap(GAP).child(small_go("rules_files", format!("{} files", d.count), Page::Files(d.id.clone()), half)).child(small_go("rules_versions", "Earlier versions".into(), history, half))
        } else { row().child(small_go("rules_versions", "Earlier versions".into(), history, w)) });
    } else {
        c = c.child(text(format!("{}  ·  {}", d.name, path)).font(soft()).color(dim()).w(w).wrap_anywhere());
        let history = Page::Versions { doc: d.id.clone(), path: path.to_owned() };
        let mut r = row().gap(GAP).child(small_go("rules_versions", "Earlier versions".into(), history, if d.edit { half } else { w }));
        if d.edit {
            let (doc, path) = (d.id.clone(), path.to_owned());
            r = r.child(surface(press_on::<Apportd>("rules_remove", "Remove this file", move |s: &mut Apportd, tx: &mut Tx| s.rules.remove(&doc, &path, tx)), raised()).size(half, 44.0).radius(16.0).child(static_label("Remove file", ink())));
        }
        c = c.child(r);
    }
    if let Some(at) = s.apart.get(&(d.id.clone(), path.to_owned())).filter(|a| a.len() > 1) {
        let on = s.on.clone().unwrap_or_else(|| at[0].0.clone());
        let mut r = row().w(w).gap(GAP);
        for (host, _) in at {
            let (to, lit) = (host.clone(), *host == on);
            r = r.child(surface(press_on::<Apportd>(format!("rules_on_{host}"), host.clone(), move |s: &mut Apportd, tx: &mut Tx| { s.rules.on = Some(to.clone()); s.rules.want(); tx.instant(); }), if lit { ink() } else { raised() })
                .size(half, 44.0).radius(16.0).child(static_label(host.clone(), if lit { black() } else { ink() })));
        }
        c = c.child(text("This file is not the same on both computers").font(soft()).color(dim())).child(r);
    }
    if let Some(draft) = s.drafts.iter().find(|x| x.is(&d.id, path)) {
        let words = if draft.text.is_none() { "Removed by you, not committed" } else { "Changed by you, not committed" };
        c = c.child(line_row("rules_draft_here", words.into(), None, Page::Commit, w));
    }
    c
}

fn file_name(path: &str) -> &str { path.rsplit('/').next().unwrap_or(path) }

fn text_view(s: &Apportd, doc: &str, path: &str, w: f32, h: f32) -> El {
    let r = &s.rules;
    let Some(d) = r.doc(doc) else { return pages(bar("Gone", w, Vec::new(), 0.0), col().child(centred(body("This is no longer there", dim()), w).pt(90.0)), None, w, h) };
    let main = path == d.main;
    let edit = Page::Edit { doc: doc.to_owned(), path: path.to_owned() };
    let found = r.rev(doc, path).and_then(|rev| Some((rev.clone(), r.text(&rev)?)));
    let tools = if d.edit && found.is_some() { vec![tool("rules_edit", "Edit", &IC_PEN, move |s, tx| s.rules.open(edit.clone(), tx))] } else { Vec::new() };
    let head = bar(if main { &d.name } else { file_name(path) }, w, tools, BAR);
    let Some((rev, t)) = found else {
        let file = r.files.get(doc).and_then(|f| f.iter().find(|f| f.path == path));
        if file.is_some_and(|f| !f.text) { return pages(head, col().child(centred(body("This file is not text", dim()), w).pt(90.0)), None, w, h); }
        if r.files.contains_key(doc) && file.is_none() && !main { return pages(head, col().child(centred(body("This file is no longer there", dim()), w).pt(90.0)), None, w, h); }
        let failed = r.failed.keys().next().cloned();
        return pages(head, wait(r, failed.as_ref(), w), None, w, h);
    };
    let (doc2, path2, lit) = (doc.to_owned(), path.to_owned(), r.lit);
    if markdown(path) {
        let blocks = r.blocks(&rev, &t);
        let content = long("rules_text", w, blocks.len() + 2, 74.0, move |s: &Apportd, i| {
            if i == 0 { return s.rules.doc(&doc2).map_or_else(el, |d| text_head(&s.rules, d, &path2, w)); }
            blocks.get(i - 1).map_or_else(|| el().size(w, 40.0), |b| block_view(b, w, &doc2, lit == Some(i)))
        });
        return pages(head, content, None, w, h);
    }
    let code = r.code(&rev, &t);
    let gutter = code.0.len().to_string().len() as f32 * 7.6 + 14.0;
    let all = (code.1 as f32 * CODE * 0.61 + gutter + 24.0).max(w);
    let content = code_view(code, gutter, all, lit, move |s| s.rules.doc(&doc2).map_or_else(el, |d| text_head(&s.rules, d, &path2, w)));
    pages(head, content, None, w, h)
}

/// A file that isn't prose: its lines as they are, scrolling both ways.
fn code_view(code: Rc<(Vec<String>, usize)>, gutter: f32, all: f32, lit: Option<usize>, head: impl Fn(&Apportd) -> El + 'static) -> El {
    let n = code.0.len();
    col().key("rules_text").scroll_xy().child(col().key("rows").w(all).growth(GrowthSpec { spring: Spring::NONE, ..GrowthSpec::default() })
        .virtual_rows(n + 2, CODE_LINE, |_: &Apportd, i| Cow::Owned(format!("r{i}")), move |s: &Apportd, i| {
            if i == 0 { return el().w(all).child(head(s)); }
            let Some(line) = code.0.get(i - 1) else { return el().size(all, 40.0) };
            let e = row().w(all).h(CODE_LINE)
                .child(mono(i.to_string(), CODE - 1.5, CODE_LINE).color(dim().alpha(0.6)).w(gutter))
                .child(mono(line.clone(), CODE, CODE_LINE).color(ink().alpha(0.9)).selectable(true));
            if lit == Some(i) { e.fill(raised()) } else { e }
        }))
}

fn files_view(s: &Apportd, doc: &str, w: f32, h: f32) -> El {
    let r = &s.rules;
    let edit = r.doc(doc).is_some_and(|d| d.edit && d.kind == Kind::Skill);
    let head = bar(&r.doc(doc).map_or_else(|| "Files".into(), |d| format!("Files of {}", d.name)), w, Vec::new(), 0.0);
    let Some(files) = r.files.get(doc) else { let ask = Ask::Files(doc.to_owned()); return pages(head, wait(r, Some(&ask), w), None, w, h) };
    let mut all: Vec<File> = files.clone();
    // A file the owner just began is there for them already.
    all.extend(r.drafts.iter().filter(|d| d.doc == doc && d.rev.is_none()).map(|d| File { path: d.path.clone(), size: d.text.as_ref().map_or(0, |t| t.len() as u64), text: true, rev: String::new() }));
    let (n, doc) = (all.len(), doc.to_owned());
    let content = long("rules_files", w, n + 1, 62.0, move |s: &Apportd, i| {
        let Some(f) = all.get(i) else {
            if !edit { return el().size(w, 24.0) }
            return col().w(w).pt(4.0).pb(24.0).child(surface(go("rules_new", "Add a file", Page::NewFile(doc.clone())), raised()).size(w, 50.0).radius(18.0).child(static_label("Add a file", ink())));
        };
        let (dir, name) = f.path.rsplit_once('/').map_or(("", f.path.as_str()), |(d, n)| (d, n));
        let draft = s.rules.drafts.iter().find(|d| d.is(&doc, &f.path));
        let more = match draft { Some(d) if d.text.is_none() => "To be removed".into(), Some(_) => "Changed by you".into(), None if !f.text => format!("Not text, {}", size_words(f.size)), None => size_words(f.size) };
        let more = if dir.is_empty() { more } else { format!("{dir}  ·  {more}") };
        let page = if f.rev.is_empty() { Page::Edit { doc: doc.clone(), path: f.path.clone() } } else { Page::Text { doc: doc.clone(), path: f.path.clone() } };
        let in_w = w - 32.0;
        col().w(w).pb(6.0).child(surface(go(format!("file:{}", f.path), f.path.clone(), page), card()).w(w).radius(18.0)
            .child(col().w(w).px(16.0).py(10.0).gap(1.0)
                .child(static_label(name.to_owned(), if f.text { ink() } else { dim() }).w(in_w).truncate())
                .child(text(more).font(TextStyle::new(12.5, 500.0).lh(18.0)).color(dim()).w(in_w).truncate())))
    });
    pages(head, content, None, w, h)
}

fn versions_view(s: &Apportd, doc: &str, path: &str, w: f32, h: f32) -> El {
    let r = &s.rules;
    let head = bar("Earlier versions", w, Vec::new(), 0.0);
    let key = (doc.to_owned(), path.to_owned());
    let Some(list) = r.versions.get(&key) else { let ask = Ask::Versions(key.0, key.1); return pages(head, wait(r, Some(&ask), w), None, w, h) };
    if list.is_empty() { return pages(head, col().child(centred(body("No history yet", dim()), w).pt(90.0)), None, w, h); }
    let content = long("rules_past", w, list.len(), 74.0, move |s: &Apportd, i| {
        let Some(v) = s.rules.versions.get(&key).and_then(|l| l.get(i)) else { return el() };
        let ours = s.rules.doc(&key.0).is_some_and(|d| d.edit);
        let title = if i == 0 { "As it is now".to_owned() } else if v.rev.is_none() { "Removed".into() } else if v.title.is_empty() { ago(&v.at) } else { v.title.clone() };
        let more = match (ours, i == 0 && !v.title.is_empty()) { (true, true) => format!("{}  ·  {}", v.title, ago(&v.at)), (true, false) => format!("{}, {}", if v.own { "By you" } else { "By an agent" }, ago(&v.at)), _ => ago(&v.at) };
        let page = match &v.rev { Some(rev) if i > 0 => Page::Old { doc: key.0.clone(), path: key.1.clone(), rev: rev.clone(), title: title.clone() }, _ => Page::Text { doc: key.0.clone(), path: key.1.clone() } };
        let in_w = w - 32.0;
        col().w(w).pb(8.0).child(surface(go(format!("version:{i}"), title.clone(), page), card()).w(w).radius(20.0)
            .child(col().w(w).px(16.0).py(13.0).gap(2.0)
                .child(static_label(title, ink()).w(in_w).wrap())
                .child(text(more).font(soft()).color(dim()).w(in_w).wrap())))
    });
    pages(head, content, None, w, h)
}

/// An earlier version against the present one: what has changed since.
fn old_view(s: &Apportd, page: &Page, w: f32, h: f32) -> El {
    let Page::Old { doc, path, rev, title } = page else { return el() };
    let r = &s.rules;
    let head = bar(title, w, Vec::new(), 0.0);
    let (Some(old), Some(now)) = (r.text(rev), r.rev(doc, path).and_then(|v| r.text(&v))) else { let ask = Ask::Rev(rev.clone()); return pages(head, wait(r, Some(&ask), w), None, w, h) };
    let rows = r.diff(path, &old, &now);
    let same = old == now;
    let edit = r.doc(doc).is_some_and(|d| d.edit);
    let (key, code) = (format!("{path} {rev}"), !markdown(path));
    let rows = Rc::new(shown(&rows, &key, &r.unfolded));
    let n = rows.len();
    let content = long("rules_old", w, n + 1, 26.0, move |_: &Apportd, i| {
        if i == 0 { return text(if same { "The same as it is now" } else { "What changed since this version" }).font(soft()).color(dim()).w(w).pb(12.0); }
        diff_row(&rows[i - 1], w, code, &key, None)
    });
    let foot = (edit && !same).then(|| {
        let (doc, path, old) = (doc.clone(), path.clone(), old.to_string());
        strong("rules_old_back", "Edit from this version", w, false, move |s, tx| {
            s.rules.stack.pop();
            s.rules.open(Page::Edit { doc: doc.clone(), path: path.clone() }, tx);
            s.rules.field.replace_text_recorded(old.clone());
        })
    });
    pages(head, content, foot, w, h)
}

// ---------------------------------------------------------------- differences

/// Rows with the stretches the owner opened laid out.
fn shown(rows: &[Row], key: &str, unfolded: &HashSet<(String, usize)>) -> Vec<Row> {
    let mut out = Vec::new();
    for r in rows {
        match r {
            Row::Fold(lines) if lines.first().is_some_and(|l| unfolded.contains(&(key.to_owned(), l.n))) => out.extend(lines.iter().cloned().map(Row::Line)),
            r => out.push(r.clone()),
        }
    }
    out
}

/// One line of a difference: a sign tells what happened to it, colour only repeats it.
fn diff_row(r: &Row, w: f32, code: bool, key: &str, note: Option<(String, Option<String>)>) -> El {
    let line = match r {
        Row::Fold(lines) => {
            let at = (key.to_owned(), lines.first().map_or(0, |l| l.n));
            return press_on::<Apportd>(format!("fold:{key}:{}", at.1), "Show the unchanged lines", move |s: &mut Apportd, tx: &mut Tx| { s.rules.unfolded.insert(at.clone()); tx.instant(); })
                .size(w, 38.0).child(small(format!("{} unchanged", count_words(lines.len(), "line")), dim()));
        }
        Row::Line(l) => l,
    };
    let (sign, fill, mark, name) = match line.side {
        Side::Same => ("", black(), black(), ""),
        Side::Before => ("−", Color::srgb(0x32141a), Color::srgb(0x7a2536), "Removed: "),
        Side::After => ("+", Color::srgb(0x0e2a1b), Color::srgb(0x1f6540), "Added: "),
    };
    let style = if code { TextStyle::new(CODE, 400.0).lh(CODE_LINE) } else { TextStyle::new(15.0, 400.0).lh(22.0) };
    let tint = if line.side == Side::Same { ink().alpha(0.62) } else { ink() };
    // A long line goes on under its own start.
    let lead = line.text.chars().take_while(|c| *c == ' ').count() as f32 * if code { CODE * 0.6 } else { 4.0 };
    let words = if line.text.is_empty() { " ".to_owned() } else { line.text.clone() };
    let mut spans = line.marks.iter().map(|m| Span::new(m.start, m.end).bg(mark, 1.0)).collect::<Vec<_>>();
    if code { spans.insert(0, Span::new(0, words.len()).mono()); }
    let inner = row().w(w).px(10.0).py(if code { 1.0 } else { 3.0 }).items_start()
        .child(text(sign).font(TextStyle::new(15.0, 700.0).lh(if code { CODE_LINE } else { 22.0 })).color(tint).w(18.0))
        .child(rune::rich(words.clone(), spans).font(style).color(tint).w(w - 38.0).wrap_anywhere().hanging_indent(lead));
    let Some((file, doc)) = note else { return inner.fill(fill) };
    let at = edit::Spot { doc, path: file, before: line.side == Side::Before, line: line.n, words: line.text.clone() };
    el().key(format!("line:{}:{}:{}", at.path, line.n, line.side == Side::Before)).role("button").label(format!("{name}{words}")).w(w).fill(fill).press_fill(raised())
        .on_press(move |s: &mut Apportd, tx: &mut Tx| if let Page::Review(id) = s.rules.page().clone() && s.rules.change(&id).is_some_and(|c| c.state == "waiting") {
            tx.haptic(Haptic::Impact(ImpactStrength::Light));
            s.rules.note_on(&id, at.clone(), tx);
        })
        .child(inner)
}

// ---------------------------------------------------------------- reviewing

enum Part { Head, File(usize), Row(usize, Row), Note(edit::Note), End }

fn plus_minus(rows: &[Row]) -> (usize, usize) {
    let count = |side| rows.iter().filter(|r| matches!(r, Row::Line(l) if l.side == side)).count();
    (count(Side::After), count(Side::Before))
}

fn file_head(name: &str, path: &str, more: &str, w: f32) -> El {
    let path = if path.is_empty() || path == name { more.to_owned() } else { format!("{path}  ·  {more}") };
    col().w(w).pt(22.0).pb(8.0).gap(1.0).px(4.0).child(label(name.to_owned(), ink()).font(TextStyle::new(17.0, 600.0).lh(23.0)).w(w - 8.0).wrap())
        .child(text(path).font(soft()).color(dim()).w(w - 8.0).wrap_anywhere())
}

fn review_head(s: &Rules, d: &Detail, c: &Change, w: f32) -> El {
    let say = |t: String| text(t).font(prose()).color(ink().alpha(0.86)).w(w - 8.0).wrap();
    let line = |t: String| text(t).font(soft()).color(dim()).w(w - 8.0).wrap();
    let place: Vec<String> = ["omace", "acephos"].iter().filter(|h| d.files.iter().any(|f| f.place.iter().any(|p| p == *h))).map(|h| (*h).to_owned()).collect();
    let mut e = col().w(w).px(4.0).gap(9.0).children(stale(s, w - 8.0))
        .children((!c.says.is_empty()).then(|| section(c.title.clone()).w(w - 8.0).wrap()))
        .child(text(c.gist().to_owned()).font(TextStyle::new(24.0, 700.0).lh(30.0)).color(ink()).w(w - 8.0).wrap());
    if !c.why.is_empty() { e = e.child(say(c.why.clone())); }
    if c.state == "waiting" && !c.own {
        e = e.child(line(format!("For {}  ·  {}", joined(&place), ago(&c.at))));
        if s.newer == c.id { e = e.child(text("A newer version came in while you were here. This is it.").font(TextStyle::new(15.0, 600.0).lh(21.0)).color(ink()).w(w - 8.0).wrap()); }
    } else {
        e = e.child(text(outcome(c, &place)).font(TextStyle::new(15.0, 600.0).lh(21.0)).color(if matches!(c.state.as_str(), "stopped") { orange() } else { ink() }).w(w - 8.0).wrap());
        if c.own && matches!(c.state.as_str(), "approved" | "applied" | "partly") { e = e.child(line("The Rules and skills chat gets it too, with your message.".into())); }
        e = e.child(line(format!("{}, {}", if c.own { "By you" } else { "By an agent" }, ago(&c.at))));
        // Up here, far from where the yes was given: a thumb that taps on must not take it back.
        if s.asking(&Ask::Undo(c.id.clone())) { e = e.child(row().h(BAR).items_center().child(body("Undoing", dim()))); }
        else if c.undo {
            let id = c.id.clone();
            e = e.children(look_first(s, w - 8.0)).child(strong("rules_undo_it", "Undo this change", (w - 8.0).min(220.0), false, move |s, tx| s.rules.undo(&id, tx)));
        }
    }
    if !d.tests.is_empty() {
        let half = (w - 40.0) / 5.0;
        let cell = |t: &str, w: f32, c: Color| text(t.to_owned()).font(soft()).color(c).w(w).wrap();
        let mut t = panel(w - 8.0).gap(8.0).child(row().child(cell("Tested with agents", half * 3.0, ink())).child(cell("Before", half, dim())).child(cell("After", half, dim())));
        for [job, old, new] in &d.tests { t = t.child(row().items_start().child(cell(job, half * 3.0, ink().alpha(0.86))).child(cell(old, half, dim())).child(cell(new, half, ink()))); }
        e = e.child(t);
    }
    for n in d.notes.iter().filter(|n| !n.message.trim().is_empty() || !n.lines.is_empty()) {
        let mut p = panel(w - 8.0).child(section(format!("You said, {}", ago(&n.at))));
        if !n.message.trim().is_empty() { p = p.child(text(n.message.clone()).font(TextStyle::new(15.0, 400.0).lh(21.0)).color(ink()).w(w - 40.0).wrap()); }
        for (path, at, words) in &n.lines { p = p.child(text(format!("{path}, line {at}: {words}")).font(TextStyle::new(15.0, 400.0).lh(21.0)).color(ink()).w(w - 40.0).wrap()); }
        e = e.child(p);
    }
    e
}

fn review_view(s: &Apportd, id: &str, w: f32, h: f32) -> El {
    let r = &s.rules;
    let Some(c) = r.change(id).cloned() else {
        let words = if r.fresh && r.coming != id { "This change is no longer in the list" } else { "Loading" };
        return pages(bar("Change", w, Vec::new(), 0.0), if r.online && r.trouble.is_none() { col().child(centred(body(words, dim()), w).pt(90.0)) } else { wait(r, None, w) }, None, w, h);
    };
    let head = bar(match c.state.as_str() { "waiting" => "Review", _ => "Change" }, w, Vec::new(), 0.0);
    let Some(d) = r.details.get(id).cloned() else {
        let ask = Ask::Change(id.to_owned(), format!("{} {}", c.version, c.state));
        return pages(head, wait(r, Some(&ask), w), None, w, h);
    };
    let mut parts = vec![Part::Head];
    let notes = r.notes.get(id).map(|n| n.lines.clone()).unwrap_or_default();
    for (i, f) in d.files.iter().enumerate() {
        parts.push(Part::File(i));
        if !f.text { continue; }
        let rows = r.diff(&f.path, f.before.as_deref().unwrap_or_default(), f.after.as_deref().unwrap_or_default());
        for row in shown(&rows, &format!("{id} {}", f.path), &r.unfolded) {
            let mine = match &row { Row::Line(l) => notes.iter().filter(|n| n.at.path == f.path && n.at.doc == f.doc && n.at.line == l.n && n.at.before == (l.side == Side::Before)).cloned().collect(), Row::Fold(_) => Vec::new() };
            parts.push(Part::Row(i, row));
            parts.extend(mine.into_iter().map(Part::Note));
        }
    }
    parts.push(Part::End);
    let (n, id2) = (parts.len(), id.to_owned());
    let parts = Rc::new(parts);
    let dd = d.clone();
    let content = long("rules_review", w, n, 30.0, move |s: &Apportd, i| {
        let r = &s.rules;
        match &parts[i] {
            Part::Head => r.change(&id2).map_or_else(el, |c| review_head(r, &dd, c, w)),
            Part::File(i) => {
                let f = &dd.files[*i];
                let kind = match (&f.before, &f.after) { _ if !f.text => "not text".to_owned(), (None, _) => "new file".into(), (_, None) => "file removed".into(), (Some(a), Some(b)) => { let (p, m) = plus_minus(&r.diff(&f.path, a, b)); format!("+{p} −{m}") } };
                file_head(&f.name, if f.doc.is_none() { "" } else { &f.path }, &kind, w)
            }
            Part::Row(i, row) => { let f = &dd.files[*i]; diff_row(row, w, !markdown(&f.path) && f.doc.is_some(), &format!("{id2} {}", f.path), Some((f.path.clone(), f.doc.clone()))) }
            Part::Note(n) => {
                let (id, at) = (id2.clone(), n.at.clone());
                el().w(w).py(6.0).pl(28.0).child(surface(press_on::<Apportd>(format!("note:{}:{}:{}", at.path, at.line, at.before), format!("Your note: {}", n.text), move |s: &mut Apportd, tx: &mut Tx| s.rules.note_on(&id, at.clone(), tx)), raised())
                    .w(w - 28.0).radius(16.0).child(col().w(w - 28.0).px(14.0).py(10.0).gap(2.0).child(section("Your note")).child(text(n.text.clone()).font(TextStyle::new(15.0, 500.0).lh(21.0)).color(ink()).w(w - 56.0).wrap())))
            }
            Part::End => el().size(w, 30.0),
        }
    });
    let foot = if let Some(at) = &r.noting { note_box(r, at, w) } else { answer_bar(r, &c, &d, w) };
    pages(head, content, foot, w, h)
}

/// Where a note is written, above the keyboard.
fn note_box(s: &Rules, at: &edit::Spot, w: f32) -> Option<El> {
    let (empty, had) = (s.field.text.trim().is_empty(), matches!(s.page(), Page::Review(id) if s.notes.get(id).is_some_and(|n| n.lines.iter().any(|n| n.at == *at))));
    let half = (w - 32.0 - GAP) / 2.0;
    let words = if at.words.trim().is_empty() { "An empty line".to_owned() } else { at.words.trim().to_owned() };
    let e = col().w(w).h(214.0).px(16.0).py(14.0).gap(10.0).radius(24.0).continuous_corners().fill(card())
        .child(text(words).font(soft()).color(dim()).w(w - 32.0).h(19.0).truncate())
        .child(field(s, "rules_note", "Your note on this line", "What should change here?", w - 32.0, 88.0))
        .child(row().gap(GAP)
            .child(strong("rules_note_no", "Cancel", half, false, |s, tx| { s.rules.noting = None; s.rules.field = TextEdit::new(""); s.rules.stepped(tx); tx.blur(); tx.instant(); }))
            .child(strong("rules_note_yes", if empty && had { "Remove note" } else { "Keep note" }, half, !empty || had, |s, tx| s.rules.keep_note(tx))));
    Some(e)
}

fn answer_bar(s: &Rules, c: &Change, d: &Detail, w: f32) -> Option<El> {
    let ask = Ask::Approve(c.id.clone());
    let refused = s.refused.get(&ask).or_else(|| s.refused.get(&Ask::Undo(c.id.clone())));
    // What stands in the way shows before the button that goes on past it.
    let extra = refused.map(|r| refusal(r, w));
    let id = c.id.clone();
    let foot = |e: El| Some(col().w(w).gap(GAP).children(extra).children(look_first(s, w)).child(e));
    let ready = !s.care.dim();
    if s.asking(&ask) { return foot(row().size(w, BAR).center().child(body(if s.online { "Approving" } else { "Waiting for omace to answer" }, dim()))); }
    let stopped = matches!(c.state.as_str(), "stopped" | "asked") && c.anyway.is_some();
    if c.state == "waiting" || stopped {
        // The word for going on stands for the reasons on screen, and for nothing else.
        let word = refused.and_then(|r| r.anyway.clone()).or_else(|| c.anyway.clone().filter(|_| stopped));
        let token = word.is_some();
        // Only what is on screen can be approved, so a newer version waits until it is.
        let version = d.change.version.clone();
        let notes = s.notes.get(&c.id).map_or(0, |n| n.lines.len());
        let (a, b, x) = (w * 0.3, w * 0.4 - GAP, w * 0.3 - GAP);
        let (ask_words, id2, id3) = (if notes > 0 { format!("Send {}", count_words(notes, "note")) } else { "Ask for changes".into() }, id.clone(), id.clone());
        let mut r = row().w(w).gap(GAP);
        let wide = if token { w * 0.5 } else { a };
        r = r.child(strong("rules_yes", if token { "Approve anyway" } else { "Approve" }, wide, ready && notes == 0, move |s, tx| s.rules.approve(&id, &version, word.as_deref(), tx)));
        if token {
            r = r.child(strong("rules_no", "Leave it", w * 0.5 - GAP, false, move |s, tx| { s.rules.refused.remove(&Ask::Approve(id3.clone())); if !s.rules.back(tx) { s.route = Route::Home; } }));
        } else {
            r = r.child(strong("rules_ask", &ask_words, b, notes > 0, move |s, tx| s.rules.open(Page::Reply { id: id2.clone(), no: false }, tx)))
                .child(strong("rules_no", "Turn down", x, false, move |s, tx| s.rules.open(Page::Reply { id: id3.clone(), no: true }, tx)));
        }
        return foot(r);
    }
    refused.map(|r| refusal(r, w))
}

fn reply_view(s: &Apportd, id: &str, no: bool, w: f32, h: f32) -> El {
    let r = &s.rules;
    let head = bar(if no { "Turn down" } else { "Ask for changes" }, w, Vec::new(), 0.0);
    let ask = Ask::Reply(id.to_owned(), no);
    let notes = r.notes.get(id).map(|n| n.lines.clone()).unwrap_or_default();
    let title = r.change(id).map(|c| c.title.clone()).unwrap_or_default();
    let mut c = col().w(w).gap(12.0)
        .child(text(title).font(soft()).color(dim()).w(w).wrap().px(4.0))
        .child(field(r, "rules_reply", "Message", if no { "Why not? You can leave this empty." } else { "What should be different?" }, w, 150.0));
    if !notes.is_empty() { c = c.child(section(if notes.len() == 1 { "Your note goes with it".to_owned() } else { format!("Your {} notes go with it", notes.len()) })); }
    for n in &notes {
        c = c.child(panel(w).child(text(n.at.words.trim().to_owned()).font(soft()).color(dim()).w(w - 32.0).truncate()).child(text(n.text.clone()).font(TextStyle::new(15.0, 500.0).lh(21.0)).color(ink()).w(w - 32.0).wrap()));
    }
    if let Some(x) = r.refused.get(&ask) { c = c.child(refusal(x, w)); }
    let content = col().key("rules_reply_page").scroll(ScrollSpec::default()).keyboard_dismiss_mode(KeyboardDismissMode::OnDrag).child(c);
    let empty = !no && notes.is_empty() && r.field.text.trim().is_empty();
    let id = id.to_owned();
    let foot = if r.asking(&ask) { row().size(w, BAR).center().child(body(if r.online { "Sending" } else { "Waiting for omace to answer" }, dim())) }
        else if empty { row().size(w, BAR).center().child(body("Write what should change, or tap a line in the change", dim())) }
        else { strong("rules_send", if no { "Turn it down" } else { "Send to the Rules and skills chat" }, w, !r.care.dim(), move |s, tx| s.rules.reply(&id, no, tx)) };
    pages(head, content, Some(col().w(w).gap(GAP).children(look_first(r, w)).child(foot)), w, h)
}

// ---------------------------------------------------------------- changing

fn edit_view(s: &Apportd, doc: &str, path: &str, w: f32, h: f32) -> El {
    let r = &s.rules;
    let name = file_name(path).to_owned();
    let ready = r.drafts.iter().any(|d| d.is(doc, path)) || r.rev(doc, path).is_some_and(|v| r.text(&v).is_some());
    let changed = r.drafts.iter().any(|d| d.is(doc, path));
    let mark = |key: &'static str, name: &str, i: &'static Icon, f: fn(&mut TextEdit)| glyph_on::<Apportd>(0, key, name, i, (44.0, BAR), move |s, tx| { f(&mut s.rules.field); tx.instant(); });
    let tools = vec![mark("rules_undo", "Undo", &IC_UNDO, TextEdit::undo), mark("rules_redo", "Redo", &IC_REDO, TextEdit::redo),
        strong("rules_review_mine", "Commit", 88.0, changed, |s, tx| { s.rules.leave_field(tx); if !s.rules.drafts.is_empty() { s.rules.open(Page::Commit, tx); } })];
    let head = bar(&name, w, tools, 44.0 * 2.0 + 88.0 + 20.0);
    if !ready { return pages(head, wait(r, r.failed.keys().next().cloned().as_ref(), w), None, w, h); }
    let code = !markdown(path);
    let looks = if code { vec![Span::new(0, r.field.text.len()).mono()] } else { Vec::new() };
    let room = h - BAR - GAP;
    let e = text_input(&r.field, if code { TextStyle::new(13.5, 400.0).lh(20.0) } else { prose() }).spans(looks).wrap_anywhere().key("rules_field").label(format!("Text of {name}")).color(ink()).w(w).min_h(room).px(14.0).py(12.0)
        .radius(18.0).continuous_corners().fill(card()).return_inserts_newline(true).autocapitalize(if code { Autocapitalize::None } else { Autocapitalize::Sentences }).autocorrect(!code)
        .on_edit(|s: &mut Apportd| &mut s.rules.field);
    pages(head, col().key("rules_edit_page").radius(18.0).clip_rounded(18.0).scroll(ScrollSpec::default()).child(e), None, w, h)
}

fn new_file_view(s: &Apportd, doc: &str, w: f32, h: f32) -> El {
    let r = &s.rules;
    let id = doc.to_owned();
    let id2 = id.clone();
    let input = text_input(&r.field, TextStyle::new(17.0, 500.0)).single_line().key("rules_path").label("Name of the file").placeholder("references/notes.md", dim()).color(ink())
        .w(w).h(54.0).px(16.0).py(15.0).radius(19.0).continuous_corners().fill(raised()).autocapitalize(Autocapitalize::None).autocorrect(false)
        .on_edit(|s: &mut Apportd| &mut s.rules.field).on_submit(move |s: &mut Apportd, tx: &mut Tx| s.rules.new_file(&id, tx));
    let content = col().gap(12.0).child(body("Its name, with folders if you like", dim()).w(w).wrap().px(4.0)).child(input)
        .child(strong("rules_new_go", "Write it", w, !r.field.text.trim().is_empty(), move |s, tx| s.rules.new_file(&id2, tx)));
    pages(bar("New file", w, Vec::new(), 0.0), content, None, w, h)
}

fn commit_view(s: &Apportd, w: f32, h: f32) -> El {
    let r = &s.rules;
    let head = bar("Your changes", w, Vec::new(), 0.0);
    if r.drafts.is_empty() { return pages(head, col().child(centred(body("Nothing is changed", dim()), w).pt(90.0)), None, w, h); }
    enum Bit { Message, File(usize), Row(usize, Row), End }
    let mut bits = vec![Bit::Message];
    for (i, d) in r.drafts.iter().enumerate() {
        bits.push(Bit::File(i));
        bits.extend(shown(&r.diff(&d.path, &d.base, d.text.as_deref().unwrap_or_default()), &format!("mine {} {}", d.doc, d.path), &r.unfolded).into_iter().map(|x| Bit::Row(i, x)));
    }
    bits.push(Bit::End);
    let (n, drafts, bits) = (bits.len(), Rc::new(r.drafts.clone()), Rc::new(bits));
    let content = long("rules_commit", w, n, 30.0, move |s: &Apportd, i| {
        let r = &s.rules;
        match &bits[i] {
            Bit::Message => text_input(&r.message, prose()).wrap_anywhere().key("rules_message").label("Message, if you like").placeholder("What you changed, if you like", dim()).color(ink()).w(w).h(82.0).px(16.0).py(14.0)
                .radius(20.0).continuous_corners().fill(raised()).return_inserts_newline(true).on_edit(|s: &mut Apportd| &mut s.rules.message),
            Bit::File(i) => {
                let d = &drafts[*i];
                let name = r.doc(&d.doc).map_or_else(|| d.doc.clone(), |x| x.name.clone());
                let kind = match (&d.rev, &d.text) { (None, _) => "new file".to_owned(), (_, None) => "file removed".into(), (_, Some(t)) => { let (p, m) = plus_minus(&r.diff(&d.path, &d.base, t)); format!("+{p} −{m}") } };
                let (doc, path, doc2, path2) = (d.doc.clone(), d.path.clone(), d.doc.clone(), d.path.clone());
                let b = |key: String, name: &str, f: Box<dyn Fn(&mut Apportd, &mut Tx)>| surface(press_on::<Apportd>(key, name.to_owned(), move |s: &mut Apportd, tx: &mut Tx| f(s, tx)), raised()).size(92.0, 40.0).radius(14.0).child(static_label(name.to_owned(), ink()));
                let mut tools = row().gap(8.0).pb(10.0);
                if d.text.is_some() { tools = tools.child(b(format!("mine_edit:{path}"), "Edit", Box::new(move |s, tx| s.rules.open(Page::Edit { doc: doc.clone(), path: path.clone() }, tx)))); }
                tools = tools.child(b(format!("mine_drop:{path2}"), "Discard", Box::new(move |s, tx| s.rules.discard(&doc2, &path2, tx))));
                col().w(w).child(file_head(&name, &d.path, &kind, w))
                    .children(r.moved(d).then(|| small("This file was changed on the computer since you began. Yours goes in its place; the other stays in the history.", orange()).w(w - 8.0).wrap().px(4.0).pb(10.0)))
                    .child(tools)
            }
            Bit::Row(i, x) => { let d = &drafts[*i]; diff_row(x, w, !markdown(&d.path), &format!("mine {} {}", d.doc, d.path), None) }
            Bit::End => el().size(w, 24.0),
        }
    });
    let refused = r.commit_refused();
    let word = refused.and_then(|x| x.anyway.clone());
    let foot = if r.committing() { row().size(w, BAR).center().child(body(if r.online { "Committing" } else { "Waiting for omace to answer" }, dim())) }
        else { strong("rules_commit_go", if word.is_some() { "Commit anyway" } else { "Commit on both computers" }, w, !r.care.dim(), move |s, tx| s.rules.commit(word.as_deref(), tx)) };
    // What stands in the way shows before the button that goes on past it.
    pages(head, content, Some(col().w(w).gap(GAP).children(refused.map(|x| refusal(x, w))).children(look_first(r, w)).child(foot)), w, h)
}

// ---------------------------------------------------------------- searching

fn search_view(s: &Apportd, w: f32, h: f32) -> El {
    let r = &s.rules;
    let input = text_input(&r.field, TextStyle::new(17.0, 500.0)).single_line().key("rules_search").label("Search names and texts").placeholder("Names and texts", dim()).color(ink())
        .w(w - BAR - 10.0).h(BAR).px(16.0).py(14.0).radius(20.0).continuous_corners().fill(raised()).autocapitalize(Autocapitalize::None).autocorrect(false)
        .on_edit(|s: &mut Apportd| &mut s.rules.field);
    let head = row().w(w).h(BAR).gap(10.0).items_center()
        .child(glyph_on::<Apportd>(0, "rules_back", "Back", &icons::LEFT, (BAR, BAR), |s, tx| { s.rules.back(tx); })).child(input);
    let words = r.field.text.trim().to_lowercase();
    if words.is_empty() { return pages(head, col(), None, w, h); }
    // Names are here already; the texts follow from omace.
    let names: Vec<String> = r.docs.iter().filter(|d| d.name.to_lowercase().contains(&words) || d.about.to_lowercase().contains(&words) || d.says.to_lowercase().contains(&words)).map(|d| d.id.clone()).collect();
    let hits = if r.found.is_empty() { Rc::default() } else { r.hits.clone() };
    let texts: Vec<usize> = hits.iter().enumerate().filter(|h| h.1.line > 0).map(|h| h.0).collect();
    if names.is_empty() && texts.is_empty() {
        let say = if let Some(why) = r.failed.iter().find(|f| matches!(f.0, Ask::Find(_))).map(|f| f.1) { why.clone() } else if !r.online { "Can't reach omace, so only names are searched".into() } else if r.found.to_lowercase() == words { format!("Nothing has “{}” in it", r.found) } else { "Searching".into() };
        return pages(head, col().child(centred(body(say, dim()), w).pt(90.0)), None, w, h);
    }
    let (n, m) = (names.len(), texts.len());
    let content = long("rules_hits", w, n + m + 1, 74.0, move |s: &Apportd, i| {
        let r = &s.rules;
        if i < n { return r.doc(&names[i]).map_or_else(el, |d| col().w(w).pb(8.0).child(doc_row(d, w))); }
        let Some(hit) = texts.get(i - n).and_then(|t| hits.get(*t)) else { return el().size(w, 24.0) };
        let (doc, path, line) = (hit.doc.clone(), hit.path.clone(), hit.line);
        let (name, main) = r.doc(&hit.doc).map_or((hit.doc.clone(), true), |d| (d.name.clone(), d.main == hit.path));
        let from = if main { name } else { format!("{name}  ·  {}", hit.path) };
        let shown = hit.text.trim();
        let find = r.found.to_lowercase();
        let spans = if shown.is_ascii() { shown.to_lowercase().match_indices(&find).map(|(at, f)| Span::new(at, at + f.len()).weight(700.0).color(ink())).collect() } else { Vec::new() };
        let in_w = w - 32.0;
        col().w(w).pb(8.0).child(surface(press_on::<Apportd>(format!("hit:{i}"), from.clone(), move |s: &mut Apportd, tx: &mut Tx| s.rules.open_at(doc.clone(), path.clone(), line, tx)), card()).w(w).radius(18.0)
            .child(col().w(w).px(16.0).py(11.0).gap(2.0)
                .child(text(from).font(TextStyle::new(12.5, 500.0).lh(18.0)).color(dim()).w(in_w).truncate())
                .child(rune::rich(shown.to_owned(), spans).font(TextStyle::new(15.0, 400.0).lh(21.0)).color(ink().alpha(0.72)).w(in_w).wrap_anywhere().max_lines(3))))
    });
    pages(head, content, None, w, h)
}

/// The page on screen and its name; `kb` is how much of it the keyboard covers.
pub fn view(s: &Apportd, w: f32, h: f32, kb: f32) -> (&'static str, El) {
    let h = h - (kb - EDGE * 0.25).max(0.0);
    match s.rules.page() {
        Page::List => ("rules", list_view(s, w, h)),
        Page::Group { skills, name, by } => (if by.is_empty() { "rules_group" } else { "rules_by" }, group_view(s, *skills, name, by, w, h)),
        Page::Recent => ("rules_recent", recent_view(s, w, h)),
        Page::Text { doc, path } => ("rules_text", text_view(s, doc, path, w, h)),
        Page::Files(doc) => ("rules_files", files_view(s, doc, w, h)),
        Page::Versions { doc, path } => ("rules_versions", versions_view(s, doc, path, w, h)),
        p @ Page::Old { .. } => ("rules_old", old_view(s, p, w, h)),
        Page::Edit { doc, path } => ("rules_edit", edit_view(s, doc, path, w, h)),
        Page::NewFile(doc) => ("rules_new", new_file_view(s, doc, w, h)),
        Page::Commit => ("rules_commit", commit_view(s, w, h)),
        Page::Review(id) => ("rules_review", review_view(s, id, w, h)),
        Page::Reply { id, no } => ("rules_reply", reply_view(s, id, *no, w, h)),
        Page::Search => ("rules_search", search_view(s, w, h)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_and_skills_come_by_what_they_are_for() {
        let doc = |kind: &str, name: &str, purpose: Option<&str>, by: &str| super::super::doc(&json!({"id": format!("{kind}:{name}"), "kind": kind, "name": name, "for": purpose, "by": by, "edit": by == "us", "about": "About it."})).unwrap();
        let mut r = Rules { docs: vec![doc("skill", "pdf", None, "Claude"), doc("rule", "Blood", Some("When something is built"), "us"), doc("lock", "Locks", None, "us"), doc("rule", "Tides", Some("At sea"), "us"), doc("rule", "Answers", Some("How agents answer you"), "us")], ..Rules::default() };
        let names = |r: &Rules, skills| r.groups(skills).iter().map(|g| g.0.clone()).collect::<Vec<_>>();
        assert_eq!(names(&r, false), ["How agents answer you", "When something is built", "Limits for agents", "At sea"]);
        assert_eq!((names(&r, true), r.docs[0].gist()), (vec![ELSEWHERE.to_owned()], "About it."));
        // Many from several apps open by app first.
        assert_eq!((r.within(true, ELSEWHERE, "").0.len(), r.within(true, ELSEWHERE, "").1.len()), (0, 1));
        for i in 0..20 { r.docs.push(doc("skill", &format!("s{i}"), None, if i < 15 { "pstack" } else { "Codex" })); }
        let (apps, docs) = r.within(true, ELSEWHERE, "");
        assert_eq!((apps.iter().map(|a| (a.0.as_str(), a.1.len())).collect::<Vec<_>>(), docs.len()), (vec![("pstack", 15), ("Codex", 5), ("Claude", 1)], 0));
        assert_eq!(r.within(true, ELSEWHERE, "Codex").1.len(), 5);
    }

    #[test]
    fn a_heading_is_found_by_its_link() { assert_eq!((anchor("Go on, `then` stop"), anchor("click_ui")), ("go-on-then-stop".into(), "click_ui".into())); }

    #[test]
    fn times_and_places_in_plain_words() {
        assert_eq!(seconds("1970-01-02T00:00:01Z"), Some(86401));
        assert_eq!(seconds("2026-12-23T06:54:24Z"), Some(1_798_008_864));
        let now = 1_798_008_864;
        assert_eq!([30, 600, 3700, 200_000].map(|s| ago_from("2026-12-23T06:54:24Z", now + s)), ["just now", "10 min ago", "1 hour ago", "2 days ago"]);
        assert_eq!(ago_from("2026-10-03T06:54:24Z", now), "3 October 2026");
        let s = |l: &[&str]| l.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!((joined(&s(&["Claude", "Codex", "Antigravity"])).as_str(), places(&s(&["omace"])).as_str()), ("Claude, Codex and Antigravity", "omace"));
    }
}
