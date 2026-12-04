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
