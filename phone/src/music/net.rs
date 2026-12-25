//! Network thread for the Music mini-app (`apportd-music` on port 7670 over `lane`)
//! plus a lightweight HTTP cover-art fetcher against omace's `/art` disk cache.

use lane::{Event, Plan};
use rune::Waker;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

pub const PORT: u16 = 7670;

pub enum News {
    Online,
    Offline,
    State(Value, Instant),
    Queue(Value),
    Home(Value),
    Explore(Value),
    Playlists(Value),
    RadioChips(Value),
    Answer(String, Value),
    Lyrics(String, Value),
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
    !line.starts_with("PRELOAD ") && !line.starts_with("SUGGEST ") && age < Duration::from_secs(12)
}

/// Keeps only the newest volume or seek value while dragging, preserving transport presses in order.
fn merge(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        if line.starts_with("VOL ") {
            out.retain(|l| !l.starts_with("VOL "));
        } else if line.starts_with("SEEK ") {
            out.retain(|l| !l.starts_with("SEEK "));
        } else if line.starts_with("PRELOAD ") {
            out.retain(|l| !l.starts_with("PRELOAD "));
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
        "Q" => News::Queue(serde_json::from_str(rest).ok()?),
        "H" => News::Home(serde_json::from_str(rest).ok()?),
        "EX" => News::Explore(serde_json::from_str(rest).ok()?),
        "L" => News::Playlists(serde_json::from_str(rest).ok()?),
        "RC" => News::RadioChips(serde_json::from_str(rest).ok()?),
        "A" => {
            let (id, body) = rest.split_once(' ')?;
            News::Answer(id.to_owned(), serde_json::from_str(body).ok()?)
        }
        "LY" => {
            let (vid, body) = rest.split_once(' ')?;
            News::Lyrics(vid.to_owned(), serde_json::from_str(body).ok()?)
        }
        "E" => News::Error(rest.to_owned()),
        _ => return None,
    })
}

/// Background worker that downloads square JPEG cover art from `http://<host>:7670/art?u=...&s=...`.
pub fn run_art(host: String, wants: Receiver<(String, u16)>, done: Sender<(String, Vec<u8>)>, wake: Waker) {
    let addr = host.split(':').next().unwrap_or(&host).to_owned();
    while let Ok((url, size)) = wants.recv() {
        let key = format!("{size}:{url}");
        let bytes = fetch_art(&addr, &url, size).unwrap_or_default();
        if done.send((key, bytes)).is_err() {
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

fn fetch_art(host: &str, url: &str, size: u16) -> Option<Vec<u8>> {
    let mut stream = TcpStream::connect((host, PORT)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(6)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(4)));
    let req = format!(
        "GET /art?u={}&s={size} HTTP/1.1\r\nHost: {host}:{PORT}\r\nConnection: close\r\n\r\n",
        pct_encode(url)
    );
    stream.write_all(req.as_bytes()).ok()?;
    let mut buf = Vec::with_capacity(16384);
    stream.read_to_end(&mut buf).ok()?;
    let end = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&buf[..end]).ok()?;
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        return None;
    }
    let body = buf[end + 4..].to_vec();
    if body.len() >= 3 && body[0] == 0xFF && body[1] == 0xD8 && body[2] == 0xFF {
        Some(body)
    } else {
        None
    }
}
