# Audio integration

Owner: Audio Integration. The music and effects themselves (direction,
sources, measured loudness, the event table) are in
[MUSIC_PRODUCTION.md](../MUSIC_PRODUCTION.md); this file is how the game
plays them.

## Architecture

```
audio/music/<cue>/<cue>.score   audio/sfx/<event>.score      (sources, committed)
        │ build.rs, feature `audio` (sonomorph `render-advanced`, a thread per score)
        ▼
$OUT_DIR/audio/<cue>.qoa        $OUT_DIR/audio/<event>.ulaw  (never committed)
        │ include_bytes! (src/audio/cue.rs)
        ▼
Cue ──► Director (src/audio/director.rs, pure) ──► Command<Cue> + Mood ──► Band (src/audio/live.rs)
          ▲                                                                   advanced::Mixer
          │                                                                 + live studios (sector1-3, boss)
          │                                                                   in sonomorph::output::Device's
          │                                                                   callback, or in audiocap's loop
          └── Game state + each tick's stamped GameEvents (src/main.rs, one hook)
```

- **Render** (`build.rs`). Music: `render_score(path, None)` →
  `Render::to_qoa()`. Effects: `render_score(path, Some(44_100))` →
  `to_s16()` → `fold_effect` (mono 22,050 Hz) → `chip8::mulaw::encode`.
  Entry scores render in place so relative includes resolve; `@library/`
  is Sonomorph's own library. Each output keeps a `.hash` of the files
  its score reads (`Score::inputs`: the score, its includes at any depth,
  its sample maps) and the library path: a rerun renders only what
  changed, and a shared include touches only the cues that use it.
- **Embed** (`src/audio/cue.rs`). One `Cue` per score, `Clip::Qoa` for the
  ten music cues, `Clip::MuLaw` for the 51 effects. `warning`, `clear`,
  `gameover` and `victory` hold the music (`Sound::holds_music`).
- **Decide** (`src/audio/director.rs`). `Director::update(game, events,
  out)` runs once per simulation tick. No device, no clock: unit-tested,
  and the offline capture runs it unchanged.
- **Play** (`src/audio/mod.rs`). `Audio::open` opens Sonomorph's device
  (`output::Device`, its `output` feature) on the `Band`, which is the
  device's `Mix`: the 48-voice mixer and the live themes in one callback,
  under one soft limit, with the CPU guard around it. Any error means
  silence (one line on stderr). Without the `audio` feature, `Audio` is a
  silent stub with the same interface.

## Music state machine

| `GameState` | Music |
|---|---|
| `Title`, `Attract` | `title` |
| `SectorIntro`, `Playing(Waves / MidBossGate / BossGate)` | `sector1`, `sector2`, `sector3` by `Game.sector` |
| `Playing(MidBossWarning / BossWarning)` | silence; `BossWarning` plays the `warning` stinger |
| `Playing(MidBoss / Boss)` | `boss` (waits for the warning stinger to finish) |
| `Playing(BossDefeated)`, `SectorClear`, `GameOver`, `Victory` | silence under `boss_defeated`, `clear`, `gameover`, `victory` |
| `Shop` | `shop` |
| `Paused` | the loop keeps playing at `MusicLevel(0.3)` |

Changing to any loop but `boss` first sends `CutHeld`, so a stinger the
player has moved past (RETRY during `gameover`, START during `victory`)
does not delay the next loop. Loops crossfade (equal power, 1.2 s).

## Live music

The sector themes and the boss theme play live (bead mb-9yw.9): the game
opens each one's own `.score` in Sonomorph's live studio and moves its
mix as it plays. Stingers, effects, `title`, `shop` and the other cues
stay pre-rendered.

**Why the score itself, not a separate rig.** A live studio plays the
notes its score holds, as a backing, and the program can add notes and
move parameters; it has no sequencer the game could drive. The themes
are through-composed two-minute pieces in changing meters, so a
game-side sequencer would mean re-encoding them. Opening the theme as
its own rig plays exactly what the QOA loop holds (-18.5 against -18.4
LUFS for a whole run), with every bus and instrument reachable. The QOA
loop stays as the fallback.

**The loop.** A theme is one studio, opened to loop
(`Studio::open_live_looping_in`, Sonomorph 0.2.0, on a loader thread):
every pass plays the score's notes again, one `length` apart, with the
effects running on across the seam, as the QOA loop's passes did when it
was rendered, so a reverb's tail lands in the next pass exactly as it
does in the loop. The studio is dropped on the loader thread once the
theme has faded out. (Before 0.2.0 a live studio played its score once,
so every pass was its own studio, opened twenty seconds ahead and
overlapped for 6 s at the seam.)

**One library, in the binary.** Every studio opens in one
`sonomorph::advanced::Library` (`live::library`): the orchestra is
decoded once and shared by the four themes, and the loader thread warms
it with every theme's maps when it has nothing else to do, so a theme
change costs the parse of its score (MUSIC_PRODUCTION.md §6, P14).
`build.rs` embeds every file the rigs read (each score, its includes,
its sample maps and their samples, listed by `Score::inputs` and
`Score::samples`) under the path the engine asks for, and the library
reads from those bytes alone, never from a file, so the game plays live
wherever the binary runs (P13). A file the table lacks fails the open
naming it, which `the_binary_carries_every_file_the_live_rigs_read`
checks for every theme.

**The mix.** `Band` renders the mixer, then adds the live passes under
the mixer's own soft limit (`tanh(atanh(y) + master × music)`), scaled by
`music_gain` and the eased `MusicLevel` (pause) and `Volume` (VOLUME). A live theme
fades in and out over the mixer's 1.2 s, waits for a `holds_music`
stinger (the WARNING) as the mixer would, and `CutHeld` releases it. The
duck is not applied (the game never ducks).

**The mappings** (`mood_for` in director.rs; MUSIC_PRODUCTION.md §1.6).
The `Director` computes a `Mood` every tick (pure; held while paused),
smoothed per field, and the `Band` sends a `Set` only for a field that
changed. Measured on `audiocap --seed 3 --seconds 640 --fx off`, each
mapping alone (`--mood <name>`) against the themes as composed
(`--mood off`), quarter-second windows while a theme plays live; the
change is the energy of the difference against the music's:

| Game state → parameter | Measured |
|---|---|
| Bullets on screen → synth/electronic `Cutoff` -1.0..+0.5 oct | change -2.2 dB re the music when calm (1,731 windows), -10.2 mid, -13.0 dense; share above 2 kHz -0.50 dB calm, +0.19 dB dense; correlation with the bullet count 0.27 |
| Chain multiplier → `drums` + `percussion` bus `Gain` -8/-4/-1.5/0/+1.5 dB | change -15.1 dB at ×1 (1,085 windows), -20.6 at ×2, -27.0 at ×3, none at ×4 |
| Last hull point → orchestra -6 dB, bass +2 dB, synth bass drive | change -11.7 dB (203 windows), share above 2 kHz -1.46 dB; nothing elsewhere |
| Boss phase 2 / 3 → `Pitch` +100 / +200 cents (not the kit) | measured shift (log-spectrum cross-correlation) 100 and 200 cents, 99 % of 528 windows within 25 cents |

The whole run with live music: -18.5 LUFS, LRA 5.5 LU, true peak -2.0
dBFS, no clipped samples (pre-rendered: -18.4, 5.3, -2.0).

**CPU.** `audiocap` times every tick's render against its 16.7 ms (the
same `Band::render` the callback runs). Seed 3, 640 s, release, Ryzen 7
PRO 8840HS: live 6.1 % mean, 9-11 % p99, 11-21 % p99.9 of one core (three runs);
pre-rendered 0.3 %, 0.9 %, 1.3 %. A studio costs 4-7 % of real time to
render, two while a theme fades into another. (The max, ~47×, is a tick
that opens a studio in line, which only `audiocap` does.)

**Fallbacks.** Each to the pre-rendered loop, from the top of the cue:

| When | |
|---|---|
| `MEGABLAST_LIVE=0`, or `audiocap --live off` | every loop pre-rendered, as before |
| A studio fails to open (a rig that does not parse, or a file missing from the embedded table) | that cue, from then on; one line on stderr |
| The callback's load, averaged over ~50 buffers, passes 60 % | every live cue, from then on; one line on stderr |

**Determinism.** `audiocap` opens studios in line (`Loader::inline`), so
the same arguments give the same file (checked: two 640 s runs are byte
identical). The device opens them on a thread, so there a theme starts
when its studio is ready, ~0.5 s after the change (during the WARNING
for the boss); a pass then renders the same samples for the same moves.

**Known limits.** The CPU guard has not been exercised on a real device
under load, and the mappings were measured, not yet judged by ear in
play. The whole orchestra the four themes use stays decoded for the
run (`Library::bytes`, see below); nothing frees it short of quitting.

## Effects

Every event of MUSIC_PRODUCTION.md §4 maps to its score (`effect()` in
director.rs is the table). Gains before VOLUME: rapid events (shots,
`EnemyFired`, `EnemyDamaged`, `BossDamaged`, `DroneHit`, `Graze`,
`CreditCollected`) 0.3; deaths, pickups and UI 0.5–0.7; hits, Extend,
boss parts 0.8–0.9; `MegablastFired`, `PlayerDied`, `BossPhaseChanged`,
`BossDefeated` and the stingers 1.0. Effects with an x are panned
(±0.6 across the playfield).

Throttle: a cue plays at most once a tick; shots, `EnemyDamaged`,
`BossDamaged` and `DroneHit` at most once per 6 ticks (20/s) per cue;
`EnemyFired`, `Graze`, `CreditCollected` once per 4.

VOLUME (`Game.volume`, 0–10) is the mixer's `Volume`, `(volume / 10)²`,
sent once per change: it scales everything sounding, the effects already
playing included, before the soft limiter, and gets there within ~0.2 s
(the live themes ease the same way).

Past 48 voices the mixer steals the lowest `Sound::priority`, the oldest
among equals: the stingers, `MegablastFired`, `PlayerDied`,
`BossPhaseChanged` and `BossDefeated` rank 1, every other effect 0, so a
burst of shots never takes a big moment's voice.

## Environment and flags

| | |
|---|---|
| `MEGABLAST_MUTE=1` | never open the device |
| `MEGABLAST_LIVE=0` | the sector and boss themes pre-rendered (no live studio) |
| `--autoplay` / `MEGABLAST_AUTOPLAY` | silent (playtests must not make noise); `simbot`, `snapshot` and the tests never open a device |
| `cargo build --no-default-features` | no audio, no render step, no C compiler or ALSA headers |

Linux builds need `libasound2-dev` (Sonomorph's `output`, cpal) and a C
compiler (the studio).

## Rebuild and preview

- Edit a score and `cargo build`: only the changed cue renders. A cold
  render of all 61 sounds takes about 7 s on 16 cores (sonomorph is built
  at opt-level 3 even in dev); a no-op build is unaffected. The embedded
  audio adds about 26 MB to the binary, and the live rigs' files (four
  scores with their includes, 24 sample maps and their FLAC samples,
  about 420 files) another 26 MB: `audiocap` is 53 MB against 27 MB
  without them. Decoded, the four themes' orchestra is 108 MB, held once
  for the run; a theme opens in about 0.4 s cold (the first, decoding on
  the loader thread) and about 1.5 ms once the library is warm.
- One cue as a WAV, loudness and seams: `scripts/render-previews.sh`
  (MUSIC_PRODUCTION.md §2).
- A whole run, mixed as the game mixes it:

  ```sh
  cargo run --release --bin audiocap -- --seed 3 --seconds 300 --out run.wav
  ```

  Plays a seeded autopilot game headless and writes 16-bit 48 kHz stereo,
  printing each music change and stinger (warning, clear, gameover,
  victory) to stderr, then the render's load. Deterministic (the same
  arguments give the same file), about 14× real time with live music
  (100× with `--live off`). `--fx off` captures the music alone,
  `--mood off|cutoff|drums|danger|key` freezes the mappings or keeps one,
  `--trace run.csv` writes the game state, the mood and the output's
  level and brightness every quarter second. Measured on seed 3, expert, a full 640 s
  run to Victory (after the QA autopilot pass, which grazes and
  Megablasts far more): -18.4 LUFS integrated at the default VOLUME 8,
  LRA 5.3 LU, true peak -2.0 dBFS, no clipped samples; boss fights run
  -17 to -16 LUFS, waves -19.5 (PLAYTEST_REPORT.md).
