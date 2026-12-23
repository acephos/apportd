//! What changed between two texts, line by line and then word by word.

use std::ops::Range;

/// Unchanged lines kept around a change; a longer run folds away.
const NEAR: usize = 3;
/// Above this many pairs to compare, a stretch counts as replaced whole.
const MOST: usize = 4_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side { Same, Before, After }

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    pub side: Side,
    /// Its number in the text it is from; the new one for an unchanged line.
    pub n: usize,
    pub text: String,
    /// The changed words.
    pub marks: Vec<Range<usize>>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Row { Line(Line), Fold(Vec<Line>) }

/// The pairs of a longest common run of items, in order.
fn common<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a2, b2) = (&a[head..], &b[head..]);
    let tail = a2.iter().rev().zip(b2.iter().rev()).take_while(|(x, y)| x == y).count();
    let (a2, b2) = (&a2[..a2.len() - tail], &b2[..b2.len() - tail]);
    let mut out: Vec<(usize, usize)> = (0..head).map(|i| (i, i)).collect();
    if a2.len().saturating_mul(b2.len()) <= MOST {
        let w = b2.len() + 1;
        let mut best = vec![0u16; (a2.len() + 1) * w];
        for i in (0..a2.len()).rev() {
            for j in (0..b2.len()).rev() {
                best[i * w + j] = if a2[i] == b2[j] { best[(i + 1) * w + j + 1].saturating_add(1) } else { best[(i + 1) * w + j].max(best[i * w + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a2.len() && j < b2.len() {
            if a2[i] == b2[j] { out.push((head + i, head + j)); i += 1; j += 1; }
            else if best[(i + 1) * w + j] >= best[i * w + j + 1] { i += 1; } else { j += 1; }
        }
    }
    out.extend((0..tail).map(|k| (a.len() - tail + k, b.len() - tail + k)));
    out
}

/// Words, runs of spaces, and single signs, each with the line it is in and its place there.
fn words(lines: &[&str]) -> Vec<(String, usize, Range<usize>)> {
    let mut out: Vec<(String, usize, Range<usize>)> = Vec::new();
    for (l, line) in lines.iter().enumerate() {
        let mut kind = ' ';
        for (at, c) in line.char_indices() {
            let k = if c.is_alphanumeric() || c == '_' { 'w' } else if c.is_whitespace() { 's' } else { '.' };
            match out.last_mut() {
                Some(w) if w.1 == l && k == kind && k != '.' => { w.0.push(c); w.2.end = at + c.len_utf8(); }
                _ => out.push((c.to_string(), l, at..at + c.len_utf8())),
            }
            kind = k;
        }
    }
    // Where a paragraph breaks its lines says nothing about its words.
    out.retain(|w| !w.0.trim().is_empty());
    out
}

/// Marks the words that differ between the lines taken out and those put in, unless nearly all do.
fn mark(before: &[&str], after: &[&str]) -> [Vec<Vec<Range<usize>>>; 2] {
    let (a, b) = (words(before), words(after));
    let (at, bt) = (a.iter().map(|w| &w.0).collect::<Vec<_>>(), b.iter().map(|w| &w.0).collect::<Vec<_>>());
    let none = [vec![Vec::new(); before.len()], vec![Vec::new(); after.len()]];
    if a.is_empty() || b.is_empty() || a.len() * b.len() > MOST { return none; }
    let same = common(&at, &bt);
    if same.len() * 3 < a.len().min(b.len()) { return none; }
    let [mut x, mut y] = none;
    let fill = |list: &[(String, usize, Range<usize>)], kept: Vec<usize>, out: &mut Vec<Vec<Range<usize>>>| {
        let mut kept = kept.into_iter().peekable();
        let mut last = false;
        for (i, (_, line, at)) in list.iter().enumerate() {
            if kept.next_if_eq(&i).is_some() { last = false; continue; }
            // Neighbours join, with the space between them.
            match out[*line].last_mut().filter(|_| last) { Some(r) => r.end = at.end, None => out[*line].push(at.clone()) }
            last = true;
        }
    };
    fill(&a, same.iter().map(|p| p.0).collect(), &mut x);
    fill(&b, same.iter().map(|p| p.1).collect(), &mut y);
    [x, y]
}

pub fn rows(before: &str, after: &str) -> Vec<Row> {
    let (a, b): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let mut same = common(&a, &b);
    same.push((a.len(), b.len()));
    let (mut lines, mut i, mut j) = (Vec::new(), 0, 0);
    for (x, y) in same {
        let [ma, mb] = mark(&a[i..x], &b[j..y]);
        lines.extend(ma.into_iter().enumerate().map(|(k, marks)| Line { side: Side::Before, n: i + k + 1, text: a[i + k].to_owned(), marks }));
        lines.extend(mb.into_iter().enumerate().map(|(k, marks)| Line { side: Side::After, n: j + k + 1, text: b[j + k].to_owned(), marks }));
        if y < b.len() && x < a.len() { lines.push(Line { side: Side::Same, n: y + 1, text: b[y].to_owned(), marks: Vec::new() }); }
        (i, j) = (x + 1, y + 1);
    }
    fold(lines)
}

fn fold(lines: Vec<Line>) -> Vec<Row> {
    let changed: Vec<usize> = lines.iter().enumerate().filter(|l| l.1.side != Side::Same).map(|l| l.0).collect();
    let (mut out, mut hidden, mut next) = (Vec::new(), Vec::new(), 0);
    for (i, line) in lines.into_iter().enumerate() {
        while changed.get(next).is_some_and(|c| c + NEAR < i) { next += 1; }
        if changed.get(next).is_some_and(|c| c.abs_diff(i) <= NEAR) {
            flush(&mut hidden, &mut out);
            out.push(Row::Line(line));
        } else { hidden.push(line); }
    }
    flush(&mut hidden, &mut out);
    out
}

/// A fold takes a row itself, so it must hide more than one.
fn flush(hidden: &mut Vec<Line>, out: &mut Vec<Row>) {
    if hidden.len() < 3 { out.extend(hidden.drain(..).map(Row::Line)); } else { out.push(Row::Fold(std::mem::take(hidden))); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(before: &str, after: &str) -> String {
        rows(before, after).iter().map(|r| match r {
            Row::Fold(l) => format!("..{}", l.len()),
            Row::Line(l) => {
                let mut t = l.text.clone();
                for m in l.marks.iter().rev() { t.insert(m.end, ']'); t.insert(m.start, '['); }
                format!("{}{} {t}", match l.side { Side::Same => ' ', Side::Before => '-', Side::After => '+' }, l.n)
            }
        }).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn changed_words_are_marked_and_the_rest_folds() {
        let old: Vec<String> = (1..=20).map(|i| format!("line {i}")).collect();
        let mut new = old.clone();
        new[9] = "line ten, now".into();
        new.push("more".into());
        assert_eq!(seen(&old.join("\n"), &new.join("\n")),
            "..6\n 7 line 7\n 8 line 8\n 9 line 9\n-10 line [10]\n+10 line [ten, now]\n 11 line 11\n 12 line 12\n 13 line 13\n..4\n 18 line 18\n 19 line 19\n 20 line 20\n+21 more");
    }

    #[test]
    fn a_paragraph_broken_anew_marks_only_its_new_words() {
        assert_eq!(seen("Always test the\nchange before you say done.", "Always test the change on the phone\nbefore you say done."),
            "-1 Always test the\n-2 change before you say done.\n+1 Always test the change [on the phone]\n+2 before you say done.");
        assert_eq!(seen("alpha beta", "something else entirely"), "-1 alpha beta\n+1 something else entirely");
    }

    #[test]
    fn new_and_removed_texts_and_none() {
        assert_eq!(seen("", "a\nb"), "+1 a\n+2 b");
        assert_eq!(seen("a", ""), "-1 a");
        assert_eq!(seen("a\nb", "a\nb"), " 1 a\n 2 b");
        assert_eq!(seen("é ü", "é ö"), "-1 é [ü]\n+1 é [ö]");
    }
}
