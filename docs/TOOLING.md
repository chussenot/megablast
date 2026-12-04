# Studio tooling: playing and looking at Megablast headlessly

Everyone on the team works on a cloud box with no keyboard or monitor, so
the game ships with instruments that play it and photograph it for you:

| Tool | What it does | Who it's for |
| --- | --- | --- |
| `playtest::Autopilot` | A deterministic bot that plays the real game through `Input` | everyone (drives all the others) |
| `simbot` | Plays complete games headless, as fast as the CPU allows, and prints balance metrics | design, gameplay |
| `snapshot` | Renders the real renderer offscreen and writes PNGs (stills, frame sequences, 2x) | art, QA |
| `megablast --autoplay` + `scripts/playtest-live.sh` | Runs the real windowed game under Xvfb with the bot, records an MP4 | QA, everyone |

All of it lives in the `megablast` library crate (`src/lib.rs`): `src/game`
(the simulation) is untouched by the tools -- they read `Game` state and
`GameEvent`s, and feed `Input`, exactly like the window loop does.

## Building

```bash
cargo build --release --bins          # megablast, simbot, snapshot
cargo run --release                   # the game (default-run)
cargo run --release --bin simbot -- --runs 20 --skill expert
# optional: share a build dir between worktrees
export CARGO_TARGET_DIR=$HOME/.cache/target-tooling
```

GPU tools (`snapshot`, the live playtest) need a Vulkan/GL driver. On a box
without a GPU, Mesa's software Vulkan (lavapipe) works:

```bash
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
```

`simbot` needs no GPU at all. CI (`cargo test`) never touches the GPU.

## The autopilot (`src/playtest/autopilot.rs`)

```rust
use megablast::playtest::{Autopilot, Skill};
let mut game = Game::with_seed(seed);
let mut bot = Autopilot::new(seed, Skill::Expert);
loop {
    let input = bot.input(&game);   // exactly once per tick, before tick()
    game.tick(&input, megablast::FIXED_DT);
}
```

* **Deterministic.** Its only randomness is its own SplitMix64 seeded from
  `seed` (independent of the `rand` crate); no wall clock. Same seed + same
  skill => identical input sequence (tested).
* **Menu**: pulses Fire. **Paused / GameOver / Victory**: presses nothing.
* **Shop** (respects the shop's edge detection: press on one tick, release
  on the next; never presses Back, which *sells*). Policy per skill
  (`shop_list`, §13 / §6.5), re-evaluated every press from live state:
  final shop -> leave immediately; otherwise the first item of the
  skill's list for this shop that is below its target level and
  affordable, else Leave. Novice: cannon, Repair, Extra Ship. Average:
  T2 + Repair + Drone + Magnet, then T3 + Repair + Wing + Tail + Extra
  Ship. Expert: T2 + Wing + Drone + Tail + Repair, then T4 + Repair +
  Capacitor + Drone #2 + Wing Lv2.
* **Playing**: always fires. Each tick it scores the 9 moves (8 directions +
  stand still) with `score_move` over a short look-ahead and takes the
  best:
  * *danger*: bullets and enemies are extrapolated linearly (bullets carry
    their velocity; enemy velocity is estimated from last tick's
    positions) and the closest approach to the ship's path is solved
    analytically per segment (no tunnelling between samples). The hitbox
    is the 3 px core (`player::CORE_RADIUS`) plus the skill's safety
    margin. A predicted hit costs 1000 (bullet) / 2500 (contact; Bastions
    are on the ground and never collide), scaled by urgency; a near miss
    costs up to 40. Beams and pillars cost a share of a hit for every path
    sample inside them, at the angle their sweep will have reached and only
    while they can hurt (a telegraph is harmless until it goes active).
  * *graze*: +60 x `graze_seek` per bullet the path brings inside the graze
    band (20 px + r) without a predicted hit, up to 3.
  * *aim*: pull under the best target (bosses > turrets > weavers > divers
    > popcorn, nearer and lower first), led by the target's drift over the
    shot's flight time, plus aim noise.
  * *plan*: the row planner (`plan_target`) sweeps every bullet's and
    beam's crossing of the ship's row over `plan_s` seconds into a
    (time x column) grid and floods it at ship speed. When staying put
    would be hit and the nearest survivable column at the wall's moment is
    more than 30 px away (a Shutter Wall gap, the far side of a Slag
    Column), it replaces the aim, and moves that head the other way cost
    400 (diagonals 60).
  * *position*: mild preference for the lower third, away from the walls;
    on a collection run, for the rows just above the collection line.
  * *pickups*: pull toward the nearest credit pickup, only while the
    current spot is safe.
* **Megablast**: the novice presses it in a panic (a bullet within 40 px)
  or when the hint is up; the average and expert, who graze on purpose,
  only when every move is predicted to be hit, when the screen is dense
  (>= 40 / 50 bullets), or when stocks are full and >= 20 / 12 bullets are
  on screen (charge would otherwise overflow into score).
* **Skills** differ only in numbers (`Skill::params`):

| | reaction | look-ahead | margin | aim noise | distraction | prediction | graze | plan | collect line |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| novice | 30 ticks (250 ms) | 0.30 s | 9 px | +-40 px | 25% | 0.45 | 0 | 0.7 s | never |
| average | 18 ticks (150 ms) | 0.35 s | 6 px | +-18 px | 8% | 0.70 | 0.4 | 1.2 s | 50% of windows |
| expert | 10 ticks (83 ms) | 0.50 s | 4 px | +-4 px | 0% | 1.00 | 1.0 | 1.6 s | always |

  Reaction delay is a ring buffer of decided inputs. "Distraction" is the
  chance per 0.25 s window that bullets further than 90 px are ignored.
  "Prediction" is the share of its own reaction time the bot compensates
  for (it replays its queued inputs and drifts everything else); it is the
  calibration knob, set so each skill's sector 1 lands on §13's sector 1
  targets (see `PLAYTEST_REPORT.md`).

**Extending it** when mechanics change (focus mode, bombs, ...): add the new
thing to `View` (what the bot perceives), its cost/benefit to `score_move`
(the one function that ranks moves; every term is documented there), and any
new button to `Autopilot::playing_intent`. `Autopilot::last_decision()`
exposes the 9 scored candidates of the last tick for debugging.

## simbot -- balance metrics

```text
simbot [--seed N] [--runs K] [--skill novice|average|expert]
       [--max-minutes M] [--jobs J] [--json]
```

Plays seeds `N..N+K-1` (`Game::with_seed(s)` + `Autopilot::new(s, skill)`)
to Victory, Game Over or the `--max-minutes` cap of *simulated* time
(default 20; hitting it is outcome `timeout`). No rendering; runs are spread
over `--jobs` threads (default: all CPUs) without affecting results. Twenty
complete games take about 1-2 s in a release build.

```bash
simbot --runs 20 --skill expert                    # table on stdout
simbot --runs 50 --seed 1000 --skill novice --json > novice.json
```

Balance diff: save a report, change the game, rebuild, compare.

```bash
simbot --runs 20 --skill average > before.txt
# ... edit src/game or src/levels.rs ...
cargo build --release --bins && simbot --runs 20 --skill average > after.txt
diff before.txt after.txt
```

**Determinism**: same arguments => byte-identical stdout (fixed decimals,
ordered keys; tested on the binary). Wall-clock timing goes to stderr only.
So the reports diff cleanly before/after a balance change.

### What every metric means

Per run (table `PER RUN`, JSON `runs[]`):

| metric | meaning |
| --- | --- |
| `outcome` | `victory`, `game_over`, or `timeout` |
| `lvl` / `level_reached` | `game.level` when the run ended |
| `score` | final score |
| `play_s` / `playing_seconds` | seconds in the Playing state (shop, pause and menu excluded); `L<n>_s` per level |
| `total_seconds` | all simulated seconds including menu and shop |
| `hits` / `hits_taken` | `PlayerHit` events (damage actually taken; drones and invulnerability absorb the rest) |
| `lives` / `lives_lost` | `PlayerDied` events |
| `cr_in` / `credits_collected` | sum of `CreditCollected` values |
| `spent` / `credits_spent` | cash spent in shops; `credits_refunded` = cash from selling |
| `purchases` | items bought, in order (`after_level` in JSON) |

Per level (table `LEVEL n`, JSON `levels[]`), attributed to the level being
played when it happened:

| metric | meaning |
| --- | --- |
| `cleared` | the level's boss died (`LevelCleared`) |
| `playing_seconds`, `score_gained` | time and score in that level |
| `hits_taken` / `lives_lost` and `... by cause` | split by what did it: `bullet:<shooter kind>`, `contact:<enemy kind>`; `bullet:unknown` when the shooter could not be traced |
| `boss_ttk_seconds` | Playing seconds from the boss appearing to its death (runs that killed it) |
| `mean_enemy_bullets` / `peak_enemy_bullets` | enemy bullets inside the visible 600x800 field, polled after every Playing tick |
| `credits_collected` / `credits_missed` | pickups collected / pickups that fell off the bottom |
| `enemy spawned / killed / kill% / escaped` | per kind; `escaped` = left the playfield alive (the game never despawns them) |
| `pressure` | mean on-screen enemy bullets per 5 s bucket of Playing time; `(n)` = runs that lasted that long |

Aggregates are mean / median / min / max over runs (per-level ones over the
runs that reached the level; `n` says how many). Cause and enemy tables are
means per run.

How the non-event facts are reconstructed (`src/playtest/metrics.rs`): a
new enemy bullet is tagged with the enemy it was fired from (it sits one
tick of travel from it; boss wall bullets are matched by the boss's row);
on a `PlayerHit`, a bullet that vanished that tick within hit range of the
ship is the cause (drones soak the first ones), otherwise the enemy
touching the ship is.

## snapshot -- the real renderer, offscreen, to PNG

```text
snapshot [--seed N] [--skill S] [--scenario NAME] [--ticks T1,T2,...]
         [--out DIR] [--scale K] [--frames N] [--ticks-per-frame T]
         [--search-minutes M] [--cash C] [--fallback-adapter]
```

```bash
snapshot --seed 1 --ticks 600,1800,4200 --out shots           # shots/run_600.png ...
snapshot --scenario boss --out shots --scale 2                # 1200x1600 boss fight
snapshot --scenario shop --cash 1500 --ticks 0,20,120 --out shots
snapshot --scenario boss --ticks 600 --frames 60 --out anim   # anim/boss_600_000..059.png
```

It renders with the same `Renderer` as the game (same pipeline, shaders,
HUD, juice), into an `Rgba8UnormSrgb` texture of 600x800 x `--scale`,
reads it back, and writes PNGs with a built-in encoder (no new
dependencies). The simulation runs exactly like the live loop: one display
frame = `--ticks-per-frame` ticks (default 2 = 60 fps), and every frame's
`GameEvent`s go to the renderer's juice state (death bursts, shake, HP
flash) even for frames that aren't written; a capture ends a frame at its
tick. Stills use interpolation alpha 1.0. The adapter in use is printed
(any GPU first, else a software adapter; `--fallback-adapter` forces the
software one).

Files: `<scenario>_<tick>.png`; with `--frames N > 1`,
`<scenario>_<tick>_<NNN>.png` for N consecutive display frames. Each line of
stdout names a file plus the game state at that moment.

### Scenarios

`run`, `title` and `pause` take **absolute ticks** (120 per second, counted
from the title screen). The others take **offsets** from their *anchor*: the
tick their moment first happened. If natural play doesn't get there within
`--search-minutes` (default 15 simulated minutes), or the run ends the wrong
way first, the moment is **constructed** by setting public `Game` fields;
stdout's `anchor:` line says which.

| scenario | how it gets there | default `--ticks` |
| --- | --- | --- |
| `run` | the bot plays from the title screen | 600,1800,4200 |
| `title` | the menu state, nothing pressed (the menu doesn't scroll) | 0 |
| `pause` | plays like `run`; at each tick presses Pause, captures the paused frame(s), unpauses | 1800 |
| `shop` | plays until the shop opens; then shops with the bot's policy but never presses Leave, so later offsets show purchases and the cursor parked on Leave. `--cash C` sets cash at the anchor. Fallback: fresh game put in the level-1 shop with 1250 credits | 0,30 |
| `boss` | plays until the first boss is on screen. Fallback: fresh game with a boss spawned | 0,240,480,720 (patterns cycle every 2 s) |
| `gameover` | plays until Game Over (use `--skill novice` for a natural one). Fallback: fresh game, last life, 10 HP, ship left idle until hit; if even that times out, state set to GameOver | 0 |
| `victory` | plays until Victory. Fallback: fresh game in the final shop with the cursor on Leave | 0 |

Scenario logic is `src/playtest/scenario.rs` (headless-tested); add new
ones there.

### GIFs and videos from `--frames`

```bash
snapshot --scenario boss --ticks 600 --frames 60 --out anim
# MP4 (60 fps, plays everywhere):
ffmpeg -framerate 60 -i anim/boss_600_%03d.png -c:v libx264 -pix_fmt yuv420p boss.mp4
# GIF (30 fps, half size, good palette):
ffmpeg -framerate 60 -i anim/boss_600_%03d.png \
  -vf "fps=30,scale=300:-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse" boss.gif
```

## Live playtests -- the real window, driven by the bot

```text
megablast [--autoplay] [--seed N] [--skill novice|average|expert]
          [--exit-after SECONDS] [--max-fps N]
```

Environment equivalents: `MEGABLAST_AUTOPLAY=0|1|novice|average|expert`
(also `true`/`false`, `yes`/`no`, `on`/`off`; any other value is an
error), `MEGABLAST_SEED`, `MEGABLAST_EXIT_AFTER`, `MEGABLAST_MAX_FPS` (flags
win). `--skill` needs `--autoplay` (or `MEGABLAST_AUTOPLAY`); out-of-range
`--exit-after`/`--max-fps` values are usage errors (exit 2).
With `--autoplay` the bot replaces the keyboard inside the real fixed-tick
loop, one decision per tick -- so `megablast --autoplay --seed 7 --skill
average` plays exactly the game `simbot --seed 7 --runs 1 --skill average`
measures. `--exit-after` quits cleanly and prints frames, fps, ticks, game
state and adapter to stderr. `--max-fps` caps rendering on displays without
vsync (Xvfb): the renderer's juice timers assume ~60 fps. With no flags the
game plays exactly as before; the only differences are that unknown
arguments now exit 2 with the usage text, and HUD text scales with a
resized or HiDPI window (see the renderer seam below; identical at the
default 600x800).

```bash
scripts/playtest-live.sh -t 30 -s 1 -k expert -o playtest-out -e 10
```

builds the release game, starts Xvfb (600x800x24, first free display from
`:99`), runs the game with lavapipe + autoplay at `-f 60` fps, records
`playtest.mp4` with ffmpeg x11grab at `-r 30` fps, optionally extracts a PNG
every `-e` seconds (`shot_NNN.png`), then shuts everything down. `-n` skips
the build; `-h` lists all options. `game.log` ends with the fps line, e.g.

```text
megablast: 1981 frames in 33.0 s = 60.0 fps; 3958 ticks (33.0 sim s); state=playing level=1 score=850 lives=3; adapter="llvmpipe (LLVM 20.1.2, 256 bits)"
```

Measured on the 4-CPU cloud box with llvmpipe: a steady 60.0 fps capped,
~590 fps uncapped (`-f 0`).

## The renderer seam (please keep it intact)

`src/render/mod.rs` draws into any target, so headless tools use the exact
renderer the game does. Architecture, scenes and acceptance tests are in
[RENDER.md](RENDER.md).

```rust
pub struct FrameTarget<'a> { pub view: &'a wgpu::TextureView, pub width: u32, pub height: u32 }
pub struct HeadlessOptions { pub force_fallback_adapter: bool }
pub const HEADLESS_FORMAT: wgpu::TextureFormat; // Rgba8UnormSrgb

impl Renderer {
    pub fn try_new(window: Arc<Window>) -> Result<Self, String>;            // windowed; main uses this
    pub fn new_headless(options: HeadlessOptions) -> Result<Self, String>; // no surface
    // v1 call shape main.rs still uses: adapts Game via SceneView::from_game.
    pub fn render(&mut self, clear: wgpu::Color, prev: &RenderState, current: &Game,
                  alpha: f32, frame_events: &[GameEvent]);
    pub fn render_frame(&mut self, input: &FrameInput);                    // window: acquire, render_to_view, present
    pub fn render_to_view(&mut self, target: &FrameTarget, input: &FrameInput); // THE drawing path
    pub fn render_data(&mut self, target: &FrameTarget, data: &FrameData); // a prebuilt frame (snapshot scenes)
    pub fn advance(&mut self, input: &FrameInput);                         // log events of an undrawn frame
    pub fn effects(&self) -> EffectsLevel;                                 // MEGABLAST_REDUCE_MOTION=1 -> Reduced
    pub fn last_stats(&self) -> FrameStats;                                // instances, coverage, drops, build ms
    pub fn format/device/queue/adapter_info/resize(...);
}

// src/render/frame.rs: pure, no GPU types
pub fn build_frame(input: &FrameInput, state: &FrameState, size: [u32; 2]) -> FrameData;

// src/render/offscreen.rs
impl OffscreenTarget {
    pub fn new(renderer: &Renderer, width: u32, height: u32) -> Self;
    pub fn frame_target(&self) -> FrameTarget<'_>;
    pub fn read_rgba(&self, renderer: &Renderer) -> Result<Vec<u8>, String>; // tightly packed, sRGB
}
```

Rules for render changes: draw only from `SceneView` inside `build_frame`
(never read `src/game` outside `SceneView::from_game`); keep every effect a
closed-form function of an event's age so stills match live play; route
frames you simulate but do not draw through `advance`. Text is laid out in
logical 600x800 px and scales with the letterbox, so 2x snapshots and HiDPI
windows keep the layout.

## Baseline: the pre-redesign game (seeds 1..20)

`simbot --seed 1 --runs 20 --skill <s>`, before any redesign work:

| skill | victory | game over | lives lost (mean) | hits (mean) | L1 time | L1 boss TTK | L2 time | score (mean) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| novice | 0% | 100% (all in L2) | 3.00 | 29.60 | 164.9 s | 84.9 s | 19.3 s | 8533 |
| average | 100% | 0% | 1.10 | 15.15 | 136.2 s | 56.2 s | 77.4 s | 14562 |
| expert | 100% | 0% | 0.00 | 3.15 | 113.9 s | 33.9 s | 67.5 s | 13864 |

No skill ever buys anything (credits spent: 0). The instruments surfaced
these issues in the old game, which the numbers above include:

1. **Level 2 spawns all at once.** `Game::scroll_y` is not reset between
   levels, so every level-2 wave trigger (200..2200 px) is already passed on
   level 2's first tick: all 43 of its enemies (22 turrets, 20 weavers,
   the boss) are created together.
   Hence L2 `boss_ttk_seconds` == L2 `playing_seconds`, and the pressure
   timeline jumps to ~130 bullets in the first 10 s.
2. **Weavers never enter the playfield.** They orbit their spawn point
   (y = -60 +- 40), firing in from above the screen; they can only be hit
   at the bottom of their loop (kill rate 15-49%).
3. **Enemies are never despawned.** Divers fly off the bottom, turrets
   scroll off it (L2: 16-19 of 22 turrets escape for average/expert); all
   of them stay in `Game::enemies` forever, including into level 2.
4. **The first shop is unaffordable.** The level-1 boss's 500-credit pickup
   spawns on the tick the level clears, so the shop opens before it can be
   collected (it's picked up at the start of level 2 instead). Players
   reach the first shop with ~85-105 credits; the cheapest useful item
   costs 150-300.
5. **Enemy bullets and pickups are not drawn** (`render/sprites.rs` has no
   pass for them; e.g. `boss_480.png` has 25 bullets in flight, none
   visible), and the boss is the same 28 px square (radius 14) as every
   enemy. The bot
   "sees" the simulation, so a human would do far worse than these numbers.
6. Menu, pause, game over and victory have no overlay (their snapshots
   look like gameplay frames); the shop has no backdrop behind its text.
7. Juice timers (`APPROX_FRAME_DT`) advance per rendered frame, so effects
   shorten at high frame rates (hence `--max-fps`).

## Caveats

* The bot reads exact simulation state (positions, velocities, bullets the
  renderer doesn't even draw); skill levels approximate human reaction and
  attention, not human vision. Use it to compare versions of the game, not
  as an absolute difficulty verdict.
* `Autopilot::input` must be called exactly once per tick (enemy velocity
  estimates assume it). The bot keeps its own copies of the last level
  number (`LAST_LEVEL`, guarded by a test against `levels.rs`) and the
  shop slot order (mirrors `game::tick_shop` and `render/hud.rs`).
* Hit causes and shooters are reconstructed by diffing state around each
  tick, so a bullet spawned and consumed within one tick, or a shooter
  that isn't near its bullet, shows up as `bullet:unknown` (~0.1 per run).
  Credits count toward the level in which they're *collected*.
* Snapshots are reproducible in content (simulation + bot are
  deterministic) but not byte-for-byte: the starfield layout, death-burst
  jitter and shake offset use the thread RNG inside `src/render`. Seeding
  that RNG through `Renderer` would make visual diffs possible.
* The live script measures the software rasterizer, not player hardware.
* `simbot`/`snapshot` defaults: `--max-minutes 20` caps runaway runs;
  `--search-minutes 15` bounds the hunt for a scenario's moment.
