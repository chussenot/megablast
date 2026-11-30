# MEGABLAST — Redesign Direction

Owner: Studio Director. This is the creative contract for the redesign. Every
other design document (GAMEPLAY_DESIGN.md, ART_DIRECTION.md,
MUSIC_PRODUCTION.md) elaborates it; where they disagree, this file wins until
it is amended here.

Status legend used across the studio docs: **[DONE]** implemented and verified
in the build, **[PARTIAL]**, **[PLANNED]** decided but not yet built,
**[PROPOSAL]** not yet decided.

---

## 0. Where we started (baseline, verified)

The v1 game is a correct, deterministic, well-tested *spec implementation*
(fixed 120 Hz sim, seeded RNG, data-driven waves, 78 passing tests) with
almost no game in it yet:

- **Visually anonymous.** Every entity is a flat axis-aligned rectangle; the
  terrain is grey boxes that read as UI panels; the title screen has no title.
- **Hits don't matter.** 100 HP, 10 damage per bullet: ten bullet hits per
  life, plus 1.5 s invulnerability per hit. Bullets are noise, not threats.
- **Every enemy is the same size.** One shared 14 px radius for a 10 HP
  popcorn and a 1200 HP boss; threats differ only by colour.
- **No decisions in combat.** Hold fire, drift under enemies. No focus, no
  bomb, no risk/reward, no scoring system beyond a flat sum.
- **Thin progression.** Two ~80-second levels of 9 waves each, one
  stationary boss pattern cycle, a shop with left/right navigation and no
  descriptions, and a death penalty (lose a weapon tier) that spirals.
- **Silent.** No audio at all; GameEvents were left as hooks for it.

A headless audit (probe bot over the real `src/game`) also found that the v1
game is partly broken in ways the spec tests never exercised:

- Level 2 spawns all 43 of its enemies on its first tick (`scroll_y` is never
  reset between levels).
- Weavers orbit above the screen and can never be shot.
- Enemy bullets, credit pickups and drones are never drawn: up to 159
  invisible bullets in level 2.
- Off-screen enemies and horizontal side shots are never culled (720 live
  side shots after 60 s; the 512-quad instance buffer would overflow).
- The boss's 500-credit drop is uncollectable (the shop opens on the same
  tick), so the first shop can afford only a repair.
- Level 1 can be cleared without touching the movement keys; cannon tiers
  2–4 do not shorten the boss fight at normal range.

The architecture is the asset worth keeping. The game on top of it is what we
redesign.

## 1. Identity — what is Megablast?

> **Megablast is a precision vertical shooter where the enemy's firepower is
> your currency.**

You fly into the storm because the storm pays. Bullets you skim past charge
your **Megablast**; detonating it turns every bullet on screen into credits;
credits buy the build that lets you fly deeper into the next storm.

Three pillars. Every feature must serve at least one; features that serve none
are cut.

1. **Precision under pressure** — an honest, tiny, visible hitbox; a focus
   mode; bullets that are always the most readable thing on screen; enemies
   that telegraph before they strike. Deaths must feel like *your* mistake.
2. **Greed is a weapon** — credits fall where it is dangerous; grazing
   bullets charges the Megablast; the Megablast converts danger into money;
   the shop converts money into power. Playing safe is viable; playing
   greedy is faster, richer and more fun.
3. **Escalation as spectacle** — each sector is an arc (teach → pressure →
   peak → boss), bosses are multi-phase set pieces, and the soundtrack
   escalates with the fight. The game should feel bigger every three minutes.

It must stay **recognizably Megablast**: a forced vertical scroll, wave-based
enemy formations, credits dropped by enemies, a shop between levels with a
weapon tree (cannon tiers, side shots, rear shot, drones), and geometric
"programmer-art" roots — now elevated into a deliberate style, not replaced by
generic sprites.

## 2. What should the player feel?

| Moment | Feeling | What delivers it |
|---|---|---|
| Moving | Agile, exact | Instant response, no drift; focus mode for threading gaps; hitbox core always visible |
| Shooting | Powerful | Dense, bright volleys; enemies flash and crack on hit; satisfying pops and chain counters |
| Under fire | Tense but in control | Bullets readable at a glance; telegraphs before aimed fire and dives; hits cost something real |
| Grazing / greed | Tempted, clever | Graze sparks + meter tick; credits magnetise when you commit; cancel-to-cash payoff |
| Megablast | Release | Screen-wide shockwave, hitstop, bullets bursting into gold, a musical hit |
| Boss | Awe, then mastery | WARNING, a huge silhouette, phases that change the music and the patterns |
| Shop | Relief, planning | A calm groove, clear item cards, a real choice of build |
| Death | "One more go" | Fast restart, a recoverable power core instead of a death spiral, a visible score to beat |

## 3. What makes the gameplay distinctive?

**The Megablast loop** is our signature and the thing every system feeds:

```
 kill enemies ─┐
               ├─► charge MEGABLAST ─► detonate ─► bullets on screen become credits
 graze bullets ┘                         │               │
                                         ▼               ▼
                                  survive a peak     SHOP between sectors
                                                         │
                                         stronger build ◄┘ ─► go deeper / greedier
```

What this changes about play:

- The Megablast is **not just a panic button**: using it in the densest
  moment of a boss pattern pays the most. Saving it is safe; spending it
  late is rich. That is a real decision every 20–40 seconds.
- **Two currencies, two goals.** *Score* (with a kill-chain multiplier)
  rewards aggression and clean play for replay; *credits* fund the build.
  Score is never spent; credits are never multiplied. This keeps the economy
  balanceable and the high score meaningful.
- **The shop is a build, not a checklist.** Items have trade-offs and
  purposes that the encounters actually test (e.g. a rear gun matters
  because some waves enter from below; a magnet matters because credits fall
  in dangerous places).

Supporting mechanics, each with one job:

| Mechanic | Purpose (pillar) |
|---|---|
| **Hull segments** (3 per ship) replace the 100 HP bar | Every hit matters, still forgiving (1) |
| **Small hitbox core** (~4 px) inside a larger ship silhouette | Fair, precise dodging (1) |
| **Focus** (hold Shift): slower move, concentrated fire | Precision + a damage/coverage trade-off (1) |
| **Graze**: bullets passing near the core charge the meter | Rewards precision with resources (1, 2) |
| **Kill chain** multiplier on score | Rewards aggression and flow (2) |
| **Power core** recovery on death | Replaces the death spiral with a comeback (1) |
| **Phased bosses** with destructible parts | Spectacle and pattern mastery (3) |

## 4. What we keep from v1

- The fixed 120 Hz deterministic simulation, seeded RNG, headless `src/game`
  (no wgpu/winit types), the GameEvent bus, data-driven waves keyed to scroll
  position, the test discipline (fmt/clippy/test in CI).
- Forced vertical scroll; the ship can't push the scroll.
- The 600×800 portrait playfield.
- The enemy archetypes (fodder drifters, divers, ground turrets, weavers,
  bosses) — evolved, resized, renamed and given telegraphs.
- The shop economy (buy / sell back at half price) and the weapon tree.
- Geometric shapes as the art basis.

## 5. What we redesign (and why)

| Area | v1 | Redesign | Why |
|---|---|---|---|
| Damage | 100 HP, 10/bullet, 1.5 s i-frames | 3 hull segments per ship, 1 per hit | Hits must matter; HP soup hides mistakes |
| Hitbox | 14 px radius ≈ sprite | ~4 px core, visible, inside a ~28 px ship | Precision and fairness |
| Controls | Move + fire | + Focus, + Megablast | Two meaningful in-the-moment decisions |
| Enemies | One radius, colour-only identity | Distinct size, silhouette, behaviour and telegraph per type; new types only with a job | Readability and variety of *problems* |
| Encounters | 9 single-type waves, evenly spaced | Mixed formations, side/rear entries, pacing with rests and peaks, a mid-boss | Rhythm and escalation |
| Boss | Stationary, 3 patterns, 14 px hitbox | Multi-phase set pieces with parts, entrances, phase transitions | Spectacle (pillar 3) |
| Progression | 2 levels × ~80 s | 3 sectors × ~3 min, each with its own palette and music | A complete arc in ~10–12 minutes |
| Scoring | Flat kill values | Kill chain multiplier, graze, sector tally with no-miss bonus, saved high score | Replay value |
| Death | Lose a cannon tier permanently | Lose drones; the lost tier drops as a power core you can recover | Comeback instead of spiral |
| Shop | Left/right, no info | Vertical list, item cards with effect and owned level, clear buy/sell | Decisions need information |
| Visuals | Flat rectangles | "Vector luminance": SDF shapes, glow, strict colour semantics | Identity + readability |
| Flow | Menu with no title, abrupt states | Title with logo + attract mode, sector intro, boss WARNING, clear tally, game over/victory screens, pause menu | Every state change is felt |
| Audio | None | Original Sonomorph soundtrack + SFX driven by GameEvents | Momentum and feedback |

## 6. The most important changes, in order

1. **Studio tooling** (headless autopilot bot, metrics runner, offscreen
   screenshots). We cannot iterate on what we cannot play or see.
2. **Combat core**: hull segments, small hitbox, focus, Megablast, graze,
   chain. This is the game.
3. **Readability**: new renderer with SDF shapes, glow and the colour
   semantics; bullets on top; telegraphs.
4. **Enemies and encounters**: roster with distinct jobs, mixed waves,
   three sectors, phased bosses.
5. **Soundtrack and SFX**, integrated with transitions.
6. **Flow and UI**: title, HUD, shop, tally, pause, game over, victory.
7. **Balance passes** with bot telemetry and human-eye review of captures.

## 7. Visual direction (summary — see ART_DIRECTION.md)

**Vector luminance.** Everything is a luminous geometric shape — bright
outlines over translucent fills, soft glow — on a deep ink-blue void, like a
vector display that grew up. Colour carries meaning and never changes meaning
between sectors:

- **Cool cyan / white = you** (ship, shots, drones, hitbox core).
- **Warm amber → red = them** (enemies; warmer = more dangerous).
- **Hot magenta with a white core = lethal** (every enemy bullet; always
  drawn on top, always the highest-contrast thing on screen).
- **Gold = money** (credits, the shop's currency).
- **White flash / shockwave = power** (Megablast, hits, phase changes).

Backgrounds are low-contrast wireframe megastructures in parallax; each sector
shifts the ambient hue (Halo Drift: teal; Foundry Ward: ember; The Core:
violet) without touching the semantic colours.

## 8. Audio direction (summary — see MUSIC_PRODUCTION.md)

**Prog-tronic.** Progressive-rock writing (odd-meter sections, riffs that
develop, modal harmony, real arrangement arcs) played by Sonomorph's analog
synths and drum machine, with the sampled orchestra's brass and strings for
scale at the title and the bosses. Bright modes (Lydian, Mixolydian, Dorian)
by default — energetic, not grim; darkness is reserved for the bosses and
defeat.

One recurring **Megablast motif** ties every cue together: stated heroically
in the title, driving in the sectors, twisted into odd meter for the bosses,
broken and slowed for defeat, resolved in full for victory, relaxed for the
shop. Music follows the game state: title → sector theme → boss warning →
boss theme → sector clear → shop → next sector … → victory or game over.

## 9. Scope boundaries

In scope: everything above, keyboard controls, a 10–12 minute full run, a
saved local high score, an original soundtrack of at least six cues.

Out of scope for this release candidate (candidates for later): gamepad
support, online leaderboards, difficulty select, continues, settings beyond
volume and the EFFECTS: FULL / REDUCED comfort setting, localisation.

## 10. Team and ownership

| Role | Owns |
|---|---|
| Studio Director | This file, integration, final decisions, merge order |
| Game Designer | GAMEPLAY_DESIGN.md, numbers, wave scripts, balance targets |
| Gameplay Engineer | `src/game/**`, `src/levels.rs`, `src/events.rs`, the autopilot's mechanics support |
| Tools Engineer | `src/playtest/**`, `src/bin/**`, `scripts/**`, docs/TOOLING.md |
| Art Director + VFX + UI/UX | ART_DIRECTION.md, `src/render/**`, fonts and visual assets |
| Audio Director / Composer | MUSIC_PRODUCTION.md, `audio/music/**` score sources |
| Sound Engineer | `audio/sfx/**`, `src/audio/**`, `build.rs`, the music state machine |
| QA / Playtest | PLAYTEST_REPORT.md, simbot balance runs, capture reviews |

Parallel work happens in separate git worktrees with disjoint file ownership;
the director merges into `claude/megablast-studio-redesign-082942` and keeps
it building at every merge.
