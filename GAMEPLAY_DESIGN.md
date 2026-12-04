# MEGABLAST — Gameplay Design Specification

Owner: Game Designer. Revision 2, after the shmup and gameplay-engineering critiques; §17 lists
every critique point and what happened to it. Status: **[PLANNED]** throughout unless marked
otherwise. Parent: `REDESIGN.md` (binding). Where this file disagrees with REDESIGN.md,
REDESIGN.md wins until amended; deliberate departures are marked **PROPOSAL** with a rationale.
Audience: the Gameplay Engineer builds this, QA balances against §13, and Art and Audio consume
§14.

**Conventions.**
- The playfield is 600×800 px with y pointing down. 1 tick = 1/120 s. Durations are in seconds,
  with ticks in brackets where they matter. Angles are measured from straight up (0°); positive
  means to the player's right.
- **"Player core"** is the player's hitbox centre. **"Boss core"** is a boss's central collider.
  The bare word "core" is not used.
- All in-sim randomness comes from `Game.rng`. The autopilot's own noise comes from a separate
  `BotConfig` RNG (§13).
- HP and damage are `f32`. Every number here is a starting value for QA to tune, and must live in
  one named `const` or data table, never inline.
- §8's budget table is the **only** source for bullet budgets; other sections refer to it.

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
| Back / Sell (menus) | Backspace, X, K | press; in the Shop, hold to sell (§6.4) |
| Adjust (VOLUME row) | Left / Right | press, with key-repeat |

**`Input` struct:** `{ up, down, left, right, fire, focus, megablast, pause, confirm, back }`,
all `bool` level states written by `main.rs`, by the autopilot, or by the attract replay. Packed,
it fits in a `u16`.

**Edge detection (one mechanism for the whole sim):**
- `Game` keeps `prev_input: Input`, and `pressed(b) = cur.b && !prev.b`. This replaces
  `pause_was_held` and `shop_prev_input`.
- On every state change, set `prev_input = Input::ALL_HELD`. A button held across a transition
  (fire while killing the boss, for example) never reads as a fresh press until it is released.
- Fire, focus and movement are level-triggered in Playing, so they keep working across a
  transition.
- A Megablast pressed during hitstop is latched and runs on the first tick after the hitstop ends.
- Menu key-repeat for Up/Down/Left/Right: first repeat after 0.30 s held (36 ticks), then every
  0.10 s (12 ticks). Counted in sim ticks, so it is deterministic.
- In menus, Pause acts as Back, except that in Paused it means Resume.

**Menus.** Every menu is vertical. Up/Down move the cursor and wrap. Confirm selects. Back cancels.
Destructive entries (Restart run, Quit to title) open a NO/YES prompt with NO selected. The
VOLUME row (Title and Pause menus) shows a 0–10 bar; Left/Right change it by 1 and emit
`VolumeChanged{level}`, and `main.rs` persists it next to the high score. One master volume is
the only setting (REDESIGN §9).

**Controls card.** During the S1 SectorIntro and on the Pause menu, a card shows MOVE, FIRE,
FOCUS and MEGABLAST with their keys.

---

## 2. Player

### 2.1 Movement & body

| Parameter | Value | Purpose (pillar) |
|---|---|---|
| Normal speed | 300 px/s, instant start and stop, diagonals normalised | Agile repositioning (1) |
| Focus speed | 140 px/s | Threading gaps and lattices (1) |
| Movement bounds (player core) | x ∈ [16, 584], y ∈ [96, 776] | The top 96 px is the spawn lane (1) |
| Hitbox | Player core collision radius **3 px**. Drawn as a white disc of exactly r 3 with a dark ring to r 4.5, always visible (ART reticle) | Honest, precise dodging (1) |
| Ship visual | ~28×32 px silhouette, centred on the player core | Readable avatar, clearly larger than the hitbox |
| Pickup radius | 22 px from the player core | Collection uses the whole ship |
| Graze radius | 20 px + bullet radius (§5) | |
| Spawn / respawn | Fly-in to (300, 700) (§2.2) | |

### 2.2 Hull, invulnerability, lives

- **Hull:** 5 segments (was 3; raised in the accessibility pass). Every enemy bullet, beam
  contact or body contact removes 1. Hull carries over between sectors; Repair (§6), respawn and
  regeneration restore it.
- **Hull regeneration:** after 2.0 s (240 ticks) without a hit, the hull regains one segment, then
  one more every 1.5 s (180 ticks) up to the maximum. Any hit restarts the 2.0 s wait. It runs only
  while the ship is alive and out of its fly-in, and freezes with hitstop and pause.
- **Hull hit:**
  - 6-tick hitstop.
  - 1.0 s (120 ticks) of invulnerability, with the ship blinking at 10 Hz.
  - Every enemy bullet within 64 px of the player core is cancelled, with **no** shards.
  - The chain breaks (§5).
  - The Megablast meter loses 50% of its partial charge; full stocks are kept (**PROPOSAL**, §16).
  - During any invulnerability, bullets pass through the ship and the drones instead of being
    used up (fixes v1).
- **Lives:** `lives` counts ships remaining **including the one in play**. Start with 3, maximum
  7. Extra ships come from score (§11) and the shop.
- **Death** (last hull segment lost):
  1. 18-tick hitstop and an explosion.
  2. Every enemy bullet on screen is cancelled, with no shards.
  3. The chain breaks.
  4. All drones are lost for good (they must be re-bought).
  5. The cannon drops one tier, and the lost tier is released as a Power Core (§2.3).
  6. Megablast: partial charge goes to 0 and stocks are set to **exactly 1**. Hoarding 2–3 stocks
     and dying costs the extras; dying with none still gives you the comeback stock.
  7. After 1.0 s, the respawn fly-in starts.
  8. Respawn invulnerability lasts 3.0 s from the start of the fly-in. The ship can fire, but
     cannot graze.
  9. The hull refills to 5.
- **Fly-in (one rule for SectorIntro and respawn):** the ship moves from (300, 820) to (300, 700)
  over 0.75 s with ease-out. During the fly-in, movement input and Megablast are ignored, Fire
  works, and the y ≤ 776 clamp does not apply.
- With `lives` at 0 after a death, the game goes straight to GameOver. `PlayerRespawned` is
  **not** emitted (fixes v1).
- **Contact:** touching any enemy body, boss hull capsule, boss core or part costs one hull
  segment. **Ground enemies (Bastions) have no body contact**; they are on the ground below the
  ship. A Mote or Skiff that touches the ship is destroyed, with no score and no credits
  (`EnemyDied{cause: Contact}`); every other enemy keeps going.

### 2.3 Power Core recovery (replaces the v1 death spiral)

| Rule | Value |
|---|---|
| Drops when | You die with cannon tier ≥ 2. At tier 1 nothing drops |
| Spawn | Death position, clamped to x ∈ [40, 560], y ∈ [140, 600] |
| Motion | Bounces inside x ∈ [20, 580], y ∈ [120, 700] at 90 px/s; first heading is up-left on odd deaths and up-right on even deaths |
| Lifetime | 10 s, blinking for the last 3 s, then `PowerCoreExpired` |
| Pickup | Player core within 28 px. Magnet and the collection line do **not** pull it |
| Effect | Cannon tier +1, never higher than the tier it dropped from |
| One at a time | A death while a core is out destroys the old core, then drops the new one |
| End of sector | The boss-defeat vacuum (§6.2) collects a living core |
| Hint | `Hint::PowerCore` on the first drop of the run |

Purpose (pillar 1): death costs time and drones, but a skilled recovery restores your power.

### 2.4 Drones (positioned pods)

| Parameter | Value |
|---|---|
| Count | 0–2 (shop) |
| Normal formation | Slots (−28, +6) and (+28, +6) relative to the player core. **DPS pods only: intangible to bullets** |
| Focus formation | Slots (−9, −18) and (+9, −18); a single drone uses (0, −20). **A forward shield** |
| Following | `pos += (slot − pos) · min(1, 20·dt)`, so the lag is visible |
| Shield hitbox (focus only) | r 8 (visual 14 px). Two drones cover x ∈ (−20, +20) in front of the player core, so a bullet from above that would hit the core meets a drone first |
| Absorbs (focus only, ship not invulnerable) | An enemy bullet touching the drone is removed; integrity −1 (a Heavy costs 2). The absorb **counts as a graze for charge** (+15, refreshes the chain, no graze score). Beams pass through; bodies are ignored |
| Integrity | 4. Regenerates +1 every 5.0 s without an absorb |
| Wrecked | At integrity 0 the drone is wrecked (`DroneLost{cause: Destroyed}`). It is **rebuilt free at the next SectorIntro** (`DroneRebuilt`) |
| Lost for good | Only when the player loses a life (`DroneLost{cause: PlayerDied}`), as REDESIGN §5 requires |
| Fire | Only while Fire is held (fixes AFK play). See §3.4 |

Purpose (pillars 1 and 2): DPS you aim with your body, plus a shield that only exists while you
commit to focus. Because drones die with you, buying them is a bet on your own survival.

---

## 3. Weapons

All player shots have collision radius 4. They are culled once outside [−16, 616]×[−16, 816]
(v1 checked only y). **Player shots pass through boss hull capsules**; they collide only with
enemy bodies, boss cores and parts. A shot hits the **nearest** overlapping collider, ties broken
by lowest id (v1 used Vec order).

**Focus rule:**
- Every forward-firing stream (cannon, wing guns, drones) fires at 0° and draws in toward the
  ship.
- Forward damage is multiplied by **1.10**.
- The tail gun is unchanged.

Focus is slow and puts all firepower on one line; normal mode is fast and covers a cone. From
T3 up, focus deals roughly 1.4–1.7× the single-target damage; that advantage is paid for by patterns
that focus speed cannot survive (§10, rule 12 in §8) and by side and rear entries.

### 3.1 Main Cannon (12 volleys/s = every 10 ticks, 900 px/s)

Damage per shot; each pair fires two shots. Angles are the **normal-mode** angles; in focus every
pair fires at 0° from x offsets ±4, ±6, ±8 and ±10.

| Tier | Centre pair (x ±6, 0°) | Inner pair (x ±10, ±2°) | Outer pair (x ±12, ±10°) | Wide pair (x ±14, ±22°) | Damage / volley |
|---|---|---|---|---|---|
| T1 Pulse | 5 | — | — | — | 10 |
| T2 Twin | 6 | 3 | — | — | 18 |
| T3 Fan | 7 | 4 | 3 | — | 28 |
| T4 Storm | 8 | 5 | 4 | 3 | 40 |

**Reach in normal mode** (shot r4, so a pair hits while `x_off + d·tan(angle) < r_target + 4`):
- Inner pair (±2°): every boss and mid-boss collider (r ≥ 26) out to 570 px, i.e. anywhere on
  screen; a Loom (r15) within 258 px; a Mote (r10) within 115 px.
- Outer pair (±10°): boss cores only within 100–180 px (point-blank).
- Wide pair: coverage only.

So every tier raises boss damage in **both** modes (fixes the v1 "tiers don't shorten the boss
fight"), and the higher tiers add coverage in normal mode and concentration in focus.

### 3.2 Wing Guns (side) — 10 shots/s per gun (every 12 ticks), 800 px/s, 4 damage

| Level | Normal | Focus |
|---|---|---|
| Lv1 | 1 gun per side at ±80° (nearly sideways, rising 17.6 px per 100 px across), from (±14, +2) | Forward at 0° from (±18, −4), ×1.10 |
| Lv2 | Adds a second gun per side at ±60°, from (±12, −2) | Both guns forward, from (±18, −4) and (±22, 0), ×1.10 |

Purpose: kill side entries before they reach you or fire, at **your own altitude**, where the
cannon cannot reach. A Skiff crossing 40 px above the player core at 170 px/s spends 1.02 s in the
Lv1 ray's hit band (30 px wide, crossed at 170·cos 80° = 29.5 px/s), taking ~41 damage in one
pass, about 227 px from the gun. That kills an S1 or S2 Skiff (20 / 30 HP) and almost kills an S3
one (40). Lv2's ±60° gun covers diagonal threats (side Lancers, low Looms). Sectors 2 and 3 field
34 and 50 Skiffs, most of them at the player's altitude (§9).

### 3.3 Tail Gun (rear) — 10 volleys/s (every 12 ticks), 800 px/s

| Level | Shots | Damage |
|---|---|---|
| Lv1 | 2 parallel shots at 180° from x ±5 | 4 each |
| Lv2 | Parallel pair 2×6 at 180° from x ±5, plus 2×4 at 180° ± 20° from x ±8 | |

It fires in both modes, with no focus bonus. A parallel pair has no blind spot directly below
(fixes the draft's ±8° gap). Purpose: kill Risers before they fire (an S2 Riser dies in 0.56 s to
Lv1; it fires 0.81 s after it appears), plus Crucible's Riser Drop and Megalith's Rear Guard.

### 3.4 Drones — each fires 1 shot every 15 ticks (8/s), 900 px/s, 5 damage

Each drone fires at 0° from its current slot. From the normal slots (x ±28) a drone hits only
targets with r ≥ 25 (Bulwarks, boss colliders) when you are centred on them; from the focus slots
it hits everything, ×1.10.

### 3.5 DPS table

Test dummies (§15): **small** = r10 at 400 px; **boss collider** = r26 at 450 px (the column holds
for every boss and mid-boss collider at any on-screen range up to 570 px).

| Loadout | Normal, small far target | Normal, boss collider | Focus (any target r ≥ 10) | Side DPS per side | Rear DPS |
|---|---|---|---|---|---|
| T1 (start) | 120 | 120 | 132 | 0 | 0 |
| T2 | 144 | 216 | 238 | 0 | 0 |
| T3 | 168 | 264 | 370 | 0 | 0 |
| T4 | 192 | 312 | 528 | 0 | 0 |
| + Wing Lv1 / Lv2 | +0 | +0 | +88 / +176 | 40 / 80 | 0 |
| + Tail Lv1 / Lv2 | 0 | 0 | 0 | 0 | 80 / 120 |
| + per Drone | +0 | +40 | +44 | 0 | 0 |
| Average at S2 (T2 + 1 Drone) | 144 | 256 | 282 | 0 | 0 |
| Average at S3 (T3 + Wing1 + Tail1 + Drone) | 168 | 304 | 502 | 40 | 80 |
| Maxed (T4, Wing2, Tail2, 2 Drones) | 192 | 392 | 792 | 80 | 120 |

Shot budget: at most ~150 player shots alive with a maxed loadout. The engine cap is 256.

---

## 4. Megablast (the signature)

| Parameter | Value |
|---|---|
| Stock cost | **S1 800 · S2 1,200 · S3 1,600** charge per stock (`Sector.stock_cost`). The HUD shows the meter as a fraction, never the number |
| Carry-over | Stocks carry over between sectors; partial charge carries over as a fraction of the stock cost |
| Starting state | 1 stock, partial 0. It is taught in sector 1 (§9.4) |
| Capacity | 1 stock base; Capacitor Lv1 → 2; Lv2 → 3 |
| Charge: graze | +15 per bullet (once per bullet); a focus-drone absorb counts the same |
| Charge: kills | Mote 8, Skiff 12, Lancer 20, Riser 20, Loom 30, Bastion 30, Bulwark 150 |
| Charge: bosses | +0.1 per point of **shot** damage to a boss or mid-boss; +200 per part destroyed by shots; +300 per phase broken by shots (a mid-boss kill counts as one phase) |
| Charge never comes from | Megablast damage, kills, cancels, or parts and phases it breaks; anything earned while the shockwave is active |
| Overflow | Charge earned with stocks at capacity becomes score, 5 points per unit, not multiplied. The HUD pulses "FULL" (`Megablast.full`) |
| Input | Megablast press with stocks ≥ 1, ship alive, not in a fly-in, no shockwave active |
| Hitstop | 8 ticks at detonation, with a white flash |
| Shockwave | Starts at the ship. Radius grows 0 → 1,000 px at 1,250 px/s, taking 0.8 s (96 ticks), which covers the 1,000 px field diagonal from any position |
| Bullet cancel | Every enemy bullet the wavefront touches (distance ≤ radius + bullet radius) becomes **one shard worth 2 credits**, plus 50 × chain multiplier score |
| Beams | Active and telegraphing beams and pillars end immediately (no shard) |
| Damage to regular enemies | **Lethal** to every regular kind except the Bulwark, which takes 30% of its max HP. Once per enemy, when the wavefront passes it |
| Damage to bosses and mid-bosses | 7% of the current phase's max HP to the boss core (0 while it is invulnerable), and 20% of max HP to each part, once each. It can end a phase or kill a part, but that pays no charge |
| Enemy fire | Every enemy fire timer, telegraph and boss loop clock is frozen while the shockwave is active |
| Invulnerability | From the press until 0.3 s after the shockwave ends: 8 hitstop ticks + 96 + 36 = 140 ticks of wall time (the counter is 132 sim ticks, since hitstop ticks do not count). No grazing |
| Shards | Drift at 20% of the bullet's velocity for 0.3 s, then home on the ship at 700 px/s. **Always collected** |
| Death | Stocks set to exactly 1, partial 0 (§2.2) |

**The decision it creates.**
- It is a panic button that saves a hull segment: use it now.
- Or it is a cash-out whose value grows with the bullets on screen: a wave peak pays 30–110
  shards (60–220 credits); a boss's densest moment pays 90–175 (Megalith Overload is the top).
- Holding it carries risk: a hull hit drains half the partial charge, and dying throws away all
  stocks above one.
- Cadence (from §13's targets): the average player fills a stock every **~37 / 33 / 33 s** in
  S1 / S2 / S3; the expert every ~21 / 19 / 17 s (about 7% of the time invulnerable if every stock
  is spent, less with capacity and overflow); the novice every ~70 s. That is REDESIGN's "a real
  decision every 20–40 s" for the average player.

---

## 5. Graze & kill chain

### Graze

| Rule | Value |
|---|---|
| Condition | First tick on which `dist(player core, bullet) < 20 + r_bullet` with no core overlap on that tick |
| Once per bullet | Each bullet has `grazed: bool` |
| Beams | Do not graze |
| Disabled during | Any invulnerability (hull hit, respawn, Megablast), the fly-in and the SectorIntro |
| Rewards | +15 Megablast charge; 20 × multiplier score; the chain timer **refreshes to full** |
| Feedback | `Graze{x, y, total}`: a spark and a tick sound. `Hint::Graze` the first time in a run that a bullet passes within 30 px of the player core |

Purpose (pillars 1 and 2): resources for precision. Grazing keeps the chain alive between kills,
so greed and aggression feed each other.

### Kill chain

| Rule | Value |
|---|---|
| Count | +1 per kill (Megablast kills included); +5 per boss part destroyed; +10 per boss phase broken or mid-boss killed |
| Window | **4.0 s (480 ticks)**, refreshed to full by a kill, a graze, a drone absorb or shot damage to a boss |
| Multiplier | Chain 0–9 ×1; 10–24 ×2; 25–49 ×3; 50–99 ×4; 100+ ×5 (cap) |
| Milestones (`ChainMilestone`) | 10, 25, 50, 100, then every +100 |
| Breaks on | Timer expiry, hull hit, death. Emits `ChainBroken{count, cause}` |
| Frozen during | Hitstop, Paused, mid-boss and boss gates, WARNING/entrance, phase transitions (the 2.0 s invulnerability), Overload's telegraph, BossDefeated |
| Resets | At every SectorIntro. The best chain per sector goes to the tally |
| Multiplier applies to | Kill score, part score, graze score, cancel score |
| Does not apply to | Credits (never), boss and mid-boss defeat score, tally bonuses, extends, overflow |

Theoretical maximum chain (every kill, part and phase in one unbroken chain): **S1 137 · S2 216 ·
S3 257** (excluding boss-spawned Risers). Purpose (pillar 2): rewards flow; the Mote money runs are placed to bridge waves.

---

## 6. Economy

**Credits are separate from score.** Credits are never multiplied, and score is never spent.

### 6.1 Sources

| Source | Credits | Notes |
|---|---|---|
| Regular kill | Per-kind value (§7.1) | 100% drop; no random roll |
| Megablast cancel | 2 per bullet | Shards home automatically |
| Automatic cancel (phase break, Overload start, mid-boss or boss defeat) | 1 per bullet | Shards home automatically |
| Hull-hit or death cancel | 0 | |
| Boss parts | Warden pods 40, Crucible arms 60, Megalith parts 80, Sentinel wings 20 | Chips |
| Mid-boss bounty | Sentinel 150 (S2), Mk II 200 (S3) | **Vacuumed** on the kill |
| Boss bounty | Warden 300, Crucible 450, Megalith 600 | Dropped during the explosion chain and vacuumed |
| Selling | 50% of the price paid | §6.4 |
| Leftover at Victory | ×50 score | **PROPOSAL** (§16). S3 shows a live "CREDITS → SCORE ×50" readout |

### 6.2 Chips (credit pickups)

- A kill worth V credits drops `V div 5` gold chips worth 5 (radius 7) and `V mod 5` chips worth 1
  (radius 5).
- The burst is deterministic. With n ≤ 9 chips, chip i launches at (i − (n−1)/2)·20° from straight
  up; with n > 9 (Bulwarks, bounties), the chips form a ring at 360°/n starting straight up.
  Launch speed 140 px/s.
- Chips then fall under 300 px/s² of gravity to a terminal 90 px/s, and are lost when y > 820.
- **Magnet:** a chip within the magnet radius of the player core homes at 240 px/s, accelerating
  at 1,200 px/s² to 600 px/s. Radius: 40 px base; Lv1 90; Lv2 160.
- **Collection line ("credits magnetise when you commit") — PROPOSAL:** while the player core is
  above y = 260, every chip on screen homes at 600 px/s. Render draws a faint gold dashed line at
  y = 260 only while chips exist **and** the player core is at y ≤ 380. `Hint::CollectLine` on the
  first money run.
- **Vacuum:** on a boss or mid-boss defeat, every chip, shard and Power Core on screen homes at
  900 px/s. BossDefeated ends only when `pickups.is_empty()` **and** the explosion chain + 1.0 s
  has elapsed, so nothing is lost (fixes the v1 lost 500-credit drop).

### 6.3 Expected income (QA verifies with the autopilot; ±15%)

Assumptions, novice / average / expert:
- Kill rate 65% / 85% / 97%. Chip collection 50% / 70% / 95%.
- Megablasts used per sector × bullets per blast: S1 2×20 / 5×30 / 7×50; S2 3×25 / 6×40 /
  9×70; S3 3×30 / 7×50 / 11×90.
- Boss parts destroyed: none (one Warden pod in S1) / half / all. Sentinel killed 50% / 85% /
  100%.

| Source | S1 nov | S1 avg | S1 exp | S2 nov | S2 avg | S2 exp | S3 nov | S3 avg | S3 exp |
|---|---|---|---|---|---|---|---|---|---|
| Kill chips (max 767 / 1,337 / 1,749) | 249 | 456 | 707 | 435 | 796 | 1,232 | 568 | 1,041 | 1,612 |
| Mid-boss bounty + wings | — | — | — | 75 | 144 | 190 | 100 | 187 | 240 |
| Boss parts + bounty | 340 | 340 | 380 | 450 | 510 | 570 | 600 | 760 | 920 |
| Megablast shards | 80 | 300 | 700 | 150 | 480 | 1,260 | 180 | 700 | 1,980 |
| Automatic cancels | 70 | 90 | 90 | 150 | 230 | 250 | 220 | 300 | 320 |
| **Total earned** | **~740** | **~1,190** | **~1,880** | **~1,260** | **~2,160** | **~3,500** | **~1,670** | **~2,990** | **~5,070** |

Shards are ~25% of the average player's income and ~35% of the expert's: the greed loop is where
skill turns into money.

### 6.4 Shop items

**Shop input rules:**
- All shop input is locked for 0.6 s (72 ticks) after the Shop opens, so mashing through the
  tally cannot buy anything.
- The cursor starts on the top item (Main Cannon). Back (tap) jumps the cursor to LAUNCH.
- **Selling:** hold Back for 0.5 s on an owned item to sell one level for 50% (rounded down) of the
  price paid for that level. The hold must **begin with a press made inside the Shop after the
  lockout**, and sells once; the button must be released before the next sell.
- Repair and Extra Ship can't be sold. The cannon can't go below T1. Selling a Capacitor level
  clamps the stocks.

| Item | Levels: price | Effect | Purpose: the encounters that test it |
|---|---|---|---|
| Main Cannon | T2 600 · T3 900 · T4 1,400 | §3.1 | Boss and Sentinel kill speed in both modes, Bulwark kills, swarm coverage. Every boss |
| Wing Guns | Lv1 450 · Lv2 650 | §3.2 | Skiff trains at your altitude, side Lancers; +88 / +176 focus DPS. S2 and S3 |
| Tail Gun | Lv1 300 · Lv2 450 | §3.3 | Risers before they fire; Crucible's Riser Drop; Megalith Rear Guard |
| Drone | #1 400 · #2 550 | §2.4 | Focus shield plus DPS on big targets; lost on death, so it is the greedy item |
| Magnet | Lv1 150 · Lv2 300 | Radius 90 / 160 | Income without visiting the collection line: about +10 / +18 points of chip collection |
| Megablast Capacitor | Lv1 500 (2 stocks) · Lv2 800 (3 stocks) | Capacity | The greed build: bank charge for boss peaks and cash out bigger |
| Hull Repair | 120 per segment (repeatable) | +1 hull, up to 3 | Survival: hull carries over between sectors |
| Extra Ship | 900, then 1,300; one per visit; 7 lives max | +1 life | Safety that competes directly with power |

There are 8 items plus LAUNCH. Buying every upgrade costs 7,450 credits, before Repairs and Extra
Ships. An average player earns ~3,350 across the two shops (45%), an expert ~5,380 (72%): the
shop is a build, not a checklist.

**Value check (boss focus DPS gained per 100 credits, shop 1):** T2 +17.6 (and +16 in normal
mode), Wing Lv1 +19.6 (focus only, plus Skiff clearing), Drone +11 (plus the shield). No item
dominates; T2 is the novice pick because it is the only one that also helps in normal mode. The
non-cannon route (Wing + Tail + Drone) kills the S2 Sentinel in ~14 s on average, inside its 20 s
timeout.

### 6.5 Income versus price

| Shop | Novice (~740 / ~1,260 + leftover) | Average (~1,190 / ~2,160 + leftover) | Expert (~1,880 / ~3,500 + leftover) |
|---|---|---|---|
| Shop 1 (after S1) | T2 + Repair (720), **or** Drone + Tail (700), **or** Wing + Magnet + Repair (720) | T2 + Drone + Magnet (1,150), **or** Wing + Tail + Drone (1,150), **or** T2 + Capacitor (1,100) | T2 + Wing + Drone + Tail (1,750) + Repair, **or** T2 + Wing + Capacitor + Magnet (1,700) |
| Shop 2 (after S2) | T3 + Repair ×3 (1,260), **or** Extra Ship + Repair ×3 (1,260) | T3 + Wing + Tail + Repair ×2 (1,890), **or** T3 + Extra Ship + Repair ×3 (2,160) | T3 + T4 + Capacitor Lv1 + Drone #2 (3,350) + Repair |

A Magnet bought at shop 2 only converts into S3 credits, i.e. score, so the plans above don't buy
one there.

---

## 7. Enemy roster

Seven regular types, the Sentinel mid-boss and three bosses. Names are original. (The draft's
Sapper is cut; Crucible spawns Risers instead.)

### 7.1 Stats (sector 1; regular HP × sector multiplier: S1 ×1.0, S2 ×1.5, S3 ×2.0, Mote excepted)

| Kind | Job / skill tested | Hit radius | Visual size | HP | Score | Credits | Charge |
|---|---|---|---|---|---|---|---|
| **Mote** | Fodder: chain, coverage, money. Never fires | 10 | 22 px diamond | 8 | 100 | 3 | 8 |
| **Skiff** | Side entry at your altitude (wing guns) | 11 | 26×18 dart | 20 | 300 | 6 | 12 |
| **Lancer** | Read a telegraph and sidestep a dive | 12 | 24×30 arrowhead | 24 | 400 | 8 | 20 |
| **Riser** | Rear entry and awareness (tail gun) | 12 | 26 px chevron | 30 | 400 | 10 | 20 |
| **Loom** | Fan reading, focus threading, graze food | 15 | 34 px flower | 80 | 600 | 15 | 30 |
| **Bastion** | Aimed fire forces you to keep moving (ground) | 16 | 40 px base + barrel | 100 | 700 | 15 | 30 |
| **Bulwark** | DPS check, ring storm, Megablast bait | 30 | 72×64 hull | 900 | 5,000 | 80 | 150 |

**Time to kill vs first shot (S1, T1 normal, 120 DPS, engaged head-on):** Loom 0.67 s against a
first fan at 0.88 s after spawn; Bastion 0.83 s against a first burst at 1.37 s; Bulwark 7.5 s,
during which it fires 4 rings (72 Orbs) and 4 aimed volleys. At average S2 DPS (256 normal on a
Bulwark) the 1,350 HP S2 Bulwark lives ~5.3 s and fires 3 rings. Pre-positioning to kill a medium
enemy before it fires is the aggressive choice; letting it fire is the greedy one.

### 7.2 Behaviour (sector 1 defaults; per-sector values in §9.3)

| Kind | Movement | Attack | Telegraph | Entries |
|---|---|---|---|---|
| Mote | Path from the wave (Fall / Sine / Sweep / Hook) at 80–150 px/s | — | — | Top |
| Skiff | `Cross`: 170 px/s horizontally, ±20 px vertical sine (ω 2), exits at the far edge | 1 aimed Needle at 240 px/s on reaching ⅓ of the way across | 0.3 s nose flash plus an aim tick | Left, Right |
| Lancer | `Perch`: moves in at 220 px/s to its perch point, waits 0.3 s, **telegraphs**, then dives in a straight line at 420 px/s until off screen. No homing | Body (contact) | 0.5 s: body flash plus an aim line **locked at telegraph start** to the player core's position then | Top, Left, Right |
| Riser | `Rise`: 150 px/s straight up, exits at the top | Aimed pair at ±5°, Pellet 200 px/s, once fully on screen (≈ 0.81 s after spawn, at y ≈ 690) | 1.2 s edge chevrons, then a 0.4 s flash | Bottom |
| Loom | `Hold`: descends at **120 px/s** to its hold y, weaves ±A px (ω 1.2) for T s, then exits upward at 140 px/s | 5-way fan straight down (not aimed), 15° steps, Orb 150 px/s, every 1.8 s | 0.35 s: petals open and show the fan lines | Top |
| Bastion | `Ground`: rides the scroll (vy = current scroll speed). No body contact | 3-bullet aimed burst, 0.1 s apart, Pellet 200 px/s, every 1.6 s | 0.4 s: the barrel (`facing`) tracks the player core, then glows | Top (ground) |
| Bulwark | `Hold`: descends at **90 px/s**, fires only while holding, exits upward at 90 px/s | 18-Orb ring at 130 px/s every **1.8 s**, each ring rotated +10°; a 3-way aimed Pellet (±12°, 210 px/s) halfway between rings | Ring: 0.6 s core swell with 18 dots. Aimed: 0.3 s | Top |

`PatternId::LoomCurtain` (used once, in S1's teaching cash-out): a 7-Orb downward fan, 12°
steps, 110 px/s, every 1.2 s.

### 7.3 Universal enemy rules (these fix the v1 issues)

1. **No enemy fires, or starts a telegraph, until it is fully on screen**
   (`x−r ≥ 0, x+r ≤ 600, y−r ≥ 0, y+r ≤ 800`) and has been on screen for at least 0.25 s.
   Its first shot comes at least a full telegraph after that.
2. Enemies spawn just outside the edge they enter from, at r + 4 px.
3. **Edge warnings:** every Left, Right or Bottom entry is preceded by a **1.2 s** chevron at its
   entry offset; every non-Mote Top entry by a **0.6 s** chevron (Lancers and Bulwarks cross the
   y 96 line within a second).
4. **Culling:**
   - An enemy is removed once it has entered the screen and is then more than 48 px outside it.
   - An enemy that has not entered within 12 s of spawning is also removed.
   - Removed enemies give no score or credits (`EnemyEscaped`).
5. Every movement path enters the visible field. No path orbits off screen (the v1 Weaver bug).
6. Each kind has its own hitbox radius, used for shots, contact and the Megablast. The global
   `RADIUS` constant goes away.
7. `hit_flash` is set to 4 ticks on every damage tick.
8. Each kind keeps its state in its own enum, replacing the reused `phase` and `entry_target`
   fields.
9. **Group fire stagger:** members of one group offset their fire timers by
   `fire_interval / count` (e.g. Loom×4 in S3 fire 0.35 s apart), so a group never volleys in
   unison.

---

## 8. Bullets

| Kind | Hit radius | Visual | Speed range | Colour class | Use |
|---|---|---|---|---|---|
| Pellet | 3 | 9 px dot | 160–260 px/s | Lethal magenta, white core | Aimed bursts, fans, spirals, lattices |
| Needle | **2** | 6×16 streak along its velocity | 240–300 px/s | Lethal magenta streak | Fast aimed streams |
| Orb | 5 | 15 px soft disc | 110–170 px/s | Lethal magenta, large | Rings, walls, curtains (graze food) |
| Heavy | 9 | 26 px ring with a white core | 90–130 px/s | Lethal magenta-red | Bursting shells (Crucible) |
| Beam | Capsule, width 30–36 | Telegraph line, then a solid beam | — | Lethal magenta, white centre | Boss only; ≥ 0.8 s telegraph |
| Pillar | Vertical band, width 300, full height | Translucent column, then solid | — | Lethal magenta | Boss only; 1.0 s telegraph, **locked to the player core's x at telegraph start**; active 0.6 s |

Beams and pillars cannot be cancelled except by the Megablast ending them. Beams and pillars do
not graze.

**Budgets (enemy bullets on screen). This table is the single source; §9 and §13 refer to it.**

| Context | S1 | S2 | S3 |
|---|---|---|---|
| Waves, p95 | 50 | 80 | 110 |
| Waves, Peak (hard) | 70 | 110 | 150 |
| Mid-boss and boss (hard) | 100 | 150 | 220 |

Measured peaks of the specified patterns (pattern simulation, bosses never killed): S1 lone
Bulwark 43; S2 Bulwark pair 91; S3 Bulwark pair 116; Warden P1 50 / P2 89; Sentinel 46 / Mk II
60; Crucible P3 93; Megalith P1 132 / P2 95 / P3 140 / Overload 176. All within budget.

There is an engine cap of 300 enemy bullets. At the cap, emitters skip new bullets, and the skip
is logged in telemetry as a design bug.

**Fairness rules (enforced in code and asserted in tests):**
1. **Visible emitters only:** see §7.3 rule 1. Boss bullets come from a visible part (core, part,
   arm, pylon).
2. **Spawn safety (replaces the draft's 96 px skip, which let a player silence bosses by
   hugging them):**
   - A regular enemy's **first** volley waits while the player core is within 96 px of the
     emitter. Later volleys are unrestricted. Bosses, mid-bosses and Bulwarks are exempt.
   - Any single bullet whose spawn point is within 24 px of the player core is skipped
     (anti-telefrag). In practice only a Ground enemy, which has no contact, can be that close.
     Sitting on a Bastion is legal: it is point-blank range and kills the Bastion in under a
     second.
3. **No lead, ever.** Aim is sampled **once per volley or stream, at its first bullet**; the
   telegraph shows the current aim and freezes when it fires. Lancer dives, beams and pillars
   lock at telegraph start and show the lock. Constant movement always beats aimed fire.
4. **Odd and even fans:** odd fans put the centre bullet on you; even fans straddle you. Each
   pattern below says which.
5. **Gaps** (clear gap = centre pitch − 2·r_bullet; player-core window = centre pitch −
   2·(r_bullet + 3)):
   - **Walls** (rows meant to block): exactly one designated gap per row, ≥ 40 px clear in S1–S2
     and ≥ 32 px in S3. Every other window is ≤ 6 px and counts as an expert **squeeze**.
   - **Lattices** (rows meant to be threaded, bosses only, labelled): uniform gaps ≥ 24 px clear.
   - **Rings** leave ≥ 40 px clear at 250 px from the emitter. **Fans** wider than 24° in total
     leave ≥ 28 px there. Narrower aimed spreads are dodged around, not through, and are exempt.
   - **Pours and composites** (Slag Pour, crossing groups, spirals) must pass the composed
     solvability test (rule 10).
6. **Telegraph minimums:** aimed single 0.3 s; burst or fan 0.35 s; ring 0.5 s; dive 0.5 s;
   beam 0.8 s; pillar 1.0 s; start of a boss pattern 0.5 s; edge warnings per §7.3.
7. **Speeds** stay within 90–340 px/s. No sub-stepping is needed: the fastest bullet moves
   2.8 px per tick against at least 5 px of combined radius (Needle 2 + player core 3), and player
   shots move 7.5 px per tick against at least 14 px.
8. **Culling:** a bullet is removed once it is more than 24 px + r outside the field, or after
   12 s.
9. **Honest visuals:** every bullet's visual radius is ≥ its hit radius + 1 px; the player core is
   drawn exactly at its hit radius.
10. **Composed solvability test:** every 0.25 s along recorded bot runs of every wave and boss
    phase, a collision-free path exists for a 3 px player core moving at 140 px/s (focus), except
    inside the normal-speed patterns of rule 12, where a 300 px/s mover must have one.
11. **Solid means solid:** every boss hull drawn as a solid shape is contact-lethal through
    capsules lying inside its outline (§10). Decoration that is not lethal is drawn at background
    contrast.
12. **Focus is not always enough:** every boss phase from P2 on contains at least one pattern
    that a 140 px/s mover cannot survive and a 300 px/s mover can (Shutter Wall, Slag Column,
    Meridian Pillar). P1s teach the boss and are exempt.

---

## 9. Encounters & levels

### 9.1 Wave data model (`src/levels.rs`)

```rust
pub enum Edge { Top, Bottom, Left, Right }
pub enum Side { Left, Right }
pub enum Pace { Teach, Pressure, Rest, Peak, MidBoss, Boss }          // telemetry + music hints
pub enum Formation {
    Single,
    At { xs: &'static [f32], stagger_s: f32 },   // explicit offsets along the edge, spawned stagger_s apart
    Line { spacing: f32 }, Column { spacing: f32 }, V { spacing: f32 },
    Train { interval_s: f32 },                   // same point, released every interval_s
}
pub enum Path {
    Fall { v: f32 }, Sine { v: f32, amp: f32, w: f32 }, Sweep { to: Side, v: f32 },
    Hook { turn_y: f32 }, Hold { y: f32, time_s: f32, amp: f32 }, Perch { at: f32 },
    Cross { v: f32, amp: f32 }, Rise { v: f32 }, Ground,
}
pub struct Ov { pub hp_mul: f32, pub pattern: Option<PatternId> }    // Ov::NONE = { 1.0, None }
pub struct Group { kind: EnemyKind, count: u32, edge: Edge, offset: f32 /* x for Top/Bottom, y for Left/Right; ignored by At */,
                   formation: Formation, path: Path, delay_s: f32, mirror: bool, ov: Ov }
pub struct Wave { trigger: f32 /* scroll px */, pace: Pace, groups: &'static [Group] }
pub struct Sector { name: &'static str, scroll: &'static [(f32, f32)] /* (from_px, px/s) */,
                    defaults: SectorDefaults, stock_cost: u32, waves: &'static [Wave],
                    midboss: Option<(f32, BossKind)>, boss: (f32, BossKind) }
```

The draft's 9-field `Overrides` is cut; `Ov` holds only what the tables use. In `levels.rs` every
field is written out (no `..Default::default()`), and a test asserts that every group's parameters
are explicit and every `At` list matches its `count`.

**Scheduler rules:**
- A group spawns at trigger + `delay_s`; its edge warning (§7.3) comes first.
- `mirror` (⇋ in the tables) adds a copy at 600 − offset (Top/Bottom; for `At`, each x), or on the
  opposite side (Left/Right), with Sweep and Cross directions flipped.
- **Mid-boss trigger:** a **mid-boss gate** waits until no regular enemies are alive, for at most
  3 s. Leftover flyers flee upward at 240 px/s, worth nothing; leftover Ground enemies retract
  (fade out over 0.5 s). Then `scroll_y` stops advancing (a hold) until the Sentinel dies or
  escapes, so the triggers after it keep their meaning. Render may keep far parallax layers
  drifting (`bg_scroll_y`).
- **Boss trigger:** the boss gate waits until no regular enemies are alive, for at most 5 s, with
  the same flee and retract rules. Then BossWarning starts.
- **`scroll_y` resets to 0 at every SectorIntro.** Enemies, bullets, beams, shots, pickups, edge
  warnings and the chain are all cleared, and the scheduler is rebuilt (fixes the v1 level-2
  spawn-all bug).
- `levels::sector(n)` returns `Option<Sector>` and never panics.

**Notation for the tables:**
- `Kind×N Edge@offset Formation Path {ov} +delay ⇋`, where T, B, L, R are the edges.
  `T At(150,450)` places one enemy at each x; `At(100,300,500; 0.5)` staggers them 0.5 s apart.
- A parameter left out of a table takes the default in §9.2.
- `t` is seconds from the start of scrolling. It excludes the mid-boss hold (gate + WARNING +
  fight, ~16 s on average).

### 9.2 Paths and defaults

| Path | Definition | Default |
|---|---|---|
| Fall(v) | Straight down at v | v 90 |
| Sine(v,A,ω) | Down at v; x = x0 + A·sin(ωt) | v 80, A 40, ω 2 |
| Sweep→R/L(v) | Enters heading down; at y 160 it follows a quarter circle of radius 220 centred at (x0 ± 220, 160), turning toward the named side, and exits that side | v 150 |
| Hook(y) | Down at 140 to y; U-turn of radius 48 **toward the screen centre** (~1.1 s); exits at the top at 160. The "money run" | — |
| Hold(y,T,A) | Down at the kind's descent speed (Loom 120, Bulwark 90) to y; weaves ±A (ω 1.2) for T s after arriving; exits upward (Loom 140, Bulwark 90) | T 6, A 40 |
| Perch(p) | Lancer: from the top, perches at y = p; from a side, perches at x = p (y stays at the offset). In a Train, member i perches 40·i px further in | Top 130; Left 80; Right 520 |
| Cross(v,A) | Horizontal at v toward the opposite edge, with a ±A vertical sine (ω 2) | v 170, A 20 |
| Rise(v) | Up at v, exits at the top | v 150 |
| Ground | vy = current scroll speed | — |
| Train | Release interval | 0.4 s |

### 9.3 Sector defaults

| Kind | S1 Halo Drift | S2 Foundry Ward | S3 The Core |
|---|---|---|---|
| HP multiplier (not Mote) | ×1.0 | ×1.5 | ×2.0 |
| Megablast stock cost | 800 | 1,200 | 1,600 |
| Lancer | Dive 420 | Dive 460 | Dive 500, plus a 3-way Pellet (±15°, 210 px/s) when the dive starts |
| Bastion | Burst 3, every 1.6 s, 200 px/s | Burst 4, every 1.4 s, 220 px/s | Burst 3, each shot a 3-way ±10°, every 1.3 s, 230 px/s |
| Loom | 5-way, 15° steps, 150 px/s, every 1.8 s | 7-way, 12°, 160 px/s, every 1.6 s | 9-way, 10°, 170 px/s, every 1.4 s; alternate volleys offset 5° |
| Skiff | 1 shot | 2 shots (at ⅓ and ⅔ of the way) | 3 shots (¼, ½, ¾) |
| Riser | Pair ±5° | 3-way ±8° | 3-way ±8°, second volley 0.8 s later |
| Bulwark | Ring of 18 | Ring of 22 | Ring of 26; aimed 5-way, 10° steps |
| Scroll | 50 px/s | 60; **rush** 90 from 5,600 to 7,800 | 70; **rush** 100 from 6,000 to 9,000 |
| Bullet budgets | §8 | §8 | §8 |

### 9.4 Sector 1 — Halo Drift (teal; 50 px/s; boss at 6,250 px = 125 s). Arc: teach → first peak → Warden

| px | t | Pace | Contents | Note |
|---|---|---|---|---|
| 250 | 5 | Teach | Mote×5 T@300 Line(56) Fall | First contact: shoot. Controls card during SectorIntro |
| 550 | 11 | Teach | Mote×6 T@120 Train(0.3) Sweep→R ⇋ | Coverage; a first chain of 10 |
| 900 | 18 | Teach | Lancer×2 T At(150,450) Perch(130) | Telegraph, then sidestep |
| 1,250 | 25 | Teach | Mote×8 T@300 V(44) Sine; Lancer×1 T@300 Perch(110) +2.0 | Dive in the middle of a swarm |
| 1,600 | 32 | Teach | Bastion×2 T At(150,450) Ground | Aimed fire: keep moving. Graze hint |
| 2,000 | 40 | Teach | Loom×2 T At(180,420) Hold(170,8,50) {hp×2, LoomCurtain} | **Safe cash-out**: a slow Orb curtain. Megablast hint (stocks ≥ 1, ≥ 12 bullets, t ≥ 20 s) |
| 2,350 | 47 | Pressure | Bastion×3 T At(100,300,500) Ground; Mote×6 T@300 Line(60) Sine +1.0 | |
| 2,700 | 54 | Pressure | Loom×1 T@300 Hold(150,7,80); Lancer×3 T At(100,300,500; 0.5) Perch(120) +2.5 | Focus hint on the first fan |
| 3,050 | 61 | Rest | Mote×6 T@150 Column(36) Hook(380) ⇋ | Money run; collection-line hint |
| 3,400 | 68 | Teach | Skiff×5 L@690 Train(0.4) Cross; Mote×6 T@300 Line(56) Fall +1.5 | At your altitude: move above or below. Previews Wing Guns |
| 3,800 | 76 | Pressure | Loom×2 T At(150,450) Hold(160,6,50); Bastion×2 T@300 Column(160) Ground | |
| 4,200 | 84 | Teach | Riser×3 B@90 Train(0.6) Rise; Riser×3 B@510 Train(0.6) Rise +2.0 | Rear entries with chevrons; rear hint. Previews Tail Gun |
| 4,550 | 91 | Pressure | Bastion×2 T At(120,480) Ground; Skiff×4 R@560 Train(0.4) Cross; Lancer×2 T At(250,350) Perch(130) +3.0 | |
| 4,900 | 98 | Rest | Mote×10 T@300 V(40) Sine | Chain and charge top-up |
| 5,200 | 104 | Peak | Bulwark×1 T@300 Hold(150,9,60); Mote×4 T@100 Train(0.3) Sweep→R ⇋ +1.0 | First ring storm, DPS check, cash-out |
| 5,750 | 115 | Peak | Loom×2 T At(150,450) Hold(180,6,40); Bastion×2 T At(80,520) Ground; Riser×2 B At(200,400) Rise +1.5 | Front, fans and rear at once. Starts as the Bulwark's hold ends (≈ 115 s) |
| 6,050 | 121 | Rest | Mote×6 T@300 Line(60) Fall | Breath before the boss |
| 6,250 | 125 | Boss | **WARDEN** | |

Sector 1 totals: **117 enemies** (Mote 73, Skiff 9, Lancer 8, Riser 8, Loom 7, Bastion 11,
Bulwark 1); **767 credits**; 33,300 base kill score; 1,702 kill charge. Skiff trains at your
altitude: 1 of 2.

### 9.5 Sector 2 — Foundry Ward (ember; 60 px/s, rush 90; Sentinel at 3,840; boss at 8,400 = 127.8 s). Arc: tests your shop build

| px | t | Pace | Contents | Note |
|---|---|---|---|---|
| 360 | 6 | Teach | Mote×8 T@300 V(44) Sine; Skiff×4 L@690 Train(0.4) Cross +1.5 | Wing gun check at your altitude |
| 780 | 13 | Pressure | Bastion×3 T At(150,300,450) Ground; Mote×6 T@100 Train(0.3) Sweep→R ⇋ | |
| 1,200 | 20 | Pressure | Skiff×5 R@660 Train(0.35) Cross; Skiff×5 L@520 Train(0.35) Cross +1.2 | Crossing trains: one at your altitude, one above |
| 1,620 | 27 | Pressure | Loom×2 T At(200,400) Hold(160,6,60); Lancer×2 T At(100,500) Perch(140) +2.0 | |
| 2,040 | 34 | Teach | Riser×4 B@120 Train(0.5) Rise; Riser×4 B@480 Train(0.5) Rise +1.5; Mote×6 T@300 Line(56) Fall | Tail gun check |
| 2,460 | 41 | Peak | Bulwark×1 T@300 Hold(140,9,80); Skiff×4 L@700 Train(0.4) Cross ⇋ +2.0 | |
| 2,940 | 49 | Pressure | Bastion×4 T At(80,220,380,520) Ground; Lancer×3 T@300 Train(0.6) Perch(120) +2.0 | 900 px before the Sentinel, so the Bastions are off screen at the hold |
| 3,420 | 57 | Rest | Mote×7 T@150 Column(34) Hook(420) ⇋ | Money run |
| 3,840 | 64 | Mid-boss | **SENTINEL** (gate ≤ 3 s; WARNING + entrance 2.0 s; timeout 20 s) | |
| 4,080 | 68 | Rest | Mote×10 T@300 V(40) Sine | Chain restart |
| 4,440 | 74 | Pressure | Loom×3 T At(120,300,480) Hold(170,6,40); Riser×3 B@300 Train(0.5) Rise +2.5 | |
| 4,860 | 81 | Pressure | Skiff×6 L@680 Train(0.3) Cross ⇋; Bastion×2 T At(150,450) Ground | |
| 5,280 | 88 | Teach | Lancer×2 L@180 Train(0.4) Perch(80); Lancer×2 R@180 Train(0.4) Perch(520) +0.8; Mote×8 T@300 V(40) Sine | Side dives |
| 5,700 | 94 | Pressure | Bastion×4 T At(100,250,350,500) Ground; Lancer×2 T At(150,450) Perch(130) +1.0 | Rush: Bastions cross in 9 s |
| 6,150 | 99 | Pressure | Riser×5 B@100 Train(0.4) Rise; Riser×5 B@500 Train(0.4) Rise +1.0 | |
| 6,600 | 104 | Peak | Bulwark×2 T At(170,430) Hold(150,7,40); Bastion×2 T At(60,540) Ground | Megablast cash-out moment |
| 7,350 | 113 | Peak | Loom×3 T At(150,300,450) Hold(180,6,40); Riser×2 B@200 Train(0.6) Rise +2.0; Riser×2 B@400 Train(0.6) Rise +2.3 | Starts as the Bulwarks' hold ends (≈ 113 s) |
| 7,800 | 118 | Rest | Mote×6 T@150 Column(34) Hook(400) ⇋ | Money run; the rush ends here |
| 8,400 | 128 | Boss | **CRUCIBLE** | |

Sector 2 totals: **166 enemies** (Mote 70, Skiff 34, Lancer 11, Riser 25, Loom 8, Bastion 15,
Bulwark 3); **1,337 credits**; 61,900 base score; 2,828 kill charge. Skiff trains at your altitude:
4 of 5 groups (29 of 34 Skiffs).

### 9.6 Sector 3 — The Core (violet; 70 px/s, rush 100; Sentinel Mk II at 3,900; boss at 10,200 = 132.9 s). Arc: everything at once → Megalith

| px | t | Pace | Contents | Note |
|---|---|---|---|---|
| 420 | 6 | Pressure | Mote×10 T@300 V(40) Sine; Lancer×2 T At(150,450) Perch(130) +1.5 | No more teaching |
| 910 | 13 | Pressure | Bastion×4 T At(100,250,350,500) Ground; Skiff×5 L@690 Train(0.35) Cross ⇋ +2.0 | |
| 1,400 | 20 | Pressure | Loom×3 T At(120,300,480) Hold(160,6,50); Riser×3 B@300 Train(0.5) Rise +2.0 | |
| 1,890 | 27 | Pressure | Lancer×3 L@160 Train(0.5) Perch(80); Lancer×3 R@160 Train(0.5) Perch(520) +0.25 | Dive crossfire |
| 2,380 | 34 | Rest | Mote×7 T@150 Column(34) Hook(420) ⇋ | |
| 2,800 | 40 | Peak | Bulwark×1 T@300 Hold(140,9,60); Skiff×6 R@700 Train(0.3) Cross ⇋ +1.0; Riser×2 B At(100,500) Rise +3.0 | |
| 3,360 | 48 | Pressure | Loom×2 T At(200,400) Hold(170,5,40); Lancer×2 T At(150,450) Perch(120) +2.0 | Gone before the Sentinel gate |
| 3,900 | 56 | Mid-boss | **SENTINEL Mk II** (gate ≤ 3 s; WARNING + entrance 2.0 s; timeout 20 s) | |
| 4,180 | 60 | Rest | Mote×12 T@300 V(36) Sine | |
| 4,600 | 66 | Pressure | Riser×6 B@150 Train(0.35) Rise ⇋; Lancer×2 T@300 Train(0.8) Perch(130) +2.0 | |
| 5,090 | 73 | Pressure | Loom×4 T At(100,233,367,500) Hold(170,6,30); Bastion×2 T At(50,550) Ground | Fan lattice: focus (fire staggered 0.35 s) |
| 5,580 | 80 | Pressure | Skiff×8 L@690 Train(0.3) Cross ⇋; Mote×8 T@300 V(40) Sine | |
| 6,100 | 87 | Peak | Bulwark×2 T At(150,450) Hold(140,8,30); Riser×4 B@300 Train(0.4) Rise +3.0 | Rush |
| 6,700 | 93 | Pressure | Bastion×6 T@300 Line(100) Ground; Lancer×3 T@300 Train(0.5) Perch(130) +1.5 | |
| 7,300 | 99 | Pressure | Skiff×6 L@560 Train(0.3) Cross; Skiff×6 R@680 Train(0.3) Cross +1.0; Riser×2 B At(100,500) Rise +2.5 | |
| 7,900 | 105 | Rest | Mote×7 T@150 Column(34) Hook(420) ⇋ | |
| 8,400 | 110 | Peak | Bulwark×1 T@300 Hold(130,7,40); Loom×2 T At(120,480) Hold(200,6,30) +1.0; Lancer×1 L@200 Perch(80) ⇋ +3.0 | |
| 9,150 | 118 | Peak | Bulwark×2 T At(170,430) Hold(150,8,30); Loom×2 T At(200,400) Hold(220,6,60) +2.0; Mote×5 T@100 Train(0.3) Sweep→R ⇋ | Final peak, as the previous Bulwark's hold ends (≈ 118.5 s) |
| 9,700 | 126 | Rest | Mote×8 T@300 Line(50) Fall | |
| 10,200 | 133 | Boss | **MEGALITH** | |

Sector 3 totals: **197 enemies** (Mote 76, Skiff 50, Lancer 17, Riser 23, Loom 13, Bastion 12,
Bulwark 6); **1,749 credits**; 84,800 base score; 3,658 kill charge. Skiff trains at your
altitude: 4 of 5 groups (44 of 50 Skiffs).

### 9.7 Hints (`Hint`, shown 4 s, once per run, never in attract)

| Hint | Trigger |
|---|---|
| Graze | First bullet within 30 px of the player core |
| Megablast | S1, t ≥ 20 s, stocks ≥ 1 and ≥ 12 enemy bullets on screen (the 2,000 px curtain guarantees it) |
| Focus | First non-curtain Loom telegraph |
| CollectLine | First money run, while chips are on screen |
| RearWarning | First Bottom edge warning |
| PowerCore | First Power Core drop |

---

## 10. Bosses

**Shared boss rules:**
- **Gate:** see §9.1.
- **WARNING + entrance (one overlaid sequence):** 3.0 s for a boss, 2.0 s for a Sentinel. The
  WARNING banner and music cue play **while** the boss descends to its station. The boss is
  invulnerable and silent; the chain is frozen.
- **Phases:** each phase has its own HP bar. Damage beyond a threshold does not carry over. Parts
  have their own pools and pay their bonus when destroyed (5,000 × multiplier, credits, +5 chain,
  +200 charge if destroyed by shots).
- **Phase transition:** 10-tick hitstop; every bullet is cancelled (1-credit shards); the boss is
  invulnerable for 2.0 s (chain frozen); `BossPhaseChanged`; the next phase's loop starts at
  t = 0 at the end of the 2.0 s.
- **Timelines:** each phase is data: `[(PatternId, start_s)]` plus `loop_s`, run from loop t = 0
  and repeated. A new telegraph may start while earlier bullets are still live (the budgets in
  §8 account for it).
- **Dead parts:** a destroyed part's slots are skipped (silence for that slot's duration); the
  loop timing never changes. The hole is the reward.
- **Movement:** t = 0 at phase start. At every phase start the boss blends from its current
  position to its formula over 1.0 s (smoothstep).
- **Colliders:** shots hit the nearest overlapping boss core or part (hull capsules are
  contact-only); a hit collider flashes.
- **Contact:** boss core, parts and hull capsules are contact-lethal. The capsules lie inside the
  drawn outline; whatever else is drawn is decoration at background contrast.
- **Megablast:** no damage during WARNING/entrance, phase invulnerability or Overload; it still
  cancels bullets and ends beams.
- **Timeout:** the boss retreats. No bounty and no time bonus; the sector still counts as cleared.
- **Defeat:** hitstop; full cancel (1-credit shards); explosion chain; bounty dropped as a chip
  ring and vacuumed (§6.2); BossDefeated lasts until the chain + 1.0 s has passed and no pickups
  remain; then the tally.

**Fight-time model.** Fight = (boss core HP + parts attempted − Megablast damage) / effective DPS
+ 2.0 s per phase break (+7.0 s for Overload). Effective DPS = uptime × (focus share × focus DPS +
(1 − focus share) × normal DPS), with:

| Skill | Uptime | Focus share | Parts attempted | Megablasts on the boss | Loadout S1 / S2 / S3 | Effective DPS S1 / S2 / S3 |
|---|---|---|---|---|---|---|
| Novice | 45% | 50% | none | 0 | T1 / T2 / T3 | 57 / 102 / 143 |
| Average | 60% | 80% | half | 2 | T1 / T2 + Drone / T3 + Wing1 + Drone | 78 / 166 / 277 |
| Expert | 75% | 85% | all | 3 | T1 / T2 + Wing1 + Drone / T4 + Wing1 + 2 Drones | 98 / 264 / 493 |

| Boss | Visual | Colliders (radius @ offset) | Hull capsules (contact) | HP | Fight target nov / avg / exp | Timeout |
|---|---|---|---|---|---|---|
| Sentinel (S2) | 130×90 | Boss core r26 @ (0,0); wings r16 @ (±50, +8) | (−20,−4)–(20,−4) r 28 | Core 1,800; wings 250 each | 18 / 12 / 8 s | 20 s (escapes) |
| Sentinel Mk II (S3) | 130×90 | as above | as above | Core 3,000; wings 400 each | 21 / 12 / 7 s | 20 s |
| Warden (S1) | 220×120; P2 arms 560×16 | Boss core r30 @ (0,0); pods r20 @ (±80, +12) | (−66,−4)–(66,−4) r 38; P2 arms (±60,0)–(±280,0) r 8 | P1 1,500 / P2 1,700; pods 250 each; 3,700 total | 58 / 44 / 36 s | 120 s |
| Crucible (S2) | 260×180 | Boss core r34 @ (0,0); ladle arms r24 @ (±110, +40) | (−60,−10)–(60,−10) r 50 | P1 3,000 / P2 3,400 / P3 2,800; arms 500 each; 10,200 total | 94 / 60 / 40 s | 150 s |
| Megalith (S3, final) | 380×300 | Boss core r40 @ (0,0); pylons r22 @ (±150, +10); cannons r22 @ (±70, +100) | Circle r 104 @ (0,0); pylon shafts (±150,−24)–(±150,44) r 10 | P1 5,600 / P2 6,800 / P3 5,600; 4 parts × 700; 20,800 total | 137 / 78 / 51 s (incl. Overload) | 210 s |

The average fight targets (44 / 60 / 78 s) are the boss-time pars used by the tally and rank.

### 10.1 Sentinel (mid-boss, S2 and S3) — "the toll gate"

- **Station:** y 170. **Movement:** x = 300 + 110·sin(0.6t) (period 10.5 s, independent of the
  pattern loop).
- **Loop (6.0 s):**

| t | Pattern | Emitter | Definition | Telegraph | Bullets |
|---|---|---|---|---|---|
| 0.0 | Crossfire | wings | Wings alternate 3-Pellet aimed bursts (0.08 s apart, 220 px/s) at 0.3, 0.8, 1.3, 1.8 | 0.3 s wing flash | 12 |
| 2.3 | Bloom | boss core | 16-Orb ring at 130 px/s at 2.8 (Mk II: 24), and a second ring at 3.1 rotated half a step. Gap at 250 px: 88 px (Mk II 55) | 0.5 s | 32 / 48 |
| 3.6 | Wing Sweep | wings | Each wing sweeps a 7-Pellet arc across 70° in 0.7 s (4.0–4.7), 200 px/s | 0.4 s | 14 |
| 4.7 | rest | | | | |

- Mid-bosses are exempt from §8 rule 12 (a 12 s fight).
- **Kill:** 12-tick hitstop; auto-cancel; 20,000 / 30,000 score; the 150 / 200 bounty is
  vacuumed.
- **Escape:** at 20 s it leaves upward at 200 px/s.

Purpose: a mid-sector DPS check of the shop-1 build, and a cancel feast.

### 10.2 Warden (S1) — "the gatekeeper"

**P1 (1,500 HP).** Station y 150; x = 300 + 90·sin(0.35t). Loop 8.0 s, ≈ 81 bullets:

| t | Pattern | Emitter | Definition | Telegraph | Bullets |
|---|---|---|---|---|---|
| 0.0 | Gate Fan | boss core | 7-Pellet **odd** aimed fan, 12° steps, 200 px/s, volleys at 0.5, 0.75, 1.0 | 0.5 s: iris glow and 7 ghost lines | 21 |
| 1.6 | Pod Crossfire | pods | L, R, L, R pod streams at 2.0, 2.6, 3.2, 3.8: 5 Needles each, 0.1 s apart, 260 px/s, aim locked at the stream's first Needle | 0.4 s pod flash | 20 |
| 4.4 | Halo Ring | boss core | Rings of 20 Orbs at 120 px/s at 5.0 and 5.6, the second rotated 9°. Gap 84 px at 300 px | 0.6 s: ring of dots | 40 |
| 6.2 | rest | | | | |

**P2 (1,700 HP).** The arms unfold during the transition. Station y 150. Movement: holds x 300
for loop t ∈ [0, 3.0); then x = 300 + 120·sin(0.785·(t − 3.0)) for t ∈ [3.0, 11.0) (one full
period, so the loop joins smoothly). Loop 11.0 s, ≈ 162 bullets:

| t | Pattern | Emitter | Definition | Telegraph | Bullets |
|---|---|---|---|---|---|
| 0.0 | **Shutter Wall** | arms | 3 rows of Orbs at 120 px/s, emitted at y 170 at 0.5, 1.5 and 2.5 (rows A, B, A). Row A: x = 14 + 22i (27 Orbs); row B: x = 25 + 22i (26 Orbs). Each row removes 3 adjacent Orbs centred on index m: a 78 px clear gap (72 px player-core window). Every other window is a 6 px squeeze. Gap index m per row: even loops A6 → B17 → A6 (x 146 → 399 → 146); odd loops A20 → B9 → A20 (x 454 → 223 → 454) | 0.5 s gap bracket on the arm, then each next row's bracket 0.5 s before it fires | 71 |
| 4.5 | Twin Spiral | boss core | 2 arms, 1 Pellet per arm every 0.1 s, rotating 140°/s, 170 px/s, 5.1–8.1; one Gate Fan volley at 6.6 | 0.6 s | 67 |
| 8.6 | Pod Sweep (pods alive) | pods | Each pod fires 2 sweeping arcs of 6 Pellets across 60° (9.0 and 9.3), 200 px/s | 0.4 s | 24 |
| 9.6 | rest | | | | |

- **Shutter Wall lesson (§8 rule 12):** consecutive gaps are 231–253 px apart and rows arrive 1.0 s
  apart. Leaving one 72 px window and reaching the next takes 159–181 px of travel in the 0.87 s
  between the rows' passes: 183–208 px/s, beyond focus (140) and well within normal speed (300).
  An expert can instead squeeze through a 6 px window and take two grazes.
- **Defeat:** 24-tick hitstop; a 2.5 s explosion chain of 6 blasts; 50,000 score.

### 10.3 Crucible (S2) — "the smelter"

**P1 (3,000 HP).** Station y 170; x = 300 + 60·sin(0.3t). Loop 9.0 s, ≈ 100 bullets:

| t | Pattern | Emitter | Definition | Telegraph | Bullets |
|---|---|---|---|---|---|
| 0.0 | Slag Pour | arms | 0.6–3.0: each arm drops 1 Orb every 0.12 s (20 per arm). Stratified vx: bullet k uses vx = −60 + 120·(σ(k) + u)/20, σ(k) = 7k mod 20, u ∈ [0.2, 0.8] from `Game.rng`. vy starts at 120, +40 px/s² up to 220 | 0.6 s arm tilt | 40 |
| 3.4 | Ladle Toss | arms | At 3.9 and 4.15, each arm throws an aimed Heavy at 130 px/s. Each bursts into a ring of 8 Pellets at 180 px/s after 1.0 s, or when within 160 px of the player core (`BulletBurst`) | 0.5 s | 36 |
| 5.8 | Furnace Fan | boss core | 8-Pellet **even** fan straddling the player core, 10° steps, 210 px/s, volleys at 6.3, 6.6, 6.9. Centre gap 46 px at 300 px. Lesson: stay still | 0.5 s | 24 |
| 7.2 | rest | | | | |

**P2 (3,400 HP).** The Crucible holds at (300, 170). Loop 12.0 s, ≈ 72 bullets plus the Risers' ≤ 9:

| t | Pattern | Emitter | Definition | Telegraph | Bullets |
|---|---|---|---|---|---|
| 0.0 | Pincer Pour | arms + boss core | 0.8–3.8: both arms fire vertical beams (width 36) while sliding from ±110 to ±70; the lane between them narrows from 184 to 104 px clear. Aimed 3-Needle streams (0.15 s apart, 280 px/s) at 1.2, 2.0, 2.8, 3.6 run down the lane. Outside the beams, each arm pours Orbs outward (1 per 0.15 s, stratified vx 20–90 px/s away from centre, vy 120). Inside the lane is the greed position (boss core DPS); outside is graze food with no boss core DPS | 0.8 s beam lines with inward arrows | 52 |
| 4.3 | Riser Drop | hatches | 3 Risers (S2 profile) from B At(100,300,500); chevrons at 4.3, entry at 5.5. They are regular enemies (score, credits, chain) | 1.2 s edge warning + 0.6 s hatch glow | ≤ 9 |
| 5.8 | Rivet Stream | boss core | Aimed streams of 5 Needles (0.07 s apart, 300 px/s) at 6.1, 6.7, 7.3, 7.9; aim locked per stream | 0.3 s per stream | 20 |
| 8.6 | **Slag Column** | boss core | A 300 px pillar locked to the player core's x at 8.6; active 9.6–10.2 | 1.0 s | 0 |
| 10.2 | rest | | | | |

**P3 (2,800 HP).** Surviving arms break off harmlessly and give no bonus. Station y 190;
x = 300 + 140·sin(0.45t). Loop 12.0 s, ≈ 151 bullets:

| t | Pattern | Emitter | Definition | Telegraph | Bullets |
|---|---|---|---|---|---|
| 0.0 | Meltdown Rings | boss core | Rings of 20 Orbs at 0.5, 1.2, 1.9, 2.6, 3.3, alternating ±9°, 130 px/s. Gap 68 px at 250 px. The Megablast moment | 0.5 s | 100 |
| 4.3 | Furnace Fan + Rivet Stream | boss core | Fan volleys at 4.8, 5.1, 5.4; streams at 6.0, 6.6 | as above | 34 |
| 7.0 | **Slag Column** | boss core | Locked at 7.0; active 8.0–8.6 | 1.0 s | 0 |
| 8.8 | Core Slag | boss core | Slag Pour from the boss core, 9.4–11.4 (stratified as P1) | 0.6 s | 17 |
| 11.4 | rest | | | | |

- **Slag Column lesson (§8 rule 12):** the player core must travel 153 px in 1.0 s (153 px/s);
  focus covers 140.
- **Defeat:** 30-tick hitstop; 3.0 s explosion chain; 80,000 score.

### 10.4 Megalith (S3, final) — "the heart of the Core"

**P1 (5,600 HP).** Station y 150; x = 300 + 80·sin(0.25t). Parts fire only in P1; in P2 and P3
they are inert targets that still pay their bonus. Loop 9.0 s, ≈ 168 bullets:

| t | Pattern | Emitter | Definition | Telegraph | Bullets |
|---|---|---|---|---|---|
| 0.0 | Lattice | pylons | Rows every 0.3 s from 0.5 to 3.2 (10 per pylon): 6 Pellets at the pylon's x ±20, ±60, ±100, 170 px/s; each row shifts 20 px the other way (zigzag). Gaps 34 px clear; following the zigzag needs 67 px/s of sideways movement (focus). The ~94 px lattice-free lane under the boss core is the greed lane, where Lance and Core Fan aim converge | 0.5 s pylon glow + first row ghosted | 120 |
| 1.0 | Lance | cannons | Alternating cannons every 0.5 s from 1.0 to 3.5: aimed 3-Needle triples (±6°, 300 px/s) | 0.35 s | 18 |
| 4.5 | Core Fan | boss core | 9-Pellet **odd** aimed fan, 10° steps, 190 px/s, at 5.0 and 5.4 | 0.5 s | 18 |
| 6.0 | Lance | cannons | 4 triples, 6.0–7.5 | 0.35 s | 12 |
| 8.0 | rest | | | | |

**P2 (6,800 HP).** Same station and movement. Loop 12.0 s, ≈ 162 bullets plus Risers:

| t | Pattern | Emitter | Definition | Telegraph | Bullets |
|---|---|---|---|---|---|
| 0.0 | Eclipse | boss core | 2 counter-rotating 3-arm spirals (±90°/s), emitting every 0.15 s, 0.6–4.2, Pellets at 160 px/s | 0.6 s | 144 |
| 4.8 | **Meridian Pillars** | boss core | 3 pillars (width 300), each locked to the player core's x at its own telegraph start: locks at 4.8, 6.4, 8.0; active 5.8, 7.4, 9.0 (0.6 s each). Core Fan volleys at 6.6 and 8.2 | 1.0 s each | 18 |
| 10.0 | Rear Guard (odd loops) | hatches | 3 S3 Risers from B At(100,300,500), with the usual chevrons | 1.2 s edge warning | ≤ 18 |

**P3 (5,600 HP).** The Megalith descends to y 210 during the transition and cracks.
x = 300 + 100·sin(0.35t). Loop 12.0 s, ≈ 305 bullets:

| t | Pattern | Emitter | Definition | Telegraph | Bullets |
|---|---|---|---|---|---|
| 0.0 | Collapse | boss core | 30-Orb rings at 0.5, 1.3, 2.1, 2.9, 3.7, alternating offsets, 140 px/s (gap 42 px at 250 px); aimed 5-Needle streams (0.08 s apart, 300 px/s) at 1.0, 2.2, 3.4 | 0.5 s | 165 |
| 5.0 | **Meridian Pillar** | boss core | One pillar, locked at 5.0, active 6.0–6.6 | 1.0 s | 0 |
| 7.0 | Core Lattice | boss core | Rows every 0.3 s, 7.5–10.2: 14 Pellets at x = 40 + 40i, zigzag ±20, 170 px/s (34 px gaps, labelled lattice) | 0.5 s | 140 |
| 10.5 | rest | | | | |

**Overload** (once, when P3 HP falls to 20% = 1,120):
1. Auto-cancel (1-credit shards); the boss core becomes invulnerable; it holds still.
2. 1.0 s telegraph: "OVERLOAD" banner and a 6-second countdown (`Overload{boss}`).
3. 6.0 s survival: a rotating 4-arm spiral (1 Pellet per arm every 0.1 s, 120°/s, 170 px/s) plus a
   24-Orb ring every 1.0 s at 140 px/s (gap 55 px at 250 px). 384 bullets; peak ~176 on screen.
   The best cash-out in the game.
4. Then the boss core is exposed for the final 1,120 HP and the P3 loop resumes from t = 0 with
   every fire interval ×1.5 (the boss is spent).

- **Meridian lesson (§8 rule 12):** each pillar demands 153 px of travel within 1.0 s.
- **Defeat:** 36-tick hitstop; 4.0 s explosion chain with white-out; 150,000 score; vacuum; then
  the Victory tally.

---

## 11. Scoring

| Item | Score | Multiplied? |
|---|---|---|
| Kills | Per-kind value (§7.1) | Yes |
| Graze | 20 | Yes |
| Bullet cancelled by a Megablast | 50 | Yes |
| Boss or mid-boss part destroyed | 5,000 | Yes |
| Mid-boss | 20,000 (S2) / 30,000 (S3) | No |
| Boss defeat | Warden 50,000 · Crucible 80,000 · Megalith 150,000 | No |
| Charge overflow | 5 per unit | No |

**Sector tally** (lines appear 0.35 s apart; not multiplied):

| Line | Bonus |
|---|---|
| Enemies destroyed | `kill_ratio × 20,000 × sector` (kill_ratio ∈ [0, 1]) |
| Max chain | best × 200 |
| Grazes | count × 50 |
| Bullets cancelled (all causes) | count × 20 |
| Boss time | max(0, average target − t) × 2,000 (targets 44 / 60 / 78 s) |
| No-Miss (no life lost) | 30,000 × sector |
| Untouched (no hull hit) | +50,000 × sector |
| Sector rank | Letter (below) |

**Rank** (0–100 points; pars are the **average** targets of §13):
- Kills: 30 × kill_ratio.
- Hull: max(0, 30 − 10 × hull hits).
- Chain: 15 × min(1, best / par), par 40 / 60 / 80.
- Greed: 15 × min(1, credits earned / par), par 1,190 / 2,160 / 2,990.
- Boss time: 10 × min(1, average target / t).
- Letters: **S** ≥ 90, **A** ≥ 75, **B** ≥ 60, **C** ≥ 40, **D** below 40. Typical: novice ~42 (C),
  average ~66 (B), expert ~89–99 (A/S).
- The run rank is the mean over sectors, counting a sector not reached as 0.

**Final tally (Victory):** sector tallies + lives remaining × 50,000 + leftover credits × 50.

**Extra ships:** at **100,000**, **250,000**, **400,000**, **600,000** and **800,000** points.
The accessibility pass added the 100k, 600k and 800k extends; before it there were only 250k and
400k (the second was 700,000 until the QA balance pass measured the average bot at ~315k after S2
and ~370k midway through S3, see `PLAYTEST_REPORT.md`). At 7 lives, an extend gives 50,000
instead.

**Expected totals (cleared runs).** Assuming a mean chain multiplier of 2.0 / 2.0 / 2.2 per
sector for the average player and 3.0 / 3.3 / 3.5 for the expert: average ≈ 175k + 324k + 523k +
final bonus 215k ≈ **1.24 M**; expert ≈ 361k + 716k + 1,121k + 406k ≈ **2.6 M**.

**High score:**
- The sim exposes `pub high_score: u32`, which `main.rs` seeds at startup. The sim raises it live
  and emits `NewHighScore` the first time a run beats it.
- At GameOver and Victory the sim emits `RunEnded { score, new_high }`. `main.rs` writes a small
  text file (high score and volume, decimal) to the platform data directory.
- Attract runs never touch the high score.

---

## 12. Game flow / state machine

```
Title ──idle 20 s──► Attract ──any real key / 45 s──► Title
Title ──START──► SectorIntro(1) ─► Playing{Waves ─► [MidBossGate ─► MidBossWarning ─► MidBoss] ─► Waves
   ─► BossGate ─► BossWarning(+entrance) ─► Boss ─► BossDefeated}
   ─► SectorClear(tally) ─► Shop (S1,S2) ─LAUNCH─► SectorIntro(n+1) ...   SectorClear(3) ─► Victory ─► Title
Playing/SectorIntro ─Pause─► Paused{RESUME | VOLUME | RESTART RUN | QUIT TO TITLE}
Playing ─lives 0─► GameOver{RETRY | TITLE}
```

| State | Duration / exit | Notes |
|---|---|---|
| Title | Until START; QUIT emits `QuitRequested` | Logo, high score, menu START / VOLUME / QUIT. 20 s idle → Attract |
| Attract | ≤ 45 s | A **recorded-input replay** of seed `0xA77AC7` (≈ 11 KB asset made offline by the Tools autopilot). Any real key → Title. No score or high-score events |
| SectorIntro | 2.5 s | Reset as in §9.1. Fly-in 0–0.75 s; title card "SECTOR n — NAME"; controls card in S1; scrolling starts at 0 s |
| Playing::Waves | Until a gate | |
| MidBossGate / BossGate | ≤ 3 s / ≤ 5 s | Leftovers flee or retract; chain frozen |
| MidBossWarning / BossWarning | 2.0 s / 3.0 s | WARNING overlaid on the entrance; boss invulnerable and silent |
| MidBoss / Boss | Until defeat or timeout | |
| BossDefeated | Explosion chain (2.5 / 3.0 / 4.0 s) + 1.0 s, and until no pickups remain | Player invulnerable; vacuum |
| SectorClear | Tally lines + 3.0 s, or Confirm after 1.0 s | |
| Shop | Until LAUNCH | 0.6 s input lockout; cursor on the top item (§6.4) |
| Paused | Until RESUME / Back / Pause | Available in SectorIntro and all Playing sub-states. The sim is frozen |
| GameOver | 2.0 s sequence (sim frozen, fade), then menu | RETRY starts a new run. Back does nothing here |
| Victory | Tally plus Confirm (accepted after 1.0 s, as in SectorClear: Fire is also Confirm) | → Title |

**Restart without relaunching:** `Game::new_run(seed)` resets all run state and keeps
`high_score` and `volume`. The seed for Title, Retry and Restart is
`base_seed ^ (run_index · 0x9E3779B97F4A7C15)`. Headless tools pass an explicit seed.

---

## 13. Difficulty curve & balance targets (measured with the autopilot)

**Skill models** (Tools Engineer). Each bot run takes `BotConfig{seed, skill}`; the bot's reaction
jitter and decision noise come from its own RNG, seeded by `BotConfig.seed` and kept apart from
`Game.rng`. S1 contains no in-sim randomness, so rates are measured over 200 `BotConfig` seeds.

| Skill | Reaction | Focus use | Boss uptime | Graze seeking | Megablast policy | Collection line | Shop policy |
|---|---|---|---|---|---|---|---|
| Novice | 250 ms | ~50% of boss time | 45% | No | Panic only (bullet < 40 px), or the hint | No | Cannon first, then Repair |
| Average | 150 ms | ~80% of boss time; Loom fans | 60% | Opportunistic | Panic, or ≥ 40 bullets on screen | Sometimes | Balanced (§6.5) |
| Expert | 80 ms | ~85% of boss time; situational | 75% | Yes | Holds for density peaks | Yes | Plays to the encounters |

| Metric | Novice | Average | Expert |
|---|---|---|---|
| Reach S1 boss / clear S1 | 85% / 60% | 98% / 92% | 100% / 100% |
| Clear S2 | 25% | 70% | 98% |
| Full clear (Victory) | 5–10% | 35–45% | 85%+ |
| Hull hits per sector (S1/S2/S3) | 6 / 8 / 10 | 3 / 5 / 6 | ≤1 / ≤2 / ≤3 |
| Warden / Crucible / Megalith fight (s) | 50–70 / 80–110 / 120–160 | 40–50 / 52–68 / 68–88 | 32–40 / 35–45 / 45–58 |
| Sentinel / Mk II killed before escape | 55% / 40% | 90% / 90% | 100% / 100% |
| Credits earned S1 / S2 / S3 (±15%) | 740 / 1,260 / 1,670 | 1,190 / 2,160 / 2,990 | 1,880 / 3,500 / 5,070 |
| Seconds per Megablast stock (S1/S2/S3) | ~67 / 66 / 72 | ~37 / 33 / 33 | ~21 / 19 / 17 |
| Megablasts used per sector | 2 / 3 / 3 | 5 / 6 / 7 | 7 / 9 / 11 |
| Grazes per sector | 40 / 70 / 120 | 110 / 200 / 330 | 260 / 450 / 800 |
| Best chain per sector (max 137 / 216 / 257) | 15 / 25 / 30 | 40 / 60 / 80 | 110 / 160 / 190 (≤ 80% of max) |
| Sector length, intro to end of tally | 3:16 / 4:17 / 5:09 | **3:01 / 3:37 / 4:01** | 2:54 / 3:14 / 3:29 |
| Final score (cleared runs) | — | 1.0–1.4 M | 2.2–3.0 M |

**Hull budget check (average):** 3 + 5 + 6 = 14 hits per run, against 15 (3 ships × 5) + 5 per
extend reached + ~2 Repairs, plus regeneration (accessibility pass; it was 9 + 3 + 3 + 2 = 17
with a 3-segment hull). Hull-hit targets are medians among runs that reach
the sector.

**Run length (average):** S1 = 125 s of waves + 2 gate + 3 WARNING/entrance + 44 fight + 3.5
defeat + 4 tally = 3:01. S2 adds the Sentinel (~16 s). Total **10:39 of play**, about 11:40 with
two shops: inside REDESIGN's 10–12 minutes.

**Global invariants (fail the build if violated):**

| Invariant | Target |
|---|---|
| Bullets on screen | Within §8's budgets; the 300 cap is never reached |
| Sector length (average bot) | 3:01 / 3:37 / 4:01 ± 15% |
| AFK bot (holds fire, never moves) | Game over in S1 (deterministic: one run is the test) |
| Must be 0 | Bullets fired by an emitter not fully on screen; enemies alive off screen > 12 s; credits lost at a vacuum; enemies spawned in the first 1 s of a sector; regular first volleys delayed > 2 s by the 96 px rule (a wave-placement bug) |
| Anti-telefrag skips | ≤ 0.5% of bullets fired |
| Hover test | A bot hovering 40–100 px from any boss emitter receives no more than 10% fewer bullets per second than a bot at 300 px |
| Peak density | In every Bulwark Peak, the average bot sees ≥ 50% of the Peak budget at least once |
| Solvability | §8 rule 10 holds for every wave and boss phase; rule 12 holds for every P2+ boss phase |
| Determinism | Same binary, seed and input → identical state hash over a full run. Two `BotConfig` seeds diverge. The attract replay is identical on every supported platform (`src/game` uses the `libm` crate for sin/cos/atan2 and a pinned PRNG, e.g. `rand_pcg::Pcg64Mcg`) |

---

## 14. Simulation → Render/Audio contract

The sim exposes read-only public state. Moving entities keep `prev_x/prev_y` (bullets and shots
are extrapolated from velocity instead, per ART §7.12). All timers are in ticks unless named `_s`.

| Owner | Public fields |
|---|---|
| `Game` | `state: GameState` (with sub-state); `state_ticks`; `world_ticks: u64` (advances only on unpaused, non-hitstop ticks); `sector: u8`; `sector_name`; `scroll_y`; `scroll_speed`; `bg_scroll_y` (keeps moving during holds, at 15 px/s); `hitstop: u8`; `score`; `high_score`; `credits`; `lives`; `pace: Pace`; `hint: Option<Hint>` (Focus / Megablast / Graze / CollectLine / RearWarning / PowerCore); `controls_card: bool`; `collect_line_y: Option<f32>` (Some(260) while chips exist and the player core is at y ≤ 380); `edge_warnings: Vec<EdgeWarning{edge, offset, ticks_left, duration, kind}>`; `menu: Option<MenuView{kind, items, cursor, confirm_prompt}>`; `tally: Option<Tally>`; `seed`; `attract: bool`; `volume: u8` |
| `Player` | `x, y, prev_x, prev_y`; `alive`; `focus`; `firing`; `fly_in: bool`; `hull`, `max_hull`; `invuln`; `invuln_cause` (Hit / Respawn / Megablast / Intro); `respawn_ticks`; `core_radius` (3) |
| `Loadout` | `cannon_tier`, `wing_lv`, `tail_lv`, `magnet_lv`, `capacitor_lv`, `drones_owned` |
| `drones: Vec<Drone>` | `x, y, prev_x, prev_y`, `integrity`, `max_integrity`, `wrecked`, `shielding` (true in focus formation), `hit_flash` |
| `Megablast` | `meter`, `stock_cost`, `stocks`, `capacity`, `full: bool`, `shockwave: Option<{x, y, radius, prev_radius, ticks}>` |
| `Chain` | `count`, `multiplier`, `timer`, `window`, `best`, `frozen` |
| `enemies: Vec<Enemy>` | `id`, `kind`, `x, y, prev_x, prev_y`, `radius`, `hp`, `max_hp`, `hit_flash`, `facing` (rad: Bastion barrel, Lancer nose), `on_screen`, `telegraph: Option<Telegraph>` |
| `Telegraph` | `ticks`, `duration`, `shape: TelegraphShape` = `AimLine{angle}` \| `Fan{angle, step, count}` \| `Ring{count, angle0}` \| `Gap{x, w}` \| `Beam{x0, y0, angle, w}` \| `Rows{x0, pitch, count, zig}` \| `Glow` \| `Flash` |
| `enemy_bullets: Vec<Bullet>` | `kind` (Pellet / Needle / Orb / Heavy), `x, y, vx, vy`, `radius`, `grazed`, `age` |
| `beams: Vec<Beam>` | `id`, `kind` (Line / Pillar), `x0, y0, angle, length, width`, `state` (Telegraph / Active / Fading), `ticks`, `duration` |
| `player_shots: Vec<Shot>` | `weapon` (Cannon / Wing / Tail / Drone), `x, y, vx, vy`, `radius`, `focus` |
| `pickups: Vec<Pickup>` | `kind` (Chip1 / Chip5 / Shard / PowerCore), `x, y, prev_x, prev_y`, `value`, `homing`, `ticks_left` |
| `boss: Option<Boss>` (Sentinels included) | `kind`, `x, y, prev_x, prev_y`, `phase`, `phase_count`, `phase_hp`, `phase_max_hp`, `invulnerable`, `overload: Option<u16>` (ticks left), `pattern: PatternId`, `loop_ticks`, `telegraph`, `timeout_ticks_left`, `hull: Vec<Capsule>`, `parts: Vec<Part{id, kind, x, y, prev_x, prev_y, radius, hp, max_hp, alive, hit_flash, telegraph}>`, `entrance_progress` (0–1), `defeat_progress` (0–1) |
| `Tally` | `lines: Vec<(TallyLine, value, bonus)>`, `revealed`, `rank`, `total` |
| `ShopView` | `items: [ItemView{item, level, max_level, price: Option<u32>, affordable, owned, sell_value}]`, `cursor`, `sell_hold` (0–1), `lockout_ticks` |

**Engine caps:** enemies 64; enemy bullets 300; player shots 256; pickups 400; beams 8. The
renderer's instance buffer must hold ≥ 1,024 entity quads plus particles (v1: 512).

**Tick order** (`tick_playing`):
1. Latch input edges. If `hitstop > 0`: decrement and return (only latching happens).
2. Scroll (unless held).
3. Player: fly-in, move, clamp, timers.
4. A latched Megablast press starts an 8-tick hitstop; the shockwave starts on the next tick.
5. Weapons fire.
6. Player shots advance and cull.
7. Enemies and boss: move, telegraphs, fire (fire is frozen while a shockwave is active).
8. Enemy bullets and beams advance and cull.
9. Pickups advance.
10. Scheduler: spawns, edge warnings.
11. Shockwave expands, cancels and damages.
12. Collisions: shots → nearest enemy or boss collider; then, for each bullet, **drone absorb →
    player core hit → graze**; then body contact.
13. Pickup collection.
14. Chain timer, meters, extends.
15. State transitions.

- **Hitstop** freezes everything except input latching; invulnerability, Megablast and chain
  timers do not count down. A new hitstop takes `max(remaining, new)`. Render draws with
  alpha = 1 during hitstop.

### 14.1 GameEvent list (replaces `events.rs`; every audible or visible moment has one)

| Event | Payload | When it fires |
|---|---|---|
| `ShotFired` | `weapon, x, y` | Once per volley per weapon (≤ 48/s; muzzle flashes) |
| `FiringChanged` | `on` | Fire starts or stops (looped fire sound) |
| `EnemySpawned` | `id, kind, x, y, edge` | On spawn |
| `EdgeWarning` | `edge, offset, kind, duration` | Edge chevron starts |
| `EnemyTelegraph` | `id, kind, x, y, shape, duration` | A telegraph starts |
| `EnemyFired` | `id, kind, x, y, bullets: u16, bullet: BulletKind` | One per emission, at most 1 per 6 ticks per emitter (counts aggregated) |
| `BulletBurst` | `x, y, count` | A Heavy bursts |
| `BeamStarted` / `BeamEnded` | `id, kind, x, w` / `id` | A beam or pillar goes active / ends |
| `EnemyDamaged` | `id, kind, x, y` | Damaged but alive; at most once per 6 ticks per enemy |
| `EnemyDied` | `id, kind, x, y, credit_value, score, cause` (Shot / Megablast / Contact) | On death |
| `EnemyEscaped` | `id, kind` | Culled, fled or retracted without being killed |
| `PlayerHit` | `x, y, hull_left` | Hull segment lost |
| `PlayerDied` | `x, y, lives_left` | Last segment lost |
| `PlayerRespawned` | `x, y` | Fly-in starts, when lives remain |
| `FocusChanged` | `on` | Focus toggled |
| `Graze` | `x, y, total` | Each graze |
| `MegablastReady` | `stocks` | A stock fills |
| `MegablastFired` | `x, y, stocks_left` | Detonation |
| `MegablastEnded` | — | The shockwave finishes |
| `BulletsCancelled` | `count, cause` (Megablast / PhaseBreak / Overload / BossDefeat / MidBossDefeat / PlayerHit / Death), `credits` | Any cancel |
| `ChainMilestone` | `count, multiplier` | At 10, 25, 50, 100, then +100 |
| `ChainBroken` | `count, cause` (Timeout / Hit / Death) | Chain count > 0 lost |
| `Hitstop` | `ticks` | Any hitstop starts |
| `DroneHit` | `idx, integrity_left` | A drone absorbs a bullet |
| `DroneLost` | `idx, x, y, cause` (Destroyed / PlayerDied) | Wrecked, or lost with the ship |
| `DroneRebuilt` | `idx` | A wrecked drone returns at SectorIntro |
| `PowerCoreDropped` | `x, y, tier` | On death at tier ≥ 2 |
| `PowerCoreRecovered` | `tier` | Collected |
| `PowerCoreExpired` | `x, y` | Lifetime ended, or replaced |
| `CreditCollected` | `value, x, y` | Summed per tick; x, y = the ship |
| `CollectLineTriggered` | `chips` | The player core crosses above y 260 with chips on screen |
| `Extend` | `lives` | Score threshold reached |
| `PaceChanged` | `pace` | A wave with a new `Pace` triggers (music hint) |
| `HintShown` | `hint` | A hint appears |
| `BossWarning` | `boss` | WARNING + entrance starts (Sentinel included) |
| `BossEngaged` | `boss` | Entrance ends; music switches to the boss theme |
| `BossPattern` | `boss, pattern` | A pattern telegraph starts |
| `BossDamaged` | `boss, part: Option<PartId>, x, y` | At most once per 6 ticks per collider (stops the v1 constant shake) |
| `BossPartDestroyed` | `boss, part, x, y` | A part dies |
| `BossPhaseChanged` | `boss, phase` | A phase breaks |
| `Overload` | `boss` | Overload telegraph starts (banner) |
| `BossExplosion` | `x, y, size` | Each blast in the chain |
| `BossDefeated` | `boss, x, y, time_s` | Boss core HP reaches 0 |
| `BossTimeout` | `boss` | Retreat or escape |
| `SectorStarted` | `sector` | SectorIntro begins |
| `SectorCleared` | `sector` | The tally begins |
| `TallyLine` | `line, value, bonus` | Each line revealed |
| `TallyDone` | `rank, total` | Last line |
| `StateChanged` | `from, to` | Every top-level transition (music state machine) |
| `MenuMoved` | `menu, index` | Cursor move, Shop included (`menu = Shop`) |
| `MenuConfirmed` | `menu, index` | Selection |
| `MenuBack` | `menu` | Back or cancel |
| `VolumeChanged` | `level` | VOLUME adjusted |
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
`BossPatternChanged` (now `BossPattern`). The draft's `BossSpawned` is folded into `BossWarning`
(the entrance now runs under the WARNING), and `ShopCursorMoved` into `MenuMoved`.


### 14.2 Contract additions requested by Art (director-approved, additive)

Approved from ART_DIRECTION.md §9.2. Implement with the step that owns the data;
all are additive to the frozen contract.

| # | Addition | Owner step |
|---|---|---|
| 1 | Tick-stamped events: the frame loop collects `Vec<(u64, GameEvent)>` stamped with `world_ticks` | 0–2 |
| 2 | `Game.world_ticks: u64`, advancing only on unpaused, non-hitstop ticks | 0–2 |
| 3 | `BulletsCancelled` carries `positions: Vec<(f32, f32, BulletKind)>` (≤ 300) for cancel pops | 6 |
| 4 | `Pickup` exposes `id, age, vx, vy, prev_x, prev_y, from: Option<BulletKind>` | 6 / 10 |
| 5 | `prev_x/prev_y` on `Boss`, `Part` and `Drone`; `Beam` exposes its previous `x0, y0, angle` | 4 / 8 / 12 |
| 6 | `Enemy.age` (ticks since spawn) | 7 |
| 7 | `EnemyDied.facing` (radians) to orient the vector shatter | 7 |
| 8 | `telegraph_prims: Vec<TelegraphPrim { kind: Line \| Tick \| Bracket \| Arc, a, b, progress }>` in world coordinates, emitted by the pattern code (geometry only; styling stays in render; the fairness tests assert on the same data) | 7–8 |
| 9 | The Heavy's fuse and 160 px burst distance as `pub const`s | 8 |
| 10 | `hint: Option<(Hint, u32 ticks)>`, cleared when the hinted action is performed | 13 |
| 11 | `Player.bank_ticks: i8` in [−10, 10], stepping by 1 per tick toward the held horizontal direction (toward 0 when none) | 3 |
| 12 | Game Over cursor starts on RETRY; after RESUME the sim stays frozen for 48 ticks (0.4 s) while the scrim fades | 2 |
| 13 | Menu item "EFFECTS: FULL / REDUCED" in Title and Pause, exposed in `MenuView` and readable by render (env `MEGABLAST_REDUCE_MOTION=1` forces REDUCED) | 2 |

(The Sapper fuse request is dropped: the Sapper was cut.)

---

## 15. Implementation order (each step leaves the build green)

| # | Increment | Tests to add |
|---|---|---|
| 0 | **Freeze the §14 types:** new `GameEvent` enum, view structs, `Telegraph` shapes, `Telemetry` counters (§13), with stub emission. Render, Audio and Tools can then work in their own worktrees | Types compile; exhaustive-match test over `GameEvent` |
| 1 | **v1 fixes on the old content:** reset `scroll_y` and clear the arena per level; cull enemies and shots on all axes; enemy lifetime; boss-defeat delay with vacuum; `PlayerRespawned` not sent on the final death | Level 2 spawns 0 enemies on tick 1; no shot or enemy beyond the margin after 60 s with side shots; a boss drop is collected before the Shop |
| 2 | **Input and state machine:** new `Input`, one `prev_input` mask, all states, Paused menu with VOLUME, GameOver/Victory menus, `new_run`, shop lockout | A held or mashed fire button doesn't buy in the Shop; restart from every state; pause freezes every timer |
| 3 | **Player core:** hull, 3 px player core, focus speed, fly-in, invulnerability causes, death and respawn, lives, top clamp, Power Core | Three hits kill; bullets pass through during invulnerability; core recovery restores one tier; one core at a time |
| 4 | **Weapons:** tier table, focus rule, wing and tail guns, positioned drones, shield and integrity | §3.5 to ±1% on the defined dummies over 1,200 ticks after first impact; drones absorb only in focus and never while invulnerable; wrecked drones return at SectorIntro; drones are lost on death |
| 5 | **Graze, chain and score** | Graze once per bullet, 0 during invulnerability, graze-and-hit order; multiplier steps at 9→10, 24→25, 49→50, 99→100; window 480 ticks, frozen during hitstop, pause, gates and transitions; credits never multiplied |
| 6 | **Megablast** with the Shard and Chip pickup kinds | From each corner the radius reaches 1,000 at tick 96 and cancels 100% of bullets; shards = 2 × cancelled; shockwave kills give 0 charge; lethal to every non-Bulwark kind in every sector; death sets stocks to 1 |
| 7 | **Roster refactor** with `Path` and `Formation` movement: per-kind data, state enums, telegraphs, on-screen fire rule, first-volley rule, radii | Property test: no bullet from an emitter that is not fully on screen; no regular first volley within 96 px; anti-telefrag skip at 24 px |
| 8 | **Bullet kinds and the 9 pattern primitives** (Fan, Ring, Stream, Spiral, Rows, Pour, Beam/Pillar, Heavy, Spawn), capsule collision in `collide.rs` | `pattern_min_gap(def, r)` for every pattern constant; walls are closed except the gap (≤ 6 px squeezes); rings and fans per §8 rule 5 |
| 9 | **Wave model and scheduler:** edges, paths, groups, mirror, stagger, delays, scroll segments, holds, gates, edge warnings, fire stagger | Spawn at r + 4 per edge; mirroring; a hold freezes `scroll_y`; gate flee and retract; S2 boss trigger at 127.8 s of scroll ± 1 tick |
| **S** | **S1 vertical slice:** S1 script, the Warden (12a) and a minimal shop, playable and bot-measurable end to end. Balance the core loop here before S2/S3 content | S1 totals 117 / 767 / 33,300; AFK game over; S1 timing within ±15% |
| 10 | **Economy:** chips, magnet, collection line, vacuum, full shop (hold-to-sell, views) | Every buy, sell and fail path; sell clamp; one Extra Ship per visit; vacuum leaves 0 pickups |
| 11 | **Sector scripts S2 and S3** (data only) | Totals 166 / 1,337 / 61,900 and 197 / 1,749 / 84,800; triggers increase; every group is fully explicit |
| 12b | **Sentinel and Crucible** | Phase thresholds clamp overflow; dead parts skip their slots; timeout; defeat reaches the tally with 0 lost pickups |
| 12c | **Megalith** (Overload included) | Overload at 20% P3; invulnerable for its 6 s; budget ≤ 220 |
| 13 | **Tally, rank, extends, high score, attract replay** | Rank arithmetic; extends at 250k / 400k (was 700k); `RunEnded`; replay hash identical |
| 14 | **Event coverage and determinism** | A full seeded bot run emits every `GameEvent` variant; the state hash is identical twice; two `BotConfig` seeds diverge |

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
- `MAX_ENTITY_QUADS = 512` is too small (§14 caps).

---

## 16. Open questions and PROPOSALs

1. **PROPOSAL — the collection line at y = 260** is my reading of "credits magnetise when you
   commit." It turns money into a reason to fly toward danger. The alternative is magnet-only
   collection, which is safer but flatter.
2. **PROPOSAL — a hull hit drains 50% of the partial meter.** Without it, grazing has no
   resource risk. Drop it if QA sees novices never reaching a stock.
3. **PROPOSAL — leftover credits ×50 to score at Victory.** It gives S3 income and greed a payoff
   (~165k for the average player, ~13% of the score). A mid-S3 Field Depot was considered and
   deferred for scope; revisit if playtests say S3 credits feel pointless.
4. **Run length** is now ~10:40 of average play plus shops (§13). **Director to confirm.**
5. **3 hull × 3 lives = 9 hits** before shop purchases is generous for a 3 px hitbox. If the
   average clear rate goes above 50%, try 2 starting lives before touching patterns.
6. **No mid-boss in sector 1** (by design: it teaches). The Sentinel debuts in sector 2, where it
   checks the shop-1 build.
7. **Motes never fire**, in any sector. They stay pure chain and money fodder.
8. **The tail gun ignores focus** while the wing guns swing forward. Focus still costs rear
   coverage because you move at 140 px/s.
9. **Attract** is a recorded-input replay, so no autopilot ships in the release binary. It needs
   `libm` and a pinned PRNG in `src/game` (§13). Tools Engineer to confirm.
10. **Open:** should Restart from the pause menu restart the current sector instead of the whole
    run? This spec says the whole run, to keep scores honest. Continues stay out of scope.

**Director decisions (binding, 2026-11-30):**

| # | Decision |
|---|---|
| 1 | **Accepted.** The y = 260 collection line is the purest expression of "greed is a weapon"; the Magnet item stays as the safe alternative. |
| 2 | **Accepted**, QA-gated: if novices reach their first stock later than 90 s into sector 1, drop the drain to 25%. |
| 3 | **Accepted.** Leftover credits ×50 to score at Victory. |
| 4 | **Accepted.** ~10:40 of average play plus shops is inside the 10–12 minute target. |
| 5 | **Accepted as written**; QA tunes lives only if the average clear rate exceeds 50%. |
| 6, 7, 8 | **Accepted.** |
| 9 | **Overruled.** Attract mode is driven by the autopilot (Expert, fixed seed), not a recorded-input replay: replays desync on every balance change, while the autopilot is already compiled into the library, deterministic, and immune to tuning. No `libm`/pinned-PRNG work is needed for attract mode. |
| 10 | **Accepted.** Pause-menu Restart restarts the whole run. |

**Cross-document impact (for the Director and Art):**
- The Sapper is cut (ART_DIRECTION roster and Crucible row).
- Needle hit radius 2.0; visual ≥ 6 px wide (rule: visual ≥ hit radius + 1).
- New: Pillar beam kind (300 px, 1.0 s telegraph), the controls card, the "FULL" meter pulse, the
  S3 credits → score readout, and the `Hint` variants Graze and PowerCore.
- `Telegraph` is now a shape enum (§14); parts carry their own telegraphs.
- The Shutter Wall is 3 rows of 22 px-pitch Orbs; P2 arm capsules are contact-lethal.
- Boss hulls are contact-lethal capsules; non-lethal decoration must be drawn at background
  contrast.

---

## 17. Design review log

Two independent critiques of the draft: **shmup** (shmup design) and **eng** (gameplay
engineering and balance). Each point and its outcome.

### Shmup critic

| # | Point | Outcome | Why / where |
|---|---|---|---|
| 1 | 96 px spawn skip lets a hugging player silence bosses | **Accepted** | Skip deleted; regular enemies delay only their first volley; bosses, Sentinels and Bulwarks exempt; 24 px anti-telefrag; solid hull capsules; hover-test invariant (§8, §10, §13) |
| 2 | Enemies die before firing; density never appears | **Accepted** | Bulwark 900 HP, ring every 1.8 s (4 rings at T1); Loom 80; Bastion 100; descent conflict fixed (Loom 120, Bulwark 90); Peak-density invariant at 50% (60% fails a T1 player who kills the S1 Bulwark on time). Medium TTKs stay just under first-shot times on purpose: pre-positioning is the aggressive reward, and density comes from groups, Bulwarks and bosses (§7.1) |
| 3 | Megablast charge too fast after S1; bomb stops killing | **Accepted** | Stock cost 800 / 1,200 / 1,600 (re-derived: avg every ~33–37 s in every sector); lethal to all non-Bulwarks; parts 20%; no charge from Megablast-broken parts or phases; death sets stocks to exactly 1 |
| 4 | Drones eat graze food and are a trap | **Accepted** | Intangible in normal formation; focus shield with regen; absorbs count as grazes; no absorb while invulnerable; wrecked drones rebuilt at SectorIntro (§2.4) |
| 5 | Wall rule contradicts itself; Shutter Wall is not a wall | **Accepted** | Rule rewritten (one gap, ≤ 6 px squeezes); Shutter Wall = 3 rows, 22 px pitch, 11 px offset, 78 px gap, 71 bullets; gap arithmetic fixed |
| 6 | Run is ~14 min | **Accepted** | Triggers 6,250 / 8,400 / 10,200; 2–3 waves cut per sector; WARNING overlaid on the entrance; chain frozen in gates; boss HP re-derived from the new DPS model (−17% to −26%) rather than a flat −15%. Average play 10:39 |
| 7 | Signature mechanic taught too late | **Accepted** | Controls card; scripted curtain cash-out at 40 s; Megablast hint at ≥ 12 bullets; Graze and PowerCore hints; FULL pulse (§9.4, §9.7) |
| 8 | Chain targets impossible; chain breaks every wave | **Accepted** | Window 4.0 s; frozen in gates, WARNING, transitions; maxima computed (137 / 216 / 257); expert targets ≤ 80%; par = average targets |
| 9 | T2 dominates; Magnet is a trap; S3 credits worthless | **Accepted** | T2 = 18 dmg/volley at 600; Wing focus +88 via 4-damage shots; Magnet 2 levels at 150 / 300; leftover ×50 with a live readout. **Rejected:** the Field Depot (scope; ×50 already gives S3 credits a use) |
| 10 | Megalith under-specified; climax skippable | **Accepted** | P1/P2 movement; Meridian locks to the player core; 6-Pellet pylon rows; Overload is a 6 s invulnerable survival; full timelines for every phase |
| 11 | Skiffs are not at your altitude | **Accepted** | 8 of 10 Skiff groups in S2–S3 fly at y 660–700 (73 of 84 Skiffs); wing Lv1 at ±80° (eng's angle: the intercept stays on screen at 227 px) with 4 damage; Lv2 adds ±60° |
| 12 | Focus strictly better against bosses | **Accepted** | Focus ×1.10; §8 rule 12 forces normal speed in every P2+ phase via Shutter Wall, Slag Column and Meridian Pillar; Pincer Pour stays a greed-lane pattern. P1s exempt as teaching phases |
| 13 | Hitboxes bigger than drawn | **Accepted** | Player core drawn at r3; Needle hit radius 2.0 with a ≥ 6 px visual; rule: visual ≥ hit + 1 px |
| 14 | Gaps checked per pattern, not composed | **Accepted** | Composed solvability test; group fire stagger; stratified Slag Pour |
| 15 | Top entries have no warning | **Accepted** | 0.6 s top chevron for non-Mote entries, plus slower Hold descents |
| 16 | Aim rule contradicts patterns | **Accepted** | Aim sampled once per volley or stream at its first bullet |
| 17 | Shop input hazards | **Partly accepted** | 0.6 s lockout; sell hold must start inside the shop. **Rejected:** cursor on LAUNCH, because a mash on LAUNCH skips the whole shop, worse than a refundable purchase |
| 18 | Rank ignores graze and greed | **Accepted** | Kill 30 / hull 30 / chain 15 / greed 15 / boss time 10 |
| 19 | Nits | **Accepted** | Budgets unified in §8; perch parameters explicit; Sentinel bounty vacuumed; "beam tick" → beam contact; rank pars name the average tier; collection line drawn only near y 260. Beam graze interval moot: beams no longer graze |

### Eng critic

| # | Point | Outcome | Why / where |
|---|---|---|---|
| P0-1 | Point-blank immunity | **Accepted**, except the player clamp | First-volley rule and exemptions as proposed. **Rejected:** clamping y ≥ boss core + 130, an invisible wall; solid hull capsules give the same protection visibly |
| P0-2 | Shutter Wall is not a wall; 62 px is wrong | **Accepted**, except the Bar kind | Gap and rule fixed; wrap replaced by fixed gap-index sequences. **Rejected:** the `Bar` bullet kind and fully closed spacing; 22 px Orbs keep the wall graze-able and cancel-able, leave intentional 6 px squeezes, and cost 71 bullets |
| P0-3 | Megablast stops killing in S2/S3 | **Accepted** | Lethal to every non-Bulwark |
| P0-4 | Mid-boss hold freezes 4 Bastions | **Accepted** | Mid-boss gate with flee and retract; the Bastion wave sits 900 px before the Sentinel |
| P1-5 | Normal-mode boss DPS barely grows; novice targets unreachable | **Accepted** | Inner pair at ±2° (not 0°, to keep some coverage): normal boss DPS 120 / 216 / 264 / 312; novice model focuses 50% of boss time; targets re-derived; Tail Lv1 is a parallel pair |
| P1-6 | Wing guns can't do their job | **Accepted** | Skiff lanes at the player's altitude; ±80° and 4 damage (~41 per pass); acceptance test in §15 |
| P1-7 | Megablast cadence misses 20–40 s | **Accepted** | Per-sector stock cost; the S1 cost of 800 matches the eng proposal; graze stays 15 because S2–S3 were already too fast |
| P1-8 | Run length ~14 min | **Accepted** | See shmup 6; Sentinel timeout 25 → 20 s |
| P1-9 | Budget tables contradict | **Accepted** | §8 is the single source; S1 Bulwark and peak no longer overlap |
| P1-10 | Unmeasurable metrics; determinism | **Accepted** | `BotConfig` RNG; AFK test is one deterministic run; libm plus a pinned PRNG |
| P1-11 | Boss sequencing unspecified | **Accepted** | Timeline tables, dead-part rule, movement origin and blend; Sentinel loop vs period clarified; Overload and Megablast rules |
| P1-12 | Grammar doesn't match tables | **Accepted** | `At` stagger; explicit defaults; Hook and Sweep geometry; per-kind descent; `Overrides` cut to `Ov` |
| P2-1 | Tick and collision order | **Accepted** | §14 |
| P2-2 | Hitstop semantics | **Accepted** | §14; the Megablast's 140 ticks restated as 8 frozen + 132 counted |
| P2-3 | Ground contact | **Accepted** | Bastions have no body contact |
| P2-4 | `lives` semantics; late extend | **Accepted** | Lives include the ship in play; extends at 250k / 700k; hull budget shown in §13 |
| P2-5 | Fly-in rules conflict | **Accepted** | One 0.75 s fly-in from y 820 |
| P2-6 | Chain dies at phase breaks | **Accepted** | Frozen during transitions |
| P2-7 | BossDefeated can lose credits; burst wraps | **Accepted** | Ends when pickups are empty; ring burst for n > 9 |
| P2-8 | "Core" ambiguous | **Accepted** | "Player core" and "boss core" throughout |
| P2-9 | Stream locks missing | **Accepted** | Covered by the new rule 3 |
| P2-10 | Lattice free lane | **Accepted** | Rows widened to 6 Pellets; the remaining 94 px lane is the deliberate greed lane under Lance fire |
| P2-11 | kill% units | **Accepted** | `kill_ratio × 20,000 × sector` |
| P2-12 | Income table errors | **Accepted** | All income recomputed from stated assumptions (§6.3) |
| P2-13 | Shop and menu gaps; volume | **Accepted** | One sell per hold; Back jumps to LAUNCH; Back inert on GameOver; VOLUME in Title and Pause |
| P2-14 | Caps | **Accepted** | §14 engine caps |
| R | Render/Audio contract gaps | **Accepted** | Telegraph shapes, part telegraphs, `facing`, `prev_*`, new events, payload fixes, `world_ticks` (ART §7.12) |
| T | Testability table | **Accepted** | Folded into §15 |
| C1 | 9 data-driven primitives | **Accepted** | §15 step 8 |
| C2 | Cut the Sapper | **Accepted** | Crucible drops Risers |
| C3 | Cut `Overrides` | **Accepted** | Replaced by the 2-field `Ov` the tables actually use |
| C4 | Attract as input replay | **Accepted** | §12 |
| C5 | Cut or reuse Overload | **Rejected** | It is the climax set piece and the top cash-out; it is built from the Spiral and Ring primitives, so it costs data, not code |
| C6 | Beams don't graze | **Accepted** | §5 |
| C7 | Vacuum the Sentinel bounty | **Accepted** | §6.1 |
| C8 | Magnet 3 → 2 levels | **Accepted** | §6.4 |
| C9 | Merge `ShopCursorMoved` | **Accepted** | Into `MenuMoved` |
| O | Implementation order | **Accepted** | Step 0, Path and pickups moved earlier, S1 slice, 12 split |
| S | State the assumed multiplier | **Accepted** | §11 expected totals |
