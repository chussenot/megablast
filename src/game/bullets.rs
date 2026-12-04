//! Enemy bullets and beams (§8).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BulletKind {
    Pellet,
    Needle,
    Orb,
    Heavy,
}

impl BulletKind {
    /// Hit radius (§8).
    pub fn radius(self) -> f32 {
        match self {
            BulletKind::Pellet => 3.0,
            BulletKind::Needle => 2.0,
            BulletKind::Orb => 5.0,
            BulletKind::Heavy => 9.0,
        }
    }
}

/// A Heavy bursts after this many ticks (1.0 s, §10.3) ...
pub const HEAVY_FUSE_TICKS: u16 = 120;
/// ... or when within this distance of the player core.
pub const HEAVY_BURST_DISTANCE: f32 = 160.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bullet {
    pub kind: BulletKind,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub radius: f32,
    /// Already counted as a graze.
    pub grazed: bool,
    /// Ticks alive.
    pub age: u16,
}

impl Bullet {
    pub fn new(kind: BulletKind, x: f32, y: f32, vx: f32, vy: f32) -> Self {
        Self {
            kind,
            x,
            y,
            vx,
            vy,
            radius: kind.radius(),
            grazed: false,
            age: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BeamKind {
    /// A capsule from (x0, y0) along `angle`.
    Line,
    /// A full-height vertical band of `width` centred on x0.
    Pillar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BeamState {
    Telegraph,
    Active,
    Fading,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beam {
    pub id: u32,
    pub kind: BeamKind,
    pub x0: f32,
    pub y0: f32,
    /// Radians, 0 = up, positive = clockwise.
    pub angle: f32,
    pub length: f32,
    pub width: f32,
    pub state: BeamState,
    /// Ticks elapsed in `state`, of `duration`.
    pub ticks: u16,
    pub duration: u16,
    /// Previous tick's geometry (§14.2 #5).
    pub prev_x0: f32,
    pub prev_y0: f32,
    pub prev_angle: f32,
}
