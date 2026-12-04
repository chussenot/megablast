//! Backgrounds (ART_DIRECTION §5): L0-L2 below everything.
//!
//! Each sector draws B1 (signature, L0), B2 (stars, L1), B3 (megastructure,
//! L2) and B4 (ground grid, L2). Every layer is a pure function of
//! `(sector, bg_scroll · parallax, time)`: periodic parts are computed from
//! the offset directly, random parts per 800 px chunk from
//! `hash(sector, layer, chunk)`. The title draws Halo Drift on the UI clock.

use std::f32::consts::{PI, TAU};

use super::entities::last_event_age;
use super::frame::{hash01, Ctx, DT};
use super::hud::smoothstep;
use super::layers::{InstanceSink, Layer};
use super::palette::{self, Ambient, Srgba};
use super::scene::{SceneEvent, SceneView, ViewState};
use super::shapes::{
    capsule_between, ring_segments, Instance, ARC, CAPSULE, CIRCLE, RECT, VIGNETTE_MOD,
};

/// §5 parallax factors.
pub const P_B1: f32 = 0.03;
pub const P_FAR: f32 = 0.12;
pub const P_NEAR: f32 = 0.25;
pub const P_B3: f32 = 0.55;
pub const P_B4: f32 = 1.0;

const CHUNK: f32 = 800.0;
/// Title drift, px/s of `bg_scroll`, on the UI clock.
const TITLE_DRIFT: f32 = 30.0;

/// The surface clear: the sector void in a sector, `VOID` elsewhere.
pub fn clear_colour(scene: &SceneView) -> Srgba {
    match scene.state {
        ViewState::Title | ViewState::Shop | ViewState::Paused => palette::VOID,
        _ => palette::ambient(scene.sector).void,
    }
}

/// What one background frame is a function of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bg {
    pub sector: u8,
    /// Interpolated `bg_scroll_y` (px, layer factor 1).
    pub scroll: f32,
    /// Animation time, s (world time; UI time on the title).
    pub time: f32,
    /// Near-star streak half-length, px.
    pub streak: f32,
}

impl Bg {
    /// `None` where no background draws (the Shop is a full screen).
    pub fn of(ctx: &Ctx) -> Option<Self> {
        let s = ctx.scene;
        let scroll = ctx.prev.bg_scroll_y + (s.bg_scroll_y - ctx.prev.bg_scroll_y) * ctx.alpha;
        Some(match s.state {
            ViewState::Shop => return None,
            ViewState::Title => Self {
                sector: 1,
                scroll: scroll + ctx.ui_time * TITLE_DRIFT,
                time: ctx.ui_time,
                streak: 0.5 + TITLE_DRIFT * 0.012,
            },
            _ => Self {
                sector: s.sector,
                scroll,
                time: ctx.world_time,
                streak: 0.5 + s.scroll_speed.max(0.0) * 0.012 * speed_mult(ctx),
            },
        })
    }
}

/// The render-side speed multiplier (§5 "Speed"): eases to 4× over 0.3 s
/// during the intro fly-in, the Victory fly-out and the Megablast.
/// Closed-form from the state and event times.
fn speed_mult(ctx: &Ctx) -> f32 {
    let s = ctx.scene;
    let st = s.state_ticks as f32 * DT;
    let mut k: f32 = match s.state {
        ViewState::SectorIntro | ViewState::Victory => smoothstep(0.0, 0.3, st),
        _ => 0.0,
    };
    if let Some(a) = last_event_age(ctx, |e| matches!(e, SceneEvent::MegablastFired { .. })) {
        k = k.max(smoothstep(0.0, 0.3, a) * (1.0 - smoothstep(0.8, 1.1, a)));
    }
    1.0 + 3.0 * k
}

pub fn build(ctx: &Ctx, sink: &mut InstanceSink) {
    let Some(bg) = Bg::of(ctx) else {
        return;
    };
    for (layer, insts) in [
        (Layer::L0, b1(&bg)),
        (Layer::L1, stars(&bg)),
        (Layer::L2, b3(&bg)),
        (Layer::L2, grid(&bg)),
    ] {
        for i in insts {
            sink.push(layer, i);
        }
    }
}

fn amb(bg: &Bg) -> &'static Ambient {
    palette::ambient(bg.sector)
}

/// `y0` moved by `offset`, wrapped into `[lo, hi)` (outside it the element
/// is off screen, so the wrap never shows).
fn wrap(y0: f32, offset: f32, lo: f32, hi: f32) -> f32 {
    lo + (y0 - lo + offset).rem_euclid(hi - lo)
}

/// Chunks that can reach the screen at layer offset `o`, with the screen
/// y of each chunk's local y = 0.
fn chunks(o: f32) -> impl Iterator<Item = (i64, f32)> {
    let c0 = (o / CHUNK).floor() as i64;
    (c0 - 1..=c0 + 2).map(move |c| (c, o - CHUNK * c as f32))
}

fn key(bg: &Bg, layer: u64, chunk: i64) -> u64 {
    (bg.sector as u64) << 56 ^ layer << 48 ^ chunk as u64
}

fn on_screen(p: [f32; 2], m: f32) -> bool {
    (-m..600.0 + m).contains(&p[0]) && (-m..800.0 + m).contains(&p[1])
}

/// A ring of `n` tight `ARC` segments (§3.1), turned by `rot`, keeping
/// the segments whose middle is near the screen (an `ARC`'s span is
/// centred on its rotation, 0 = up). `gap` is each segment's empty share.
fn visible_ring(c: [f32; 2], r: f32, n: usize, gap: f32, rot: f32, t: Instance) -> Vec<Instance> {
    let step = TAU / n as f32;
    let margin = 0.5 * r * step + 2.0;
    (0..n)
        .map(|i| i as f32 * step + rot)
        .filter(|a| on_screen([c[0] + r * a.sin(), c[1] - r * a.cos()], margin))
        .map(|a| {
            let mut s = t;
            s.center = c;
            s.half = [r, r];
            s.rot = a;
            s.p[3] = step * (1.0 - gap) + if gap == 0.0 { 0.01 } else { 0.0 };
            s
        })
        .collect()
}

/// B1: the sector's signature distant element (L0, no glow, no vignette).
pub fn b1(bg: &Bg) -> Vec<Instance> {
    let a = amb(bg);
    let o = bg.scroll * P_B1;
    let line = Instance::new(ARC, [0.0; 2], [1.0; 2]).stroke(2.0, a.body);
    match bg.sector {
        2 => {
            // Furnace sun: ring r 240 at (470, −60) plus 6 hatches.
            let cy = wrap(-60.0, o, -260.0, 1060.0);
            let mut v = visible_ring([470.0, cy], 240.0, ring_segments(240.0) / 2, 0.0, 0.0, line);
            for k in 1..=6 {
                let dy = 30.0 * k as f32;
                let hw = 0.85 * (240.0f32 * 240.0 - dy * dy).sqrt();
                let y = cy + dy;
                if (-4.0..804.0).contains(&y) {
                    v.push(capsule_between([470.0 - hw, y], [470.0 + hw, y], 1.0).fill(a.body));
                }
            }
            v
        }
        3 => {
            // Core iris: rings r 120/180/240 at (300, −80), 6 arcs
            // counter-rotating ±0.05 rad/s.
            let cy = wrap(-80.0, o, -260.0, 1060.0);
            let c = [300.0, cy];
            let mut v = Vec::new();
            for r in [120.0, 180.0, 240.0] {
                v.extend(visible_ring(c, r, ring_segments(r) / 3, 0.15, 0.0, line));
            }
            for k in 0..6 {
                let dir = if k % 2 == 0 { 1.0 } else { -1.0 };
                let r = 150.0 + 30.0 * (k / 2) as f32;
                let rot = k as f32 * TAU / 6.0 + dir * 0.05 * bg.time + PI;
                let mut s = line;
                s.center = c;
                s.half = [r, r];
                s.rot = rot;
                s.p[3] = 0.5;
                if on_screen([c[0] + r * rot.sin(), c[1] - r * rot.cos()], 60.0) {
                    v.push(s);
                }
            }
            v
        }
        _ => {
            // The Halo: crest of r 900 at y 600, rotating 0.01 rad/s.
            let crest = wrap(600.0, o, -100.0, 1700.0);
            visible_ring(
                [300.0, crest + 900.0],
                900.0,
                ring_segments(900.0),
                0.0,
                0.01 * bg.time,
                line,
            )
        }
    }
}

/// B2: far points (0.12), near streaks (0.25) and the sector's motes (L1).
pub fn stars(bg: &Bg) -> Vec<Instance> {
    let a = amb(bg);
    let (far, near) = match bg.sector {
        2 => (40, 60),
        3 => (70, 100),
        _ => (90, 140),
    };
    let mut v = Vec::new();
    for (layer, n, p) in [(1u64, far, P_FAR), (2, near, P_NEAR)] {
        for (c, y0) in chunks(bg.scroll * p) {
            let k = key(bg, layer, c);
            for i in 0..n as u64 {
                // Stratified in y so a screen always holds about n points.
                let y = y0 + (i as f32 + hash01(k, 3 * i)) * CHUNK / n as f32;
                let x = 600.0 * hash01(k, 3 * i + 1);
                if !on_screen([x, y], 4.0) {
                    continue;
                }
                let r = 0.5 + 0.5 * hash01(k, 3 * i + 2);
                let inst = if layer == 1 {
                    Instance::new(CIRCLE, [x, y], [r, r]).fill(a.stars.fade(0.6))
                } else {
                    Instance::new(CAPSULE, [x, y], [r, r.max(bg.streak)]).fill(a.stars)
                };
                v.push(inst.flags(VIGNETTE_MOD));
            }
        }
    }
    // Motes: Foundry embers rise 20–40 px/s; Core dust drifts 6 px/s.
    let motes = match bg.sector {
        2 | 3 => 40,
        _ => 0,
    };
    let k = key(bg, 3, 0);
    for i in 0..motes {
        let h = |j: u64| hash01(k, 4 * i + j);
        let (x, y) = if bg.sector == 2 {
            let speed = 20.0 + 20.0 * h(0);
            let x = 600.0 * h(1) + 6.0 * (bg.time * 0.7 + 6.0 * h(2)).sin();
            (x, 800.0 * h(3) - speed * bg.time + bg.scroll * P_NEAR)
        } else {
            let ang = 1.2 + 0.7 * h(0);
            let x = 600.0 * h(1) + 6.0 * bg.time * ang.cos();
            (
                x,
                800.0 * h(3) + 6.0 * bg.time * ang.sin() + bg.scroll * P_FAR,
            )
        };
        let p = [x.rem_euclid(608.0) - 4.0, y.rem_euclid(808.0) - 4.0];
        v.push(
            Instance::new(CIRCLE, p, [0.5, 0.5])
                .fill(a.stars.a(0.35))
                .flags(VIGNETTE_MOD),
        );
    }
    v
}

/// Positions of a period-`step` lattice moved by `o`, covering the screen.
fn periodic(o: f32, step: f32, phase: f32) -> impl Iterator<Item = f32> {
    let first = (o + phase).rem_euclid(step) - step;
    (0..)
        .map(move |k| first + k as f32 * step)
        .take_while(move |&y| y < 800.0 + step)
}

/// B3: one megastructure generator, per-sector parameters (0.55, L2).
pub fn b3(bg: &Bg) -> Vec<Instance> {
    let col = amb(bg).structure;
    let o = bg.scroll * P_B3;
    let mut v = Vec::new();
    let (rails, brace): (&[f32], Option<f32>) = match bg.sector {
        2 => (&[55.0, 65.0, 535.0, 545.0], Some(128.0)),
        3 => (&[48.0, 552.0], None),
        _ => (&[36.0, 564.0], Some(160.0)),
    };
    v.extend(
        rails
            .iter()
            .map(|&x| Instance::new(RECT, [x, 400.0], [1.0, 400.0]).fill(col)),
    );
    if let Some(step) = brace {
        let (l, r) = (rails[0], rails[rails.len() - 1]);
        for y in periodic(o, step, 0.0) {
            v.push(capsule_between([l, y], [l + 24.0, y + 24.0], 0.75).fill(col));
            v.push(capsule_between([r, y], [r - 24.0, y + 24.0], 0.75).fill(col));
        }
    }
    match bg.sector {
        2 => {
            // Grate bar pairs every 256 px, between the inner flanges.
            for y in periodic(o, 256.0, 96.0) {
                for dy in [0.0, 8.0] {
                    v.push(Instance::new(RECT, [300.0, y + dy], [234.0, 1.0]).fill(col));
                }
            }
        }
        3 => {
            v.extend(honeycomb(o, col));
            // Spokes toward the vanishing point (300, −400).
            for x0 in [-60.0, 120.0, 480.0, 660.0] {
                let b = [x0 + (300.0 - x0) * 0.4, 820.0 - 1220.0 * 0.4];
                v.push(capsule_between([x0, 820.0], b, 0.75).fill(col));
            }
        }
        _ => {
            // Passing ring arcs r 700, one per chunk, left or right.
            let line = Instance::new(ARC, [0.0; 2], [1.0; 2]).stroke(1.5, col);
            for (c, y0) in chunks(o) {
                let k = key(bg, 4, c);
                let cx = if hash01(k, 0) < 0.5 { -480.0 } else { 1080.0 };
                let cy = y0 + 200.0 + 400.0 * hash01(k, 1);
                v.extend(visible_ring(
                    [cx, cy],
                    700.0,
                    ring_segments(700.0),
                    0.25,
                    0.0,
                    line,
                ));
            }
        }
    }
    for i in &mut v {
        i.shape |= VIGNETTE_MOD;
    }
    v
}

/// The Core's honeycomb beside the rails: pointy-top hexes r 48 as
/// deduplicated edge capsules.
fn honeycomb(o: f32, col: Srgba) -> Vec<Instance> {
    const R: f32 = 48.0;
    let w = R * 3f32.sqrt();
    let row_h = 1.5 * R;
    // Row `row` sits at screen y = row·row_h + o (mod nothing: a lattice).
    let first = ((-o - 2.0 * row_h) / row_h).floor() as i64;
    let quant = |p: [f32; 2]| [(p[0] * 2.0).round() as i32, (p[1] * 2.0).round() as i32];
    let mut edges: Vec<([i32; 2], [i32; 2])> = Vec::new();
    let mut v = Vec::new();
    for row in first..first + (800.0 / row_h) as i64 + 5 {
        let cy = row as f32 * row_h + o;
        let shift = if row.rem_euclid(2) == 1 { 0.5 * w } else { 0.0 };
        for col_i in -1..9 {
            let cx = col_i as f32 * w + shift;
            if cx > 90.0 && cx < 510.0 {
                continue;
            }
            let corner = |j: usize| {
                let t = j as f32 * TAU / 6.0;
                [cx + R * t.sin(), cy - R * t.cos()]
            };
            for j in 0..6 {
                let (p, q) = (corner(j), corner(j + 1));
                let e = (quant(p).min(quant(q)), quant(p).max(quant(q)));
                if edges.contains(&e) || !(on_screen(p, 2.0) || on_screen(q, 2.0)) {
                    continue;
                }
                edges.push(e);
                v.push(capsule_between(p, q, 0.75).fill(col));
            }
        }
    }
    v
}

/// B4: the ground grid (1.0, L2): horizontal every 64 px, vertical every 96.
pub fn grid(bg: &Bg) -> Vec<Instance> {
    let col = amb(bg).grid;
    let o = bg.scroll * P_B4;
    let mut v: Vec<Instance> = periodic(o, 64.0, 0.0)
        .filter(|y| (-1.0..801.0).contains(y))
        .map(|y| Instance::new(RECT, [300.0, y], [300.0, 0.5]).fill(col))
        .collect();
    v.extend(
        (0..6)
            .map(|k| Instance::new(RECT, [60.0 + 96.0 * k as f32, 400.0], [0.5, 400.0]).fill(col)),
    );
    for i in &mut v {
        i.shape |= VIGNETTE_MOD;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bg(sector: u8, scroll: f32) -> Bg {
        Bg {
            sector,
            scroll,
            time: 3.0,
            streak: 1.2,
        }
    }

    fn has(v: &[Instance], want: [f32; 2]) -> bool {
        v.iter()
            .any(|j| (j.center[0] - want[0]).abs() < 0.01 && (j.center[1] - want[1]).abs() < 0.01)
    }

    /// Parallax measured from the instances: every element of a layer at
    /// scroll + 120 (2 s at 60 px/s) is found at its earlier position moved
    /// down by `parallax · 120`, away from the screen edges.
    #[test]
    fn parallax_speeds_are_measurable() {
        type LayerFn = fn(&Bg) -> Vec<Instance>;
        let d = 120.0;
        for sector in 1..=3 {
            let layers: [(&str, LayerFn, f32); 3] =
                [("b1", b1, P_B1), ("b3", b3, P_B3), ("grid", grid, P_B4)];
            for (name, f, p) in layers {
                let (a, b) = (f(&bg(sector, 1000.0)), f(&bg(sector, 1000.0 + d)));
                let mut n = 0;
                // Static parts (rails, the Core's perspective spokes) are
                // skipped: they have no parallax to measure.
                for i in a.iter().filter(|i| i.half[1] < 300.0 && !has(&b, i.center)) {
                    let want = [i.center[0], i.center[1] + p * d];
                    if !(100.0..700.0).contains(&want[1]) {
                        continue;
                    }
                    n += 1;
                    assert!(has(&b, want), "sector {sector} {name}: nothing at {want:?}");
                }
                assert!(
                    n > 0 || name == "b1",
                    "sector {sector} {name}: nothing measured"
                );
            }
            let (a, b) = (stars(&bg(sector, 1000.0)), stars(&bg(sector, 1000.0 + d)));
            for (shape, p) in [(CIRCLE, P_FAR), (CAPSULE, P_NEAR)] {
                let mut n = 0;
                for i in a.iter().filter(|i| i.id() == shape && i.half[0] > 0.5) {
                    let want = [i.center[0], i.center[1] + p * d];
                    if !(100.0..700.0).contains(&want[1]) {
                        continue;
                    }
                    n += 1;
                    assert!(
                        has(&b, want),
                        "sector {sector} stars {p}: nothing at {want:?}"
                    );
                }
                assert!(n > 10, "sector {sector}: too few stars ({n})");
            }
        }
    }

    #[test]
    fn layers_are_pure_and_within_budget() {
        for sector in 1..=3 {
            for scroll in [0.0, 333.3, 12_345.6] {
                let g = bg(sector, scroll);
                assert_eq!(stars(&g), stars(&g));
                assert_eq!(b3(&g), b3(&g));
                assert!(b1(&g).len() <= 32, "B1 {}", b1(&g).len());
                assert!(stars(&g).len() <= 320, "B2 {}", stars(&g).len());
                let l2 = b3(&g).len() + grid(&g).len();
                assert!(l2 <= 300, "sector {sector} L2 {l2}");
            }
        }
    }

    #[test]
    fn stars_stay_within_two_px() {
        for sector in 1..=3 {
            for i in stars(&bg(sector, 777.0)) {
                assert!(i.half[0] <= 1.0, "star radius {}", i.half[0]);
            }
        }
    }
}
