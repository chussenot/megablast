# MEGABLAST — Music Production

Owner: Audio Director. Section 1 is the binding musical direction; the
composers and the sound engineer extend the later sections with the
workflow, the track inventory and the measured results.

Status legend: **[DONE]** rendered and verified, **[PARTIAL]**, **[PLANNED]**,
**[PROPOSAL]**.

---

## 1. Direction (Audio Director)

### 1.1 Identity: "prog-tronic"

Progressive-rock *writing* — riffs that develop, odd-meter sections, modal
harmony, real arrangement arcs, a recurring theme — performed by Sonomorph's
analog-style synths and drum machine, with the sampled orchestra's brass,
strings and timpani for scale at the title and the bosses.

- **Energetic, bright, forward.** Default to bright modes (Lydian,
  Mixolydian, Dorian). Darkness (Phrygian, diminished colour) is reserved for
  the bosses and defeat, so that it *means* something.
- **Composed, not looped.** A gameplay cue is a piece with sections (intro,
  A, B, odd-meter bridge, breakdown, climax) that evolves over ~2 minutes
  before it loops. No 8-bar block repeats unchanged; every repetition changes
  orchestration, register, rhythm or harmony.
- **Rhythm is the identity.** Every cue has a recognisable rhythmic cell; 7/8
  (2+2+3) and 5/4 sections give Megablast its prog fingerprint.
- **Leave room for the game.** The `electronic` bus already scoops the
  1.2 kHz mids: keep leads out of the 1–3 kHz band during busy gameplay
  passages so that weapon and hit SFX read through. Bass and kick carry
  momentum; the top end sparkles.

### 1.2 The Megablast motif (shared by every cue)

The motif is fixed by the director so that composers working in parallel
build one identity. In D Lydian (D E F# G# A B C#), beats = quarter notes:

| Beat | 0 | 0.5 | 1 | 2.5 | 3 | 3.5 |
|---|---|---|---|---|---|---|
| Pitch | D4 | E4 | A4 | G#4 | A4 | E5 |
| Length | 0.5 | 0.5 | 1.5 | 0.5 | 0.5 | 2.5 |
| Word | ME- | GA- | BLAST | (answer) | | → |

**Call** "D–E–A" (short-short-LONG, the name spoken), **answer**
"G#–A–E5" (the Lydian raised 4th turning up to the 9th). The raised fourth
(G#) is the sound of the journey: unresolved, futuristic, upward.

Required transformations (transpose freely to each cue's key):

| Cue | Transformation |
|---|---|
| Title | Full heroic statement (brass + lead), call and answer, harmonised in Lydian |
| Sector themes | Fragments and rhythmic displacements; the full statement arrives at each cue's climax |
| Boss | Phrygian-dominant twist: D–Eb–A / G#–A–Eb5, in 7/8 (2+2+3) |
| Game over | Slow, descending retrograde A–G#–E–D, unresolved, then a soft close |
| Victory | The answer finally *resolves*: D–E–A / **G**–A–D5 (G natural: Lydian tension resolved to major) |
| Shop | Relaxed, swung (written swing: 0.67/0.33), on keys |

### 1.3 Cue list and the game-state map

| # | Cue | Plays during | Form | Target length |
|---|---|---|---|---|
| 1 | `title` — *Megablast* | Title screen / attract mode | seamless loop | 1:15–1:30 |
| 2 | `sector1` — *Halo Drift* | Sector 1 | seamless loop | 2:00–2:30 |
| 3 | `sector2` — *Foundry Ward* | Sector 2 (the alternative arrangement: different meter, key, instrumentation and development of the motif) | seamless loop | 2:00–2:30 |
| 4 | `sector3` — *The Core* | Sector 3 (escalation) | seamless loop | 2:00–2:30 |
| 5 | `boss` — *Warden Protocol* | Every boss fight | seamless loop | 1:20–1:45 |
| 6 | `warning` | Boss WARNING (one-shot, music faded) | one-shot | 3–4 s |
| 7 | `clear` | Sector cleared / tally | one-shot | 5–8 s |
| 8 | `shop` — *Dockside* | Shop | seamless loop | 1:00–1:20 |
| 9 | `gameover` | Game over | one-shot | 7–10 s |
| 10 | `victory` | Final victory / ending | one-shot with tail | 30–45 s |

Required by the brief and covered: title (1), main gameplay (2),
alternative arrangement (3), escalation/boss (4–5), defeat (9), victory (10).
Justified additions: the shop is Megablast's signature calm between storms
(8); the boss warning and sector clear make the two biggest state changes
audible (6, 7).

### 1.4 Production targets

- Integrated loudness: loops −16 LUFS ±1; one-shots −17 LUFS ±1.5 (they sit
  over a faded bed). True peak ≤ −1.0 dBTP (the studio limiter is
  sample-peak: set `master limit=-1.5`).
- Loops render with `loop on`; the seam must be inaudible (no click, no
  level jump, no reverb gap).
- 48 kHz stereo. One-shots need a `tail` long enough for their reverb.
- Headroom over clipping everywhere; no audible pumping from the master.
- Every cue keeps within the studio's limits (48 instruments, 8 buses,
  6 aux returns, 256 voices).

### 1.5 Source, render, runtime: the separation

```
audio/music/<cue>/*.score, *.inc   editable Sonomorph sources (source of truth)
audio/sfx/*.score                  sound-effect sources
        │  build.rs (sonomorph render / render-advanced, cached by cargo)
        ▼
$OUT_DIR/audio/*.qoa | *.ulaw      rendered assets, never hand-edited
        │  include_bytes!
        ▼
src/audio/                          runtime: Sonomorph mixer, music state machine
scripts/render-previews.sh          offline WAV/MP3 previews + loudness report
```

(Section 5 records the final integration decision and its trade-offs.)

### 1.6 Live themes: what the game moves

`sector1`-`sector3` and `boss` also play **live**: the game opens the
same `.score` in Sonomorph's live studio (the score is its own rig) and
moves four things as it plays (docs/AUDIO.md, "Live music"). Every move
is an offset from the score as written, so the composition stays the
source of truth; the QOA loop is the fallback. What a composer must keep
true for the moves to work:

| Game state | Moves | Range | Write the score so that |
|---|---|---|---|
| Enemy bullets on screen (0 → 120+) | `Cutoff` on every `synth_*` and `electronic_*` | -1.0 → +0.5 octave, over ~1 s | the synth lines still read with the filter an octave down (calm) |
| Chain multiplier (×1 → ×5) | `Gain` on the `drums` and `percussion` buses | -8, -4, -1.5, 0, +1.5 dB, over ~0.25 s | the groove survives the kit 8 dB back: the bass and the sequence carry the time |
| Last hull point | `orchestra` bus -6 dB, `bass` bus +2 dB, `synth_bass` drive +0.5 | over ~0.25 s | the synth bass can come forward and grind |
| Boss phase 2, 3 | `Pitch` on every instrument but the kit | +100, +200 cents, at once | every pitched part moves together; only the kit stays where it is |

A new instrument named `synth_*`/`electronic_*` joins the filter move; a
new bus joins nothing until `src/audio/live.rs` names it.

---

## 2. Workflow (composer and sound engineer)

**[DONE]** Every cue and effect is a Sonomorph `.score` source under
`audio/`; nothing rendered is committed.

```
audio/music/shared/      desk.inc (library desk + master limit=-1.5), synths.inc,
                         orchestra.inc, motif_{lead,horns,trumpets}.inc,
                         harm_horns.inc, statement_chords.inc, roll.inc
audio/music/<cue>/       <cue>.score (the entry score) + its bar/section patterns (*.inc)
audio/sfx/               sfx.inc (effect palette, `sfx` bus) + one <event>.score per sound
audio/tools/render.sh    render every entry score to 48 kHz 16-bit WAV (parallel)
audio/tools/measure.py   LUFS / true peak (ffmpeg ebur128), clipping, loop seam,
                         spectral bands, length; --profile prints the 4 s loudness arc
audio/tools/lint.py      includes expanded: cue list, loop/tail, master limit, studio
                         limits, undeclared instruments, melodic voices in the 1-3 kHz lane
scripts/render-previews.sh   lint + render + measure into audio/previews/ (gitignored),
                             report in audio/previews/report.md
```

Writing rules the sources follow:

- **Patterns, not repeats.** A bar is written once from beat 0 and placed
  with `include x.inc at=<beat> transpose=<st>`; drums live in their own
  patterns (they must never be transposed). Sections are `.inc` files of
  includes; the entry score places sections. Includes nest at most 4 deep.
- **One beat = one quarter.** A 7/8 bar is 3.5 beats, a 5/4 bar 5 beats.
  SFX scores run at 60 bpm so that a beat is a second.
- **Level.** Each score sets `master gain=` after `../shared/desk.inc`
  (which sets `limit=-1.5`). Where the drum machine's hats produced
  inter-sample overs, the cue trims the `drums` bus with a held
  `ramp drums.gain 0 0.01 <dB> <dB>` (see §6, P2).
- **The lane.** In `sector1-3` and `boss`, no lead, glass, brass, high
  string, clav or piano note has its fundamental in B5..F#7 (988 Hz-3 kHz).
  `lint.py` warns on any.

Loop:

```sh
SONOMORPH_DIR=~/src/sonomorph scripts/render-previews.sh          # everything (~30 s)
SONOMORPH_DIR=~/src/sonomorph scripts/render-previews.sh sector2  # one cue
```

Needs `ffmpeg`, `python3`, `uv` (measure.py runs with numpy through
`uv run --with numpy`), and a C compiler for Sonomorph. `render.sh` finds a
Sonomorph checkout next to the repository (or its worktree) when
`SONOMORPH_DIR` is unset, and builds `sonomorph-render` there if needed.

## 3. Track inventory (measured)

**[DONE]** Rendered with Sonomorph `sonomorph-render` (release build,
48 kHz stereo) and measured by `audio/tools/measure.py`. Loop lengths are
one pass; one-shot lengths are audible length (to -40 dB under the peak).
Targets: loops -16 ±1 LUFS, one-shots -17 ±1.5 LUFS, true peak ≤ -1.0 dBTP,
seam: wrap jump below the piece's own 99.9th-percentile step (ratio < 1)
and level step between the last and first second under 3 dB.

| # | Cue | Key / meter / tempo | Form | Length | LUFS | dBTP | Seam | Verdict |
|---|---|---|---|---|---|---|---|---|
| 1 | `title` *Megablast* | D Lydian; 4/4 + 7/8 bridge; 132 | loop, 172 beats | 1:18.2 | -15.7 | -1.3 | 0.13x / +0.0 dB | PASS |
| 2 | `sector1` *Halo Drift* | E Lydian; 4/4, 7/8, 5/4; 140 | loop, 288 beats | 2:03.4 | -15.9 | -1.4 | 0.51x / -2.3 dB | PASS |
| 3 | `sector2` *Foundry Ward* | G Mixolydian; 5/4 (3+3+2+2), 7/8, 4/4 climax; 126 | loop, 266 beats | 2:06.7 | -16.5 | -1.3 | 0.48x / -2.6 dB | PASS |
| 4 | `sector3` *The Core* | B Dorian → B, C# Lydian; 4/4, 7/8, 5/4; 148 | loop, 302 beats | 2:02.4 | -16.0 | -1.5 | 0.09x / +1.2 dB | PASS |
| 5 | `boss` *Warden Protocol* | D Phrygian dominant; 7/8 (2+2+3), 4/4; 144 | loop, 204 beats | 1:25.0 | -15.8 | -1.5 | 0.06x / -1.9 dB | PASS |
| 6 | `warning` | D Phrygian dominant; 120 | one-shot, 7 beats + 1 s | 0:04.2 | -16.7 | -2.0 | - | PASS |
| 7 | `clear` | D Lydian; 132 | one-shot, 12 beats + 2 s | 0:06.8 | -16.6 | -4.8 | - | PASS |
| 8 | `shop` *Dockside* | F Lydian, swung 0.67/0.33; 96 | loop, 112 beats | 1:10.0 | -16.6 | -1.4 | 0.90x / +2.5 dB | PASS |
| 9 | `gameover` | over Bb, open D close; 60 | one-shot, 8 beats + 2.5 s | 0:10.5 | -17.6 | -6.3 | - | PASS |
| 10 | `victory` | D Lydian → D major; 120 | one-shot, 72 beats + 4 s | 0:37.7 | -16.8 | -2.6 | - | PASS |

Spectral balance (dB of the whole, bands <250 / 250-1k / 1-3k / 3-10k /
>10k): the gameplay loops hold the 1-3 kHz lane at -12 to -14 dB against
-12 for the title and -7 to -10 for the one-shots, which play over a faded
bed. No sample clips anywhere. The 4 s short-term loudness arc
(`--profile`) of each loop spans -17..-14 LUFS (title, sector3), -18..-14
(sector1, shop -18..-16), -19..-14 (boss); sector2's intro dips to -23
(the foundry starting one machine at a time) before its groove sits at
-17..-14. The master compressor works gently (ratio 1.6) and no section
shows level pumping.

### Form of each cue (beats)

- **title**: intro 0 (bed, the call alone) | A 16 (call on lead, answer on
  horns, displaced) | statement 48 (motif ×4 on trumpets, horns a Lydian
  third below, strings D E/D Bm7 E D E/D F#m7 E) | 7/8 bridge 80 (call on
  the three-group) | build 108 | climax 124 (statement + lead an octave up,
  glass, high strings) | outro 156 (the intro's bed; the loop flows back).
- **sector1**: intro 0 | A1 16 (call an eighth late, answer on glass) | A2
  48 (spiccato, call on beat 2) | B 80 (half time, call in augmentation on
  strings, answer left unfinished) | 7/8 112 | 5/4 140 (answer as a clav
  riff) | breakdown 160 | build 192 | climax 208 (full statement) | A3 240
  (call on horns) | turn 272.
- **sector2**: intro 0 | A1 20 (call in diminution on clav) | A2 60 (call
  on trombones across the bar line, horns answer) | 7/8 100 (call
  inverted, F and C) | breakdown 128 (call augmented over a drone) | build
  158 (4/4) | climax 174 (full statement in G, 4/4) | A3 206 | turn 246.
- **sector3**: intro 0 | A1 16 (call a sixteenth early) | A2 48 (call as a
  staccato trumpet war-cry) | 7/8 80 | 5/4 122 | breakdown 142 | build 174
  | climax 190 (statement in B Lydian) | climax 222 (C# Lydian) | A3 254 |
  turn 286.
- **boss**: intro 0 | A1 14 (twist on horns, then trombones) | A2 42
  (trumpets + lead, horns a minor third below) | B 70 (4/4 half time, Bb A
  Gm A, twist augmented on low brass) | C 102 (a semitone up) | climax 130
  (four octaves of brass) | overload 158 (double time) | turn 190.
- **shop**: A 0 (motif swung on piano) | A' 32 (tine, glass, pad) | B 64
  (flat side; the call answered by a sigh) | A'' 96.

## 4. SFX → GameEvent mapping

**[DONE]** One score per sound, named after the event (snake_case). The
integrator maps events to sounds; payload variants are listed. Loudness:
-17 ±1.5 LUFS (momentary max, padded to 1 s, for sounds under a second).
A blip too short to reach -17 under the -1 dBTP ceiling is
**peak-normalised** instead (true peak -1.4 dBTP), marked "PASS (peak)".

Events with no sound of their own: `BossWarning` plays the music cue
`warning`; `SectorCleared` plays `clear`; `GameOver` plays `gameover`;
`Victory` plays `victory`; `BossEngaged` / `StateChanged` switch the music
loop; `FiringChanged`, `Hitstop`, `MegablastEnded`, `BeamEnded`,
`EnemySpawned`, `EnemyEscaped`, `DroneRebuilt`, `PowerCoreExpired`,
`PaceChanged`, `BossTimeout`, `RunStarted`, `RunEnded`, `AttractStarted` /
`AttractEnded`, `QuitRequested` and `SectorStarted` are silent by design
(or carried by the music change).

| Source | Event | Length | Loudness | dBTP | Verdict |
|---|---|---|---|---|---|
| `sfx/shot_cannon.score` | `ShotFired` weapon = Main Cannon | 0.13 s | -17.7 (M) | -1.4 | PASS |
| `sfx/shot_wing.score` | `ShotFired` weapon = Wing Guns | 0.11 s | -24.8 (M) | -1.4 | PASS (peak) |
| `sfx/shot_tail.score` | `ShotFired` weapon = Tail Gun | 0.13 s | -25.1 (M) | -1.4 | PASS (peak) |
| `sfx/shot_drone.score` | `ShotFired` weapon = Drone | 0.11 s | -19.0 (M) | -1.6 | PASS (peak) |
| `sfx/enemy_fired.score` | `EnemyFired` | 0.15 s | -20.1 (M) | -1.5 | PASS (peak) |
| `sfx/bullet_burst.score` | `BulletBurst` | 0.40 s | -20.8 (M) | -1.3 | PASS (peak) |
| `sfx/edge_warning.score` | `EdgeWarning` | 0.40 s | -17.2 (M) | -6.2 | PASS |
| `sfx/enemy_telegraph.score` | `EnemyTelegraph` | 0.55 s | -17.1 (M) | -3.4 | PASS |
| `sfx/beam_started.score` | `BeamStarted` | 0.90 s | -17.2 (M) | -1.6 | PASS |
| `sfx/enemy_damaged.score` | `EnemyDamaged` | 0.10 s | -22.7 (M) | -1.4 | PASS (peak) |
| `sfx/enemy_died_small.score` | `EnemyDied` kind = Mote, Skiff | 0.35 s | -22.2 (M) | -1.5 | PASS (peak) |
| `sfx/enemy_died_medium.score` | `EnemyDied` kind = Lancer, Riser, Loom, Bastion | 0.60 s | -21.2 (M) | -1.4 | PASS (peak) |
| `sfx/enemy_died_large.score` | `EnemyDied` kind = Bulwark, Sentinel | 1.40 s | -20.2 | -1.4 | PASS (peak) |
| `sfx/player_hit.score` | `PlayerHit` | 0.45 s | -20.3 (M) | -1.1 | PASS (peak) |
| `sfx/player_died.score` | `PlayerDied` | 2.20 s | -20.8 | -1.5 | PASS (peak) |
| `sfx/player_respawned.score` | `PlayerRespawned` | 1.10 s | -17.1 | -1.6 | PASS |
| `sfx/focus_on.score` | `FocusChanged` on = true | 0.22 s | -19.6 (M) | -1.5 | PASS (peak) |
| `sfx/focus_off.score` | `FocusChanged` on = false | 0.22 s | -19.8 (M) | -1.5 | PASS (peak) |
| `sfx/graze.score` | `Graze` | 0.11 s | -19.4 (M) | -1.6 | PASS (peak) |
| `sfx/drone_hit.score` | `DroneHit` | 0.11 s | -23.3 (M) | -1.5 | PASS (peak) |
| `sfx/drone_lost.score` | `DroneLost` | 0.60 s | -20.6 (M) | -1.4 | PASS (peak) |
| `sfx/megablast_ready.score` | `MegablastReady` (the motif's call) | 1.20 s | -17.1 | -4.6 | PASS |
| `sfx/megablast_fired.score` | `MegablastFired` | 3.00 s | -16.8 | -1.4 | PASS |
| `sfx/bullets_cancelled.score` | `BulletsCancelled` | 0.80 s | -16.9 (M) | -10.3 | PASS |
| `sfx/chain_milestone.score` | `ChainMilestone` (the motif's answer) | 0.90 s | -17.1 (M) | -6.5 | PASS |
| `sfx/chain_broken.score` | `ChainBroken` | 0.55 s | -17.0 (M) | -9.5 | PASS |
| `sfx/power_core_dropped.score` | `PowerCoreDropped` | 0.80 s | -17.1 (M) | -7.1 | PASS |
| `sfx/power_core_recovered.score` | `PowerCoreRecovered` | 0.90 s | -17.1 (M) | -7.5 | PASS |
| `sfx/credit_collected.score` | `CreditCollected` | 0.32 s | -16.9 (M) | -9.0 | PASS |
| `sfx/collect_line.score` | `CollectLineTriggered` | 0.80 s | -16.8 (M) | -10.5 | PASS |
| `sfx/extend.score` | `Extend` (the whole motif) | 1.80 s | -17.1 | -6.3 | PASS |
| `sfx/hint_shown.score` | `HintShown` | 0.35 s | -19.2 (M) | -1.5 | PASS (peak) |
| `sfx/boss_pattern.score` | `BossPattern` | 0.45 s | -17.1 (M) | -5.5 | PASS |
| `sfx/boss_damaged.score` | `BossDamaged` | 0.11 s | -23.5 (M) | -1.6 | PASS (peak) |
| `sfx/boss_part_destroyed.score` | `BossPartDestroyed` | 1.10 s | -20.8 | -1.3 | PASS (peak) |
| `sfx/boss_phase_changed.score` | `BossPhaseChanged` | 1.50 s | -19.5 | -1.5 | PASS (peak) |
| `sfx/overload.score` | `Overload` | 1.20 s | -16.8 | -6.6 | PASS |
| `sfx/boss_explosion.score` | `BossExplosion` | 0.90 s | -20.8 (M) | -1.5 | PASS (peak) |
| `sfx/boss_defeated.score` | `BossDefeated` | 3.80 s | -18.9 | -1.4 | PASS (peak) |
| `sfx/tally_line.score` | `TallyLine` | 0.35 s | -17.1 (M) | -3.8 | PASS |
| `sfx/tally_done.score` | `TallyDone` | 1.40 s | -23.4 | -1.5 | PASS (peak) |
| `sfx/menu_moved.score` | `MenuMoved`, `VolumeChanged` | 0.09 s | -21.3 (M) | -1.5 | PASS (peak) |
| `sfx/menu_confirmed.score` | `MenuConfirmed` | 0.25 s | -19.2 (M) | -1.5 | PASS (peak) |
| `sfx/menu_back.score` | `MenuBack` | 0.25 s | -19.9 (M) | -1.5 | PASS (peak) |
| `sfx/shop_item_bought.score` | `ShopItemBought` | 0.65 s | -17.1 (M) | -3.8 | PASS |
| `sfx/shop_item_sold.score` | `ShopItemSold` | 0.60 s | -16.9 (M) | -8.6 | PASS |
| `sfx/shop_purchase_failed.score` | `ShopPurchaseFailed` | 0.35 s | -18.7 (M) | -1.5 | PASS (peak) |
| `sfx/shop_launched.score` | `ShopLaunched` | 1.30 s | -17.4 | -1.5 | PASS |
| `sfx/paused.score` | `Paused` | 0.25 s | -19.8 (M) | -1.5 | PASS (peak) |
| `sfx/resumed.score` | `Resumed` | 0.25 s | -19.6 (M) | -1.6 | PASS (peak) |
| `sfx/new_high_score.score` | `NewHighScore` | 1.60 s | -17.2 | -7.1 | PASS |

**Mix note for the integrator.** Every asset is normalised alone. Events
that repeat many times a second (`shot_*` at 8-12/s, `enemy_fired`,
`enemy_damaged`, `boss_damaged`, `drone_hit`, `graze`, `credit_collected`)
must be played with a gain of about 0.25-0.35 (-12 to -9 dB) or they will
sum far above the music; deaths and pickups around 0.5-0.7; Megablast,
player death, boss phase/defeat and the music one-shots at 1.0.

## 5. Integration: rendering `.score` to audio

**[DONE]** in `build.rs` and `src/audio/` exactly as below; how the game
plays the result (state machine, gains, throttling, offline capture) is in
[docs/AUDIO.md](docs/AUDIO.md). What the sources need:

- **Crate and feature.** `sonomorph` (git or path) as a
  **build-dependency** with feature `render-advanced` (compiles the C
  studio; needs a C compiler). The game itself takes `sonomorph` with
  `render-advanced` too (the mixer, and the studio for the live themes,
  §1.6) and `output`, and plays both through Sonomorph's device, as one
  `Mix` (docs/AUDIO.md).
- **API (build.rs).** `sonomorph::advanced::render_score(path, rate) ->
  Result<Render, RenderError>`. `@library/` resolves to the crate's own
  library (`advanced::LIBRARY`); relative includes resolve against each
  file, so render the entry scores in place
  (`audio/music/<cue>/<cue>.score`, `audio/sfx/<event>.score`).
  - **Music and stingers** (all 10 cues): `render_score(path, None)` (the
    score's 48 kHz) → `render.to_qoa()` → `$OUT_DIR/audio/<cue>.qoa`, played
    as `advanced::Clip::Qoa`. Loops (`loop on`: title, sectors, boss, shop)
    come out as one seamless pass with the QOA predictor warmed on the end;
    `warning`, `clear`, `gameover`, `victory` are stingers
    (`holds_music`).
  - **Effects**: `render_score(path, Some(44_100))` → `render.to_s16()` →
    `advanced::fold_effect(&s16)` (mono, 22,050 Hz, anti-aliased) →
    `chip8::mulaw::encode` per sample → `$OUT_DIR/audio/<event>.ulaw`,
    played as `advanced::Clip::MuLaw`.
  - Render on threads (one score per thread is safe; the 10 cues take
    ~2 min of CPU, the 51 effects a few seconds) and cache by a hash of
    the score, its includes, the library and the Sonomorph version;
    `cargo:rerun-if-changed=audio/`.
- **CLI equivalent** (same engine, for scripts):
  `cargo build --release --features render,render-advanced --bin sonomorph-render`,
  then `sonomorph-render <in.score> <out.wav|out.qoa|out.f32|out.s16> [rate]`
  (`.qoa` is exactly what `to_qoa` writes; `.wav` is 16-bit stereo PCM).

## 6. Sonomorph proposals

**[PROPOSAL]** Limits met while writing this score; none blocks delivery.
Sonomorph 0.2.0 shipped P6, P7, P8, P9, P10, P11 and P12, and its main
branch after 0.2.0 P13 and P14; Megablast adopted them all
(docs/AUDIO.md; the status of each is noted below). P1 to P5 and P15
stay open.

- **P1. A true-peak limiter.** The master limiter is sample-peak: at
  `limit=-1.5` the drum machine's hats and claps still made inter-sample
  peaks up to -0.6 dBTP (sector2, sector3). An oversampled (4×) detector
  in `studio_fx` would make `limit=-1.0` mean -1.0 dBTP and free 0.5 dB.
- **P2. A static trim.** A bus's or instrument's level can only change by
  redeclaring it (impossible: "declared twice") or with a held ramp
  (`ramp drums.gain 0 0.01 -1.5 -1.5`). Proposed: `trim <target> gain=<dB>`,
  or let a later `bus <name> ...` line update an existing bus as `master`
  lines already do.
- **P3. Instrument substitution in includes.** The motif exists as
  `motif_lead.inc`, `motif_horns.inc`, `motif_trumpets.inc` (and five boss
  copies) because a pattern names its instrument. Proposed:
  `include x.inc inst=<from>:<to>` (and `vel=<±n>`).
- **P4. Repetition.** `drums_8.inc`-style files exist only to repeat a bar.
  Proposed: `include x.inc at=<beat> times=<n> every=<beats>`.
- **P5. Swing.** Shop's swing is written by hand (0.67/0.33). A
  `swing <beat> <ratio>` line applied to off-beat eighths would let a
  pattern be written straight and swung per section.
- **P6. Measurement in the renderer.** `sonomorph-render --measure` printing
  integrated LUFS, true peak and the loop seam would remove the ffmpeg and
  numpy dependency from every consumer's preview script. *Shipped in
  0.2.0 (`--measure`); `scripts/render-previews.sh` may move to it.*

Met by Sonomorph 0.2.0 and adopted (docs/AUDIO.md):

- **P7. A master volume command.** The mixer had `MusicLevel` but no
  level for effects, so the game's VOLUME scaled each `Play`'s gain: an
  effect already sounding (a 3.8 s `boss_defeated`) kept the old level
  when the player turned VOLUME down. *Shipped: `Command::Volume(f32)`,
  eased, before the soft limiter. The director sends it once per change.*
- **P8. Voice priority.** Past `voices`, the mixer stole the oldest
  voice, which was often the stinger or `megablast_fired` under a burst of
  shots. *Shipped: `Sound::priority` (the lowest rank is stolen, the
  oldest among equals, a `holds_music` sound last). The stingers,
  `MegablastFired`, `PlayerDied`, `BossPhaseChanged` and `BossDefeated`
  rank 1.*
- **P9. A render's inputs.** A build script could not know which files a
  score reads without parsing its includes, so Megablast hashed every
  `.inc` in the cue's and the shared directory. *Shipped:
  `advanced::Score::open(path)?.inputs()`, the resolved include tree and
  sample maps; `build.rs` keys its cache on them.*
- **P10. A device-free `Output` fallback.** Every consumer wrote the
  same "no device, so play nothing" wrapper around `Output::open`.
  *Shipped: `Output::open_or_silent` and `Device::open_or_silent`.
  Megablast keeps its own line, as it also stays closed when muted or
  in a playtest.*
- **P11. A live studio that loops.** `Studio::open_live` played the
  score's notes once and never looped, so Megablast opened a second
  studio (~120 MB, 0.4-0.6 s) before every seam and overlapped the old
  pass's 6 s tail. *Shipped: `Studio::open_live_looping` honours
  `loop on`, replaying the notes each pass with the effects' state
  carried across the seam, bit-exact with the rendered loop's kept pass.
  A theme is one studio now.*
- **P12. One device for the mixer and a live studio.** `Output` and
  `LiveOutput` each owned a cpal stream and `Mix` and `Device` were crate
  private, so Megablast depended on cpal itself and ran its own stream.
  *Shipped: `output::{Mix, Device}` are public; the `Band` is the
  device's `Mix` and the cpal dependency is gone. The live themes still
  sit beside the music bus (added under the limiter with
  `tanh(atanh(y) + x)`, following `MusicLevel` and `Volume` themselves);
  a music-bus hook for a live source remains open.*

Met by Sonomorph's main after 0.2.0 (`Library`, docs/library-design.md
there) and adopted (docs/AUDIO.md, "One library, in the binary"):

- **P13. Embedded rigs.** A live studio opened files: the score, its
  includes and the library's samples, by path. A shipped binary on
  another machine had neither (the paths are `CARGO_MANIFEST_DIR`s), so
  it played the QOA loops. *Shipped: `Library::open_from(files)`, a
  byte source the engine reads everything through, with nothing falling
  back to disk; `Score::inputs` and `Score::samples` list what to embed.
  `build.rs` writes the table; the game opens the rigs from it.*
- **P14. Shared samples.** Each studio decoded the library again (the
  orchestra was most of the 120 MB). *Shipped: `Library`, decoded once
  and shared by `Arc`; `Studio::open_live_looping_in`; `warm`. The
  loader thread warms every theme ahead, and a theme change is a parse.*

Open (docs/AUDIO.md, "Known limits"):

- **P15. Measured worst case.** The docs say it: there is no measurement
  of the worst case on an audio thread. Megablast measures its own
  callback (docs/AUDIO.md); a `Studio::cost()` per block would let a
  program budget before it plays.

## 7. Music director's review log

Review against §1 after all cues existed:

- **Motif and transformations.** Title: full statement, call and answer,
  horns a Lydian third below (B-C#-F# / E-F#-C#5), lead an octave up at
  the climax. Sectors: only fragments and displacements (eighth late,
  quarter late, sixteenth early, across the bar line, diminution,
  augmentation, inversion, the answer as an ostinato) until each climax
  states it whole. Boss and warning: D-Eb-A / G#-A-Eb5 set in 7/8 with the
  answer starting on the three-group. Game over: A-G#-E-D, slow, over Bb
  (D is the chord's third, unresolved), then an open D-A close. Victory:
  the Lydian question twice, then D-E-A / G-A-D5 in D major. Shop: swung,
  on piano and tine. **OK.**
- **No 8-bar block unchanged.** Each section's groove returns with another
  orchestration (pad / spiccato / pad + spiccato + horns in sector1; pad /
  pizzicato + low brass / both in sector2; drone / spiccato / strings in
  sector3), a moved motif placement, or a new key (the boss's C section,
  sector3's second climax). **OK.**
- **Odd meter.** 7/8 in title, all three sectors and the boss; 5/4 in
  sectors 1-3 (sector2 lives in it). The shop stays in swung 4/4 on
  purpose: it is the calm. **OK.**
- **Bright vs dark.** Sectors in Lydian, Mixolydian, Dorian (brightening to
  Lydian at sector3's climaxes); Phrygian dominant and diminished colour
  only in the boss and warning; Bb-over-D darkness only at game over.
  **OK.**
- **The lane.** Found: sector3's staccato trumpet calls transposed up a
  fifth (B5-C#6) and its second climax's glass answer (D#6) sat in
  1-3 kHz. **Fixed** (an octave lower); `lint.py` now checks every melodic
  voice in the gameplay loops, not only leads.
- **Seams.** sector3's turn first ended too loud, then too quiet, against
  an intro whose tremolo and drone open slowly (-5.6, then +5.9 dB).
  **Fixed** by starting the gallop bass on beat 0 and thinning only the
  turn's last bar.

Known limits: notes were checked by analysis, not by ear (pitch sets,
loudness arcs, spectra, seams). The orchestral sample levels against the
synths and the swing feel of `shop` deserve a listening pass.
