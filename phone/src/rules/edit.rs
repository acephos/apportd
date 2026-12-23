//! What the owner writes: changed files that wait for a commit, and notes on a proposed change.
//! Both stay on the phone until omace has them.

use super::*;

/// How soon after the last key what was written is saved.
pub const REST: Duration = Duration::from_millis(400);

/// A file as the owner wants it. `text` is `None` to remove it, `rev` is `None` when it is new.
#[derive(Clone, PartialEq, Debug)]
pub struct Draft { pub doc: String, pub path: String, pub rev: Option<String>, pub base: String, pub text: Option<String> }

impl Draft {
    pub fn is(&self, doc: &str, path: &str) -> bool { self.doc == doc && self.path == path }
    pub fn read(v: &Value) -> Option<Self> {
        let s = |k: &str| v[k].as_str().map(str::to_owned);
        Some(Self { doc: s("doc")?, path: s("path")?, rev: s("rev"), base: s("base").unwrap_or_default(), text: s("text") })
    }
    fn json(&self) -> Value { json!({"doc": self.doc, "path": self.path, "rev": self.rev, "base": self.base, "text": self.text}) }
}

/// The line of a change a note is on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Spot { pub doc: Option<String>, pub path: String, pub before: bool, pub line: usize, pub words: String }

#[derive(Clone, PartialEq, Debug)]
pub struct Note { pub at: Spot, pub text: String }

/// What the owner has to say about one version of a change.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Notes { pub version: String, pub message: String, pub lines: Vec<Note> }

impl Notes {
    pub fn is_empty(&self) -> bool { self.message.trim().is_empty() && self.lines.is_empty() }
    pub fn read(v: &Value) -> Self {
        let line = |l: &Value| Note {
            at: Spot { doc: l["doc"].as_str().map(str::to_owned), path: word(l, "path"), before: l["before"] == true, line: l["line"].as_u64().unwrap_or(0) as usize, words: word(l, "words") },
            text: word(l, "text"),
        };
        Self { version: word(v, "version"), message: word(v, "message"), lines: v["lines"].as_array().into_iter().flatten().map(line).collect() }
    }
    fn json(&self) -> Value {
        json!({"version": self.version, "message": self.message, "lines": self.lines.iter().map(|n|
            json!({"doc": n.at.doc, "path": n.at.path, "before": n.at.before, "line": n.at.line, "words": n.at.words, "text": n.text})).collect::<Vec<_>>()})
    }

    /// Moves the notes to a newer version of the change: each stays with its line. One whose line
    /// is gone goes into the message, with that line.
    fn follow(&mut self, version: &str, files: &[Changed]) {
        if self.version == version { return; }
        version.clone_into(&mut self.version);
        for mut n in std::mem::take(&mut self.lines) {
            let text = files.iter().find(|f| f.path == n.at.path && f.doc == n.at.doc).and_then(|f| if n.at.before { f.before.as_ref() } else { f.after.as_ref() });
            let near = text.into_iter().flat_map(|t| t.lines().enumerate()).filter(|l| l.1 == n.at.words).min_by_key(|l| (l.0 + 1).abs_diff(n.at.line));
            if let Some((i, _)) = near { n.at.line = i + 1; self.lines.push(n); } else {
                if !self.message.is_empty() { self.message.push('\n'); }
                self.message.push_str(&format!("On “{}”: {}", n.at.words.trim(), n.text));
            }
        }
    }
}

impl Rules {
    /// Opens the field on a file: the draft if there is one, else the present text.
    pub fn start_edit(&mut self, doc: &str, path: &str) {
        let draft = self.drafts.iter().find(|d| d.is(doc, path)).and_then(|d| d.text.clone());
        let text = draft.or_else(|| self.rev(doc, path).and_then(|r| self.text(&r)).map(|t| t.to_string()));
        self.field = TextEdit::new(text.unwrap_or_default());
        self.field.set_caret(0);
    }

    /// Takes over what is in the field, on every look: a draft is there from the first changed letter.
    pub fn follow_field(&mut self, _tx: &mut Tx) {
        match self.page().clone() {
            Page::Edit { doc, path } => {
                if let Some(d) = self.drafts.iter_mut().find(|d| d.is(&doc, &path)) {
                    if d.text.as_deref() != Some(&self.field.text) { d.text = Some(self.field.text.clone()); self.save_soon(); }
                    return;
                }
                let Some((rev, base)) = self.rev(&doc, &path).and_then(|r| Some((r.clone(), self.text(&r)?))) else { return };
                if self.field.text == *base { return; }
                if self.field.text.is_empty() && !self.field.focused { self.start_edit(&doc, &path); return; }
                self.drafts.push(Draft { doc, path, rev: Some(rev), base: base.to_string(), text: Some(self.field.text.clone()) });
                self.save_soon();
            }
            Page::Reply { id, .. } => {
                let version = self.details.get(&id).map(|d| d.change.version.clone()).unwrap_or_default();
                let text = self.field.text.clone();
                let n = self.notes.entry(id).or_insert_with(|| Notes { version, ..Notes::default() });
                if n.message != text { n.message = text; self.save_soon(); }
            }
            _ => {}
        }
    }

    pub fn leave_field(&mut self, tx: &mut Tx) {
        self.follow_field(tx);
        if self.page() == &Page::Search { self.sought.clone_from(&self.field.text); }
        // Back to what it was: nothing to commit.
        self.drafts.retain(|d| d.rev.is_none() || d.text.as_deref() != Some(&d.base));
        if self.unsaved.is_some() { self.save_now(); }
        tx.blur();
    }

    pub fn save_soon(&mut self) { self.unsaved = Some(Instant::now()); }

    pub fn save_now(&mut self) {
        self.unsaved = None;
        let notes: serde_json::Map<String, Value> = self.notes.iter().filter(|n| !n.1.is_empty()).map(|(id, n)| (id.clone(), n.json())).collect();
        self.disk.keep("mine", &json!({"drafts": self.drafts.iter().map(Draft::json).collect::<Vec<_>>(), "notes": notes}).to_string());
    }

    /// Drops what is in place by now: a commit whose answer never came may have gone in all the same.
    pub fn settle_drafts(&mut self) {
        let had = self.drafts.len();
        let editing = self.page().clone();
        let mut drafts = std::mem::take(&mut self.drafts);
        drafts.retain(|d| {
            if editing == (Page::Edit { doc: d.doc.clone(), path: d.path.clone() }) { return true; }
            let now = self.rev(&d.doc, &d.path);
            let gone = d.text.is_none() && now.is_none() && self.files.contains_key(&d.doc);
            let same = d.text.is_some() && now.is_some_and(|r| self.text(&r).as_deref() == d.text.as_deref());
            !(gone || same)
        });
        self.drafts = drafts;
        if self.drafts.len() != had { self.save_now(); }
    }

    /// Whether the file was changed on the computer since the owner began to change it here.
    pub fn moved(&self, d: &Draft) -> bool { self.rev(&d.doc, &d.path).is_some_and(|r| d.rev.as_ref() != Some(&r)) }

    pub fn discard(&mut self, doc: &str, path: &str, tx: &mut Tx) {
        self.drafts.retain(|d| !d.is(doc, path));
        self.save_now();
        self.refused.clear();
        if self.drafts.is_empty() && matches!(self.page(), Page::Commit) { self.stack.pop(); }
        self.stepped(tx);
        tx.instant();
    }

    /// A draft that takes the file away.
    pub fn remove(&mut self, doc: &str, path: &str, tx: &mut Tx) {
        let Some((rev, base)) = self.rev(doc, path).and_then(|r| Some((r.clone(), self.text(&r)?))) else { return };
        self.drafts.retain(|d| !d.is(doc, path));
        self.drafts.push(Draft { doc: doc.into(), path: path.into(), rev: Some(rev), base: base.to_string(), text: None });
        self.save_now();
        self.open(Page::Commit, tx);
    }

    /// Starts a new file of a skill, at the path in the field.
    pub fn new_file(&mut self, doc: &str, tx: &mut Tx) {
        let path = self.field.text.trim().trim_start_matches('/').to_owned();
        if path.is_empty() { return; }
        self.field = TextEdit::new("");
        self.stack.pop();
        if self.files.get(doc).is_none_or(|f| f.iter().all(|f| f.path != path)) && !self.drafts.iter().any(|d| d.is(doc, &path)) {
            self.drafts.push(Draft { doc: doc.into(), path: path.clone(), rev: None, base: String::new(), text: Some(String::new()) });
        }
        self.open(Page::Edit { doc: doc.into(), path }, tx);
    }

    pub fn commit_ask(&self) -> Ask { Ask::Commit(self.drafts.iter().map(|d| (d.doc.clone(), d.path.clone())).collect()) }

    pub fn commit_refused(&self) -> Option<&Refusal> { self.refused.get(&self.commit_ask()) }
    pub fn committing(&self) -> bool { self.asked.iter().any(|w| matches!(w.ask, Ask::Commit(_))) }

    /// Sends everything the owner changed, with the word for going on if the button said so.
    pub fn commit(&mut self, anyway: Option<&str>, tx: &mut Tx) {
        if self.committing() || self.drafts.is_empty() || !self.meant(tx) { return; }
        self.leave_field(tx);
        let ask = self.commit_ask();
        let files: Vec<Value> = self.drafts.iter().map(|d| json!({"doc": d.doc, "path": d.path, "rev": d.rev, "text": d.text})).collect();
        let mut request = json!({"commit": files, "message": self.message.text.trim()});
        if let Some(token) = anyway { request["anyway"] = token.into(); }
        self.refused.remove(&ask);
        self.sent = self.drafts.clone();
        self.send(ask, &request);
        tx.instant();
    }

    /// The commit is kept on the computer: what went into it is no draft any more.
    pub fn committed(&mut self) {
        let sent = std::mem::take(&mut self.sent);
        self.drafts.retain(|d| !sent.contains(d));
        for d in &sent { self.files.remove(&d.doc); }
        self.message = TextEdit::new("");
        self.save_now();
    }

    /// Opens the field for a note on a line, with what was already said there.
    pub fn note_on(&mut self, id: &str, at: Spot, tx: &mut Tx) {
        let had = self.notes.get(id).and_then(|n| n.lines.iter().find(|n| n.at == at)).map_or("", |n| n.text.as_str());
        self.field = TextEdit::new(had);
        self.noting = Some(at);
        tx.focus_when_shown("rules_note", false);
        tx.instant();
    }

    pub fn keep_note(&mut self, tx: &mut Tx) {
        let (Some(at), Page::Review(id)) = (self.noting.take(), self.page().clone()) else { return };
        let version = self.details.get(&id).map(|d| d.change.version.clone()).unwrap_or_default();
        let n = self.notes.entry(id).or_insert_with(|| Notes { version, ..Notes::default() });
        n.lines.retain(|l| l.at != at);
        let text = self.field.text.trim().to_owned();
        if !text.is_empty() { n.lines.push(Note { at, text }); }
        self.field = TextEdit::new("");
        self.save_now();
        self.stepped(tx);
        tx.blur();
        tx.instant();
    }

    pub fn follow_version(&mut self, id: &str, d: &Detail) {
        if self.page() == &Page::Review(id.to_owned()) && self.details.get(id).is_some_and(|o| o.change.version != d.change.version) {
            id.clone_into(&mut self.newer);
        }
        if let Some(n) = self.notes.get_mut(id) { n.follow(&d.change.version, &d.files); }
        if *self.page() == (Page::Reply { id: id.to_owned(), no: false }) && let Some(n) = self.notes.get(id) && n.message != self.field.text { self.field = TextEdit::new(n.message.as_str()); }
        self.refused.remove(&Ask::Approve(id.to_owned()));
        self.save_soon();
    }

    /// Sends the answer that isn't a yes.
    pub fn reply(&mut self, id: &str, no: bool, tx: &mut Tx) {
        if !self.meant(tx) { return; }
        self.leave_field(tx);
        let n = self.notes.get(id).cloned().unwrap_or_default();
        let version = self.details.get(id).map(|d| d.change.version.clone()).unwrap_or_default();
        let ask = Ask::Reply(id.to_owned(), no);
        self.refused.remove(&ask);
        let line = |l: &Note| json!({"doc": l.at.doc, "path": l.at.path, "side": if l.at.before { "before" } else { "after" }, "line": l.at.line, "text": l.text});
        let request = if no {
            // Turning down takes only words: the notes go in as such.
            let said: Vec<String> = n.lines.iter().map(|l| format!("On “{}”: {}", l.at.words.trim(), l.text)).collect();
            json!({"decline": id, "message": std::iter::once(n.message.trim().to_owned()).filter(|m| !m.is_empty()).chain(said).collect::<Vec<_>>().join("\n")})
        } else { json!({"notes": id, "version": version, "message": n.message.trim(), "lines": n.lines.iter().map(line).collect::<Vec<_>>()}) };
        self.send(ask, &request);
        tx.instant();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_stay_with_their_lines_in_a_newer_version() {
        let file = |after: &str| Changed { doc: Some("rule:a".into()), name: "a".into(), path: "a.md".into(), place: Vec::new(), before: None, after: Some(after.into()), text: true };
        let note = |line, words: &str, text: &str| Note { at: Spot { doc: Some("rule:a".into()), path: "a.md".into(), before: false, line, words: words.into() }, text: text.into() };
        let mut n = Notes { version: "1".into(), message: "hm".into(), lines: vec![note(1, "one", "why?"), note(2, "two", "shorter")] };
        n.follow("2", &[file("new\nthree\none")]);
        assert_eq!((n.lines.len(), n.lines[0].at.line, n.message.as_str()), (1, 3, "hm\nOn “two”: shorter"));
        assert_eq!(Notes::read(&n.json()), n);
        let d = Draft { doc: "rule:a".into(), path: "a.md".into(), rev: None, base: String::new(), text: None };
        assert_eq!(Draft::read(&d.json()), Some(d));
    }
}
