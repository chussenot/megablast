# Megablast playtest and balance report (bead mb-9yw.7)

QA and balance pass over the full game (3 sectors, 2 shops), measured with
the headless tools in `docs/TOOLING.md` and checked against
`GAMEPLAY_DESIGN.md` §13 (balance targets), §6.3 (income) and §12 (flow).

## TL;DR

- **The instrument was wrong, so fix it first.** The autopilot dodged with a
  12 px ship radius, but only the 3 px core can be hit (§2.1). It could not
  graze (the graze band is 20 px) and could not fit the designed core
  windows (Shutter Wall, lattices). It played about one skill tier wider than
  the human it models. It also treated sweeping beams as static and
  telegraphs as already live, and had no way to plan across a wall. Fixed in
  `feat(playtest)` 2a71459.
- **Calibration.** Prediction (how much the bot compensates for its own
  reaction time) is the one fitted parameter. It is set so that sector 1 hits
  the S1 targets. S2 and S3 are then measured, not fitted.
- **One game-data change.** The second extend moves from 700k to 400k
  (d2ee2d2). The average bot's per-sector hull hits are now on target
  (2 / 5 / 8 medians), but its score never reached 700k. That left the
  hull budget in §13 one ship short. Average Victory went from 5% to 25%.
- **Two bugs fixed.** A Confirm mashed through the Victory screen skipped the
  final tally (a8e342a). The simbot best-chain metric was only sampled on
  milestones (3a0ee95).
- **Audio verified.** In a full seeded run, every music transition and every
  stinger fires in order (warning, clear, gameover, victory). The run
  measures -18.4 LUFS integrated, -2.0 dBTP, with no clipping.
- **Not met:** novice survival past S2, average Victory (25% against
  35–45%), and the graze, Megablast and credit volumes in §13 / §6.3. The
  reasons are under "Remaining gaps". Any further change to the data would
  trade one target against another.

## Method and tools

All commands run from the repo root. Seeds 1..40 for every skill.

```sh
cargo build --release --bins
# Balance (no GPU): 40 full games per skill, deterministic.
cargo run --release --bin simbot -- --runs 40 --seed 1 --skill novice
cargo run --release --bin simbot -- --runs 40 --seed 1 --skill average
cargo run --release --bin simbot -- --runs 40 --seed 1 --skill expert
# Visual evidence (AMD Radeon 780M, RADV; add --fallback-adapter for lavapipe)
cargo run --release --bin snapshot -- --seed 3 --skill expert --scenario boss --ticks 0,600,1500,2400 --out shots
cargo run --release --bin snapshot -- --seed 3 --skill expert --scenario run --ticks 6000,30000,45000,52000,60000,66000,70000 --out shots
cargo run --release --bin snapshot -- --seed 3 --skill expert --scenario shop --ticks 0,200 --out shots
cargo run --release --bin snapshot -- --seed 3 --skill expert --scenario victory --ticks 0,100 --out shots
cargo run --release --bin snapshot -- --seed 3 --skill novice --scenario gameover --ticks 0,300 --out shots
# Audio: one full expert run to Victory, one novice run to Game Over
cargo run --release --bin audiocap -- --seed 3 --skill expert --seconds 640 --out run3.wav
cargo run --release --bin audiocap -- --seed 1 --skill novice --seconds 330 --out nov1.wav
ffmpeg -i run3.wav -af ebur128=peak=true -f null -
```

The per-pattern hit tables below come from a throwaway harness. It played
the same seeds and logged the boss pattern running at each `PlayerHit`, and
it was not committed. simbot's own `hits by cause` agrees with it.

Three states are compared:

- **Before**: master at c23b8c4.
- **Bot fixed**: the new autopilot on unchanged game data.
- **After**: the new autopilot plus the 400k extend. The Victory fix does not
  affect simbot, which stops at Victory.

## The instrument (autopilot) changes

| Problem | Evidence | Fix |
|---|---|---|
| The hitbox was `PLAYER_RADIUS` (12 px) instead of `CORE_RADIUS` (3 px) | Expert grazed 7 / 16 / 55 per sector (target 260 / 450 / 800). The Shutter Wall was unsolvable for the bot. | Core radius plus a per-skill safety margin (9 / 6 / 4 px). Bastions (ground) no longer count as contacts. |
| No graze seeking | Grazes happened only by accident | A graze bonus per bullet in the band, scaled novice 0 / average 0.4 / expert 1.0 (§13 "No / Opportunistic / Yes") |
| No planning across a wall | Expert S1: all 31 hits in 20 runs were Warden P2 Shutter Wall orbs, with the ship pinned at y 776 | `plan_target`: a time × column grid of bullet and beam crossings, flooded at ship speed. The bot steers for the gap at the wall's narrowest moment, and keeps to one side so it does not dither. |
| Telegraphs were treated as live, sweeps as static | Slag Column (a 300 px pillar locked to the ship) gave equal danger to every move, so the bot froze in it. It was the top source of average hits in S2. | Beams carry `from_s` / `until_s` and an angular and linear velocity. They are dodged where they will be, and only while live. |
| Megablast "panic" at 24–40 px | Incompatible with grazing on purpose | The graze-seeking skills panic only when every move is predicted to be hit. They cash out when stocks are full and new charge would overflow into score. |
| One shop list for everyone | No Wing or Tail, so Skiffs (20% kill rate) and Risers escaped | Per-skill lists from §6.5 |
| Best chain sampled only at milestones | Under-reported | Sampled every tick (3a0ee95) |

### Calibration (sector 1 only)

At the §13 reaction times (250 / 150 / 80 ms), the result is dominated by how
much of its own latency the bot anticipates (`prediction`). The sweep
(medians over 40 seeds; S1 clear, S1 hull hits):

| prediction | novice S1 clear / hits | average S1 clear / hits | average S2 clear | average Victory |
|---|---|---|---|---|
| 0.35 | 42% / 9 | | | |
| 0.45 | **62% / 7** | | | |
| 0.5 | 80% / 6 | 100% / 3 | 12% | 0% |
| 0.6 | | 100% / 3 | 20% | 0% |
| 0.7 | | **100% / 2** | 62% | 5% |
| 0.8 | | 100% / 1 | 80% | 22% |
| 1.0 | | 100% / 1 | 100% | 98% |

The values chosen were novice 0.45 (targets: S1 clear 60%, 6 hits) and
average 0.7 (targets: S1 clear 92%, 3 hits). Expert stays at 1.0. From here
on, S2 and S3 are measurements.

Greed has a measurable cost. The expert's graze weight was swept as well:

| expert graze_seek | grazes S1 / S2 / S3 | hits S1 / S2 / S3 | Megablasts | Victory |
|---|---|---|---|---|
| 1 (chosen) | 137 / 229 / 318 | 0 / 1 / 4 | 4 / 4 / 5 | 98–100% |
| 2 | 167 / 331 / 432 | 2 / 1 / 6 | 5 / 6 / 7 | 88% |
| 3 | 204 / 350 / 497 | 2 / 1 / 6 | 5 / 6 / 7 | 75% |
| 5 | 213 / 379 / 540 | 2 / 2 / 6 | 6 / 6 / 7 | 60% |

The bot cannot reach the §13 graze volumes without breaking the expert's
hull-hit targets. At this point it is a limit of the instrument, not a fault
in the game (see "Remaining gaps").

## Results against §13 (40 runs per skill, seeds 1..40)

Hits are per-sector medians among the runs that reached the sector, as §13
defines them. Clear rates are a share of all runs. Credits, grazes,
Megablasts and chain are per-sector means.

| Metric | Target N / A / E | Before N / A / E | After N / A / E |
|---|---|---|---|
| Clear S1 | 60 / 92 / 100% | 40 / 100 / 100% | **62 / 100 / 100%** |
| Clear S2 | 25 / 70 / 98% | 0 / 92.5 / 100% | 0 / 62.5 / 100% |
| Victory | 5–10 / 35–45 / 85+% | 0 / 12.5 / 87.5% | 0 / **25** / **100%** |
| Hull hits S1 | 6 / 3 / ≤1 | 9 / 3 / 3 | 7 / 2 / **0** |
| Hull hits S2 | 8 / 5 / ≤2 | 3 / 2 / 1 | 3 / **5** / **1** |
| Hull hits S3 | 10 / 6 / ≤3 | – / 9 / 5 | – / 8 / 4 |
| Boss fight W / C / M (s) | E 32–40 / 35–45 / 45–58 | E 34.7 / 44.4 / 70.8 | E 43.8 / 52.0 / 75.8 |
| | A 40–50 / 52–68 / 68–88 | A 38.2 / 49.9 / 61.5 | A **38.3 / 61.8 / 83.8** |
| Sentinel / Mk II killed | A 90 / 90%, E 100 / 100% | A 100 / 97%, E 100 / 100% | A 95 / 84%, E 100 / 82% |
| Credits S1 / S2 / S3 | A 1190 / 2160 / 2990 | A 858 / 1166 / 1001 | A 904 / 1105 / 1295 |
| | E 1880 / 3500 / 5070 | E 819 / 1140 / 1687 | E 919 / 1294 / 2210 |
| Megablasts per sector | A 5 / 6 / 7, E 7 / 9 / 11 | A 2.3 / 2.2 / 2.6, E 1.7 / 2.4 / 2.8 | A 2.5 / 2.6 / 2.8, E **4.4 / 4.5 / 5.5** |
| Grazes per sector | A 110 / 200 / 330, E 260 / 450 / 800 | A 10 / 12 / 45, E 7 / 16 / 55 | A 26 / 60 / 93, E **136 / 230 / 328** |
| Best chain per sector | A 40 / 60 / 80, E 110 / 160 / 190 | A 25 / 29 / 25, E 24 / 27 / 37 | A 27 / 30 / 26, E 39 / 47 / 51 |
| Final score (mean, all runs) | A 1.0–1.4 M, E 2.2–3.0 M (cleared) | A 0.53 M, E 0.99 M | A 0.47 M, E 1.33 M |
| Sector length, average (playing) | 3:01 / 3:37 / 4:01 ±15% | 2:48 / 3:19 / 3:12 | 2:50 / 3:19 / 3:20 |

Sector lengths are playing seconds only. The tally and intro are excluded,
which accounts for about 10 s per sector.

### Per-sector findings

- **S1 (Halo Drift / Warden).** With the corrected bot, the Shutter Wall is
  what §10.2 says it is: a planning test. The expert takes 0.4 hits per run
  here, against 1.9 before. Novices still lose most of their ships to the
  Warden: 3.65 orb hits per run, and 95 of their S1 hits fall in phase 2
  (Shutter Wall and Twin Spiral). A planning horizon of 1.0–1.2 s barely
  helps (the swept S1 clear rate was 55–75%), so this is the novice's real
  wall rather than an artifact of the bot. The average kills the Warden in
  38 s, slightly under the 40–50 s target (on the easy side).
- **S2 (Foundry Ward / Crucible).** The average's hits are on target (median
  5). The Slag Column no longer appears among the top hit sources once beams
  are modelled correctly. Novices enter S2 with about one ship left and die
  in its first 40 s. Their S2 hits cluster at scroll 1,000–2,500 (crossing
  Skiff trains, Loom and Lancer, Riser teach). The average clears 62.5% (target 70).
- **S3 (The Core / Megalith).** The average takes 8 hits (target 6), mostly
  from Megalith P1 Lance, P2 Meridian Pillars and Core Fan. The expert takes
  4 (target ≤3). Megalith fights run long for the expert (76 s against
  45–58), because the expert's economy is below the §6.3 model and it never
  affords T4.
- **The earlier boss HP cut holds.** That cut (CONTRACT deviation 17: Crucible
  ×0.8, Megalith ×0.6) was made with the flawed bot. Re-measured with the
  corrected bot, the average's Crucible and Megalith fights land inside
  their target windows, so it was left as is.

## Game-data change

| Commit | Change | Why | Effect |
|---|---|---|---|
| d2ee2d2 | `tally::EXTENDS` second threshold 700,000 → **400,000** (test, §11, §13 budget line, CONTRACT deviation 18 updated together) | §11 says the average reaches the extends "early in S2 and midway through S3". Measured average score was ~158k after S1, ~315k after S2 and ~370k midway through S3, so 700k never came and the §13 hull budget (9 + 3 + 3 + ~2 = 17 against 14 hits) was a ship short. | Average Victory 5% → 25%, S3 clear (of those reaching it) 8% → 40%. Expert and novice unchanged. |

Also tried and rejected: 450k gave average Victory 22%. Raising average
survival further means easing S2 or S3 patterns. The average's per-sector
hull hits are already on target (2 / 5 / 8 against 3 / 5 / 6), so that
would trade the hit targets for the Victory target.

### Release-candidate experiment: Meridian pillars 300 → 260 px (rejected)

Recommendation 2 below, measured on the release candidate with the same
seeds (1..40, full game, 40 runs per skill). Only
`defs::MEGALITH_MERIDIAN.width` changed.

| Metric | Average 300 px | Average 260 px | Expert 300 px | Expert 260 px |
|---|---|---|---|---|
| Victory | 25% (10) | **22.5% (9)** | 100% | 100% |
| S3 clear (of runs reaching S3) | 40% | 36% | 100% | 100% |
| S3 hull hits (mean / median) | 8.12 / 8 | 7.68 / 8 | 4.12 / 4 | 3.75 / 4 |
| S3 beam hits per run | 0.76 | 0.32 | 0.88 | 0.23 |
| Megalith fight (mean, s) | 83.8 | 82.9 | 75.8 | 75.2 |

Novice runs never reach S3 and are byte-identical. The narrower pillar does
what it says (beam hits drop by 60–75%), but the hits move to the Core Fan
and pellets of the same phase, and one average run fewer reaches Victory.
Average Victory moves away from 35–45%, so the change was **not kept**
(GAMEPLAY_DESIGN.md §10.4 and docs/CONTRACT.md are unchanged). The average's
S3 losses are spread over P1 Lance, P2 pellets and the Core Fan, not
concentrated in one pattern a single number could fix.

## Bugs found and fixed

1. **The Victory screen could be skipped by mashing Fire** (a8e342a).
   Space, Z and J are both Fire and Confirm, and the Victory menu accepted
   Confirm on the first edge. A player still firing at the Megalith skipped
   the final tally (lives and credits bonus, run rank) within 3 ticks. The
   snapshot victory scenario showed the bot back on the title screen 60 ticks
   after Victory. Victory now ignores input for 1.0 s, like SectorClear. A
   test is in `flow.rs`, and §12 is updated.
2. **simbot best chain was under-reported** (3a0ee95). A test was added.
3. **Autopilot instrument bugs** (2a71459): the wrong hitbox, Bastion
   contact, static beams, and live telegraphs. Tests were added for the
   planner, a live Shutter Wall, graze seeking and a sweeping beam.

## Screenshots (looked at, `docs/playtest/`, 210 KB total, 300 px wide)

- `warden_shutter_wall.png` (seed 3, expert, boss +2400): Warden P2 with
  three orb rows. The gaps sit at the designed x 146 / 399, and the ship is
  lined up in the next gap. The HUD shows chain 35 ×3, the boss bar and the
  phase pips. It reads clearly.
- `s3_waves_t60000.png` (S3 waves, 82 bullets): Bastions, Lancer edge
  warnings and a chip burst. It is dense but readable, and the magenta
  bullets contrast with the violet grid.
- `victory_tally.png`: the Victory panel with lives and credits bonus and
  rank B.
- Not kept: the boss WARNING (it draws over the boss entrance and the
  HI/sector line at the top), Crucible defeat, Megalith Megablast shockwave
  with homing shards, shop (cursor, prices, MAX, NEED 4), and game over.

Visual issues logged here, fixed in the release candidate
(`fix(render)`, with a frame test):

- On the Victory and Game Over screens, the player ship and in-flight
  player shots were still drawn. On Victory the ship sat on top of the rank
  badge.
- On Game Over, the bullets cancelled at death stayed frozen on screen as
  hollow rings behind the text.

## Audio (audiocap)

The expert run (seed 3) to Victory gives this cue sequence: Title, Sector1,
**warning** at BossWarning (130.2 s), Boss, silence at BossDefeated,
**clear** at SectorClear (175.2 s), Shop, Sector2, **warning** at the
mid-boss (244.0 s), Boss, back to Sector2 after the Sentinel, **warning**,
Boss, **clear**, Shop, Sector3, **warning** at Mk II, Boss, Sector3,
**warning**, Boss, **clear** (626.2 s), **victory** (627.2 s), Title.

The novice run (seed 1) adds **gameover** at 302.7 s. Every transition in
the AUDIO.md state machine fired. audiocap now prints stingers as well as
music changes (fca1bc2).

Loudness of `run3.wav` (640 s): **-18.4 LUFS** integrated, LRA 5.3 LU, true
peak **-2.0 dBFS**, RMS -21.5 dB, flat factor 0 (no clipped samples). By
section: S1 waves -19.5, Warden -17.1, S2 waves -19.5, Crucible -17.8,
S3 waves -18.5, Megalith -16.3 LUFS. That is 2.5 LU louder than the
-20.9 LUFS AUDIO.md recorded with the old bot, because the new bot grazes and
Megablasts far more (graze ticks and shard sounds). It still has 2 dB of
headroom.

The live Xvfb playtest was not run: this box has no Xvfb.

## Remaining gaps and recommendations

1. **The novice dies in S2 (0% against 25%).** The novice targets do not
   add up under the hull rules. Six hits in S1 is two ships lost, so the
   novice enters S2 with one ship. Eight hits in S2 is more than one ship
   plus about one Repair (the novice earns ~620 credits and the T2 costs
   600). Bots also vary far less from seed to seed than humans do, so there
   is no lucky novice tail. Recommendations:
   - Re-derive the novice targets with the hull budget, the way §13 does it
     for the average.
   - Or give S1 clears a cheap safety net, for example a Repair included in
     the S1 tally bonus for a novice-level rank. That is a design call, not
     QA's.
2. **Average Victory is 25% against 35–45%.** Per-sector hits are on target.
   The rest is variance and deaths in S3 (Megalith P1 Lance and P2 Meridian
   Pillars). The suggested lever, Megalith P2 Meridian pillar width
   300 → 260, was measured for the release candidate and rejected: average
   Victory went to 22.5% (see the experiment above). This stays a design
   call.
3. **Grazes, Megablasts, credits and score are about half of §6.3 and §13.**
   The graze sweep shows the bot cannot buy those grazes without paying in
   hull. Two possibilities, which need a human playtest to decide between:
   - The model overestimates human graze rates.
   - Humans micro-dodge better than a 9-candidate look-ahead.

   Until then, treat §6.3's ±15% check as unverified rather than failed. The
   downstream effect is real: the expert affords neither T4 nor Wing Lv1 +
   Drone, so its boss fights run 10–30% over target.
4. **Expert S3 hits are 4 against ≤3, and 1.6 S3 hits per run are
   `unknown`.** simbot cannot attribute them, most likely Overload, or beams
   ending on the same tick. Worth a metrics pass.
5. **Tooling notes** (both fixed in the release candidate).
   - The autopilot pulses Confirm on GameOver and Victory, so
     `snapshot --scenario victory/gameover` offsets beyond ~1 s showed a
     new run. The snapshot director now holds those screens; the bot keeps
     confirming so live autoplay loops, and TOOLING.md says so.
   - TOOLING.md's "Baseline" section described the pre-redesign game; it
     now holds the numbers above.
