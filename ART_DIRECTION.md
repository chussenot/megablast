# MEGABLAST — Art Direction & Render Implementation Guide

Owner: Art Director (with VFX and UI/UX). Parent: REDESIGN.md §7 (binding).
Gameplay source of truth: GAMEPLAY_DESIGN.md ("GD"), which owns names,
hitboxes, timings, hitstop durations and the Sim→Render contract (GD §14). This
document owns the look: colour, silhouettes, sizes in pixels, effects, layer
order, typography, UI layout and how the renderer is built. Everything here
is **[PLANNED]**.

Conventions:
- Sizes are logical px in the 600×800 playfield. Times are in seconds.
- Colours are sRGB hex with straight alpha. "α" is opacity.
- "glow r/i" is glow radius (px) / glow intensity.
- "Half" is a half-extent.
- Angles: rot 0 = screen-up, positive = clockwise. This matches GD's angle
  convention and its `facing` field.

**Binding rules** (when unsure, these decide):

1. Readability first, identity second. Nothing may make a bullet harder to see.
2. Enemy bullets are the topmost gameplay layer, the only shapes with a dark
   keyline, and the only moving magenta things.
3. One meaning per colour, in every sector: cyan/white = you, amber→red =
   them, magenta = lethal, gold = money, white flash = power.
4. Every semantic distinction is also carried by shape and luminance, so it
   survives colour blindness.
5. Outlined = entity. Solid-filled = pickup. White core + dark keyline = lethal.
6. Threat rises with warmth and size and falls in luminance. Nothing big
   outshines a bullet.
7. Backgrounds stay at relative luminance ≤ 0.045 (stars excepted, ≤ 2 px).
8. Effects are additive light only. They brighten; they never occlude.
9. Every frame is a pure function of (game state, world time, UI time, seed),
   so screenshots are reproducible.
10. Shake, flash and hitstop cues are rationed (§4). The default is none.

---

## 1. Identity: "vector luminance"

Megablast looks like **a vector display that grew up**. Every object is a
geometric primitive: a crisp, bright outline over a translucent fill with a
soft glow, on a deep ink-blue void. It should feel engineered and lit from
within: precise, cold, clean. The player should feel they are reading
instruments while flying through a storm of light.

References in spirit:
- **Vector/XY displays.** Lines of light, phosphor glow, a beam that draws
  shapes. These give us the logo draw-on, the respawn draw-on and the
  beam-wipe transitions.
- **Oscilloscopes and radar scopes.** The reticle hitbox, the rotating graze
  ring and the dashed telegraph lines.
- **Technical drawings and blueprints.** Chamfered panels, dimension-line rules
  framing titles, hairline wireframe megastructures, construction grids.

What it is **not**:
- Not pixel art, painted sprites or textures. There are no image assets except
  fonts.
- Not neon-synthwave decoration. Magenta is reserved for bullets, so it can
  never be ornament.
- Not a CRT imitation. No scanlines, curvature, chromatic aberration or noise.
- Not a recreation of any existing game's look, ship or logo.
- Not busy. Most of the screen, most of the time, is dark.

---

## 2. Colour system

### 2.1 Semantic palette (`render/palette.rs`, tokens `pal::NAME`)

L is relative luminance and CR is contrast ratio against VOID. Both were
computed for this document.

| Token | sRGB | L / CR | Use |
|---|---|---|---|
| `VOID` | `#05070E` | .002 / 1 | Clear colour outside sectors (title, shop, pause) |
| `LETTERBOX` | `#020308` | – | Bars outside the playfield |
| `INK` | `#14020F` | – | Bullet keyline. **Bullets only** |
| `YOU_CORE` | `#FFFFFF` | 1 / 20 | Reticle core |
| `YOU_HI` | `#C9FBFF` | .89 / 18 | Canopy, focus-mode outline, selected-item text |
| `YOU_CYAN` | `#2FE0FF` | .61 / 12.7 | Ship/drone outlines, shot glow, lives, hull segments, UI selection |
| `YOU_DEEP` | `#0B6E99` | .14 / 3.6 | Ship fill (α 0.35) |
| `YOU_FOCUS` | `#8DB6FF` | .46 / 9.8 | Graze/focus ring |
| `SHOT_CORE` | `#BFF6FF` | .84 | Cannon, tail and drone shot bodies |
| `LANCE_GLOW` | `#5F8DFF` | .29 | Glow on focus-mode shots |
| `T1_AMBER` | `#FF9F1C` | .46 / 9.8 | Tier 1: harmless fodder (Mote) |
| `T2_ORANGE` | `#FF6B1A` | .32 / 7.1 | Tier 2: single-threat units (Skiff, Lancer, Riser, Sapper) |
| `T3_RED` | `#FF3B30` | .25 / 5.7 | Tier 3: pattern units (Loom, Bastion, Bulwark), the Sentinel, boss emitter parts |
| `T4_CRIMSON` | `#E8143C` | .18 / 4.4 | Tier 4: boss hulls |
| `HOT_CORE` | `#FFF0D6` | – | Boss and Sentinel cores (weak points) |
| `BULLET_CORE` | `#FFFFFF` | 1 / 20 | Enemy bullet core |
| `BULLET_RING` | `#FF2EC8` | .27 / 6.2 | Enemy bullet ring and glow. Telegraph lines at α ≤ 0.45 |
| `GOLD` / `GOLD_HI` | `#FFD83A` / `#FFF6C2` | .71 / .91 | Credits, prices, collection line / outlines and glints |
| `POWER` / `POWER_FRINGE` | `#FFFFFF` / `#BFF6FF` | – | Megablast, flashes, meter fill / shockwave fringe |
| `UI_TEXT` / `UI_DIM` / `UI_FAINT` | `#E8EEF6` / `#8A99B0` / `#46546B` | .85 / .31 / .09 | Text tiers. `UI_FAINT` is also `DEAD` (destroyed parts, craters) |
| `UI_PANEL` / `UI_RULE` | `#0A1022` (α 0.86) / `#22304A` | – | Panels / borders and dividers |
| `WARN` | `#FF3B30` | .25 | Warning UI (deliberately the T3 hue) |

**Hue reservations** in gameplay layers and the HUD:
- magenta 300–330°: enemy bullets and telegraphs
- gold 45–55°: money
- cyan/blue 180–230°: the player
- red→amber 0–40°: enemies and warnings

GD §8 calls the Heavy "magenta-red". It stays `BULLET_RING` magenta, because
red belongs to enemy bodies. Size and ring shape distinguish it instead.

### 2.2 Sector ambient palettes (background only)

| Sector | Void (clear) | Stars (α ≤ 0.55) | Structure lines | Grid | Distant body | Intro-card accent |
|---|---|---|---|---|---|---|
| Halo Drift (teal) | `#050B12` | `#86D3DA` | `#2B8792` α 0.18 | `#1A5A63` α 0.14 | `#3FA3AE` α 0.06 | `#7FD9E0` |
| Foundry Ward (ember) | `#0B0708` | `#E0AE88` | `#9A4A24` α 0.24 | `#63301A` α 0.18 | `#D05A22` α 0.07 | `#E8A27A` |
| The Core (violet) | `#08061A` | `#B3A2FF` | `#6446B8` α 0.26 | `#3E2C80` α 0.20 | `#8466EE` α 0.08 | `#B49CFF` |

These alphas composite structure lines to L ≈ 0.025–0.040 (CR 1.4–1.8). The
hue overlaps (teal near player cyan, ember near enemy amber) are safe only
because of that cap. Ambient colours never touch entities, bullets, pickups
or the HUD. The one exception is the intro-card subtitle. Sectors cross-fade
over 1.5 s.

### 2.3 Contrast and layering rules

| # | Rule |
|---|---|
| C1 | Bullet cores are pure white. In gameplay layers, the only other pure white is the reticle core and transient POWER effects |
| C2 | Every enemy bullet has a 1.5 px `INK` keyline at α 0.9. This gives it a bright-dark-bright luminance signature that nothing else has |
| C3 | Bullets draw above every gameplay layer. Only edge-band HUD text and transitions draw over them |
| C4 | Composited background L ≤ 0.045 (≤ 0.085 for 0.4 s during a Megablast pulse). Stars L ≤ 0.32, diameter ≤ 2 px |
| C5 | Enemy outline L is between 0.18 and 0.46. Enemy fill α ≤ 0.20 (0.36 when damaged). Enemies are never solid |
| C6 | Player shots are additive, α 0.8, core L 0.84, and draw **beneath** enemies |
| C7 | FX are additive (output α 0) and draw below bullets |
| C8 | Density scaling. Above 120 live bullets: FX intensity ×0.6 and bullet glow radius ×0.75. Above 200: bullet glow ×0.5 |

### 2.4 sRGB authoring → linear rendering (fixes the v1 washed-out bug)

v1 wrote display-looking floats straight into an sRGB surface. The surface
treats them as linear and brightens them: the clear colour came out as
`#27273F` and enemies came out salmon. The fix:

1. **Author in sRGB hex.** `pal::hex(0xRRGGBB, a_u8)` gives an `Srgba([u8; 4])`
   with straight alpha.
2. **Instances carry these sRGB bytes** as `Unorm8x4`. The vertex shader
   applies the exact piecewise sRGB EOTF (`srgb_to_linear`). The fragment
   shader premultiplies.
3. **Clear colours** use the same function on the CPU
   (`pal::VOID.to_wgpu_linear()`), because `wgpu::Color` is linear for sRGB
   targets.
4. **Text** needs nothing extra. glyphon 0.12 linearises `glyphon::Color` in
   its own shader (verified), so text uses the same hex tokens.
5. **Always render into an sRGB view.** If a surface lacks an sRGB format, add
   `format.add_srgb_suffix()` to `view_formats`. The headless target is
   `Rgba8UnormSrgb`.

Blending then happens in linear space, so additive glows sum like light.
Test: `hex(0xFF2EC8)` → linear → sRGB round-trips within ±1/255.

### 2.5 Colour-blindness check

Computed with Machado 2009 severity-1.0 matrices in linear RGB. ΔE is CIE76.

| Pair | ΔE normal | Protan | Deutan | Also carried by |
|---|---|---|---|---|
| Bullet ring vs player cyan | 120 | 45 | **18** | Round orb with keyline vs chevron. White core + dark keyline signature. Direction of travel |
| Bullet ring vs focus-shot glow | 73 | **15** | 42 | Shots are long needles with no core or keyline |
| T1 amber vs gold | 32 | 20 | **12** | Pickups are small, *solid* and spinning. Enemies are larger, *outlined* and translucent |
| T2 vs T3 | 24 | 25 | **12** | Tiers are also distinct silhouettes and size classes (§3.4) |
| Bullet ring vs T3 / T4 | 85 / 70 | 86 / 69 | 81 / 68 | Robust |
| Player cyan vs any enemy | 118 | 94 | 105 | Robust (the blue-yellow axis survives) |

Under deuteranopia bullets and the reticle both read as white dots with a
bluish ring, so the reticle adds a dark gap and four diagonal ticks: the only
shape with ticks. Gameplay acceptance steps include a review of deutan- and
protan-simulated snapshots (a numpy prototype of this spec passed with 156
bullets in all three sector palettes).

---

## 3. Shape language

### 3.1 SDF primitives (contract in §7.2)

| Id | Shape | `half` means | `p.w` |
|---|---|---|---|
| 0 `RECT` | Rounded box | Half extents | Corner radius |
| 1 `CHAMFER` | Box with 45° corner cuts | Half extents | Chamfer size |
| 2 `CIRCLE` | Disc, or a ring when fill α = 0 | Radius = x | – |
| 3 `ARC` | Ring segment centred on local −y | Radius = x | Sweep (rad) |
| 4 `TRIANGLE` | Isosceles, apex at −y | w, h | – |
| 5 `DIAMOND` | Rhombus | w, h | – |
| 6 `HEXAGON` | Regular, pointy-top | Radius = x | – |
| 7 `CHEVRON` | Arrowhead with notched tail | w, h | Notch depth |
| 8 `CAPSULE` | Segment along local y | Radius = x, half-length = y | Dash phase when `DASHED` |
| 9 `GLINT` | 4-point star | w, h | – |
| 10 `BULLET_ORB` | Keyline + ring + core + glow | R = x | Core ratio |
| 11 `BULLET_RICE` | Capsule version of the bullet composite | As `CAPSULE` | Core ratio |
| 12 `RETICLE` | Hitbox marker | Core r = x | – |
| 13 `GRADIENT_V` | Vertical ramp from c1 to c2 | Half extents | – |
| 14 `STRIPES` | Diagonal hazard bands, 16 px period | Half extents | Scroll phase |
| 15 `VIGNETTE` | Radial edge darkening | Full playfield | Outer radius |

Every shape has an outline (`p.x` width), a fill (colour 2) and an outer glow
(`p.y` radius, `p.z` intensity).

### 3.2 Universal rules

| Aspect | Rule |
|---|---|
| Outline width | 1.5 for shapes ≤ 16 px; 2 for 17–48 px; 2.5–3 above 48 px; 1 for UI |
| Fill α | Player 0.35. Enemies 0.18 (0.36 below 50% HP). Pickups 0.85. Bullets solid |
| Glow | Radius ≈ 0.3 × size, clamped to 3–12 px, intensity 0.35–0.6 |
| Hit flash | While the sim's `hit_flash > 0` (4 ticks, GD §7.3), outline and fill lerp fully to white. Bosses flash only the collider that was hit |
| Damaged look | Below 50% HP: fill α doubles and the outline lerps 25% toward white ("overheating"). Below 25%, for size M and up: outline flickers α 1.0↔0.7 at 8 Hz (seeded noise) and emits 2 sparks every 0.4 s |
| Death | **Vector shatter**: the silhouette breaks into its own edges, which fly apart as capsules. This is the signature death (§4.1) |
| Size classes | S ≤ 24 px. M 25–80 px. L = Sentinel and boss parts |
| Visual vs hitbox | The lethal visual is never smaller than its hitbox. Bullet visuals follow GD §8 (≈ 1.5× the hit radius) |

### 3.3 The player

| Element | Spec |
|---|---|
| Ship | `CHEVRON` half (14, 16), notch 7, giving 28×32 (GD §2.1). Stroke 2 `YOU_CYAN`; fill `YOU_DEEP` α 0.35; glow 8 / 0.55. Never rotates. Banking: while moving sideways, half.x eases to 0.86× and the canopy shifts 1.5 px toward the motion (0.08 s ease) |
| Canopy | `CAPSULE` half (0.75, 7) at (0, −4), `YOU_HI` α 0.9 |
| Engine | Additive `CAPSULE` half (2, 6 + 2·noise) at (0, +21), `YOU_CYAN` α 0.6. Noise is seeded, 30 Hz, smoothed. 30% shorter in focus. ×1.6 during fly-ins |
| **Reticle** | `RETICLE` on its own layer above the ship. White disc of r = `core_radius` (3): **the dot is the collision circle itself**. GD's "4 px dot" would under-draw a 3 px radius, and honesty wins. Then a `VOID` gap to r 4 (α 0.9), a `YOU_CYAN` ring from 4 to 5, and 4 diagonal ticks 1 px wide from r 6.5 to 9.5. Glow 6 / 0.6. Never blinks, fades or hides, in any state |
| Focus | Outline becomes `YOU_HI`. Graze ring: 4 × `ARC` (60°, 30° gaps) at r 20 (GD graze radius), stroke 1, `YOU_FOCUS` α 0.5, rotating 1.57 rad/s. In/out over 0.10 s (scale 1.25→1, α 0→0.5). Outside focus the ring stays at α 0.15, which teaches the radius. On `Graze`, the arc nearest the bullet flashes white for 0.10 s |
| Invulnerability, by `invuln_cause` | **Hit**: body blinks α 1.0/0.3 at 10 Hz. **Respawn**: body α 0.6 plus a dashed `YOU_CYAN` ring at r 24, α 0.35, rotating. **Megablast**: outline lerps to white. **Intro**: no change. The reticle stays steady in every case |
| Hull damage | 3: clean. 2: a white spark from a wing every 0.7 s. 1: sparks every 0.3 s and engine flicker ×2. The outline stays cyan: identity never changes |
| Respawn | During the GD fly-in from y 860, the chevron draws on: its edges grow out of the reticle over 0.35 s |

**Drones** (GD §2.4):
- Shape: `DIAMOND` half (7, 7), 14 px. Stroke 1.5 `YOU_CYAN`; glow 6 / 0.45.
  Spins 3 rad/s.
- Fill α shows integrity: 0.30 / 0.22 / 0.14 / 0.06 for 4 / 3 / 2 / 1. At 1, the
  outline flickers.
- On `DroneHit` it flashes white for 0.05 s. On `DroneLost` it does an S shatter.
- A tether `CAPSULE` (0.5 px, `YOU_CYAN` α 0.12) runs from the ship to each drone.

**Player fire.** All shots are additive, sit on L4 (below enemies), and take
rot from velocity.

| Weapon (GD §3) | Shape, half | Look | Glow |
|---|---|---|---|
| Cannon T1–T2 | `CAPSULE` (2.0, 7) | `SHOT_CORE` α 0.8 | 5 / 0.45 `YOU_CYAN` |
| Cannon T3–T4 | `CAPSULE` (2.5, 8) | As above | 6 / 0.5 |
| Any shot with `focus` set | Same shape, ×1.4 longer | Body lerps to `#E8F0FF` | `LANCE_GLOW`, 6 / 0.6 |
| Wing guns | `CHEVRON` (4, 5), notch 2 | Stroke 1.5 `YOU_CYAN`, fill α 0.3 | 4 / 0.4 |
| Tail gun | `CAPSULE` (2, 6) | `SHOT_CORE` α 0.7 | 4 / 0.4 |
| Drone | `CAPSULE` (1.25, 5) | α 0.6 | 3 / 0.35 |

**Muzzle flash** (on `ShotFired`): a `TRIANGLE` half (3, 5) at each muzzle, in
`YOU_HI`, fading α 0.8→0 over 0.05 s.

### 3.4 Enemy roster (GD §7). Air units on L5, ground on L3

| Kind (tier) | Silhouette | Visual (GD) | Stroke / fill / glow | Idle and motion | Telegraph (from GD `Telegraph`) | Death |
|---|---|---|---|---|---|---|
| **Mote** (T1) | `DIAMOND` half (11, 11), plus an inner `DIAMOND` half (4, 4) outline | 22 px | 1.5 / 0.18 / 4·0.4 | Spins 1 rad/s (seeded phase). Never fires, and has no muzzle detail, so it reads as harmless | – | S |
| **Skiff** (T2) | Dart: `TRIANGLE` half (9, 13) plus a tail `CAPSULE` half (1, 4), rot = `facing` (sideways) | 26×18 | 2 / 0.18 / 5·0.45 | Banks ±0.2 rad along its sine | **Flash**: nose lerps to white, plus a 12 px aim tick (magenta `CAPSULE` α 0.45) | S |
| **Lancer** (T2) | Lance head: `DIAMOND` half (12, 15) plus a centre spine `CAPSULE` | 24×30 | 2 / 0.18 / 5·0.45 | Nose follows `facing`. During the dive, afterimages at pos − v·0.04 and pos − v·0.08 (α 0.3 / 0.15) | **AimLine**: a 2 px dashed line from the nose along the locked aim to the screen edge, `BULLET_RING` α 0.22→0.45 over the telegraph. Dashes 10/6 crawl toward the target at 160 px/s. Body lerps to white | M |
| **Riser** (T2) | Up-pointing `TRIANGLE` half (13, 11) over a crossbar `CAPSULE` half (1, 11), rotated 90°. A barred rocket, deliberately **not** a chevron: the chevron silhouette is reserved for the player family | 26 px | 2 / 0.18 / 5·0.45 | Rises. Thruster flicker below (additive T1) | Edge chevrons (§3.6), then **Flash** 0.4 s | S |
| **Loom** (T3) | Flower: 5 petals (`DIAMOND` half (4, 9)) pointing down at the fan angles around a `CIRCLE` r 6 core | 34 px | 2 / 0.2 / 6·0.45 | Petals breathe ±4° at 1 Hz | **FanGhost**: petals spread open, and `count` dashed 60 px lines show the fan, α 0.25→0.45 | M |
| **Bastion** (T3, ground) | `HEXAGON` r 20, inner `CIRCLE` r 8, barrel `CAPSULE` half (3, 10) along `facing` | 40 px + barrel | 2 at α 0.9 / 0.18 / **2·0.3** (on the ground, so barely glowing) | Rides the grid at 1.0×. The barrel tracks per `aim` | **Glow**: the barrel lerps to white, and a muzzle `CIRCLE` grows r 0→4 in magenta, α 0.6 | M, plus a crater: `HEXAGON` outline in `DEAD` α 0.4 that scrolls away with the ground |
| **Bulwark** (T3) | `CHAMFER` half (36, 32), chamfer 12. Inner `CIRCLE` core r 12. 4 armour notches (`RECT` half (6, 2)) on the flanks | 72×64 | 2.5 / 0.16 / 10·0.35 | Slow 0.3 Hz glow breathing | **Ring**: the core swells to r 16, and `count` (18) magenta dots (r 2) sit on a ring of r 40 at the real bullet angles. **Glow** for the aimed shot | M (largest regular); shake 3 / 0.2 |
| **Sapper** (T2) | `HEXAGON` r 10 with 3 leg `CAPSULE`s half (1, 5) | 24 px | 1.5 / 0.2 / 4·0.4 | Legs scuttle (±0.3 rad at 6 Hz). In its last 2 s before self-destruct, the outline pulses `WARN` faster (2→6 Hz) | **Glow** 0.4 s | S |

### 3.5 Sentinel and bosses: the part grammar

Every boss collider in GD §10 has one of four visual roles. Contact-lethal
colliders always look brighter than decoration.

| Role | Which GD element | Look |
|---|---|---|
| **Core** (weak point) | `core` | `HOT_CORE` solid `CIRCLE` at the collider radius, with a T3 glow 12 / 0.8 pulsing 0.6↔1.0 at 1.2 Hz. When `invulnerable` (entrance, or the 2.0 s after a phase break): fill α 0.3 plus a white `HEXAGON` shield outline at r + 8, α 0.4, rotating |
| **Part** (emitter) | pods, wings, arms, pylons, cannons | T3 outline 2.5, fill α 0.2, glow 8 / 0.5, at the collider radius. A part's own telegraph lerps it to white |
| **Hull** (decorative, not lethal) | Everything else | T4, stroke 2 at **α 0.7**, fill α 0.10, glow 6 / 0.2. Never hit-flashes |
| **Destroyed** | `alive == false` | Outline becomes `DEAD` α 0.5, with no fill or glow, and sparks every 0.5 s. A Death-L shatter plays when it dies |

The boss's `phase` changes the hull's details, never its colours.

| Boss (GD) | Hull silhouette | Colliders drawn as | Phase looks |
|---|---|---|---|
| **Sentinel** (S2), **Mk II** (S3); 130×90 | `CHAMFER` half (40, 30), chamfer 10, plus two swept-back wing plates (`TRIANGLE` half (22, 14), rot ±1.9) | Core r 26 at (0, 0). Wings `HEXAGON` r 16 at (±50, +8) | Mk II adds a second hull outline inset 4 px. On escape, the core dims as it leaves |
| **Warden** (S1); 220×120 | A gate: `CHAMFER` half (70, 40), chamfer 16. A crest `ARC` r 60 sweeping 2.2 rad above. An iris: 6 `TRIANGLE` blades around the core | Core r 30. Pods `HEXAGON` r 20 at (±80, +12) | P2: the arms unfold over 1.0 s. Two `RECT`s half (110, 8) at x ±170 reach 560 px wide. The Shutter-Wall "gap bracket" telegraph is two magenta `RECT` 2×20 ticks on the arm at the gap edges. Gate Fan: iris blades open and 7 ghost lines show |
| **Crucible** (S2); 260×180 | A smelter: `CHAMFER` half (90, 60), chamfer 24, and a 5-bar grate (`CAPSULE` half (3, 22)) across the core | Core r 34 behind the grate. Ladle arms at (±110, +40): an `ARC` bowl r 24 (sweep 2.4) on a `CAPSULE` arm | P2: grate bars slide up 40 px over 0.6 s. Sapper hatches (`RECT` half (10, 4)) glow white before a drop. P3: surviving arms break off (Death-L, no bonus), and 4 top plates (`RECT`) fly off. Beams per §3.6 |
| **Megalith** (S3, final); 380×300 | `HEXAGON` r 120 hull, with an inset `DIAMOND` half (70, 90) counter-rotating at 0.1 rad/s and 6 radial spokes | Core r 40. Pylons: `CAPSULE` half (10, 34) with a `HEXAGON` r 22 cap at (±150, +10). Cannons `HEXAGON` r 22 with barrels at (±70, +100) | P3 "cracks": 7 crack lines (`CAPSULE` 1 px in `HOT_CORE` α 0.8) across the hull, glowing 6 / 0.5. OVERLOAD: §6.5 banner. Lattice ghost rows: the first row is drawn as magenta α 0.3 dots |

### 3.6 Enemy bullets, beams and warnings. Bullets on L10, always on top

| GD kind | Shape | Visual | Composition (core ratio / keyline / glow) | Extra |
|---|---|---|---|---|
| Pellet (r 3) | `BULLET_ORB` | R 4.5 (9 px) | 0.5 / 1.5 / 5·0.35 | – |
| Needle (r 2.5) | `BULLET_RICE`, rot from velocity | half (2.5, 7): 5×14 (2.5 wide so it is not smaller than the hitbox) | 0.45 / 1.5 / 5·0.35 | – |
| Orb (r 5) | `BULLET_ORB` | R 7.5 (15 px) | 0.45 / 1.5 / 6·0.35 | – |
| Heavy (r 9) | `BULLET_ORB` | R 13 (26 px) | 0.35 / 2 / 8·0.4 | A white `DIAMOND` half (3, 3) spinning 2 rad/s inside. Before bursting (last 0.25 s) the ring swells by 15% |
| Beam (width 30–36) | `CAPSULE` composite | Width = GD `width` | White core 1/3 of the width, magenta outside, keyline 2, glow 10 | State **Telegraph**: a 1 px `DASHED` line at α 0.30, then a solid 2 px line at α 0.6 for the last 0.15 s, plus GD's inward arrows (`CHEVRON` 6×5) for pincers. **Active**: the full beam, with a 0.06 s width ramp-in. **Fading**: width → 0 over its duration |

- **Spawn** (`EnemyFired`): scale 0.5→1 over 0.06 s, plus a magenta ring
  (r 6, α 0.5) at the muzzle for 0.12 s.
- **Cancel** (`BulletsCancelled`, non-Megablast): shrink over 0.10 s with a
  white pop. If the cause pays shards, the pop is gold.

**Edge warnings** (GD `edge_warnings`, 1.2 s):
- A `CHEVRON` half (6, 5) pointing inward at the entry offset, in that
  enemy's tier colour, α 0.4↔1.0 at 3 Hz.
- Bottom-edge warnings sit at y 740, above the bottom HUD.
- Telegraph shapes never carry a white core or a keyline, so they can never be
  mistaken for bullets.

### 3.7 Pickups (L7; solid-filled = collectable)

| Kind (GD §6) | Shape and motion | Look |
|---|---|---|
| Chip1 (r 5) | `DIAMOND` half (4, 5). Coin-flip: half.x × max(0.25, \|cos 3πt\|), seeded phase | Stroke 1 `GOLD_HI`, fill `GOLD` α 0.85, glow 4 / 0.4 |
| Chip5 (r 7) | `HEXAGON` r 7 flipping at 1 rev/s, with a `GLINT` half (6, 6) every 1.2 s | Stroke 1.5, glow 6 / 0.5 |
| Shard (from a cancel) | `DIAMOND` half (3, 3.5) | As Chip1. It is born as the morph from a bullet (§4.2) |
| Power Core | `HEXAGON` r 10 (stroke 2 white, fill α 0.1). Inner `CIRCLE` r 4 in `YOU_CYAN`, pulsing 1.5 Hz. 3 `TRIANGLE`s half (2.5, 3) orbit at r 16, 2 rad/s | Glow 10 / 0.8. Blinks at 4 Hz in its last 3 s (`ticks_left`) |
| Homing trail (`homing`) | A `CAPSULE` trailing the pickup, length min(\|v\|·0.03, 18) | Additive `GOLD` α 0.35 |
| Collection line (`collect_line_y`) | A `DASHED` `CAPSULE` 0.75 px across the full width, plus `DIAMOND` half (3, 3) markers at x 8 and x 592 | `GOLD` α 0.22. On `CollectLineTriggered` it brightens to α 0.6 for 0.2 s |
| Collect pop | A ring r 3→10 over 0.15 s, at the ship | `GOLD` α 0.6 |

---

## 4. VFX catalogue (game feel)

All FX are additive, sit on L8 (below bullets), and are pure functions of age
in **world time** (§7.8), so they freeze for pause and hitstop.

### 4.1 Effects

| Effect | Trigger (GD §14.1) | Visual | Life |
|---|---|---|---|
| Hit spark | `EnemyDamaged`, `BossDamaged` | 3 `CAPSULE`s (0.6 × 2–3.5) in a ±50° cone pointing back down the shot's path, 120–220 px/s, drag 6/s, white → tier colour | 0.12–0.20 |
| Death S | `EnemyDied`, size S | Flash disc r 12 (α 0.7→0 over 0.06 s). A tier-colour ring r 6→28 (stroke 2→0.5) over 0.25 s. 4 edge shards at 90–160 px/s, spinning 4–10 rad/s | 0.35 |
| Death M | Size M | Flash r 20 over 0.08 s. A ring r 8→48 over 0.35 s, plus a second ring r 4→32 delayed 0.06 s. **Vector shatter**: each edge of the silhouette (≤ 10) flies out at 60–140 px/s, spinning and fading | 0.5 |
| Death L | `BossPartDestroyed`, `BossExplosion{size}`, Sentinel kill | Flash r 60 over 0.10 s. 3 rings r 10→90 over 0.5 s, staggered 0.07 s. 16 shards. 3 seeded secondary M bursts within 0.4 s | 0.9 |
| Megablast kill | `EnemyDied{by_megablast}` | Same as the size class, but the shards are white instead of tier colour | – |
| Player hit | `PlayerHit` | Ship goes white for the hitstop. A white ring r 8→60 (α 0.6) over 0.3 s. The HUD hull segment shatters. A `WARN` border pulse (80 px band only, α 0.22) over 0.3 s. The 64 px cancel shows as white pops | 0.3 |
| Player death | `PlayerDied` | Chevron and canopy shatter into 10 `YOU_CYAN` shards (60–180 px/s, life 0.9 s). Flash disc r 40 over 0.12 s. A white→cyan ring r 0→140 over 0.6 s. A playfield veil of additive white ≤ 0.12. The reticle lingers 0.3 s, then pops. Drones shatter | 1.0 |
| Graze | `Graze` | 2 `CAPSULE`s (0.6 × 2.5) in `YOU_HI` at the bullet's closest point, perpendicular to it. The graze-ring arc flashes. At most 24 alive | 0.10 |
| Megablast ready | `MegablastReady` | HUD pip pop (§6.4), plus a ring r 10→34 around the ship in `POWER`, α 0.5 | 0.3 |
| Chain milestone | `ChainMilestone` | HUD counter scales 1.3→1 over 0.15 s. The ×n badge flashes white | 0.15 |
| Extend | `Extend` | The new lives icon pops in with a ring, and "EXTEND" in LABEL `YOU_HI` appears beside it for 1.5 s | 1.5 |
| Power core | `PowerCoreDropped` / `Recovered` / `Expired` | Drop: a ring r 4→30 in white. Recovered: a cyan ring r 10→50 and the HUD tier icon pops. Expired: an S shatter in `DEAD` | 0.3 |

### 4.2 Megablast (the signature moment)

The visuals follow the sim's `shockwave{x, y, radius}`: 1,250 px/s, 0.8 s.

| t | Event |
|---|---|
| 0 | Hitstop (GD: 8 ticks). **One** playfield flash: additive `POWER` 0.22, decaying as (1 − t/0.25)² |
| 0–0.8 | Ring at the sim's radius: stroke 6→2, `POWER` core, glow 18 / 0.6 in `POWER_FRINGE`. A second ring trails 40 px behind in `YOU_CYAN` α 0.5. 16 radial speed lines (`CAPSULE` 1 × 12–30) burst out over the first 0.3 s |
| As the wavefront reaches each bullet | The sim converts it to a Shard. The render morphs magenta ring → gold diamond over 0.12 s, plus one gold `GLINT` (≤ 256 glints) |
| 0–0.4 | Background structure lines ×1.8 (L ≤ 0.085) |
| 0–0.35 | Shake 6 px (the maximum allowed) |
| 0.3 → | Shards home on the ship at 700 px/s (sim), drawing homing trails: a gold stream into the ship |

### 4.3 Phase change, boss defeat, white-out

- **`BossPhaseChanged`**:
  - The shield appears on the core for the 2.0 s of invulnerability.
  - The hull outline lerps to white twice, 0.35 s apart.
  - The HUD phase pip shatters and the bar sweeps full over 0.6 s.
  - Shake 3 / 0.25.
  - The cancel shows as gold pops (1-credit shards).
- **Defeat chain**: each `BossExplosion{size}` plays a Death-M or Death-L at its
  position, with continuous shake 2 px during the chain. On `BossDefeated`:
  - Full vector shatter (≤ 64 shards, life 1.2 s).
  - A shockwave ring r 0→700 over 0.8 s.
  - The single big flash, `POWER` 0.25.
  - Shake 6 / 0.5.
  - Vacuum trails stream to the ship.
- **Megalith "white-out"** (GD): **not a flash**. A ≥ 1.0 s ramp of the
  additive veil up to 0.85, hold 0.5 s, then ≥ 0.8 s down into the Victory
  tally. Slow ramps are outside the flash rules.

### 4.4 Hitstop cue

Hitstop durations come from GD (sim-side). On `Hitstop{ticks}`, the renderer:
- freezes world-time FX
- pins interpolation alpha
- holds the struck collider's white flash for the whole stop

The renderer never adds slow-motion or time scaling of its own.

### 4.5 Screen shake (rationed)

| Source | Amplitude (px) / duration (s) |
|---|---|
| Megablast | 6 / 0.35 |
| Boss defeated | 6 / 0.5 |
| Player death | 5 / 0.3 |
| Player hit | 4 / 0.2 |
| Phase change | 3 / 0.25 |
| Bulwark death, Death-L | 3 / 0.2 |
| Defeat chain | 2 / continuous |
| **Never** | Shots, enemy damage, **boss damage** (this removes v1's near-constant shake), S/M deaths, grazes |

- Concurrent shakes take the max. Each decays as A·(1 − t/d)².
- The offset is seeded value noise at 30 Hz, interpolated.
- It applies at 1× to world layers, 0.5× to the background and 0× to the HUD.
- `MEGABLAST_REDUCE_MOTION=1` sets shake and flashes to 0 (there is no
  settings menu, by REDESIGN §9).

### 4.6 Photosensitivity limits (`FlashLimiter`, unit-tested)

- Playfield flash ≤ **0.25** additive white.
- Never a full-screen red flash. Warning tints are confined to the 80 px border
  band, at α ≤ 0.25 and ≤ 1.5 Hz.
- At most **3 flashes in any 1 s**. A request less than 0.34 s after the last
  flash merges (max of the two) and does not retrigger.
- Small elements (under 2% of screen area) may blink up to 12 Hz. Large text
  and bands pulse with a sine at ≤ 1.5 Hz, never a hard blink.

### 4.7 Budget, and why FX never hide bullets

| Limit | Value |
|---|---|
| FX layer (L8) | 1,280 instances |
| Hit sparks alive | ≤ 96 |
| Graze sparks alive | ≤ 24 |
| Megablast glints | ≤ 256 |
| Defeat shards | ≤ 160 |
| Per-event instances | S 6, M 14, L 32 |

When the layer is full, drop in this order: hit sparks, then graze sparks,
then S deaths. Never drop Megablast, phase or defeat effects.

FX cannot hide bullets because:
- FX are additive.
- FX draw below bullets.
- Bullets carry their own dark keyline.
- C8 dims FX at high bullet counts.

---

## 5. Backgrounds

Four layers plus a vignette per sector. They are driven by GD's `bg_scroll_y`,
which keeps moving during holds. Speed comes from `scroll_speed`.

| Layer | Parallax | Halo Drift | Foundry Ward | The Core |
|---|---|---|---|---|
| B1 distant body | 0.03 | The Halo: an `ARC` r 900 centred at (300, 1500), stroke 2, glow 24 / 0.04. Only its crest shows, near the bottom, rotating 0.01 rad/s | Furnace sun: `CIRCLE` r 240 at (470, −60), stroke 2, fill α 0.03, with 6 hatch `CAPSULE`s | Core iris: `CIRCLE`s r 120 / 180 / 240 at (300, −80), plus 6 `ARC`s counter-rotating at ±0.05 rad/s |
| B2 stars | 0.12 and 0.25 | 90 + 140 points, r 0.5–1.0 | 40 + 60 points, plus 40 ember motes rising 20–40 px/s (r 0.5, α ≤ 0.35) | 70 + 100 points, plus violet dust drifting 6 px/s |
| B3 megastructure | 0.55 | Orbital truss: rails at x 36 / 564, braces every 160 px, passing ring `ARC`s r 700 | H-beam rails at x 60 / 540 with rivets every 32 px. Hazard `CHEVRON` rows. Pipes with `ARC` elbows | Honeycomb of `HEXAGON`s r 48. Spokes toward a vanishing point at (300, −400) |
| B4 ground grid | 1.0 (Bastions ride it) | Horizontal lines every 64 px, vertical every 96 | Same | Same |
| Vignette | – | `VIGNETTE` in the sector void, strength 0.45, normalised radius 0.55→1.05, top of L2 | Same | Same |

- **Speed**: near stars are streak capsules with half-length
  0.5 + scroll_speed·0.012. A render-side multiplier eases to 4× over 0.3 s
  during the intro fly-in, the Victory fly-out and the Megablast. Rush
  segments (GD 90–100 px/s) lengthen streaks naturally. Bastions and the grid
  share 1.0×, so the ground reads as solid.
- **Determinism**: each layer is generated per 800 px chunk from
  `hash(sector, layer, chunk)`. A layer is a pure function of
  (sector, bg_scroll_y, world_time). Background animation freezes on pause.
- **Caps**: C4 applies (B1, B3, B4 L ≤ 0.045; stars ≤ 0.32 and ≤ 2 px).

---

## 6. Typography and UI

### 6.1 Fonts (OFL; bundled; no system fonts)

| Role | Face | Why |
|---|---|---|
| Display | **Orbitron** variable (wght 400–900) | Geometric and engineered. A sibling to the vector logo |
| Numerals | **Share Tech Mono** | Monospace, so digits never jitter |
| Labels / body | **Chakra Petch** SemiBold | Squared, technical, readable at 10–15 px |
| Not shipped | Rajdhani SemiBold | Too condensed at body sizes. Saves 390 KB. Three faces is enough |

cosmic-text 0.19 applies Orbitron's `wght` axis from `Attrs::weight`
(verified), so one file serves weights 600–800. `Attrs::letter_spacing` is in
em.

### 6.2 Type scale

| Style | Face / weight | Size / line | Tracking (em) | Default colour |
|---|---|---|---|---|
| D-XL | Orbitron 800 | 44 / 48 | 0.22 | `UI_TEXT` |
| D-L | Orbitron 700 | 28 / 34 | 0.25 | `UI_TEXT` |
| D-M | Orbitron 600 | 16 / 20 | 0.30 | Context |
| NUM-L | Share Tech Mono | 22 / 24 | 0.04 | `UI_TEXT` |
| NUM-M | Share Tech Mono | 16 / 18 | 0.04 | Context |
| NUM-S | Share Tech Mono | 14 / 16 | 0.04 | `UI_DIM` |
| LABEL | Chakra Petch 600, caps | 10 / 12 | 0.16 | `UI_DIM` |
| BODY | Chakra Petch 600 | 13 / 18 | 0.02 | `UI_TEXT` α 0.9 |
| ITEM | Chakra Petch 600 | 15 / 18 | 0.04 | `UI_TEXT` |
| HINT | Chakra Petch 600 | 11 / 14 | 0.10 | `UI_DIM` |

- The minimum size is 10 px.
- Numerals over the playfield get a shadow copy at (+1, +1) in `VOID` α 0.85.
- Score is 9 digits, with leading zeros in `UI_FAINT`.
- Credits use thousands separators.

### 6.3 Logo: drawn as vector strokes in the quad pipeline

"MEGABLAST" is 50 `CAPSULE` strokes on a 4×6 grid per letter, with 45°
chamfers and a 5.5-unit advance. At unit = 10 px it is 480×60, centred at
(300, 210). Each stroke has a 3 px `#F2FEFF` core and a 14 px `YOU_CYAN` glow
at 0.35. Thin `UI_FAINT` dimension rules sit 14 px above and below, with end
ticks.

Strokes, as grid points:

| Letter | Strokes |
|---|---|
| M | 0,6→0,0→2,3.2→4,0→4,6 |
| E | 4,0→0,0→0,6→4,6; 0,3→3,3 |
| G | 4,1→3,0→1,0→0,1→0,5→1,6→3,6→4,5→4,3→2,3 |
| A | 0,6→0,2→2,0→4,2→4,6; 0,4→4,4 |
| B | 0,6→0,0→3,0→4,1→4,2→3,3→0,3; 3,3→4,4→4,5→3,6→0,6 |
| L | 0,0→0,6→4,6 |
| S | 4,0→1,0→0,1→0,2→1,3→3,3→4,4→4,5→3,6→0,6 |
| T | 0,0→4,0; 2,0→2,6 |

Motion:
- **Draw-on** at boot: strokes in order over 1.2 s, each growing from its start
  point over 0.08 s.
- **Idle**: glow breathes 0.25↔0.40 over 3 s. A scan beam (a white `CAPSULE`
  520×1) sweeps down through the logo every 5 s, over 0.4 s.
- **Echo**: every 6 s, a white ring expands from behind the logo
  (r 0→340 over 1.2 s, α 0.2). This is the Megablast motif in light.

### 6.4 HUD: edges only. The field 70 < y < 740 stays clear except for the hint line

| Element | Position | Spec |
|---|---|---|
| Top scrim | y 0–56 | `GRADIENT_V`, `VOID` α 0.55 → 0 |
| Score | LABEL at (12, 6); NUM-L at (12, 16) | `NewHighScore`: the HI label turns `YOU_HI` and pulses once |
| Chain | (12, 42) | "CHAIN 37" in LABEL plus "×3" in NUM-M `UI_TEXT`. A timer bar `RECT` 64×3 at (100, 49) in `YOU_CYAN` α 0.8 shows `timer/window`. At count 0 it is hidden. `ChainBroken`: turns `UI_FAINT` and drops 6 px over 0.3 s |
| HI | Centred at (300, 8) | LABEL + NUM-S |
| Sector tag | Centred at (300, 28) | LABEL in `UI_FAINT`: "SECTOR 2 · FOUNDRY WARD" |
| Lives | Right-aligned at x 588, y 14 | Mini `CHEVRON` half (5, 6), stroke 1.5 `YOU_CYAN`, 14 px pitch (max 5) |
| Credits | Right-aligned at x 588, y 30 | `GOLD` `DIAMOND` half (4, 5) + NUM-M `GOLD`. Rolls at ≤ 400 credits/s. The icon pulses on `CreditCollected` |
| Boss bar | Name LABEL and phase pips at (40, 50); bar `RECT` 520×6 at x 40–560, y 62 | Fill `T4_CRIMSON` α 0.9, showing `phase_hp/phase_max_hp`. A white damage ghost at α 0.6 trails after 0.35 s at 0.6 bar/s. Phase pips: `DIAMOND` half (3, 3), filled for each remaining phase. A 1 px `UI_DIM` timeout line under the bar drains with `timeout_ticks_left`. The bar slides in from y −20 over 0.3 s on `BossEngaged`. The same bar serves the Sentinel |
| Hint | Centred at (300, 112) | HINT + keycap from GD `hint` (Focus / Megablast / CollectLine / RearWarning), e.g. "[SHIFT] FOCUS TO THREAD THE FAN". Fades in and out over 0.25 s |
| Bottom scrim | y 744–800 | `GRADIENT_V`, α 0 → `VOID` α 0.55 |
| Hull | LABEL at (12, 760); 3 segments `RECT` 28×9 at x 12 / 44 / 76, y 774 | Full: `YOU_CYAN` α 0.85, glow 4. Empty: 1 px `UI_FAINT` outline. On loss: 4 shards and a 0.1 s white flash. At 1 left: the outline pulses `WARN` at 2 Hz and the label turns `WARN` |
| Megablast | LABEL right-aligned at (588, 760); bar `RECT` 132×8 at x 456–588, y 774; pips `HEXAGON` r 5 at x 440 / 426 / 412 | The bar shows `meter/1000` in `POWER` α 0.9, with a `YOU_HI` leading edge. Pips show `capacity` slots (outline) and `stocks` (filled white). With ≥ 1 stock, the label turns white and a shimmer sweeps the bar every 1.5 s |
| Proximity fade | Bottom groups | When the reticle is within 90 px vertically and 70 px horizontally of a group, the group eases to α 0.3 over 0.15 s |

### 6.5 Screens (GD §12 state machine)

**Menus (shared component).** All GD menus are vertical lists.
- Each item is a `CHAMFER` row 280×36 (chamfer 6), with ITEM text.
- Selected: a `YOU_CYAN` 1.5 px border with glow 6 / 0.5, a 3 px left accent
  bar, and `YOU_HI` text. The highlight eases between rows over 0.08 s.
- Confirm prompts (NO / YES, NO selected) replace the list in place, with a
  `WARN` 1 px rule above them.

**Title**
- Backdrop: the Halo Drift background at 40 px/s (UI time), with decorative
  enemy outlines at α 0.25. No bullets: magenta is lethal-only.
- Logo per §6.3. Tagline "THE STORM PAYS" in D-M `UI_DIM` at y 262.
- Menu (START / QUIT) centred from y 470. HI in NUM-S at y 600. Controls in
  HINT `UI_FAINT` at y 744.
- On START: the logo scales 1→1.06 and fades over 0.35 s, then a beam wipe.

**Attract**
- The real game with its HUD. A small logo (unit 4 px) at the top centre,
  α 0.6. A "DEMO · PRESS ANY KEY" LABEL pulsing at y 720.

**Sector intro** (2.5 s, over live play)
- Two rule lines (1 px, `UI_TEXT` α 0.6) extend from x 300 to 60–540 at y 330
  and y 410 over 0.3 s.
- "SECTOR 2" in D-L at y 346. "FOUNDRY WARD" in D-M, in the sector accent, at
  y 386.
- Out over 2.0–2.5 s.

**Boss WARNING** (3.0 s; 1.5 s for the Sentinel)
- `STRIPES` bands 600×28 in `WARN` α 0.5, at y 318 and y 454, scrolling 80 px/s
  in opposite directions.
- "WARNING" in D-XL at y 368, α 1↔0.55 at 1.5 Hz. The boss name in LABEL at
  y 424.
- `WARN` border tint α 0.18 at 1.5 Hz. In/out 0.25 s.
- If any enemy bullets are live, the overlay runs at ×0.5 α.
- **OVERLOAD** (Megalith) reuses this layout for 1.5 s, using only the top band.

**Sector clear tally** (GD §11)
- A `CHAMFER` panel 440×400 at (80, 180), chamfer 14, `UI_PANEL`, with a
  `UI_RULE` border. It rises 24 px with a fade over 0.3 s.
- "SECTOR CLEAR" in D-L.
- Rows reveal on each `TallyLine`: label in BODY, value in NUM-M, bonus in
  NUM-M right-aligned. Each value counts up over 0.3 s.
- Rank letter (`TallyDone`) in Orbitron 800 at 56 px, in a 64×64 `CHAMFER`.
  It slams in from scale 1.3 to 1 over 0.12 s. S = white with a cyan glow,
  A = `YOU_HI`, B–D = `UI_DIM`.
- Prompt "CONFIRM · SHOP" appears after 1.0 s.

**Shop** (GD §6.4: 8 items plus LAUNCH; calm)
- Backdrop: the cleared sector's background at 25% speed under a `UI_PANEL`
  α 0.6 scrim.
- Header: "SHOP" in D-L at (32, 28). Credits right-aligned at x 568 in NUM-L
  `GOLD`. A rule at y 76.
- Cards: 9 `CHAMFER` rows 536×54 (chamfer 8) at x 32, from y 88 with a 60 px
  pitch, ending at y 628.
- Each card: a 40×40 SDF icon in `YOU_CYAN`, the name (ITEM) at (+56, +7), a
  description (BODY `UI_DIM`, ≤ 52 characters) at (+56, +29), level pips
  (`RECT` 6×6 per level), and the price in NUM-M `GOLD` right-aligned at +520.
  Icons: Cannon 3 capsules, Wing 2 chevrons, Tail a down capsule, Drone a
  diamond, Magnet an arc + gold diamond, Capacitor 3 hex pips, Repair a hull
  segment, Ship a chevron.
- Below the cards: a detail strip at y 640–700 for the selected item's full
  text and sell value (BODY), then the hint bar at y 764.

| State | Treatment |
|---|---|
| Selected | `YOU_CYAN` border and glow, accent bar, fill `#0E1830` α 0.9 |
| Can't afford | Price `GOLD` α 0.4 |
| `ShopPurchaseFailed` | The card shakes ±4 px (3 cycles, 0.18 s), the price flashes `WARN` for 0.2 s, and the reason shows in HINT `WARN` for 1.5 s: NOT ENOUGH CREDITS / MAX LEVEL / HULL FULL / ONE PER VISIT / MAX SHIPS |
| Owned / max | Name in `UI_DIM`, "MAX" tag in LABEL `YOU_CYAN` |
| Hold-to-sell | A `GOLD` capsule under the price fills with `sell_hold` (0–1), labelled "SELL ◆n" |
| `ShopItemBought` | Card flashes white α 0.35 for 0.1 s. 6 gold diamonds fly from the counter to the card over 0.25 s. The counter rolls down. A pip pops 1.6→1 |
| `ShopItemSold` | Gold flies from the card to the counter, which rolls up |
| LAUNCH (last row) | "LAUNCH · SECTOR 3: THE CORE", with a chevron icon and a cyan accent |

**Pause**
- A scrim (`UI_PANEL` α 0.6) fades in over 0.12 s over the frozen scene.
- A centred `CHAMFER` card 320×240: "PAUSED" in D-L, then the menu RESUME /
  RESTART RUN / QUIT TO TITLE.

**Game over**
- Over GD's 2.0 s fade, the scrim ramps 0→0.75.
- "GAME OVER" in D-XL at y 300, with rules drawing out over 0.4 s.
- Score in NUM-L ×1.3 at y 372. "NEW RECORD" in LABEL `YOU_HI` with a cyan
  underline when it is one. Sector reached and best chain in BODY.
- Menu RETRY / TITLE.

**Victory**
- The ship flies out over 2.0 s with streaks ×4.
- After the white-out (§4.3), the final tally uses the tally layout plus lives
  and leftover-credit lines. "VICTORY" in D-XL.
- The logo echo ring plays once.

### 6.6 Transitions

| From → to | Effect | Duration (s) |
|---|---|---|
| Boot → Title | Logo draw-on | 1.2 |
| Title → Intro; Shop → Intro; Tally → Shop; GameOver / Victory / Attract → Title | **Beam wipe**: a white `CAPSULE` 600×2 (glow 10) sweeps down, covering behind it with `VOID`. The state swaps, then the beam sweeps again, revealing | 0.25 + 0.25 |
| Playing ⇄ Paused | Scrim fade | 0.12 |
| WARNING overlay | In / out | 0.25 / 0.25 |
| Defeat → Tally | Panel rise | 0.3, after GD's 1.0 s hold |

---

## 7. Render technology plan

### 7.1 Structure (`src/render/**`; `src/game` stays wgpu-free)

The renderer is split into a **pure CPU frame builder** and a **GPU submitter**:

```
mod.rs         Renderer: device, pipeline, buffers; new / new_headless / render_to_view / resize
frame.rs       build_frame(&FrameInput) -> FrameData { instances, ranges, texts }   (pure; unit-tested)
palette.rs     sRGB tokens, srgb<->linear, sector ambients
shapes.rs      Instance, ShapeId, flags, helpers (circle(), capsule_between(), ...)
shader.wgsl    include_str!
layers.rs      InstanceSink: per-layer budgets, clamping, drop counters
fx.rs          FxRecord ring buffer; effects as functions of age
background.rs  entities.rs  hud.rs  screens.rs  logo.rs  text.rs  viewport.rs
```

`build_frame` takes no GPU types. CI can assert, without a GPU, that the same
input produces byte-identical instance data.

### 7.2 Instance layout (48 bytes; `const _: () = assert!(size_of::<Instance>() == 48);`)

| Field | Type | Location / format | Meaning |
|---|---|---|---|
| `center` | `[f32; 2]` | 1, `Float32x2` | Logical px |
| `half` | `[f32; 2]` | 2, `Float32x2` | Shape half-extent, excluding stroke and glow |
| `rot` | `f32` | 3, `Float32` | Radians, clockwise, 0 = up. For a velocity: `atan2(vx, −vy)` |
| `shape` | `u32` | 4, `Uint32`, `@interpolate(flat)` | Bits 0–7 id. Bit 8 `ADDITIVE`. Bit 9 `DASHED` (10 on / 6 off along local y). Bit 10 `GLOW_FROM_FILL` |
| `p` | `[f32; 4]` | 5, `Float32x4` | Stroke px, glow radius px, glow intensity, shape param |
| `c1` | `[u8; 4]` | 6, `Unorm8x4` | Stroke / ring colour: sRGB bytes, straight alpha |
| `c2` | `[u8; 4]` | 7, `Unorm8x4` | Fill (bullets and reticle: the white core) |

The vertex shader expands the quad by `0.5·p.x + p.y + 1.5` so glow never clips.
Quads are oriented, so long diagonal lines stay cheap. Positions map to
`(x/300 − 1, 1 − y/400)` inside the letterbox viewport.

### 7.3 Fragment shader (core)

```wgsl
let d   = sdf(id, v.local, v.half, v.p.w);          // exact SDFs (rounded box, hexagon, isosceles, rhombus, arc, capsule, polygon)
let aa  = max(fwidth(d), 1e-3);                     // logical px per physical px: HiDPI-correct AA
let sw  = 0.5 * v.p.x;
let fill   = saturate(0.5 - d / aa) * v.c2.a;
let stroke = select(0.0, saturate(0.5 - (abs(d) - sw) / aa), sw > 0.0) * v.c1.a;
var rgb = v.c2.rgb * fill;                     var a = fill;              // premultiplied
rgb = rgb * (1.0 - stroke) + v.c1.rgb * stroke; a = a * (1.0 - stroke) + stroke;
if (v.p.y > 0.0) { let t = saturate((d - sw) / v.p.y);
                   rgb += glow_rgb * v.p.z * (1.0 - t) * (1.0 - t) * step(0.0, d - sw + aa); }
if ((v.shape & ADDITIVE) != 0u) { a = 0.0; }
return vec4(rgb, a);
```

The composites are layered "over", in order:
- `BULLET_*`: the `INK` keyline (d < p.x; a shader const mirrored from the
  palette), then the c1 ring (d < 0), then the c2 core (d < −R(1 − p.w)), then
  the c1 glow outside the keyline.
- `RETICLE`: the core disc, a `VOID` gap, the ring, then the 4 ticks (abs-fold
  plus a 45° rotation).

### 7.4 Blending: one premultiplied pipeline

**Decision:** a single pipeline with
`BlendState { color: One + OneMinusSrcAlpha (Add), alpha: same }`.

Why: an output of (rgb, a) composites "over" and (rgb, 0) is purely additive,
so fills, dark keylines and glow share one pipeline, even within one fragment.
Draw order is exactly the CPU order, so no separate additive pass can break
"bullets on top". The ≤ 3 draw-call budget (docs/megablast.md) still holds.

### 7.5 Layers and draw calls

| Layer | Contents | Budget |
|---|---|---|
| L0 | Playfield void rect, B1 | 32 |
| L1 | B2 stars | 320 |
| L2 | B3, B4, vignette | 256 |
| L3 | Ground: Bastions, craters | 96 |
| L4 | Player shots, muzzle flashes | 384 |
| L5 | Air enemies, Sentinel, bosses (hull → parts → core) | 384 |
| L6 | Telegraphs, beam telegraphs, edge warnings, collection line | 192 |
| L7 | Pickups, homing trails | 320 |
| L8 | FX (additive) | 1,280 |
| L9 | Tethers, drones, ship, engine, graze ring, then the **reticle** | 32 |
| L10 | **Enemy bullets and active beams** | 512 |
| L11 | HUD and screen quads | 384 |
| L12 | Above text: beam wipe, covers | 128 |

The buffer holds 4,608 instances (221 KB). Each frame writes only the used
range.

- **Draw 1**: L0–L11.
- **Draw 2**: glyphon text.
- **Draw 3**: L12.

Shake is added CPU-side: 0.5× for L0–L2, 1× for L3–L10, 0× for L11–L12.

### 7.6 Post-processing: **none**

- **Bloom: no.** Analytic glow already reads as bloom at zero extra passes; a
  real bloom would smear dense bullets into magenta haze (against C2/C8) and
  cost render targets, ~350 lines and milliseconds on llvmpipe. Revisit only if
  review finds the glow flat, as bloom on L8 alone, ≤ 1.5 ms.
- **Scanlines / CRT: no.** They cost bullet contrast and moiré under
  non-integer letterbox scales.
- **Vignette: yes**, as an L2 instance, so it never darkens a bullet.
- **Fallback:** `MEGABLAST_FX=lite` (glow radii and FX caps ×0.5), built only if
  step 11 fails its perf gate. Snapshots always pin full quality.

### 7.7 Letterboxing and HiDPI text

- **Viewport**:
  `s = min(W/600, H/800)`,
  `vp = (round((W − 600s)/2), round((H − 800s)/2), 600s, 800s)`.
  Clear the surface with `LETTERBOX`, then call `set_viewport(vp)` and
  `set_scissor_rect(vp)`. The first L0 instance fills the playfield with the
  sector void.
- **Text**: buffers are shaped in logical metrics.
  `TextArea { left: vp.x + x·s, top: vp.y + y·s, scale: s, bounds: vp }`.
  glyphon rasterises at scale `s`, so text is crisp at 2×. The `Viewport`
  resolution is the full surface. This fixes v1's half-size, misplaced HUD.
- **Window** (main.rs): keep the 600×800 logical default and add a minimum
  inner size of 300×400.

### 7.8 Time (dt-based, pause-aware)

| Clock | Source | Used by |
|---|---|---|
| `ui_time` | Real time, dt clamped to [0, 0.1] | Screens, logo, HUD tweens, title. Always advances |
| `world_time` | Interpolated sim world clock | Gameplay FX, idle animation, blinks, background |

`world_time` needs one field the sim does not have yet (see §7.12). It stops
for pause and hitstop.

This replaces v1's per-frame `APPROX_FRAME_DT`, which ran effects 2.4× fast at
144 Hz and kept animating while paused.

### 7.9 Seeded render RNG

The `rand` crate is no longer used in `src/render`. Seeds:

| Use | Seed |
|---|---|
| FX | `SplitMix64(hash(game.seed, event_tick, event_index, salt))` |
| Background chunks | `hash(sector, layer, chunk)` |
| Idle phase | `hash(entity id)` |
| Shake | Value noise seeded by its start tick |

The same seeded run plus the same frame times produces an identical PNG.

### 7.10 Budgets and clamping

`InstanceSink::push(layer, inst) -> bool`:
- When a layer is full, it returns false and counts the drop. Priority follows
  §4.7.
- L10 is sized above GD's 300-bullet engine cap.
- It never panics and never writes past the buffer. v1's side-shot overflow
  panic becomes structurally impossible.
- Debug builds log drops once per second. The snapshot tool prints them.

### 7.11 Fonts

- Files: `assets/fonts/Orbitron-Variable.ttf` (renamed from
  `Orbitron[wght].ttf`), `ChakraPetch-SemiBold.ttf`,
  `ShareTechMono-Regular.ttf`, and `OFL-<Family>.txt` for each.
- Load with `include_bytes!` into an empty `fontdb::Database`, then
  `FontSystem::new_with_locale_and_db("en-US".into(), db)`. There is no system
  font scan: startup is faster and text renders identically everywhere.
- Text buffers are cached by (string, style) and reshaped only on change.
- README gets a font credit line.

### 7.12 Interpolation and the sim contract

GD §14 already provides `prev_x/prev_y`, `facing`, telegraphs, `hit_flash`,
parts, `shockwave`, `sell_hold`, `edge_warnings` and `collect_line_y`. Render
asks for only these additions:

1. **main.rs**: take the `prev` snapshot inside the tick loop, before each
   tick. Today it is taken once per frame, so frames with 0 ticks interpolate
   nothing.
2. **Tick-stamped events**: `frame_events: Vec<(u64, GameEvent)>`, so FX spawn
   at their true time.
3. **`Game.world_ticks: u64`**, which advances only on unpaused, non-hitstop
   ticks. It is the FX clock.
4. **Interpolation**: draw at `lerp(prev, cur, alpha)`. For bullets and shots,
   which have velocity, draw at `pos − v·(1 − alpha)·FIXED_DT` instead.
5. **Hitstop**: during a hitstop, alpha = 1.

### 7.13 Snapshot seam (keep it working)

The Tools Engineer is adding a headless constructor and a draw-to-view
function. The render rework keeps their shape, whatever final names land:

- `Renderer::new_headless(w, h)`: no surface, an `Rgba8UnormSrgb` target with
  `RENDER_ATTACHMENT | COPY_SRC`.
- `Renderer::render_to_view(&mut self, view, size, &FrameInput)`: the **only**
  drawing path. The windowed `render()` is just acquire → render_to_view →
  present.
- Pipelines are built per target format.
- `FrameInput { game, prev, alpha, ui_dt, events, quality }`, with no hidden
  globals.
- CI builds the headless path. Every §8 step is verified through it.

---

## 8. Implementation order and acceptance

Each step keeps fmt, clippy and tests green, and is checked with snapshot
PNGs. Steps 3–6 can run on the v1 sim with hand-assembled scenes until GD's
sim lands.

**Scenes:**

| Scene | Purpose |
|---|---|
| `gallery` | Every shape id × 3 sizes × 4 rotations |
| `showcase` | Every entity, plus 160 bullets of all kinds |
| `focus_graze` | Focus mode with grazes |
| `megablast_{05,20,50}` | Megablast at t = 0.05 / 0.20 / 0.50 s |
| `roster` | Each kind normal, hit-flashed and damaged |
| `boss_{sentinel,warden,crucible,megalith}_p{n}` | Each boss in each phase |
| `hud_states` | All HUD states |
| One per screen, plus `wipe_mid` | Screens and a mid-transition frame |
| `sector_{1,2,3}` | Backgrounds |
| `stress` | 300 bullets, 1,000 FX, a boss |
| `letterbox_1000x700`, `hidpi_1200x1600` | Window sizes |

| # | Step | Acceptance |
|---|---|---|
| 1 | Colour pipeline (`palette.rs`, linearisation, clear colours) | The void pixel is `#05070E` ±1. Every token's probe swatch samples at its hex ±1. Round-trip test passes |
| 2 | Letterbox, HiDPI text, bundled fonts | 1000×700: a 525×700 playfield at x 237–762, `#020308` bars, all text inside. The 1200×1600 capture, downsampled 2×, matches the 600×800 capture (mean abs diff < 2/255). Orbitron 800 is visibly heavier than 400 |
| 3 | Instance v2, SDF shader, premultiplied blend, `InstanceSink` | `gallery`: anti-aliased edges with no stair steps over 1 px, no clipped glow, additive overlaps brighter. A push of 10,000 instances does not panic and reports drops. Size test = 48 bytes |
| 4 | Readability core: reticle, ship, focus ring, shots, 5 bullet kinds, pickups | `showcase`: connected-component count of bullets ≥ 160; every bullet's centre pixel is `#FFFFFF`; a bullet over an explosion keeps its keyline; the reticle is visible during the invulnerability blink; the reticle disc diameter is 6 px. The deutan and protan simulations are signed off |
| 5 | Roster, telegraphs, damage states, edge warnings, collection line | `roster`: measured sizes match §3.4 within ±1 px; tier colours sample correctly; every GD `Telegraph` kind is visible |
| 6 | FX (age-based), shake, `FlashLimiter`, hitstop cue | Two renders of the same seeded input give identical PNGs (and identical CPU instance bytes). `megablast_*` frames match §4.2. Limiter test: 5 requests in 1 s yield ≤ 3 flashes, peak ≤ 0.25. Pause freezes FX |
| 7 | Backgrounds × 3 | With entities masked, no pixel above L 0.045 except star blobs ≤ 2 px. Parallax speeds are measurable across captures 1 s apart. Runs are identical |
| 8 | HUD | `hud_states`: hull 3/2/1, meter 0/50/100%, capacity 1–3 with 0–3 stocks, chain live and broken, boss bar with pips and timeout. Ship at the bottom-left → the hull group is at α 0.3 |
| 9 | Screens, menus, transitions, logo | Each screen matches §6.5 positions within ±2 px. `wipe_mid` shows the beam. Logo draw-on at 0.6 s shows about half the strokes |
| 10 | Sentinel and the three bosses | Per phase: roles readable (core vs part vs hull), destroyed parts in `DEAD`, the shield shows while invulnerable. Defeat frames are taken at chain start, middle and end |
| 11 | Perf and robustness | `stress` ≤ 8 ms/frame on llvmpipe at 600×800 (otherwise build Lite). A resize storm causes no panic. A 10-minute windowed run has no wgpu warnings |
