//! What the Rules pages keep on the phone: the lists and texts it has seen, and everything the
//! owner wrote that isn't on the computer yet. Written on a thread of its own, each file in one step.

use super::*;
use std::collections::HashMap;

/// How much of the texts stays, by size on disk.
const MOST: u64 = 24 << 20;

pub struct Disk { folder: Option<PathBuf>, write: Sender<(PathBuf, String)> }

impl Disk {
    pub fn new() -> Self {
        let folder = rune::dirs::AppDirs::new(FOLDER).map(|d| d.data().join("rules"));
        let (write, files) = channel::<(PathBuf, String)>();
        let texts = folder.as_ref().map(|f| f.join("texts"));
        std::thread::spawn(move || {
            if let Some(t) = &texts { let _ = std::fs::create_dir_all(t); trim(t); }
            for (file, words) in files {
                let new = file.with_extension("new");
                if std::fs::write(&new, words).is_ok() { let _ = std::fs::rename(&new, &file); }
            }
        });
        Self { folder, write }
    }

    pub fn keep(&self, name: &str, words: &str) {
        if let Some(f) = &self.folder { let _ = self.write.send((f.join(name), words.to_owned())); }
    }

    pub fn keep_text(&self, rev: &str, text: &str) { if named(rev) { self.keep(&format!("texts/{rev}"), text); } }

    pub fn text(&self, rev: &str) -> Option<String> { named(rev).then(|| self.read(&format!("texts/{rev}"))).flatten() }

    fn read(&self, name: &str) -> Option<String> { std::fs::read_to_string(self.folder.as_ref()?.join(name)).ok() }

    pub fn whole(&self) -> HashMap<String, Value> { self.read("whole").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }

    pub fn load(&self) -> (String, Vec<Doc>, Vec<Change>, Vec<Draft>, HashMap<String, Notes>) {
        let json = |name| self.read(name).and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(Value::Null);
        let every = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let kept = self.read("docs").unwrap_or_default();
        let (hash, docs) = kept.split_once('\n').unwrap_or_default();
        let docs: Vec<Doc> = every(&serde_json::from_str(docs).unwrap_or(Value::Null)).iter().filter_map(doc).collect();
        let hash = if docs.is_empty() { String::new() } else { hash.to_owned() };
        let mine = json("mine");
        (hash, docs, every(&json("changes")).iter().filter_map(change).collect(),
            every(&mine["drafts"]).iter().filter_map(Draft::read).collect(),
            mine["notes"].as_object().into_iter().flatten().map(|(id, n)| (id.clone(), Notes::read(n))).collect())
    }
}

/// Whether it is the name of a text, and so safe as the name of a file.
fn named(rev: &str) -> bool { rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit()) }

/// Drops the texts that were kept longest ago.
fn trim(folder: &std::path::Path) {
    let mut all: Vec<(std::time::SystemTime, u64, PathBuf)> = std::fs::read_dir(folder).into_iter().flatten().flatten()
        .filter_map(|e| { let m = e.metadata().ok()?; Some((m.modified().ok()?, m.len(), e.path())) }).collect();
    all.sort_by_key(|f| std::cmp::Reverse(f.0));
    let mut sum = 0;
    for (_, size, path) in all { sum += size; if sum > MOST { let _ = std::fs::remove_file(path); } }
}
