//! The computer's address, kept by apportd for every mini-app, and the first screen that asks for
//! it. Nothing past this screen shows until the computer has answered on that address.

use super::ui::*;
use super::*;
use rune::{icon, text_input};

/// How long the first answer may take before the screen says something is wrong.
const FIRST: f64 = 4.0;
/// How long a dropped link may stay down before pages give way to this screen again. Wi-Fi here
/// loses a few packets in a hundred, so short drops leave the page where it is.
const GRACE: f64 = 20.0;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Gate {
    /// The computer answers: the pages show.
    Open,
    /// No address yet.
    #[default]
    Ask,
    /// Waiting for the first answer.
    Connecting,
    /// No answer: the address stays filled in and apportd keeps trying by itself.
    Failed,
}

/// What was wrong with what was typed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Bad {
    Shape,
    Own,
}

/// The connection's part of apportd's state.
#[derive(Default)]
pub struct Link {
    pub gate: Gate,
    /// The computer at this address has answered since the address was set.
    pub answered: bool,
    /// When the link went down or the address changed; infinity until the next poll stamps it.
    pub down_at: f64,
    pub bad: Option<Bad>,
}

impl Link {
    pub fn starting() -> Self { Self { down_at: f64::INFINITY, ..Self::default() } }

    /// Works out what shows; true when that changed.
    pub fn settle(&mut self, host: &str, online: bool, clock: f64, tx: &mut Tx) -> bool {
        if self.down_at == f64::INFINITY { self.down_at = clock; }
        let gate = if host.is_empty() {
            Gate::Ask
        } else if self.answered && online {
            Gate::Open
        } else {
            let wait = if self.answered { GRACE } else { FIRST };
            if clock - self.down_at >= wait {
                Gate::Failed
            } else {
                tx.wake_at(self.down_at + wait);
                if self.answered { Gate::Open } else { Gate::Connecting }
            }
        };
        let changed = gate != self.gate;
        self.gate = gate;
        changed
    }
}

/// What was typed, without a scheme or a trailing slash.
fn cleaned(typed: &str) -> String {
    typed.trim().trim_start_matches("http://").trim_end_matches('/').to_owned()
}

/// A Tailscale address (100.x.y.z) or a machine name, with an optional port.
fn looks_like_address(a: &str) -> bool {
    let host = a.split(':').next().unwrap_or_default();
    !host.is_empty() && host.len() <= 253 && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && !host.starts_with(['.', '-']) && !host.ends_with(['.', '-'])
}

/// The Tailscale app shows this device's own address first, so that is the one people copy.
fn is_this_device(address: &str) -> bool {
    let host = address.split(':').next().unwrap_or_default();
    host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| !ip.is_unspecified() && !ip.is_loopback() && std::net::UdpSocket::bind((ip, 0)).is_ok())
}

impl Apportd {
    /// Takes what was typed on this screen or in Settings: a sound address becomes everyone's.
    pub fn take_typed(&mut self, tx: &mut Tx) {
        let next = cleaned(&self.deck.host_edit.text);
        if next.is_empty() { return; }
        self.link.bad = if !looks_like_address(&next) { Some(Bad::Shape) } else if is_this_device(&next) { Some(Bad::Own) } else { None };
        if self.link.bad.is_none() {
            self.set_host(next);
            self.route = Route::Home;
        }
        tx.instant();
    }
}

/// The first screen, in Doom's design: asking, connecting, or saying what is wrong.
pub fn view(s: &Apportd, w: f32, h: f32) -> El {
    let (link, host) = (&s.link, &s.deck.host);
    if link.gate == Gate::Connecting {
        let words = col().items_center().gap(8.0).child(title("Connecting"))
            .child(centred(body(format!("Looking for the computer at {host}"), dim()), w - 40.0));
        return col().w(w).h(h).items_center().pt(h * 0.1).gap(26.0).child(icon(&icons::DESKTOP, 56.0).color(dim())).child(words);
    }
    let (help, tint) = match (link.bad, link.gate) {
        (Some(Bad::Own), _) => ("That is this device's own address. In the Tailscale app, tap the computer in the list and copy the address shown there.".to_owned(), orange()),
        (Some(Bad::Shape), _) => ("That isn't an address. The computer's looks like 100.x.y.z: in the Tailscale app, tap the computer in the list to see it.".to_owned(), orange()),
        (None, Gate::Failed) => (format!("No answer from {host}. Check that Tailscale is on, here and on the computer, and that this is the computer's address. Trying again by itself."), orange()),
        _ => ("In the Tailscale app, tap the computer in the list and type its address here, not the one at the top: that is this device.".to_owned(), dim()),
    };
    let head = if link.gate == Gate::Failed && link.bad.is_none() { "Can't reach the computer" } else { "Find the computer" };
    let words = col().items_center().gap(8.0).child(title(head)).child(centred(body(help, tint), w - 40.0));
    let input = text_input(&s.deck.host_edit, TextStyle::new(17.0, 500.0)).single_line()
        .color(ink()).w(w).h(54.0).px(16.0).py(15.0).radius(19.0).fill(raised())
        .on_edit(|s: &mut Apportd| &mut s.deck.host_edit).key("where").label("Computer address").placeholder("100.x.y.z", dim())
        .on_submit(|s: &mut Apportd, tx: &mut Tx| s.take_typed(tx));
    col().w(w).h(h).items_center().pt(h * 0.1).gap(26.0).child(icon(&icons::DESKTOP, 56.0).color(ink())).child(words)
        .child(col().gap(GAP).child(input).child(plain_on::<Apportd>("connect", "Connect", (w, 54.0), true, |s, tx| s.take_typed(tx))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_told_from_other_words() {
        for good in ["100.64.0.1", "100.64.0.1:7668", "omace", "omace.tail1234.ts.net"] { assert!(looks_like_address(good), "{good}"); }
        for bad in ["", "hello there", "100.64.0.1/apk", ".omace", "omace-", "http//x"] { assert!(!looks_like_address(bad), "{bad}"); }
        assert_eq!(cleaned(" http://100.64.0.1/ "), "100.64.0.1");
    }

    #[test]
    fn this_device_is_not_the_computer() {
        assert!(!is_this_device("127.0.0.1"));
        assert!(!is_this_device("192.0.2.77"));
    }
}
