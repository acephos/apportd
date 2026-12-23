//! What the Rules pages say and hear: a line of their own to `apportd-server`, so a long text
//! holds up nothing else. `daemon/src/rules.rs` has the other end.

use lane::{Event, Plan};
use rune::Waker;
use serde_json::Value;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

pub enum News {
    /// The list, under the name it has.
    Docs(String, Option<Value>),
    Changes(Value),
    /// The answer to a request.
    Answer(String, Value),
    Trouble(String),
    Up,
    Down,
}

pub fn run(host: String, commands: Receiver<String>, news: Sender<News>, wake: Waker) {
    let address = host.split(':').next().unwrap_or(&host).to_owned();
    let plan = Plan {
        address, port: crate::deck_net::PORT, hello: String::new(), agreed: |line| line == "lane", blob: |_| None,
        // A new connection says anew what it has.
        keep: |line: &str, age: Duration| !line.starts_with("R ") && age < super::PATIENCE,
        merge: |lines| lines,
    };
    lane::run(plan, commands, move |event| {
        let item = match event {
            Event::Up => Some(News::Up),
            Event::Down => Some(News::Down),
            Event::Line(line) => read(&line),
            Event::Blob(..) => None,
        };
        let Some(item) = item else { return true };
        let listened = news.send(item).is_ok();
        wake();
        listened
    });
}

/// Read here, off the thread that draws.
fn read(line: &str) -> Option<News> {
    let (tag, rest) = line.split_once(' ')?;
    Some(match tag {
        "D" => match rest.split_once(' ') {
            Some((hash, list)) => News::Docs(hash.to_owned(), Some(serde_json::from_str(list).ok()?)),
            None => News::Docs(rest.to_owned(), None),
        },
        "C" => News::Changes(serde_json::from_str(rest).ok()?),
        "A" => { let (id, answer) = rest.split_once(' ')?; News::Answer(id.to_owned(), serde_json::from_str(answer).ok()?) }
        "E" => News::Trouble(rest.to_owned()),
        _ => return None,
    })
}
