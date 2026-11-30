//! `Autopilot`: a deterministic bot that plays Megablast through the same
//! `Input` struct a keyboard produces, so every studio tool (simbot
//! metrics, offscreen snapshots, the `--autoplay` window) exercises the
//! real game instead of a parallel model of it.
//!
//! Pure logic: reads `Game` state, returns an `Input`. No GPU, no wall
//! clock, no global RNG -- the bot carries its own seeded SplitMix64, so
//! `Autopilot::new(seed, skill)` driving `Game::with_seed(seed)` replays
//! bit-for-bit.
//!
//! # How a Playing tick is decided
//!
//! 1. **Perceive** (`View::observe`): enemy bullets and pickups carry
//!    their own velocities; enemy velocities are estimated by matching
//!    each enemy to its nearest same-kind position from the previous tick.
//! 2. **Goals** (`Goals`): an aim column under the best target (with a
//!    lead for its sideways drift, plus skill-dependent aim noise) and,
//!    only when the current spot is safe, the nearest credit pickup.
//! 3. **Score** every one of the 9 moves (8 directions + stand still) with
//!    [`score_move`] over a short look-ahead, and take the best (ties go
//!    to the earlier entry of [`DIRECTIONS`], i.e. standing still).
//! 4. **React late**: the chosen `Input` goes into a small ring buffer and
//!    the one chosen `reaction_ticks` ago comes out -- the skill's input
//!    latency.
//!
//! Extending the bot for new mechanics (focus mode, bombs, ...): add the
//! new hazard to `View`, its penalty to [`score_move`], and any new button
//! to `Autopilot::playing_intent`. The shop policy lives in `shop_goal`.

use std::collections::VecDeque;
use std::fmt;
use std::str::FromStr;

use crate::game::{enemies, player, shop, weapons, Game, GameState, Input};
use crate::game::{PLAYFIELD_HEIGHT, PLAYFIELD_WIDTH};
use crate::levels::EnemyKind;
use crate::FIXED_DT;

/// Last level in the game. `game::mod`'s `TOTAL_LEVELS` is private (and
/// owned by the gameplay team), so the bot keeps its own copy; the
/// `last_level_matches_level_data` test fails the moment `levels.rs`
/// grows a level 3 without this being bumped. Only used to skip buying
/// in the final shop, where leaving means Victory and cash is worthless.
pub const LAST_LEVEL: usize = 2;

/// The 9 candidate moves as `(dx, dy)` unit steps, standing still first so
/// it wins exact ties (no jitter when nothing is going on).
pub const DIRECTIONS: [(i8, i8); 9] = [
    (0, 0),
    (-1, 0),
    (1, 0),
    (0, -1),
    (0, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];

/// How good the bot is. Every level runs the same algorithm; only the
/// numbers in [`SkillParams`] change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Skill {
    Novice,
    Average,
    Expert,
}

impl Skill {
    pub const ALL: [Skill; 3] = [Skill::Novice, Skill::Average, Skill::Expert];

    pub fn name(self) -> &'static str {
        match self {
            Skill::Novice => "novice",
            Skill::Average => "average",
            Skill::Expert => "expert",
        }
    }

    /// The tuning knobs for this skill level (see [`SkillParams`]).
    pub fn params(self) -> SkillParams {
        match self {
            // Reaction times are human-scale: ~280 ms / ~180 ms / ~90 ms.
            Skill::Novice => SkillParams {
                reaction_ticks: 34,
                lookahead_s: 0.25,
                samples: 5,
                safety_margin: 0.0,
                aim_noise_px: 40.0,
                distraction: 0.25,
            },
            Skill::Average => SkillParams {
                reaction_ticks: 22,
                lookahead_s: 0.35,
                samples: 7,
                safety_margin: 3.0,
                aim_noise_px: 18.0,
                distraction: 0.08,
            },
            Skill::Expert => SkillParams {
                reaction_ticks: 11,
                lookahead_s: 0.5,
                samples: 10,
                safety_margin: 6.0,
                aim_noise_px: 4.0,
                distraction: 0.0,
            },
        }
    }
}

impl fmt::Display for Skill {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Skill {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "novice" => Ok(Skill::Novice),
            "average" => Ok(Skill::Average),
            "expert" => Ok(Skill::Expert),
            other => Err(format!(
                "unknown skill '{other}' (expected novice, average or expert)"
            )),
        }
    }
}

/// Per-skill tuning. Defaults live in [`Skill::params`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkillParams {
    /// Input latency in ticks (120 Hz): the bot acts on what it decided
    /// this many ticks ago. Implemented as a ring buffer of `Input`s.
    pub reaction_ticks: usize,
    /// How far ahead (seconds) each candidate move is extrapolated.
    pub lookahead_s: f32,
    /// Sample points along the look-ahead. Collision checks are swept
    /// between samples, so this mostly sets path resolution near walls.
    pub samples: usize,
    /// Extra clearance (px) added to the real hit radii when predicting a
    /// collision. Bigger = dodges earlier and wider.
    pub safety_margin: f32,
    /// Aim error (px): the aim column is offset by a uniform random value
    /// in `[-aim_noise_px, aim_noise_px]`, re-rolled every `AIM_REROLL_TICKS`.
    pub aim_noise_px: f32,
    /// Chance per `AIM_REROLL_TICKS` window of ignoring threats it has not
    /// seen coming yet: during a distracted window, bullets further than
    /// `DISTRACTED_SIGHT_PX` away are invisible to the bot. Models a
    /// player watching their own ship instead of the screen.
    pub distraction: f32,
}

/// Fixed scoring weights shared by every skill. Units are "points"; only
/// their ratios matter.
pub mod weights {
    /// Predicted bullet hit inside the look-ahead (scaled by urgency).
    pub const BULLET_HIT: f32 = 1000.0;
    /// Predicted body contact with an enemy (contact costs 25 HP vs 10).
    pub const CONTACT_HIT: f32 = 2500.0;
    /// Max soft penalty for a near miss (within `NEAR_BAND` px of a hit).
    pub const NEAR_MISS: f32 = 40.0;
    /// Width (px) of the near-miss band outside the hit radius.
    pub const NEAR_BAND: f32 = 18.0;
    /// Per px of horizontal error between the path and the aim column.
    pub const AIM: f32 = 0.6;
    /// Per px the path's end point sits outside the preferred rows.
    pub const ROW: f32 = 0.3;
    /// Per px of intrusion into the wall margin.
    pub const WALL: f32 = 0.8;
    /// Per px (dy weighted by `PICKUP_DY_SCALE`) of closest approach to a
    /// pickup, only when the bot's current spot is safe.
    pub const PICKUP: f32 = 1.0;
    /// Bonus for repeating last tick's move -- damps twitching.
    pub const HYSTERESIS: f32 = 1.5;
}

/// Aim error below this many px counts as aligned (no jitter around it).
const ALIGN_DEADZONE: f32 = 5.0;
/// Preferred rows: the lower third of the playfield, minus a strip at the
/// very bottom where there is no room to dodge downward.
const ROW_TOP: f32 = PLAYFIELD_HEIGHT * 2.0 / 3.0;
const ROW_BOTTOM: f32 = PLAYFIELD_HEIGHT - 50.0;
/// Keep this far from the side walls when there is a choice.
const WALL_MARGIN: f32 = 40.0;
/// Pickups count vertical distance at this fraction: they fall toward the
/// ship anyway, so lining up horizontally is what matters.
const PICKUP_DY_SCALE: f32 = 0.35;
/// Ticks between aim-noise / distraction re-rolls (0.25 s).
const AIM_REROLL_TICKS: u32 = 30;
/// While distracted, bullets beyond this range are not perceived.
const DISTRACTED_SIGHT_PX: f32 = 90.0;
/// Max distance (px) an enemy may have moved in one tick and still be
/// matched to its previous position (fastest enemy: Diver, ~1.9 px/tick).
const MATCH_RADIUS: f32 = 12.0;
/// "Current spot is safe" threshold on the stand-still candidate's danger.
const SAFE_DANGER: f32 = 1.0;
/// Shop: give up and leave after this many button pulses in one visit (a
/// guard against a policy/price mismatch looping forever).
const SHOP_PULSE_LIMIT: u32 = 200;

/// Anything that moves in a straight line for the look-ahead's purposes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mover {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
}

impl Mover {
    fn at(&self, t: f32) -> (f32, f32) {
        (self.x + self.vx * t, self.y + self.vy * t)
    }
}

/// An enemy as the bot perceives it: position, estimated velocity, kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeenEnemy {
    pub kind: EnemyKind,
    pub mover: Mover,
}

/// Everything the bot reasons about for one Playing tick.
#[derive(Debug, Clone, Default)]
pub struct View {
    pub player_x: f32,
    pub player_y: f32,
    pub bullets: Vec<Mover>,
    pub enemies: Vec<SeenEnemy>,
    pub pickups: Vec<Mover>,
}

impl View {
    /// Builds a view of `game`. `prev_enemies` (kind, x, y) is last
    /// tick's enemy list, used to estimate enemy velocities.
    pub fn observe(game: &Game, prev_enemies: &[(EnemyKind, f32, f32)]) -> Self {
        let bullets = game
            .enemy_bullets
            .iter()
            .map(|b| Mover {
                x: b.x,
                y: b.y,
                vx: b.vx,
                vy: b.vy,
            })
            .collect();
        let enemies = game
            .enemies
            .iter()
            .map(|e| {
                let (vx, vy) = estimate_velocity(e.kind, e.x, e.y, prev_enemies);
                SeenEnemy {
                    kind: e.kind,
                    mover: Mover {
                        x: e.x,
                        y: e.y,
                        vx,
                        vy,
                    },
                }
            })
            .collect();
        let pickups = game
            .pickups
            .iter()
            .map(|p| Mover {
                x: p.x,
                y: p.y,
                vx: 0.0,
                vy: enemies::PICKUP_FALL_SPEED,
            })
            .collect();
        Self {
            player_x: game.player.x,
            player_y: game.player.y,
            bullets,
            enemies,
            pickups,
        }
    }
}

/// Finite-difference velocity from the nearest same-kind enemy last tick,
/// or zero for a brand-new enemy.
fn estimate_velocity(
    kind: EnemyKind,
    x: f32,
    y: f32,
    prev: &[(EnemyKind, f32, f32)],
) -> (f32, f32) {
    let mut best: Option<(f32, f32, f32)> = None;
    for &(k, px, py) in prev {
        if k != kind {
            continue;
        }
        let d2 = (x - px).powi(2) + (y - py).powi(2);
        if d2 <= MATCH_RADIUS * MATCH_RADIUS && best.is_none_or(|(bd2, _, _)| d2 < bd2) {
            best = Some((d2, px, py));
        }
    }
    match best {
        Some((_, px, py)) => ((x - px) / FIXED_DT, (y - py) / FIXED_DT),
        None => (0.0, 0.0),
    }
}

/// Where the bot wants to be, independent of danger.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Goals {
    /// Column to line the cannon up under (already includes lead + noise).
    pub aim_x: Option<f32>,
    /// Pickup to sweep up -- only set when the current spot is safe.
    pub pickup: Option<Mover>,
}

/// Look-ahead settings for [`score_move`], derived from [`SkillParams`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lookahead {
    pub horizon_s: f32,
    pub samples: usize,
    pub safety_margin: f32,
}

impl From<&SkillParams> for Lookahead {
    fn from(p: &SkillParams) -> Self {
        Self {
            horizon_s: p.lookahead_s,
            samples: p.samples.max(1),
            safety_margin: p.safety_margin,
        }
    }
}

/// One candidate's score, split by term so a designer (or a test) can see
/// why the bot did what it did. Higher `total()` is better.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MoveScore {
    /// Predicted collisions and near misses (subtracted).
    pub danger: f32,
    /// Alignment with the aim column (<= 0).
    pub aim: f32,
    /// Row preference + wall margin (<= 0).
    pub position: f32,
    /// Pull toward the chosen pickup (<= 0).
    pub pickup: f32,
}

impl MoveScore {
    pub fn total(&self) -> f32 {
        self.aim + self.position + self.pickup - self.danger
    }
}

/// Scores holding the move `dir` (a [`DIRECTIONS`] entry) for the whole
/// look-ahead -- THE function to extend when mechanics change.
///
/// The ship's path is extrapolated at `player::SPEED` (diagonals
/// normalized, clamped to the playfield exactly like `Player::update`)
/// and sampled `samples` times over `horizon_s`. Every bullet, enemy and
/// pickup is extrapolated linearly from its (estimated) velocity, and the
/// closest approach is found analytically on each segment between
/// samples, so nothing tunnels between sample points.
///
/// * **danger**: a bullet whose closest approach is inside
///   `PLAYER_RADIUS + BULLET_RADIUS + safety_margin` costs
///   `weights::BULLET_HIT`, scaled by urgency (1.0 now, 0.4 at the
///   horizon) so imminent hits dominate; enemies cost
///   `weights::CONTACT_HIT` the same way with `enemies::RADIUS`. A miss
///   within `weights::NEAR_BAND` px of that radius costs up to
///   `weights::NEAR_MISS`, giving the search a gradient away from threats.
/// * **aim**: `-weights::AIM` per px between the aim column and the
///   path's closest x (any point of the path counts, so "moving through
///   the column" is as good as "parked under it"; `ALIGN_DEADZONE` px
///   of slack stops it twitching around the column).
/// * **position**: `-weights::ROW` per px the end point sits outside the
///   preferred rows (lower third, not hugging the bottom) and
///   `-weights::WALL` per px inside the side-wall margin.
/// * **pickup**: `-weights::PICKUP` per px of closest approach to
///   `goals.pickup` (vertical distance discounted by `PICKUP_DY_SCALE`).
pub fn score_move(view: &View, dir: (i8, i8), goals: &Goals, look: &Lookahead) -> MoveScore {
    let path = ship_path(view.player_x, view.player_y, dir, look);
    let seg_dt = look.horizon_s / look.samples as f32;

    let bullet_r = player::PLAYER_RADIUS + enemies::BULLET_RADIUS + look.safety_margin;
    let contact_r = player::PLAYER_RADIUS + enemies::RADIUS + look.safety_margin;
    let mut danger = 0.0;
    for b in &view.bullets {
        danger += threat(&path, seg_dt, b, bullet_r, weights::BULLET_HIT, look);
    }
    for e in &view.enemies {
        danger += threat(
            &path,
            seg_dt,
            &e.mover,
            contact_r,
            weights::CONTACT_HIT,
            look,
        );
    }

    let aim = match goals.aim_x {
        Some(ax) => {
            let closest = path_x_distance(&path, ax);
            -weights::AIM * (closest - ALIGN_DEADZONE).max(0.0)
        }
        None => 0.0,
    };

    let (end_x, end_y) = *path.last().expect("path has at least one point");
    let row_err = if end_y < ROW_TOP {
        ROW_TOP - end_y
    } else if end_y > ROW_BOTTOM {
        end_y - ROW_BOTTOM
    } else {
        0.0
    };
    let wall_err = (WALL_MARGIN - end_x.min(PLAYFIELD_WIDTH - end_x)).max(0.0);
    let position = -weights::ROW * row_err - weights::WALL * wall_err;

    let pickup = match goals.pickup {
        Some(p) => {
            let scaled = Mover {
                x: p.x,
                y: p.y * PICKUP_DY_SCALE,
                vx: p.vx,
                vy: p.vy * PICKUP_DY_SCALE,
            };
            let scaled_path: Vec<(f32, f32)> = path
                .iter()
                .map(|&(x, y)| (x, y * PICKUP_DY_SCALE))
                .collect();
            let (closest, _) = sweep(&scaled_path, seg_dt, &scaled, 0.0);
            let reach = player::PLAYER_RADIUS + enemies::PICKUP_RADIUS;
            -weights::PICKUP * (closest - reach).max(0.0)
        }
        None => 0.0,
    };

    MoveScore {
        danger,
        aim,
        position,
        pickup,
    }
}

/// Ship positions at t = 0, h/n, 2h/n, ..., h for holding `dir`.
fn ship_path(x0: f32, y0: f32, dir: (i8, i8), look: &Lookahead) -> Vec<(f32, f32)> {
    let (dx, dy) = (dir.0 as f32, dir.1 as f32);
    let len = (dx * dx + dy * dy).sqrt();
    let (ux, uy) = if len > 0.0 {
        (dx / len, dy / len)
    } else {
        (0.0, 0.0)
    };
    let r = player::PLAYER_RADIUS;
    (0..=look.samples)
        .map(|k| {
            let t = look.horizon_s * k as f32 / look.samples as f32;
            (
                (x0 + ux * player::SPEED * t).clamp(r, PLAYFIELD_WIDTH - r),
                (y0 + uy * player::SPEED * t).clamp(r, PLAYFIELD_HEIGHT - r),
            )
        })
        .collect()
}

/// Smallest horizontal distance between any point of `path` (segments
/// included) and column `x`.
fn path_x_distance(path: &[(f32, f32)], x: f32) -> f32 {
    let mut best = f32::INFINITY;
    for w in path.windows(2) {
        let (lo, hi) = if w[0].0 <= w[1].0 {
            (w[0].0, w[1].0)
        } else {
            (w[1].0, w[0].0)
        };
        let d = if x < lo {
            lo - x
        } else if x > hi {
            x - hi
        } else {
            0.0
        };
        best = best.min(d);
    }
    if path.len() == 1 {
        best = (path[0].0 - x).abs();
    }
    best
}

/// Closest approach between the piecewise-linear `path` (one point per
/// `seg_dt`) and `m`'s straight line, plus the earliest time it comes
/// within `radius` (if ever).
fn sweep(path: &[(f32, f32)], seg_dt: f32, m: &Mover, radius: f32) -> (f32, Option<f32>) {
    let mut min_d = f32::INFINITY;
    let mut first_hit = None;
    for (k, w) in path.windows(2).enumerate() {
        let t0 = k as f32 * seg_dt;
        let (px, py) = w[0];
        let pvx = (w[1].0 - w[0].0) / seg_dt;
        let pvy = (w[1].1 - w[0].1) / seg_dt;
        let (mx, my) = m.at(t0);
        let (rx, ry) = (mx - px, my - py);
        let (rvx, rvy) = (m.vx - pvx, m.vy - pvy);
        let vv = rvx * rvx + rvy * rvy;
        let s = if vv > 0.0 {
            (-(rx * rvx + ry * rvy) / vv).clamp(0.0, seg_dt)
        } else {
            0.0
        };
        let d = ((rx + rvx * s).powi(2) + (ry + rvy * s).powi(2)).sqrt();
        if d < min_d {
            min_d = d;
        }
        if first_hit.is_none() && d < radius {
            first_hit = Some(t0 + s);
        }
    }
    (min_d, first_hit)
}

/// Danger from one mover: a hit (urgency-scaled `hit_weight`) or a
/// near-miss gradient.
fn threat(
    path: &[(f32, f32)],
    seg_dt: f32,
    m: &Mover,
    radius: f32,
    hit_weight: f32,
    look: &Lookahead,
) -> f32 {
    // Cheap reject: can't come within reach during the horizon at all.
    let (x0, y0) = path[0];
    let reach = (m.vx.hypot(m.vy) + player::SPEED) * look.horizon_s + radius + weights::NEAR_BAND;
    if (m.x - x0).abs() > reach || (m.y - y0).abs() > reach {
        return 0.0;
    }
    let (min_d, first_hit) = sweep(path, seg_dt, m, radius);
    if let Some(t) = first_hit {
        let urgency = 1.0 - 0.6 * (t / look.horizon_s).clamp(0.0, 1.0);
        hit_weight * urgency
    } else if min_d < radius + weights::NEAR_BAND {
        weights::NEAR_MISS * (1.0 - (min_d - radius) / weights::NEAR_BAND)
    } else {
        0.0
    }
}

/// How much the bot wants a given enemy as its target (higher = better).
fn target_priority(kind: EnemyKind) -> f32 {
    match kind {
        EnemyKind::Boss => 300.0,
        EnemyKind::Turret => 250.0,
        EnemyKind::Weaver => 200.0,
        EnemyKind::Diver => 150.0,
        EnemyKind::Popcorn => 100.0,
    }
}

/// The scores of all 9 candidates on the last Playing tick, for debugging
/// and tests.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub goals: Goals,
    pub scores: [MoveScore; 9],
    pub chosen: usize,
}

/// Tiny deterministic PRNG (SplitMix64): the bot's only randomness, kept
/// independent of the `rand` crate so baselines survive dependency bumps.
#[derive(Debug, Clone)]
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`.
    fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// What the bot does in the shop on a given tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopGoal {
    /// Buy the item in this slot (0..6, same order as `game::tick_shop`).
    Buy(usize),
    /// Move to the Leave slot (6) and press fire.
    Leave,
}

/// Shop slot layout, mirroring `game::mod::tick_shop`'s private
/// `SHOP_ITEMS` (+ Leave). `render/hud.rs` mirrors the same order.
pub const SHOP_SLOTS: usize = 7;
pub const SHOP_LEAVE_SLOT: usize = 6;
pub const SHOP_ITEMS: [shop::Item; 6] = [
    shop::Item::Cannon,
    shop::Item::SideShots,
    shop::Item::RearShot,
    shop::Item::Drone,
    shop::Item::Repair,
    shop::Item::ExtraLife,
];

/// The bot's purchase policy, in priority order:
///
/// 1. Final shop (level == `LAST_LEVEL`): leave -- that ends the run.
/// 2. Next cannon tier, if affordable (damage is what clears levels).
/// 3. Repair, while HP is at least 25 below max.
/// 4. A drone (up to 2): extra fire plus a bullet shield.
/// 5. Side shots (Weavers sway; side shots catch them).
/// 6. An extra life.
/// 7. Leave. (Rear shot is never bought -- nothing attacks from below.)
///
/// Re-evaluated every tick from live state, so it simply walks down the
/// list as cash runs out. Never sells.
pub fn shop_goal(game: &Game) -> ShopGoal {
    if game.level >= LAST_LEVEL {
        return ShopGoal::Leave;
    }
    let cash = game.shop.cash;
    let lo = &game.loadout;
    if let Some(&price) = shop::CANNON_PRICES.get(lo.cannon_tier as usize - 1) {
        if cash >= price {
            return ShopGoal::Buy(0);
        }
    }
    if game.player.hp <= player::MAX_HP - player::MAX_HP * shop::REPAIR_PERCENT
        && cash >= shop::REPAIR_PRICE
    {
        return ShopGoal::Buy(4);
    }
    if lo.drones < shop::MAX_DRONES && cash >= shop::DRONE_PRICE {
        return ShopGoal::Buy(3);
    }
    if !lo.has_side && cash >= shop::SIDE_SHOTS_PRICE {
        return ShopGoal::Buy(1);
    }
    if cash >= shop::EXTRA_LIFE_PRICE {
        return ShopGoal::Buy(5);
    }
    ShopGoal::Leave
}

/// The bot. Call [`Autopilot::input`] exactly once per simulation tick,
/// right before `Game::tick`, and feed the result to that tick.
#[derive(Debug, Clone)]
pub struct Autopilot {
    skill: Skill,
    params: SkillParams,
    rng: SplitMix64,
    /// Decided-but-not-yet-acted inputs (Playing only).
    latency: VecDeque<Input>,
    prev_enemies: Vec<(EnemyKind, f32, f32)>,
    last_state: Option<GameState>,
    last_dir: usize,
    aim_noise: f32,
    distracted: bool,
    ticks: u32,
    /// Alternates press/release so the shop's edge detection sees presses.
    pulse_high: bool,
    shop_pulses: u32,
    last_decision: Option<Decision>,
}

impl Autopilot {
    pub fn new(seed: u64, skill: Skill) -> Self {
        Self::with_params(seed, skill, skill.params())
    }

    /// Same as `new` but with hand-tuned parameters (for experiments).
    pub fn with_params(seed: u64, skill: Skill, params: SkillParams) -> Self {
        // Decorrelate from `Game::with_seed(seed)`'s own RNG stream.
        let rng = SplitMix64(seed ^ 0xA076_1D64_78BD_642F);
        Self {
            skill,
            params,
            rng,
            latency: VecDeque::with_capacity(params.reaction_ticks + 1),
            prev_enemies: Vec::new(),
            last_state: None,
            last_dir: 0,
            aim_noise: 0.0,
            distracted: false,
            ticks: 0,
            pulse_high: false,
            shop_pulses: 0,
            last_decision: None,
        }
    }

    pub fn skill(&self) -> Skill {
        self.skill
    }

    pub fn params(&self) -> &SkillParams {
        &self.params
    }

    /// Candidate scores from the most recent Playing tick.
    pub fn last_decision(&self) -> Option<&Decision> {
        self.last_decision.as_ref()
    }

    /// The input to feed `game.tick()` this tick.
    pub fn input(&mut self, game: &Game) -> Input {
        self.ticks = self.ticks.wrapping_add(1);
        if self.last_state != Some(game.state) {
            // New state: forget queued combat inputs (they'd leak into the
            // shop) and restart the button pulse from "released".
            self.latency.clear();
            self.pulse_high = false;
            self.shop_pulses = 0;
            self.last_state = Some(game.state);
        }
        let out = match game.state {
            GameState::Menu => {
                let press = self.pulse();
                Input {
                    fire: press,
                    ..Input::default()
                }
            }
            GameState::Playing => {
                let intent = self.playing_intent(game);
                self.latency.push_back(intent);
                let acted = if self.latency.len() > self.params.reaction_ticks {
                    self.latency.pop_front().unwrap_or_default()
                } else {
                    Input::default()
                };
                Input {
                    fire: true,
                    ..acted
                }
            }
            GameState::Shop => self.shop_input(game),
            GameState::Paused | GameState::GameOver | GameState::Victory => Input::default(),
        };
        self.prev_enemies = game.enemies.iter().map(|e| (e.kind, e.x, e.y)).collect();
        out
    }

    /// Toggles and returns the button pulse (true = pressed this tick).
    fn pulse(&mut self) -> bool {
        self.pulse_high = !self.pulse_high;
        self.pulse_high
    }

    fn shop_input(&mut self, game: &Game) -> Input {
        if !self.pulse() {
            return Input::default();
        }
        self.shop_pulses += 1;
        let target = if self.shop_pulses > SHOP_PULSE_LIMIT {
            SHOP_LEAVE_SLOT
        } else {
            match shop_goal(game) {
                ShopGoal::Buy(slot) => slot,
                ShopGoal::Leave => SHOP_LEAVE_SLOT,
            }
        };
        let cursor = game.shop_cursor % SHOP_SLOTS;
        if cursor == target {
            return Input {
                fire: true,
                ..Input::default()
            };
        }
        let right_steps = (target + SHOP_SLOTS - cursor) % SHOP_SLOTS;
        let left_steps = (cursor + SHOP_SLOTS - target) % SHOP_SLOTS;
        Input {
            right: right_steps <= left_steps,
            left: right_steps > left_steps,
            ..Input::default()
        }
    }

    /// What the bot would press right now if it had zero latency.
    fn playing_intent(&mut self, game: &Game) -> Input {
        if self.ticks % AIM_REROLL_TICKS == 1 || self.ticks == 1 {
            let n = self.params.aim_noise_px;
            self.aim_noise = (self.rng.next_f32() * 2.0 - 1.0) * n;
            self.distracted = self.rng.next_f32() < self.params.distraction;
        }

        let mut view = View::observe(game, &self.prev_enemies);
        if self.distracted {
            let (px, py) = (view.player_x, view.player_y);
            view.bullets
                .retain(|b| (b.x - px).hypot(b.y - py) <= DISTRACTED_SIGHT_PX);
        }
        let look = Lookahead::from(&self.params);
        let mut goals = Goals {
            aim_x: self.aim_column(&view),
            pickup: None,
        };
        let stay = score_move(&view, DIRECTIONS[0], &goals, &look);
        if stay.danger < SAFE_DANGER {
            goals.pickup = nearest_pickup(&view);
        }

        let mut scores = [MoveScore::default(); 9];
        let mut best = 0;
        let mut best_total = f32::NEG_INFINITY;
        for (i, &dir) in DIRECTIONS.iter().enumerate() {
            scores[i] = score_move(&view, dir, &goals, &look);
            let mut total = scores[i].total();
            if i == self.last_dir {
                total += weights::HYSTERESIS;
            }
            if total > best_total {
                best_total = total;
                best = i;
            }
        }
        self.last_dir = best;
        self.last_decision = Some(Decision {
            goals,
            scores,
            chosen: best,
        });

        let (dx, dy) = DIRECTIONS[best];
        Input {
            left: dx < 0,
            right: dx > 0,
            up: dy < 0,
            down: dy > 0,
            fire: true,
            pause: false,
        }
    }

    /// Column under the best target: on-screen enemies above the ship,
    /// ranked by threat (`target_priority`), closeness in x, and how far
    /// down they are; led by the target's sideways drift over the shot's
    /// flight time, plus this window's aim noise.
    fn aim_column(&self, view: &View) -> Option<f32> {
        let (px, py) = (view.player_x, view.player_y);
        let target = view
            .enemies
            .iter()
            .filter(|e| {
                let m = e.mover;
                m.y > 0.0 && m.y < py - 30.0 && m.x > 0.0 && m.x < PLAYFIELD_WIDTH
            })
            .map(|e| {
                let m = e.mover;
                let rank = target_priority(e.kind) - 0.5 * (m.x - px).abs() + 0.2 * m.y;
                (rank, e)
            })
            .fold(None::<(f32, &SeenEnemy)>, |best, (rank, e)| match best {
                Some((r, _)) if r >= rank => best,
                _ => Some((rank, e)),
            })?
            .1;
        let m = target.mover;
        let flight = (py - m.y).max(0.0) / weapons::PROJECTILE_SPEED;
        let x = m.x + m.vx * flight + self.aim_noise;
        Some(x.clamp(
            player::PLAYER_RADIUS,
            PLAYFIELD_WIDTH - player::PLAYER_RADIUS,
        ))
    }
}

/// Nearest pickup still worth chasing (on screen, not already below the
/// ship), by the same dy-discounted distance `score_move` uses.
fn nearest_pickup(view: &View) -> Option<Mover> {
    let (px, py) = (view.player_x, view.player_y);
    view.pickups
        .iter()
        .filter(|p| p.y > 0.0 && p.y < py + 40.0 && p.y < PLAYFIELD_HEIGHT - 10.0)
        .map(|p| {
            let d = (p.x - px).hypot((p.y - py) * PICKUP_DY_SCALE);
            (d, *p)
        })
        .fold(None::<(f32, Mover)>, |best, (d, p)| match best {
            Some((bd, _)) if bd <= d => best,
            _ => Some((d, p)),
        })
        .map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::enemies::Bullet;

    fn run_inputs(seed: u64, skill: Skill, ticks: usize) -> Vec<Input> {
        let mut game = Game::with_seed(seed);
        let mut bot = Autopilot::new(seed, skill);
        let mut inputs = Vec::with_capacity(ticks);
        for _ in 0..ticks {
            let input = bot.input(&game);
            inputs.push(input);
            game.tick(&input, FIXED_DT);
            game.events.clear();
        }
        inputs
    }

    #[test]
    fn same_seed_produces_an_identical_input_sequence() {
        for skill in Skill::ALL {
            let a = run_inputs(42, skill, 6000);
            let b = run_inputs(42, skill, 6000);
            assert_eq!(a, b, "{skill} bot diverged between two identical runs");
            assert!(a.iter().any(|i| i.left || i.right), "{skill} never moved");
        }
    }

    #[test]
    fn different_seeds_can_produce_different_inputs() {
        // Aim noise is seeded, so two seeds should not play identically.
        let a = run_inputs(1, Skill::Average, 6000);
        let b = run_inputs(2, Skill::Average, 6000);
        assert_ne!(a, b);
    }

    #[test]
    fn presses_fire_on_the_menu_and_starts_the_game() {
        let mut game = Game::with_seed(7);
        let mut bot = Autopilot::new(7, Skill::Novice);
        for _ in 0..4 {
            let input = bot.input(&game);
            game.tick(&input, FIXED_DT);
        }
        assert_eq!(game.state, GameState::Playing);
    }

    #[test]
    fn sidesteps_a_bullet_heading_straight_at_the_ship() {
        let mut view = View {
            player_x: 300.0,
            player_y: 700.0,
            ..View::default()
        };
        view.bullets.push(Mover {
            x: 300.0,
            y: 640.0,
            vx: 0.0,
            vy: 180.0,
        });
        let look = Lookahead::from(&Skill::Expert.params());
        let goals = Goals::default();
        let stay = score_move(&view, (0, 0), &goals, &look);
        let left = score_move(&view, (-1, 0), &goals, &look);
        let right = score_move(&view, (1, 0), &goals, &look);
        assert!(stay.danger >= weights::BULLET_HIT * 0.4, "{stay:?}");
        assert!(left.total() > stay.total(), "{left:?} vs {stay:?}");
        assert!(right.total() > stay.total(), "{right:?} vs {stay:?}");
    }

    #[test]
    fn swept_check_catches_a_bullet_crossing_between_samples() {
        // A fast bullet crossing the ship's column mid-segment: endpoint
        // sampling alone would miss it, the swept closest-approach must not.
        let view = View {
            player_x: 300.0,
            player_y: 700.0,
            bullets: vec![Mover {
                x: 200.0,
                y: 700.0,
                vx: 2000.0,
                vy: 0.0,
            }],
            ..View::default()
        };
        let look = Lookahead {
            horizon_s: 0.4,
            samples: 2,
            safety_margin: 0.0,
        };
        let stay = score_move(&view, (0, 0), &Goals::default(), &look);
        assert!(stay.danger >= weights::BULLET_HIT * 0.4, "{stay:?}");
    }

    #[test]
    fn moves_toward_the_aim_column_when_safe() {
        let view = View {
            player_x: 300.0,
            player_y: 700.0,
            ..View::default()
        };
        let look = Lookahead::from(&Skill::Average.params());
        let goals = Goals {
            aim_x: Some(200.0),
            pickup: None,
        };
        let left = score_move(&view, (-1, 0), &goals, &look);
        let right = score_move(&view, (1, 0), &goals, &look);
        let stay = score_move(&view, (0, 0), &goals, &look);
        assert!(left.total() > stay.total());
        assert!(stay.total() >= right.total());
    }

    #[test]
    fn bot_dodges_in_a_live_game() {
        // A wall of bullets aimed straight down the ship's column: the
        // expert bot must get out of the way without being hit.
        let mut game = Game::with_seed(3);
        game.state = GameState::Playing;
        let (x, y) = (game.player.x, game.player.y);
        for i in 0..4 {
            game.enemy_bullets.push(Bullet {
                x,
                y: y - 150.0 - i as f32 * 25.0,
                vx: 0.0,
                vy: 160.0,
                damage: 10,
                variant: 0,
            });
        }
        let mut bot = Autopilot::new(3, Skill::Expert);
        let hp = game.player.hp;
        for _ in 0..240 {
            let input = bot.input(&game);
            game.tick(&input, FIXED_DT);
        }
        assert_eq!(
            game.player.hp, hp,
            "expert bot was hit by a slow bullet column"
        );
    }

    #[test]
    fn shop_policy_buys_cannon_then_side_shots_then_leaves() {
        let mut game = Game::with_seed(5);
        game.state = GameState::Shop;
        game.shop.cash = 720;
        let mut bot = Autopilot::new(5, Skill::Average);
        let mut bought = Vec::new();
        for _ in 0..200 {
            let input = bot.input(&game);
            assert!(!input.up && !input.down, "the bot must never sell");
            game.tick(&input, FIXED_DT);
            for e in game.events.drain(..) {
                if let crate::events::GameEvent::ShopItemBought { item } = e {
                    bought.push(item);
                }
            }
            if game.state != GameState::Shop {
                break;
            }
        }
        assert_eq!(bought, vec![shop::Item::Cannon, shop::Item::SideShots]);
        assert_eq!(game.state, GameState::Playing);
        assert_eq!(game.level, 2);
        assert_eq!(game.shop.cash, 20);
    }

    #[test]
    fn final_shop_leaves_straight_away_for_victory() {
        let mut game = Game::with_seed(5);
        game.state = GameState::Shop;
        game.level = LAST_LEVEL;
        game.shop.cash = 5000;
        let mut bot = Autopilot::new(5, Skill::Expert);
        for _ in 0..60 {
            let input = bot.input(&game);
            game.tick(&input, FIXED_DT);
        }
        assert_eq!(game.state, GameState::Victory);
        assert_eq!(game.shop.cash, 5000);
    }

    #[test]
    fn last_level_matches_level_data() {
        let _ = crate::levels::level(LAST_LEVEL);
        let past_the_end =
            std::panic::catch_unwind(|| crate::levels::level(LAST_LEVEL + 1)).is_err();
        assert!(
            past_the_end,
            "levels.rs has a level {} now -- bump playtest::autopilot::LAST_LEVEL",
            LAST_LEVEL + 1
        );
    }

    #[test]
    fn skill_parses_case_insensitively() {
        assert_eq!("Expert".parse::<Skill>(), Ok(Skill::Expert));
        assert!("godlike".parse::<Skill>().is_err());
        for s in Skill::ALL {
            assert_eq!(s.name().parse::<Skill>(), Ok(s));
        }
    }
}
