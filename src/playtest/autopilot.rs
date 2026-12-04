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
//!    only when the current spot is safe, the nearest credit pickup or a
//!    trip above the collection line. A wall of bullets coming within
//!    the skill's planning horizon overrides the aim with the column of
//!    its gap ([`plan_target`]).
//! 3. **Score** every one of the 9 moves (8 directions + stand still) with
//!    [`score_move`] over a short look-ahead, and take the best (ties go
//!    to the earlier entry of [`DIRECTIONS`], i.e. standing still). Only
//!    the 3 px core is a hitbox (§2.1): the bot dodges with the skill's
//!    safety margin around it and, from average up, steers bullets into
//!    the graze band (§5) on purpose. Beams are dodged where their sweep
//!    will take them, and only while they can hurt.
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

use crate::game::collide::point_segment_distance;
use crate::game::patterns::dir;
use crate::game::scoring::GRAZE_RADIUS;
use crate::game::{player, shop, weapons, Game, GameState, Input, Item, PickupKind, PlayPhase};
use crate::game::{BeamKind, BeamState, Hint, PLAYFIELD_HEIGHT, PLAYFIELD_WIDTH};
use crate::levels::EnemyKind;
use crate::FIXED_DT;

/// Last level in the game. `game::mod`'s `TOTAL_LEVELS` is private (and
/// owned by the gameplay team), so the bot keeps its own copy; the
/// `last_level_matches_level_data` test fails the moment `levels.rs`
/// grows a level 3 without this being bumped. Only used to skip buying
/// in the final shop, where leaving means Victory and cash is worthless.
pub const LAST_LEVEL: usize = crate::levels::SECTORS as usize;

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
            // Reaction times per §13: 250 ms / 150 ms / 80 ms. `prediction`
            // is the calibration knob: it is set so each skill's S1 lands on
            // §13's S1 targets (clear rate, hull hits); S2 and S3 are then
            // measurements, not fits (PLAYTEST_REPORT.md).
            Skill::Novice => SkillParams {
                reaction_ticks: 30,
                lookahead_s: 0.3,
                samples: 7,
                safety_margin: 9.0,
                aim_noise_px: 40.0,
                distraction: 0.25,
                focus_share: 0.5,
                panic_px: 40.0,
                density_trigger: 0,
                prediction: 0.45,
                collect_share: 0.0,
                graze_seek: 0.0,
                plan_s: 0.7,
                hoard_release: None,
            },
            Skill::Average => SkillParams {
                reaction_ticks: 18,
                lookahead_s: 0.35,
                samples: 7,
                safety_margin: 6.0,
                aim_noise_px: 18.0,
                distraction: 0.08,
                focus_share: 0.8,
                panic_px: 40.0,
                density_trigger: 40,
                prediction: 0.7,
                collect_share: 0.5,
                graze_seek: 0.4,
                plan_s: 1.2,
                hoard_release: Some(20),
            },
            Skill::Expert => SkillParams {
                reaction_ticks: 10,
                lookahead_s: 0.5,
                samples: 10,
                safety_margin: 4.0,
                aim_noise_px: 4.0,
                distraction: 0.0,
                focus_share: 0.85,
                panic_px: 24.0,
                density_trigger: 50,
                prediction: 1.0,
                collect_share: 1.0,
                graze_seek: 1.0,
                plan_s: 1.6,
                hoard_release: Some(12),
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
    /// Share of boss time spent in focus (§13: 50% / 80% / 85%), when the
    /// current position is safe.
    pub focus_share: f32,
    /// Megablast when a bullet is this close to the core (panic)...
    pub panic_px: f32,
    /// ...or when at least this many bullets are on screen (0 = never).
    pub density_trigger: usize,
    /// Share of its own reaction time the bot compensates for when it
    /// plans (0 = acts on a stale picture, 1 = full anticipation).
    pub prediction: f32,
    /// Share of decision windows in which the bot visits the collection
    /// line (§6.2, §13: never / sometimes / yes) when chips are worth it.
    pub collect_share: f32,
    /// How much a path that grazes a bullet (§5) is worth, as a share of
    /// `weights::GRAZE` (§13 graze seeking: no / opportunistic / yes).
    pub graze_seek: f32,
    /// Seconds of the row planner's horizon (`plan_target`): how far ahead
    /// the bot looks for the gap in a wall of bullets (0 = off).
    pub plan_s: f32,
    /// With stocks at capacity (every new unit of charge overflows into
    /// score, §4), cash out once this many bullets are on screen
    /// (`None` = never).
    pub hoard_release: Option<usize>,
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
    /// Bonus per bullet the path grazes without being hit (scaled by
    /// `SkillParams::graze_seek`), capped at `GRAZE_CAP` bullets.
    pub const GRAZE: f32 = 60.0;
    pub const GRAZE_CAP: f32 = 3.0;
    /// Penalty for a move that is not heading for the row planner's gap.
    pub const PLAN: f32 = 400.0;
    /// ...and for heading there diagonally.
    pub const PLAN_DIAGONAL: f32 = 60.0;
}

/// Aim error below this many px counts as aligned (no jitter around it).
const ALIGN_DEADZONE: f32 = 5.0;
/// Preferred rows: the lower third of the playfield, minus a strip at the
/// very bottom where there is no room to dodge downward.
const ROW_TOP: f32 = PLAYFIELD_HEIGHT * 2.0 / 3.0;
const ROW_BOTTOM: f32 = PLAYFIELD_HEIGHT - 50.0;
/// Preferred rows on a collection run: just above the line (§6.2).
const COLLECT_ROWS: (f32, f32) = (200.0, 250.0);
/// Chips must be worth this much before a collection run.
const COLLECT_MIN_CREDITS: u32 = 10;
/// Keep this far from the side walls when there is a choice.
const WALL_MARGIN: f32 = 40.0;
/// Pickups count vertical distance at this fraction: they fall toward the
/// ship anyway, so lining up horizontally is what matters.
const PICKUP_DY_SCALE: f32 = 0.35;
/// Ticks between aim-noise / distraction re-rolls (0.25 s).
const AIM_REROLL_TICKS: u32 = 30;
/// While distracted, bullets beyond this range are not perceived.
const DISTRACTED_SIGHT_PX: f32 = 90.0;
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
    /// Collision radius.
    pub r: f32,
    /// A bullet that already paid its graze (§5); unused for the rest.
    pub grazed: bool,
}

impl Mover {
    fn at(&self, t: f32) -> (f32, f32) {
        (self.x + self.vx * t, self.y + self.vy * t)
    }
}

/// An enemy as the bot perceives it: position, estimated velocity, kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeenEnemy {
    /// `None` = the boss.
    pub kind: Option<EnemyKind>,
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
    /// Telegraphed or active beams and pillars.
    pub beams: Vec<SeenBeam>,
}

/// A beam or pillar as the bot sees it: a capsule from `(x, y)` along
/// `angle` (0 = up, clockwise), sweeping at `omega` rad/s while its origin
/// drifts at `vx`/`vy` -- both estimated from last tick's geometry, so a
/// sweeping beam is dodged where it will be, not where it is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SeenBeam {
    pub pillar: bool,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub angle: f32,
    pub omega: f32,
    pub length: f32,
    pub half_width: f32,
    /// Seconds until it can hurt (0 while active) and until it ends
    /// (infinite while telegraphing: the active time is not on the beam).
    pub from_s: f32,
    pub until_s: f32,
}

impl SeenBeam {
    /// Can it hurt `t` seconds from now?
    pub fn live_at(&self, t: f32) -> bool {
        (self.from_s..=self.until_s).contains(&t)
    }

    /// The capsule's segment `t` seconds from now.
    pub fn segment_at(&self, t: f32) -> (f32, f32, f32, f32) {
        let (x, y) = (self.x + self.vx * t, self.y + self.vy * t);
        if self.pillar {
            return (x, -100.0, x, PLAYFIELD_HEIGHT + 100.0);
        }
        let (dx, dy) = dir(self.angle + self.omega * t);
        (x, y, x + dx * self.length, y + dy * self.length)
    }
}

impl View {
    /// Builds a view of `game`; enemy velocities come from `prev_x/prev_y`.
    pub fn observe(game: &Game) -> Self {
        let bullets = game
            .enemy_bullets
            .iter()
            .map(|b| Mover {
                x: b.x,
                y: b.y,
                vx: b.vx,
                vy: b.vy,
                r: b.radius,
                grazed: b.grazed,
            })
            .collect();
        let per_tick = 1.0 / FIXED_DT;
        let mut enemies: Vec<SeenEnemy> = game
            .enemies
            .iter()
            .map(|e| SeenEnemy {
                kind: Some(e.kind),
                mover: Mover {
                    x: e.x,
                    y: e.y,
                    vx: (e.x - e.prev_x) * per_tick,
                    vy: (e.y - e.prev_y) * per_tick,
                    r: e.radius,
                    grazed: false,
                },
            })
            .collect();
        if let Some(b) = &game.boss {
            enemies.push(SeenEnemy {
                kind: None,
                mover: Mover {
                    x: b.x,
                    y: b.y,
                    vx: (b.x - b.prev_x) * per_tick,
                    vy: (b.y - b.prev_y) * per_tick,
                    r: b.radius,
                    grazed: false,
                },
            });
        }
        let pickups = game
            .pickups
            .iter()
            .map(|p| Mover {
                x: p.x,
                y: p.y,
                vx: p.vx,
                vy: p.vy,
                r: p.kind.radius(),
                grazed: false,
            })
            .collect();
        let beams = game
            .beams
            .iter()
            .filter(|b| b.state != BeamState::Fading)
            .map(|b| SeenBeam {
                pillar: b.kind == BeamKind::Pillar,
                x: b.x0,
                y: b.y0,
                vx: (b.x0 - b.prev_x0) * per_tick,
                vy: (b.y0 - b.prev_y0) * per_tick,
                angle: b.angle,
                omega: (b.angle - b.prev_angle) * per_tick,
                length: b.length,
                half_width: b.width / 2.0,
                from_s: match b.state {
                    BeamState::Telegraph => b.duration.saturating_sub(b.ticks) as f32 * FIXED_DT,
                    _ => 0.0,
                },
                until_s: match b.state {
                    BeamState::Telegraph => f32::INFINITY,
                    _ => b.duration.saturating_sub(b.ticks) as f32 * FIXED_DT,
                },
            })
            .collect();
        Self {
            player_x: game.player.x,
            player_y: game.player.y,
            bullets,
            enemies,
            pickups,
            beams,
        }
    }
}

/// Where the bot wants to be, independent of danger.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Goals {
    /// Column to line the cannon up under (already includes lead + noise).
    pub aim_x: Option<f32>,
    /// Pickup to sweep up -- only set when the current spot is safe.
    pub pickup: Option<Mover>,
    /// Fly above the collection line (§6.2): the preferred rows move up.
    pub collect: bool,
}

/// Look-ahead settings for [`score_move`], derived from [`SkillParams`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lookahead {
    pub horizon_s: f32,
    pub samples: usize,
    pub safety_margin: f32,
    /// Share of `weights::GRAZE` a grazing path earns.
    pub graze_seek: f32,
}

impl From<&SkillParams> for Lookahead {
    fn from(p: &SkillParams) -> Self {
        Self {
            horizon_s: p.lookahead_s,
            samples: p.samples.max(1),
            safety_margin: p.safety_margin,
            graze_seek: p.graze_seek,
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
    /// Bullets the path grazes without a predicted hit (>= 0).
    pub graze: f32,
    /// Row planner: this move is not heading for the gap (<= 0).
    pub plan: f32,
}

impl MoveScore {
    pub fn total(&self) -> f32 {
        self.aim + self.position + self.pickup + self.graze + self.plan - self.danger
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

    // Only the 3 px core can be hit (§2.1); the safety margin is the
    // skill's slack on top of it.
    let core = player::CORE_RADIUS + look.safety_margin;
    let mut danger = 0.0;
    let mut grazes = 0.0f32;
    for b in &view.bullets {
        let r = core + b.r;
        let (d, hit) = threat(&path, seg_dt, b, r, weights::BULLET_HIT, look);
        danger += d;
        if !hit && !b.grazed && look.graze_seek > 0.0 {
            let (min_d, _) = sweep(&path, seg_dt, b, 0.0);
            // Aim for the inner part of the band: the game counts it once
            // the bullet is inside GRAZE_RADIUS + r of the core (§5).
            if min_d < GRAZE_RADIUS + b.r - 2.0 {
                grazes += 1.0;
            }
        }
    }
    for e in &view.enemies {
        // Bastions are on the ground: no contact (§2.2).
        if e.kind == Some(EnemyKind::Bastion) {
            continue;
        }
        let r = core + e.mover.r;
        danger += threat(&path, seg_dt, &e.mover, r, weights::CONTACT_HIT, look).0;
    }
    // A beam lane is a wall: every path sample inside it, where the beam
    // will be by then, costs a share of a hit (urgency-scaled), so the
    // quickest way out scores best.
    for beam in &view.beams {
        let r = beam.half_width + core;
        let inside: f32 = path
            .iter()
            .enumerate()
            .filter(|&(i, &(x, y))| {
                let t = i as f32 * seg_dt;
                let (ax, ay, bx, by) = beam.segment_at(t);
                beam.live_at(t) && point_segment_distance(x, y, ax, ay, bx, by) < r
            })
            .map(|(i, _)| 1.0 - 0.6 * (i as f32 * seg_dt / look.horizon_s).clamp(0.0, 1.0))
            .sum();
        danger += 2.0 * weights::BULLET_HIT * inside / path.len() as f32;
    }
    let graze = weights::GRAZE * look.graze_seek * grazes.min(weights::GRAZE_CAP);

    let aim = match goals.aim_x {
        Some(ax) => {
            let closest = path_x_distance(&path, ax);
            -weights::AIM * (closest - ALIGN_DEADZONE).max(0.0)
        }
        None => 0.0,
    };

    let (end_x, end_y) = *path.last().expect("path has at least one point");
    let (top, bottom) = if goals.collect {
        COLLECT_ROWS
    } else {
        (ROW_TOP, ROW_BOTTOM)
    };
    let row_err = if end_y < top {
        top - end_y
    } else if end_y > bottom {
        end_y - bottom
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
                ..p
            };
            let scaled_path: Vec<(f32, f32)> = path
                .iter()
                .map(|&(x, y)| (x, y * PICKUP_DY_SCALE))
                .collect();
            let (closest, _) = sweep(&scaled_path, seg_dt, &scaled, 0.0);
            let reach = player::PLAYER_RADIUS + p.r;
            -weights::PICKUP * (closest - reach).max(0.0)
        }
        None => 0.0,
    };

    MoveScore {
        danger,
        aim,
        position,
        pickup,
        graze,
        plan: 0.0,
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
/// near-miss gradient; the flag says a hit was predicted.
fn threat(
    path: &[(f32, f32)],
    seg_dt: f32,
    m: &Mover,
    radius: f32,
    hit_weight: f32,
    look: &Lookahead,
) -> (f32, bool) {
    // Cheap reject: can't come within reach during the horizon at all.
    let (x0, y0) = path[0];
    let reach = (m.vx.hypot(m.vy) + player::SPEED) * look.horizon_s + radius + weights::NEAR_BAND;
    if (m.x - x0).abs() > reach || (m.y - y0).abs() > reach {
        return (0.0, false);
    }
    let (min_d, first_hit) = sweep(path, seg_dt, m, radius);
    if let Some(t) = first_hit {
        let urgency = 1.0 - 0.6 * (t / look.horizon_s).clamp(0.0, 1.0);
        (hit_weight * urgency, true)
    } else if min_d < radius + weights::NEAR_BAND {
        let near = weights::NEAR_MISS * (1.0 - (min_d - radius) / weights::NEAR_BAND);
        (near, false)
    } else {
        (0.0, false)
    }
}

/// Seconds per slot and px per column of the row planner.
const PLAN_DT: f32 = 0.05;
const PLAN_COL: f32 = 5.0;
/// Columns the planner's target is moved into an opening past its edge.
const PLAN_INSET: usize = 3;
/// Plans closer than this are left to the local dodge (and the aim).
const PLAN_MIN_DX: f32 = 30.0;

/// The row planner: the column to head for so a wall of bullets does not
/// catch the ship on its current row within `horizon_s`.
///
/// The local look-ahead holds one direction for well under a second, so a
/// wall with its gap 250 px away (Shutter Wall, §10.2) looks equally fatal
/// in every direction until it is too late to reach the gap. Here every
/// bullet's (and beam's) crossing of the ship's row is swept into a
/// (time slot x column) grid. If staying in the current column survives
/// the horizon there is nothing to plan (`None`); otherwise the free cells
/// are flooded at ship speed slot by slot, and the answer is the column
/// nearest the ship among those still alive at the narrowest slot (the
/// most blocked columns: the wall itself; or the deepest slot reached if
/// nothing survives), preferring the side of the previous plan `prefer`.
/// The bot steers for it while the local look-ahead times the crossing
/// (e.g. waits at the edge of one gap for the row to pass, then dashes).
pub fn plan_target(view: &View, horizon_s: f32, margin: f32, prefer: Option<f32>) -> Option<f32> {
    if horizon_s <= 0.0 {
        return None;
    }
    let cols = (PLAYFIELD_WIDTH / PLAN_COL) as usize;
    let slots = (horizon_s / PLAN_DT).ceil() as usize;
    let py = view.player_y;
    let col_x = |c: usize| (c as f32 + 0.5) * PLAN_COL;
    // blocked[k * cols + c]: column c is deadly during slot k (1-based).
    let mut blocked = vec![false; (slots + 1) * cols];
    for c in 0..cols {
        if !(player::MIN_X..=player::MAX_X).contains(&col_x(c)) {
            for k in 0..=slots {
                blocked[k * cols + c] = true;
            }
        }
    }
    for b in &view.bullets {
        let r = player::CORE_RADIUS + b.r + margin;
        // When is the bullet within r of the row?
        let (ta, tb) = if b.vy.abs() < 1e-3 {
            if (b.y - py).abs() > r {
                continue;
            }
            (0.0, horizon_s)
        } else {
            let t1 = (py - r - b.y) / b.vy;
            let t2 = (py + r - b.y) / b.vy;
            (t1.min(t2), t1.max(t2))
        };
        if tb < 0.0 || ta > horizon_s {
            continue;
        }
        for k in 1..=slots {
            let (s0, s1) = ((k - 1) as f32 * PLAN_DT, k as f32 * PLAN_DT);
            let (u0, u1) = (ta.max(s0), tb.min(s1));
            if u0 > u1 {
                continue;
            }
            let (xa, xb) = (b.x + b.vx * u0, b.x + b.vx * u1);
            let lo = ((xa.min(xb) - r) / PLAN_COL).floor().max(0.0) as usize;
            let hi = (((xa.max(xb) + r) / PLAN_COL).ceil() as usize).min(cols);
            for c in lo..hi {
                blocked[k * cols + c] = true;
            }
        }
    }
    for beam in &view.beams {
        let r = beam.half_width + player::CORE_RADIUS + margin;
        for k in (1..=slots).filter(|&k| beam.live_at(k as f32 * PLAN_DT)) {
            let (ax, ay, bx, by) = beam.segment_at(k as f32 * PLAN_DT);
            for c in 0..cols {
                if point_segment_distance(col_x(c), py, ax, ay, bx, by) < r {
                    blocked[k * cols + c] = true;
                }
            }
        }
    }

    let start = ((view.player_x / PLAN_COL) as usize).min(cols - 1);
    if (1..=slots).all(|k| !blocked[k * cols + start]) {
        return None;
    }
    // Spread at ship speed through free cells, one slot at a time...
    let step = (player::SPEED * PLAN_DT / PLAN_COL).floor() as usize;
    let around = |c: usize| c.saturating_sub(step)..=(c + step).min(cols - 1);
    let mut reach = vec![vec![false; cols]];
    reach[0][start] = true;
    for k in 1..=slots {
        let mut next = vec![false; cols];
        for c in (0..cols).filter(|&c| reach[k - 1][c]) {
            for n in around(c) {
                next[n] |= !blocked[k * cols + n];
            }
        }
        if !next.contains(&true) {
            break;
        }
        reach.push(next);
    }
    // ...keep only cells that lead to the deepest slot reached...
    for k in (1..reach.len() - 1).rev() {
        for c in 0..cols {
            reach[k][c] &= around(c).any(|n| reach[k + 1][n]);
        }
    }
    // ...and at the narrowest moment (the slot with the most blocked
    // columns: the wall itself), take the live column nearest to the ship,
    // a little inside its opening when the opening is wide enough.
    let walled = |k: usize| {
        blocked[k * cols..(k + 1) * cols]
            .iter()
            .filter(|&&b| b)
            .count()
    };
    // If nothing survives the whole horizon, the deepest slot reached is
    // the best there is.
    let k = if reach.len() > slots {
        (1..reach.len()).rev().max_by_key(|&k| walled(k))?
    } else {
        reach.len() - 1
    };
    let tight = &reach[k];
    // Nearest, counting columns on the side of the previous plan at half
    // distance so two equally good openings do not make it dither.
    let cost = |c: usize| {
        let d = c.abs_diff(start) as f32 * PLAN_COL;
        let same_side =
            prefer.is_some_and(|p| (p - view.player_x) * (col_x(c) - view.player_x) > 0.0);
        if same_side {
            d * 0.5
        } else {
            d
        }
    };
    let c = (0..cols)
        .filter(|&c| tight[c])
        .min_by(|&a, &b| cost(a).total_cmp(&cost(b)))?;
    let inner = (1..=PLAN_INSET)
        .rev()
        .map(|k| if c > start { c + k } else { c.wrapping_sub(k) })
        .find(|&n| n < cols && tight[n])
        .unwrap_or(c);
    Some(col_x(inner))
}

/// How much the bot wants a given enemy as its target (higher = better).
fn target_priority(kind: Option<EnemyKind>) -> f32 {
    match kind {
        None => 300.0,
        Some(EnemyKind::Bulwark) => 280.0,
        Some(EnemyKind::Bastion) => 250.0,
        Some(EnemyKind::Loom) => 200.0,
        Some(EnemyKind::Riser | EnemyKind::Skiff) => 180.0,
        Some(EnemyKind::Lancer) => 150.0,
        Some(EnemyKind::Mote) => 100.0,
    }
}

/// The scores of all 9 candidates on the last Playing tick, for debugging
/// and tests.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub goals: Goals,
    pub scores: [MoveScore; 9],
    pub chosen: usize,
    /// The row planner's target column, if a wall was coming.
    pub plan_x: Option<f32>,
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
    /// Buy this item.
    Buy(Item),
    /// Move to LAUNCH and confirm.
    Leave,
}

/// The canonical item order (the shop's top-to-bottom list).
pub const SHOP_ITEMS: [Item; 8] = Item::ALL;

/// One shop visit's shopping list: `(item, level to buy it up to)`, in
/// priority order. Repair's level is the hull, Extra Ship's the lives.
pub type ShopList = &'static [(Item, u8)];

/// §13 shop policies, after `sector` (1 = shop 1, 2 = shop 2), following
/// §6.5's builds:
/// * novice -- "cannon first, then Repair";
/// * average -- balanced: T2 + Drone + Magnet, then T3 + Wing + Tail with
///   the hull topped up;
/// * expert -- plays to the encounters: T2 + Wing (Skiff trains) + Drone +
///   Tail (Risers), then T3 + T4 + Capacitor + a second Drone.
pub fn shop_list(skill: Skill, sector: u8) -> ShopList {
    use Item::*;
    match (skill, sector) {
        (Skill::Novice, _) => &[(MainCannon, 3), (Repair, 3), (ExtraShip, 5)],
        (Skill::Average, 1) => &[(MainCannon, 2), (Repair, 2), (Drone, 1), (Magnet, 1)],
        (Skill::Average, _) => &[
            (MainCannon, 3),
            (Repair, 3),
            (WingGuns, 1),
            (TailGun, 1),
            (ExtraShip, 5),
        ],
        (Skill::Expert, 1) => &[
            (MainCannon, 2),
            (WingGuns, 1),
            (Drone, 1),
            (TailGun, 1),
            (Repair, 3),
        ],
        (Skill::Expert, _) => &[
            (MainCannon, 4),
            (Repair, 2),
            (Capacitor, 1),
            (Drone, 2),
            (Repair, 3),
            (WingGuns, 2),
        ],
    }
}

/// The bot's purchase policy: the final shop (sector == `LAST_LEVEL`)
/// leaves at once -- that ends the run; otherwise the first entry of
/// [`shop_list`] below its level that is affordable, else Leave.
///
/// Prices and limits come from the sim (`Game::item_price`), re-read
/// every press, so the bot walks down the list as credits run out.
/// Never sells.
pub fn shop_goal(game: &Game, skill: Skill) -> ShopGoal {
    if game.sector as usize >= LAST_LEVEL {
        return ShopGoal::Leave;
    }
    let affordable = |item| game.item_price(item).is_ok_and(|p| p <= game.credits);
    shop_list(skill, game.sector)
        .iter()
        .find(|&&(item, upto)| game.item_level(item).0 < upto && affordable(item))
        .map_or(ShopGoal::Leave, |&(item, _)| ShopGoal::Buy(item))
}

#[derive(Debug, Clone)]
pub struct Autopilot {
    skill: Skill,
    params: SkillParams,
    rng: SplitMix64,
    /// Decided-but-not-yet-acted inputs (Playing only).
    latency: VecDeque<Input>,
    last_state: Option<GameState>,
    last_dir: usize,
    aim_noise: f32,
    distracted: bool,
    /// This window may use focus (rolled with `focus_share`).
    focus_ok: bool,
    /// This window may visit the collection line (`collect_share`).
    collect_ok: bool,
    ticks: u32,
    /// Alternates press/release so the shop's edge detection sees presses.
    pulse_high: bool,
    shop_pulses: u32,
    last_decision: Option<Decision>,
    /// The row planner's last target column.
    plan_x: Option<f32>,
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
            last_state: None,
            last_dir: 0,
            aim_noise: 0.0,
            distracted: false,
            focus_ok: false,
            collect_ok: false,
            ticks: 0,
            pulse_high: false,
            shop_pulses: 0,
            last_decision: None,
            plan_x: None,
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
        match game.state {
            GameState::Title | GameState::SectorClear => {
                let press = self.pulse();
                Input {
                    confirm: press,
                    ..Input::default()
                }
            }
            // The fly-in ignores steering; menus get a confirm pulse.
            GameState::SectorIntro | GameState::Paused => Input::default(),
            GameState::GameOver | GameState::Victory => Input {
                confirm: self.pulse(),
                ..Input::default()
            },
            GameState::Playing(_) | GameState::Attract => {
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
        }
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
        let goal = if self.shop_pulses > SHOP_PULSE_LIMIT {
            ShopGoal::Leave
        } else {
            shop_goal(game, self.skill)
        };
        let target = match goal {
            ShopGoal::Buy(item) => Item::ALL.iter().position(|&i| i == item).unwrap_or(0) as u8,
            ShopGoal::Leave => shop::LAUNCH,
        };
        let slots = shop::LAUNCH + 1;
        let cursor = game.shop.as_ref().map_or(0, |s| s.cursor) % slots;
        if cursor == target {
            return Input {
                confirm: true,
                ..Input::default()
            };
        }
        let down_steps = (target + slots - cursor) % slots;
        let up_steps = (cursor + slots - target) % slots;
        Input {
            down: down_steps <= up_steps,
            up: down_steps > up_steps,
            ..Input::default()
        }
    }

    /// What the bot would press right now if it had zero latency.
    fn playing_intent(&mut self, game: &Game) -> Input {
        if self.ticks % AIM_REROLL_TICKS == 1 || self.ticks == 1 {
            let n = self.params.aim_noise_px;
            self.aim_noise = (self.rng.next_f32() * 2.0 - 1.0) * n;
            self.distracted = self.rng.next_f32() < self.params.distraction;
            self.focus_ok = self.rng.next_f32() < self.params.focus_share;
            self.collect_ok = self.rng.next_f32() < self.params.collect_share;
        }

        let mut view = View::observe(game);
        self.project(&mut view);
        if self.distracted {
            let (px, py) = (view.player_x, view.player_y);
            view.bullets
                .retain(|b| (b.x - px).hypot(b.y - py) <= DISTRACTED_SIGHT_PX);
        }
        let look = Lookahead::from(&self.params);
        let mut goals = Goals {
            aim_x: self.aim_column(&view),
            pickup: None,
            collect: false,
        };
        let stay = score_move(&view, DIRECTIONS[0], &goals, &look);
        if stay.danger < SAFE_DANGER {
            goals.pickup = nearest_pickup(&view);
            let chips: u32 = game
                .pickups
                .iter()
                .filter(|p| matches!(p.kind, PickupKind::Chip1 | PickupKind::Chip5))
                .map(|p| p.value)
                .sum();
            goals.collect = self.collect_ok && chips >= COLLECT_MIN_CREDITS;
            if goals.collect {
                goals.pickup = None;
            }
        }

        // A wall coming: head for its gap, whatever the aim says.
        let target = plan_target(&view, self.params.plan_s, look.safety_margin, self.plan_x);
        self.plan_x = target;
        let plan = target
            .map(|x| x - view.player_x)
            .filter(|dx| dx.abs() > PLAN_MIN_DX);
        if let Some(dx) = plan {
            goals.aim_x = Some(view.player_x + dx);
        }
        let mut scores = [MoveScore::default(); 9];
        let mut best = 0;
        let mut best_total = f32::NEG_INFINITY;
        for (i, &dir) in DIRECTIONS.iter().enumerate() {
            scores[i] = score_move(&view, dir, &goals, &look);
            if let Some(dx) = plan {
                // Wrong way: a lot. Diagonal: a little (it crosses at
                // 71% of the speed).
                scores[i].plan = if dx.signum() != dir.0 as f32 {
                    -weights::PLAN
                } else if dir.1 != 0 {
                    -weights::PLAN_DIAGONAL
                } else {
                    0.0
                };
            }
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
            plan_x: target,
        });

        let (dx, dy) = DIRECTIONS[best];
        let boss_fight = matches!(
            game.state,
            GameState::Playing(PlayPhase::Boss | PlayPhase::MidBoss)
        );
        Input {
            left: dx < 0,
            right: dx > 0,
            up: dy < 0,
            down: dy > 0,
            fire: true,
            focus: boss_fight && self.focus_ok && scores[best].danger < SAFE_DANGER,
            megablast: self.wants_megablast(game, &view, scores[best].danger),
            ..Input::default()
        }
    }

    /// Moves the view to when this decision will act: the ship replays
    /// the inputs still queued, everything else drifts on its velocity.
    /// Humans compensate for their own reaction time the same way; the
    /// latency then only costs what changed unseen (new or aimed shots).
    fn project(&self, view: &mut View) {
        let dt = crate::FIXED_DT;
        let r = player::PLAYER_RADIUS;
        let n = (self.latency.len() as f32 * self.params.prediction) as usize;
        for i in self.latency.iter().take(n) {
            let dx = i.right as i8 - i.left as i8;
            let dy = i.down as i8 - i.up as i8;
            let speed = if i.focus {
                player::FOCUS_SPEED
            } else {
                player::SPEED
            };
            let norm = if dx != 0 && dy != 0 {
                std::f32::consts::FRAC_1_SQRT_2
            } else {
                1.0
            };
            let step = speed * norm * dt;
            view.player_x = (view.player_x + dx as f32 * step).clamp(r, PLAYFIELD_WIDTH - r);
            view.player_y = (view.player_y + dy as f32 * step).clamp(r, PLAYFIELD_HEIGHT - r);
        }
        let lag = n as f32 * dt;
        let drift = |m: &mut Mover| {
            m.x += m.vx * lag;
            m.y += m.vy * lag;
        };
        view.bullets.iter_mut().for_each(drift);
        view.pickups.iter_mut().for_each(drift);
        view.enemies.iter_mut().for_each(|e| drift(&mut e.mover));
    }

    /// §13 Megablast policy, with a stock in hand, a ship that can be hit
    /// and no shockwave running:
    /// * panic -- the novice when a bullet is within `panic_px` (or the
    ///   Megablast hint is up); the others, who graze on purpose, only when
    ///   every move is predicted to be hit (`best_danger`);
    /// * density -- at least `density_trigger` bullets on screen;
    /// * hoarding -- stocks full, so every new unit of charge overflows
    ///   into score (`hoard_release`): cash out on a modest crowd.
    fn wants_megablast(&self, game: &Game, view: &View, best_danger: f32) -> bool {
        let mb = &game.megablast;
        if mb.stocks == 0
            || mb.shockwave.is_some()
            || !game.state.is_playing()
            || !game.player.vulnerable()
        {
            return false;
        }
        let (px, py) = (view.player_x, view.player_y);
        let panic = if self.params.graze_seek > 0.0 {
            best_danger >= 0.5 * weights::BULLET_HIT
        } else {
            matches!(game.hint, Some((Hint::Megablast, _)))
                || view
                    .bullets
                    .iter()
                    .any(|b| (b.x - px).hypot(b.y - py) - b.r < self.params.panic_px)
        };
        let n = view.bullets.len();
        let dense = self.params.density_trigger > 0 && n >= self.params.density_trigger;
        let hoard = self
            .params
            .hoard_release
            .is_some_and(|min| mb.stocks >= mb.capacity && n >= min);
        panic || dense || hoard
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
    use crate::game::{Bullet, BulletKind};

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
        assert!(game.state.in_sector());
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
            r: 3.0,
            grazed: false,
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
                r: 3.0,
                grazed: false,
            }],
            ..View::default()
        };
        let look = Lookahead {
            horizon_s: 0.4,
            samples: 2,
            safety_margin: 0.0,
            graze_seek: 0.0,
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
            ..Goals::default()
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
        game.state = GameState::Playing(crate::game::PlayPhase::Waves);
        let (x, y) = (game.player.x, game.player.y);
        for i in 0..4 {
            game.enemy_bullets.push(Bullet::new(
                BulletKind::Pellet,
                x,
                y - 150.0 - i as f32 * 25.0,
                0.0,
                160.0,
            ));
        }
        let mut bot = Autopilot::new(3, Skill::Expert);
        let hp = game.player.hull;
        for _ in 0..240 {
            let input = bot.input(&game);
            game.tick(&input, FIXED_DT);
        }
        assert_eq!(
            game.player.hull, hp,
            "expert bot was hit by a slow bullet column"
        );
    }

    #[test]
    fn shop_policy_buys_cannon_then_drone_then_leaves() {
        let mut game = Game::with_seed(5);
        game.state = GameState::Shop;
        game.credits = 1100;
        let mut bot = Autopilot::new(5, Skill::Average);
        let mut bought = Vec::new();
        for _ in 0..300 {
            let input = bot.input(&game);
            assert!(!input.back, "the bot must never sell");
            game.tick(&input, FIXED_DT);
            for e in game.events.drain(..) {
                if let crate::events::GameEvent::ShopItemBought { item, .. } = e {
                    bought.push(item);
                }
            }
            if game.state != GameState::Shop {
                break;
            }
        }
        assert_eq!(bought, vec![Item::MainCannon, Item::Drone]);
        assert!(game.state.in_sector());
        assert_eq!(game.sector, 2);
        assert_eq!(game.credits, 100);
    }

    #[test]
    fn final_shop_leaves_straight_away_for_victory() {
        let mut game = Game::with_seed(5);
        game.state = GameState::Shop;
        game.sector = LAST_LEVEL as u8;
        game.credits = 5000;
        let mut bot = Autopilot::new(5, Skill::Expert);
        for _ in 0..200 {
            let input = bot.input(&game);
            game.tick(&input, FIXED_DT);
            if game.state == GameState::Victory {
                break;
            }
        }
        assert_eq!(game.state, GameState::Victory);
        assert_eq!(game.credits, 5000);
    }

    #[test]
    fn last_level_matches_level_data() {
        assert!(crate::levels::sector(LAST_LEVEL as u8).is_some());
        assert!(crate::levels::sector(LAST_LEVEL as u8 + 1).is_none());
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

#[cfg(test)]
mod plan_tests {
    use super::*;

    /// A Shutter Wall row (§10.2): orbs every 22 px, a gap around x 146.
    fn wall(y: f32) -> Vec<Mover> {
        (0..27)
            .filter(|i| !(5..=7).contains(i))
            .map(|i| Mover {
                x: 14.0 + 22.0 * i as f32,
                y,
                vx: 0.0,
                vy: 120.0,
                r: 6.0,
                grazed: false,
            })
            .collect()
    }

    #[test]
    fn planner_points_at_the_gap_of_a_wall() {
        let mut view = View {
            player_x: 400.0,
            player_y: 700.0,
            bullets: wall(560.0),
            ..View::default()
        };
        let x = plan_target(&view, 1.6, 4.0, None).expect("a wall is coming");
        assert!((120.0..172.0).contains(&x), "gap is around x 146, got {x}");
        // Already in the gap: nothing to plan.
        view.player_x = 146.0;
        assert_eq!(plan_target(&view, 1.6, 4.0, None), None);
        // Beyond the horizon: nothing to plan either.
        view.player_x = 400.0;
        assert_eq!(plan_target(&view, 0.5, 4.0, None), None);
    }

    #[test]
    fn only_grazing_skills_are_drawn_to_the_graze_band() {
        // A bullet falling 12 px to the side of the ship: inside the graze
        // band (20 + r), well outside the core.
        let view = View {
            player_x: 300.0,
            player_y: 700.0,
            bullets: vec![Mover {
                x: 312.0,
                y: 640.0,
                vx: 0.0,
                vy: 200.0,
                r: 3.0,
                grazed: false,
            }],
            ..View::default()
        };
        let stay =
            |skill: Skill| score_move(&view, (0, 0), &Goals::default(), &(&skill.params()).into());
        assert_eq!(stay(Skill::Novice).graze, 0.0);
        assert!(stay(Skill::Expert).graze > stay(Skill::Average).graze);
        assert!(stay(Skill::Average).graze > 0.0);
        assert!(
            stay(Skill::Expert).danger <= weights::NEAR_MISS,
            "no hit predicted"
        );
    }

    #[test]
    fn a_sweeping_beam_is_dodged_where_it_will_be() {
        // A line beam from (300, 100) pointing down-left, sweeping toward
        // the ship below it at 1 rad/s: harmless now, deadly in 0.3 s.
        let beam = SeenBeam {
            x: 300.0,
            y: 100.0,
            angle: std::f32::consts::PI + 0.3,
            omega: -1.0,
            length: 1000.0,
            half_width: 10.0,
            until_s: f32::INFINITY,
            ..SeenBeam::default()
        };
        let mut view = View {
            player_x: 300.0,
            player_y: 700.0,
            beams: vec![beam],
            ..View::default()
        };
        let look = Lookahead::from(&Skill::Expert.params());
        assert!(score_move(&view, (0, 0), &Goals::default(), &look).danger > 100.0);
        // Not yet live (still telegraphing past the look-ahead): no danger.
        view.beams[0].from_s = 5.0;
        assert_eq!(
            score_move(&view, (0, 0), &Goals::default(), &look).danger,
            0.0
        );
    }

    #[test]
    fn expert_threads_a_shutter_wall_in_a_live_game() {
        // Three rows, gaps at A6 -> B17 -> A6 like the Warden's: the expert
        // has to cross 250 px between rows and must not be hit.
        let mut game = Game::with_seed(9);
        game.state = GameState::Playing(crate::game::PlayPhase::Waves);
        game.player.x = 450.0;
        game.player.y = 700.0;
        let row = |y: f32, x0: f32, gap: usize, count: usize| {
            (0..count)
                .filter(move |i| i.abs_diff(gap) > 1)
                .map(move |i| {
                    crate::game::Bullet::new(
                        crate::game::BulletKind::Orb,
                        x0 + 22.0 * i as f32,
                        y,
                        0.0,
                        120.0,
                    )
                })
        };
        game.enemy_bullets.extend(row(300.0, 14.0, 6, 27));
        game.enemy_bullets.extend(row(180.0, 25.0, 17, 26));
        game.enemy_bullets.extend(row(60.0, 14.0, 6, 27));
        let mut bot = Autopilot::new(9, Skill::Expert);
        let hull = game.player.hull;
        for _ in 0..720 {
            let input = bot.input(&game);
            game.tick(&input, FIXED_DT);
        }
        assert_eq!(game.player.hull, hull, "expert was caught by the wall");
    }
}
