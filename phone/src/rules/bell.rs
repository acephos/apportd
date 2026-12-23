//! Whether notices of changes to review can reach the owner. Android's side (android/Watch.kt)
//! says it in `watch/state`; a file `watch/go` makes it ask for what is missing.

use super::*;

#[derive(Default)]
pub struct Bell { pub state: State, read: Option<Instant> }

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// They arrive, or this isn't a phone.
    #[default]
    On,
    /// Android shows none.
    Off,
    /// Android may hold them back while the phone sleeps.
    Naps,
}

fn folder() -> Option<PathBuf> { Some(rune::dirs::AppDirs::new(FOLDER)?.data().join("watch")) }

impl Bell {
    /// Reads how it stands, now and then; true when that changed.
    pub fn look(&mut self) -> bool {
        if self.read.is_some_and(|at| at.elapsed() < Duration::from_millis(600)) { return false; }
        self.read = Some(Instant::now());
        let said = folder().and_then(|d| std::fs::read_to_string(d.join("state")).ok());
        let now = match said.as_deref() { Some("off") => State::Off, Some("naps") => State::Naps, _ => State::On };
        std::mem::replace(&mut self.state, now) != now
    }

    pub fn ask(&self) { if let Some(d) = folder() { let _ = std::fs::write(d.join("go"), ""); } }
}
