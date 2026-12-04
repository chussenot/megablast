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
