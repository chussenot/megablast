//! Soundtrack and effects (docs/AUDIO.md). `Audio` is the game's one
//! handle: it owns the device (if any) and the `Director`, which turns
//! each tick's state and events into mixer commands and a live-music
//! `Mood`, played by a `Band` in the callback of Sonomorph's device.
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
pub mod live;

#[cfg(feature = "audio")]
pub use cue::Cue;
#[cfg(feature = "audio")]
pub use director::Director;
#[cfg(feature = "audio")]
pub use live::{Band, Loader, Mood, Msg};

/// Mixer settings: Sonomorph's defaults with room for a busy screen
/// (the bead's voices >= 48).
#[cfg(feature = "audio")]
pub fn mixer_config() -> sonomorph::advanced::MixerConfig {
    sonomorph::advanced::MixerConfig {
        voices: 48,
        ..Default::default()
    }
}

/// Whether the sector and boss themes play live (`MEGABLAST_LIVE=0`: the
/// pre-rendered loops, as before live music).
#[cfg(feature = "audio")]
pub fn live_wanted() -> bool {
    std::env::var("MEGABLAST_LIVE").map_or(true, |v| v != "0")
}

/// The game's audio: plays on the default device, or stays silent.
pub struct Audio {
    #[cfg(feature = "audio")]
    live: Option<(
        sonomorph::output::Device<Msg>,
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
                .then(|| {
                    sonomorph::output::Device::open(|rate| {
                        guard::Guarded::new(Band::new(rate, live_wanted(), Loader::thread()))
                    })
                })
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

    /// The Bash Games splash's sting (`audio/music/logo/`), on the splash's
    /// first frame. It holds the music, so the title theme waits for it.
    pub fn logo(&mut self) {
        #[cfg(feature = "audio")]
        if let Some((out, ..)) = &mut self.live {
            out.send(Msg::Command(sonomorph::advanced::Command::Play {
                sound: Cue::Logo,
                gain: 1.0,
                pan: 0.0,
                pitch: 1.0,
                duck: 0.0,
            }));
        }
    }

    /// A skipped splash cuts its sting.
    pub fn cut_logo(&mut self) {
        #[cfg(feature = "audio")]
        if let Some((out, ..)) = &mut self.live {
            out.send(Msg::Command(sonomorph::advanced::Command::CutHeld));
        }
    }

    /// Feeds one tick: `game` after the tick, `events` the ones it made.
    pub fn update(&mut self, game: &Game, events: &[(u64, GameEvent)]) {
        #[cfg(feature = "audio")]
        if let Some((out, director, commands)) = &mut self.live {
            director.update(game, events, commands);
            for c in commands.drain(..) {
                out.send(Msg::Command(c));
            }
            out.send(Msg::Mood(director.mood()));
        }
        #[cfg(not(feature = "audio"))]
        let _ = (game, events);
    }
}

/// The band under the CPU guard (docs/AUDIO.md, "Fallbacks"): the device
/// runs this.
#[cfg(feature = "audio")]
mod guard {
    use std::time::Instant;

    use sonomorph::output::Mix;

    use super::{Band, Msg};

    /// The share of a buffer's duration the callback may spend, averaged
    /// over about fifty buffers, before the themes go pre-rendered.
    const MAX_LOAD: f32 = 0.6;

    /// A `Band` that times its own render against the buffer's duration
    /// and, past [`MAX_LOAD`], plays every loop pre-rendered from then on.
    pub struct Guarded {
        band: Band,
        load: f32,
    }

    impl Guarded {
        pub fn new(band: Band) -> Self {
            Self { band, load: 0.0 }
        }

        /// Notes a render of `frames` that took `secs`; true when the
        /// averaged load has passed the limit.
        fn overloaded(&mut self, secs: f32, frames: usize) -> bool {
            let budget = frames as f32 / self.band.rate() as f32;
            self.load += (secs / budget - self.load) * 0.02;
            self.load > MAX_LOAD
        }
    }

    impl Mix for Guarded {
        type Command = Msg;

        fn apply(&mut self, msg: Msg) {
            Mix::apply(&mut self.band, msg);
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let start = Instant::now();
            self.band.render(out, channels);
            let frames = out.len() / channels.max(1);
            if self.overloaded(start.elapsed().as_secs_f32(), frames)
                && self.band.live_cue().is_some()
            {
                eprintln!(
                    "megablast: live music took {:.0}% of the audio callback; \
                     playing the pre-rendered loops",
                    self.load * 100.0
                );
                self.band.disable_live();
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::audio::Loader;

        #[test]
        fn the_guard_trips_on_a_sustained_load_not_a_spike() {
            let mut g = Guarded::new(Band::new(48_000, true, Loader::inline()));
            // A few buffers at four times real time are a spike, not a
            // load.
            for _ in 0..3 {
                assert!(!g.overloaded(0.04, 480), "{}", g.load);
            }
            // Half of real time, for a hundred buffers, stays under.
            for _ in 0..100 {
                assert!(!g.overloaded(0.005, 480), "{}", g.load);
            }
            // Ninety per cent, sustained, trips it within about fifty.
            let trips = (0..100).position(|_| g.overloaded(0.009, 480));
            assert!(trips.is_some_and(|n| n < 60), "{trips:?}");
        }
    }
}
