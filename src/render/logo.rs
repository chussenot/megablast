//! The MEGABLAST logo (ART_DIRECTION §6.3): 50 `CAPSULE` strokes on a
//! 4×6 grid per letter, drawn on as a vector beam, with breathing glow,
//! a scan beam and the Megablast echo ring. All in UI time.

use super::layers::{InstanceSink, Layer};
use super::palette::*;
use super::shapes::*;

/// Polylines per letter, in grid units (x 0–4, y 0–6).
const M: &[&[(f32, f32)]] = &[&[(0.0, 6.0), (0.0, 0.0), (2.0, 3.2), (4.0, 0.0), (4.0, 6.0)]];
const E: &[&[(f32, f32)]] = &[
    &[(4.0, 0.0), (0.0, 0.0), (0.0, 6.0), (4.0, 6.0)],
    &[(0.0, 3.0), (3.0, 3.0)],
];
const G: &[&[(f32, f32)]] = &[&[
    (4.0, 1.0),
    (3.0, 0.0),
    (1.0, 0.0),
    (0.0, 1.0),
    (0.0, 5.0),
    (1.0, 6.0),
    (3.0, 6.0),
    (4.0, 5.0),
    (4.0, 3.0),
    (2.0, 3.0),
]];
const A: &[&[(f32, f32)]] = &[
    &[(0.0, 6.0), (0.0, 2.0), (2.0, 0.0), (4.0, 2.0), (4.0, 6.0)],
    &[(0.0, 4.0), (4.0, 4.0)],
];
const B: &[&[(f32, f32)]] = &[
    &[
        (0.0, 6.0),
        (0.0, 0.0),
        (3.0, 0.0),
        (4.0, 1.0),
        (4.0, 2.0),
        (3.0, 3.0),
        (0.0, 3.0),
    ],
    &[(3.0, 3.0), (4.0, 4.0), (4.0, 5.0), (3.0, 6.0), (0.0, 6.0)],
];
const L: &[&[(f32, f32)]] = &[&[(0.0, 0.0), (0.0, 6.0), (4.0, 6.0)]];
const S: &[&[(f32, f32)]] = &[&[
    (4.0, 0.0),
    (1.0, 0.0),
    (0.0, 1.0),
    (0.0, 2.0),
    (1.0, 3.0),
    (3.0, 3.0),
    (4.0, 4.0),
    (4.0, 5.0),
    (3.0, 6.0),
    (0.0, 6.0),
]];
const T: &[&[(f32, f32)]] = &[&[(0.0, 0.0), (4.0, 0.0)], &[(2.0, 0.0), (2.0, 6.0)]];

const WORD: [&[&[(f32, f32)]]; 9] = [M, E, G, A, B, L, A, S, T];

/// Every stroke of the word as (a, b) in grid units, in draw order.
pub fn strokes() -> Vec<([f32; 2], [f32; 2])> {
    let mut v = Vec::new();
    for (i, letter) in WORD.iter().enumerate() {
        let x0 = i as f32 * 5.5;
        for line in letter.iter() {
            for w in line.windows(2) {
                v.push(([x0 + w[0].0, w[0].1], [x0 + w[1].0, w[1].1]));
            }
        }
    }
    v
}

/// Draw-on: strokes grow in order over 1.2 s, each over 0.08 s. Returns
/// each stroke's grown fraction at `t`.
pub fn draw_on(t: f32, n: usize) -> impl Iterator<Item = f32> {
    let step = (1.2 - 0.08) / (n.max(2) - 1) as f32;
    (0..n).map(move |i| ((t - i as f32 * step) / 0.08).clamp(0.0, 1.0))
}

/// The logo centred at `c` with `unit` px per grid unit, at UI time `t`
/// since it appeared (draw-on), faded by `alpha`.
pub fn build(sink: &mut InstanceSink, c: [f32; 2], unit: f32, t: f32, scale: f32, alpha: f32) {
    let all = strokes();
    let u = unit * scale;
    let origin = [c[0] - 0.5 * 48.0 * u, c[1] - 3.0 * u];
    let at = |p: [f32; 2]| [origin[0] + p[0] * u, origin[1] + p[1] * u];
    let breathe = 0.25 + 0.15 * (0.5 - 0.5 * (t * std::f32::consts::TAU / 3.0).cos());
    let core = hex(0xF2FEFF, 255).fade(alpha);
    for ((a, b), f) in all.iter().zip(draw_on(t, all.len())) {
        if f <= 0.0 {
            continue;
        }
        let (pa, pb) = (at(*a), at(*b));
        let end = [pa[0] + (pb[0] - pa[0]) * f, pa[1] + (pb[1] - pa[1]) * f];
        sink.push(
            Layer::L11,
            capsule_between(pa, end, 1.5 * scale.max(0.4))
                .stroke(0.0, YOU_CYAN.a(breathe * alpha))
                .fill(core)
                .glow(14.0 * scale, 1.0),
        );
    }
    if unit < 8.0 {
        return;
    }
    // Dimension rules 14 px above and below, with end ticks.
    let w = 48.0 * u;
    for y in [origin[1] - 14.0, origin[1] + 6.0 * u + 14.0] {
        sink.push(
            Layer::L11,
            Instance::new(RECT, [c[0], y], [0.5 * w, 0.5]).fill(UI_FAINT.fade(alpha)),
        );
        for x in [c[0] - 0.5 * w, c[0] + 0.5 * w] {
            sink.push(
                Layer::L11,
                Instance::new(RECT, [x, y], [0.5, 4.0]).fill(UI_FAINT.fade(alpha)),
            );
        }
    }
    if t < 1.2 {
        return;
    }
    // Scan beam every 5 s over 0.4 s; echo ring every 6 s over 1.2 s.
    let scan = (t - 1.2) % 5.0;
    if scan < 0.4 {
        let y = origin[1] - 4.0 + (6.0 * u + 8.0) * scan / 0.4;
        sink.push(
            Layer::L11,
            Instance::new(RECT, [c[0], y], [260.0 * scale, 0.5])
                .fill(WHITE.a(0.6 * alpha))
                .flags(ADDITIVE),
        );
    }
    let echo = (t - 1.2) % 6.0;
    if echo < 1.2 {
        let k = echo / 1.2;
        let tmpl = Instance::new(ARC, c, [1.0, 1.0])
            .stroke(1.5, WHITE.a(0.2 * (1.0 - k) * alpha))
            .flags(ADDITIVE);
        for seg in ring(c, (340.0 * k).max(41.0), 0.3, tmpl) {
            sink.push(Layer::L11, seg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_is_fifty_strokes_480_px_wide_at_unit_10() {
        let s = strokes();
        assert_eq!(s.len(), 50);
        let max_x = s.iter().map(|(a, b)| a[0].max(b[0])).fold(0.0, f32::max);
        assert!((max_x * 10.0 - 480.0).abs() < 1e-3);
    }

    #[test]
    fn draw_on_at_0_6_s_shows_about_half_the_strokes() {
        let n = strokes().len();
        let shown = draw_on(0.6, n).filter(|&f| f > 0.0).count();
        assert!((n / 2 - 3..=n / 2 + 3).contains(&shown), "{shown} of {n}");
        assert!(draw_on(1.2, n).all(|f| f == 1.0));
    }
}
