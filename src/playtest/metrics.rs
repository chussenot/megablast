//! Simbot's recorder: plays complete games headless with the
//! [`Autopilot`] and derives balance metrics from `GameEvent`s plus
//! polling `Game` state before/after every tick. Nothing here changes the
//! simulation -- `src/game` is read-only to the tools.
//!
//! The events carry almost everything (spawns, kills, escapes, purchases,
//! credits). Two facts are reconstructed:
//!
//! * **What hit the player**: on a `PlayerHit`, the nearest enemy bullet
//!   in range of the player before the tick is the cause; otherwise the
//!   enemy or boss touching the ship is.
//! * **Pickups missed**: a pickup that vanished below the bottom edge.

use std::collections::BTreeMap;

use crate::events::GameEvent;
use crate::game::{
    player, Bullet, BulletKind, Game, GameState, Item, PLAYFIELD_HEIGHT, PLAYFIELD_WIDTH,
};
use crate::levels::EnemyKind;
use crate::playtest::{Autopilot, Skill};
use crate::{FIXED_DT, TICKS_PER_SECOND};

/// Every enemy kind, in the order per-kind arrays use.
pub const KINDS: [EnemyKind; 7] = EnemyKind::ALL;

/// Pressure-timeline bucket length, in seconds of Playing time.
pub const PRESSURE_BUCKET_SECONDS: u64 = 5;

pub fn kind_index(kind: EnemyKind) -> usize {
    KINDS
        .iter()
        .position(|&k| k == kind)
        .expect("every kind is listed")
}

pub fn kind_name(kind: EnemyKind) -> &'static str {
    match kind {
        EnemyKind::Mote => "mote",
        EnemyKind::Skiff => "skiff",
        EnemyKind::Lancer => "lancer",
        EnemyKind::Riser => "riser",
        EnemyKind::Loom => "loom",
        EnemyKind::Bastion => "bastion",
        EnemyKind::Bulwark => "bulwark",
    }
}

pub fn item_name(item: Item) -> &'static str {
    match item {
        Item::MainCannon => "cannon",
        Item::WingGuns => "wing_guns",
        Item::TailGun => "tail_gun",
        Item::Drone => "drone",
        Item::Magnet => "magnet",
        Item::Capacitor => "capacitor",
        Item::Repair => "repair",
        Item::ExtraShip => "extra_ship",
    }
}

fn bullet_name(kind: BulletKind) -> &'static str {
    match kind {
        BulletKind::Pellet => "pellet",
        BulletKind::Needle => "needle",
        BulletKind::Orb => "orb",
        BulletKind::Heavy => "heavy",
    }
}

/// What took a hull segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitCause {
    Bullet(BulletKind),
    /// `None` = the boss.
    Contact(Option<EnemyKind>),
    Beam,
    Unknown,
}

impl HitCause {
    pub fn label(&self) -> String {
        match self {
            HitCause::Bullet(k) => format!("bullet:{}", bullet_name(*k)),
            HitCause::Contact(Some(k)) => format!("contact:{}", kind_name(*k)),
            HitCause::Contact(None) => "contact:boss".to_string(),
            HitCause::Beam => "beam".to_string(),
            HitCause::Unknown => "unknown".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    Victory,
    GameOver,
    Timeout,
}

impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Victory => "victory",
            Outcome::GameOver => "game_over",
            Outcome::Timeout => "timeout",
        }
    }
}

/// Metrics for one sector of one run ("level" in the report's wording).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LevelStats {
    pub level: usize,
    /// Ticks in a Playing state.
    pub playing_ticks: u64,
    /// The sector's boss died.
    pub cleared: bool,
    pub score_gained: u32,
    /// Hull hits by cause label.
    pub hits: BTreeMap<String, u32>,
    /// Lives lost by cause label.
    pub deaths: BTreeMap<String, u32>,
    pub spawned: [u32; 7],
    pub killed: [u32; 7],
    pub escaped: [u32; 7],
    /// Playing tick (within the sector) of the boss WARNING / its death.
    pub boss_spawn_tick: Option<u64>,
    pub boss_kill_tick: Option<u64>,
    /// Sum / peak of on-screen enemy bullets over Playing ticks.
    pub bullets_sum: u64,
    pub bullets_peak: u32,
    /// `(sum, ticks)` per `PRESSURE_BUCKET_SECONDS` bucket.
    pub pressure: Vec<(u64, u32)>,
    pub credits_collected: u32,
    pub credits_missed: u32,
    pub megablasts: u32,
    pub grazes: u32,
    pub best_chain: u32,
    /// The mid-boss died (`Some(true)`) or escaped (`Some(false)`).
    pub midboss_killed: Option<bool>,
    /// The boss retreated on its timeout.
    pub boss_timeout: bool,
}

impl LevelStats {
    fn new(level: usize) -> Self {
        Self {
            level,
            ..Self::default()
        }
    }

    pub fn playing_seconds(&self) -> f64 {
        self.playing_ticks as f64 / TICKS_PER_SECOND as f64
    }

    pub fn hits_taken(&self) -> u32 {
        self.hits.values().sum()
    }

    pub fn lives_lost(&self) -> u32 {
        self.deaths.values().sum()
    }

    pub fn mean_bullets(&self) -> f64 {
        if self.playing_ticks == 0 {
            0.0
        } else {
            self.bullets_sum as f64 / self.playing_ticks as f64
        }
    }

    pub fn boss_ttk_seconds(&self) -> Option<f64> {
        match (self.boss_spawn_tick, self.boss_kill_tick) {
            (Some(s), Some(k)) if k >= s => Some((k - s) as f64 / TICKS_PER_SECOND as f64),
            _ => None,
        }
    }

    /// Mean on-screen enemy bullets per pressure bucket.
    pub fn pressure_timeline(&self) -> Vec<f64> {
        self.pressure
            .iter()
            .map(|&(sum, n)| if n == 0 { 0.0 } else { sum as f64 / n as f64 })
            .collect()
    }
}

/// One complete simulated game.
#[derive(Debug, Clone, PartialEq)]
pub struct RunReport {
    pub seed: u64,
    pub skill: Skill,
    pub outcome: Outcome,
    pub level_reached: usize,
    pub score: u32,
    pub total_ticks: u64,
    pub levels: Vec<LevelStats>,
    pub credits_collected: u32,
    pub credits_spent: u32,
    pub credits_refunded: u32,
    /// `(sector, item)` in purchase order.
    pub purchases: Vec<(usize, Item)>,
}

impl RunReport {
    pub fn hits_taken(&self) -> u32 {
        self.levels.iter().map(LevelStats::hits_taken).sum()
    }

    pub fn lives_lost(&self) -> u32 {
        self.levels.iter().map(LevelStats::lives_lost).sum()
    }

    pub fn playing_seconds(&self) -> f64 {
        self.levels.iter().map(LevelStats::playing_seconds).sum()
    }

    pub fn level(&self, level: usize) -> Option<&LevelStats> {
        self.levels.iter().find(|l| l.level == level)
    }
}

/// State captured right before a tick, for [`Recorder::after`].
#[derive(Debug, Clone)]
pub struct PreTick {
    state: GameState,
    sector: usize,
    score: u32,
    bullets: Vec<Bullet>,
    /// `(id, y)` of every pickup.
    pickups: Vec<(u32, f32)>,
}

/// Accumulates metrics across a run: call [`Recorder::before`] right
/// before `Game::tick` and [`Recorder::after`] right after it, with the
/// events that tick produced.
#[derive(Debug, Clone, Default)]
pub struct Recorder {
    levels: Vec<LevelStats>,
    last_hit: Option<HitCause>,
    credits_collected: u32,
    credits_spent: u32,
    credits_refunded: u32,
    purchases: Vec<(usize, Item)>,
}

impl Recorder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn before(&self, game: &Game) -> PreTick {
        PreTick {
            state: game.state,
            sector: game.sector as usize,
            score: game.score,
            bullets: game.enemy_bullets.clone(),
            pickups: game.pickups.iter().map(|p| (p.id, p.y)).collect(),
        }
    }

    fn level_mut(&mut self, level: usize) -> &mut LevelStats {
        if let Some(i) = self.levels.iter().position(|l| l.level == level) {
            &mut self.levels[i]
        } else {
            self.levels.push(LevelStats::new(level));
            self.levels.last_mut().expect("just pushed")
        }
    }

    pub fn after(&mut self, pre: PreTick, game: &Game, events: &[GameEvent]) {
        let playing = pre.state.is_playing();
        let level = pre.sector;
        let tick = {
            let l = self.level_mut(level);
            if playing {
                l.playing_ticks += 1;
            }
            l.score_gained += game.score.saturating_sub(pre.score);
            l.playing_ticks
        };

        for e in events {
            match e {
                GameEvent::EnemySpawned { kind, .. } => {
                    self.level_mut(level).spawned[kind_index(*kind)] += 1
                }
                GameEvent::EnemyDied { kind, .. } => {
                    self.level_mut(level).killed[kind_index(*kind)] += 1
                }
                GameEvent::EnemyEscaped { kind, .. } => {
                    self.level_mut(level).escaped[kind_index(*kind)] += 1
                }
                GameEvent::PlayerHit { x, y, .. } => {
                    let cause = attribute_hit(*x, *y, &pre.bullets, game);
                    self.last_hit = Some(cause);
                    *self.level_mut(level).hits.entry(cause.label()).or_default() += 1;
                }
                GameEvent::PlayerDied { .. } => {
                    let label = self.last_hit.unwrap_or(HitCause::Unknown).label();
                    *self.level_mut(level).deaths.entry(label).or_default() += 1;
                }
                // The fight clock starts when the entrance ends (§10).
                GameEvent::BossEngaged { boss } if !boss.is_midboss() => {
                    let l = self.level_mut(level);
                    l.boss_spawn_tick.get_or_insert(tick);
                }
                GameEvent::BossDefeated { boss, .. } if !boss.is_midboss() => {
                    let l = self.level_mut(level);
                    l.boss_kill_tick.get_or_insert(tick);
                    l.cleared = true;
                }
                GameEvent::BossDefeated { .. } => self.level_mut(level).midboss_killed = Some(true),
                GameEvent::BossTimeout { boss } if boss.is_midboss() => {
                    self.level_mut(level).midboss_killed = Some(false)
                }
                GameEvent::BossTimeout { .. } => {
                    let l = self.level_mut(level);
                    l.boss_timeout = true;
                    l.cleared = true;
                }
                GameEvent::MegablastFired { .. } => self.level_mut(level).megablasts += 1,
                GameEvent::Graze { .. } => self.level_mut(level).grazes += 1,
                GameEvent::CreditCollected { value, .. } => {
                    self.credits_collected += value;
                    self.level_mut(level).credits_collected += value;
                }
                GameEvent::ShopItemBought { item, price, .. } => {
                    self.purchases.push((level, *item));
                    self.credits_spent += price;
                }
                GameEvent::ShopItemSold { refund, .. } => self.credits_refunded += refund,
                _ => {}
            }
        }

        let missed: u32 = pre
            .pickups
            .iter()
            .filter(|(id, y)| {
                *y > PLAYFIELD_HEIGHT - 40.0 && !game.pickups.iter().any(|p| p.id == *id)
            })
            .count() as u32;
        // A pickup that vanished near the bottom without a collection fell
        // off; collections near the bottom are rare enough to ignore.
        let collected_here = events
            .iter()
            .any(|e| matches!(e, GameEvent::CreditCollected { .. }));
        if !collected_here {
            self.level_mut(level).credits_missed += missed;
        }

        if playing {
            let on_screen = game
                .enemy_bullets
                .iter()
                .filter(|b| (0.0..=PLAYFIELD_WIDTH).contains(&b.x))
                .filter(|b| (0.0..=PLAYFIELD_HEIGHT).contains(&b.y))
                .count() as u32;
            let l = self.level_mut(level);
            // Sampled every tick: a best chain between milestones counts.
            l.best_chain = l.best_chain.max(game.chain.best);
            l.bullets_sum += on_screen as u64;
            l.bullets_peak = l.bullets_peak.max(on_screen);
            let bucket =
                ((tick - 1) / (PRESSURE_BUCKET_SECONDS * TICKS_PER_SECOND as u64)) as usize;
            if l.pressure.len() <= bucket {
                l.pressure.resize(bucket + 1, (0, 0));
            }
            l.pressure[bucket].0 += on_screen as u64;
            l.pressure[bucket].1 += 1;
        }
    }

    pub fn finish(
        mut self,
        game: &Game,
        seed: u64,
        skill: Skill,
        outcome: Outcome,
        ticks: u64,
    ) -> RunReport {
        self.level_mut(game.sector as usize);
        self.levels.sort_by_key(|l| l.level);
        RunReport {
            seed,
            skill,
            outcome,
            level_reached: game.sector as usize,
            score: game.score,
            total_ticks: ticks,
            levels: self.levels,
            credits_collected: self.credits_collected,
            credits_spent: self.credits_spent,
            credits_refunded: self.credits_refunded,
            purchases: self.purchases,
        }
    }
}

/// The bullet (before the tick) nearest the hit within range, else the
/// enemy or boss touching the ship.
fn attribute_hit(hx: f32, hy: f32, bullets: &[Bullet], game: &Game) -> HitCause {
    let reach = |r: f32| r + player::PLAYER_RADIUS + 8.0;
    let nearest = bullets
        .iter()
        .map(|b| (b.kind, (b.x - hx).hypot(b.y - hy) - reach(b.radius)))
        .filter(|&(_, d)| d <= 0.0)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((kind, _)) = nearest {
        return HitCause::Bullet(kind);
    }
    if game.beam_touches_player() {
        return HitCause::Beam;
    }
    let enemy = game
        .enemies
        .iter()
        .map(|e| (Some(e.kind), (e.x - hx).hypot(e.y - hy) - reach(e.radius)))
        .chain(
            game.boss
                .iter()
                .map(|b| (None, (b.x - hx).hypot(b.y - hy) - reach(b.radius))),
        )
        .filter(|&(_, d)| d <= 0.0)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    enemy.map_or(HitCause::Unknown, |(k, _)| HitCause::Contact(k))
}

/// Plays one game to Victory, Game Over or `max_ticks`.
pub fn run_one(seed: u64, skill: Skill, max_ticks: u64) -> RunReport {
    let mut game = Game::with_seed(seed);
    let mut bot = Autopilot::new(seed, skill);
    let mut rec = Recorder::new();
    let mut ticks = 0u64;
    let outcome = loop {
        match game.state {
            GameState::Victory => break Outcome::Victory,
            GameState::GameOver => break Outcome::GameOver,
            _ if ticks >= max_ticks => break Outcome::Timeout,
            _ => {}
        }
        let input = bot.input(&game);
        let pre = rec.before(&game);
        game.tick(&input, FIXED_DT);
        let events = std::mem::take(&mut game.events);
        rec.after(pre, &game, &events);
        ticks += 1;
    };
    rec.finish(&game, seed, skill, outcome, ticks)
}

/// A batch of runs over consecutive seeds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BatchConfig {
    pub seed: u64,
    pub runs: u32,
    pub skill: Skill,
    pub max_minutes: f64,
    pub jobs: usize,
}

impl BatchConfig {
    pub fn max_ticks(&self) -> u64 {
        (self.max_minutes * 60.0 * TICKS_PER_SECOND as f64).round() as u64
    }
}

/// Runs every seed of `cfg` over `cfg.jobs` threads; results are in seed
/// order and independent of the thread count.
pub fn run_batch(cfg: &BatchConfig) -> Vec<RunReport> {
    let seeds: Vec<u64> = (0..cfg.runs as u64)
        .map(|i| cfg.seed.wrapping_add(i))
        .collect();
    let jobs = cfg.jobs.clamp(1, seeds.len().max(1));
    let max_ticks = cfg.max_ticks();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut results: Vec<Option<RunReport>> = vec![None; seeds.len()];
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..jobs)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(&seed) = seeds.get(i) else {
                            break;
                        };
                        done.push((i, run_one(seed, cfg.skill, max_ticks)));
                    }
                    done
                })
            })
            .collect();
        for w in workers {
            for (i, report) in w.join().expect("simbot worker panicked") {
                results[i] = Some(report);
            }
        }
    });
    results
        .into_iter()
        .map(|r| r.expect("every seed ran"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bullet_hit_is_attributed_to_its_kind() {
        let mut game = Game::with_seed(1);
        let (px, py) = (game.player.x, game.player.y);
        let pre_bullets = vec![Bullet::new(BulletKind::Needle, px, py - 4.0, 0.0, 200.0)];
        assert_eq!(
            attribute_hit(px, py, &pre_bullets, &game),
            HitCause::Bullet(BulletKind::Needle)
        );
        assert_eq!(attribute_hit(px, py, &[], &game), HitCause::Unknown);
        game.enemies.push(crate::game::enemies::spawn(
            1,
            EnemyKind::Lancer,
            px,
            py - 10.0,
            px,
            py,
        ));
        assert_eq!(
            attribute_hit(px, py, &[], &game),
            HitCause::Contact(Some(EnemyKind::Lancer))
        );
    }

    #[test]
    fn best_chain_counts_between_milestones() {
        // A chain of 7 never reaches the first milestone (10); the old
        // recorder only sampled the best chain on milestones and said 0.
        let mut game = Game::with_seed(2);
        game.state = GameState::Playing(crate::game::PlayPhase::Waves);
        let mut rec = Recorder::new();
        let pre = rec.before(&game);
        game.chain.count = 7;
        game.chain.best = 7;
        rec.after(pre, &game, &[]);
        assert_eq!(rec.level_mut(game.sector as usize).best_chain, 7);
    }

    #[test]
    fn batch_results_do_not_depend_on_thread_count() {
        let mut cfg = BatchConfig {
            seed: 11,
            runs: 3,
            skill: Skill::Novice,
            max_minutes: 0.5,
            jobs: 1,
        };
        let serial = run_batch(&cfg);
        cfg.jobs = 3;
        let parallel = run_batch(&cfg);
        assert_eq!(serial, parallel);
        assert_eq!(
            serial.iter().map(|r| r.seed).collect::<Vec<_>>(),
            [11, 12, 13]
        );
    }
}
