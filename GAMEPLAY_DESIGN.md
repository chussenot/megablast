# MEGABLAST — Gameplay Design Specification

Owner: Game Designer. Status: **[PLANNED]** throughout unless marked otherwise.
Parent: `REDESIGN.md` (binding). Where this file disagrees with REDESIGN.md, REDESIGN.md wins
until amended; deliberate departures are marked **PROPOSAL** with a rationale.
Audience: the Gameplay Engineer builds this, QA balances against §13, and Art and Audio consume §14.

**Conventions.** The playfield is 600×800 px with y pointing down. 1 tick = 1/120 s. Durations
are given in seconds, with ticks in brackets where they matter. Angles are measured from straight
up (0°); positive means to the player's right. "Core" is the player's hitbox centre. All
randomness comes from `Game.rng`. Every number here is a starting value for QA to tune, and must
live in one named `const` or data table, never inline.

---

## 1. Controls & input model

| Action | Keys | Type |
|---|---|---|
| Move (8-way) | Arrows, WASD | held |
| Fire | Space, Z, J | held (auto-fire) |
| Focus | Left/Right Shift, L | held |
| Megablast | X, K | press |
| Pause | Esc, P | press |
| Confirm (menus) | Enter, Space, Z, J | press |
| Back / Sell (menus) | Backspace, X, K | press, or hold to sell |

**New `Input` struct:** `{ up, down, left, right, fire, focus, megablast, pause, confirm, back }`,
all `bool` level states written by `main.rs` (or by the autopilot).

**Edge detection (one mechanism for the whole sim):**
- `Game` keeps `prev_input: Input`, and `pressed(b) = cur.b && !prev.b`. This replaces
  `pause_was_held` and `shop_prev_input`.
- On every state change, set `prev_input = Input::ALL_HELD`. A button held across a transition
  (fire while killing the boss, for example) therefore never reads as a fresh press until it has
  been released.
- Fire, focus and movement are level-triggered in Playing, so they keep working across a
  transition.
- Megablast pressed during hitstop is latched and runs on the first tick after the hitstop ends.
- Menu key-repeat for Up/Down: first repeat after 0.30 s held (36 ticks), then every 0.10 s
  (12 ticks). Counted in sim ticks, so it is deterministic.
- In menus, Pause acts as Back, except that in Paused it means Resume.

**Menus.** Every menu is vertical. Up/Down move the cursor and wrap. Confirm selects. Back cancels.
Destructive entries (Restart run, Quit to title) open a NO/YES prompt with NO selected.

---

## 2. Player

### 2.1 Movement & body

| Parameter | Value | Purpose (pillar) |
|---|---|---|
| Normal speed | 300 px/s, instant start and stop, diagonals normalised | Agile repositioning (1) |
| Focus speed | 140 px/s | Threading gaps and lattices (1) |
| Movement bounds (core) | x ∈ [16, 584], y ∈ [96, 776] | The top 96 px is the spawn lane, so a top entry can never land on the ship (1) |
| Hitbox core | collision radius **3 px**; drawn as a 4 px white dot with a dark ring, always visible | Honest, precise dodging (1) |
| Ship visual | ~28×32 px silhouette, centred on the core | Readable avatar that is clearly larger than the hitbox |
| Pickup radius | 22 px from the core | Collection uses the whole ship, not the core |
| Graze radius | 20 px (see §5) | |
| Spawn / respawn | (300, 700) | |

### 2.2 Hull, invulnerability, lives

- **Hull:** 3 segments. Every enemy bullet, beam tick or body contact removes 1. Hull carries
  over between sectors; only Repair (§6) and respawn restore it.
- **Hull hit:**
  - 6-tick hitstop.
  - 1.0 s (120 ticks) of invulnerability, with the ship blinking at 10 Hz.
  - Every enemy bullet within 64 px of the core is cancelled. This anti-chain-hit cancel gives
    **no** shards.
  - The chain breaks (§5).
  - The Megablast meter loses 50% of its partial charge; full stocks are kept (**PROPOSAL**,
    see §16).
  - Bullets pass through the ship during invulnerability instead of being used up (fixes v1).
- **Lives:** start with 3 ships, maximum 5. Extra ships come from score thresholds (§11) and the
  shop.
- **Death** (last hull segment lost):
  1. 18-tick hitstop and an explosion.
  2. Every enemy bullet on screen is cancelled, with no shards.
  3. The chain breaks.
  4. All drones are lost.
  5. The cannon drops one tier, and the lost tier is released as a Power Core (§2.3).
  6. Megablast: partial charge goes to 0 and stocks are capped at 1. Dying while hoarding
     2–3 stocks is the cost of greed; the one kept stock is the comeback tool.
  7. After 1.0 s the ship respawns at (300, 860) and flies in to (300, 700) over 0.5 s. The
     player has control during the fly-in.
  8. Respawn invulnerability lasts 3.0 s from the moment of respawn. The ship can fire, but
     cannot graze.
  9. The hull refills to 3.
- With lives at 0, the death goes straight to GameOver. `PlayerRespawned` is **not** emitted
  (fixes v1).
- **Contact:** touching any enemy body or boss collider costs one hull segment. A Mote or Skiff
  that touches the ship is destroyed, with no score and no credits; every other enemy keeps
  going.

### 2.3 Power Core recovery (replaces the v1 death spiral)

| Rule | Value |
|---|---|
| Drops when | You die with cannon tier ≥ 2. At tier 1 nothing drops |
| Spawn | Death position, clamped to x ∈ [40, 560], y ∈ [140, 600] |
| Motion | Bounces inside x ∈ [20, 580], y ∈ [120, 700] at 90 px/s; first heading is up-left on odd deaths and up-right on even deaths |
| Lifetime | 10 s, blinking for the last 3 s, then `PowerCoreExpired` |
| Pickup | Core within 28 px. Magnet and the collection line do **not** pull it; the player must commit to it |
| Effect | Cannon tier +1, never higher than the tier it dropped from |
| Only one at a time | A death while a core is still out destroys the old core, then drops the new one |
| End of sector | The boss-defeat vacuum (§6.3) collects a living core |

Purpose (pillar 1): death costs time and drones, but a skilled recovery restores your power.
You get "one more go" instead of the v1 spiral.

### 2.4 Drones (real positioned pods)

| Parameter | Value |
|---|---|
| Count | 0–2 (shop) |
| Slots, normal | (−36, +8) and (+36, +8) relative to the core: wide flanks |
| Slots, focus | (−18, −14) and (+18, −14): tucked in front, a forward shield |
| Following | `pos += (slot − pos) · min(1, 20·dt)`, so lag is visible and readable |
| Hitbox | radius 8 (visual 14 px) |
| Absorbs | Any enemy bullet that touches the drone: the bullet is removed and integrity drops by 1 (a Heavy costs 2). Beams pass through. Enemy bodies are ignored |
| Integrity | 4. No regeneration in a sector; refilled to 4 at every SectorIntro |
| Lost when | Integrity reaches 0 (`DroneLost{cause: Destroyed}`), or the player loses a life (all drones, `cause: PlayerDied`) |
| Fire | Only while Fire is held (this fixes AFK play). See §3 |

Purpose (pillars 1 and 2): a shield you place with your own movement, plus extra DPS. Because
drones die with you, buying them is a bet on your own survival.

---

## 3. Weapons

All player shots have collision radius 4. They are culled once outside [−16, 616]×[−16, 816];
the v1 culling checked only y. **Focus rule:**
- Every forward-firing stream (cannon, wing guns, drones) goes to 0° and draws in toward the ship.
- Forward damage is multiplied by **1.25**.
- Wing guns swing forward.
- The tail gun is unchanged.

In short, focus is slow and puts all firepower forward; normal mode is fast and covers a wide
area. Encounters with side and rear entries punish players who stay in focus.

### 3.1 Main Cannon (12 volleys/s = every 10 ticks, 900 px/s)

| Tier | Centre pair (x ±6, 0°) | Inner pair (x ±10) | Outer pair (x ±12) | Wide pair (x ±14) | Shots/volley |
|---|---|---|---|---|---|
| T1 Pulse | 2×5 | — | — | — | 2 |
| T2 Twin | 2×6 | 2×4 @ ±5° | — | — | 4 |
| T3 Fan | 2×7 | 2×4 @ ±5° | 2×3 @ ±14° | — | 6 |
| T4 Storm | 2×8 | 2×5 @ ±5° | 2×4 @ ±14° | 2×3 @ ±26° | 8 |

- **In focus**, every pair fires at 0° from x offsets ±4, ±6, ±8 and ±10, and every shot does
  ×1.25 damage.
- Every tier raises both single-target damage (the centre pair hits harder) and coverage (wider
  fans clear swarms).

### 3.2 Wing Guns (side) — 10 shots/s per gun (every 12 ticks), 800 px/s, 3 damage

| Level | Normal | Focus |
|---|---|---|
| Lv1 | 1 shot per side at ±70° (mostly sideways, rising 36 px per 100 px across), fired from (±14, +2) | Forward at 0° from (±18, −4), ×1.25 |
| Lv2 | 2 shots per side at ±55° and ±80° | 2 forward shots per side, ×1.25 |

Purpose: kill Skiffs, side-entry Lancers and Crucible's Sappers at **your own altitude**, where
the cannon cannot reach. Sectors 2 and 3 contain 44 and 50 Skiffs.

### 3.3 Tail Gun (rear) — 10 volleys/s (every 12 ticks), 800 px/s

| Level | Shots | Damage |
|---|---|---|
| Lv1 | 2 shots at 180° ± 8° | 4 |
| Lv2 | 3 shots at 180°, 180° ± 16° | 5 |

It fires in both modes, with no focus bonus. Purpose: kill Risers before they fire, and handle
Sappers and Megalith's Rear Guard. Sectors 2 and 3 contain 25 and 29 Risers.

### 3.4 Drones — each fires 1 shot every 15 ticks (8/s), 900 px/s, 4 damage

In normal mode drones fire at 0° from their slot; in focus mode they fire from their focus slot
with ×1.25 damage.

### 3.5 DPS table (single target; "large" means a target of radius ≥ 40 at 300 px, i.e. a boss core)

| Loadout | Normal, small far target | Normal, large target | Focus | Side DPS per side | Rear DPS |
|---|---|---|---|---|---|
| T1 (start) | 120 | 120 | 150 | 0 | 0 |
| T2 | 144 | 240 | 300 | 0 | 0 |
| T3 | 168 | 264 | 420 | 0 | 0 |
| T4 | 192 | 312 | 600 | 0 | 0 |
| + Wing Lv1 / Lv2 | +0 | +0 | +75 / +150 | 30 / 60 | 0 |
| + Tail Lv1 / Lv2 | 0 | 0 | 0 | 0 | 80 / 150 |
| + per Drone | +0 (offset misses) | +32 | +40 | 0 | 0 |
| Average at S2 (T2 + 1 Drone) | 144 | 272 | 340 | 0 | 0 |
| Average at S3 (T3 + Wing1 + Drone) | 168 | 296 | 535 | 30 | 0 |
| Maxed (T4, Wing2, Tail2, 2 Drones) | 192 | 376 | 830 | 60 | 150 |

Shot budget: at most ~170 player shots alive with a maxed loadout. The renderer must size for
256.

---

## 4. Megablast (the signature)

| Parameter | Value |
|---|---|
| Meter | 1,000 charge per stock |
| Starting state | 1 stock, partial 0. It is taught in sector 1 |
| Capacity | 1 stock base; Capacitor Lv1 → 2; Lv2 → 3 |
| Charge: graze | +15 per bullet (once per bullet) |
| Charge: kills | Mote 8, Skiff 12, Lancer 20, Riser 20, Loom 30, Bastion 30, Bulwark 150, Sapper 20 |
| Charge: bosses | +0.1 per point of damage to a boss or mid-boss; +200 per part destroyed; +300 per phase broken |
| Charge never comes from | Megablast kills, Megablast cancels, or kills made while the shockwave is active |
| Overflow | Charge earned while stocks are full becomes score at 5 points per unit, not multiplied |
| Input | Megablast press with stocks ≥ 1, ship alive and no shockwave active |
| Hitstop | 8 ticks at detonation, with a white flash |
| Shockwave | Starts at the ship's position. Radius grows 0 → 1,000 px at 1,250 px/s, taking 0.8 s (96 ticks), so it reaches every corner from any position |
| Bullet cancel | Every enemy bullet the wavefront touches (distance ≤ radius + bullet radius) becomes **one credit shard worth 2 credits**, plus 50 × chain multiplier score |
| Beams | Active and telegraphing beams end immediately (no shard) |
| Damage to regular enemies | 80, once per enemy, when the wavefront passes it. This kills everything except Bulwarks |
| Damage to bosses and mid-bosses | 7% of the current phase's max HP to the core, and 35% of max HP to each part, once each. It can end a phase |
| Enemy fire | Every enemy and boss fire timer and telegraph is frozen while the shockwave is active |
| Invulnerability | From the press until the shockwave ends + 0.3 s: 140 ticks in total. No grazing during this time |
| Shards | Drift at 20% of the bullet's velocity for 0.3 s, then home on the ship at 700 px/s. **Always collected**: the payoff is guaranteed |

**The decision it creates.**
- It is a panic button that saves a hull segment: use it now.
- Or it is a cash-out whose value grows with the number of bullets on screen: a boss's densest
  pattern pays 60–150 shards (120–300 credits), against 20–40 for a wave.
- Holding it carries risk. A hull hit drains half the partial charge, and death caps stocks at 1.
- The average player fills a stock every ~40 s in sector 1 and every ~30 s in sectors 2 and 3,
  which matches the director's "every 20–40 s".

---

## 5. Graze & kill chain

### Graze

| Rule | Value |
|---|---|
| Condition | `dist(core, bullet) < 20 + r_bullet` without a hit |
| Once per bullet | Each bullet has `grazed: bool`; it can graze at most once |
| Beams | One graze per 0.2 s while the core is within 20 px of the beam's edge |
| Disabled during | Any invulnerability (hull hit, respawn, Megablast) and the sector intro |
| Rewards | +15 Megablast charge; 20 × multiplier score; the chain timer **refreshes to full** |
| Feedback | `Graze{x,y}` event: a spark and a tick sound |

Purpose (pillars 1 and 2): resources for precision. Grazing keeps the chain alive between kills,
so greed and aggression feed each other.

### Kill chain

| Rule | Value |
|---|---|
| Count | +1 per kill (Megablast kills included); +5 per boss part destroyed; +10 per boss phase broken or mid-boss killed |
| Window | 2.5 s (300 ticks), refreshed to full by a kill, a graze or damage to a boss |
| Multiplier | Chain 0–9 ×1; 10–24 ×2; 25–49 ×3; 50–99 ×4; 100+ ×5 (cap) |
| Milestones (`ChainMilestone`) | 10, 25, 50, 100, then every +100 |
| Breaks on | Timer expiry, hull hit, death. Emits `ChainBroken{count}` |
| Paused during | Hitstop, Paused, BossWarning/entrance (the timer freezes) |
| Resets | At every SectorIntro. The best chain per sector is recorded for the tally |
| Multiplier applies to | Kill score, part score, graze score, cancel score |
| Does not apply to | Credits (never), boss defeat score, tally bonuses, extends |

Purpose (pillar 2): rewards flow and aggression. The "money run" Mote waves are placed to bridge
the gaps between waves.

---

## 6. Economy

**Credits are separate from score.** Credits are never multiplied, and score is never spent.

### 6.1 Sources

| Source | Credits | Notes |
|---|---|---|
| Regular kill | Per-kind value (§7) | 100% drop; no random roll |
| Megablast cancel | 2 per bullet | Shards home automatically |
| Automatic cancel (phase break, mid-boss or boss defeat) | 1 per bullet | Shards home automatically |
| Hull-hit or death cancel | 0 | |
| Boss parts | Warden 40, Crucible 60, Megalith 80 per part; Sapper 10 | Chips |
| Mid-boss bounty | Sentinel 150 (S2), 200 (S3) | Falling chips, **not** vacuumed: collecting them is risky |
| Boss bounty | Warden 300, Crucible 450, Megalith 600 | Dropped during the explosion chain and vacuumed |
| Selling | 50% of the price paid | §6.4 |
| Leftover at Victory | ×20 score | **PROPOSAL** (§16): gives sector 3 income a purpose |

### 6.2 Chips (credit pickups)

- A kill worth V credits drops `V div 5` gold chips worth 5 (radius 7) and `V mod 5` chips
  worth 1 (radius 5).
- The burst is deterministic. Chip i of n launches at angle ±(i − (n−1)/2)·20° from straight up,
  at 140 px/s.
- Chips then fall under 300 px/s² of gravity to a terminal 90 px/s, and are lost when y > 820.
- **Magnet:** a chip whose distance to the core is below the magnet radius homes in at 240 px/s,
  accelerating at 1,200 px/s² up to 600 px/s.
  - Radius: 40 px base; Lv1 80; Lv2 130; Lv3 200.
- **Collection line ("credits magnetise when you commit") — PROPOSAL:** while the core is
  above y = 260, every chip on screen homes in at 600 px/s.
  - The render draws a faint gold dashed line at y = 260 whenever chips exist.
  - You get paid for flying into the danger zone near the enemies.
- **Vacuum:** on boss defeat, every chip, shard and Power Core on screen homes in at 900 px/s.
  The defeat sequence lasts at least 1.0 s longer than the slowest flight, so nothing is lost
  (fixes the v1 lost 500-credit drop).

### 6.3 Expected income (QA verifies with the autopilot; ±15%)

Assumptions, novice / average / expert:
- Kill rate: 65% / 85% / 97%.
- Chip collection: 50% / 70% / 95%.
- Megablasts per sector × bullets cancelled per blast: 2×20 / 4–5×30–40 / 6–7×45–60.

| Source | S1 novice | S1 average | S1 expert | S2 novice | S2 average | S2 expert |
|---|---|---|---|---|---|---|
| Kill chips (max 808 / 1,379) | 263 | 481 | 745 | 448 | 820 | 1,271 |
| Mid-boss | — | — | — | 95 | 190 | 190 |
| Boss parts + bounty | 340 | 380 | 380 | 550 | 610 | 610 |
| Megablast shards | 80 | 240 | 540 | 120 | 400 | 840 |
| Automatic cancels | 70 | 90 | 90 | 150 | 230 | 230 |
| **Total earned** | **~790** | **~1,190** | **~1,755** | **~1,360** | **~2,250** | **~3,140** |

### 6.4 Shop items

**Sell rules:**
- Hold Back for 0.5 s on an owned item to sell one level, for 50% (rounded down) of the price
  paid for that level.
- Repair and Extra Ship can't be sold.
- The cannon can't go below T1.
- Selling a Capacitor level clamps the number of stocks.

| Item | Levels: price | Effect | Purpose: the encounters that test it |
|---|---|---|---|
| Main Cannon | T2 500 · T3 900 · T4 1,400 | §3.1 | Boss and Sentinel kill speed (focus DPS), Bulwark kills, swarm coverage. Every boss |
| Wing Guns | Lv1 450 · Lv2 650 | §3.2 | Skiff trains and side Lancers at your altitude; Sapper descent; extra focus DPS. S2 and S3 |
| Tail Gun | Lv1 300 · Lv2 450 | §3.3 | Risers before they fire; Sappers at the bottom; Megalith Rear Guard |
| Drone | #1 400 · #2 550 | §2.4 | Positionable shield and DPS; lost on death, so it is the greedy item |
| Magnet | Lv1 200 · Lv2 300 · Lv3 400 | Radius 80 / 130 / 200 | Income: roughly +15–25% chip collection without visiting the collection line |
| Megablast Capacitor | Lv1 500 (2 stocks) · Lv2 800 (3 stocks) | Capacity | The greed build: bank charge for boss peaks and cash out bigger |
| Hull Repair | 120 per segment (repeatable) | +1 hull, up to 3 | Survival: hull carries over between sectors |
| Extra Ship | 900, then 1,300; one per visit; 5 lives max | +1 life | Safety that competes directly with power |

There are 8 items plus LAUNCH. Buying everything costs ~7,800 credits. An average player earns
~3,400 over the two shops, so the shop is a build rather than a checklist.

### 6.5 Income versus price

| Shop | Novice (~790 / ~1,360 + leftover) | Average (~1,190 / ~2,250 + leftover) | Expert (~1,755 / ~3,140 + leftover) |
|---|---|---|---|
| Shop 1 (after S1) | One major item: T2 (500) + Magnet (200), **or** Drone + Tail | T2 + Drone + Magnet (1,100), **or** Wing + Tail + Magnet + Repair (1,070), **or** T2 + Capacitor (1,000) | T2 + Wing + Drone + Tail (1,650) |
| Shop 2 (after S2) | T2→T3 (900) + Repair ×2, **or** Wing + Drone + Repair | T3 + Wing + Tail + Repair ×2 (~1,900), or T3 + Extra Ship (1,800) | T3 + T4 (2,300) + Capacitor (500) + Magnet (200) |

---

## 7. Enemy roster

Seven regular types, plus the Sapper (a boss minion), the Sentinel and three bosses. Names are
original.

### 7.1 Stats (sector 1; regular HP × sector multiplier: S1 ×1.0, S2 ×1.5, S3 ×2.0, Mote excepted)

| Kind | Job / skill tested | Hit radius | Visual size | HP | Score | Credits | Charge |
|---|---|---|---|---|---|---|---|
| **Mote** | Fodder: chain, coverage, money. Never fires | 10 | 22 px diamond | 8 | 100 | 3 | 8 |
| **Skiff** | Side entry at your altitude (wing guns) | 11 | 26×18 dart | 20 | 300 | 6 | 12 |
| **Lancer** | Read a telegraph and sidestep a dive | 12 | 24×30 arrowhead | 24 | 400 | 8 | 20 |
| **Riser** | Rear entry and awareness (tail gun) | 12 | 26 px chevron | 30 | 400 | 10 | 20 |
| **Loom** | Fan reading, focus threading | 15 | 34 px flower | 50 | 500 | 12 | 30 |
| **Bastion** | Aimed fire forces you to keep moving (ground) | 16 | 40 px base + barrel | 70 | 600 | 15 | 30 |
| **Bulwark** | DPS check and Megablast bait (rings) | 30 | 72×64 hull | 360 | 4,000 | 60 | 150 |
| Sapper (Crucible minion) | Rear and side threat inside a boss fight | 12 | 24 px | 80 | 1,000 | 10 | 20 |

### 7.2 Behaviour (sector 1 defaults; per-sector overrides in §9.3)

| Kind | Movement | Attack | Telegraph | Entries |
|---|---|---|---|---|
| Mote | Path from the wave (Fall / Sine / Sweep / Hook) at 80–150 px/s | — | — | Top |
| Skiff | `Cross`: 170 px/s horizontally, ±20 px vertical sine (ω 2), exits at the far edge | 1 aimed Needle at 240 px/s on reaching ⅓ of the way across | 0.3 s nose flash plus an aim tick | Left, Right |
| Lancer | `Perch`: moves in at 220 px/s to its perch point, waits 0.3 s, **telegraphs**, then dives in a straight line at 420 px/s until off screen. No homing | Body (contact) | 0.5 s: body flash plus an aim line **locked at telegraph start** to the core's position then; the dive follows that line | Top, Left, Right |
| Riser | `Rise`: 150 px/s straight up, exits at the top | Aimed pair at ±5°, Pellet 200 px/s, fired once it is fully on screen | 1.2 s edge chevrons at its x before it enters, then a 0.4 s flash before the shot | Bottom |
| Loom | `Hold`: descends at 180 px/s to its hold y, weaves ±A px (ω 1.2) for T s, then exits upward at 140 px/s | 5-way fan straight down (not aimed), 15° steps, Orb 150 px/s, every 1.8 s | 0.35 s: petals open and show the 5 fan lines | Top |
| Bastion | `Ground`: rides the scroll (vy = current scroll speed) | 3-bullet aimed burst, 0.1 s apart, Pellet 200 px/s, every 1.6 s. The aim is re-read for each burst | 0.4 s: the barrel tracks the core, then glows; `aim` is exposed throughout | Top (ground) |
| Bulwark | `Hold` at 60 px/s | 18-Orb ring at 130 px/s every 2.4 s, each ring rotated +10°; a 3-way aimed Pellet (±12°, 210 px/s) halfway between rings | Ring: 0.6 s core swell with 18 dots. Aimed: 0.3 s | Top |
| Sapper | Flies down a screen edge (x 30 or 570) at 260 px/s to y 760, crawls inward at 40 px/s, self-destructs after 8 s with no reward | 3-way aimed (±10°) Pellet, 190 px/s, every 1.5 s | 0.4 s | Spawned by Crucible |

### 7.3 Universal enemy rules (these fix the v1 issues)

1. **No enemy fires, or starts a telegraph, until it is fully on screen**
   (`x−r ≥ 0, x+r ≤ 600, y−r ≥ 0, y+r ≤ 800`) and has been on screen for at least 0.25 s.
   Its first shot comes at least a full telegraph after that.
2. Enemies spawn just outside the edge they enter from, at r + 4 px, instead of v1's −60 for
   every enemy.
3. Every enemy that enters from the left, right or bottom is preceded by a **1.2 s edge warning**
   at its entry offset.
4. **Culling:**
   - An enemy is removed once it has entered the screen and is then more than 48 px outside it.
   - An enemy that has not entered within 12 s of spawning is also removed.
   - Removed enemies give no score or credits.
5. Every movement path enters the visible field. No path orbits off screen (the v1 Weaver bug).
6. Each kind has its own hitbox radius, used for shots, contact and Megablast. The global
   `RADIUS` constant goes away.
7. `hit_flash` is set to 4 ticks on every damage tick.
8. Each kind keeps its state in its own enum, replacing the reused `phase` and `entry_target`
   fields.

---

## 8. Bullets

| Kind | Hit radius | Visual | Speed range | Colour class | Use |
|---|---|---|---|---|---|
| Pellet | 3 | 9 px dot | 160–260 px/s | Lethal magenta, white core | Aimed bursts, fans, spirals |
| Needle | 2.5 | 4×14 streak along its velocity | 240–320 px/s | Lethal magenta streak | Fast aimed streams |
| Orb | 5 | 15 px soft disc | 110–170 px/s | Lethal magenta, large | Rings, walls, curtains (graze food) |
| Heavy | 9 | 26 px ring with a white core | 90–130 px/s | Lethal magenta-red | Bursting shells (Crucible) |
| Beam | width 30–36 (capsule) | Telegraph line, then a solid beam | — | Lethal magenta, white centre | Boss only; ≥ 0.8 s telegraph; cannot be cancelled except by the Megablast ending it |

**Budgets (enemy bullets on screen, p95 / hard maximum):**

| Context | S1 | S2 | S3 |
|---|---|---|---|
| Waves (normal / peak) | 50 / 70 | 80 / 110 | 110 / 150 |
| Mid-boss and boss | 100 | 150 | 220 |

There is an engine cap of 300 enemy bullets. At the cap, emitters skip new bullets, and the skip
is logged in telemetry as a design bug.

**Fairness rules (enforced in code and asserted in tests):**
1. **Visible emitters only:** see §7.3 rule 1. Boss bullets come from a visible part.
2. **Spawn distance:** no enemy bullet may spawn within 96 px of the core; that individual bullet
   is skipped.
3. **No lead, ever.** An aimed shot points at the core's position on its firing tick. The only
   exceptions are Lancer dives and beams, which lock at telegraph start and show the lock.
   Constant movement always beats aimed fire.
4. **Odd and even fans:** odd fans put the centre bullet on you; even fans straddle you. Each
   pattern below says which.
5. **Gaps:**
   - Walls and curtains leave ≥ 40 px clear between bullet edges in S1–S2 and ≥ 32 px in S3.
   - Labelled "focus gaps" (bosses only, always telegraphed) leave ≥ 24 px.
   - Rings must leave ≥ 40 px at 250 px from their emitter. Fans wider than 24° in total must
     leave ≥ 28 px there. Narrower aimed spreads (≤ 24° in total) are dodged around, not
     through, so they are exempt.
6. **Telegraph minimums:**
   - Aimed single shot: 0.3 s.
   - Burst or fan: 0.35 s.
   - Ring: 0.5 s.
   - Dive: 0.5 s.
   - Beam: 0.8 s.
   - Start of a boss pattern: 0.5 s.
7. Speeds stay within 90–340 px/s. Collision needs no sub-stepping: the fastest bullet moves
   2.8 px per tick against at least 5.5 px of combined radius, and player shots move 7.5 px per
   tick against at least 14 px.
8. **Culling:** a bullet is removed once it is more than 24 px + r outside the field, or after
   12 s.

---

## 9. Encounters & levels

### 9.1 Wave data model (`src/levels.rs`)

```rust
pub enum Edge { Top, Bottom, Left, Right }
pub enum Pace { Teach, Pressure, Rest, Peak, MidBoss, Boss }        // telemetry + music hints
pub enum Formation { Single, At(&'static [f32]), Line { spacing: f32 }, Column { spacing: f32 },
                     V { spacing: f32 }, Train { interval: f32 } }    // Train: same point, released every `interval` s
pub enum Path { Fall { v: f32 }, Sine { v: f32, amp: f32, w: f32 }, Sweep { to: Side, v: f32 },
                Hook { turn_y: f32 }, Hold { y: f32, time: f32, amp: f32 }, Perch { at: f32 },
                Cross { v: f32, amp: f32 }, Rise { v: f32 }, Ground }
pub struct Overrides { hp_mul, speed_mul, fire_interval, bullet_speed, burst, fan_count,
                       fan_step_deg, ring_count, shots: Option<..> }   // all Option, None = sector default
pub struct Group { kind: EnemyKind, count: u32, edge: Edge, offset: f32 /* x for Top/Bottom, y for Left/Right */,
                   formation: Formation, path: Path, delay: f32, mirror: bool, ov: Overrides }
pub struct Wave { trigger: f32 /* scroll px */, pace: Pace, groups: &'static [Group] }
pub struct Sector { name: &'static str, scroll: &'static [(f32, f32)] /* (from_px, px/s) */,
                    defaults: SectorDefaults, waves: &'static [Wave],
                    midboss: Option<(f32, BossKind)>, boss: (f32, BossKind) }
```

**Scheduler rules:**
- A group spawns at trigger + delay; for a left, right or bottom edge, the 1.2 s edge warning
  comes first.
- `mirror` (⇋ in the tables) adds a copy at 600 − offset (top and bottom edges), or on the
  opposite side (left and right edges), with Sweep and Cross directions flipped.
- **Mid-boss trigger:** `scroll_y` stops advancing (a hold) until the Sentinel dies or escapes,
  so the triggers after it keep their meaning.
  - Ground enemies stop moving too.
  - Render may keep its far parallax layers drifting for appearance.
- **Boss trigger:** the boss gate waits until no regular enemies are alive, for at most 5 s. Any
  that are left flee upward at 240 px/s, worth nothing. Then BossWarning starts.
- **`scroll_y` resets to 0 at every SectorIntro.** Enemies, bullets, beams, shots, pickups,
  edge warnings and the chain are all cleared, and the scheduler is rebuilt (fixes the v1
  level-2 spawn-all bug).
- `levels::sector(n)` returns `Option<Sector>` and never panics.

**Notation for the tables:**
- `Kind×N Edge@offset Formation Path {overrides} +delay`, where T, B, L, R are the edges.
- `t` is the time in seconds from the start of scrolling. It excludes the mid-boss hold, which
  averages about 15 s.

### 9.2 Paths

| Path | Definition |
|---|---|
| Fall(v) | Straight down at v |
| Sine(v,A,ω) | Down at v; x = x0 + A·sin(ωt). Defaults: v 80, A 40, ω 2 |
| Sweep→R/L(v) | Enters heading down, follows a quarter circle of radius 220 starting at y 160, and exits the named side. Default v 150 |
| Hook(y) | Down at 140 to y, U-turns over 1 s, exits at the top at 160. This is the "money run" |
| Hold(y,T,A) | Down at 180 to y, weaves ±A (ω 1.2) for T s, then exits upward at 140 |
| Perch(p) | Lancer: from the top, perches at y = p; from the side, perches at x = p (y stays at the offset) |
| Cross(v,A) | Horizontal at v toward the opposite edge, with a ±A vertical sine |
| Rise(v) | Up at v, exits at the top |
| Ground | vy = current scroll speed |

### 9.3 Sector defaults (per-wave overrides take priority)

| Kind | S1 Halo Drift | S2 Foundry Ward | S3 The Core |
|---|---|---|---|
| HP multiplier (not Mote) | ×1.0 | ×1.5 | ×2.0 |
| Lancer | Dive 420 | Dive 460 | Dive 500, plus a 3-way Pellet (±15°, 210 px/s) when the dive starts |
| Bastion | Burst 3, every 1.6 s, 200 px/s | Burst 4, every 1.4 s, 220 px/s | Burst 3, each shot a 3-way ±10°, every 1.3 s, 230 px/s |
| Loom | 5-way, 15° steps, 150 px/s, every 1.8 s | 7-way, 12°, 160 px/s, every 1.6 s | 9-way, 10°, 170 px/s, every 1.4 s; alternate volleys offset 5° |
| Skiff | 1 shot | 2 shots (at ⅓ and ⅔ of the way) | 3 shots (¼, ½, ¾) |
| Riser | Pair ±5° | 3-way ±8° | 3-way ±8°, second volley 0.8 s later |
| Bulwark | Ring of 18 | Ring of 22 | Ring of 26; aimed 5-way, 10° steps |
| Scroll | 50 px/s | 60; **rush** 90 from 6,000 to 8,400 | 70; **rush** 100 from 6,300 to 9,300 |
| Bullet budget, p95 | 50 | 80 | 110 |

### 9.4 Sector 1 — Halo Drift (teal; 50 px/s; boss at 7,500 px = 150 s). Arc: teach → first peak → Warden

| px | t | Pace | Contents | Note |
|---|---|---|---|---|
| 300 | 6 | Teach | Mote×5 T@300 Line(56) Fall(90) | First contact: shoot |
| 650 | 13 | Teach | Mote×6 T@120 Train(0.3) Sweep→R ⇋ | Coverage; a first chain of 10 |
| 1,050 | 21 | Teach | Lancer×2 T@150,450 Perch(130) | Telegraph, then sidestep |
| 1,400 | 28 | Teach | Mote×8 T@300 V(44) Sine; Lancer×1 T@300 Perch(110) +2.0 | Dive in the middle of a swarm |
| 1,800 | 36 | Teach | Bastion×2 Ground @150,450 | Aimed fire: keep moving |
| 2,150 | 43 | Pressure | Mote×6 T@100 Train(0.25) Sweep→R ⇋; Lancer×2 T@200,400 Perch(150) +1.5 | |
| 2,550 | 51 | Teach | Loom×2 T@180,420 Hold(170,6,50) | Fan reading; focus hint |
| 2,950 | 59 | Pressure | Bastion×3 Ground @100,300,500; Mote×6 T@300 Line(60) Sine | |
| 3,350 | 67 | Pressure | Loom×1 T@300 Hold(150,7,80); Lancer×3 T@100,300,500 Perch(120) +2.5, 0.5 s apart | |
| 3,700 | 74 | Rest | Mote×6 T@150 Column(36) Hook(380) ⇋ | Money run; collection-line hint |
| 4,050 | 81 | Teach | Skiff×5 L@520 Train(0.4) Cross(170,20) | At your altitude: drop below them or take a hit. Previews Wing Guns |
| 4,400 | 88 | Teach | Skiff×5 R@460 Train(0.4) Cross; Mote×6 T@300 Line(56) Fall | |
| 4,800 | 96 | Pressure | Loom×2 T@150,450 Hold(160,6,50); Bastion×2 Ground @300 Column(160) | |
| 5,200 | 104 | Teach | Riser×3 B@90 Train(0.6) Rise(150); Riser×3 B@510 Train(0.6) +2.0 | Rear entries with edge chevrons. Previews Tail Gun |
| 5,550 | 111 | Pressure | Bastion×2 Ground @120,480; Skiff×4 L@560 Train(0.4); Lancer×2 T@250,350 Perch +3 | |
| 5,950 | 119 | Rest | Mote×10 T@300 V(40) Sine | Chain and charge top-up |
| 6,300 | 126 | Peak | Bulwark×1 T@300 Hold(150,12,60); Mote×4 T@100 Train Sweep→R ⇋ +1 | First ring storm. Megablast hint if stocks ≥ 1 and ≥ 30 bullets |
| 6,750 | 135 | Peak | Loom×2 T@150,450 Hold(180,6,40); Bastion×2 Ground @80,520; Riser×2 B@200,400 +1.5 | Front, fans and rear at once |
| 7,150 | 143 | Rest | Mote×6 T@300 Line(60) Fall | Breath before the boss |
| 7,500 | 150 | Boss | **WARDEN** | |

Sector 1 totals: 136 enemies (Mote 85, Skiff 14, Lancer 10, Riser 8, Loom 7, Bastion 11,
Bulwark 1); 808 credits; 34,000 base kill score; 1,898 kill charge.

### 9.5 Sector 2 — Foundry Ward (ember; 60 px/s, rush at 90; Sentinel at 3,900; boss at 9,300). Arc: tests your shop build

| px | t | Pace | Contents | Note |
|---|---|---|---|---|
| 360 | 6 | Teach | Mote×8 T@300 V(44) Sine; Skiff×4 L@480 Train(0.4) +1.5 | Wing gun check |
| 780 | 13 | Pressure | Bastion×3 Ground @150,300,450; Mote×6 T@100 Sweep→R ⇋ | |
| 1,200 | 20 | Pressure | Skiff×5 R@420 Train(0.35); Skiff×5 L@560 Train(0.35) +1.2 | Crossing trains |
| 1,620 | 27 | Pressure | Loom×2 T@200,400 Hold(160,6,60); Lancer×2 T@100,500 Perch(140) +2 | |
| 2,040 | 34 | Teach | Riser×4 B@120 Train(0.5); Riser×4 B@480 Train(0.5) +1.5; Mote×6 T@300 Line(56) | Tail gun check |
| 2,460 | 41 | Peak | Bulwark×1 T@300 Hold(140,10,80); Skiff×4 L@500 Train ⇋ +2 | |
| 2,940 | 49 | Rest | Mote×7 T@150 Column(34) Hook(420) ⇋ | Money run |
| 3,360 | 56 | Pressure | Bastion×4 Ground @80,220,380,520; Lancer×3 T@300 Train(0.6) Perch(120) +2 | |
| 3,720 | 62 | Rest | Mote×6 T@300 Line(60) Fall | |
| 3,900 | 65 | Mid-boss | **SENTINEL** (hold for up to 25 s) | |
| 4,140 | 69 | Rest | Mote×10 T@300 V(40) Sine | Reward and chain restart |
| 4,500 | 75 | Pressure | Loom×3 T@120,300,480 Hold(170,6,40); Riser×3 B@300 Train(0.5) +2.5 | |
| 4,920 | 82 | Pressure | Skiff×6 L@380 Train(0.3) ⇋; Bastion×2 Ground @150,450 | |
| 5,400 | 90 | Teach | Lancer×2 L@180 Perch(70); Lancer×2 R@180 Perch(530) +0.8; Mote×8 T@300 V(40) | Side dives |
| 5,820 | 97 | Rest | Mote×8 T@300 Line(50) Fall | |
| 6,150 | 102 | Pressure | Bastion×4 Ground @100,250,350,500; Lancer×2 T@150,450 Perch +1 | Rush: Bastions pass in 9 s |
| 6,600 | 107 | Pressure | Riser×5 B@100 Train(0.4); Riser×5 B@500 Train(0.4) +1.0 | |
| 7,050 | 112 | Pressure | Skiff×5 R@520 Train(0.35) ⇋; Mote×8 T@300 V(40) | |
| 7,500 | 117 | Peak | Bulwark×2 T@170,430 Hold(150,10,40); Bastion×2 Ground @60,540 | Megablast cash-out moment |
| 8,100 | 123 | Peak | Loom×3 T@150,300,450 Hold(180,6,40); Riser×2 B@200,400 Train(0.6) +2 (2 each) | |
| 8,640 | 131 | Rest | Mote×6 T@150 Column(34) Hook(400) ⇋ | Money run |
| 9,300 | 142 | Boss | **CRUCIBLE** | |

Sector 2 totals: 198 enemies (Mote 92, Skiff 44, Lancer 11, Riser 25, Loom 8, Bastion 15,
Bulwark 3); 1,379 credits; 61,800 base score.

### 9.6 Sector 3 — The Core (violet; 70 px/s, rush at 100; Sentinel Mk II at 4,200; boss at 11,200). Arc: everything at once → Megalith

| px | t | Pace | Contents | Note |
|---|---|---|---|---|
| 420 | 6 | Pressure | Mote×10 T@300 V(40) Sine; Lancer×2 T@150,450 Perch +1.5 | No more teaching |
| 910 | 13 | Pressure | Bastion×4 Ground @100,250,350,500; Skiff×5 L@500 Train(0.35) ⇋ +2 | |
| 1,400 | 20 | Pressure | Loom×3 T@120,300,480 Hold(160,6,50); Riser×3 B@300 Train(0.5) +2 | |
| 1,890 | 27 | Pressure | Lancer×3 L@160 Train(0.5) Perch; Lancer×3 R@160 Train(0.5) Perch +0.25 | Dive crossfire |
| 2,380 | 34 | Rest | Mote×7 T@150 Column(34) Hook(420) ⇋ | |
| 2,800 | 40 | Peak | Bulwark×1 T@300 Hold(140,10,60); Skiff×6 R@450 Train(0.3) ⇋ +1; Riser×2 B@100,500 +3 | |
| 3,360 | 48 | Pressure | Bastion×4 Ground @80,200,400,520; Loom×2 T@200,400 Hold(170,6,40) +2 | |
| 3,850 | 55 | Rest | Mote×8 T@300 Line(50) Fall | |
| 4,200 | 60 | Mid-boss | **SENTINEL Mk II** (hold for up to 25 s) | |
| 4,480 | 64 | Rest | Mote×12 T@300 V(36) Sine | |
| 4,900 | 70 | Pressure | Riser×6 B@150 Train(0.35) ⇋; Lancer×2 T@300 Train(0.8) Perch +2 | |
| 5,390 | 77 | Pressure | Loom×4 T@100,233,367,500 Hold(170,6,30); Bastion×2 Ground @50,550 | Fan lattice: focus |
| 5,880 | 84 | Pressure | Skiff×8 L@400 Train(0.3) ⇋; Mote×8 T@300 V(40) | |
| 6,500 | 92 | Peak | Bulwark×2 T@150,450 Hold(140,9,30); Riser×4 B@300 Train(0.4) +3 | Rush |
| 7,100 | 98 | Pressure | Bastion×6 Ground Line(100)@300; Lancer×3 T@300 Train(0.5) Perch +1.5 | |
| 7,700 | 104 | Pressure | Skiff×6 L@560 Train(0.3); Skiff×6 R@300 Train(0.3) +1; Riser×2 B@100,500 +2.5 | |
| 8,300 | 110 | Rest | Mote×7 T@150 Column(34) Hook(420) ⇋ | |
| 8,800 | 115 | Peak | Bulwark×1 T@300 Hold(130,8,40); Loom×2 T@120,480 Hold(200,6,30) +1; Lancer×1 L@200 Perch(70) + Lancer×1 R@200 Perch(530) +3 | |
| 9,700 | 126 | Pressure | Bastion×4 Ground @80,230,370,520; Riser×3 B@150 Train(0.4) ⇋ +2 | |
| 10,250 | 134 | Peak | Bulwark×2 T@170,430 Hold(150,9,30); Loom×2 T@300 Column(80) Hold(220,6,60) +2; Mote×5 T@100 Sweep→R ⇋ | Final peak |
| 10,850 | 142 | Rest | Mote×8 T@300 Line(50) Fall | |
| 11,200 | 147 | Boss | **MEGALITH** | |

Sector 3 totals: 217 enemies (Mote 84, Skiff 50, Lancer 15, Riser 29, Loom 13, Bastion 20,
Bulwark 6); 1,778 credits; 83,500 base score.

---

## 10. Bosses

**Shared boss rules:**
- **Gate:** see §9.1.
- **BossWarning:** 3.0 s for a boss, 1.5 s for a Sentinel. The "WARNING" banner shows, the music
  cue plays, and the chain timer freezes.
- **Entrance:** the boss is invulnerable and silent.
- **Phases:** each phase has its own HP bar. Parts have their own pools and drop their bonus
  (5,000 × multiplier, credits, +5 chain, +200 charge) when destroyed. A part's pattern stops
  when the part dies.
- **Phase transition:**
  - Hitstop of 10 ticks.
  - Every bullet is cancelled (1-credit shards).
  - The boss is invulnerable for 2.0 s.
  - `BossPhaseChanged` is emitted for the music cue.
  - The new pattern's first telegraph starts at the end of the 2.0 s.
- **Shots:** a shot hits the nearest overlapping collider, and a hit boss collider flashes.
- **Contact:** the core and parts are contact-lethal. Decorative hull is not.
- **Timeout:** at the timeout the boss retreats. There is no bounty and no time bonus, but the
  sector still counts as cleared.
- **Defeat:**
  - Hitstop.
  - Full cancel (1-credit shards).
  - Explosion chain.
  - Vacuum of all pickups (§6.2).
  - 1.0 s hold, then the tally.

| Boss | Visual | Colliders (radius @ offset from centre) | HP | Entrance | Target fight: novice / avg / expert | Timeout |
|---|---|---|---|---|---|---|
| Sentinel (S2) | 130×90 | Core r26 @ (0,0); wings r16 @ (±50, +8) | Core 2,400; wings 300 each | 2.0 s descent to y 170 | 22 / 14 / 8 s | 25 s (escapes) |
| Sentinel Mk II (S3) | 130×90 | as above | Core 3,600; wings 450 each | as above | 24 / 15 / 9 s | 25 s |
| Warden (S1) | 220×120; P2 arms 560×40 (decorative) | Core r30 @ (0,0); pods r20 @ (±80, +12) | P1 2,000 / P2 2,400; pods 300 each; 5,000 total | 3.0 s descent to y 150 | 80 / 55 / 38 s | 150 s |
| Crucible (S2) | 260×180 | Core r34 @ (0,0); ladle arms r24 @ (±110, +40) | P1 4,000 / P2 4,500 / P3 4,000; arms 600 each; 13,700 total | 3.5 s descent to y 170 | 110 / 65 / 42 s | 180 s |
| Megalith (S3, final) | 380×300 | Core r40 @ (0,0); pylons r22 @ (±150, +10); cannons r22 @ (±70, +100) | P1 7,000 / P2 8,000 / P3 7,000; 4 parts × 800; 25,200 total | 4.0 s descent from y −200 to 150 | 140 / 85 / 55 s | 240 s |

### 10.1 Sentinel (mid-boss, S2 and S3) — "the toll gate"

- **Movement:** x = 300 + 110·sin(0.6t). The cycle is 6 s.
- **Crossfire (wings):** the wings alternate firing 3-Pellet aimed bursts (0.08 s apart,
  220 px/s) every 0.5 s for 2 s. Telegraph: 0.3 s wing flash.
- **Bloom (core):** a 16-Orb ring at 130 px/s (Mk II: 24), followed 0.3 s later by a second ring
  rotated half a step. Telegraph: 0.5 s.
- **Wing Sweep:** only while the wings are alive. Each wing sweeps a 7-Pellet arc across 70° in
  0.7 s, at 200 px/s.
- **Kill:** 12-tick hitstop. 20,000 / 30,000 score. The 150 / 200 credit bounty drops as
  falling chips, which are not vacuumed.
- **Escape:** at 25 s it leaves upward at 200 px/s.

Purpose: a mid-sector DPS check that rewards your shop-1 build, and a cancel feast.

### 10.2 Warden (S1) — "the gatekeeper"

- **P1 movement:** x = 300 + 90·sin(0.35t). **P2 movement:** x = 300 + 120·sin(0.5t),
  y = 160 + 16·sin(1.1t).

| Phase | Pattern | Definition | Telegraph |
|---|---|---|---|
| P1 | **Gate Fan** | 7-Pellet **odd** aimed fan, 12° steps, 200 px/s, 3 volleys 0.25 s apart | 0.5 s: iris glow and 7 ghost lines |
| P1 | **Pod Crossfire** (pods) | Left pod, then right pod, twice: each fires a 5-Needle aimed stream, 0.1 s apart, at 260 px/s, aim locked at the start of the stream | 0.4 s pod flash |
| P1 | **Halo Ring** | 2 rings of 20 Orbs at 120 px/s, 0.6 s apart, the second rotated 9°. The gap is 84 px at r 300 | 0.6 s: ring of dots |
| P1 | rest | 0.8 s. The cycle is ≈ 7.5 s and ≈ 80 bullets | |
| P2 | **Shutter Wall** | The arms unfold. 4 rows of 17 Orbs (x = 12 + 36i) at 120 px/s, 0.9 s apart, each with 2 adjacent Orbs missing (a 62 px clear gap). Gap centres run 180 → 380 → 240 → 440, shifting +60 px each cycle | 0.5 s gap bracket shown on the arm |
| P2 | **Twin Spiral** | 2 arms, 1 Pellet per arm every 0.1 s, rotating 140°/s, 170 px/s, for 3.0 s (60 bullets), plus one Gate Fan volley at 1.5 s | 0.6 s |
| P2 | **Pod Sweep** (pods alive) | Each pod fires 2 sweeping arcs of 6 Pellets across 60° | 0.4 s |
| P2 | rest | 1.0 s | |

- **Shutter Wall teaching point:** moving 120–200 px in 0.9 s requires normal speed (focus is
  too slow). This teaches the player to switch modes.
- **Defeat:** 24-tick hitstop; a 2.5 s explosion chain of 6 blasts; 50,000 score.

### 10.3 Crucible (S2) — "the smelter"

- **P1–P2 movement:** x = 300 + 60·sin(0.3t). **P3 movement:** x = 300 + 140·sin(0.45t), y 190.
- At P3, any surviving arms break off harmlessly and give no bonus.

| Phase | Pattern | Definition | Telegraph |
|---|---|---|---|
| P1 | **Slag Pour** (arms) | Each arm drops 1 Orb every 0.12 s for 2.4 s. vx is uniform in [−60, 60] from `rng`; vy starts at 120 and accelerates at +40 px/s² up to 220. ~40 bullets, a graze-rich curtain | 0.6 s arm tilt |
| P1 | **Ladle Toss** (arms) | 2 aimed Heavies per arm at 130 px/s. Each bursts into a ring of 8 Pellets at 180 px/s after 1.0 s, or when it comes within 160 px of the core | 0.5 s |
| P1 | **Furnace Fan** | 8-Pellet **even** fan straddling the core, 10° steps, 210 px/s, 3 volleys 0.3 s apart. The centre gap is ≥ 46 px at 300 px. Lesson: stay still | 0.5 s |
| P2 | **Pincer Pour** | Both arms fire vertical beams (width 36, 3.0 s active) while sliding from ±110 to ±70. The centre lane narrows from 184 to 104 px, and the core sends 3 aimed Needle streams (0.15 s apart, 280 px/s) every 0.8 s down the lane. The outer areas are beam-free but give low DPS (inside lane = greed) | 0.8 s beam lines with inward arrows |
| P2 | **Sapper Drop** | Launches 2 Sappers (§7.2) | 0.6 s hatch glow |
| P2 | **Rivet Stream** | 4 aimed streams of 5 Needles (0.07 s apart, 300 px/s), 0.6 s apart; aim re-locked for each stream | 0.3 s per stream |
| P3 | **Meltdown Rings** | A ring of 20 Orbs every 0.7 s for 3.5 s, alternating ±9° offsets, 130 px/s. The gap is 68 px at 250 px. This is the Megablast moment | 0.5 s |
| P3 | **Furnace Fan + Rivet Stream** | One fan, then 2 streams | as above |
| P3 | **Core Slag** | Slag Pour from the core for 2.0 s | 0.6 s |

- **Defeat:** 30-tick hitstop; 3.0 s explosion chain; 80,000 score.

### 10.4 Megalith (S3, final) — "the heart of the Core"

| Phase | Pattern | Definition | Telegraph |
|---|---|---|---|
| P1 | **Lattice** (pylons) | Every 0.3 s, each pylon drops a row of 4 Pellets at x offsets −60, −20, +20, +60 (170 px/s). Each row is shifted ±20 px from the last (zigzag), for 3.0 s. Gaps are 34 px; following the zigzag needs ~67 px/s of sideways movement (a **focus pattern**) | 0.5 s pylon glow plus the first row ghosted |
| P1 | **Lance** (cannons) | The cannons alternate every 0.5 s for 3 s, each firing an aimed 3-Needle triple (±6°, 300 px/s) | 0.35 s |
| P1 | **Core Fan** | 9-Pellet **odd** aimed fan, 10° steps, 190 px/s, 2 volleys | 0.5 s |
| P2 | **Eclipse** | 2 counter-rotating spirals of 3 arms each (±90°/s), emitting every 0.15 s for 3.6 s, Pellets at 160 px/s; ~144 bullets | 0.6 s |
| P2 | **Meridian Beam** | 3 beams in a row, 1.2 s apart: each is a vertical beam (width 32) at the core's x, locked at telegraph start, active for 0.8 s. Core Fan fires in between | 1.0 s line |
| P2 | **Rear Guard** (every other cycle) | 3 Risers (S3 profile) from B@100,300,500, with the usual 1.2 s chevrons | Edge warning |
| P3 | **Collapse** | The Megalith descends to y 210 and cracks. A 30-Orb ring every 0.8 s at 140 px/s, alternating offsets (42 px gap at 250 px), plus an aimed Needle stream every 1.2 s, for 4 s | 0.5 s |
| P3 | **Core Lattice** | Full-width zigzag rows of 14 Pellets, 40 px apart (34 px gaps), from the core, for 3 s | 0.5 s |
| P3 | **Overload** (once, below 20% P3 HP) | 6 s: a rotating 4-arm spiral plus a ring every 1.0 s, up to 220 bullets. "OVERLOAD" banner | 1.0 s |

- **Defeat:** 36-tick hitstop; 4.0 s explosion chain with white-out; 150,000 score; vacuum;
  then the Victory tally.

---

## 11. Scoring

| Item | Score | Multiplied? |
|---|---|---|
| Kills | Per-kind value (§7.1) | Yes |
| Graze | 20 | Yes |
| Bullet cancelled by a Megablast | 50 | Yes |
| Boss part destroyed | 5,000 | Yes |
| Mid-boss | 20,000 (S2) / 30,000 (S3) | No |
| Boss defeat | Warden 50,000 · Crucible 80,000 · Megalith 150,000 | No |
| Charge overflow | 5 per unit | No |

**Sector tally** (lines appear 0.35 s apart; the tally is not multiplied):

| Line | Bonus |
|---|---|
| Enemies destroyed | kill% × 200 × sector number |
| Max chain | best × 200 |
| Grazes | count × 50 |
| Bullets cancelled (all causes) | count × 20 |
| Boss time | max(0, average-target − t) × 2,000 |
| No-Miss (no life lost) | 30,000 × sector number |
| Untouched (no hull hit) | +50,000 × sector number |
| Sector rank | Letter (below) |

**Rank** (0–100 points):
- Kill ratio: 40 × kill%.
- Hull hits: max(0, 30 − 10 × hits).
- Max chain: 20 × min(1, best / par), with par chain 60 / 100 / 140.
- Boss time: 10 × min(1, target / t).
- Letters: **S** ≥ 90, **A** ≥ 75, **B** ≥ 60, **C** ≥ 40, **D** below 40.
- The run rank is the mean over sectors, counting a sector not reached as 0.

**Final tally (Victory):** sector tallies + lives remaining × 50,000 + leftover credits × 20.

**Extra ships:** at 300,000 and 1,000,000 points. At 5 lives, an extend gives 50,000 instead.

**High score:**
- The sim exposes `pub high_score: u32`, which `main.rs` seeds at startup. The sim raises it live
  and emits `NewHighScore` the first time a run beats it.
- At GameOver and Victory the sim emits `RunEnded { score, new_high }`. `main.rs` then writes a
  small text file (the u32 in decimal) to the platform data directory.
- Attract runs never touch the high score.

---

## 12. Game flow / state machine

```
Title ──idle 20 s──► Attract ──any real key / 45 s / bot game over──► Title
Title ──START──► SectorIntro(1) ─► Playing{Waves ─► [MidBoss] ─► Waves ─► BossWarning ─► BossEntrance ─► Boss ─► BossDefeated}
   ─► SectorClear(tally) ─► Shop (S1,S2) ─LAUNCH─► SectorIntro(n+1) ...   SectorClear(3) ─► Victory ─► Title
Playing/SectorIntro ─Pause─► Paused{RESUME | RESTART RUN | QUIT TO TITLE}
Playing ─lives 0─► GameOver{RETRY | TITLE}
```

| State | Duration / exit | Notes |
|---|---|---|
| Title | Until START; QUIT emits `QuitRequested` | Logo, high score, menu. 20 s idle → Attract |
| Attract | ≤ 45 s | Sector 1 with seed `0xA77AC7`, driven by the autopilot through `main.rs`. Any real key → Title. Emits no score or high-score events |
| SectorIntro | 2.5 s | Reset as in §9.1. Ship flies in from y 860 (0–1.0 s, invulnerable); control at 1.0 s; title card "SECTOR n — NAME"; scrolling starts at 0 s |
| Playing::Waves | Until the boss gate | Mid-boss hold as in §9.1 |
| BossWarning | Gate (≤ 5 s) + 3.0 s | No new waves |
| BossEntrance | 3.0 / 3.5 / 4.0 s | Boss invulnerable |
| Boss | Until defeat or timeout | |
| BossDefeated | Chain 2.5 / 3.0 / 4.0 s + 1.0 s hold | Player invulnerable; vacuum |
| SectorClear | Tally lines + 3.0 s, or Confirm after 1.0 s | |
| Shop | Until LAUNCH | Cursor starts on LAUNCH if nothing is affordable, otherwise on the first affordable item |
| Paused | Until RESUME / Back / Pause | Available in SectorIntro and all Playing sub-states. The sim is frozen |
| GameOver | 2.0 s sequence (sim frozen, fade), then menu | RETRY starts a new run |
| Victory | Tally plus Confirm | → Title |

**Restart without relaunching:** `Game::new_run(seed)` resets all run state and keeps
`high_score`. The seed for Title, Retry and Restart is `base_seed ^ (run_index · 0x9E3779B97F4A7C15)`.
Headless tools pass an explicit seed.

---

## 13. Difficulty curve & balance targets (measured with the autopilot)

**Skill models.** The Tools Engineer implements these; the numbers are guidance.

| Skill | Reaction | Focus use | Graze seeking | Megablast policy | Collection line | Shop policy |
|---|---|---|---|---|---|---|
| Novice | 250 ms | Rarely | No | Panic only (bullet < 40 px) | No | Cannon first, then Repair |
| Average | 150 ms | During boss and Loom fans | Opportunistic | Panic, or ≥ 40 bullets on screen | Sometimes | Balanced |
| Expert | 80 ms | Situational | Yes | Holds for density peaks | Yes | Plays to the encounters |

| Metric | Novice | Average | Expert |
|---|---|---|---|
| Reach S1 boss / clear S1 | 85% / 60% | 98% / 92% | 100% / 100% |
| Clear S2 | 25% | 70% | 98% |
| Full clear (Victory) | 5–10% | 35–45% | 85%+ |
| Hull hits per sector (S1/S2/S3) | 6 / 8 / 10 | 3 / 5 / 6 | ≤1 / ≤2 / ≤3 |
| Warden / Crucible / Megalith fight (s) | 70–90 / 95–120 / 120–160 | 50–60 / 60–75 / 80–95 | 32–42 / 38–48 / 50–65 |
| Sentinel killed before escape | 40% | 85% | 100% |
| Credits earned S1 / S2 | 700–900 / 1,200–1,550 | 1,050–1,350 / 2,000–2,500 | 1,600–2,000 / 2,800–3,500 |
| Megablasts used per sector | 1–2 | 3–5 | 5–8 |
| Grazes per sector (S1/S2/S3) | 50 / 80 / 120 | 150 / 250 / 350 | 400 / 700 / 1,000 |
| Best chain per sector | 20 / 30 / 40 | 60 / 100 / 140 | 150 / 250 / 350 |
| Final score (cleared runs) | — | 0.9–1.2 M | 2.2–3.0 M |

**Global invariants (fail the build if violated):**

| Invariant | Target |
|---|---|
| Bullets on screen, p95 / maximum | S1 50 / 100 · S2 90 / 150 · S3 140 / 220; 300 never reached |
| Sector length, intro to end of tally (average) | S1 ~3:45 · S2 ~4:00 · S3 ~4:30. The run is ~12.5 min plus shops (see §16) |
| AFK bot (holds fire, never moves) | Game over in S1 in ≥ 95% of seeds |
| Telemetry for each of the following | Must be 0 |
| — Bullets fired by an emitter not fully on screen | 0 |
| — Bullets spawned within 96 px of the core | 0 |
| — Enemies alive off screen for more than 12 s | 0 |
| — Credits lost at the boss vacuum | 0 |
| — Enemies spawned in the first 1 s of any sector | 0 |
| Same seed and same input | Bit-identical state hash over a full run |

---

## 14. Simulation → Render/Audio contract

The sim exposes read-only public state. The renderer interpolates positions by keeping `prev_x/prev_y` on
moving entities. All timers are in ticks unless named `_s`.

| Owner | Public fields |
|---|---|
| `Game` | `state: GameState` (with sub-state); `state_ticks` (time in state); `sector: u8`; `sector_name`; `scroll_y`; `scroll_speed`; `bg_scroll_y` (keeps moving during holds, at 15 px/s); `hitstop: u8`; `score`; `high_score`; `credits`; `lives`; `pace: Pace`; `hint: Option<Hint>` (Focus / Megablast / CollectLine / RearWarning); `collect_line_y: Option<f32>` (set while chips exist); `edge_warnings: Vec<EdgeWarning{edge, offset, ticks_left, kind}>`; `menu: Option<MenuView{kind, items, cursor, confirm_prompt}>`; `tally: Option<Tally>`; `seed`; `attract: bool` |
| `Player` | `x, y, prev_x, prev_y`; `alive`; `focus: bool`; `firing: bool`; `hull`, `max_hull`; `invuln: u16`; `invuln_cause` (Hit / Respawn / Megablast / Intro); `respawn_ticks`; `core_radius` (3) |
| `Loadout` | `cannon_tier`, `wing_lv`, `tail_lv`, `magnet_lv`, `capacitor_lv` |
| `drones: Vec<Drone>` | `x, y, integrity, max_integrity, hit_flash` |
| `Megablast` | `meter` (0–1000), `stocks`, `capacity`, `shockwave: Option<{x, y, radius, max_radius, ticks}>` |
| `Chain` | `count`, `multiplier`, `timer`, `window`, `best` |
| `enemies: Vec<Enemy>` | `id`, `kind`, `x, y, prev_x, prev_y`, `radius`, `hp`, `max_hp`, `hit_flash`, `facing` (rad), `on_screen`, `telegraph: Option<Telegraph{kind: AimLine/Glow/Ring/FanGhost/Flash, ticks, duration, aim: (dx,dy), count}>` |
| `enemy_bullets: Vec<Bullet>` | `kind` (Pellet/Needle/Orb/Heavy), `x, y, vx, vy`, `radius`, `grazed`, `age` |
| `beams: Vec<Beam>` | `x0, y0, angle, length, width`, `state` (Telegraph/Active/Fading), `ticks`, `duration` |
| `player_shots: Vec<Shot>` | `weapon` (Cannon/Wing/Tail/Drone), `x, y, vx, vy`, `radius`, `focus` |
| `pickups: Vec<Pickup>` | `kind` (Chip1/Chip5/Shard/PowerCore), `x, y, value`, `homing: bool`, `ticks_left` (for the core's blink) |
| `boss: Option<Boss>` | `kind`, `x, y`, `phase`, `phase_count`, `phase_hp`, `phase_max_hp`, `invulnerable`, `pattern: PatternId`, `pattern_ticks`, `telegraph`, `timeout_ticks_left`, `parts: Vec<Part{id, kind, x, y, radius, hp, max_hp, alive, hit_flash}>`, `entrance_progress` (0–1), `defeat_progress` (0–1) |
| `Tally` | `lines: Vec<(TallyLine, value, bonus)>`, `revealed`, `rank`, `total` |
| `ShopView` | `items: [ItemView{item, level, max_level, price: Option<u32>, affordable, owned, sell_value}]`, `cursor`, `sell_hold` (0–1) |

### 14.1 GameEvent list (replaces `events.rs`; every audible or visible moment has one)

| Event | Payload | When it fires |
|---|---|---|
| `ShotFired` | `weapon, x, y` | Once per volley per weapon (not per projectile) |
| `EnemySpawned` | `id, kind, x, y, edge` | On spawn |
| `EdgeWarning` | `edge, offset, kind` | 1.2 s before a left, right or bottom entry |
| `EnemyTelegraph` | `id, kind, x, y, aim_x, aim_y, duration` | When a telegraph starts |
| `EnemyFired` | `id, kind, x, y, bullets: u16, bullet: BulletKind` | Each volley |
| `EnemyDamaged` | `id, kind, x, y` | Damaged but alive. At most once per 6 ticks per enemy |
| `EnemyDied` | `id, kind, x, y, credit_value, score, by_megablast` | On death |
| `EnemyEscaped` | `id, kind` | Culled without being killed |
| `PlayerHit` | `x, y, hull_left` | Hull segment lost |
| `PlayerDied` | `x, y, lives_left` | Last segment lost |
| `PlayerRespawned` | `x, y` | Respawn, when lives remain |
| `FocusChanged` | `on` | Focus toggled |
| `Graze` | `x, y, total` | Each graze |
| `MegablastReady` | `stocks` | A stock fills |
| `MegablastFired` | `x, y, stocks_left` | Detonation |
| `MegablastEnded` | — | The shockwave finishes |
| `BulletsCancelled` | `count, cause` (Megablast / PhaseBreak / BossDefeat / MidBossDefeat / PlayerHit / Death), `credits` | Any cancel |
| `ChainMilestone` | `count, multiplier` | At 10, 25, 50, 100, then +100 |
| `ChainBroken` | `count, cause` (Timeout / Hit / Death) | Chain count > 0 lost |
| `Hitstop` | `ticks` | Any hitstop starts |
| `DroneHit` | `idx, integrity_left` | A drone absorbs a bullet |
| `DroneLost` | `idx, x, y, cause` | Integrity 0, or the player died |
| `PowerCoreDropped` | `x, y, tier` | On death at tier ≥ 2 |
| `PowerCoreRecovered` | `tier` | Collected |
| `PowerCoreExpired` | `x, y` | Lifetime ended, or replaced |
| `CreditCollected` | `value, x, y` | Summed per tick |
| `CollectLineTriggered` | `chips` | The core crosses above y 260 with chips on screen |
| `Extend` | `lives` | Score threshold reached |
| `BossWarning` | `boss` | WARNING starts (Sentinel included) |
| `BossSpawned` | `boss` | Entrance starts |
| `BossEngaged` | `boss` | Entrance ends; music switches to the boss theme |
| `BossPattern` | `boss, pattern` | A pattern telegraph starts |
| `BossDamaged` | `boss, part: Option<PartId>, x, y` | At most once per 6 ticks per collider (stops the v1 constant shake) |
| `BossPartDestroyed` | `boss, part, x, y` | A part dies |
| `BossPhaseChanged` | `boss, phase` | A phase breaks |
| `BossExplosion` | `x, y, size` | Each blast in the chain |
| `BossDefeated` | `boss, x, y, time_s` | Core HP reaches 0 |
| `BossTimeout` | `boss` | Retreat or escape |
| `SectorStarted` | `sector` | SectorIntro begins |
| `SectorCleared` | `sector` | The tally begins |
| `TallyLine` | `line, value, bonus` | Each line revealed |
| `TallyDone` | `rank, total` | Last line |
| `StateChanged` | `from, to` | Every top-level transition (for the music state machine) |
| `MenuMoved` | `menu, index` | Cursor move |
| `MenuConfirmed` | `menu, index` | Selection |
| `MenuBack` | `menu` | Back or cancel |
| `ShopCursorMoved` | `index` | |
| `ShopItemBought` | `item, level, price` | |
| `ShopItemSold` | `item, level, refund` | Hold complete |
| `ShopPurchaseFailed` | `item, reason` (Funds / MaxLevel / FullHull / VisitLimit / MaxLives) | |
| `ShopLaunched` | — | LAUNCH |
| `Paused` / `Resumed` | — | |
| `RunStarted` | `seed` | New run, Retry or Restart |
| `GameOver` | `score, sector` | |
| `Victory` | `score` | |
| `NewHighScore` | `score` | The first time a run passes the stored best |
| `RunEnded` | `score, new_high` | At GameOver and Victory, for `main.rs` to persist |
| `AttractStarted` / `AttractEnded` | — | |
| `QuitRequested` | — | Title → QUIT |

These replace v1's `LevelCleared` (now `SectorCleared`), `BossHit` (now `BossDamaged`) and
`BossPatternChanged` (now `BossPattern`).

---

## 15. Implementation order (each step leaves the build green)

| # | Increment | Tests to add |
|---|---|---|
| 1 | **v1 fixes on the old content:** reset `scroll_y` and clear the arena per level; cull enemies and shots on all axes; enemy lifetime; boss-defeat delay with vacuum; `PlayerRespawned` not sent on the final death | Level 2 spawns 0 enemies on tick 1; no shot or enemy beyond the margin after 60 s with side shots; a boss drop is collected before the Shop |
| 2 | **Input and state machine:** new `Input`, one shared `prev_input` mask, all states, Paused menu, GameOver/Victory menus, `new_run` | A held fire button doesn't buy in the Shop; restart from every state; pause freezes every timer; replay determinism still holds |
| 3 | **Player core:** hull, 3 px core, focus speed, invulnerability causes, death and respawn, lives, top clamp, Power Core | Three hits kill; no hit during invulnerability and bullets are not used up; core recovery restores one tier; one core at a time |
| 4 | **Weapons:** tier table, focus rule, wing and tail guns, positioned drones, absorption and integrity | DPS per tier matches §3.5 to ±1% on a stationary dummy; drones absorb by position only; drones are lost on death |
| 5 | **Graze, chain and score** | Graze once per bullet; no graze while invulnerable; multiplier steps; a hit breaks the chain; credits are never multiplied |
| 6 | **Megablast:** meter, stocks, shockwave, cancel to shards, invulnerability, hitstop, fire freeze | Charge sums; overflow becomes score; shard credits = 2 × cancelled; the death rule caps stocks at 1 |
| 7 | **Roster refactor:** per-kind data table, per-kind state enums, telegraphs, the on-screen fire rule, radii | Property test: across all kinds and paths, no bullet is spawned from an emitter that is not fully on screen, and none within 96 px of the core |
| 8 | **Bullet kinds, emitter/pattern abstraction, beams** (capsule collision in `collide.rs`) | Fan and ring gap assertions from §8 for every pattern constant |
| 9 | **Wave model and scheduler:** edges, paths, groups, mirror, delays, scroll segments, holds, boss gate, edge warnings | Spawn positions per edge; mirroring; a hold stops `scroll_y`; the gate makes leftovers flee |
| 10 | **Economy:** chips, magnet, collection line, vacuum, new shop (vertical list, hold-to-sell, views) | Every buy, sell and fail path; the sell clamp; one Extra Ship per visit |
| 11 | **Sector scripts S1–S3** (data only) | Totals per sector match §9; triggers increase; every wave's kinds are allowed in that sector |
| 12 | **Sentinel, Warden, Crucible, Megalith** | Phase thresholds; part-pattern gating; timeouts; the defeat sequence reaches the tally with 0 lost pickups |
| 13 | **Tally, rank, extends, high score, attract hooks** | Rank arithmetic; extend thresholds; `RunEnded` |
| 14 | **Event coverage** | A full seeded autopilot run emits every `GameEvent` variant at least once (exhaustive match list) |

**v1 bugs to fix along the way** (from the audit):
- Level 2 spawns everything at once: `scroll_y` is never reset.
- Weavers stay off screen.
- Enemies and side shots are never culled; shot culling checks y only.
- The boss drop is lost.
- The last shop is useless before Victory.
- Level 1 can be cleared without moving: drones fire without Fire held, and Bastions aim too
  little.
- Tiers add no boss DPS.
- Up/Down sells in the shop.
- Drones are silently used up while the ship is invulnerable.
- `PlayerRespawned` fires on the final death.
- GameOver and Victory are dead ends.
- `BossHit` restarts the shake constantly.
- One `RADIUS` constant is shared by every kind.
- The boss variant is an f32 stored in `entry_target_x`.
- `levels::level()` panics for any n above 2.
- The popcorn drop test uses an unseeded RNG.
- The shop slot layout is duplicated in `hud.rs`, so the sim must expose `ShopView`.

---

## 16. Open questions and PROPOSALs

1. **PROPOSAL — the collection line at y = 260** is my reading of "credits magnetise when you
   commit." It turns money into a reason to fly toward danger, which is pillar 2 in its purest
   form. The alternative is magnet-only collection, which is safer but flatter.
2. **PROPOSAL — a hull hit drains 50% of the partial meter.** Without it, grazing has no
   resource risk. Drop it if QA sees novices never reaching a stock.
3. **PROPOSAL — leftover credits ×20 to score at Victory.** It gives sector 3 credits and greed a
   payoff when no shop follows.
4. **Run length.** "2.5–3 min to the boss" plus boss fights gives ~12.5 min of play, slightly
   above REDESIGN's 10–12 min. If the average autopilot run is longer than 13 min, cut each
   sector's last Rest wave and shorten the rush segments by 20%. **Director to confirm.**
5. **3 hull × 3 lives = 9 hits** before shop purchases is generous for a 3 px hitbox. If the
   average clear rate goes above 50%, try 2 starting lives before touching patterns.
6. **No mid-boss in sector 1** (by design: it teaches). The Sentinel debuts in sector 2, where it
   checks the shop-1 build.
7. **Motes never fire**, in any sector. They stay pure chain and money fodder, so the player
   always knows what is harmless.
8. **The tail gun ignores focus** while the wing guns swing forward. Rationale: the tail gun has
   no forward use, and focus still costs rear coverage because you move at 140 px/s.
9. **Attract mode** needs the autopilot compiled into the release binary. This needs Tools
   Engineer sign-off.
10. **Open:** should Restart from the pause menu restart the current sector instead of the whole
    run? This spec says the whole run, to keep scores honest. Continues stay out of scope
    (REDESIGN §9).
