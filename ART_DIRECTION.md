# MEGABLAST — Art Direction & Render Implementation Guide

Owner: Art Director (with VFX and UI/UX). Parent: REDESIGN.md §7 (binding).
Gameplay source of truth: GAMEPLAY_DESIGN.md ("GD"), which owns names,
hitboxes, timings, hitstop durations and the Sim→Render contract (GD §14). This
document owns the look: colour, silhouettes, sizes in pixels, effects, layer
order, typography, UI layout and how the renderer is built. Everything here
is **[PLANNED]**.

Revision 2: revised after an independent readability/accessibility review and
a render-technology review (one with a lavapipe probe of this plan). Every
point and its outcome is in the **Review log (§10)**. Where this document
deliberately differs from GD's wording, or needs a field GD does not yet
expose, it is listed in **§9** for the director and the Game Designer.

Conventions:
- Sizes are logical px in the 600×800 playfield. Times are in seconds.
- Colours are sRGB hex with straight alpha. "α" is opacity.
- "glow r/i" is glow radius (px) / glow intensity.
- "Half" is a half-extent. Geometry is the **stroke centre-line**: a shape's
  measured extent is 2·half + stroke (§3.1).
- Angles: rot 0 = screen-up, positive = clockwise. This matches GD's angle
  convention and its `facing` field.
- "L" is relative luminance. "Composited L" is the luminance of the pixel
  over the void, which is what the eye compares.

**Binding rules** (when unsure, these decide):

1. Readability first, identity second. Nothing may make a bullet harder to see.
2. Enemy bullets are the topmost gameplay layer (only the reticle marker draws
   above them) and the **only magenta shapes with a white core and an `INK`
   keyline**.
3. One meaning per colour, in every sector: cyan = you, amber→red = them,
   magenta = lethal, gold = money, white = power. Pure white in gameplay
   layers is reserved for bullet cores, the reticle core and POWER effects.
4. One meaning per shape in gameplay layers: **chevron = you, diamond =
   money, white core + `INK` keyline = lethal, a converging magenta ring =
   "about to fire"**. Every semantic distinction is carried by shape and
   luminance as well as hue, so it survives colour blindness.
5. Outlined = entity. Solid-filled = pickup.
6. Tier reads by hue, size and silhouette. Salience is flat: enemy outlines
   composite to L 0.25–0.32, below the bullet core. Nothing big outshines a
   bullet.
7. Backgrounds stay at composited L ≤ 0.045 (stars excepted, ≤ 2 px).
8. Effects are additive light only. They brighten; they never occlude.
9. Every frame is a pure function of (scene, stamped event log, world time,
   UI time, seed). Tweens are closed-form, `f(change_time, from, to, now)`;
   the renderer never integrates state per frame and never iterates a
   `HashMap`/`HashSet` while emitting.
10. Shake, flash and hitstop cues are rationed (§4); the default is none. No
    element larger than 1% of the playfield oscillates faster than 3 Hz;
    single flashes go through the `FlashLimiter` (§4.6).

---

## 1. Identity: "vector luminance"

Megablast looks like **a vector display that grew up**. Every object is a
geometric primitive: a crisp, bright outline over a translucent fill with a
soft glow, on a deep ink-blue void. It should feel engineered and lit from
within: precise, cold, clean. The player should feel they are reading
instruments while flying through a storm of light.

References in spirit:
- **Vector/XY displays.** Lines of light, phosphor glow, a beam that draws
  shapes, brighter "beam dwell" where strokes meet. These give us the logo
  draw-on, the respawn draw-on and the beam-wipe transitions.
- **Oscilloscopes and radar scopes.** The crosshair reticle, the graze ring
  and the dashed telegraph lines.
- **Technical drawings and blueprints.** Chamfered panels, dimension-line rules
  framing titles, hairline wireframe megastructures, construction grids.

What it is **not**:
- Not pixel art, painted sprites or textures. There are no image assets except
  fonts.
- Not neon-synthwave decoration. Magenta is reserved for bullets and their
  telegraphs, so it can never be ornament.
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
| `YOU_HI` | `#C9FBFF` | .89 / 18 | Canopy, focus outline, focus shots, reticle arcs, graze and hit accents, selected-item text |
| `YOU_CYAN` | `#2FE0FF` | .61 / 12.7 | Ship/drone outlines, shot bodies, lives, hull segments, UI selection |
| `YOU_DEEP` | `#0B6E99` | .14 / 3.6 | Ship fill (α 0.35) |
| `YOU_FOCUS` | `#8DB6FF` | .46 / 9.8 | Graze ring |
| `T1_AMBER` | `#FF9F1C` | .46 | Tier 1: harmless fodder (Mote). Stroke α 0.65 → composited L .30 |
| `T2_ORANGE` | `#FF6B1A` | .32 | Tier 2: single-threat units (Skiff, Lancer, Riser, Sapper). Stroke α 0.85 → L .27 |
| `T3_RED` | `#FF3B30` | .25 | Tier 3: pattern units (Loom, Bastion, Bulwark), Sentinel and boss emitter parts. Stroke α 1.0 → L .25 |
| `T4_CRIMSON` | `#E8143C` | .18 | Tier 4: boss hulls. Stroke α 0.7 → L .13 |
| `HOT_CORE` | `#FFF0D6` | .88 | Boss and Sentinel cores (weak points), hit sparks |
| `BULLET_CORE` | `#FFFFFF` | 1 / 20 | Enemy bullet core |
| `BULLET_RING` | `#FF2EC8` | .27 / 6.2 | Enemy bullet ring and glow; telegraph glyphs at α ≤ 0.8 |
| `GOLD` / `GOLD_HI` | `#FFD83A` / `#FFF6C2` | .71 / .91 | Credits, prices, collection line / outlines and glints |
| `POWER` / `POWER_FRINGE` | `#FFFFFF` / `#BFF6FF` | – | Megablast, flashes, meter fill, stock arcs, Power Core outline / shockwave fringe |
| `UI_TEXT` | `#E8EEF6` | .85 / 17.3 | Primary text |
| `UI_DIM` | **`#A0AEC4`** | .42 / 9.0 | Secondary text. 4.9:1 against the background cap (L .045) |
| `UI_FAINT` | `#46546B` | .09 / 2.6 | Rules, empty outlines, `DEAD` (destroyed parts, craters). **Never text**, except score leading zeros |
| `UI_PANEL` / `UI_RULE` | `#0A1022` (α 0.86) / `#22304A` | – | Panels / borders and dividers |
| `WARN` | `#FF3B30` | .25 | Warning UI (deliberately the T3 hue) |

Retired in revision 2: `SHOT_CORE` (shots no longer have a pale core, §3.3)
and `LANCE_GLOW` (focus shots use the player hues).

**Hue reservations** in gameplay layers and the HUD:
- magenta 300–330°: enemy bullets and telegraphs
- gold 45–55°: money
- cyan/blue 180–230°: the player
- red→amber 0–40°: enemies and warnings

GD §8 calls the Heavy "magenta-red". It stays `BULLET_RING` magenta, because
red belongs to enemy bodies. Size and the pre-burst swell distinguish it.

### 2.2 Sector ambient palettes (background only)

| Sector | Void (clear) | Stars (α ≤ 0.55) | Structure lines | Grid | Distant body | Intro-card accent |
|---|---|---|---|---|---|---|
| Halo Drift (teal) | `#050B12` | `#86D3DA` | `#2B8792` α 0.18 | `#1A5A63` α 0.14 | `#3FA3AE` α 0.06 | `#7FD9E0` |
| Foundry Ward (ember) | `#0B0708` | `#E0AE88` | `#9A4A24` α 0.24 | `#63301A` α 0.18 | `#D05A22` α 0.07 | `#E8A27A` |
| The Core (violet) | `#08061A` | `#B3A2FF` | `#6446B8` α 0.26 | `#3E2C80` α 0.20 | `#8466EE` α 0.08 | `#B49CFF` |

These alphas composite structure lines to L ≈ 0.025–0.040 (CR 1.4–1.8). The
hue overlaps (teal near player cyan, ember near enemy amber) are safe only
because of that cap. Ambient colours never touch entities, bullets, pickups
or the HUD. The one exception is the intro-card subtitle. Sectors **do not
cross-fade**: the palette swaps behind the beam wipe (§6.6).

### 2.3 Contrast and layering rules

| # | Rule |
|---|---|
| C1 | Bullet cores are pure white. In gameplay layers, the only other pure white is the reticle core and transient POWER effects. Hit feedback never reaches pure white (≤ 70% lerp) |
| C2 | Every enemy bullet has a 1.5 px `INK` keyline at α 0.9, giving it a bright-dark-bright signature. The reticle also has a light-dark-light centre, so it is set apart by its crosshair arcs and ticks (§3.3) |
| C3 | Bullets draw above every gameplay layer. Above them only: the reticle marker, HUD groups in the edge bands (which fade to α 0.3 near the ship), menus and transitions. Scrims, stripes, border tints and all **field text** (hint, intro card, WARNING) draw **below** gameplay |
| C4 | Composited background L ≤ 0.045 (≤ 0.085 for 0.4 s during a Megablast pulse). Stars L ≤ 0.32, diameter ≤ 2 px |
| C5 | Enemy outlines composite to L 0.25–0.32 (T1 α 0.65, T2 α 0.85, T3 α 1.0); boss hulls 0.12–0.18. Enemy fill α ≤ 0.20 (0.36 when damaged). Enemies are never solid |
| C6 | Player shots are additive, have no core and no keyline, composite to L ≤ 0.36 (overlaps excepted) and draw **beneath** enemies |
| C7 | FX are additive (output α 0) and draw below bullets |
| C8 | **Density ramp**, continuous, no thresholds and no smoothing state: k = clamp((n − 60) / 140, 0, 1) for n live enemy bullets. Bullet glow ×(1 − 0.6k), FX intensity ×(1 − 0.5k), enemy glow ×(1 − 0.4k). One bullet more changes glow by < 0.5%, so nothing pops |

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
   (`pal::VOID.to_wgpu_linear()`, or the sector void), because `wgpu::Color`
   is linear for sRGB targets.
4. **Text** needs nothing extra. glyphon 0.12 linearises `glyphon::Color` in
   its own shader (verified), so text uses the same hex tokens.
5. **Always render into an sRGB view.** If a surface lacks an sRGB format, add
   `format.add_srgb_suffix()` to `view_formats`. The headless target is
   `Rgba8UnormSrgb`. Prefer `CompositeAlphaMode::Opaque` (v1 takes
   `alpha_modes[0]`).
6. **Fallback** (GL backend without `SURFACE_VIEW_FORMATS`): the shader
   sRGB-encodes its output and glyphon uses `ColorMode::Web`. Blending is then
   in gamma space; acceptable on the fallback only.

Blending happens in linear space, so additive glows sum like light. Linear
blending also makes light-on-dark small text look heavier: 11–12 px text is
checked in the step-4 captures. Test: `hex(0xFF2EC8)` → linear → sRGB
round-trips within ±1/255.

### 2.5 Colour-blindness check

Machado 2009 severity-1.0 matrices in linear RGB; ΔE is CIE76. Shot rows use
the composited colour of the revised shot over VOID.

| Pair | Normal | Protan | Deutan | Tritan | Also carried by |
|---|---|---|---|---|---|
| Bullet ring vs player cyan | 120 | 45 | **18** | 129 | White core + `INK` keyline vs outlined chevron; reticle crosshair arcs |
| Bullet ring vs cannon shot (cyan α 0.45) | 111 | 34 | **7** | 115 | Luminance structure: a shot is a uniform streak peaking at L 0.28; a bullet is a white core (L 1.0) inside a dark keyline |
| Bullet ring vs focus shot (`YOU_HI` α 0.40) | 100 | 48 | 17 | 96 | As above (shot L 0.36, no core) |
| Bullet ring vs graze ring | 83 | 27 | 21 | 108 | Thin static arcs vs filled dots |
| Gold vs T1 (stroke α 0.65) | 38 | 35 | 27 | 37 | Diamond = money only; solid vs outlined; size |
| Gold vs T2 | 60 | 38 | 22 | 60 | As above |
| T1 vs T2 | 29 | 18 | **10** | 29 | Silhouettes and size classes (§3.4) |
| T2 vs T3 | 24 | 25 | 12 | **18** | As above |
| Bullet ring vs T2 / T3 / T4 | 103 / 85 / 70 | 109 / 86 / 69 | 92 / 81 / 68 | **21** / 34 / 43 | Tritan: core and keyline. Telegraph rings are outlines, never filled dots |
| Player cyan vs T3 | 133 | 71 | 91 | 142 | Robust |
| Bullet ring vs The Core stars | 62 | 21 | 22 | 84 | Stars ≤ 2 px, L ≤ 0.32, no core |

The ring hue stays `#FF2EC8`. Violet-shifted alternatives raise the worst
case against cyan but collapse against `YOU_FOCUS` and The Core's ambient.
Weak hue pairs are carried by luminance and shape, as listed.

**Evidence status.** The revision-1 claim that "a numpy prototype passed" is
withdrawn as evidence: that prototype used a different glow formula,
placeholder shapes and no HUD, text, boss or focus fire. Sign-off happens on
real renderer snapshots at step 3 (§8): protan, deutan and tritan
simulations of `showcase` and `boss_overload_focus`.

---

## 3. Shape language

### 3.1 SDF primitives (contract in §7.2)

| Id | Shape | `half` means | `p.w` | Gameplay meaning |
|---|---|---|---|---|
| 0 `RECT` | Rounded box | Half extents | Corner radius | HUD, details |
| 1 `CHAMFER` | Box with 45° corner cuts | Half extents | Chamfer size | Panels, Bulwark, Sapper |
| 2 `CIRCLE` | Disc, or a ring when fill α = 0 | Radius = x (y ignored) | – | Rings ≤ 40 px radius; larger rings use `ring()` |
| 3 `ARC` | Ring segment centred on local −y; the quad covers only the arc's bounding box | Radius = x | Sweep (rad, ≤ π) | Graze ring, crests, segmented rings |
| 4 `TRIANGLE` | Isosceles, apex at −y | w, h | – | Enemy darts and arrowheads, Mote, edge warnings |
| 5 `DIAMOND` | Rhombus | w, h | – | **Money only** (and the HUD credit icon) |
| 6 `HEXAGON` | Regular, pointy-top | Circumradius = x | – | Bastion, boss parts, Power Core, HUD stock pips |
| 7 `CHEVRON` | Arrowhead with notched tail | w, h | Notch depth | **Player family only** (ship, drones, wing shots, lives) |
| 8 `CAPSULE` | Segment along local y | Radius = x; y = total half-length **including** caps | Dash phase when `DASHED` | Shots, lines, ticks |
| 9 `GLINT` | 4-point star | w, h | – | Gold sparkle |
| 10 `BULLET_ORB` | Keyline + ring + core (+ glow via `GLOW_ONLY`) | R = x | Core ratio | Lethal only |
| 11 `BULLET_RICE` | Capsule version of the bullet composite | As `CAPSULE` | Core ratio | Lethal only |
| 12 `RETICLE` | Hitbox marker | Core r = x | – | The hitbox |
| 13 `GRADIENT_V` | Vertical ramp from c1 to c2 | Half extents | – | Scrims |
| 14 `STRIPES` | Diagonal hazard bands, 16 px period | Half extents | Scroll phase | WARNING |
| 15 | Reserved (revision-1 `VIGNETTE` is now a flag, §7.3) | – | – | – |

Every shape has an outline (`p.x` width), a fill (colour 2) and an outer glow
(`p.y` radius, `p.z` intensity, scaled by the glow colour's α).

**Size semantics.** `half` describes the stroke centre-line, and the stroke
is centred on it, so measured extent = 2·half + stroke. GD's "visual size"
figures are centre-line sizes; the step-5 check measures 2·half + stroke
±1 px (a Mote centre-line 22×20 measures 23.5×21.5).

**Rings over 40 px radius** are never one `CIRCLE`: the CPU helper
`ring(centre, r, stroke, glow, colour)` emits n = clamp(round(2πr / 48), 8, 64)
tight `ARC` segments, so fill cost scales with circumference × (stroke +
glow), not r². `DASHED` is valid on `CAPSULE` only; dashed rings are gapped
`ARC` segments.

### 3.2 Universal rules

| Aspect | Rule |
|---|---|
| Outline width | 1.5 for shapes ≤ 16 px; 2 for 17–48 px; 2.5–3 above 48 px; 1 for UI |
| Fill α | Player 0.35. Enemies 0.18 (0.36 below 50% HP). Pickups 0.85. Bullets solid |
| Glow | Entities: radius ≈ 0.25 × size, clamped to 3–10 px, intensity 0.25–0.45. **In a composite only the silhouette instance glows** (petals, notches, inner details and stacked parts do not) |
| Hit feedback | Driven by `EnemyDamaged` / `BossDamaged` (at most once per 6 ticks per collider), **not** by `hit_flash`. **S**: outline lerps 70% toward white for 0.025 s (3 ticks). **M**: 50% for 0.025 s. **L** (Sentinel, every boss collider): never flashes; while damaged within the last 0.15 s it holds a steady 25% lerp toward white ("under fire"), easing in over 0.05 s and out over 0.15 s, plus hit sparks. Closed-form from the event stamps |
| Telegraph ("charge" glyph) | For GD `Telegraph` kinds Glow and Flash, and every boss pattern start: a `BULLET_RING` ring at each muzzle converging from r 14 to r 4 over the telegraph's duration, stroke 1.5, α 0.35→0.7, with **no fill, core or keyline**. The body outline goes to α 1.0 and +1 px stroke with no hue change. Boss parts switch their outline to `BULLET_RING` α 0.8 for the duration. AimLine, Ring and FanGhost add their own geometry (§3.4) on top |
| Damaged look | Below 50% HP: fill α doubles and the outline lerps 25% toward white ("overheating"). Below 25%, size M and up: outline α 1.0↔0.8 as a 3 Hz sine, plus 2 sparks every 0.4 s |
| Death | **Vector shatter**: the silhouette breaks into its own edges, which fly apart as capsules (§4.1). Generic: `shapes.rs` exposes polygon outlines; `CIRCLE`, `CAPSULE` and `ARC` split into 6–8 chords. No per-kind edge tables |
| Size classes | S ≤ 24 px. M 25–80 px. L = Sentinel and boss parts |
| Visual vs hitbox | The lethal visual is never smaller than its hitbox. Bullet visuals follow GD §8 (≈ 1.5× the hit radius) |

### 3.3 The player

| Element | Spec |
|---|---|
| Ship | `CHEVRON` half (14, 16), notch 7, giving 28×32 (GD §2.1). Stroke 2 `YOU_CYAN`; fill `YOU_DEEP` α 0.35; glow 8 / 0.45. Never rotates. Banking from the sim's `bank_ticks` (§9.2): b = bank_ticks / 10; half.x = 14·(1 − 0.14·\|b\|), canopy shifted 1.5·b px |
| Canopy | `CAPSULE` half (0.75, 7) at (0, −4), `YOU_HI` α 0.9, no glow |
| Engine | Additive `CAPSULE` half (2, 6 + 2·noise) at (0, +21), `YOU_CYAN` α 0.6. Noise is seeded value noise of world time, 30 Hz, smoothed. 30% shorter in focus. ×1.6 during fly-ins |
| **Reticle** | Crisp marker on **L10b, above bullets**; its glow is a separate `GLOW_ONLY` instance on L9 (6 / 0.5). White disc of r = `core_radius` (3): **the dot is the collision circle itself**. A `VOID` gap to r 4 (α 0.9). **4 `YOU_HI` arcs**, r 4–5.5, 50° each, centred on 0/90/180/270°, so it reads as a crosshair, not a ring. 4 diagonal ticks 1.5 px wide from r 6.5 to r 10.5, `YOU_CYAN` α 0.9. Never blinks, fades or hides, in any state or effects level |
| Focus | Outline becomes `YOU_HI`. Graze ring: 4 × `ARC` (60°, 30° gaps) at r 20 (GD graze radius), stroke 1, `YOU_FOCUS` α 0.5 in focus and α 0.15 outside (which teaches the radius). **Static outside focus; 0.5 rad/s in focus.** In/out over 0.10 s (scale 1.25→1). On `Graze`, the arc nearest the bullet lerps to `YOU_HI` for 0.10 s |
| Megablast stocks | Shown on the graze ring, where the eye already is: the first `stocks` arcs (clockwise from top-left) draw in `POWER` α 0.45 (0.6 in focus). No extra geometry near the hitbox |
| Invulnerability, by `invuln_cause` | **Hit**: body α 1.0/0.45 square wave at 7.5 Hz (the ship is 0.2% of the playfield). **Respawn**: body α 0.6 plus 8 gapped `ARC` segments at r 24, `YOU_CYAN` α 0.35, static. **Megablast**: outline lerps 60% toward `POWER`. **Intro**: no change. REDUCED effects: a steady α 0.5 instead of the blink. The reticle stays steady in every case |
| Hull damage | 3: clean. 2: a `YOU_HI` spark from a wing every 0.7 s. 1: sparks every 0.3 s and engine flicker ×2. The outline stays cyan: identity never changes |
| Respawn | During the GD fly-in from y 860, the chevron draws on: its edges grow out of the reticle over 0.35 s |

**Drones** (GD §2.4):
- Shape: mini `CHEVRON` half (7, 8), 14×16, pointing up, **not spinning**
  (chevron = player family). Stroke 1.5 `YOU_CYAN`; glow 5 / 0.35.
- Fill α shows integrity: 0.30 / 0.22 / 0.14 / 0.06 for 4 / 3 / 2 / 1. At 1, the
  outline pulses α 1.0↔0.7 as a 3 Hz sine.
- On `DroneHit` the outline lerps 60% to `YOU_HI` for 0.05 s. On `DroneLost`
  it does an S shatter.
- A tether `CAPSULE` (1 px, `YOU_CYAN` α 0.08) runs from the ship to each drone.

**Player fire.** All shots are additive, sit on L4 (below enemies), take rot
from velocity, and have **no white core and no keyline**: the only white-core
streaks on screen are lethal.

| Weapon (GD §3) | Shape, half | Look | Glow (`GLOW_FROM_FILL`) |
|---|---|---|---|
| Cannon T1–T2 | `CAPSULE` (1.75, 8) | Fill `YOU_CYAN` α 0.45 (composited L 0.28) | 3 / 0.25 |
| Cannon T3–T4 | `CAPSULE` (2.0, 9) | As above | 3 / 0.3 |
| Any shot with `focus` set | Same shape, ×1.4 longer | Fill `YOU_HI` α 0.40 (L 0.36) | 3 / 0.25 in `YOU_CYAN` |
| Wing guns | `CHEVRON` (4, 5), notch 2 | Stroke 1.5 `YOU_CYAN` α 0.6 (`YOU_HI` in focus), fill α 0.2 | 3 / 0.25 |
| Tail gun | `CAPSULE` (1.5, 7) | Fill `YOU_CYAN` α 0.45 | 3 / 0.25 |
| Drone | `CAPSULE` (1.25, 5) | Fill `YOU_CYAN` α 0.40 | 2 / 0.25 |

**Muzzle flash** (on `ShotFired{Cannon}` only): a `TRIANGLE` half (2.5, 4) at
each cannon muzzle in `YOU_CYAN`, fading α 0.45→0 over 0.05 s. None in focus,
none for other weapons.

### 3.4 Enemy roster (GD §7). Air units on L5, ground on L3

Names and tiers follow GD §7.1. Shapes are listed as centre-line sizes.

| Kind (tier) | Silhouette | Size (GD) | Stroke (α) / fill / glow | Idle and motion | Telegraph (GD `Telegraph`) | Death |
|---|---|---|---|---|---|---|
| **Mote** (T1) | Delta: `TRIANGLE` half (11, 10) pointing **down**, with an inner `TRIANGLE` half (4, 4) outline. **Not a diamond** (diamond = money) | 22×20 (GD: "22 px diamond", §9.1) | 1.5 (0.65) / 0.18 / 3·0.25 | Never rotates to face anything: wobbles ±0.1 rad at 1 Hz (seeded phase). No muzzle detail, so it reads as harmless | – (never fires) | S |
| **Skiff** (T2) | Dart: `TRIANGLE` half (9, 13) plus a tail `CAPSULE` half (1, 4), rot = `facing` (sideways) | 26×18 | 2 (0.85) / 0.18 / 4·0.3 | Banks ±0.2 rad along its sine | **Flash**: charge glyph at the nose, plus a 12 px aim tick (`BULLET_RING` `CAPSULE` α 0.45) | S |
| **Lancer** (T2) | Arrowhead: `TRIANGLE` half (12, 15) plus a centre spine `CAPSULE` half (1, 9) | 24×30 | 2 (0.85) / 0.18 / 4·0.3 | Nose follows `facing`. During the dive, afterimages at pos − v·0.04 and pos − v·0.08 (α 0.3 / 0.15) | **AimLine**: a 2 px dashed line from the nose along the locked aim to the screen edge, `BULLET_RING` α 0.22→0.45; dashes 10/6 crawl toward the target at 160 px/s. **Edge ticks** (`CAPSULE` half (0.75, 3), α 0.45) at ±12 px every 48 px show the lethal body width. Charge glyph at the nose | M |
| **Riser** (T2) | Barred rocket: up-pointing `TRIANGLE` half (13, 11) over a crossbar `CAPSULE` half (1, 11) rotated 90°. **Not a chevron** (chevron = player) | 26 px (GD: "chevron", §9.1) | 2 (0.85) / 0.18 / 4·0.3 | Rises. Thruster flicker below (additive T1 α 0.4) | Edge warning (§3.6), then charge glyph 0.4 s | S |
| **Loom** (T3) | Flower: 5 petals (`CAPSULE` half (3.5, 9)) pointing down at the fan angles around a `CIRCLE` r 6 core | 34 px | 2 (1.0) / 0.2 / core only 5·0.3 | Petals breathe ±4° at 1 Hz | **FanGhost**: petals spread open; `count` dashed 60 px lines show the fan, α 0.25→0.45; charge glyph at the core | M |
| **Bastion** (T3, ground) | `HEXAGON` r 20, inner `CIRCLE` r 8, barrel `CAPSULE` half (3, 10) along `facing` | 40 px + barrel | 2 (0.9) / 0.18 / **2·0.2** (on the ground, so barely glowing) | Rides the grid at 1.0×. The barrel tracks per `aim` | **Glow**: the barrel tracks, and the charge glyph converges at its muzzle | M, plus a crater: `HEXAGON` outline in `DEAD` α 0.4 that scrolls away with the ground |
| **Bulwark** (T3) | `CHAMFER` half (36, 32), chamfer 12. Inner `CIRCLE` core r 12. 4 armour notches (`RECT` half (6, 2)) on the flanks | 72×64 | 2.5 (1.0) / 0.16 / silhouette 8·0.3 | Glow breathes α 0.25↔0.35 at 0.3 Hz | **Ring**: the core swells to r 16, and `count` radial ticks (`CAPSULE` half (0.75, 3), α 0.45) sit on r 40 at the real bullet angles (from `telegraph_prims`), plus the charge glyph. **Glow** (aimed shot): charge glyph | M (largest regular); shake 2 / 0.2 |
| **Sapper** (T2, Crucible minion) | `CHAMFER` half (9, 9), chamfer 3, with 3 leg `CAPSULE`s half (1, 5) | 24 px with legs | 1.5 (0.85) / 0.2 / 3·0.25 | Legs scuttle (±0.3 rad at 6 Hz). In its last 2 s before self-destruct (needs `fuse`, §9.2), the outline pulses `WARN` 2→6 Hz (a small element) | **Glow**: charge glyph 0.4 s | S |

Telegraph geometry never carries a white core or a keyline, and no telegraph
is a filled round dot: those would read as bullets.

### 3.5 Sentinel and bosses: the part grammar

Every boss collider in GD §10 has one of four visual roles. Contact-lethal
colliders always read more clearly than decoration, but none outshines a
bullet core.

| Role | Which GD element | Look |
|---|---|---|
| **Core** (weak point) | `core` | A `HOT_CORE` ring, stroke 3, at the collider radius R; fill α 0.25; an inner solid disc of r 0.4R pulsing α 0.6↔0.9 at 1.2 Hz; glow 8 / 0.45 in T3. Bullets are born over it and stay readable by their keyline. When `invulnerable` (entrance, or the 2.0 s after a phase break): fill α 0.1, inner disc α 0.4, plus a white `HEXAGON` shield outline at R + 8, α 0.4, turning 0.3 rad/s |
| **Part** (emitter) | pods, wings, arms, pylons, cannons | T3 outline 2.5, fill α 0.2, glow 6 / 0.35, at the collider radius. Its own telegraph switches the outline to `BULLET_RING` α 0.8 and puts the charge glyph at its muzzles |
| **Hull** (decorative, not lethal) | Everything else | T4, stroke 2 at **α 0.7**, fill α 0.10; only the outer silhouette glows (6 / 0.2). Never hit-flashes |
| **Destroyed** | `alive == false` | Outline becomes `DEAD` α 0.5, with no fill or glow, and sparks every 0.5 s. A Death-L shatter plays when it dies |

Core and parts show hit feedback as the L-class "under fire" state (§3.2).
The boss's `phase` changes the hull's details, never its colours. Pattern
telegraph geometry (gap brackets, ghost lines, ring ticks, lattice ghost
rows) is drawn from the sim's `telegraph_prims` (§9.2), so it can never drift
from the real pattern.

| Boss (GD) | Hull silhouette | Colliders drawn as | Phase looks |
|---|---|---|---|
| **Sentinel** (S2), **Mk II** (S3); 130×90 | `CHAMFER` half (40, 30), chamfer 10, plus two swept-back wing plates (`TRIANGLE` half (22, 14), rot ±1.9) | Core r 26 at (0, 0). Wings `HEXAGON` r 16 at (±50, +8) | Mk II adds a second hull outline inset 4 px. Bloom: 16 (24) ring ticks. On escape, the core dims as it leaves. Last 5 s: the HUD shows "ESCAPE n" (§6.4) |
| **Warden** (S1); 220×120 | A gate: `CHAMFER` half (70, 40), chamfer 16. A crest `ARC` r 60 sweeping 2.2 rad above. An iris: 6 `TRIANGLE` blades around the core | Core r 30. Pods `HEXAGON` r 20 at (±80, +12) | P2: the arms unfold over 1.0 s; two `RECT`s half (110, 8) at x ±170 reach 560 px wide. Shutter Wall: two magenta `RECT` 2×20 gap-bracket ticks on the arm at the gap edges. Gate Fan: iris blades open and 7 dashed ghost lines show. Halo Ring: 20 radial ticks at the real angles |
| **Crucible** (S2); 260×180 | A smelter: `CHAMFER` half (90, 60), chamfer 24, and a 5-bar grate (`CAPSULE` half (3, 22)) across the core | Core r 34 behind the grate. Ladle arms at (±110, +40): an `ARC` bowl r 24 (sweep 2.4) on a `CAPSULE` arm | P2: grate bars slide up 40 px over 0.6 s. Sapper hatches (`RECT` half (10, 4)) light to T2 α 1.0 with fill α 0.5 before a drop (not white: Sappers are bodies, not bullets). P3: surviving arms break off (Death-L, no bonus), and 4 top plates (`RECT`) fly off. Beams per §3.6 |
| **Megalith** (S3, final); 380×300 | `HEXAGON` r 120 hull, with an inset `CHAMFER` half (70, 90), chamfer 30, counter-rotating at 0.1 rad/s (revision 1 used a diamond; diamond is money), and 6 radial spokes | Core r 40. Pylons: `CAPSULE` half (10, 34) with a `HEXAGON` r 22 cap at (±150, +10). Cannons `HEXAGON` r 22 with barrels at (±70, +100) | P3 "cracks": 7 crack lines (`CAPSULE` 1 px in `HOT_CORE` α 0.8, glow 3 / 0.3) across the hull. OVERLOAD: §6.5. Lattice: the first row is ghosted as radial ticks at α 0.3 |

### 3.6 Enemy bullets, beams and warnings. Bullets on L10, always on top

| GD kind | Shape | Visual | Composition (core ratio / keyline / glow) | Extra |
|---|---|---|---|---|
| Pellet (r 3) | `BULLET_ORB` | R 4.5 (9 px) | 0.5 / 1.5 / 3·0.25 | – |
| Needle (r 2.5) | `BULLET_RICE`, rot from velocity | half (3, 7): **6×14**, a 2 px magenta ring each side (GD says 4×14, §9.1) | 0.35 / 1.5 / 2·0.25 | – |
| Orb (r 5) | `BULLET_ORB` | R 7.5 (15 px) | 0.45 / 1.5 / 4·0.25 | – |
| Heavy (r 9) | `BULLET_ORB` | R 13 (26 px) | 0.35 / 2 / 5·0.3 | No inner detail. Before bursting (last 0.25 s by fuse, or within 160 px of the core) the ring swells by 15%. The renderer reads the burst constants from `src/game`, never copies them |
| Beam (width 30–36) | `CAPSULE` composite | Width = GD `width` | White core 1/3 of the width, magenta outside, keyline 2, glow 6·0.3 | **Telegraph**: two 1 px dashed edge lines at ±width/2 (`BULLET_RING` α 0.30) with fill α 0.06 between them, so the lethal width is visible; for the last 0.15 s the edges go solid, 2 px, α 0.6. Pincers add inward `TRIANGLE` half (6, 5) arrows. **Active**: the full beam, with a 0.06 s width ramp-in. **Fading**: width → 0 over its duration |

**Order inside L10:** beams first; then every bullet's glow (a `GLOW_ONLY`
instance, additive); then bullet bodies by size, largest first: Heavy, Orb,
Pellet, Needle. A neighbour's glow therefore never lands on a keyline, and an
Orb or a beam core never hides a Needle.

- **Spawn** (from `age`): scale 0.5→1 over 0.06 s. No spawn ring: the charge
  glyph has already marked the muzzle.
- **Cancel** (`BulletsCancelled` with positions, §9.2): the bullet shrinks over
  0.10 s with a small pop ring r 3→9 (`POWER` α 0.5). If the cause pays
  shards, the pop is gold and the shard morph follows (§4.2).

**Edge warnings** (GD `edge_warnings`, 1.2 s):
- A `TRIANGLE` half (8, 7) pointing inward at the entry offset, in that
  enemy's tier colour, α 0.4↔1.0 at 3 Hz (a small element).
- A 1 px dashed lane line, 80 px long, runs inward from the triangle at α 0.3,
  so the entry lane is visible from the corner of the eye.
- Bottom-edge warnings sit at y 736, above the bottom HUD.

### 3.7 Pickups (L7; solid-filled = collectable; diamond = money)

| Kind (GD §6) | Shape and motion | Look |
|---|---|---|
| Chip1 (r 5) | `DIAMOND` half (4, 5). Coin-flip: half.x × max(0.55, \|cos πt\|), phase seeded from the pickup `id` | Stroke 1 `GOLD_HI`, fill `GOLD` α 0.85, glow 3 / 0.35 |
| Chip5 (r 7) | `DIAMOND` half (6, 7.5) with an inner `GLINT` half (3, 3); flips as Chip1; a `GLINT` half (6, 6) sparkle every 1.2 s | Stroke 1.5, glow 4 / 0.4 |
| Shard (from a cancel) | `DIAMOND` half (3, 3.5), no flip | As Chip1. It is born as the morph from a bullet (§4.2) |
| Power Core | `HEXAGON` r 10 (stroke 2 `POWER`, fill α 0.1). Inner `CIRCLE` r 4 in `YOU_CYAN`, pulsing 1.5 Hz. 3 `TRIANGLE`s half (2.5, 3) orbit at r 16, 2 rad/s | Glow 8 / 0.6 on the hexagon only. Blinks α 1.0↔0.4 at 4 Hz in its last 3 s (`ticks_left`) |
| Homing trail (`homing`) | A `CAPSULE` trailing the pickup along −v, length min(\|v\|·0.03, 18) | Additive `GOLD` α 0.35 |
| Collection line (`collect_line_y`) | A `DASHED` `CAPSULE` **1 px** across the full width, plus `DIAMOND` half (3, 3) markers at x 8 and x 592 | `GOLD` α 0.30. On `CollectLineTriggered` it brightens to α 0.6 for 0.2 s |
| Collect pop | A ring r 3→10 over 0.15 s, at the ship | `GOLD` α 0.6 |

---

## 4. VFX catalogue (game feel)

All FX are additive, sit on L8 (below bullets), and are pure functions of age
in **world time** (§7.8), so they freeze for pause and hitstop. Rings over
40 px use the segmented `ring()` helper.

### 4.1 Effects

| Effect | Trigger (GD §14.1) | Visual | Life |
|---|---|---|---|
| Hit spark | `EnemyDamaged`, `BossDamaged` | 3 `CAPSULE`s (0.6 × 2–3.5) in a ±50° cone pointing back down the shot's path, 120–220 px/s, drag 6/s (closed form), `HOT_CORE` → tier colour | 0.12–0.20 |
| Death S | `EnemyDied`, size S | Flash disc r 12 (`HOT_CORE` α 0.5→0 over 0.06 s). A tier-colour ring r 6→28 (stroke 2→0.5) over 0.25 s. 4 edge fragments at 90–160 px/s, spinning 4–10 rad/s | 0.35 |
| Death M | Size M | Flash r 20 (α 0.5) over 0.08 s. A ring r 8→48 over 0.35 s, plus a second ring r 4→32 delayed 0.06 s. **Vector shatter**: each edge of the silhouette (≤ 10, oriented by `EnemyDied.facing`) flies out at 60–140 px/s, spinning and fading | 0.5 |
| Death L | `BossPartDestroyed`, `BossExplosion{size}`, Sentinel kill | Flash r **40**, α 0.5, over 0.10 s (`FlashLimiter`). 3 rings r 10→90 over 0.5 s, staggered 0.07 s. 16 fragments. 3 seeded secondary M bursts within 0.4 s | 0.9 |
| Megablast kill | `EnemyDied{by_megablast}` | As the size class, but the fragments are `POWER` white instead of tier colour | – |
| Bullet cancel | `BulletsCancelled{positions}` | Per bullet: shrink 0.10 s and a pop ring r 3→9, `POWER` α 0.5 (no-pay causes) or `GOLD` (shard causes) | 0.10 |
| Player hit | `PlayerHit` | Ship lerps to white for the hitstop (event age is 0 while world time is frozen). A white ring r 8→60 (α 0.5) over 0.3 s. The HUD hull segment shatters. A `WARN` border band (24 px, α ≤ 0.2, on L2, `FlashLimiter`) over 0.3 s. The 64 px cancel shows as white pops | 0.3 |
| Player death | `PlayerDied` | Chevron and canopy shatter into 10 `YOU_CYAN` fragments (60–180 px/s, life 0.9 s). Flash disc r 40, α 0.5, over 0.12 s (limiter). A white→cyan ring r 0→140 over 0.6 s. A playfield veil of additive white ≤ 0.12 (limiter). The reticle lingers 0.3 s, then pops. Drones shatter | 1.0 |
| Graze | `Graze` | 2 `CAPSULE`s (0.6 × 2.5) in `YOU_HI` at the bullet's closest point, perpendicular to it. The nearest graze-ring arc lerps to `YOU_HI`. At most 24 alive | 0.10 |
| Megablast ready | `MegablastReady` | HUD pip pop (§6.4), a ring r 10→34 around the ship in `POWER` α 0.5, the stock arc lights on the graze ring, and the HUD bar shimmers **once** | 0.3 |
| Chain milestone | `ChainMilestone` | HUD counter scales 1.3→1 over 0.15 s. The ×n badge lerps to white | 0.15 |
| Extend | `Extend` | The new lives icon pops in with a ring; "EXTEND" in D-M 16 `YOU_HI` takes the top centre slot for 1.5 s (§6.4) | 1.5 |
| Power core | `PowerCoreDropped` / `Recovered` / `Expired` | Drop: a ring r 4→30 in white. Recovered: a cyan ring r 10→50 and the HUD tier icon pops. Expired: an S shatter in `DEAD` | 0.3 |

### 4.2 Megablast (the signature moment)

The visuals follow the sim's `shockwave{x, y, radius}`: 1,250 px/s, 0.8 s.

| t | Event |
|---|---|
| 0 | Hitstop (GD: 8 ticks). **One** playfield flash: additive `POWER` 0.22, decaying as (1 − t/0.25)², through the `FlashLimiter` (REDUCED: 0.08) |
| 0–0.8 | Segmented ring at the sim's radius: stroke 6→2, `POWER` core, glow 18 / 0.6 in `POWER_FRINGE` on both sides. A second ring trails 40 px behind in `YOU_CYAN` α 0.5. 16 radial speed lines (`CAPSULE` 1 × 12–30) burst out over the first 0.3 s |
| As the wavefront reaches each bullet | The sim converts it to a Shard (with `from`, §9.2). The render morphs magenta ring → gold diamond over 0.12 s of pickup age, plus one gold `GLINT` (≤ 256 glints) |
| 0–0.4 | Background structure lines ×1.8 (L ≤ 0.085) |
| 0–0.35 | Shake 6 px (the maximum allowed; none in REDUCED) |
| 0.3 → | Shards home on the ship at 700 px/s (sim), drawing homing trails: a gold stream into the ship |

### 4.3 Phase change, boss defeat, white-out

- **`BossPhaseChanged`**:
  - The shield appears on the core for the 2.0 s of invulnerability.
  - The hull outline lerps 50% toward white **once** (0.1 s in, 0.4 s out),
    counted by the `FlashLimiter`.
  - The HUD phase pip shatters and the bar sweeps full over 0.6 s.
  - Shake 3 / 0.25.
  - The cancel shows as gold pops (1-credit shards).
- **Defeat chain**: each `BossExplosion{size}` plays a Death-M or Death-L at its
  position, with continuous shake 2 px during the chain. On `BossDefeated`:
  - Full vector shatter (≤ 64 fragments, life 1.2 s).
  - A segmented shockwave ring r 0→700 over 0.8 s.
  - The single big flash, `POWER` 0.25 (limiter).
  - Shake 6 / 0.5.
  - Vacuum trails stream to the ship.
- **Megalith "white-out"** (GD): **not a flash**. A ≥ 1.5 s ramp of the
  additive veil up to **0.6**, hold 0.5 s, then ≥ 0.8 s down into the Victory
  tally (fits GD's 4.0 s chain + 1.0 s hold). REDUCED: cap 0.3.

### 4.4 Hitstop cue

Hitstop durations come from GD (sim-side). `world_ticks` does not advance
during a hitstop, so world time (§7.8) stops by itself: FX freeze, positions
hold (prev = cur after the first stopped tick), and every event-age effect
stamped at the hit stays at age 0, so the struck collider's feedback and the
ship's white hold for the whole stop. There is no alpha pinning. The renderer
never adds slow-motion or time scaling of its own.

### 4.5 Screen shake (rationed)

| Source | Amplitude (px) / duration (s) |
|---|---|
| Megablast | 6 / 0.35 |
| Boss defeated | 6 / 0.5 |
| Player death | 5 / 0.3 |
| Player hit | 4 / 0.2 |
| Phase change | 3 / 0.25 |
| Bulwark death, Death-L | 2 / 0.2 |
| Defeat chain | 2 / continuous |
| **Never** | Shots, enemy damage, **boss damage** (this removes v1's near-constant shake), S/M deaths, grazes |

- Concurrent shakes take the max. Each decays as A·(1 − t/d)².
- The offset is seeded value noise at 30 Hz, interpolated, keyed by the start
  tick.
- It applies at 1× to L3–L10b, 0.5× to background instances in L0–L2, and 0×
  to the HUD band items in L2, L11–L12 and all text. The clear is the sector
  void, so a shaken background never exposes a gap.
- **Effects level** (`FrameInput.effects`): REDUCED means no shake, flashes
  ≤ 0.08, white-out ≤ 0.3, a steady α 0.5 instead of the hit blink, and a
  static graze ring. It is driven by `MEGABLAST_REDUCE_MOTION=1` today; a
  menu item is proposed in §9.3.

### 4.6 Photosensitivity limits (`FlashLimiter`, unit-tested)

- Playfield flash ≤ **0.25** additive white.
- Never a full-screen red flash. Warning tints live in a **24 px border band**
  (13.5% of the playfield), at α ≤ 0.2 and ≤ 1.5 Hz, on L2 below gameplay.
- The limiter governs **every disc, veil or band covering ≥ 1% of the
  playfield** (a disc of r ≥ 40): at most **3 flashes in any 1 s**. A request
  less than 0.34 s after the last flash merges (max of the two) and does not
  retrigger.
- Periodic change: elements over 1% of the playfield never oscillate faster
  than 3 Hz; large text and bands pulse with a sine at ≤ 1.5 Hz, never a hard
  blink. Elements under 1% may blink up to 12 Hz.
- Slow ramps (≥ 1.0 s) are not flashes but are capped (white-out 0.6).
- Tests cover hit feedback, Death-L discs and the boss-defeat chain.

### 4.7 Budget, and why FX never hide bullets

| Limit | Value |
|---|---|
| FX layer (L8) | 1,280 instances |
| Hit sparks alive | ≤ 96 |
| Graze sparks alive | ≤ 24 |
| Megablast glints | ≤ 256 |
| Boss-defeat shatter | ≤ 64 fragments |
| Per-event instances | S 6, M 14, L 32 |

**Priority is automatic.** L8 is emitted in priority order: Megablast, boss
defeat, phase change, Death-L, Death-M, Death-S, graze, hit sparks. Each
effect reserves its whole instance count before emitting and is skipped
whole if it does not fit, so a cap never draws half an explosion. L8 is
additive, so emission order is invisible on screen and the lowest priority is
what gets dropped.

FX cannot hide bullets because:
- FX are additive.
- FX draw below bullets.
- Bullets carry their own dark keyline, and bullet glows draw before bodies.
- The density ramp (C8) dims FX as bullet counts rise.

---

## 5. Backgrounds

Each sector has one **signature distant element** (B1), stars (B2), a
**parametric megastructure** (B3) and the ground grid (B4). They are driven by
GD's `bg_scroll_y`, which keeps moving during holds. Speed comes from
`scroll_speed`. There is no vignette quad: L1–L2 instances carry the
`VIGNETTE_MOD` flag (§7.3) with strength 0.45 and normalised radius
0.55→1.05.

| Layer | Parallax | Halo Drift | Foundry Ward | The Core |
|---|---|---|---|---|
| B1 signature | 0.03 | The Halo: the visible crest of an `ARC` r 900 centred at (300, 1500), stroke 2, no glow, as tight segments, rotating 0.01 rad/s | Furnace sun: the visible part of a ring r 240 at (470, −60), stroke 2, plus 6 hatch `CAPSULE`s. No fill | Core iris: visible segments of rings r 120 / 180 / 240 at (300, −80), plus 6 `ARC`s counter-rotating at ±0.05 rad/s |
| B2 stars | 0.12 and 0.25 | 90 + 140 points, r 0.5–1.0 | 40 + 60 points, plus 40 ember motes rising 20–40 px/s (r 0.5, α ≤ 0.35) | 70 + 100 points, plus violet dust drifting 6 px/s |
| B3 megastructure (one generator, per-sector parameters) | 0.55 | Rails at x 36 / 564; braces every 160 px; motif: passing ring arcs r 700 (tight segments) | Paired H-beam rails at x 60 / 540; braces every 128 px; motif: grate bar pairs every 256 px | Rails at x 48 / 552; motif: honeycomb (hex r 48) as **deduplicated edge capsules**, plus spokes toward (300, −400) |
| B4 ground grid | 1.0 (Bastions ride it) | Horizontal lines every 64 px, vertical every 96 | Same | Same |

- **Speed**: near stars are streak capsules with half-length
  0.5 + scroll_speed·0.012. A render-side multiplier eases to 4× over 0.3 s
  during the intro fly-in, the Victory fly-out and the Megablast (closed-form
  from the state/event time). Rush segments (GD 90–100 px/s) lengthen streaks
  naturally. Bastions and the grid share 1.0×, so the ground reads as solid.
- **Determinism**: each layer is generated per 800 px chunk from
  `hash(sector, layer, chunk)`. A layer is a pure function of
  (sector, bg_scroll_y, world_time). Background animation freezes on pause.
- **Caps**: C4 applies (B1, B3, B4 L ≤ 0.045; stars ≤ 0.32 and ≤ 2 px).
- Cut in revision 2 (invisible at L ≤ 0.045, costly in fill or authoring):
  B1 glow, Foundry rivets, pipe elbows and hazard rows, the 1.5 s sector
  cross-fade. Until step 9, a recoloured v1 starfield stands in.

---

## 6. Typography and UI

### 6.1 Fonts (OFL; bundled; no system fonts)

| Role | Face | Why |
|---|---|---|
| Display | **Orbitron** variable (wght 400–900) | Geometric and engineered. A sibling to the vector logo |
| Numerals | **Share Tech Mono** | Monospace, so digits never jitter |
| Labels / body | **Chakra Petch** SemiBold | Squared, technical, readable at 11–15 px |
| Not shipped | Rajdhani SemiBold | Too condensed at body sizes. Saves 390 KB. Three faces is enough |

cosmic-text 0.19 applies Orbitron's `wght` axis from `Attrs::weight`
(verified), so one file serves weights 600–800. `Attrs::letter_spacing` is in
em.

**Glyph coverage (verified from the cmaps).** Orbitron lacks `·`, `◆` and
`→`; Share Tech Mono lacks `◆` and `→`; Chakra Petch has all three. None of
the faces has `⇧`, `↵` or `⏎`. Both Orbitron and Share Tech Mono have `×`.
Rules: separators in Orbitron strings are drawn as 3×3 `RECT` quads, money
icons are `DIAMOND` quads (never `◆`), arrows are `TRIANGLE` quads, and keys
are spelled out in keycaps. A unit test shapes every UI string in its style
and fails if any glyph falls back to another face.

### 6.2 Type scale

| Style | Face / weight | Size / line | Tracking (em) | Default colour |
|---|---|---|---|---|
| D-XL | Orbitron 800 | 44 / 48 | 0.22 | `UI_TEXT` |
| D-L | Orbitron 700 | 28 / 34 | 0.25 | `UI_TEXT` |
| D-M | Orbitron 600 | 16 / 20 | 0.30 | Context |
| NUM-L | Share Tech Mono | 22 / 24 | 0.04 | `UI_TEXT` |
| NUM-M | Share Tech Mono | 16 / 18 | 0.04 | Context |
| NUM-S | Share Tech Mono | 14 / 16 | 0.04 | `UI_DIM` |
| LABEL | Chakra Petch 600, caps | **11 / 14** | 0.14 | `UI_DIM` |
| BODY | Chakra Petch 600 | 13 / 18 | 0.02 | `UI_TEXT` α 0.9 |
| ITEM | Chakra Petch 600 | 15 / 18 | 0.04 | `UI_TEXT` |
| HINT | Chakra Petch 600 | **12 / 16** | 0.08 | `UI_DIM` (bottom-of-screen control lines only) |

- The minimum size is **11 px**. Any dynamic in-play message is BODY 13 or
  larger. Big moments (EXTEND, NEW RECORD, the attract prompt) are D-M 16.
- **All text over the playfield** gets a shadow copy at (+1, +1) in `VOID`
  α 0.85, not just numerals.
- `UI_FAINT` is never used for text, except the score's leading zeros.
- Score is 9 digits. Credits use thousands separators.

**Keycap component** (every prompt uses it): a `CHAMFER` (chamfer 3), 1 px
`UI_DIM` outline, fill `UI_PANEL` α 0.6, 16 px tall with 4 px padding, holding
the real key name in LABEL `UI_TEXT`: SHIFT, X, Z, ENTER, ESC, BACKSPACE,
ARROWS. Example: `[SHIFT] FOCUS TO THREAD THE FAN`.

### 6.3 Logo: drawn as vector strokes in the quad pipeline

"MEGABLAST" is 50 `CAPSULE` strokes on a 4×6 grid per letter, with 45°
chamfers and a 5.5-unit advance. At unit = 10 px it is 480×60, centred at
(300, 210). Each stroke has a 3 px `#F2FEFF` core and a 14 px `YOU_CYAN` glow
at 0.35. Where strokes meet, the glows add into brighter beads: **kept on
purpose** as the vector display's "beam dwell". Thin `UI_FAINT` dimension
rules sit 14 px above and below, with end ticks.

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

Motion (UI time):
- **Draw-on** at boot: strokes in order over 1.2 s, each growing from its start
  point over 0.08 s.
- **Idle**: glow breathes 0.25↔0.40 over 3 s. A scan beam (a white `CAPSULE`
  520×1) sweeps down through the logo every 5 s, over 0.4 s.
- **Echo**: every 6 s, a segmented white ring expands from behind the logo
  (r 0→340 over 1.2 s, α 0.2). This is the Megablast motif in light.

### 6.4 HUD: edges only. The field 76 < y < 744 stays clear except for field text

The two scrims draw at the **top of L2** (they dim only the background); HUD
quads are L11 and HUD text is the second text layer (§7.5).

| Element | Position | Spec |
|---|---|---|
| Top scrim | y 0–60 | `GRADIENT_V`, `VOID` α 0.55 → 0 |
| Score | LABEL at (12, 6); NUM-L at (12, 18) | `NewHighScore`: the HI label turns `YOU_HI` and pulses once |
| Chain | (12, 44) | "CHAIN 37" in LABEL plus "×3" in NUM-M `UI_TEXT`. A timer bar `RECT` 64×3 at (100, 51) in `YOU_CYAN` α 0.8 shows `timer/window`. Hidden at count 0. `ChainBroken`: fades to α 0 in `UI_DIM` while dropping 6 px over 0.3 s. Stays top-left (genre convention) |
| HI | Centred at (300, 8) | LABEL + NUM-S |
| Centre slot | Centred at (300, 28) | Outside boss fights: sector tag in LABEL `UI_DIM`, "SECTOR 2 · FOUNDRY WARD" (Chakra Petch has `·`). **During a boss or Sentinel fight** the tag hides and the slot shows the boss name in LABEL `UI_TEXT` with phase pips (`RECT` 6×6, filled for each remaining phase) to its right. EXTEND and OVERLOAD take this slot for 1.5 s |
| Lives | Right-aligned at x 588, y 14 | Mini `CHEVRON` half (5, 6), stroke 1.5 `YOU_CYAN`, 14 px pitch (max 5) |
| Credits | Right-aligned at x 588, y 30 | `GOLD` `DIAMOND` half (4, 5) + NUM-M `GOLD`. Rolls at ≤ 400 credits/s (closed form). The icon pulses on `CreditCollected` |
| Boss bar | `RECT` 520×5 at x 40–560, y 64; timeout line 2 px at y 72 | Fill `T4_CRIMSON` α 0.9 showing `phase_hp/phase_max_hp`. A white damage ghost at α 0.6 trails after 0.35 s at 0.6 bar/s. The `UI_DIM` timeout line drains with `timeout_ticks_left`; in the last 5 s it turns `WARN` and "ESCAPE n" (Sentinel) or "RETREAT n" (boss) appears right-aligned at (560, 50) in LABEL `WARN`. The bar slides in from y −20 over 0.3 s on `BossEngaged` |
| Hint | **Field text**, centred at (300, 560) | BODY 13/18 `UI_TEXT` α 0.9 with a keycap, from GD `hint` (Focus / Megablast / CollectLine). Shown at most 3 s, and hidden as soon as the sim clears it (§9.2); fades 0.25 s. **RearWarning** sits at y 724 with an up-pointing `TRIANGLE` half (6, 5) in T2 |
| Bottom scrim | y 740–800 | `GRADIENT_V`, α 0 → `VOID` α 0.55 |
| Hull | LABEL at (12, 758); 3 segments `RECT` 28×9 at x 12 / 44 / 76, y 774 | Full: `YOU_CYAN` α 0.85, glow 4. Empty: 1 px `UI_FAINT` outline. On loss: 4 fragments and a 0.1 s `YOU_HI` flash. At 1 left: the outline pulses `WARN` (1.5 Hz sine) and the label turns `WARN` |
| Megablast | LABEL right-aligned at (588, 758); bar `RECT` 132×8 at x 456–588, y 774; pips `HEXAGON` r 5 at x 440 / 426 / 412 | The bar shows `meter/1000` in `POWER` α 0.9, with a `YOU_HI` leading edge. Pips show `capacity` slots (outline) and `stocks` (filled white). With ≥ 1 stock the label turns white. The shimmer plays **once**, on `MegablastReady`. Stocks are also on the graze ring (§3.3) |
| Proximity fade | **All** HUD groups, top and bottom | α = lerp(0.3, 1, smoothstep(0, 30, e)), where e is how far the reticle is outside the group's box grown by 70 px horizontally and 90 px vertically. A pure function of position (no easing state). The core reaches y 96, about 22 px below the boss timeout line |

### 6.5 Screens (GD §12 state machine)

**Menus (shared component).** All GD menus are vertical lists.
- Each item is a `CHAMFER` row 280×36 (chamfer 6), with ITEM text.
- Selected: a `YOU_CYAN` 1.5 px border with glow 6 / 0.5, a 3 px left accent
  bar, and `YOU_HI` text. The highlight eases between rows over 0.08 s
  (closed form from `MenuMoved`'s stamp).
- Confirm prompts (NO / YES, NO selected) replace the list in place, with a
  `WARN` 1 px rule above them.

**Title**
- Backdrop: the Halo Drift background at 40 px/s (UI time), with decorative
  enemy outlines at α 0.25. No bullets: magenta is lethal-only.
- Logo per §6.3. Tagline "THE STORM PAYS" in D-M `UI_DIM` at y 262.
- Menu (START / QUIT) centred from y 470. HI in NUM-S at y 600. Controls in
  HINT `UI_DIM` with keycaps at y 744.
- On START: the logo scales 1→1.06 and fades over 0.35 s, then a beam wipe.

**Attract**
- The real game with its HUD. A small logo (unit 4 px) at the top centre,
  α 0.6. "DEMO" and "PRESS ANY KEY" in D-M 16, separated by a 3×3 `RECT`,
  pulsing as a 1 Hz sine at y 720.

**Sector intro** (2.5 s, over live play; field text)
- Two rule lines (1 px, `UI_TEXT` α 0.6, top of L2) extend from x 300 to
  60–540 at y 330 and y 410 over 0.3 s.
- "SECTOR 2" in D-L at y 346. "FOUNDRY WARD" in D-M, in the sector accent, at
  y 386.
- Out over 2.0–2.5 s.

**Boss WARNING** (3.0 s; 1.5 s for the Sentinel). Everything here is
**below** gameplay, so live bullets always read over it.
- `STRIPES` bands 600×28 in `WARN` α 0.5, at y 318 and y 454, scrolling 80 px/s
  in opposite directions (top of L2).
- "WARNING" in D-XL at y 368 (field text), α 1↔0.55 as a 1.5 Hz sine. The boss
  name in LABEL at y 424.
- The 24 px `WARN` border band at α 0.18, 1.5 Hz sine. In/out 0.25 s.
- **OVERLOAD** (Megalith) uses only the top band: "OVERLOAD" in D-M 16 `WARN`
  in the top centre slot for 1.5 s, plus one `STRIPES` band 600×8 at y 0–8.
  Nothing appears mid-field during its 220-bullet pattern.

**Sector clear tally** (GD §11)
- A `CHAMFER` panel 440×400 at (80, 180), chamfer 14, `UI_PANEL`, with a
  `UI_RULE` border. It rises 24 px with a fade over 0.3 s.
- "SECTOR CLEAR" in D-L.
- Rows reveal on each `TallyLine`: label in BODY, value in NUM-M, bonus in
  NUM-M right-aligned. Each value counts up over 0.3 s.
- Rank letter (`TallyDone`) in Orbitron 800 at 56 px, in a 64×64 `CHAMFER`.
  It slams in from scale 1.3 to 1 over 0.12 s. S = white with a cyan glow,
  A = `YOU_HI`, B–D = `UI_DIM`.
- Prompt "`[ENTER]` CONTINUE" appears after 1.0 s.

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
  mini chevron, Magnet an arc + gold diamond, Capacitor 3 hex pips, Repair a
  hull segment, Ship a chevron.
- Below the cards: a detail strip at y 640–700 for the selected item's full
  text and sell value (BODY), then the keycap hint bar at y 764.

| State | Treatment |
|---|---|
| Selected | `YOU_CYAN` border and glow, accent bar, fill `#0E1830` α 0.9 |
| Can't afford | Price `GOLD` α 0.4, with "NEED n" in NUM-S `UI_DIM` to its left |
| `ShopPurchaseFailed` | The card shakes ±4 px (3 cycles, 0.18 s), the price flashes `WARN` for 0.2 s, and the reason shows in the detail strip in BODY 13 `WARN` for 1.5 s: NOT ENOUGH CREDITS / MAX LEVEL / HULL FULL / ONE PER VISIT / MAX SHIPS |
| Owned / max | Name in `UI_DIM`, "MAX" tag in LABEL `YOU_CYAN` |
| Hold-to-sell | A `GOLD` capsule under the price fills with `sell_hold` (0–1), labelled "SELL" + a gold `DIAMOND` icon + n |
| `ShopItemBought` | Card flashes white α 0.35 for 0.1 s (UI, not gameplay). 6 gold diamonds fly from the counter to the card over 0.25 s. The counter rolls down. A pip pops 1.6→1 |
| `ShopItemSold` | Gold flies from the card to the counter, which rolls up |
| LAUNCH (last row) | "LAUNCH · SECTOR 3: THE CORE", with a chevron icon and a cyan accent |

**Pause**
- A scrim (`UI_PANEL` α 0.6) fades in over 0.12 s over the frozen scene.
- A centred `CHAMFER` card 320×240: "PAUSED" in D-L, then the menu RESUME /
  RESTART RUN / QUIT TO TITLE.
- RESUME: the scrim fades out over 0.4 s while the sim stays frozen, with one
  reticle pulse (ring r 6→20, `YOU_HI` α 0.5) so the eye finds the ship first.
  The frozen 0.4 s is a GD request (§9.2).

**Game over**
- Over GD's 2.0 s fade, the scrim ramps 0→0.75.
- "GAME OVER" in D-XL at y 300, with rules drawing out over 0.4 s.
- Score in NUM-L ×1.3 at y 372. "NEW RECORD" in D-M 16 `YOU_HI` with a cyan
  underline when it is one. Sector reached and best chain in BODY.
- Menu RETRY / TITLE, cursor on RETRY (GD request, §9.2).

**Victory**
- The ship flies out over 2.0 s with streaks ×4.
- After the white-out (§4.3), the final tally uses the tally layout plus lives
  and leftover-credit lines. "VICTORY" in D-XL.
- The logo echo ring plays once.

### 6.6 Transitions

| From → to | Effect | Duration (s) |
|---|---|---|
| Boot → Title | Logo draw-on | 1.2 |
| Title → Intro; Shop → Intro; Tally → Shop; GameOver / Victory / Attract → Title | **Beam wipe**: a white `CAPSULE` 600×2 (glow 10) sweeps down, covering behind it with `VOID`. The state (and sector palette) swaps, then the beam sweeps again, revealing | 0.25 + 0.25 |
| Playing ⇄ Paused | Scrim fade | 0.12 in / 0.4 out |
| WARNING overlay | In / out | 0.25 / 0.25 |
| Defeat → Tally | Panel rise | 0.3, after GD's 1.0 s hold |

---

## 7. Render technology plan

### 7.1 Structure (`src/render/**`; `src/game` stays wgpu-free)

The renderer is split into a **scene adapter**, a **pure CPU frame builder**
and a **GPU submitter**:

```
mod.rs         Renderer: device, pipelines per target format, buffers; new / new_headless / render_to_view / resize
scene.rs       SceneView (plain render-side structs) + SceneView::from_game(&Game): the ONLY file that reads src/game types
frame.rs       build_frame(&FrameInput) -> FrameData { instances, ranges, texts, coverage }   (pure; unit-tested)
palette.rs     sRGB tokens, srgb<->linear, sector ambients, INK for the shader prelude
shapes.rs      Instance, ShapeId, flags, quad_bounds(), polygon outlines, ring(), capsule_between(), ...
shader.wgsl    include_str!, prefixed at pipeline creation with generated consts (INK)
layers.rs      InstanceSink: per-layer budgets, whole-effect reservations, drop and coverage counters
fx.rs          Event-stamped FX records; effects as closed-form functions of age
background.rs  entities.rs  hud.rs  screens.rs  logo.rs  text.rs (two TextRenderers, one atlas)  viewport.rs
```

`build_frame` takes no GPU types. CI asserts, without a GPU, that the same
input produces byte-identical instance data. `SceneView` means render work
never depends on v1 `Game` types (`EnemyKind::Popcorn`, the shared `RADIUS`)
that GD §15 removes step by step, and hand-built scenes are trivial.

### 7.2 Instance layout (48 bytes; `const _: () = assert!(size_of::<Instance>() == 48);`)

| Field | Type | Location / format | Meaning |
|---|---|---|---|
| `center` | `[f32; 2]` | 1, `Float32x2` | Logical px (for `ARC`/`CIRCLE`: the circle centre) |
| `half` | `[f32; 2]` | 2, `Float32x2`, flat | Shape half-extent (stroke centre-line), excluding stroke and glow |
| `rot` | `f32` | 3, `Float32` | Radians, clockwise, 0 = up. For a velocity: `atan2(vx, −vy)` |
| `shape` | `u32` | 4, `Uint32`, flat | Bits 0–7 id. Bit 8 `ADDITIVE`. Bit 9 `DASHED` (`CAPSULE` only; 10 on / 6 off along local y). Bit 10 `GLOW_FROM_FILL`. Bit 11 `VIGNETTE_MOD`. Bit 12 `GLOW_ONLY` |
| `p` | `[f32; 4]` | 5, `Float32x4`, flat | Stroke px, glow radius px, glow intensity, shape param |
| `c1` | `[u8; 4]` | 6, `Unorm8x4`, flat | Stroke / ring colour: sRGB bytes, straight alpha |
| `c2` | `[u8; 4]` | 7, `Unorm8x4`, flat | Fill (bullets and reticle: the white core) |

**Quad bounds.** One function, `quad_bounds(shape, half, p) -> (offset, ext)`,
in WGSL and mirrored in `shapes.rs` (which feeds the coverage counter), with a
unit test per shape id. It returns the local-space box that covers stroke and
glow plus 1.5 px of AA:
- Radial shapes set both axes.
- `BULLET_*` include the keyline outside R: ext = R + p.x + p.y + 1.5.
- `RETICLE` uses its fixed tick radius 10.5 (never the glow).
- `ARC` returns the arc's own bounding box, offset from the circle centre;
  the vertex shader passes `local` relative to the circle centre.

`GLOW_FROM_FILL` is used by shots, pickups, flash discs and the boss core's
inner disc: shapes whose glow takes the fill colour. Quads are oriented, so
long diagonal lines stay cheap. Positions map to `(x/300 − 1, 1 − y/400)`
inside the letterbox viewport.

### 7.3 Fragment shader (core)

```wgsl
let aa = max(length(dpdx(v.local)), 1e-3);      // logical px per physical px; isotropic, so not √2 too wide at 45°
let d  = sdf(id, v.local, v.half, v.p.w);       // exact SDFs (rounded box, hexagon, isosceles, rhombus, arc, capsule, polygon)
var sw = 0.5 * v.p.x;
var rgb = vec3(0.0); var a = 0.0;
if ((v.shape & GLOW_ONLY) == 0u) {
  var k = 1.0;                                  // sub-pixel lines: hold the width at 0.5·aa and scale energy instead
  if (sw > 0.0 && sw < 0.5 * aa) { k = sw / (0.5 * aa); sw = 0.5 * aa; }
  let fill   = saturate(0.5 - d / aa) * v.c2.a;
  let stroke = select(0.0, saturate(0.5 - (abs(d) - sw) / aa), sw > 0.0) * v.c1.a * k;
  rgb = v.c2.rgb * fill;                          a = fill;                    // premultiplied
  rgb = rgb * (1.0 - stroke) + v.c1.rgb * stroke; a = a * (1.0 - stroke) + stroke;
}
if (v.p.y > 0.0) {
  let g  = select(v.c1, v.c2, (v.shape & GLOW_FROM_FILL) != 0u);
  let gd = select(d, abs(d), v.c2.a == 0.0) - sw;                              // hollow shapes glow on both sides
  rgb += g.rgb * g.a * v.p.z * pow(1.0 - saturate(gd / v.p.y), 2.0) * saturate(gd / aa + 0.5);
}
if ((v.shape & VIGNETTE_MOD) != 0u) { rgb *= vignette(v.field_pos); }
if ((v.shape & (ADDITIVE | GLOW_ONLY)) != 0u) { a = 0.0; }
return vec4(rgb, a);
```

Fixes over revision 1: glow scales with the glow colour's α (so every fade,
blink and proximity dim also dims the halo); hollow rings glow inward too;
the glow starts smoothly at the stroke edge instead of a hard step inside it;
AA uses `length(dpdx(local))`; sub-pixel lines no longer shimmer.

The composites are layered "over", in order:
- `BULLET_*` body: the `INK` keyline (R < r < R + p.x), then the c1 ring
  (d < 0), then the c2 core (d < −R(1 − p.w)). Their glow is a separate
  `GLOW_ONLY | ADDITIVE` instance whose glow starts at the keyline's outer
  edge (sw = p.x).
- `RETICLE`: the core disc, the `VOID` gap, 4 arcs (angle test), then 4 ticks
  (abs-fold plus a 45° rotation).
- `INK` reaches the shader as a `const` prepended to the WGSL source at
  pipeline creation from `palette.rs` (no `build.rs`, which the Sound
  Engineer owns), so it cannot drift from the palette.

### 7.4 Blending: one premultiplied pipeline

**Decision:** a single pipeline with
`BlendState { color: One + OneMinusSrcAlpha (Add), alpha: same }`.

Why: an output of (rgb, a) composites "over" and (rgb, 0) is purely additive,
so fills, dark keylines and glow share one pipeline, even within one fragment.
Draw order is exactly the CPU order, so no separate additive pass can break
"bullets on top". Draw calls cost microseconds here; **covered pixels are the
budget** (§7.10). The frame takes 6 draw calls (§7.5), which needs the
director to amend docs/megablast.md's "≤ 3 draw calls" (§9.3).

### 7.5 Layers and draw calls

| Layer | Contents | Budget |
|---|---|---|
| Bars | Two letterbox bars (zero area at native aspect) | 2 |
| L0 | B1 signature element | 32 |
| L1 | B2 stars (`VIGNETTE_MOD`) | 320 |
| L2 | B3, B4 (`VIGNETTE_MOD`); then on top: HUD scrims, WARNING stripes, the `WARN` border band, intro rules | 384 |
| L3 | Ground: Bastions, craters | 96 |
| L4 | Player shots, muzzle flashes | 384 |
| L5 | Air enemies, Sentinel, bosses (hull → parts → core) | 384 |
| L6 | Telegraphs (charge rings, aim lines, ticks, beam telegraphs), edge warnings, collection line | 256 |
| L7 | Pickups, homing trails | 768 |
| L8 | FX (additive), in priority order | 1,280 |
| L9 | Tethers, drones, ship, engine, graze ring, reticle glow | 48 |
| *Field text* | Hint, intro card, WARNING (glyphon renderer 1) | – |
| L10 | Beams, then all bullet glows, then bullet bodies (Heavy, Orb, Pellet, Needle) | 768 |
| L10b | Reticle marker | 8 |
| L11 | HUD and screen quads (menus, panels, logo) | 384 |
| *HUD text* | HUD, menu and screen text (glyphon renderer 2) | – |
| L12 | Above text: beam wipe, covers | 128 |

The buffer is the const sum of the budgets, 5,242 instances (≈ 252 KB), so
the two cannot drift. Each frame writes only the used range.

Draws: (1) bars, with a full-surface viewport; (2) L0–L9; (3) field text;
(4) L10–L11; (5) HUD text; (6) L12. Both `TextRenderer`s share one
`TextAtlas`. After each text draw, re-set the quad pipeline and both vertex
buffers.

### 7.6 Post-processing: **none**

- **Bloom: no.** Analytic glow already reads as bloom at zero extra passes; a
  real bloom would smear dense bullets into magenta haze and cost render
  targets and milliseconds on llvmpipe. Revisit only if review finds the glow
  flat, as bloom on L8 alone.
- **Scanlines / CRT: no.** They cost bullet contrast and moiré under
  non-integer letterbox scales.
- **Vignette**: a per-instance multiply on L1–L2 (`VIGNETTE_MOD`), not a
  full-screen quad, so it costs no fill and never darkens a bullet.
- **No Lite mode.** The revision-1 `MEGABLAST_FX=lite` fallback is cut: tight
  arc quads, the cleared void and the vignette flag bring the measured
  `stress` cost under budget without it. The effects level (§4.5) is a
  comfort setting, not a performance one.

### 7.7 Letterboxing and HiDPI text

- **Viewport** (integer maths):
  `s = min(W/600, H/800)`, `vp_w = floor(600s)`, `vp_h = floor(800s)`,
  `vp_x = (W − vp_w) / 2`, `vp_y = (H − vp_h) / 2` (integer division).
  Text scale `s_t = vp_w / 600`.
- Clear the surface with the **sector void** (linear). Draw the two
  `LETTERBOX` bars with a full-surface viewport. Then `set_viewport(vp)` and
  `set_scissor_rect(vp)` (u32) for everything else. There is no full-screen
  void quad.
- **Text**: glyphon never calls `set_viewport`, so the pass viewport maps its
  clip space into vp. Therefore glyphon's `Viewport` resolution is
  **(vp_w, vp_h)**, and `TextArea { left: x·s_t, top: y·s_t, scale: s_t,
  bounds: (0, 0, vp_w, vp_h) }`, with **no vp offset**. (Revision 1's
  "full-surface resolution, left = vp.x + x·s" squeezed text to ~52% width at
  1000×700 while looking correct at 600×800.) Buffers are shaped in logical
  metrics; glyphon rasterises at `s_t`, so text is crisp at 2×.
- **Window** (main.rs): keep the 600×800 logical default and add a minimum
  inner size of **450×600** (scale 0.75, LABEL ≥ 8.25 physical px).

### 7.8 Time (dt-based, pause-aware)

| Clock | Source | Used by |
|---|---|---|
| `ui_time` | Real time, dt clamped to [0, 0.1] | Screens, logo, HUD tweens, title. Always advances |
| `world_time` | `lerp(prev.world_ticks, cur.world_ticks, α) · DT` | Gameplay FX, idle animation, blinks, background |

`world_ticks` (§9.2) advances only on unpaused, non-hitstop ticks, so world
time stops for pause and hitstop with no alpha pinning and no backward jump
when a stop ends. Events carry their world tick; an effect's age is
`max(0, world_time − stamp·DT)`, so events from the latest tick never get
negative radii or over-full flashes. FX records are cleared on `RunStarted`
and on returning to Title.

This replaces v1's per-frame `APPROX_FRAME_DT`, which ran effects 2.4× fast at
144 Hz and kept animating while paused.

### 7.9 Seeded render RNG and determinism

The `rand` crate is no longer used in `src/render`. Seeds:

| Use | Seed |
|---|---|
| FX | `SplitMix64(hash(game.seed, event_tick, event_index, salt))` |
| Background chunks | `hash(sector, layer, chunk)` |
| Idle phase | `hash(entity id)` |
| Shake | Value noise seeded by its start tick |

- Renderer-held records exist only as event-stamped inputs to closed-form
  functions: FX, credit roll, damage ghost, chain drop, menu highlight. None
  is integrated per frame. Banking comes from the sim (§3.3).
- No `HashMap`/`HashSet` iteration while emitting instances (std's hasher is
  randomly seeded).
- The same seeded run plus the same frame times gives identical CPU instance
  bytes everywhere, and an identical PNG on the same Mesa build.

### 7.10 Budgets, clamping and the fill gate

`InstanceSink`:
- `push(layer, inst) -> bool` and `reserve(layer, n) -> bool` for whole
  effects. When a layer is full it refuses and counts the drop. It never
  panics and never writes past the buffer, so v1's side-shot overflow panic
  becomes structurally impossible.
- **Coverage counter**: it sums the clipped quad area per layer (from
  `quad_bounds`). It is deterministic and unit-testable, so it is the CI
  performance gate: **≤ 1.6 Mpx in gameplay and ≤ 2.2 Mpx during a Megablast,
  at 1×**.
- Debug builds log drops once per second. The snapshot tool prints drops and
  coverage.

The reviewer's lavapipe probe (4 threads, LLVM 20) measured cost as about
11 CPU-ns per covered fragment plus about 1.5 CPU-µs per instance: fill
dominates, not shader maths. Revision 1 as written cost 36–37 CPU-ms per
`stress` frame (≈ 9–12 ms wall, failing the 8 ms gate); with tight arcs, the
cleared void and the vignette flag it cost ≈ 23 CPU-ms (≈ 6–7.5 ms wall).
The timing gate is therefore **`stress` ≤ 30 CPU-ms/frame at
`LP_NUM_THREADS=4`**, measured as CPU time because wall time on a shared
machine varied ±50%.

### 7.11 Fonts

- Files: `assets/fonts/Orbitron-Variable.ttf` (renamed from
  `Orbitron[wght].ttf`), `ChakraPetch-SemiBold.ttf`,
  `ShareTechMono-Regular.ttf`, and `OFL-<Family>.txt` for each.
- Load with `include_bytes!` as `Source::Binary` (cosmic-text 0.19 rejects
  `Source::File` here) into an empty `fontdb::Database`, then
  `FontSystem::new_with_locale_and_db("en-US".into(), db)`. There is no system
  font scan: startup is faster and text renders identically everywhere.
- Text buffers are cached by (string, style) and reshaped only on change.
- The glyph-coverage test (§6.1) runs in CI.
- README gets a font credit line.

### 7.12 Interpolation and the sim contract

- `SceneView::from_game` is the only reader of `src/game`. A field GD has not
  delivered yet gets a default there, and the dependent visual is skipped
  (for example, no cancel pops until `BulletsCancelled` has positions).
- **One interpolation mechanism: the sim's.** GD §14 keeps `prev_x/prev_y` on
  moving entities, set each tick. The renderer draws at
  `lerp(prev, cur, α)`; for bullets and shots, `pos − v·(1 − α)·DT` is
  equivalent. `FrameInput.prev` shrinks to `{ scroll_y, bg_scroll_y,
  world_ticks }`. (Revision 1 also asked main.rs to snapshot `prev`; that
  second mechanism is withdrawn.)
- The fields and events render needs beyond GD §14 are listed in §9.2.

### 7.13 Snapshot seam (keep it working)

The Tools Engineer is adding a headless constructor and a draw-to-view
function. The render rework keeps their shape, whatever final names land:

- `Renderer::new_headless(w, h)`: no surface, an `Rgba8UnormSrgb` target with
  `RENDER_ATTACHMENT | COPY_SRC`.
- `Renderer::render_to_view(&mut self, view, size, &FrameInput)`: the **only**
  drawing path. The windowed `render()` is just acquire → render_to_view →
  present.
- Pipelines are built per target format.
- `FrameInput { scene: SceneView, prev, alpha, ui_dt, events: &[(u64, GameEvent)],
  effects: EffectsLevel }`, with no hidden globals.
- CI builds the headless path. Every §8 step is verified through it.

---

## 8. Implementation order and acceptance

Each step keeps fmt, clippy and tests green, and is checked with snapshot
PNGs. All steps run on hand-built `SceneView`s until GD's sim lands. The
`stress` probe runs from step 2 on, because fill cost is decided by the
instance and shape work, not at the end.

**Scenes:**

| Scene | Purpose |
|---|---|
| `gallery` | Every shape id × 3 sizes × 4 rotations |
| `showcase` | Every entity, plus 160 bullets of all kinds |
| `boss_overload_focus` | Megalith P3 Overload: 220 bullets, focus fire on a hit core, Needle streams down the shot column, the OVERLOAD banner |
| `focus_graze` | Focus mode with grazes and stock arcs |
| `megablast_{05,20,50}` | Megablast at t = 0.05 / 0.20 / 0.50 s |
| `roster` | Each kind normal, under hit feedback, telegraphing and damaged |
| `boss_{sentinel,warden,crucible,megalith}_p{n}` | Each boss in each phase |
| `hud_states` | All HUD states |
| One per screen, plus `wipe_mid` | Screens and a mid-transition frame |
| `sector_{1,2,3}` | Backgrounds |
| `stress` | 300 bullets, 1,000 FX, a boss |
| `letterbox_1000x700`, `hidpi_1200x1600`, `min_450x600` | Window sizes |

| # | Step | Acceptance |
|---|---|---|
| 0 | **Seams**: `SceneView` + `from_game`, pure `build_frame`, headless `render_to_view` (Tools Engineer), coverage counter, CPU-ms probe | Two `build_frame` runs on the same hand-built scene are byte-identical. Coverage counter unit test |
| 1 | Colour pipeline (`palette.rs`, linearisation, clear colours) | The void pixel is `#05070E` ±1 (the sector void in a sector). Every token's probe swatch samples at its hex ±1. Round-trip test passes |
| 2 | Instance v2, SDF shader, premultiplied blend, `quad_bounds`, `ring()`, `InstanceSink` with reservations | `gallery`: AA edges with no stair steps over 1 px, no clipped glow (`RETICLE` ticks included), additive overlaps brighter, hollow rings glow both sides. `quad_bounds` test per shape id. 10,000 pushes do not panic and report drops. Size test = 48 bytes. `stress`: coverage ≤ 1.6 Mpx, ≤ 30 CPU-ms/frame |
| 3 | Readability core: reticle, ship, focus ring and stock arcs, shots, 5 bullet kinds, pickups, hit feedback, charge glyph | `showcase` and `boss_overload_focus`: bullet components ≥ 160; every non-overlapping bullet's centre pixel is `#FFFFFF`; the reticle is visible over a bullet and during the blink; the reticle disc is 6 px. Masked per-class luminance outside telegraph and hit states: L4 p99 ≤ 0.35; L5 p99 ≤ 0.55 (core-role pixels excluded, ≤ 0.8). A bullet over an explosion keeps its keyline. Protan, deutan and tritan simulations signed off |
| 4 | Letterbox, fonts, both text layers, **HUD** | 1000×700: a 525×700 playfield at x 237–762, `#020308` bars; HUD crops and text ink bounding boxes match the scaled 600×800 capture ±1 px; same for 1200×1600. Orbitron 800 ink coverage ≥ 1.25× Orbitron 400. Glyph-coverage test passes. No L11 or text pixel over an L10 pixel in y 76–744. `hud_states`: hull 3/2/1, meter 0/50/100%, capacity 1–3 with 0–3 stocks, chain live and broken, boss bar with pips, timeout and ESCAPE. Ship at the bottom-left → the hull group at α 0.3. 11–12 px text reviewed in captures |
| 5 | Roster, telegraphs, damage states, edge warnings, collection line | `roster`: measured 2·half + stroke within ±1 px of §3.4; tier colours sample correctly; every GD `Telegraph` kind and every `telegraph_prims` kind is visible; no telegraph is a filled dot |
| 6 | FX (age-based), shake, `FlashLimiter`, hitstop cue, effects level | Identical CPU instance bytes for the same seeded input (and identical PNGs on the same Mesa build). `megablast_*` frames match §4.2. Limiter: 5 requests in 1 s yield ≤ 3 flashes, peak ≤ 0.25, including hit feedback and Death-L discs. A frame-difference test finds no element over 1% of the playfield oscillating above 3 Hz. Pause freezes FX. A REDUCED snapshot set |
| 7 | Screens, menus, transitions, logo | Each screen matches §6.5 positions within ±2 px. `wipe_mid` shows the beam. Logo draw-on at 0.6 s shows about half the strokes |
| 8 | Sentinel and the three bosses | Per phase: roles readable (core vs part vs hull), destroyed parts in `DEAD`, the shield shows while invulnerable. Defeat frames at chain start, middle and end. `boss_overload_focus` passes step 3's tests |
| 9 | Backgrounds × 3 | With entities masked, no pixel above L 0.045 except star blobs ≤ 2 px. Parallax speeds measurable across captures 1 s apart. Runs are identical |
| 10 | Robustness (continuous from step 2) | A resize storm causes no panic. A 10-minute windowed run has no wgpu warnings. `stress` and `megablast_20` stay within coverage and CPU-ms budgets |

---

## 9. Alignment with GAMEPLAY_DESIGN.md: mismatches and requests

GAMEPLAY_DESIGN.md exists, and this document uses its names throughout: Mote,
Skiff, Lancer, Riser, Loom, Bastion, Bulwark, Sapper; Sentinel / Sentinel
Mk II; Warden, Crucible, Megalith; Pellet, Needle, Orb, Heavy, Beam; Chip1,
Chip5, Shard, Power Core. Sizes and hit radii match GD §7.1 and §8 except
where listed below.

### 9.1 Deliberate visual differences from GD's wording (GD owns the text; Art owns the look)

| # | GD says | Art does | Why |
|---|---|---|---|
| 1 | Mote: "22 px diamond" (§7.1) | A 22×20 down-pointing delta with an inner delta | Diamond is reserved for money; Motes die where chips fall, and gold vs amber is ΔE 12 under deuteranopia |
| 2 | Riser: "26 px chevron"; Riser telegraph "edge chevrons" (§7.2) | A barred rocket; edge **triangles** with a lane line | Chevron is reserved for the player family |
| 3 | Hitbox: "a 4 px white dot with a dark ring" (§2.1) | A 6 px disc (r = `core_radius` 3) with a dark gap, crosshair arcs and ticks | The dot is the true collision circle; a 4 px dot would under-draw it |
| 4 | Needle: "4×14 streak" (§8) | 6×14 | A 2 px magenta ring each side, so it never reads as a pale player shot |
| 5 | Heavy: "magenta-red" (§8) | Magenta | Red belongs to enemy bodies |
| 6 | Hit invulnerability: "blinking at 10 Hz" (§2.2) | 7.5 Hz, α 1.0/0.45; steady α 0.5 in REDUCED | Comfort; the ship is a small element either way |
| 7 | Ring telegraphs: "18 dots", "ring of dots", "first row ghosted" (§7.2, §10) | Radial ticks (short capsules) at the real angles | Round magenta dots read as bullets |
| 8 | "Flash" / "Glow" telegraphs, "hit boss collider flashes" (§7.2, §10) | A magenta converging "charge" ring; hit feedback is a partial lerp from `EnemyDamaged` / `BossDamaged`, and the renderer no longer reads `hit_flash` | A white telegraph was masked by the player's own hit flashes on the target |
| 9 | Drone: "visual 14 px" (§2.4) | A 14×16 mini chevron | Player family; nearer the 16 px absorb circle |
| 10 | Lancer: "24×30 arrowhead" | Now an arrowhead `TRIANGLE` (revision 1 drew a diamond) | Aligned |

### 9.2 Contract requests to the Game Designer (GD §14), before GD §15 steps 7–10 land

1. **Tick-stamped events**: `frame_events: Vec<(u64, GameEvent)>`, stamped
   with `world_ticks`.
2. **`Game.world_ticks: u64`**, advancing only on unpaused, non-hitstop ticks.
3. **`BulletsCancelled.positions: Vec<(x, y, BulletKind)>`** (≤ 300), for
   cancel pops.
4. **`Pickup`**: `id, age, vx, vy, prev_x, prev_y, from: Option<BulletKind>`
   (coin-flip phase, homing trails, the shard morph, smooth homing at
   144 Hz).
5. **`prev_x/prev_y`** on `Boss`, `Part` and `Drone`; `Beam` gets previous
   `x0, y0, angle`.
6. **`Enemy.age`**, and **`fuse_ticks_left`** for Sappers.
7. **`EnemyDied.facing`**, to orient the vector shatter.
8. **`telegraph_prims: Vec<TelegraphPrim { kind: Line | Tick | Bracket | Arc,
   a, b, progress }>`** in world coordinates, emitted by the pattern code:
   geometry only, styling stays in render. It is the same data the fairness
   tests assert on, so telegraph and pattern cannot drift apart.
9. The Heavy's fuse and 160 px burst distance as `pub const`s in `src/game`.
10. **`hint: Option<(Hint, ticks)>`**, cleared when the hinted action is
    performed.
11. **`Player.bank_ticks: i8`** in [−10, 10], stepping by 1 per tick toward the
    held horizontal direction (toward 0 when none), so banking is
    deterministic and closed-form.
12. Menus: the Game Over cursor starts on **RETRY**; after RESUME the sim stays
    frozen for **0.4 s (48 ticks)** while the scrim fades.
13. If the director approves §9.3 item 2: a menu item "EFFECTS: FULL / REDUCED"
    in Title and Pause, exposed in `MenuView`.

### 9.3 Decisions for the director

1. **Draw-call rule.** Amend docs/megablast.md "whole frame ≤ 3 draw calls" to
   "one pipeline, ≤ 6 draw calls; covered pixels are the budget". The two text
   layers that keep text under bullets need it.
2. **Accessibility setting.** Amend REDESIGN §9 to allow one item, "EFFECTS:
   FULL / REDUCED", in Title and Pause, plus a skippable 3 s photosensitivity
   notice at boot. Until then REDUCED is reachable only through
   `MEGABLAST_REDUCE_MOTION=1`. FULL already meets the §4.6 limits; REDUCED is
   for comfort.
3. **`src/main.rs` owner.** Its header says no task edits it, but render (frame
   input, minimum window 450×600, surface alpha mode) and gameplay (the new
   `Input`, high-score persistence) both change it. Suggested: the Gameplay
   Engineer owns it and Art submits the render-call diff.
4. **Deferred proposal (post-RC)**: side-panel HUD when each letterbox bar is
   ≥ 180 logical px wide (see the Review log, R14).


**Director decisions (binding, 2026-11-30):**

| # | Decision |
|---|---|
| 1 | **Approved.** The frame budget is "one pipeline, ≤ 6 draw calls; covered pixels are the budget" (supersedes docs/megablast.md's ≤ 3 rule). |
| 2 | **Approved with a change.** "EFFECTS: FULL / REDUCED" ships in Title and Pause (GAMEPLAY_DESIGN §14.2 #13). No blocking boot screen: the title screen carries a one-line photosensitivity notice pointing at the setting instead, so a returning player is never delayed. |
| 3 | **Approved.** The Gameplay Engineer owns `src/main.rs`; Art submits its render-call/window diff and Audio its one audio hook as separate commits; the director merges. |
| 4 | **Approved.** Side-panel HUD deferred until after the release candidate. |
| §9.2 | **All requests approved** (except the Sapper fuse: the Sapper was cut) and added to GAMEPLAY_DESIGN.md §14.2. |
---

## 10. Review log

Two independent critiques of revision 1: **readability** (R1–R22:
readability, accessibility, comfort) and **tech** (T: render technology and
VFX, with a lavapipe probe). Both reviewers' "keep" lists (bullets on top
with a keyline, additive FX below bullets, rationed shake, the FlashLimiter,
the steady reticle, one premultiplied pipeline, `Unorm8x4` sRGB colours, the
48 B layout, no bloom/CRT/HDR, the CPU-pure builder, the seeded RNG) are kept.

### Readability

| # | Point | Decision | Why / what changed |
|---|---|---|---|
| R1 | Telegraph and hit look the same; hit flash strobes | **Accepted** | Hit feedback comes from `EnemyDamaged`/`BossDamaged`, partial lerps (S 70%, M 50%), L-class "under fire"; universal magenta charge ring (§3.2). Flash length 3 ticks, not 2, so a 60 Hz display never misses it |
| R2 | Scrims, stripes and mid-field text cover bullets | **Accepted** | Scrims, stripes and tints at the top of L2; two text layers (§7.5). OVERLOAD goes in the top centre slot with a stripe at y 0–8, not at y 78 (which is inside the field) |
| R3 | Player shots look like Needles | **Accepted** | Dim cyan shots with no core; Needle 6×14. Recomputed: ring vs dimmed shot is ΔE 7 under deuteranopia, so the difference is carried by luminance structure; recorded in §2.5 |
| R4 | Boss core outshines bullets | **Accepted** | Ring + translucent fill + small pulsing inner disc (§3.5) |
| R5 | Reticle has the bullet's signature | **Accepted** | Crosshair arcs and longer ticks; the marker draws above bullets on L10b, the one gameplay element allowed there (C3) |
| R6 | Shapes carry several meanings | **Accepted, two sizes changed** | Diamond = money, chevron = player (§3.1). Drone chevron is half (7, 8), not (6, 7), to stay ≥ GD's 14 px; Lancer is half (12, 15) to match GD's 24×30. By the same rule the Megalith's inset diamond becomes a chamfer and the Shop drone icon a chevron. Mote shape differs from GD (§9.1) |
| R7 | Glow fills gaps; density switch pops | **Accepted, smoothing rejected** | Smaller bullet glows and the continuous ramp from 60 to 200 bullets (C8). The τ 0.25 s smoothing is rejected: it is integrated renderer state (rule 9) and unnecessary, since one bullet changes glow by < 0.5% |
| R8 | Enemy brightness order is backwards | **Accepted** | Outline α per tier flattens composited L to 0.25–0.32; rule 6 rewritten |
| R9 | Telegraphs look like bullets; lethal width not shown | **Accepted, extended** | Ticks replace dots; rule 2 rewritten; beam edge lines with a faint fill; Lancer edge ticks. Also dropped the bullet spawn ring, another magenta non-bullet |
| R10 | L10 draw order unspecified | **Accepted** | Beams, glows, then bodies largest first (§3.6) |
| R11 | Top-left HUD overlaps during bosses | **Accepted** | Boss name and pips in the centre slot; bar at y 64; field top 76; proximity fade on every group, made a pure function of distance |
| R12 | Text contrast and size | **Accepted, extended** | `UI_DIM` #A0AEC4; no `UI_FAINT` text; shadows on all field text; big moments in D-M 16; minimum window 450×600. Also raised LABEL to 11 px and HINT to 12 px |
| R13 | Eye travel from the ship | **Accepted** | Hint at y 560 as field text, RearWarning at y 724, stocks on the graze ring. The 3 s limit and clear-on-action need GD's hint age (§9.2) |
| R14 | Side panels on wide windows | **Rejected for this release** | A second HUD layout doubles the HUD acceptance and snapshot work. The harm it cures (HUD over the ship's zone) is handled by scrims below bullets and the proximity fade. Logged as a post-RC proposal (§9.3) |
| R15 | Photosensitivity | **Accepted; menu item escalated** | 24 px band on L2, limiter for anything ≥ 1%, Death-L r 40, 3 Hz damaged pulse, white-out 0.6, 7.5 Hz blink. The menu toggle and boot notice need a REDESIGN §9 amendment (§9.3); render implements `EffectsLevel` now |
| R16 | Constant motion near fixation | **Accepted** | Static graze ring outside focus (0.5 rad/s in focus); shimmer once; Bulwark/Death-L shake 2 px |
| R17 | Tritanopia not checked | **Accepted** | Tritan column added; ring hue kept, as the reviewer recommended |
| R18 | Heavy's white diamond is invisible | **Accepted** | Dropped |
| R19 | Collection line sub-pixel | **Accepted** | 1 px at α 0.30, plus the shader's sub-pixel clamp |
| R20 | Screen flow | **Accepted** | Keycap component, glyph-coverage test (cmaps verified), NEED n, ESCAPE countdown. RESUME delay and RETRY default are GD requests (§9.2) |
| R21 | Riser warnings easy to miss | **Accepted** | Larger triangle plus an 80 px lane line, for every edge |
| R22 | Weak evidence, missing tests | **Accepted** | The numpy claim is withdrawn (§2.5); `boss_overload_focus` and masked per-class luminance tests added. The L5 test excludes core-role pixels, whose inner disc reaches L 0.8 by design |

### Tech

| # | Point | Decision | Why / what changed |
|---|---|---|---|
| T P0-1 | glyphon renders through the letterbox viewport | **Accepted (option B)** | glyphon resolution = (vp_w, vp_h), no vp offset; integer viewport maths (§7.7). Option B needs no viewport switching around text; text never leaves the playfield now that side panels are deferred |
| T P0-2 | Contract cannot drive the specced visuals | **Accepted, one change** | All requests in §9.2. `telegraph_prims` carry geometry and progress, not alpha, so styling stays in render |
| T P0-3 | Perf gate fails as specced | **Accepted (a–f)** | Tight ARC quads and segmented rings; clear to the void; vignette flag; background simplifications; coverage gate; `stress` from step 2 |
| T P0-4 | Glow formula bugs | **Accepted** | Formula adopted with the sub-pixel clamp (§7.3); colour sign-off moves to real snapshots |
| T P0-5 | Quad bounds underspecified | **Accepted** | `quad_bounds` returns an offset as well as an extent, which the tight ARC quads need |
| T P0-6 | Layering breaks rule 1 and C3 | **Accepted, scrim placement changed** | Scrims at the top of L2, not the end of L9, which would also dim the ship and the reticle glow. Beams before bullets; shake gap fixed by the cleared void |
| T P0-7 | Heavy diamond invisible | **Accepted as "drop"** | An `INK` cut would break the white-centre acceptance test and add nothing that size and the swell do not give |
| T P0-8 | Budgets fail at the signature moment | **Accepted** | L7 768, L10 768; table re-summed (5,242); boss-defeat shatter ≤ 64 everywhere; priority by emission order plus whole-effect reservation; cross-fade cut |
| T P1-1 | Implementation order | **Accepted** | Seams first, HUD moved to step 4, backgrounds last (§8). The main.rs owner question goes to the director (§9.3) |
| T P1-2 | Rule 9 overclaims | **Accepted** | Closed-form tweens, no hash iteration, world-tick clock, clamped ages, FX reset; banking from a sim counter (§9.2) |
| T P1-3 | C8 pops | **Accepted, merged with R7** | Readability's constants chosen: the ramp starts at 60, so dense sector-2 waves already ease the glow |
| T P1-4 | Neighbouring glows wash out keylines | **Accepted** | Glow pass before bodies inside L10 |
| T P1-5 | Composite glow hot spots | **Accepted, logo exempt** | Silhouette-only glow; logo joint beads kept deliberately as vector "beam dwell" |
| T P1-6 | FlashLimiter scope | **Accepted via R15** | Threshold 1% (stricter than the suggested 2%); Death-L disc r 40 |
| T P1-7 | Cuts | **Accepted, generator gets sector motifs** | Cross-fade, vignette quad, B1 glow, Lite and bespoke B3 detail cut. The parametric generator takes per-sector motifs so the sectors stay distinct. Generic vector shatter adopted |
| T P2-1 | Shape size semantics | **Accepted** | Centre-line convention, CAPSULE including caps, hexagon circumradius (§3.1) |
| T P2-2 | DASHED on circles | **Accepted** | Gapped ARC segments; DASHED is CAPSULE-only |
| T P2-3 | AA width and sub-pixel lines | **Accepted** | `length(dpdx(local))`; width clamp with energy scaling |
| T P2-4 | Flat varyings | **Accepted** | §7.2 |
| T P2-5 | INK constant | **Accepted, different mechanism** | Prepended to the WGSL source at pipeline creation; `build.rs` belongs to the Sound Engineer |
| T P2-6 | No sRGB surface | **Accepted** | Shader encode + `ColorMode::Web`; `CompositeAlphaMode::Opaque` (§2.4) |
| T P2-7 | Fonts | **Accepted** | Coverage rules and test (§6.1), `Source::Binary` (§7.11) |
| T P2-8 | Weak acceptance tests | **Accepted** | Crop and ink-box comparisons, overlap-excluded centre test, ink-coverage ratio (§8) |
| T P2-9 | Linear text blending | **Accepted** | Small text reviewed in step-4 captures (§2.4) |
| T P2-10 | `GLOW_FROM_FILL` users | **Accepted** | Listed in §7.2 |
