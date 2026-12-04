//! `audiocap`: plays a seeded autopilot game headless and mixes its audio
//! offline into a WAV, with the same `Director` and mixer settings the game
//! uses, so QA can hear a run without a window or a sound card.
//!
//! ```text
//! audiocap [--seed N] [--skill S] [--seconds S] [--out FILE.wav]
//!          [--live on|off] [--mood on|off|cutoff|drums|danger|key] [--trace FILE.csv]
//!          [--fx off]
//! ```
//!
//! stderr lists every music change and stinger (warning, clear, gameover,
//! victory) with its time and game state, and at the end the render's
//! cost as a share of real time (the audio callback's load).
//!
//! Same arguments => the same file: the simulation, the bot, the mixer
//! and the live studios (opened in line, never on a thread) are all
//! deterministic. The clock is read only to report the cost.

use std::io::Write;
use std::process::ExitCode;

use std::time::Instant;

use megablast::audio::{Band, Cue, Director, Loader, Mood};
use megablast::game::Game;
use megablast::playtest::{Autopilot, Skill};
use megablast::{FIXED_DT, TICKS_PER_SECOND};
use sonomorph::advanced::Command;

const RATE: u32 = 48_000;
const FRAMES_PER_TICK: usize = (RATE / TICKS_PER_SECOND) as usize;

const USAGE: &str = "\
usage: audiocap [--seed N] [--skill novice|average|expert] [--seconds S] [--out FILE]
                [--live on|off] [--mood on|off|cutoff|drums|danger|key] [--trace FILE]
                [--fx off]

  --seed N      game and bot seed (default 1)
  --skill S     autopilot skill (default expert)
  --seconds S   simulated seconds to capture (default 120)
  --out FILE    16-bit stereo 48 kHz WAV (default audiocap.wav)
  --live off    the sector and boss themes pre-rendered, as before live music
  --mood off    live themes as composed: the game moves nothing
  --mood M      only one mapping (cutoff, drums, danger, key), to measure it
  --fx off      no effects or stingers: the music alone, to measure it
  --trace FILE  CSV, every 0.25 s: the game state and mood, and the music's
                level and brightness, to measure the mappings";

fn main() -> ExitCode {
    let (mut seed, mut skill, mut seconds) = (1u64, Skill::Expert, 120.0f64);
    let mut out = String::from("audiocap.wav");
    let (mut live, mut fx, mut trace) = (true, true, None::<String>);
    let mut mask = String::from("on");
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
            ("--live", Some(v)) => on_off(v).map(|b| live = b).is_some(),
            ("--fx", Some(v)) => on_off(v).map(|b| fx = b).is_some(),
            ("--mood", Some(v)) => {
                mask = v.clone();
                ["on", "off", "cutoff", "drums", "danger", "key"].contains(&v.as_str())
            }
            ("--trace", Some(v)) => {
                trace = Some(v.clone());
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
    let mut band = Band::new(RATE, live, Loader::inline());
    band.apply(Command::Enable {
        effects: fx,
        music: true,
    });
    let mut csv = String::from(
        "t,state,bullets,multiplier,hull,boss_phase,live,cutoff,drums_db,danger,cents,rms_db,hf_db\n",
    );
    let (mut window, mut lp) = (Vec::new(), [0.0f32; 2]);
    let ticks = (seconds * f64::from(TICKS_PER_SECOND)) as u64;
    let mut spent = Vec::with_capacity(ticks as usize);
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
            band.apply(c);
        }
        band.set_mood(masked(director.mood(), &mask));
        let start = Instant::now();
        band.render(&mut frame, 2);
        spent.push(start.elapsed().as_secs_f64());
        if trace.is_some() {
            window.extend_from_slice(&frame);
            if window.len() >= RATE as usize / 2 {
                trace_line(&mut csv, tick, &game, &band, &director, &window, &mut lp);
                window.clear();
            }
        }
        pcm.extend(frame.iter().map(|s| (s.clamp(-1.0, 1.0) * 32_767.0) as i16));
    }

    // The cost of a tick's render against its 16.7 ms: the audio
    // callback's load. The worst ticks open a studio in line (a device
    // opens it on a thread), so the percentiles are the callback's figure.
    let tick_secs = 1.0 / f64::from(TICKS_PER_SECOND);
    let mean = spent.iter().sum::<f64>() / spent.len().max(1) as f64;
    spent.sort_by(f64::total_cmp);
    let at = |q: f64| {
        spent
            .get((q * (spent.len() as f64 - 1.0)) as usize)
            .copied()
            .unwrap_or(0.0)
    };
    eprintln!(
        "audiocap: render load {:.1}% mean, {:.1}% p99, {:.1}% p99.9, {:.0}% max (a tick that opens a studio)",
        mean / tick_secs * 100.0,
        at(0.99) / tick_secs * 100.0,
        at(0.999) / tick_secs * 100.0,
        at(1.0) / tick_secs * 100.0
    );
    if let Some(path) = &trace {
        if let Err(e) = std::fs::write(path, &csv) {
            eprintln!("audiocap: {path}: {e}");
            return ExitCode::FAILURE;
        }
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

/// The mood with only the mappings `mask` names (`on`: all of them).
fn masked(m: Mood, mask: &str) -> Mood {
    let none = Mood::default();
    match mask {
        "on" => m,
        "cutoff" => Mood {
            cutoff: m.cutoff,
            ..none
        },
        "drums" => Mood {
            drums_db: m.drums_db,
            ..none
        },
        "danger" => Mood {
            danger: m.danger,
            ..none
        },
        "key" => Mood {
            cents: m.cents,
            ..none
        },
        _ => none,
    }
}

fn on_off(v: &str) -> Option<bool> {
    match v {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// One CSV row for the quarter second in `window`: the game and the mood
/// as they stand, the output's level, and its brightness (the energy
/// above a ~2 kHz one-pole high-pass, relative to the whole).
fn trace_line(
    csv: &mut String,
    tick: u64,
    game: &Game,
    band: &Band,
    director: &Director,
    window: &[f32],
    lp: &mut [f32; 2],
) {
    let a = 1.0 - (-std::f32::consts::TAU * 2_000.0 / RATE as f32).exp();
    let (mut all, mut high) = (0.0f64, 0.0f64);
    for (i, &s) in window.iter().enumerate() {
        let low = &mut lp[i % 2];
        *low += (s - *low) * a;
        all += f64::from(s * s);
        high += f64::from((s - *low) * (s - *low));
    }
    let db = |e: f64| 10.0 * (e / window.len() as f64).max(1e-12).log10();
    let m = director.mood();
    csv.push_str(&format!(
        "{:.2},{:?},{},{},{},{},{:?},{:.3},{:.2},{:.2},{},{:.2},{:.2}\n",
        tick as f64 / f64::from(TICKS_PER_SECOND),
        game.state,
        game.enemy_bullets.len(),
        game.chain.multiplier,
        game.player.hull,
        game.boss.as_ref().map_or(0, |b| b.phase),
        band.live_cue(),
        m.cutoff,
        m.drums_db,
        m.danger,
        m.cents,
        db(all),
        db(high) - db(all),
    ));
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
