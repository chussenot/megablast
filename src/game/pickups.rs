//! Pickups: credit chips, Megablast shards and the Power Core (§2.3, §6.2).

use super::bullets::BulletKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PickupKind {
    Chip1,
    Chip5,
    Shard,
    PowerCore,
}

impl PickupKind {
    pub fn radius(self) -> f32 {
        match self {
            PickupKind::Chip1 => 5.0,
            PickupKind::Chip5 => 7.0,
            PickupKind::Shard => 4.0,
            PickupKind::PowerCore => 10.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pickup {
    pub id: u32,
    pub kind: PickupKind,
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub vx: f32,
    pub vy: f32,
    /// Credits (chips, shards) or the cannon tier (Power Core).
    pub value: u32,
    pub homing: bool,
    /// Lifetime left (Power Core); `u16::MAX` = unlimited.
    pub ticks_left: u16,
    /// Ticks alive.
    pub age: u16,
    /// The bullet a shard was cancelled from (§14.2 #4).
    pub from: Option<BulletKind>,
}

impl Pickup {
    pub fn new(id: u32, kind: PickupKind, x: f32, y: f32, vx: f32, vy: f32, value: u32) -> Self {
        Self {
            id,
            kind,
            x,
            y,
            prev_x: x,
            prev_y: y,
            vx,
            vy,
            value,
            homing: false,
            ticks_left: u16::MAX,
            age: 0,
            from: None,
        }
    }
}
