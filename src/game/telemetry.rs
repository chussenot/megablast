//! Design-bug counters asserted by the §13 invariants. Never affect play.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Telemetry {
    /// Enemy bullets created.
    pub bullets_fired: u64,
    /// Bullets fired by an emitter not fully on screen (must be 0).
    pub offscreen_fire: u64,
    /// Bullets skipped at the 300 cap (must be 0).
    pub cap_skips: u64,
    /// Bullets skipped within 24 px of the player core (≤ 0.5%).
    pub telefrag_skips: u64,
    /// Regular first volleys delayed > 2 s by the 96 px rule (must be 0).
    pub first_volley_late: u64,
    /// Credits lost at a vacuum (must be 0).
    pub vacuum_lost_credits: u64,
    /// Enemies alive off screen for more than 12 s (must be 0).
    pub offscreen_lingerers: u64,
    /// Enemies spawned in the first second of a sector (must be 0).
    pub early_spawns: u64,
    /// Peak enemy bullets on screen this sector.
    pub peak_bullets: u32,
}
