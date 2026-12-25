//! Network thread for the YouTube mini-app (`apportd-yt` on port 7671 over `lane`)
//! plus a lightweight HTTP 16:9 thumbnail fetcher against omace's `/thumb` disk cache.

use lane::{Event, Plan};
use rune::Waker;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

pub const PORT: u16 = 7671;

pub enum News {
    Online,
    Offline,
    State(Value, Instant),
    Home(Value),
    Subs(Value),
    Related(Value),
    Answer(String, Value),
    SponsorToast(String),
    Error(String),
}

pub fn run(host: String, commands: Receiver<String>, news: Sender<News>, wake: Waker) {
    let address = host.split(':').next().unwrap_or(&host).to_owned();
    let plan = Plan {
        address,
        port: PORT,
        hello: "S\n".into(),
        agreed: |line| line == "lane",
        blob: |_| None,
        keep,
        merge,
    };
    lane::run(plan, commands, move |event| {
        let item = match event {
            Event::Up => Some(News::Online),
            Event::Down => Some(News::Offline),
            Event::Line(line) => read(&line),
            Event::Blob(..) => None,
        };
        let Some(item) = item else { return true };
        let ok = news.send(item).is_ok();
        wake();
        ok
    });
}

fn keep(line: &str, age: Duration) -> bool {
    !line.starts_with("SUGGEST ") && age < Duration::from_secs(12)
}

fn merge(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        if line.starts_with("VOL ") {
            out.retain(|l| !l.starts_with("VOL "));
        } else if line.starts_with("SEEK ") {
            out.retain(|l| !l.starts_with("SEEK "));
        } else if line.starts_with("SUGGEST ") {
            out.retain(|l| !l.starts_with("SUGGEST "));
        }
        out.push(line);
    }
    out
}

fn read(line: &str) -> Option<News> {
    let (tag, rest) = line.split_once(' ')?;
    Some(match tag {
        "P" => News::State(serde_json::from_str(rest).ok()?, Instant::now()),
        "H" => News::Home(serde_json::from_str(rest).ok()?),
        "SUBS" => News::Subs(serde_json::from_str(rest).ok()?),
        "REL" => News::Related(serde_json::from_str(rest).ok()?),
        "A" => {
            let (id, body) = rest.split_once(' ')?;
            News::Answer(id.to_owned(), serde_json::from_str(body).ok()?)
        }
        "SB" => News::SponsorToast(rest.to_owned()),
        "E" => News::Error(rest.to_owned()),
        _ => return None,
    })
}

pub fn run_thumbs(host: String, wants: Receiver<String>, done: Sender<(String, Vec<u8>)>, wake: Waker) {
    let addr = host.split(':').next().unwrap_or(&host).to_owned();
    while let Ok(url) = wants.recv() {
        let bytes = fetch_thumb(&addr, &url).unwrap_or_default();
        if done.send((url, bytes)).is_err() {
            break;
        }
        wake();
    }
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn fetch_thumb(host: &str, url: &str) -> Option<Vec<u8>> {
    let mut stream = TcpStream::connect((host, PORT)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(6)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(4)));
    let req = format!(
        "GET /thumb?u={} HTTP/1.1\r\nHost: {host}:{PORT}\r\nConnection: close\r\n\r\n",
        pct_encode(url)
    );
    stream.write_all(req.as_bytes()).ok()?;
    let mut buf = Vec::with_capacity(24576);
    stream.read_to_end(&mut buf).ok()?;
    let end = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&buf[..end]).ok()?;
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        return None;
    }
    let body = buf[end + 4..].to_vec();
    if body.len() > 16 { Some(body) } else { None }
}
