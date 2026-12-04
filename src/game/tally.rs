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

use super::{Game, GameState};
use crate::events::GameEvent;

/// Tally lines appear 0.35 s apart (§11).
pub const LINE_TICKS: u32 = 42;
/// Average boss-time targets, the pars of the tally and rank (§10, §11).
pub const BOSS_PAR_S: [f32; 3] = [44.0, 60.0, 78.0];
/// Rank pars: best chain and credits earned per sector (§11, §13).
pub const CHAIN_PAR: [f32; 3] = [40.0, 60.0, 80.0];
pub const GREED_PAR: [f32; 3] = [1190.0, 2160.0, 2990.0];
/// Final tally (§11).
pub const LIFE_BONUS: u32 = 50_000;
pub const CREDIT_BONUS: u32 = 50;

/// What a sector's tally and rank are computed from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectorResult {
    /// 1-based.
    pub sector: u8,
    pub kill_ratio: f32,
    pub best_chain: u32,
    pub grazes: u32,
    pub cancels: u32,
    /// The boss fight in seconds; `None` after a timeout.
    pub boss_time_s: Option<f32>,
    pub deaths: u32,
    pub hull_hits: u32,
    pub credits_earned: u32,
}

impl SectorResult {
    fn par(&self, table: [f32; 3]) -> f32 {
        table[(self.sector as usize).clamp(1, 3) - 1]
    }

    /// Rank points, 0–100 (§11).
    pub fn rank_points(&self) -> f32 {
        let kills = 30.0 * self.kill_ratio.clamp(0.0, 1.0);
        let hull = (30.0 - 10.0 * self.hull_hits as f32).max(0.0);
        let chain = 15.0 * (self.best_chain as f32 / self.par(CHAIN_PAR)).min(1.0);
        let greed = 15.0 * (self.credits_earned as f32 / self.par(GREED_PAR)).min(1.0);
        let boss = self
            .boss_time_s
            .map_or(0.0, |t| 10.0 * (self.par(BOSS_PAR_S) / t.max(1.0)).min(1.0));
        kills + hull + chain + greed + boss
    }

    /// The sector tally lines `(line, value, bonus)` (§11).
    pub fn lines(&self) -> Vec<(TallyLine, u32, u32)> {
        let n = self.sector as u32;
        let boss_bonus = self
            .boss_time_s
            .map_or(0.0, |t| (self.par(BOSS_PAR_S) - t).max(0.0) * 2000.0);
        vec![
            (
                TallyLine::Enemies,
                (self.kill_ratio * 100.0).round() as u32,
                (self.kill_ratio * 20_000.0 * n as f32).round() as u32,
            ),
            (TallyLine::MaxChain, self.best_chain, self.best_chain * 200),
            (TallyLine::Grazes, self.grazes, self.grazes * 50),
            (TallyLine::Cancels, self.cancels, self.cancels * 20),
            (
                TallyLine::BossTime,
                self.boss_time_s.map_or(0, |t| t.round() as u32),
                boss_bonus.round() as u32,
            ),
            (
                TallyLine::NoMiss,
                (self.deaths == 0) as u32,
                if self.deaths == 0 { 30_000 * n } else { 0 },
            ),
            (
                TallyLine::Untouched,
                (self.hull_hits == 0) as u32,
                if self.hull_hits == 0 { 50_000 * n } else { 0 },
            ),
        ]
    }
}

/// The letter for `points` (§11).
pub fn rank_letter(points: f32) -> Rank {
    match points {
        p if p >= 90.0 => Rank::S,
        p if p >= 75.0 => Rank::A,
        p if p >= 60.0 => Rank::B,
        p if p >= 40.0 => Rank::C,
        _ => Rank::D,
    }
}

impl Game {
    /// This sector's tally inputs.
    fn sector_result(&self) -> SectorResult {
        let st = &self.stats;
        SectorResult {
            sector: self.sector,
            kill_ratio: st.kills as f32 / st.spawned.max(1) as f32,
            best_chain: self.chain.best,
            grazes: st.grazes,
            cancels: st.cancels,
            boss_time_s: st.boss_time_s,
            deaths: st.deaths,
            hull_hits: st.hull_hits,
            credits_earned: st.credits_earned,
        }
    }

    /// Builds the sector tally at SectorClear; lines reveal over time.
    pub(crate) fn start_tally(&mut self) {
        let r = self.sector_result();
        let points = r.rank_points();
        let i = (self.sector as usize).clamp(1, 3) - 1;
        self.sector_points[i] = points;
        let lines = r.lines();
        self.tally = Some(Tally {
            total: lines.iter().map(|l| l.2).sum(),
            lines,
            revealed: 0,
            rank: rank_letter(points),
        });
    }

    /// Reveals the next tally line (its bonus is scored); `TallyDone`
    /// after the last.
    pub(crate) fn reveal_tally_line(&mut self) -> bool {
        let Some(t) = &mut self.tally else {
            return false;
        };
        let Some(&(line, value, bonus)) = t.lines.get(t.revealed as usize) else {
            return false;
        };
        t.revealed += 1;
        let done = t.revealed as usize == t.lines.len();
        let (rank, total) = (t.rank, t.total);
        self.add_score(bonus);
        self.events
            .push(GameEvent::TallyLine { line, value, bonus });
        if done {
            self.events.push(GameEvent::TallyDone { rank, total });
        }
        true
    }

    /// Ticks until every line is revealed (0 without a tally).
    pub(crate) fn tally_ticks(&self) -> u32 {
        self.tally
            .as_ref()
            .map_or(0, |t| t.lines.len() as u32 * LINE_TICKS)
    }

    /// The run rank: the mean over the three sectors, a sector not
    /// reached counting 0 (§11).
    pub fn run_rank(&self) -> Rank {
        rank_letter(self.sector_points.iter().sum::<f32>() / 3.0)
    }

    /// The final tally at Victory: lives × 50,000 and leftover credits
    /// × 50 (§11), scored at once.
    pub(crate) fn final_tally(&mut self) {
        let lives = self.lives as u32;
        let lines = vec![
            (TallyLine::Lives, lives, lives * LIFE_BONUS),
            (
                TallyLine::Credits,
                self.credits,
                self.credits * CREDIT_BONUS,
            ),
        ];
        self.tally = Some(Tally {
            total: lines.iter().map(|l| l.2).sum(),
            lines,
            revealed: 0,
            rank: self.run_rank(),
        });
        while self.reveal_tally_line() {}
    }

    /// Extra ships at each `EXTENDS` threshold; at `MAX_LIVES`, 50,000
    /// instead (§11).
    pub(crate) fn check_extends(&mut self) {
        while let Some(&at) = EXTENDS.get(self.extends as usize) {
            if self.score < at {
                return;
            }
            self.extends += 1;
            if self.lives >= super::shop::MAX_LIVES {
                self.add_score(LIFE_BONUS);
            } else {
                self.lives += 1;
            }
            self.events.push(GameEvent::Extend { lives: self.lives });
        }
    }

    /// SectorClear: reveal lines, then the shop (or Victory) after 3.0 s;
    /// Confirm after 1.0 s reveals the rest and leaves at once.
    pub(crate) fn tick_tally(&mut self, skip: bool) -> bool {
        if self.state != GameState::SectorClear {
            return false;
        }
        if skip {
            while self.reveal_tally_line() {}
            return true;
        }
        if self.state_ticks.is_multiple_of(LINE_TICKS) {
            self.reveal_tally_line();
        }
        self.state_ticks >= self.tally_ticks() + super::flow::CLEAR_TICKS
    }
}

/// Extend thresholds (§11).
pub const EXTENDS: [u32; 5] = [100_000, 250_000, 400_000, 600_000, 800_000];

#[cfg(test)]
mod tests {
    use super::*;

    fn result(sector: u8) -> SectorResult {
        SectorResult {
            sector,
            kill_ratio: 0.85,
            best_chain: 40,
            grazes: 110,
            cancels: 200,
            boss_time_s: Some(44.0),
            deaths: 0,
            hull_hits: 3,
            credits_earned: 1190,
        }
    }

    #[test]
    fn rank_arithmetic_matches_the_spec() {
        // Average S1: 25.5 kills + 0 hull + 15 chain + 15 greed + 10 boss.
        let r = result(1);
        assert!((r.rank_points() - 65.5).abs() < 1e-3);
        assert_eq!(rank_letter(r.rank_points()), Rank::B);
        let expert = SectorResult {
            kill_ratio: 0.97,
            hull_hits: 0,
            best_chain: 110,
            credits_earned: 1880,
            boss_time_s: Some(36.0),
            ..r
        };
        assert_eq!(rank_letter(expert.rank_points()), Rank::S);
        let timeout = SectorResult {
            boss_time_s: None,
            ..r
        };
        assert!((r.rank_points() - timeout.rank_points() - 10.0).abs() < 1e-3);
        for (p, l) in [
            (90.0, Rank::S),
            (75.0, Rank::A),
            (60.0, Rank::B),
            (40.0, Rank::C),
            (39.9, Rank::D),
        ] {
            assert_eq!(rank_letter(p), l);
        }
    }

    #[test]
    fn tally_lines_pay_their_bonuses() {
        let r = SectorResult {
            boss_time_s: Some(40.0),
            hull_hits: 0,
            ..result(2)
        };
        let bonus: Vec<u32> = r.lines().iter().map(|l| l.2).collect();
        assert_eq!(
            bonus,
            [34_000, 8_000, 5_500, 4_000, 40_000, 60_000, 100_000]
        );
    }

    #[test]
    fn the_last_clear_reveals_its_tally_then_scores_the_final_one_at_victory() {
        let mut g = Game::with_seed(1);
        g.new_run(1);
        g.sector = 3;
        g.high_score = 10;
        (g.credits, g.lives, g.extends) = (100, 2, 2);
        g.stats.spawned = 10;
        g.stats.kills = 5;
        g.clear_sector();
        while g.state == GameState::SectorClear {
            g.tick(&super::super::Input::default(), crate::FIXED_DT);
        }
        let lines = g
            .events
            .iter()
            .filter(|e| matches!(e, GameEvent::TallyLine { .. }))
            .count();
        assert_eq!(lines, 7 + 2, "sector lines, then lives and credits");
        assert_eq!(g.state, GameState::Victory);
        let t = g.tally.as_ref().unwrap();
        assert_eq!(t.lines[0], (TallyLine::Lives, 2, 100_000));
        assert_eq!(t.lines[1], (TallyLine::Credits, 100, 5_000));
        assert!(g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::RunEnded { new_high: true, .. })));
        // 30k + 50k ×3 (no-miss, untouched) + 30k kills + the final 105k.
        assert_eq!(g.score, 30_000 + 90_000 + 150_000 + 105_000);
    }

    #[test]
    fn extends_at_each_threshold_then_score_at_max_lives() {
        use crate::game::shop::MAX_LIVES;
        let mut g = Game::with_seed(1);
        g.lives = MAX_LIVES - 2;
        g.add_score(99_999);
        g.check_extends();
        assert_eq!(g.lives, MAX_LIVES - 2);
        g.add_score(1);
        g.check_extends();
        assert_eq!(g.lives, MAX_LIVES - 1);
        g.add_score(150_000);
        g.check_extends();
        assert_eq!(g.lives, MAX_LIVES);
        assert_eq!(g.score, 250_000);
        g.add_score(150_000);
        g.check_extends();
        assert_eq!(g.lives, MAX_LIVES, "capped");
        assert_eq!(g.score, 450_000, "+50,000 instead");
        let n = g
            .events
            .iter()
            .filter(|e| matches!(e, GameEvent::Extend { .. }))
            .count();
        assert_eq!(n, 3);
    }
}
