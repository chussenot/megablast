# Render architecture

The renderer implements ART_DIRECTION.md (binding; §7 is the technical
plan, §8 the acceptance per step). Everything lives in `src/render/`; no
other module touches wgpu, winit or glyphon.

## Three parts

1. **Scene adapter** (`scene.rs`). `SceneView` is a render-owned mirror of
   the GAMEPLAY_DESIGN §14 sim contract (plus the §14.2 additions).
   `SceneView::from_game(&Game)` is the only code in `src/render` that reads
   `src/game`, `src/levels` or `src/events`: a field-by-field copy of the
   frozen sim contract (docs/CONTRACT.md). `events_from_game` maps the frame
   loop's `(world_ticks, GameEvent)` pairs 1:1 onto `SceneEvent`.
2. **Pure frame builder** (`frame.rs`). `build_frame(&FrameInput,
   &FrameState, size) -> FrameData` takes no GPU types. It runs the area
   builders into an `InstanceSink` (per-layer budgets, whole-effect
   reservations, drop and covered-pixel counters) and returns the 48-byte
   instances, layer ranges, text items, the clear colour and the letterbox.
   The same input always gives byte-identical output (tested).
3. **GPU submitter** (`mod.rs`). One premultiplied SDF quad pipeline and
   two glyphon text renderers sharing one atlas; six draws per frame:
   bars, L0-L9, field text, L10-L11, HUD text, L12.

`FrameState` holds the only renderer state: the clamped UI clock and the
stamped event log. Every effect is `f(event age)`, ages are in world time
(`world_ticks`, frozen by pause and hitstop) or UI time (screens).

### from_game

Every `SceneView` field is wired from the sim. Translations:

- `GameState::Playing(phase)` flattens to `Playing` (Waves, both gates),
  `BossWarning` (both warnings), `Boss` (mid-boss and boss) or
  `BossDefeated`.
- The boss core is the boss body: `from_game` prepends a `Core` part
  (id `scene::CORE_PART`, radius `Boss.radius`, phase HP); the sim's parts
  follow as `Emitter`s with their `PartId`.
- Menu, tally-line, shop-item and purchase-failure labels are render's UI
  text (`scene.rs`); the Shop's own `MenuView` maps to `None` (the shop
  screen draws it). A confirm prompt's cursor is `yes` (NO = 0, YES = 1).
- `BossExplosion.size >= 1.0` draws Death-L, below Death-M (GD leaves
  `size` unscaled). `BulletsCancelled` pays gold when `credits > 0`.
- `Game.effects_reduced` (the menu toggle) forces REDUCED, as does
  `MEGABLAST_REDUCE_MOTION=1`. `Game.hitstop > 0` draws with alpha 1.
- `ShotView.tier` is the current cannon tier (shots do not carry one).

Sim fields render does not read: `hit_flash` (enemy, part, boss, drone;
render flashes from `EnemyDamaged`/`BossDamaged`/`DroneHit` ages instead),
`Boss.hull` capsules (render draws its own silhouettes), `Boss.pattern`,
`loop_ticks`, `Beam.prev_*`, `Shot.damage`, `Player.respawn_ticks`,
`Enemy.on_screen`, `pace`, `controls_card`, `resume_freeze`,
`ShopView.lockout_ticks`, `volume` (only in the menu label) and the
audio/flow-only events (`FiringChanged`, `EnemySpawned`, `EnemyFired`,
`BeamStarted`, `HintShown`, `PaceChanged`, `Hitstop`, `Paused`, …).

## Modules

| File | Draws |
|---|---|
| `palette.rs` | sRGB tokens, linearisation, sector ambients, the WGSL prelude |
| `shapes.rs` | `Instance`, the 15 shape ids, `quad_bounds`, `ring`, outlines |
| `shader.wgsl` | Exact SDFs, stroke/fill/glow, bullet and reticle composites |
| `layers.rs` | `Layer` order and budgets (5,242 instances), `InstanceSink` |
| `background.rs` | Clear colour; B1 signature, B2 stars, B3 megastructure, B4 grid (§5) |
| `entities.rs` | Ship family, shots, enemies, telegraphs, pickups, bullets, reticle |
| `boss.rs` | Boss part roles (core, emitter, destroyed) |
| `fx.rs` | Age-based FX, `limit_flashes`, `shake_offset`/`apply_shake` |
| `hud.rs` | Edge HUD, proximity fade, keycaps, the hint |
| `screens.rs` | Title, attract, intro, WARNING, tally, shop, pause, game over, wipe |
| `logo.rs` | The 50-stroke vector logo |
| `text.rs` | Type scale, bundled OFL fonts, shaping cache, coverage helpers |
| `viewport.rs` | Integer letterbox maths |
| `scenes.rs` | Hand-built `SceneView`s for snapshots and tests |

Fonts are `assets/fonts/*.ttf` (OFL 1.1, licences beside them), loaded with
`include_bytes!` into an empty font database: no system fonts.

## Backgrounds (§5, step 9)

`Bg { sector, scroll, time, streak }` is the whole input: `scroll` is
`bg_scroll_y` interpolated between ticks, `time` is world time (frozen by
pause), `streak` the near-star half-length `0.5 + scroll_speed·0.012`
times the closed-form speed multiplier (4× over 0.3 s in SectorIntro,
Victory and after `MegablastFired`). Periodic parts (rails, braces,
grates, honeycomb, grid) come straight from `scroll · parallax`; random
parts (stars, the Halo's passing ring arcs) per 800 px chunk from
`hash(sector, layer, chunk)`, stratified in y so a screen holds a steady
count. Signature elements wrap far off screen, so they never pop.

| Layer | Halo Drift | Foundry Ward | The Core |
|---|---|---|---|
| L0 B1 (0.03) | r 900 crest, 64-segment ring, 0.01 rad/s | r 240 ring + 6 hatches | r 120/180/240 rings + 6 counter-rotating arcs |
| L1 B2 (0.12 / 0.25) | 90 points + 140 streaks | 40 + 60, 40 rising embers | 70 + 100, 40 dust motes |
| L2 B3 (0.55) | rails 36/564, braces /160, r 700 arcs | H-beam rails 60/540, braces /128, grate pairs /256 | rails 48/552, honeycomb beside the rails, 4 static spokes |
| L2 B4 (1.0) | grid 64 × 96 | same | same |

The title draws Halo Drift drifting 40 px/s on the UI clock (§6.5); the Shop
draws none. Budgets: L0 ≤ 32 (Core iris rings use a third of
`ring_segments`, the sun half), L1 ≤ 320, L2 background ≤ 300 of 384.
Acceptance: `background::tests` measure each layer's parallax from the
instances (every element found moved by `parallax · Δ`); the GPU test
masks everything above L2 and finds no pixel group above L 0.045 wider
than a star (3 px with AA, near streaks 3 × 5) and no star above
L 0.32; two runs are pixel-identical.

## Scenes and snapshots

Scenes are listed in `scenes::NAMES` (gallery, showcase,
boss_overload_focus, focus_graze, stress, roster, megablast_05/20/50,
fx_mix(_reduced), hud_states_1-3, boss_<kind>_p<n>, boss_defeat_*,
sector_1-3,
every screen, wipe_mid and the window
sizes). Render them with the real renderer:

```sh
cargo run --bin snapshot -- --scene all --out snapshots
cargo run --bin snapshot -- --scene stress --bench 20 --fallback-adapter   # lavapipe timing
LP_NUM_THREADS=4 cargo run --release --bin snapshot -- --scene stress --fallback-adapter --bench 20
```

Each line prints instances, covered Mpx, drops and build/frame/CPU ms.
`--size WxH` overrides the target size. Do not commit PNGs.

`MEGABLAST_CVD_OUT=dir cargo test --test render_gpu colour_blind` writes
protan/deutan/tritan simulations (Machado 2009) of `showcase` and
`boss_overload_focus`.

## Tests

- CPU (`cargo test --lib`): determinism of every scene, fill gates
  (stress <= 1.6 Mpx, Megablast <= 2.2 Mpx), the flash limiter, 3 Hz, pause
  freeze, shake/REDUCED, HUD outside the field, proximity fade, glyph
  coverage of every emitted string, Orbitron ink, telegraph visibility.
- GPU (`tests/render_gpu.rs`, skipped without an adapter): token swatches,
  white bullet centres, reticle disc (also during the blink), masked L4/L5
  luminance, colour-blind bullet signature, letterbox/HiDPI against the
  scaled capture, roster sizes and tier hues (background masked), the
  step-9 background luminance cap and run identity, the resize storm,
  and the step-10 soak (below).

### Step 10 soak (headless stand-in for the 10-minute windowed run)

`step10_soak_real_sim_has_no_wgpu_errors` plays the real sim with the
autopilot (seed 3, average skill), renders every frame offscreen through
`render_to_view` at 60 fps (2 ticks per frame) and installs a
`Device::on_uncaptured_error` handler that records every wgpu error. It
runs 1,500 frames under `cargo test`; the full soak is

```sh
MEGABLAST_SOAK_FRAMES=36000 cargo test --release --test render_gpu step10_soak -- --nocapture
```

Measured on the RADV Phoenix (Vulkan) adapter: 36,000 frames (10 minutes
of play) through Title, SectorIntro, Playing, Boss, BossDefeated,
SectorClear, Shop and GameOver in 6.2 s, 0 wgpu errors, 0 dropped
instances. Limits: no surface (acquire/present and resize are covered by
the resize-storm test, not here), and wgpu's `log` warnings are not
captured (the crate installs no logger); validation errors are.

Step 7's "±2 px of §6.5" is not automated: §6.5 gives single y values
without saying whether they are ink centres, tops or baselines, so the
check stays a snapshot review. Deliberate deviation: the title's HI line
sits under the last menu row (§6.5 places it at y 600 for a two-row
menu; the sim's title menu has three or four rows).
