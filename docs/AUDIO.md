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
Cue ──► Director (src/audio/director.rs, pure) ──► Command<Cue> ──► advanced::Output (cpal)
          ▲                                                          or advanced::Mixer (audiocap)
          └── Game state + each tick's stamped GameEvents (src/main.rs, one hook)
```

- **Render** (`build.rs`). Music: `render_score(path, None)` →
  `Render::to_qoa()`. Effects: `render_score(path, Some(44_100))` →
  `to_s16()` → `fold_effect` (mono 22,050 Hz) → `chip8::mulaw::encode`.
  Entry scores render in place so relative includes resolve; `@library/`
  is Sonomorph's own library. Each output keeps a `.hash` of its score,
  includes and the library path: a rerun renders only what changed.
- **Embed** (`src/audio/cue.rs`). One `Cue` per score, `Clip::Qoa` for the
  ten music cues, `Clip::MuLaw` for the 51 effects. `warning`, `clear`,
  `gameover` and `victory` hold the music (`Sound::holds_music`).
- **Decide** (`src/audio/director.rs`). `Director::update(game, events,
  out)` runs once per simulation tick. No device, no clock: unit-tested,
  and the offline capture runs it unchanged.
- **Play** (`src/audio/mod.rs`). `Audio::open` opens the default device
  with a 48-voice mixer; any error means silence (one line on stderr).
  Without the `audio` feature, `Audio` is a silent stub with the same
  interface.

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

VOLUME (`Game.volume`, 0–10) scales every effect and the music level as
`(volume / 10)²`. A change applies to new effects at once and to the music
within ~0.2 s; effects already sounding keep their level.

## Environment and flags

| | |
|---|---|
| `MEGABLAST_MUTE=1` | never open the device |
| `--autoplay` / `MEGABLAST_AUTOPLAY` | silent (playtests must not make noise); `simbot`, `snapshot` and the tests never open a device |
| `cargo build --no-default-features` | no audio, no render step, no C compiler or ALSA headers |

Linux builds need `libasound2-dev` (cpal) and a C compiler (the studio).

## Rebuild and preview

- Edit a score and `cargo build`: only the changed cue renders. A cold
  render of all 61 sounds takes about 7 s on 16 cores (sonomorph is built
  at opt-level 3 even in dev); a no-op build is unaffected. The embedded
  audio adds about 26 MB to the binary.
- One cue as a WAV, loudness and seams: `scripts/render-previews.sh`
  (MUSIC_PRODUCTION.md §2).
- A whole run, mixed as the game mixes it:

  ```sh
  cargo run --release --bin audiocap -- --seed 3 --seconds 300 --out run.wav
  ```

  Plays a seeded autopilot game headless and writes 16-bit 48 kHz stereo,
  printing each music change and stinger (warning, clear, gameover,
  victory) to stderr. Deterministic (the same arguments give the same
  file), about 100× real time. Measured on seed 3, expert, a full 640 s
  run to Victory (after the QA autopilot pass, which grazes and
  Megablasts far more): -18.4 LUFS integrated at the default VOLUME 8,
  LRA 5.3 LU, true peak -2.0 dBFS, no clipped samples; boss fights run
  -17 to -16 LUFS, waves -19.5 (PLAYTEST_REPORT.md).
