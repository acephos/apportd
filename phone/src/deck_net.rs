//! Persistent `APPORT1` TCP_NODELAY client for sub-millisecond dual-monitor wall switching.

use rune::Waker;
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

pub const PORT: u16 = 7668;
/// How often the phone pings; the computer answers each one.
const PING: Duration = Duration::from_secs(8);
/// Silence this long means the link is gone even if nothing closed it (Wi-Fi dropped, phone slept).
const SILENCE: Duration = Duration::from_secs(25);

pub enum DeckNews {
    Look(String, Option<u16>),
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
    Online,
    Offline,
}

pub fn run(host: String, commands: Receiver<String>, news: Sender<DeckNews>, wake: Waker) {
    let mut wait = Duration::ZERO;
    let mut pending: Option<String> = None;
    let mut down = Instant::now();
    loop {
        if pending.is_none() {
            match commands.recv_timeout(wait) {
                Ok(cmd) => pending = Some(cmd),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        if let Ok(stream) = connect(&host) {
            wait = Duration::ZERO;
            // A change that waited too long was already shown as failed: it must not happen now.
            let late = down.elapsed() >= crate::system::ANSWER;
            let first = pending.take().into_iter().chain(commands.try_iter()).filter(|c| !(late && c.starts_with("C "))).collect();
            let _ = news.send(DeckNews::Online);
            wake();
            talk(stream, first, &commands, &news, &wake);
            down = Instant::now();
        }
        wait = if wait.is_zero() {
            Duration::from_millis(250)
        } else {
            (wait * 2).min(Duration::from_secs(5))
        };
        if news.send(DeckNews::Offline).is_err() {
            return;
        }
        wake();
    }
}

fn connect(host: &str) -> std::io::Result<TcpStream> {
    let clean = host.split(':').next().unwrap_or(host);
    let full = format!("{clean}:{PORT}");
    let to = full.to_socket_addrs()?.next().ok_or(std::io::ErrorKind::NotFound)?;
    let stream = TcpStream::connect_timeout(&to, Duration::from_secs(3))?;
    stream.set_nodelay(true)?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    Ok(stream)
}

fn talk(
    mut stream: TcpStream,
    first: Vec<String>,
    commands: &Receiver<String>,
    news: &Sender<DeckNews>,
    wake: &Waker,
) {
    let Ok(reading) = stream.try_clone() else { return };
    let _ = reading.set_read_timeout(Some(SILENCE));
    let (sent_at_tx, sent_at_rx) = std::sync::mpsc::channel::<Instant>();
    let (news_r, wake_r) = (news.clone(), wake.clone());
    // Set when the reader stops, so the writer gives up at once instead of at its next ping.
    let gone = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let gone_r = gone.clone();
    let reader = std::thread::spawn(move || {
        let _gone = Flag(gone_r);
        let mut r = BufReader::new(reading);
        let mut line = String::new();
        loop {
            line.clear();
            let Ok(n) = r.read_line(&mut line) else { break };
            if n == 0 {
                break;
            }
            let trimmed = line.trim();
            if let Some(look) = trimmed.strip_prefix("L ") {
                let rtt = sent_at_rx
                    .try_recv()
                    .ok()
                    .map(|t0| t0.elapsed().as_millis().min(9999) as u16);
                if news_r.send(DeckNews::Look(look.to_owned(), rtt)).is_err() {
                    break;
                }
                wake_r();
            } else if let Some(v) = trimmed.strip_prefix("V ").and_then(|v| v.parse().ok()) {
                if news_r.send(DeckNews::Version(v)).is_err() {
                    break;
                }
                wake_r();
            } else if let Some(item) = system_news(trimmed) {
                if news_r.send(item).is_err() {
                    break;
                }
                wake_r();
            }
        }
    });

    // Immediately query live look (and send any queued tap).
    if stream.write_all(b"S\n").is_err() {
        let _ = stream.shutdown(Shutdown::Both);
        let _ = reader.join();
        return;
    }
    for cmd in first {
        if cmd.starts_with("L ") { let _ = sent_at_tx.send(Instant::now()); }
        if stream.write_all(format!("{cmd}\n").as_bytes()).is_err() {
            let _ = stream.shutdown(Shutdown::Both);
            let _ = reader.join();
            return;
        }
    }

    let mut pinged = Instant::now();
    loop {
        if gone.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        match commands.recv_timeout(Duration::from_secs(1)) {
            Ok(cmd) => {
                if cmd.starts_with("L ") { let _ = sent_at_tx.send(Instant::now()); }
                if stream.write_all(format!("{cmd}\n").as_bytes()).is_err() {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if pinged.elapsed() >= PING {
                    pinged = Instant::now();
                    if stream.write_all(b"P\n").is_err() {
                        break;
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
    let _ = reader.join();
}

/// Raises its flag when dropped, however the reader ends.
struct Flag(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Drop for Flag {
    fn drop(&mut self) { self.0.store(true, std::sync::atomic::Ordering::Relaxed); }
}

/// A line about the computers: `D json`, `E why`, `R who what ok|no`, `K id ok|no`, `O json`.
fn system_news(line: &str) -> Option<DeckNews> {
    let (tag, rest) = line.split_once(' ')?;
    Some(match tag {
        "D" => DeckNews::State(crate::system::parse(rest)?),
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
