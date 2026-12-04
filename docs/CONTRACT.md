# Simulation → Render / Audio contract

Owner: Gameplay Engineer. Source of truth: GAMEPLAY_DESIGN.md §14 and §14.2;
this file records how they were realised in code and every deviation.
`tests/contract.rs` breaks when a consumer-visible shape changes.

## Rules

- `src/game` is read-only to consumers: read `pub` fields, never write them.
- One tick = 1/120 s. Timers are in ticks unless the name ends in `_s`.
- Coordinates: 600×800 playfield, y down.
- **Angles are radians, 0 = straight up, positive = clockwise (toward +x).**
  Direction of angle `a` is `(sin a, −cos a)`. `Enemy.facing`, telegraph
  shapes, `Beam.angle` and `EnemyDied.facing` all use this convention.
- Moving entities carry `prev_x/prev_y` (previous tick) for interpolation;
  bullets and shots are extrapolated from `vx/vy` instead.
- Hitstop: `Game.hitstop > 0` freezes the world; render with alpha = 1.

## Events (`src/events.rs`)

`Game.events: Vec<GameEvent>` is filled by `tick()` and drained by the frame
loop, which stamps every event with `Game.world_ticks` (§14.2 #1). The
variant list is §14.1 verbatim, plus `EffectsChanged { reduced }` (see
deviations). `GameEvent::name()` and `events::EVENT_NAMES` give stable names.
`GameEvent` is `Clone`, not `Copy` (`BulletsCancelled.positions` is a `Vec`).

Payload enums: `KillCause`, `CancelCause`, `ChainBreakCause`, `DroneLossCause`
(in `events.rs`); `Weapon`, `BulletKind`, `BeamKind`, `TelegraphShape`,
`PartId` (= index into `Boss.parts`), `MenuKind`, `Item`, `FailReason`,
`TallyLine`, `Rank`, `GameState`, `Hint` (in `game`); `EnemyKind`,
`BossKind`, `Edge`, `Pace`, `PatternId` (in `levels`).

`StateChanged { from, to }` fires on **every** change of `Game.state`,
sub-states included (`Playing(Waves)` → `Playing(BossWarning)` …).

## State (`src/game`)

| Type | Where | Notes |
|---|---|---|
| `GameState` | `game` | `Title, Attract, SectorIntro, Playing(PlayPhase), Paused, SectorClear, Shop, GameOver, Victory` |
| `PlayPhase` | `game` | `Waves, MidBossGate, MidBossWarning, MidBoss, BossGate, BossWarning, Boss, BossDefeated` |
| `GameState::in_sector()` | `game` | `SectorIntro` or any `Playing(_)` |
| `Input` | `game` | `up down left right fire focus megablast pause confirm back`; `to_bits/from_bits` (u16), `ALL_HELD` |
| `Game` | `game` | every §14 field, plus `effects_reduced`, `drones`, `megablast`, `chain`, `enemies`, `enemy_bullets`, `beams`, `player_shots`, `pickups`, `boss`, `shop`, `telegraph_prims`, `telemetry` |
| `Player` | `game::player` | §14 fields + `bank_ticks: i8` (§14.2 #11); hitbox `CORE_RADIUS` 3, `PLAYER_RADIUS` 12 is the visual half-size |
| `Loadout` | `game::weapons` | `cannon_tier, wing_lv, tail_lv, magnet_lv, capacitor_lv, drones_owned` |
| `Drone` | `game::weapons` | §14 fields |
| `Megablast`, `Shockwave`, `Chain` | `game::megablast` | §14 fields |
| `Enemy` | `game::enemies` | §14 fields + `age` (ticks, §14.2 #6) |
| `Telegraph`, `TelegraphShape`, `TelegraphPrim`, `PrimKind` | `game::telegraph` | §14 / §14.2 #8 |
| `Bullet`, `BulletKind`, `Beam`, `BeamKind`, `BeamState` | `game::bullets` | `Beam.prev_x0/prev_y0/prev_angle` (§14.2 #5); `HEAVY_FUSE_TICKS`, `HEAVY_BURST_DISTANCE` (§14.2 #9) |
| `Shot`, `Weapon` | `game::weapons` | §14 fields (+ `damage`) |
| `Pickup`, `PickupKind` | `game::pickups` | `id, kind, x, y, prev_x, prev_y, vx, vy, value, homing, ticks_left, age, from` (§14.2 #4) |
| `Boss`, `Part`, `Capsule`, `PartKind` | `game::boss` | §14 fields (+ `radius`, `hit_flash` on `Boss`) |
| `Tally`, `TallyLine`, `Rank` | `game::tally` | `lines: Vec<(TallyLine, value, bonus)>` |
| `ShopView`, `ItemView`, `Item` | `game::shop` | `Game.shop: Option<ShopView>` is live while in `Shop`; cursor 0–7 = `Item::ALL`, 8 = LAUNCH |
| `MenuView`, `MenuKind`, `MenuItem`, `ConfirmPrompt` | `game::menu` | `Game.menu: Option<MenuView>` |
| `EdgeWarning` | `game::waves` | §14 fields |
| `Telemetry` | `game::telemetry` | §13 design-bug counters (tools only) |

Engine caps (§14): enemies 64, enemy bullets 300, player shots 256,
pickups 400, beams 8.

## Deviations from §14 (all additive)

1. `Game.hint` is `Option<(Hint, u32 ticks_left)>` (§14.2 #10 supersedes §14).
2. `Game.effects_reduced: bool` holds EFFECTS: FULL / REDUCED (§14.2 #13);
   `MenuItem::Effects` is in the Title and Pause menus; toggling emits the
   extra event `EffectsChanged { reduced }` so `main.rs` can persist it.
3. `MenuView.confirm_prompt` is `Option<ConfirmPrompt { item, yes }>`.
4. `TallyLine` adds `Lives` and `Credits` for the Victory tally (§11).
5. `Boss.radius` and `Boss.hit_flash` are exposed for the boss core.
6. `Game.shop` is the `ShopView` (`None` outside the Shop).
7. `Game.resume_freeze: u8` counts down the 48-tick freeze after RESUME
   (§14.2 #12); the world (and `state_ticks`) does not advance while > 0.
8. Flow timings live in `game::flow` (`INTRO_TICKS`, `CLEAR_TICKS`,
   `GAME_OVER_TICKS`, `SHOP_LOCKOUT_TICKS`, `SELL_HOLD_TICKS`, …).
   `Game.menu` is `None` during the 240-tick GameOver sequence, then the
   GameOver menu with the cursor on RETRY.

9. Hull hits, death, respawn and the Power Core live in `game::damage`;
   the Power Core is a `Pickup { kind: PowerCore, value: dropped tier,
   ticks_left }`.

10. `Game.telegraph_prims` is rebuilt every Playing tick from every live
    enemy, boss-core and part telegraph and every beam in its telegraph
    state. Conventions: `AimLine`/`Fan` → one `Line` per bullet from the
    emitter, 140 px long; `Ring` → one radial `Tick` per bullet just
    outside the body; `Gap` → a `Bracket` from `a` to `b` across the gap;
    `Rows` → one `Tick` per bullet column; `Flash`/`Glow` → an `Arc` with
    `a` = centre and `b` = a point on its radius; a pillar telegraph → a
    `Bracket` whose `a`/`b` are opposite corners of the column; a line
    beam telegraph → a `Line` along the beam. `progress` is 0..1.
11. Pattern primitive constants live in `game::patterns::defs`
    (`pub`), with `pattern_min_gap`, `wall_gap`, `core_window`; the Heavy
    burst is `bullets::HEAVY_BURST_COUNT/SPEED`, the beam fade
    `bullets::BEAM_FADE_TICKS`.

12. Every boss and mid-boss is built by `Boss::spawn(kind)` (the v1
    1,200 HP pattern boss is gone). Boss modules: `game::sentinel`,
    `game::warden`, `game::crucible`, `game::megalith`, each exposing its
    `PHASE_HP` / part HP and loop constants. `Boss.overload` counts the
    Overload's 840 ticks (1.0 s telegraph + 6.0 s survival) down to `None`.
    Crucible arms leave `parts` alive = false at P3 without
    `BossPartDestroyed` (they break off and pay nothing).
13. The collection line (§6.2) is `pickups::COLLECT_LINE_Y` (260); render
    shows it while `Game.collect_line_y` is `Some`. Sentinel wings pay 20
    credits (§6.1), Warden pods 40, Crucible arms 60, Megalith parts 80.

14. Tally (§11): `Game.tally` is built at SectorClear; lines reveal every
    `tally::LINE_TICKS` (0.35 s) with a `TallyLine` event and their bonus
    scored, then `TallyDone`; SectorClear leaves 3.0 s after the last line
    (Confirm after 1.0 s reveals the rest at once). Values: `Enemies` =
    kill % (0–100), `BossTime` = whole seconds (0 after a timeout),
    `NoMiss` / `Untouched` = 1 when earned. At Victory `Game.tally` holds
    the final `Lives` and `Credits` lines (already scored) and the run rank.
15. Attract (§12, director decision 9): 20 s idle on the Title starts a
    real run of seed `flow::ATTRACT_SEED` with `Game.attract = true`
    (`AttractStarted`); it plays in the usual sector states, which render
    shows as `ViewState::Attract`; `GameState::Attract` is never entered.
    `main.rs` feeds it an Expert `Autopilot` and calls `Game::end_attract`
    on any real key; the sim ends it after 45 s or at its game over
    (`AttractEnded`, back to Title). Music follows the sector states.
16. `Game::state_hash()` digests the world for determinism checks.
17. Balance pass (simbot, 40 runs per skill): Crucible phase HP is
    2400 / 2720 / 2240 (§10.3 ×0.8) and Megalith 3360 / 4080 / 3360
    (§10.4 ×0.6; Overload still exposes the final fifth of phase 3).
18. QA balance pass (PLAYTEST_REPORT.md, corrected autopilot): the second
    extend is at 400,000 (`tally::EXTENDS`, was 700,000) so the average
    player's §13 hull budget (3 ships + 2 extends + Repairs) is reachable.
19. Accessibility pass (the game was too hard): `player::MAX_HULL` is 4
    (was 3), so `Player.max_hull` is 4 and render draws `max_hull`
    segments; the hull regenerates one segment after `player::REGEN_DELAY`
    (600) ticks without a hit, then one per `player::REGEN_INTERVAL` (180)
    ticks, with no event (render reads `Player.hull`). Extends are at
    100k / 250k / 400k / 600k / 800k (`tally::EXTENDS`) and
    `shop::MAX_LIVES` is 7.

## Persistence (`main.rs`)

`<data dir>/megablast/save.txt`: high score, volume, effects (0/1), one
decimal per line; written on `RunEnded`, `VolumeChanged`, `EffectsChanged`;
never by `--autoplay` runs. `QuitRequested` exits the event loop.
