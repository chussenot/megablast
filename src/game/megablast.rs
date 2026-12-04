//! The Megablast meter and shockwave (§4) and the kill chain (§5).

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shockwave {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub prev_radius: f32,
    /// Ticks since it started.
    pub ticks: u16,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Megablast {
    /// Partial charge toward the next stock, in charge units.
    pub meter: f32,
    /// Charge per stock (`Sector.stock_cost`).
    pub stock_cost: u32,
    pub stocks: u8,
    pub capacity: u8,
    /// Stocks at capacity: the HUD pulses "FULL".
    pub full: bool,
    pub shockwave: Option<Shockwave>,
}

impl Default for Megablast {
    fn default() -> Self {
        Self {
            meter: 0.0,
            stock_cost: 800,
            stocks: 1,
            capacity: 1,
            full: true,
            shockwave: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chain {
    pub count: u32,
    pub multiplier: u8,
    /// Ticks left before the chain breaks.
    pub timer: u16,
    /// Full window in ticks (480).
    pub window: u16,
    /// Best chain this sector.
    pub best: u32,
    pub frozen: bool,
}

pub const CHAIN_WINDOW: u16 = 480;

impl Default for Chain {
    fn default() -> Self {
        Self {
            count: 0,
            multiplier: 1,
            timer: 0,
            window: CHAIN_WINDOW,
            best: 0,
            frozen: false,
        }
    }
}

/// Chain → score multiplier (§5): 0–9 ×1, 10–24 ×2, 25–49 ×3, 50–99 ×4,
/// 100+ ×5.
pub fn multiplier_for(count: u32) -> u8 {
    match count {
        0..=9 => 1,
        10..=24 => 2,
        25..=49 => 3,
        50..=99 => 4,
        _ => 5,
    }
}

/// The first `ChainMilestone` above `count`: 10, 25, 50, 100, then +100.
pub fn next_milestone(count: u32) -> u32 {
    match count {
        0..=9 => 10,
        10..=24 => 25,
        25..=49 => 50,
        _ => (count / 100 + 1) * 100,
    }
}

/// Charge per stock in sector `n` (§4).
pub fn stock_cost(sector: u8) -> u32 {
    match sector {
        0 | 1 => 800,
        2 => 1200,
        _ => 1600,
    }
}
