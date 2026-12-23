//! Whose yes it is: a tap counts only for the button the owner had time to see. When what the buttons
//! stand for changes, by an answer or by the list, they rest, and each tap meanwhile makes the rest longer:
//! somebody who goes on tapping has not looked yet.

use std::time::{Duration, Instant};

/// After the buttons began to mean something else under the finger.
const CHANGED: Duration = Duration::from_millis(1500);
/// After the owner's own step to another page: enough for the second half of a double tap.
const OPENED: Duration = Duration::from_millis(600);

#[derive(Default)]
pub struct Care {
    /// What the buttons on screen stand for; empty while there are none.
    offer: String,
    rest: Option<(Instant, Duration)>,
    /// Whether a tap was turned away in this rest.
    pub hasty: bool,
}

impl Care {
    /// The owner went to another page, or closed something that lay over the buttons.
    pub fn opened(&mut self, offer: String, now: Instant) { *self = Self { offer, rest: Some((now + OPENED, OPENED)), hasty: false }; }

    /// What the buttons stand for now. True when that is something else than before.
    pub fn see(&mut self, offer: String, now: Instant) -> bool {
        if self.offer == offer { return false; }
        // Buttons that were not there before, as when the page has loaded, took nobody's place.
        if self.offer.is_empty() { self.opened(offer, now); return true; }
        *self = Self { offer, rest: Some((now + CHANGED, CHANGED)), hasty: self.hasty && self.resting(now) };
        true
    }

    /// Whether a tap counts.
    pub fn tap(&mut self, now: Instant) -> bool {
        if !self.resting(now) { return true; }
        if let Some((until, long)) = &mut self.rest { *until = now + *long; }
        self.hasty = true;
        false
    }

    /// How long until the buttons work again; ends the rest when it is over.
    pub fn left(&mut self, now: Instant) -> Option<Duration> {
        if self.resting(now) { return self.rest.map(|r| r.0 - now); }
        (self.rest, self.hasty) = (None, false);
        None
    }

    fn resting(&self, now: Instant) -> bool { self.rest.is_some_and(|r| now < r.0) }

    /// Whether the buttons show that they rest. Not after the owner's own step: that would only flicker.
    pub fn dim(&self) -> bool { self.rest.is_some_and(|r| r.1 == CHANGED) || self.hasty }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taps_that_go_on_never_reach_the_next_button() {
        for apart in [100, 250, 500, 1000, 1400] {
            let (mut care, mut now) = (Care::default(), Instant::now());
            care.opened("approve".into(), now);
            now += Duration::from_secs(2);
            assert!(care.tap(now), "the first tap counts");
            now += Duration::from_millis(apart);
            assert!(care.see("undo".into(), now) && care.dim());
            for _ in 0..8 { now += Duration::from_millis(apart); assert!(!care.tap(now) && care.hasty, "{apart} ms apart"); }
            now += CHANGED;
            assert!(care.left(now).is_none() && !care.dim() && care.tap(now), "a tap after a look counts");
        }
    }

    #[test]
    fn a_double_tap_that_opened_a_page_ends_there() {
        let (mut care, now) = (Care::default(), Instant::now());
        care.opened("approve".into(), now);
        assert!(!care.dim() && !care.see("approve".into(), now));
        assert!(!care.tap(now + Duration::from_millis(250)));
        assert!(care.tap(now + Duration::from_millis(900)));
    }
}
