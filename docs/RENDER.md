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
| `background.rs` | Clear colour; backgrounds (step 9, not built yet) |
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

## Scenes and snapshots

Scenes are listed in `scenes::NAMES` (gallery, showcase,
boss_overload_focus, focus_graze, stress, roster, megablast_05/20/50,
fx_mix(_reduced), hud_states_1-3, boss_<kind>_p<n>, boss_defeat_*,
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
  scaled capture, roster sizes and tier hues.
