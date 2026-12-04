//! `audiocap`: plays a seeded autopilot game headless and mixes its audio
//! offline into a WAV, with the same `Director` and mixer settings the game
//! uses, so QA can hear a run without a window or a sound card.
//!
//! ```text
//! audiocap [--seed N] [--skill S] [--seconds S] [--out FILE.wav]
//! ```
//!
//! stderr lists every music change and stinger (warning, clear, gameover,
//! victory) with its time and game state.
//!
//! Same arguments => the same file: the simulation, the bot and the mixer
//! are all deterministic, and nothing here reads a clock.

use std::io::Write;
use std::process::ExitCode;

use megablast::audio::{mixer_config, Cue, Director};
use megablast::game::Game;
use megablast::playtest::{Autopilot, Skill};
use megablast::{FIXED_DT, TICKS_PER_SECOND};
use sonomorph::advanced::{Command, Mixer};

const RATE: u32 = 48_000;
const FRAMES_PER_TICK: usize = (RATE / TICKS_PER_SECOND) as usize;

const USAGE: &str = "\
usage: audiocap [--seed N] [--skill novice|average|expert] [--seconds S] [--out FILE]

  --seed N      game and bot seed (default 1)
  --skill S     autopilot skill (default expert)
  --seconds S   simulated seconds to capture (default 120)
  --out FILE    16-bit stereo 48 kHz WAV (default audiocap.wav)";

fn main() -> ExitCode {
    let (mut seed, mut skill, mut seconds) = (1u64, Skill::Expert, 120.0f64);
    let mut out = String::from("audiocap.wav");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let ok = match (arg.as_str(), it.next()) {
            ("--seed", Some(v)) => v.parse().map(|v| seed = v).is_ok(),
            ("--skill", Some(v)) => v.parse().map(|v| skill = v).is_ok(),
            ("--seconds", Some(v)) => v
                .parse()
                .ok()
                .filter(|s: &f64| s.is_finite() && *s > 0.0)
                .map(|s| seconds = s)
                .is_some(),
            ("--out", Some(v)) => {
                out = v.clone();
                true
            }
            _ => false,
        };
        if !ok {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    }

    let mut game = Game::with_seed(seed);
    let mut bot = Autopilot::new(seed, skill);
    let mut director = Director::default();
    let mut mixer: Mixer<Cue> = Mixer::with_config(mixer_config(), RATE);
    let ticks = (seconds * f64::from(TICKS_PER_SECOND)) as u64;
    let mut events = Vec::new();
    let mut commands = Vec::new();
    let mut frame = vec![0.0f32; FRAMES_PER_TICK * 2];
    let mut pcm: Vec<i16> = Vec::with_capacity(ticks as usize * frame.len());
    for tick in 0..ticks {
        let input = bot.input(&game);
        game.tick(&input, FIXED_DT);
        events.clear();
        events.extend(game.events.drain(..).map(|e| (game.world_ticks, e)));
        director.update(&game, &events, &mut commands);
        for c in commands.drain(..) {
            let t = tick as f64 / f64::from(TICKS_PER_SECOND);
            match &c {
                Command::Music(m) => {
                    eprintln!("audiocap: {t:7.2} s  {:?} -> music {m:?}", game.state)
                }
                // The stingers: the cue sequence QA checks (AUDIO.md).
                Command::Play { sound, .. }
                    if matches!(
                        sound,
                        Cue::Warning | Cue::Clear | Cue::GameOver | Cue::Victory
                    ) =>
                {
                    eprintln!("audiocap: {t:7.2} s  {:?} -> stinger {sound:?}", game.state)
                }
                _ => {}
            }
            mixer.apply(c);
        }
        mixer.render(&mut frame, 2);
        pcm.extend(frame.iter().map(|s| (s.clamp(-1.0, 1.0) * 32_767.0) as i16));
    }

    if let Err(e) = write_wav(&out, &pcm) {
        eprintln!("audiocap: {out}: {e}");
        return ExitCode::FAILURE;
    }
    eprintln!(
        "audiocap: {seconds} s of seed {seed} ({skill:?}) -> {out}; ended in {:?}, sector {}",
        game.state, game.sector
    );
    ExitCode::SUCCESS
}

/// 16-bit stereo PCM at `RATE`.
fn write_wav(path: &str, pcm: &[i16]) -> std::io::Result<()> {
    let data = (pcm.len() * 2) as u32;
    let mut w = std::io::BufWriter::new(std::fs::File::create(path)?);
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + data).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    for field in [16u32.to_le_bytes(), [1, 0, 2, 0]] {
        w.write_all(&field)?; // fmt size; PCM, 2 channels
    }
    w.write_all(&RATE.to_le_bytes())?;
    w.write_all(&(RATE * 4).to_le_bytes())?;
    w.write_all(&[4, 0, 16, 0])?; // block align, bits
    w.write_all(b"data")?;
    w.write_all(&data.to_le_bytes())?;
    for s in pcm {
        w.write_all(&s.to_le_bytes())?;
    }
    w.flush()
}
