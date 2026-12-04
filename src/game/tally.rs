//! Sector and final tallies, and the rank (§11).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TallyLine {
    Enemies,
    MaxChain,
    Grazes,
    Cancels,
    BossTime,
    NoMiss,
    Untouched,
    /// Victory only: lives remaining × 50,000.
    Lives,
    /// Victory only: leftover credits × 50.
    Credits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rank {
    S,
    A,
    B,
    C,
    D,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tally {
    /// `(line, value, bonus)`.
    pub lines: Vec<(TallyLine, u32, u32)>,
    /// Lines revealed so far.
    pub revealed: u8,
    pub rank: Rank,
    pub total: u32,
}
