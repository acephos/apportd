//! Markdown as blocks a list can build one at a time.

use rune::{Color, Span};
use rune_markdown::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::rc::Rc;

/// Text with its looks and links.
#[derive(Clone, Default, Debug)]
pub struct Rich { pub text: String, pub spans: Vec<Span>, pub links: Vec<(usize, usize, String)> }

#[derive(Clone, Debug)]
pub enum Kind { Heading(u8), Text, Code, Front, Raw, Rule, Table(Rc<Vec<Vec<Rich>>>) }

#[derive(Clone, Debug)]
pub struct Block {
    pub kind: Kind,
    pub rich: Rich,
    /// How deep in lists it is, and the sign its item starts with.
    pub depth: usize,
    pub sign: Option<String>,
    pub quote: bool,
    /// The line of the source it starts on, from 1.
    pub line: usize,
}

struct Reader {
    out: Vec<Block>,
    rich: Rich,
    /// Where the emphasis, code or link now open began.
    open: Vec<(usize, Option<String>)>,
    lists: Vec<Option<u64>>,
    sign: Option<String>,
    quote: usize,
    line: usize,
    table: Vec<Vec<Rich>>,
}

impl Reader {
    fn block(&mut self, kind: Kind) {
        let rich = std::mem::take(&mut self.rich);
        if rich.text.trim().is_empty() && self.sign.is_none() && !matches!(kind, Kind::Rule | Kind::Table(_)) { return; }
        self.out.push(Block { kind, rich, depth: self.lists.len(), sign: self.sign.take(), quote: self.quote > 0, line: self.line });
    }
    /// Ends the words before something new; an item's sign waits for its own.
    fn flush(&mut self) { if !self.rich.text.trim().is_empty() { self.block(Kind::Text); } }
    fn say(&mut self, words: &str) { self.rich.text.push_str(words); }
}

/// The settings on top of a skill, with the lines a long value was broken into put together again.
fn rejoined(front: &str) -> String {
    let (mut out, mut long) = (String::new(), false);
    for l in front.lines() {
        let word = l.trim_start();
        let inner = word.len() < l.len();
        long &= inner || word.is_empty();
        let setting = word.split_once(':').is_some_and(|(k, v)| !k.is_empty() && !k.contains(' ') && (v.is_empty() || v.starts_with(' ')));
        if !out.is_empty() && inner && (long || !(setting || word.starts_with(['-', '#']))) {
            out.push(' ');
            out.push_str(word);
            continue;
        }
        if !out.is_empty() { out.push('\n'); }
        match [": >-", ": >"].iter().find_map(|s| l.strip_suffix(s)) {
            Some(name) => { out.push_str(name); out.push(':'); long = true; }
            None => out.push_str(l),
        }
    }
    out
}

/// `code` is what stands behind words in code type, `link` the colour of links.
pub fn read(text: &str, code: Color, link: Color) -> Vec<Block> {
    let (front, body) = front(text);
    let lead = text.len() - body.len();
    let starts: Vec<usize> = std::iter::once(0).chain(text.bytes().enumerate().filter(|b| b.1 == b'\n').map(|b| b.0 + 1)).collect();
    let mut r = Reader { out: Vec::new(), rich: Rich::default(), open: Vec::new(), lists: Vec::new(), sign: None, quote: 0, line: 1, table: Vec::new() };
    if let Some(front) = front { r.say(&rejoined(front)); r.block(Kind::Front); }
    let options = Options::ENABLE_TABLES.union(Options::ENABLE_STRIKETHROUGH).union(Options::ENABLE_TASKLISTS).union(Options::ENABLE_AUTOLINKS);
    for (event, at) in Parser::new_ext(body, options).into_offset_iter() {
        let line = starts.partition_point(|s| *s <= lead + at.start);
        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph | Tag::Heading { .. } | Tag::CodeBlock(CodeBlockKind::Indented | CodeBlockKind::Fenced(_)) | Tag::HtmlBlock => { r.flush(); r.line = line; }
                Tag::BlockQuote(_) => { r.flush(); r.quote += 1; }
                Tag::List(from) => { r.flush(); r.lists.push(from); }
                Tag::Item => {
                    r.line = line;
                    r.sign = Some(match r.lists.last_mut() { Some(Some(n)) => { *n += 1; format!("{}.", *n - 1) } _ => "•".into() });
                }
                Tag::Table(_) => { r.flush(); r.line = line; }
                Tag::TableHead | Tag::TableRow => r.table.push(Vec::new()),
                Tag::Emphasis | Tag::Strong | Tag::Strikethrough => { let n = r.rich.text.len(); r.open.push((n, None)); }
                Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => { let n = r.rich.text.len(); r.open.push((n, Some(dest_url.into_owned()))); }
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph => r.block(Kind::Text),
                TagEnd::Heading(level) => r.block(Kind::Heading(level as u8)),
                TagEnd::CodeBlock => { r.rich.text.truncate(r.rich.text.trim_end().len()); r.block(Kind::Code); }
                TagEnd::HtmlBlock => { r.rich.text.truncate(r.rich.text.trim_end().len()); r.block(Kind::Raw); }
                TagEnd::BlockQuote(_) => { r.block(Kind::Text); r.quote -= 1; }
                TagEnd::Item => r.block(Kind::Text),
                TagEnd::List(_) => { r.lists.pop(); }
                TagEnd::TableCell => { let cell = std::mem::take(&mut r.rich); if let Some(row) = r.table.last_mut() { row.push(cell); } }
                TagEnd::Table => { let rows = Rc::new(std::mem::take(&mut r.table)); r.block(Kind::Table(rows)); }
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image => if let Some((from, url)) = r.open.pop() {
                    let to = r.rich.text.len();
                    if from == to { continue; }
                    let span = Span::new(from, to);
                    r.rich.spans.push(match tag { TagEnd::Strong => span.weight(700.0), TagEnd::Emphasis => span.italic(), TagEnd::Strikethrough => span.color(Color::srgb(0x98989f)), _ => span.color(link) });
                    if let Some(url) = url { r.rich.links.push((from, to, url)); }
                },
                _ => {}
            },
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) | Event::InlineMath(t) | Event::DisplayMath(t) => r.say(&t),
            Event::Code(t) => { let from = r.rich.text.len(); r.say(&t); let to = r.rich.text.len(); r.rich.spans.push(Span::new(from, to).mono().size(14.0).bg(code, 2.0)); }
            Event::FootnoteReference(t) => r.say(&format!("[{t}]")),
            Event::SoftBreak => r.say(" "),
            Event::HardBreak => r.say("\n"),
            Event::Rule => { r.line = line; r.block(Kind::Rule); }
            Event::TaskListMarker(done) => r.sign = Some(if done { "☑" } else { "☐" }.into()),
        }
    }
    r.block(Kind::Text);
    r.out
}

/// The settings a skill starts with, and the text after them.
fn front(text: &str) -> (Option<&str>, &str) {
    let Some(rest) = text.strip_prefix("---\n") else { return (None, text) };
    let Some(end) = rest.find("\n---\n") else { return (None, text) };
    (Some(&rest[..end]), &rest[end + 5..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_setting_reads_as_one_line() {
        assert_eq!(rejoined("name: x\ndescription: >\n  One two\n  three: \"a\"\n  four.\nmeta:\n  by: me\n  - a b"), "name: x\ndescription: One two three: \"a\" four.\nmeta:\n  by: me\n  - a b");
    }

    fn seen(text: &str) -> Vec<String> {
        read(text, Color::srgb(1), Color::srgb(2)).iter().map(|b| {
            let kind = match &b.kind {
                Kind::Heading(n) => format!("h{n}"), Kind::Text => "p".into(), Kind::Code => "code".into(), Kind::Front => "front".into(), Kind::Raw => "raw".into(), Kind::Rule => "rule".into(),
                Kind::Table(rows) => format!("table {}", rows.iter().map(|r| r.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join("|")).collect::<Vec<_>>().join("/")),
            };
            format!("{}{}:{kind} {}{}{}", if b.quote { ">" } else { "" }, b.line, b.sign.as_deref().map(|s| format!("{}{s} ", b.depth)).unwrap_or_default(), b.rich.text, if b.rich.spans.is_empty() { String::new() } else { format!(" ({})", b.rich.spans.len()) })
        }).collect()
    }

    #[test]
    fn blocks_keep_their_lines_signs_and_words() {
        let text = "---\nname: x\n---\n# Title\n\nOne **bold** and `code`\nnext line.\n\n- a\n- b [link](https://e.x)\n  - deep\n\n3. three\n4. four\n\n> said\n\n```sh\nls -l\n\necho\n```\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n---\n- [x] done\n";
        assert_eq!(seen(text), ["1:front name: x", "4:h1 Title", "6:p One bold and code next line. (2)", "9:p 1• a", "10:p 1• b link (1)", "11:p 2• deep", "13:p 13. three", "14:p 14. four",
            ">16:p said", "18:code ls -l\n\necho", "24:table A|B/1|2 ", "28:rule ", "29:p 1☑ done"]);
    }

    /// Every word of the owner's own documents must show.
    #[test]
    fn nothing_is_left_out_of_a_list_in_paragraphs() {
        assert_eq!(seen("- one\n\n  two\n\n- three\n"), ["1:p 1• one", "3:p two", "5:p 1• three"]);
        assert_eq!(seen("<!-- hidden -->\n\ntext <b>x</b>\n"), ["1:raw <!-- hidden -->", "3:p text <b>x</b>"]);
    }
}
