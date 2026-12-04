//! Soundtrack and effects (docs/AUDIO.md). `Audio` is the game's one
//! handle: it owns the device (if any) and the `Director`, which turns
//! each tick's state and events into mixer commands and a live-music
//! `Mood`, played by a `Band` in the device's callback.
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
pub use live::{Band, Loader, Mood};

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
        device::Device,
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
                .then(|| device::Device::open(live_wanted()))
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
                out.send(device::Msg::Command(c));
            }
            out.send(device::Msg::Mood(director.mood()));
        }
        #[cfg(not(feature = "audio"))]
        let _ = (game, events);
    }
}

/// The default output device, running a `Band` in its callback.
#[cfg(feature = "audio")]
mod device {
    use std::sync::mpsc::{Receiver, Sender};
    use std::time::Instant;

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SampleFormat, SizedSample};
    use sonomorph::advanced::Command;

    use super::{Band, Cue, Loader, Mood};

    pub enum Msg {
        Command(Command<Cue>),
        Mood(Mood),
    }

    pub struct Device {
        // Dropping the stream stops the sound.
        _stream: cpal::Stream,
        inbox: Sender<Msg>,
    }

    impl Device {
        pub fn open(live: bool) -> Result<Self, String> {
            let device = cpal::default_host()
                .default_output_device()
                .ok_or("no audio output device")?;
            let supported = device.default_output_config().map_err(|e| e.to_string())?;
            let config = supported.config();
            let band = Band::new(config.sample_rate, live, Loader::thread());
            let (inbox, rx) = std::sync::mpsc::channel();
            let stream = match supported.sample_format() {
                SampleFormat::F32 => build::<f32>(&device, &config, band, rx),
                SampleFormat::I16 => build::<i16>(&device, &config, band, rx),
                SampleFormat::U16 => build::<u16>(&device, &config, band, rx),
                SampleFormat::I32 => build::<i32>(&device, &config, band, rx),
                other => return Err(format!("unsupported sample format {other}")),
            }?;
            stream.play().map_err(|e| e.to_string())?;
            Ok(Self {
                _stream: stream,
                inbox,
            })
        }

        /// Never blocks; a dead stream drops it.
        pub fn send(&self, msg: Msg) {
            let _ = self.inbox.send(msg);
        }
    }

    /// The share of a buffer's duration the callback may spend, averaged
    /// over about fifty buffers, before the themes go pre-rendered.
    const MAX_LOAD: f32 = 0.6;

    fn build<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        mut band: Band,
        rx: Receiver<Msg>,
    ) -> Result<cpal::Stream, String> {
        let channels = usize::from(config.channels);
        let rate = config.sample_rate as f32;
        let mut scratch: Vec<f32> = Vec::new();
        let mut load = 0.0f32;
        device
            .build_output_stream(
                config,
                move |data: &mut [T], _| {
                    while let Ok(msg) = rx.try_recv() {
                        match msg {
                            Msg::Command(c) => band.apply(c),
                            Msg::Mood(m) => band.set_mood(m),
                        }
                    }
                    // Grows once to the device's buffer size.
                    scratch.resize(data.len(), 0.0);
                    let start = Instant::now();
                    band.render(&mut scratch, channels);
                    let budget = data.len() as f32 / channels.max(1) as f32 / rate;
                    load += (start.elapsed().as_secs_f32() / budget - load) * 0.02;
                    if load > MAX_LOAD && band.live_cue().is_some() {
                        eprintln!(
                            "megablast: live music took {:.0}% of the audio callback; \
                             playing the pre-rendered loops",
                            load * 100.0
                        );
                        band.disable_live();
                    }
                    for (out, &s) in data.iter_mut().zip(&scratch) {
                        *out = T::from_sample(s);
                    }
                },
                |err| eprintln!("megablast: audio stream: {err}"),
                None,
            )
            .map_err(|e| e.to_string())
    }
}
