//! Simbot's recorder: plays complete games headless with the
//! [`Autopilot`] and derives balance metrics from `GameEvent`s plus
//! polling `Game` state before/after every tick. Nothing here changes the
//! simulation -- `src/game` is read-only to the tools.
//!
//! Some facts the events don't carry are reconstructed by diffing lists
//! across a tick, relying on `Game::tick`'s documented order (enemies
//! fire, then bullets/pickups advance by `v * dt`, then collisions remove
//! entries in place, new entries are only ever appended):
//!
//! * **Which enemy fired a bullet**: a new bullet sits exactly one tick of
//!   travel from its shooter, so it is tagged with the nearest enemy (or
//!   enemy that died this tick) at `pos - v * dt`.
//! * **What hit the player**: on a `PlayerHit`, a bullet that vanished
//!   this tick within hit range of the ship is the cause (drones soak the
//!   first ones); otherwise the enemy touching the ship is.
//! * **Pickups missed**: a pickup that vanished at the bottom edge.

use std::collections::BTreeMap;

use crate::events::GameEvent;
use crate::game::enemies::{self, Bullet, Pickup};
use crate::game::{player, shop, Game, GameState, PLAYFIELD_HEIGHT, PLAYFIELD_WIDTH};
use crate::levels::EnemyKind;
use crate::playtest::{Autopilot, Skill};
use crate::{FIXED_DT, TICKS_PER_SECOND};

/// Every enemy kind, in the order per-kind arrays use.
pub const KINDS: [EnemyKind; 5] = [
    EnemyKind::Popcorn,
    EnemyKind::Diver,
    EnemyKind::Turret,
    EnemyKind::Weaver,
    EnemyKind::Boss,
];

/// Pressure-timeline bucket length, in seconds of Playing time.
pub const PRESSURE_BUCKET_SECONDS: u64 = 5;

pub fn kind_index(kind: EnemyKind) -> usize {
    match kind {
        EnemyKind::Popcorn => 0,
        EnemyKind::Diver => 1,
        EnemyKind::Turret => 2,
        EnemyKind::Weaver => 3,
        EnemyKind::Boss => 4,
    }
}

pub fn kind_name(kind: EnemyKind) -> &'static str {
    match kind {
        EnemyKind::Popcorn => "popcorn",
        EnemyKind::Diver => "diver",
        EnemyKind::Turret => "turret",
        EnemyKind::Weaver => "weaver",
        EnemyKind::Boss => "boss",
    }
}

pub fn item_name(item: shop::Item) -> &'static str {
    match item {
        shop::Item::Cannon => "cannon",
        shop::Item::SideShots => "side_shots",
        shop::Item::RearShot => "rear_shot",
        shop::Item::Drone => "drone",
        shop::Item::Repair => "repair",
        shop::Item::ExtraLife => "extra_life",
    }
}

/// Why the player took damage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitCause {
    /// An enemy bullet; the shooter's kind when it could be traced.
    Bullet(Option<EnemyKind>),
    /// Body contact with an enemy.
    Contact(EnemyKind),
    /// Neither could be reconstructed (should be ~never).
    Unknown,
}

impl HitCause {
    /// Stable label used as a map key and in reports, e.g. `bullet:turret`.
    pub fn label(&self) -> String {
        match self {
            HitCause::Bullet(Some(k)) => format!("bullet:{}", kind_name(*k)),
            HitCause::Bullet(None) => "bullet:unknown".to_string(),
            HitCause::Contact(k) => format!("contact:{}", kind_name(*k)),
            HitCause::Unknown => "unknown".to_string(),
        }
    }
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    Victory,
    GameOver,
    /// Hit the `max_minutes` cap of simulated time.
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

/// Everything recorded about one level of one run. Times are in ticks of
/// Playing state (shop, pause and menu excluded).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LevelStats {
    pub level: usize,
    pub playing_ticks: u64,
    /// The level's boss died (`LevelCleared`).
    pub cleared: bool,
    pub score_gained: u32,
    /// Damage events (`PlayerHit`) by `HitCause::label`.
    pub hits: BTreeMap<String, u32>,
    /// Lives lost (`PlayerDied`) by the cause of the killing hit.
    pub deaths: BTreeMap<String, u32>,
    /// Per [`KINDS`] index.
    pub spawned: [u32; 5],
    pub killed: [u32; 5],
    /// Enemies of this level that left the playfield alive (they are never
    /// despawned by the game, so they also never die).
    pub escaped: [u32; 5],
    /// Level playing tick at which the boss appeared / died.
    pub boss_spawn_tick: Option<u64>,
    pub boss_kill_tick: Option<u64>,
    /// Sum and peak of enemy bullets inside the visible playfield, polled
    /// after every Playing tick.
    pub bullets_sum: u64,
    pub bullets_peak: u32,
    /// Per `PRESSURE_BUCKET_SECONDS` bucket: (bullet-count sum, ticks).
    pub pressure: Vec<(u64, u32)>,
    pub credits_collected: u32,
    /// Credit value of pickups that fell off the bottom uncollected.
    pub credits_missed: u32,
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
    /// Cash back from selling (the bot never sells; kept for human runs).
    pub credits_refunded: u32,
    /// `(level the shop followed, item)` in purchase order.
    pub purchases: Vec<(usize, shop::Item)>,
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

/// State captured right before a tick, for [`Recorder::after`] to diff.
#[derive(Debug, Clone)]
pub struct PreTick {
    state: GameState,
    level: usize,
    bullets: Vec<Bullet>,
    pickups: Vec<Pickup>,
    enemy_counts: [u32; 5],
    drones: u8,
    cash: u32,
    score: u32,
}

/// Accumulates metrics across a run: call [`Recorder::before`] right
/// before `Game::tick` and [`Recorder::after`] right after it, with the
/// events that tick produced.
#[derive(Debug, Clone, Default)]
pub struct Recorder {
    levels: Vec<LevelStats>,
    /// Shooter of each entry in `game.enemy_bullets`, kept index-aligned.
    bullet_tags: Vec<Option<EnemyKind>>,
    last_hit: Option<HitCause>,
    /// Off-screen-alive enemy counts when the previous level ended, so the
    /// next level's `escaped` only counts its own escapees.
    offscreen_baseline: [u32; 5],
    credits_collected: u32,
    credits_spent: u32,
    credits_refunded: u32,
    purchases: Vec<(usize, shop::Item)>,
}

impl Recorder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn before(&self, game: &Game) -> PreTick {
        PreTick {
            state: game.state,
            level: game.level,
            bullets: game.enemy_bullets.clone(),
            pickups: game.pickups.clone(),
            enemy_counts: count_kinds(game),
            drones: game.loadout.drones,
            cash: game.shop.cash,
            score: game.score,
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
        let playing = pre.state == GameState::Playing;
        let level = pre.level;
        let tick_in_level = {
            let l = self.level_mut(level);
            if playing {
                l.playing_ticks += 1;
            }
            l.score_gained += game.score.saturating_sub(pre.score);
            l.playing_ticks.saturating_sub(1)
        };

        // Enemies that died this tick, for bullet attribution + counts.
        let mut died = [0u32; 5];
        let mut died_at: Vec<(EnemyKind, f32, f32)> = Vec::new();
        for e in events {
            if let GameEvent::EnemyDied { x, y, kind, .. } = *e {
                died[kind_index(kind)] += 1;
                died_at.push((kind, x, y));
            }
        }

        let removed = self.diff_bullets(&pre.bullets, game, &died_at);
        let missed = diff_pickups(&pre.pickups, &game.pickups);

        for e in events {
            match *e {
                GameEvent::PlayerHit { x, y } => {
                    let cause = attribute_hit(x, y, &removed, pre.drones, game);
                    self.last_hit = Some(cause);
                    *self.level_mut(level).hits.entry(cause.label()).or_insert(0) += 1;
                }
                GameEvent::PlayerDied { .. } => {
                    let cause = self.last_hit.unwrap_or(HitCause::Unknown);
                    *self
                        .level_mut(level)
                        .deaths
                        .entry(cause.label())
                        .or_insert(0) += 1;
                }
                GameEvent::EnemyDied { kind, .. } => {
                    let l = self.level_mut(level);
                    l.killed[kind_index(kind)] += 1;
                    if kind == EnemyKind::Boss && l.boss_kill_tick.is_none() {
                        l.boss_kill_tick = Some(tick_in_level);
                    }
                }
                GameEvent::CreditCollected { value } => {
                    self.credits_collected += value;
                    self.level_mut(level).credits_collected += value;
                }
                GameEvent::ShopItemBought { item } => self.purchases.push((level, item)),
                GameEvent::LevelCleared => {
                    self.level_mut(level).cleared = true;
                    self.close_level(level, game);
                }
                _ => {}
            }
        }

        let post = count_kinds(game);
        {
            let l = self.level_mut(level);
            for i in 0..KINDS.len() {
                let spawned = (post[i] + died[i]).saturating_sub(pre.enemy_counts[i]);
                l.spawned[i] += spawned;
            }
            if post[4] + died[4] > pre.enemy_counts[4] && l.boss_spawn_tick.is_none() {
                l.boss_spawn_tick = Some(tick_in_level);
            }
            l.credits_missed += missed;
        }

        if playing {
            let on_screen = game
                .enemy_bullets
                .iter()
                .filter(|b| (0.0..=PLAYFIELD_WIDTH).contains(&b.x))
                .filter(|b| (0.0..=PLAYFIELD_HEIGHT).contains(&b.y))
                .count() as u32;
            let l = self.level_mut(level);
            l.bullets_sum += on_screen as u64;
            l.bullets_peak = l.bullets_peak.max(on_screen);
            let bucket =
                (tick_in_level / (PRESSURE_BUCKET_SECONDS * TICKS_PER_SECOND as u64)) as usize;
            if l.pressure.len() <= bucket {
                l.pressure.resize(bucket + 1, (0, 0));
            }
            l.pressure[bucket].0 += on_screen as u64;
            l.pressure[bucket].1 += 1;
        }

        if pre.state == GameState::Shop {
            if game.shop.cash < pre.cash {
                self.credits_spent += pre.cash - game.shop.cash;
            } else {
                self.credits_refunded += game.shop.cash - pre.cash;
            }
        }
    }

    /// Re-aligns `bullet_tags` with `game.enemy_bullets` and returns the
    /// bullets that vanished this tick as `(x, y, shooter)` at the
    /// position they reached, in their old list order.
    fn diff_bullets(
        &mut self,
        old: &[Bullet],
        game: &Game,
        died_at: &[(EnemyKind, f32, f32)],
    ) -> Vec<(f32, f32, Option<EnemyKind>)> {
        let dt = FIXED_DT;
        let tags = std::mem::take(&mut self.bullet_tags);
        let tag_of = |i: usize| tags.get(i).copied().flatten();
        let mut new_tags = Vec::with_capacity(game.enemy_bullets.len());
        let mut removed = Vec::new();
        let mut oi = 0;
        let mut old_done = false;
        for nb in &game.enemy_bullets {
            let mut matched = None;
            if !old_done {
                // Survivors keep their relative order and moved by exactly
                // v * dt (same f32 ops as `enemies::advance_bullets`).
                for (j, ob) in old.iter().enumerate().skip(oi) {
                    if ob.vx == nb.vx
                        && ob.vy == nb.vy
                        && ob.x + ob.vx * dt == nb.x
                        && ob.y + ob.vy * dt == nb.y
                    {
                        matched = Some(j);
                        break;
                    }
                }
            }
            match matched {
                Some(j) => {
                    removed.extend((oi..j).map(|k| advanced(&old[k], dt, tag_of(k))));
                    new_tags.push(tag_of(j));
                    oi = j + 1;
                }
                None => {
                    // First unmatched bullet: everything after it was
                    // appended this tick (new bullets only ever go last).
                    if !old_done {
                        removed.extend((oi..old.len()).map(|k| advanced(&old[k], dt, tag_of(k))));
                        oi = old.len();
                        old_done = true;
                    }
                    new_tags.push(shooter_of(nb, game, died_at));
                }
            }
        }
        if !old_done {
            removed.extend((oi..old.len()).map(|k| advanced(&old[k], dt, tag_of(k))));
        }
        self.bullet_tags = new_tags;
        removed
    }

    /// Records which of this level's enemies left the playfield alive.
    fn close_level(&mut self, level: usize, game: &Game) {
        let off = count_offscreen(game);
        let base = self.offscreen_baseline;
        let l = self.level_mut(level);
        for i in 0..KINDS.len() {
            l.escaped[i] = off[i].saturating_sub(base[i]);
        }
        self.offscreen_baseline = off;
    }

    /// Wraps up the run into a report.
    pub fn finish(
        mut self,
        game: &Game,
        seed: u64,
        skill: Skill,
        outcome: Outcome,
        ticks: u64,
    ) -> RunReport {
        let level = game.level;
        if !self.level_mut(level).cleared {
            self.close_level(level, game);
        }
        self.levels.sort_by_key(|l| l.level);
        RunReport {
            seed,
            skill,
            outcome,
            level_reached: game.level,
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

fn advanced(b: &Bullet, dt: f32, tag: Option<EnemyKind>) -> (f32, f32, Option<EnemyKind>) {
    (b.x + b.vx * dt, b.y + b.vy * dt, tag)
}

fn count_kinds(game: &Game) -> [u32; 5] {
    let mut c = [0; 5];
    for e in &game.enemies {
        c[kind_index(e.kind)] += 1;
    }
    c
}

fn count_offscreen(game: &Game) -> [u32; 5] {
    let mut c = [0; 5];
    let r = enemies::RADIUS;
    for e in &game.enemies {
        if e.y > PLAYFIELD_HEIGHT + r || e.x < -r || e.x > PLAYFIELD_WIDTH + r {
            c[kind_index(e.kind)] += 1;
        }
    }
    c
}

/// Nearest enemy (alive, or died this tick) to where `b` was fired from.
/// The boss's wall-with-a-gap pattern spawns its bullets across the whole
/// row the boss sits on, so a bullet with no shooter nearby that was born
/// on a boss's row is the boss's.
fn shooter_of(b: &Bullet, game: &Game, died_at: &[(EnemyKind, f32, f32)]) -> Option<EnemyKind> {
    let (sx, sy) = (b.x - b.vx * FIXED_DT, b.y - b.vy * FIXED_DT);
    let candidates = || {
        game.enemies
            .iter()
            .map(|e| (e.kind, e.x, e.y))
            .chain(died_at.iter().copied())
    };
    candidates()
        .map(|(k, x, y)| (k, (x - sx).hypot(y - sy)))
        .filter(|&(_, d)| d <= 24.0)
        .fold(None::<(EnemyKind, f32)>, |best, (k, d)| match best {
            Some((_, bd)) if bd <= d => best,
            _ => Some((k, d)),
        })
        .map(|(k, _)| k)
        .or_else(|| {
            candidates()
                .any(|(k, _, y)| k == EnemyKind::Boss && (y - sy).abs() <= 1.0)
                .then_some(EnemyKind::Boss)
        })
}

/// Total credit value of pickups that dropped off the bottom this tick.
fn diff_pickups(old: &[Pickup], new: &[Pickup]) -> u32 {
    let dt = FIXED_DT;
    let mut missed = 0;
    let mut ni = 0;
    for op in old {
        let y = op.y + enemies::PICKUP_FALL_SPEED * dt;
        let survived = new
            .get(ni)
            .is_some_and(|np| np.x == op.x && np.y == y && np.value == op.value);
        if survived {
            ni += 1;
        } else if y >= PLAYFIELD_HEIGHT + 32.0 {
            missed += op.value;
        }
    }
    missed
}

/// Cause of a `PlayerHit` at `(hx, hy)`, see the module docs.
fn attribute_hit(
    hx: f32,
    hy: f32,
    removed: &[(f32, f32, Option<EnemyKind>)],
    drones_before: u8,
    game: &Game,
) -> HitCause {
    let bullet_r = enemies::BULLET_RADIUS + player::PLAYER_RADIUS + 0.5;
    // `resolve_collisions` walks bullets from the back; drones soak the
    // first `drones_before` that connect, the next one does the damage.
    let culprit = removed
        .iter()
        .rev()
        .filter(|(x, y, _)| (x - hx).hypot(y - hy) <= bullet_r)
        .nth(drones_before as usize);
    if let Some(&(_, _, tag)) = culprit {
        return HitCause::Bullet(tag);
    }
    let contact_r = enemies::RADIUS + player::PLAYER_RADIUS + 0.5;
    game.enemies
        .iter()
        .map(|e| (e.kind, (e.x - hx).hypot(e.y - hy)))
        .filter(|&(_, d)| d <= contact_r)
        .fold(None::<(EnemyKind, f32)>, |best, (k, d)| match best {
            Some((_, bd)) if bd <= d => best,
            _ => Some((k, d)),
        })
        .map_or(HitCause::Unknown, |(k, _)| HitCause::Contact(k))
}

/// Plays one complete game: `Game::with_seed(seed)` driven by
/// `Autopilot::new(seed, skill)` until Victory, GameOver, or `max_ticks`.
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

/// A simbot batch: seeds `seed..seed + runs`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BatchConfig {
    pub seed: u64,
    pub runs: u32,
    pub skill: Skill,
    /// Cap on simulated (not wall-clock) minutes per run.
    pub max_minutes: f64,
    /// Worker threads; results never depend on it.
    pub jobs: usize,
}

impl BatchConfig {
    pub fn max_ticks(&self) -> u64 {
        (self.max_minutes * 60.0 * TICKS_PER_SECOND as f64).round() as u64
    }
}

/// Runs every seed of the batch (in parallel over `jobs` threads) and
/// returns the reports in seed order.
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
    use crate::game::enemies::Bullet;

    #[test]
    fn bullet_hit_is_traced_back_to_a_turret() {
        // A turret parked right above the ship; let its aimed shot land.
        let mut game = Game::with_seed(1);
        game.state = GameState::Playing;
        let (px, py) = (game.player.x, game.player.y);
        game.enemies
            .push(enemies::spawn(EnemyKind::Turret, px, py - 120.0, px, py));
        let mut rec = Recorder::new();
        let idle = crate::game::Input::default();
        let mut hit = None;
        for _ in 0..240 {
            let pre = rec.before(&game);
            game.tick(&idle, FIXED_DT);
            let events = std::mem::take(&mut game.events);
            rec.after(pre, &game, &events);
            let l = &rec.levels[0];
            if l.hits_taken() > 0 {
                hit = Some(l.hits.clone());
                break;
            }
        }
        let hits = hit.expect("the turret should have hit the idle ship");
        assert_eq!(hits.get("bullet:turret"), Some(&1), "{hits:?}");
    }

    #[test]
    fn contact_hit_is_attributed_to_the_enemy_kind() {
        let mut game = Game::with_seed(1);
        game.state = GameState::Playing;
        let (px, py) = (game.player.x, game.player.y);
        game.enemies
            .push(enemies::spawn(EnemyKind::Diver, px, py - 60.0, px, py));
        let mut rec = Recorder::new();
        let idle = crate::game::Input::default();
        for _ in 0..60 {
            let pre = rec.before(&game);
            game.tick(&idle, FIXED_DT);
            let events = std::mem::take(&mut game.events);
            rec.after(pre, &game, &events);
        }
        assert_eq!(rec.levels[0].hits.get("contact:diver"), Some(&1));
    }

    #[test]
    fn drones_soak_the_first_bullet_before_attribution() {
        let removed = vec![
            (100.0, 100.0, Some(EnemyKind::Weaver)),
            (101.0, 100.0, Some(EnemyKind::Turret)),
        ];
        let game = Game::with_seed(1);
        // Walked from the back: the turret's bullet is absorbed by the one
        // drone, the weaver's does the damage.
        assert_eq!(
            attribute_hit(100.0, 100.0, &removed, 1, &game),
            HitCause::Bullet(Some(EnemyKind::Weaver))
        );
        assert_eq!(
            attribute_hit(100.0, 100.0, &removed, 0, &game),
            HitCause::Bullet(Some(EnemyKind::Turret))
        );
    }

    #[test]
    fn bullet_tags_survive_removals_in_the_middle_of_the_list() {
        let mut rec = Recorder::new();
        let mk = |x: f32| Bullet {
            x,
            y: 100.0,
            vx: 0.0,
            vy: 100.0,
            damage: 10,
            variant: 0,
        };
        let old = vec![mk(10.0), mk(20.0), mk(30.0)];
        rec.bullet_tags = vec![
            Some(EnemyKind::Turret),
            Some(EnemyKind::Weaver),
            Some(EnemyKind::Boss),
        ];
        let mut game = Game::with_seed(1);
        let step = |b: Bullet| Bullet {
            y: b.y + b.vy * FIXED_DT,
            ..b
        };
        game.enemy_bullets = vec![step(old[0]), step(old[2])];
        let removed = rec.diff_bullets(&old, &game, &[]);
        assert_eq!(
            rec.bullet_tags,
            vec![Some(EnemyKind::Turret), Some(EnemyKind::Boss)]
        );
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].2, Some(EnemyKind::Weaver));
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
