//! Telegraphs: the warning every enemy and boss attack shows before it
//! fires (§8 rule 6, §14). Geometry only; styling stays in render.

/// What a telegraph looks like. Angles are radians in the sim's
/// convention: 0 = straight up, positive = clockwise (toward +x).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TelegraphShape {
    /// One aim line from the emitter.
    AimLine { angle: f32 },
    /// `count` lines centred on `angle`, `step` apart.
    Fan { angle: f32, step: f32, count: u8 },
    /// `count` radial ticks starting at `angle0`.
    Ring { count: u8, angle0: f32 },
    /// A gap bracket of width `w` centred on `x` (walls).
    Gap { x: f32, w: f32 },
    /// A beam or pillar line from (x0, y0) at `angle`, width `w`.
    Beam {
        x0: f32,
        y0: f32,
        angle: f32,
        w: f32,
    },
    /// Lattice rows: first x, pitch, count, zigzag shift.
    Rows {
        x0: f32,
        pitch: f32,
        count: u8,
        zig: f32,
    },
    /// Converging charge glow.
    Glow,
    /// Short flash.
    Flash,
}

/// A running telegraph: `ticks` elapsed of `duration`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Telegraph {
    pub ticks: u16,
    pub duration: u16,
    pub shape: TelegraphShape,
}

impl Telegraph {
    pub fn new(duration: u16, shape: TelegraphShape) -> Self {
        Self {
            ticks: 0,
            duration,
            shape,
        }
    }

    /// 0..1 progress.
    pub fn progress(&self) -> f32 {
        if self.duration == 0 {
            1.0
        } else {
            (self.ticks as f32 / self.duration as f32).min(1.0)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrimKind {
    Line,
    Tick,
    Bracket,
    Arc,
}

/// One telegraph primitive in world coordinates (§14.2 #8), rebuilt every
/// tick from the live telegraphs: `a` and `b` are the segment ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TelegraphPrim {
    pub kind: PrimKind,
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub progress: f32,
}

use super::patterns::dir;
use super::{BeamKind, BeamState, Game};

/// Length of aim and fan lines.
pub const PRIM_LINE_LENGTH: f32 = 140.0;

/// The world-space primitives of one telegraph at (x, y) on a body of
/// radius `r`.
pub fn prims(t: &Telegraph, x: f32, y: f32, r: f32, out: &mut Vec<TelegraphPrim>) {
    let progress = t.progress();
    let line = |a: f32, len: f32| TelegraphPrim {
        kind: PrimKind::Line,
        a: (x, y),
        b: (x + dir(a).0 * len, y + dir(a).1 * len),
        progress,
    };
    match t.shape {
        TelegraphShape::AimLine { angle } => out.push(line(angle, PRIM_LINE_LENGTH)),
        TelegraphShape::Fan { angle, step, count } => {
            let c = (count as f32 - 1.0) / 2.0;
            out.extend((0..count).map(|i| line(angle + (i as f32 - c) * step, PRIM_LINE_LENGTH)));
        }
        TelegraphShape::Ring { count, angle0 } => {
            let step = std::f32::consts::TAU / count.max(1) as f32;
            out.extend((0..count).map(|i| {
                let (dx, dy) = dir(angle0 + i as f32 * step);
                TelegraphPrim {
                    kind: PrimKind::Tick,
                    a: (x + dx * (r + 4.0), y + dy * (r + 4.0)),
                    b: (x + dx * (r + 12.0), y + dy * (r + 12.0)),
                    progress,
                }
            }));
        }
        TelegraphShape::Gap { x: gx, w } => out.push(TelegraphPrim {
            kind: PrimKind::Bracket,
            a: (gx - w / 2.0, y),
            b: (gx + w / 2.0, y),
            progress,
        }),
        TelegraphShape::Beam { x0, y0, angle, .. } => out.push(TelegraphPrim {
            kind: PrimKind::Line,
            a: (x0, y0),
            b: (x0 + dir(angle).0 * 1000.0, y0 + dir(angle).1 * 1000.0),
            progress,
        }),
        TelegraphShape::Rows {
            x0,
            pitch,
            count,
            zig,
        } => out.extend((0..count).map(|i| {
            let px = x0 + pitch * i as f32 + zig;
            TelegraphPrim {
                kind: PrimKind::Tick,
                a: (px, y),
                b: (px, y + 12.0),
                progress,
            }
        })),
        TelegraphShape::Glow | TelegraphShape::Flash => out.push(TelegraphPrim {
            kind: PrimKind::Arc,
            a: (x, y),
            b: (x + r + 6.0, y),
            progress,
        }),
    }
}

impl Game {
    /// Rebuilds `telegraph_prims` from every live telegraph and beam
    /// telegraph (§14.2 #8).
    pub(crate) fn rebuild_telegraph_prims(&mut self) {
        let mut out = std::mem::take(&mut self.telegraph_prims);
        out.clear();
        for e in &self.enemies {
            if let Some(t) = &e.telegraph {
                prims(t, e.x, e.y, e.radius, &mut out);
            }
        }
        if let Some(b) = &self.boss {
            if let Some(t) = &b.telegraph {
                prims(t, b.x, b.y, b.radius, &mut out);
            }
            for p in b.parts.iter().filter(|p| p.alive) {
                if let Some(t) = &p.telegraph {
                    prims(t, p.x, p.y, p.radius, &mut out);
                }
            }
        }
        for b in self
            .beams
            .iter()
            .filter(|b| b.state == BeamState::Telegraph)
        {
            let progress = b.ticks as f32 / b.duration.max(1) as f32;
            let (a, bb, kind) = match b.kind {
                BeamKind::Pillar => (
                    (b.x0 - b.width / 2.0, 0.0),
                    (b.x0 + b.width / 2.0, super::PLAYFIELD_HEIGHT),
                    PrimKind::Bracket,
                ),
                BeamKind::Line => {
                    let (dx, dy) = dir(b.angle);
                    let end = (b.x0 + dx * b.length, b.y0 + dy * b.length);
                    ((b.x0, b.y0), end, PrimKind::Line)
                }
            };
            out.push(TelegraphPrim {
                kind,
                a,
                b: bb,
                progress,
            });
        }
        self.telegraph_prims = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fan_telegraph_becomes_one_line_per_bullet_from_the_emitter() {
        let t = Telegraph::new(
            42,
            TelegraphShape::Fan {
                angle: std::f32::consts::PI,
                step: 0.2,
                count: 5,
            },
        );
        let mut out = Vec::new();
        prims(&t, 300.0, 100.0, 15.0, &mut out);
        assert_eq!(out.len(), 5);
        assert!(out
            .iter()
            .all(|p| p.kind == PrimKind::Line && p.a == (300.0, 100.0)));
        assert!(
            (out[2].b.0 - 300.0).abs() < 1e-3 && out[2].b.1 > 100.0,
            "centre line points down"
        );
    }
}
