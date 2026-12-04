//! The 48-byte instance (ART_DIRECTION §7.2), shape ids and flags (§3.1),
//! `quad_bounds` (mirrored in `shader.wgsl`) and CPU geometry helpers:
//! segmented rings, capsules between points and polygon outlines for the
//! vector shatter.

use bytemuck::{Pod, Zeroable};

use super::palette::{Srgba, CLEAR};

pub const RECT: u32 = 0;
pub const CHAMFER: u32 = 1;
pub const CIRCLE: u32 = 2;
pub const ARC: u32 = 3;
pub const TRIANGLE: u32 = 4;
pub const DIAMOND: u32 = 5;
pub const HEXAGON: u32 = 6;
pub const CHEVRON: u32 = 7;
pub const CAPSULE: u32 = 8;
pub const GLINT: u32 = 9;
pub const BULLET_ORB: u32 = 10;
pub const BULLET_RICE: u32 = 11;
pub const RETICLE: u32 = 12;
pub const GRADIENT_V: u32 = 13;
pub const STRIPES: u32 = 14;
/// Number of shape ids in use (15 is reserved).
pub const SHAPE_COUNT: u32 = 15;

pub const ADDITIVE: u32 = 1 << 8;
pub const DASHED: u32 = 1 << 9;
pub const GLOW_FROM_FILL: u32 = 1 << 10;
pub const VIGNETTE_MOD: u32 = 1 << 11;
pub const GLOW_ONLY: u32 = 1 << 12;

/// The reticle's fixed tick radius (§7.2): its quad never grows with glow.
pub const RETICLE_EXTENT: f32 = 10.5;
/// Anti-aliasing margin every quad carries.
pub const AA_PAD: f32 = 1.5;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Instance {
    pub center: [f32; 2],
    pub half: [f32; 2],
    pub rot: f32,
    pub shape: u32,
    /// Stroke px, glow radius px, glow intensity, shape param.
    pub p: [f32; 4],
    pub c1: Srgba,
    pub c2: Srgba,
}

const _: () = assert!(std::mem::size_of::<Instance>() == 48);

impl Instance {
    pub fn new(shape: u32, center: [f32; 2], half: [f32; 2]) -> Self {
        Self {
            center,
            half,
            rot: 0.0,
            shape,
            p: [0.0; 4],
            c1: CLEAR,
            c2: CLEAR,
        }
    }
    pub fn rot(mut self, rot: f32) -> Self {
        self.rot = rot;
        self
    }
    pub fn stroke(mut self, width: f32, c: Srgba) -> Self {
        self.p[0] = width;
        self.c1 = c;
        self
    }
    pub fn fill(mut self, c: Srgba) -> Self {
        self.c2 = c;
        self
    }
    pub fn glow(mut self, radius: f32, intensity: f32) -> Self {
        self.p[1] = radius;
        self.p[2] = intensity;
        self
    }
    pub fn half_xy(mut self, x: f32, y: f32) -> Self {
        self.half = [x, y];
        self
    }
    pub fn param(mut self, w: f32) -> Self {
        self.p[3] = w;
        self
    }
    pub fn flags(mut self, f: u32) -> Self {
        self.shape |= f;
        self
    }
    pub fn id(&self) -> u32 {
        self.shape & 0xFF
    }
    /// Multiplies both colours' alpha (fades and proximity dims).
    pub fn fade(mut self, k: f32) -> Self {
        self.c1 = self.c1.fade(k);
        self.c2 = self.c2.fade(k);
        self
    }
}

/// Local-space box `(offset, ext)` covering stroke, glow and 1.5 px AA.
/// Mirrored in `shader.wgsl`.
pub fn quad_bounds(shape: u32, half: [f32; 2], p: [f32; 4]) -> ([f32; 2], [f32; 2]) {
    let m = 0.5 * p[0] + p[1] + AA_PAD;
    match shape & 0xFF {
        CIRCLE | HEXAGON => {
            let r = half[0] + m;
            ([0.0, 0.0], [r, r])
        }
        ARC => {
            let r = half[0];
            let s = (0.5 * p[3]).clamp(0.0, std::f32::consts::FRAC_PI_2);
            let (sin, cos) = s.sin_cos();
            let y_top = -r - m;
            let y_bot = -r * cos + m;
            (
                [0.0, 0.5 * (y_top + y_bot)],
                [r * sin + m, 0.5 * (y_bot - y_top)],
            )
        }
        BULLET_ORB => {
            let r = half[0] + p[0] + p[1] + AA_PAD;
            ([0.0, 0.0], [r, r])
        }
        BULLET_RICE => {
            let k = p[0] + p[1] + AA_PAD;
            ([0.0, 0.0], [half[0] + k, half[1] + k])
        }
        RETICLE => {
            let r = RETICLE_EXTENT + AA_PAD;
            ([0.0, 0.0], [r, r])
        }
        _ => ([0.0, 0.0], [half[0] + m, half[1] + m]),
    }
}

/// Area of `inst`'s quad clipped to the 600x800 playfield, in logical px².
pub fn clipped_area(inst: &Instance) -> f32 {
    let (off, ext) = quad_bounds(inst.shape, inst.half, inst.p);
    let (s, c) = inst.rot.sin_cos();
    let center = [
        inst.center[0] + c * off[0] - s * off[1],
        inst.center[1] + s * off[0] + c * off[1],
    ];
    let hx = (c * ext[0]).abs() + (s * ext[1]).abs();
    let hy = (s * ext[0]).abs() + (c * ext[1]).abs();
    let w = ((center[0] + hx).min(600.0) - (center[0] - hx).max(0.0)).max(0.0);
    let h = ((center[1] + hy).min(800.0) - (center[1] - hy).max(0.0)).max(0.0);
    let aabb = 4.0 * hx * hy;
    if aabb <= 0.0 {
        return 0.0;
    }
    // shortcut: scales the clipped AABB by the oriented/AABB area ratio;
    // exact for axis-aligned quads, which most large ones are.
    w * h * (4.0 * ext[0] * ext[1] / aabb)
}

/// Rotation from a velocity: 0 = up, clockwise (§7.2).
pub fn rot_from_velocity(vx: f32, vy: f32) -> f32 {
    vx.atan2(-vy)
}

/// Rotates a local offset by `rot` (clockwise, y down) and adds `origin`.
pub fn place(origin: [f32; 2], rot: f32, local: [f32; 2]) -> [f32; 2] {
    let (s, c) = rot.sin_cos();
    [
        origin[0] + c * local[0] - s * local[1],
        origin[1] + s * local[0] + c * local[1],
    ]
}

/// A `CAPSULE` from `a` to `b` with radius `r` (caps included).
pub fn capsule_between(a: [f32; 2], b: [f32; 2], r: f32) -> Instance {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt();
    Instance::new(
        CAPSULE,
        [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5],
        [r, 0.5 * len + r],
    )
    .rot(rot_from_velocity(dx, dy))
}

/// Segment count for a ring of radius `r` (§3.1).
pub fn ring_segments(r: f32) -> usize {
    ((std::f32::consts::TAU * r / 48.0).round() as usize).clamp(8, 64)
}

/// A ring of radius `r` as tight `ARC` segments (§3.1). `gap` (0..1) is the
/// fraction of each segment left empty, for segmented/dashed rings.
/// `template` carries stroke, glow and colours.
pub fn ring(center: [f32; 2], r: f32, gap: f32, template: Instance) -> Vec<Instance> {
    let n = ring_segments(r);
    let step = std::f32::consts::TAU / n as f32;
    let sweep = step * (1.0 - gap.clamp(0.0, 0.95)) + if gap == 0.0 { 0.01 } else { 0.0 };
    (0..n)
        .map(|i| {
            let mut s = template;
            s.shape = ARC | (template.shape & !0xFF);
            s.center = center;
            s.half = [r, r];
            s.rot = i as f32 * step;
            s.p[3] = sweep;
            s
        })
        .collect()
}

/// Polygon outline (local, rot 0) for the vector shatter (§3.2 "Death"):
/// each consecutive pair is an edge. Circles and capsules become chords.
pub fn outline(shape: u32, half: [f32; 2], param: f32) -> Vec<[f32; 2]> {
    let [w, h] = half;
    match shape & 0xFF {
        TRIANGLE => vec![[0.0, -h], [w, h], [-w, h]],
        DIAMOND | GLINT => vec![[0.0, -h], [w, 0.0], [0.0, h], [-w, 0.0]],
        CHEVRON => vec![[0.0, -h], [w, h], [0.0, h - param], [-w, h]],
        RECT | GRADIENT_V | STRIPES => vec![[-w, -h], [w, -h], [w, h], [-w, h]],
        CHAMFER => {
            let c = param.min(w).min(h);
            vec![
                [-w + c, -h],
                [w - c, -h],
                [w, -h + c],
                [w, h - c],
                [w - c, h],
                [-w + c, h],
                [-w, h - c],
                [-w, -h + c],
            ]
        }
        HEXAGON => (0..6)
            .map(|k| {
                let a = k as f32 * std::f32::consts::FRAC_PI_3;
                [w * a.sin(), -w * a.cos()]
            })
            .collect(),
        CAPSULE => vec![[0.0, -h], [w, 0.0], [0.0, h], [-w, 0.0]],
        _ => (0..7)
            .map(|k| {
                let a = k as f32 * std::f32::consts::TAU / 7.0;
                [w * a.sin(), -w * a.cos()]
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(stroke: f32, glow: f32, w: f32) -> [f32; 4] {
        [stroke, glow, 0.5, w]
    }

    #[test]
    fn instance_is_48_bytes() {
        assert_eq!(std::mem::size_of::<Instance>(), 48);
    }

    #[test]
    fn quad_bounds_per_shape_id() {
        let h = [10.0, 6.0];
        for id in 0..SHAPE_COUNT {
            let (off, ext) = quad_bounds(id, h, p(2.0, 4.0, 1.0));
            let m = 1.0 + 4.0 + AA_PAD;
            match id {
                CIRCLE | HEXAGON => {
                    assert_eq!(off, [0.0, 0.0]);
                    assert_eq!(ext, [10.0 + m, 10.0 + m]);
                }
                ARC => {
                    // Sweep 1 rad: x = ±10 sin(0.5), y from -10 to -10 cos(0.5).
                    let s = 0.5f32;
                    assert!((ext[0] - (10.0 * s.sin() + m)).abs() < 1e-4);
                    let top = off[1] - ext[1];
                    let bot = off[1] + ext[1];
                    assert!((top - (-10.0 - m)).abs() < 1e-4);
                    assert!((bot - (-10.0 * s.cos() + m)).abs() < 1e-4);
                }
                BULLET_ORB => assert_eq!(ext, [10.0 + 2.0 + 4.0 + AA_PAD; 2]),
                BULLET_RICE => assert_eq!(ext, [10.0 + 7.5, 6.0 + 7.5]),
                RETICLE => assert_eq!(ext, [RETICLE_EXTENT + AA_PAD; 2]),
                _ => assert_eq!(ext, [10.0 + m, 6.0 + m], "shape {id}"),
            }
        }
    }

    #[test]
    fn reticle_bounds_ignore_glow() {
        let (_, a) = quad_bounds(RETICLE, [3.0, 3.0], p(0.0, 0.0, 0.0));
        let (_, b) = quad_bounds(RETICLE, [3.0, 3.0], p(0.0, 30.0, 0.0));
        assert_eq!(a, b);
    }

    #[test]
    fn rings_over_forty_px_are_segmented() {
        assert_eq!(ring_segments(10.0), 8);
        assert_eq!(ring_segments(700.0), 64);
        let r = ring(
            [0.0, 0.0],
            100.0,
            0.0,
            Instance::new(ARC, [0.0; 2], [0.0; 2]),
        );
        assert_eq!(r.len(), 13);
        assert!(r.iter().all(|s| s.id() == ARC));
    }

    #[test]
    fn clipped_area_clips_to_the_playfield() {
        let i = Instance::new(RECT, [0.0, 0.0], [10.0 - AA_PAD, 10.0 - AA_PAD]);
        assert!((clipped_area(&i) - 100.0).abs() < 1e-3);
        let j = Instance::new(RECT, [300.0, 400.0], [10.0 - AA_PAD, 10.0 - AA_PAD]);
        assert!((clipped_area(&j) - 400.0).abs() < 1e-3);
    }

    #[test]
    fn velocity_rotation_convention() {
        assert!(rot_from_velocity(0.0, -1.0).abs() < 1e-6);
        assert!((rot_from_velocity(1.0, 0.0) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        let q = place([0.0, 0.0], std::f32::consts::FRAC_PI_2, [0.0, -1.0]);
        assert!((q[0] - 1.0).abs() < 1e-6 && q[1].abs() < 1e-6);
    }
}
