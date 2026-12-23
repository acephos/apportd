//! What apportd says and hears over `lane`: walls, the computers' state, controls and jobs.

use crate::system::ANSWER;
use lane::{Event, Plan};
use rune::Waker;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

pub const PORT: u16 = 7668;

pub enum DeckNews {
    /// The wall that is on, and when that was heard.
    Look(String, Instant),
    /// The versionCode of the apportd the computer serves.
    Version(u32),
    /// Both computers' state, while a system page is open.
    State(crate::system::Snapshot),
    /// Why the state can't be had.
    Trouble(String),
    /// The newest change to a control is over (who, what, whether it was made).
    Done(String, String, bool),
    /// A job stop that worked or not.
    Stopped(String, bool),
    /// The end of a job's log.
    Log(String, String),
    /// How gaming on acephos stands, and the answer to a wish about it.
    Game(crate::game::Said),
    Wished(String, crate::game::Answer),
    /// How many changes to the rules wait for the owner.
    Waiting(usize),
    Online,
    Offline,
}

pub fn run(host: String, commands: Receiver<String>, news: Sender<DeckNews>, wake: Waker) {
    // The address may name another port: that one is Doom's.
    let address = host.split(':').next().unwrap_or(&host).to_owned();
    let plan = Plan { address, port: PORT, hello: "S\n".into(), agreed: |line| line == "lane", blob: |_| None, keep, merge };
    lane::run(plan, commands, move |event| {
        let item = match event {
            Event::Up => Some(DeckNews::Online),
            Event::Down => Some(DeckNews::Offline),
            Event::Line(line) => read(&line),
            Event::Blob(..) => None,
        };
        let Some(item) = item else { return true };
        let listened = news.send(item).is_ok();
        wake();
        listened
    });
}

/// What still counts after a drop. A change that waited as long as an answer may take was shown as
/// failed, so it must not happen; which page is open is said anew on every connection.
fn keep(line: &str, age: Duration) -> bool { !line.starts_with("W ") && age < if line.starts_with("M ") { crate::game::FRESH } else { ANSWER } }

/// Of the values a control was given while sending, only the newest goes out.
fn merge(lines: Vec<String>) -> Vec<String> {
    let control = |line: &str| line.strip_prefix("C ").and_then(|l| l.rsplit_once(' ')).map(|(c, _)| c.to_owned()).filter(|c| !c.ends_with("media"));
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        if let Some(c) = control(&line) { out.retain(|l| control(l).as_ref() != Some(&c)); }
        out.push(line);
    }
    out
}

/// `L look`, `V code`, and about the computers `D json`, `E why`, `R who what ok|no`, `K id ok|no`, `O json`.
fn read(line: &str) -> Option<DeckNews> {
    let (tag, rest) = line.split_once(' ')?;
    Some(match tag {
        "L" => DeckNews::Look(rest.to_owned(), Instant::now()),
        "M" => DeckNews::Game(crate::game::read(rest)?),
        "Y" => { let (id, answer) = crate::game::read_answer(rest)?; DeckNews::Wished(id, answer) }
        "V" => DeckNews::Version(rest.parse().ok()?),
        "D" => DeckNews::State(crate::system::parse(rest)?),
        "N" => DeckNews::Waiting(serde_json::from_str::<serde_json::Value>(rest).ok()?.as_array()?.len()),
        "E" => DeckNews::Trouble(rest.to_owned()),
        "R" => { let mut w = rest.split(' '); DeckNews::Done(w.next()?.to_owned(), w.next()?.to_owned(), w.next()? == "ok") }
        "K" => { let (id, ok) = rest.split_once(' ')?; DeckNews::Stopped(id.to_owned(), ok == "ok") }
        "O" => {
            let v: serde_json::Value = serde_json::from_str(rest).ok()?;
            DeckNews::Log(v["id"].as_str()?.to_owned(), v["log"].as_str().unwrap_or_default().to_owned())
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_value_of_a_control_goes_out() {
        let join = |lines: &[&str]| merge(lines.iter().map(|l| (*l).to_owned()).collect()).join(",");
        assert_eq!(join(&["C omace volume 1", "C omace fans 3", "C omace volume 2"]), "C omace fans 3,C omace volume 2");
        assert_eq!(join(&["C omace media next", "C omace media next", "L eyes", "L calm"]), "C omace media next,C omace media next,L eyes,L calm");
        assert_eq!(join(&["C omace volume 1", "C both volume 2"]), "C omace volume 1,C both volume 2");
    }
}
