//! Soundtrack and effects (docs/AUDIO.md). `Audio` is the game's one
//! handle: it owns the device (if any) and the `Director`, which turns
//! each tick's state and events into Sonomorph mixer commands.
//!
//! Without the `audio` feature, `Audio` is a silent stub with the same
//! interface, so `main.rs` has no `cfg` of its own.

use crate::events::GameEvent;
use crate::game::Game;

#[cfg(feature = "audio")]
mod cue;
#[cfg(feature = "audio")]
pub mod director;

#[cfg(feature = "audio")]
pub use cue::Cue;
#[cfg(feature = "audio")]
pub use director::Director;

/// Mixer settings: Sonomorph's defaults with room for a busy screen
/// (the bead's voices >= 48).
#[cfg(feature = "audio")]
pub fn mixer_config() -> sonomorph::advanced::MixerConfig {
    sonomorph::advanced::MixerConfig {
        voices: 48,
        ..Default::default()
    }
}

/// The game's audio: plays on the default device, or stays silent.
pub struct Audio {
    #[cfg(feature = "audio")]
    live: Option<(
        sonomorph::advanced::Output<Cue>,
        Director,
        Vec<sonomorph::advanced::Command<Cue>>,
    )>,
}

impl Audio {
    /// Opens the default device when `wanted` and `MEGABLAST_MUTE` is not
    /// `1`. Any failure (no device, no ALSA server) means silence, with
    /// one line on stderr.
    pub fn open(wanted: bool) -> Self {
        #[cfg(feature = "audio")]
        {
            let muted = std::env::var("MEGABLAST_MUTE").is_ok_and(|v| v == "1");
            let live = (wanted && !muted)
                .then(|| sonomorph::advanced::Output::open_with(mixer_config()))
                .and_then(|r| r.map_err(|e| eprintln!("megablast: audio off: {e}")).ok())
                .map(|out| (out, Director::default(), Vec::new()));
            Self { live }
        }
        #[cfg(not(feature = "audio"))]
        {
            let _ = wanted;
            Self {}
        }
    }

    /// Feeds one tick: `game` after the tick, `events` the ones it made.
    pub fn update(&mut self, game: &Game, events: &[(u64, GameEvent)]) {
        #[cfg(feature = "audio")]
        if let Some((out, director, commands)) = &mut self.live {
            director.update(game, events, commands);
            for c in commands.drain(..) {
                out.send(c);
            }
        }
        #[cfg(not(feature = "audio"))]
        let _ = (game, events);
    }
}
