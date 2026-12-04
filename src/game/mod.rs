//! `Game`: top-level simulation state, the fixed-tick `tick()` entry point
//! and the state machine (GAMEPLAY_DESIGN.md §12). No wgpu/winit/IO types
//! anywhere under `src/game/`: headless-testable and deterministic.
//!
//! Every `pub` field here and on the structs it owns is the frozen
//! render/audio contract of §14 (see docs/CONTRACT.md).

pub mod boss;
pub mod bullets;
pub mod crucible;
pub mod damage;
pub mod enemies;
pub mod flow;
pub mod megablast;
pub mod megalith;
pub mod menu;
pub mod patterns;
pub mod pickups;
pub mod player;
pub mod scoring;
pub mod sentinel;
pub mod shop;
pub mod tally;
pub mod telegraph;
pub mod telemetry;
pub mod warden;
pub mod waves;
pub mod weapons;

pub(crate) mod collide;

use crate::events::{CancelCause, GameEvent, KillCause};
use crate::levels::{self, Pace};

pub use boss::{Boss, Capsule, Part, PartId, PartKind};
pub use bullets::{Beam, BeamKind, BeamState, Bullet, BulletKind};
pub use enemies::Enemy;
pub use megablast::{Chain, Megablast, Shockwave};
pub use menu::{MenuItem, MenuKind, MenuView};
pub use pickups::{Pickup, PickupKind};
pub use player::{InvulnCause, Player};
pub use shop::{Item, ItemView, ShopView};
pub use tally::{Rank, Tally, TallyLine};
pub use telegraph::{PrimKind, Telegraph, TelegraphPrim, TelegraphShape};
pub use telemetry::Telemetry;
pub use waves::EdgeWarning;
pub use weapons::{Drone, Loadout, Shot, Weapon};

/// Logical portrait playfield (600×800, y down).
pub const PLAYFIELD_WIDTH: f32 = 600.0;
pub const PLAYFIELD_HEIGHT: f32 = 800.0;

/// Shots are culled outside [−16, 616]×[−16, 816] (§3).
const SHOT_CULL_MARGIN: f32 = 16.0;
/// Bullets are culled 24 px + r outside the field, or after 12 s (§8 rule 8).
const BULLET_CULL_MARGIN: f32 = 24.0;
const BULLET_LIFETIME: u16 = 12 * 120;
/// Enemies are culled 48 px outside after entering, or 12 s without
/// entering (§7.3 rule 4).
const ENEMY_CULL_MARGIN: f32 = 48.0;
const ENEMY_ENTRY_LIMIT: u32 = 12 * 120;
/// BossDefeated lingers this long after the explosion chain.
const DEFEAT_LINGER_TICKS: u32 = 120;
const STARTING_LIVES: u8 = 3;
pub const DEFAULT_VOLUME: u8 = 8;

/// Input level states for one tick (§1). Written by `main.rs`, the
/// autopilot or a replay.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Input {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub fire: bool,
    pub focus: bool,
    pub megablast: bool,
    pub pause: bool,
    pub confirm: bool,
    pub back: bool,
}

impl Input {
    /// Every button held: the `prev_input` mask set on state changes so a
    /// button held across a transition never reads as a fresh press.
    pub const ALL_HELD: Input = Input {
        up: true,
        down: true,
        left: true,
        right: true,
        fire: true,
        focus: true,
        megablast: true,
        pause: true,
        confirm: true,
        back: true,
    };

    /// Packs the ten buttons into a `u16` (bit order = field order).
    pub fn to_bits(self) -> u16 {
        [
            self.up,
            self.down,
            self.left,
            self.right,
            self.fire,
            self.focus,
            self.megablast,
            self.pause,
            self.confirm,
            self.back,
        ]
        .iter()
        .enumerate()
        .fold(0, |acc, (i, &b)| acc | ((b as u16) << i))
    }

    pub fn from_bits(bits: u16) -> Input {
        let b = |i: u16| bits & (1 << i) != 0;
        Input {
            up: b(0),
            down: b(1),
            left: b(2),
            right: b(3),
            fire: b(4),
            focus: b(5),
            megablast: b(6),
            pause: b(7),
            confirm: b(8),
            back: b(9),
        }
    }
}

/// Sub-states of a sector in play (§12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayPhase {
    Waves,
    MidBossGate,
    MidBossWarning,
    MidBoss,
    BossGate,
    BossWarning,
    Boss,
    BossDefeated,
}

/// The state machine of §12.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameState {
    #[default]
    Title,
    Attract,
    SectorIntro,
    Playing(PlayPhase),
    Paused,
    SectorClear,
    Shop,
    GameOver,
    Victory,
}

impl GameState {
    pub fn is_playing(self) -> bool {
        matches!(self, GameState::Playing(_))
    }

    /// SectorIntro or Playing: the sector's world is running.
    pub fn in_sector(self) -> bool {
        matches!(self, GameState::SectorIntro | GameState::Playing(_))
    }
}

/// One-time tutorial hints (§9.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hint {
    Focus,
    Megablast,
    Graze,
    CollectLine,
    RearWarning,
    PowerCore,
}

pub struct Game {
    /// Drained by the frame loop every frame (see `events.rs`).
    pub events: Vec<GameEvent>,
    pub state: GameState,
    /// Ticks since `state` last changed.
    pub state_ticks: u32,
    /// Advances only on unpaused, non-hitstop ticks (§14.2 #2).
    pub world_ticks: u64,
    /// 1-based sector.
    pub sector: u8,
    pub sector_name: &'static str,
    pub scroll_y: f32,
    pub scroll_speed: f32,
    /// Keeps moving during holds, at 15 px/s.
    pub bg_scroll_y: f32,
    pub hitstop: u8,
    pub score: u32,
    pub high_score: u32,
    pub credits: u32,
    /// Ships remaining, including the one in play.
    pub lives: u8,
    pub pace: Pace,
    /// The hint on screen and its ticks left (§14.2 #10).
    pub hint: Option<(Hint, u32)>,
    pub controls_card: bool,
    /// Some(260) while chips exist and the player core is at y ≤ 380.
    pub collect_line_y: Option<f32>,
    pub edge_warnings: Vec<EdgeWarning>,
    pub menu: Option<MenuView>,
    pub tally: Option<Tally>,
    pub seed: u64,
    /// An attract-mode demo is running.
    pub attract: bool,
    /// Master volume 0–10.
    pub volume: u8,
    /// EFFECTS: REDUCED (§14.2 #13).
    pub effects_reduced: bool,
    pub player: Player,
    pub loadout: Loadout,
    pub drones: Vec<Drone>,
    pub megablast: Megablast,
    pub chain: Chain,
    pub enemies: Vec<Enemy>,
    pub enemy_bullets: Vec<Bullet>,
    pub beams: Vec<Beam>,
    pub player_shots: Vec<Shot>,
    pub pickups: Vec<Pickup>,
    /// The boss or mid-boss on screen.
    pub boss: Option<Boss>,
    /// The live shop listing while in `Shop`.
    pub shop: Option<ShopView>,
    /// Telegraph geometry in world space (§14.2 #8).
    pub telegraph_prims: Vec<TelegraphPrim>,
    pub telemetry: Telemetry,

    /// Ticks left of the post-RESUME freeze (§14.2 #12).
    pub resume_freeze: u8,

    prev_input: Input,
    /// Deaths this run (Power Core heading, §2.3).
    deaths: u32,
    /// One bit per `Hint` already shown this run.
    hints_shown: u8,
    /// Set by a state change: the next tick keeps `prev_input` = ALL_HELD.
    mask_input: bool,
    /// Held ticks per direction, for menu key repeat.
    repeat: [u16; 4],
    /// The state (and its ticks) PAUSE interrupted.
    resume_to: (GameState, u32),
    base_seed: u64,
    run_index: u64,
    run_high_start: u32,
    scheduler: waves::Scheduler,
    next_id: u32,
    pub(crate) shop_state: shop::ShopState,
    /// This sector's counters for the tally (§11).
    pub(crate) stats: scoring::SectorStats,
    /// A Megablast press latched (also during hitstop, §1).
    megablast_latch: bool,
    /// Colliders the current shockwave already hit (enemy ids, boss ids).
    pub(crate) megablast_hit: Vec<u32>,
    /// Active-phase length of each live beam, by id.
    pub(crate) beam_active: Vec<(u32, u16)>,
    /// The sim's own PRNG state (SplitMix64, seeded by the run seed):
    /// pours' stratified jitter (§10.3).
    rng: u64,
    /// Rank points per sector, for the run rank (§11).
    pub(crate) sector_points: [f32; 3],
    /// Extends given this run (§11).
    pub(crate) extends: u8,
    /// Ticks the Title has been idle (attract after 20 s, §12).
    idle_ticks: u32,
    /// Ticks the current attract demo has run (≤ 45 s).
    attract_ticks: u32,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    /// A game seeded from the clock. Use `with_seed` for reproducible runs.
    pub fn new() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        Self::with_seed(seed)
    }

    /// A game on the title screen whose runs are fully determined by
    /// `seed` and the input sequence.
    pub fn with_seed(seed: u64) -> Self {
        let sector = levels::SECTOR_1;
        Self {
            events: Vec::new(),
            state: GameState::Title,
            state_ticks: 0,
            world_ticks: 0,
            sector: 1,
            sector_name: "HALO DRIFT",
            scroll_y: 0.0,
            scroll_speed: sector.scroll_speed(0.0),
            bg_scroll_y: 0.0,
            hitstop: 0,
            score: 0,
            high_score: 0,
            credits: 0,
            lives: STARTING_LIVES,
            pace: Pace::Teach,
            hint: None,
            controls_card: false,
            collect_line_y: None,
            edge_warnings: Vec::new(),
            menu: Some(MenuView::new(MenuKind::Title)),
            tally: None,
            seed,
            attract: false,
            volume: DEFAULT_VOLUME,
            effects_reduced: false,
            player: Player::new(),
            loadout: Loadout::default(),
            drones: Vec::new(),
            megablast: Megablast::default(),
            chain: Chain::default(),
            enemies: Vec::new(),
            enemy_bullets: Vec::new(),
            beams: Vec::new(),
            player_shots: Vec::new(),
            pickups: Vec::new(),
            boss: None,
            shop: None,
            telegraph_prims: Vec::new(),
            telemetry: Telemetry::default(),
            resume_freeze: 0,
            prev_input: Input::ALL_HELD,
            deaths: 0,
            hints_shown: 0,
            mask_input: false,
            repeat: [0; 4],
            resume_to: (GameState::Title, 0),
            base_seed: seed,
            run_index: 0,
            run_high_start: 0,
            scheduler: waves::Scheduler::new(sector),
            next_id: 1,
            shop_state: shop::ShopState::default(),
            stats: scoring::SectorStats::default(),
            megablast_latch: false,
            megablast_hit: Vec::new(),
            beam_active: Vec::new(),
            rng: seed,
            sector_points: [0.0; 3],
            extends: 0,
            idle_ticks: 0,
            attract_ticks: 0,
        }
    }

    /// A digest of the whole simulated world (§13 determinism): same
    /// binary, seed and input give the same hash.
    pub fn state_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        let mut floats = vec![
            self.scroll_y,
            self.player.x,
            self.player.y,
            self.megablast.meter,
        ];
        floats.extend(self.enemies.iter().flat_map(|e| [e.x, e.y, e.hp]));
        floats.extend(
            self.enemy_bullets
                .iter()
                .flat_map(|b| [b.x, b.y, b.vx, b.vy]),
        );
        floats.extend(self.pickups.iter().flat_map(|p| [p.x, p.y]));
        if let Some(b) = &self.boss {
            floats.extend([b.x, b.y, b.phase_hp]);
            floats.extend(b.parts.iter().map(|p| p.hp));
        }
        let bits: Vec<u32> = floats.iter().map(|v| v.to_bits()).collect();
        bits.hash(&mut h);
        let ids: Vec<u32> = self.enemies.iter().map(|e| e.id).collect();
        (self.state, self.state_ticks, self.world_ticks, self.sector).hash(&mut h);
        (self.score, self.credits, self.lives, self.player.hull).hash(&mut h);
        (
            self.chain.count,
            self.chain.best,
            self.megablast.stocks,
            ids,
        )
            .hash(&mut h);
        (
            self.loadout.cannon_tier,
            self.loadout.drones_owned,
            self.rng,
        )
            .hash(&mut h);
        (
            self.pickups.len(),
            self.enemy_bullets.len(),
            self.beams.len(),
        )
            .hash(&mut h);
        h.finish()
    }

    /// Uniform in [0.2, 0.8] from the sim's PRNG (a pour's `u`, §10.3).
    pub(crate) fn rand_u(&mut self) -> f32 {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        0.2 + 0.6 * ((z >> 40) as f32 / (1u64 << 24) as f32)
    }

    /// True on the tick a button goes down.
    fn pressed(&self, input: &Input, b: fn(&Input) -> bool) -> bool {
        b(input) && !b(&self.prev_input)
    }

    pub(crate) fn next_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    /// Changes state, emitting `StateChanged` and masking held buttons.
    pub(crate) fn set_state(&mut self, to: GameState) {
        if self.state == to {
            return;
        }
        let from = self.state;
        self.state = to;
        self.state_ticks = 0;
        self.mask_buttons();
        self.events.push(GameEvent::StateChanged { from, to });
    }

    /// Treats every button as held until it is released (§1).
    pub(crate) fn mask_buttons(&mut self) {
        self.prev_input = Input::ALL_HELD;
        self.mask_input = true;
        self.repeat = [0; 4];
    }

    /// Keeps derived loadout state (drones, Megablast capacity) in step
    /// with the owned levels.
    pub(crate) fn sync_loadout(&mut self) {
        let n = self.loadout.drones_owned as usize;
        let (x, y) = (self.player.x, self.player.y);
        self.drones.resize_with(n, || Drone::new(x, y));
        self.megablast.capacity = 1 + self.loadout.capacitor_lv;
        self.megablast.stocks = self.megablast.stocks.min(self.megablast.capacity);
        self.megablast.full = self.megablast.stocks >= self.megablast.capacity;
    }

    /// Advance the simulation by one fixed timestep.
    pub fn tick(&mut self, input: &Input, dt: f32) {
        self.state_ticks = self.state_ticks.saturating_add(1);
        if self.tick_attract_clock(input) {
            return;
        }
        self.update_repeat(input);
        let pause = self.pressed(input, |i| i.pause);
        if self.state.in_sector() && self.pressed(input, |i| i.megablast) {
            self.megablast_latch = true;
        }
        match self.state {
            GameState::SectorIntro | GameState::Playing(_) if self.resume_freeze > 0 => {
                self.resume_freeze -= 1;
                self.state_ticks -= 1;
            }
            GameState::SectorIntro | GameState::Playing(_) if pause => self.pause(),
            GameState::SectorIntro | GameState::Playing(_) if self.hitstop > 0 => {
                self.hitstop -= 1;
                self.state_ticks -= 1;
            }
            GameState::SectorIntro | GameState::Playing(_) => {
                self.tick_playing(input, dt);
                self.tick_intro_timer();
            }
            // Fire is also Confirm: a player still firing at the boss must
            // not dismiss the final tally on the frame it appears (§12).
            GameState::Victory if self.state_ticks < flow::CLEAR_SKIP_TICKS => {}
            GameState::Title | GameState::Attract | GameState::Paused | GameState::Victory => {
                self.tick_menu(input)
            }
            GameState::SectorClear => self.tick_sector_clear(input),
            GameState::Shop => self.tick_shop(input),
            GameState::GameOver => self.tick_game_over(input),
        }
        if std::mem::take(&mut self.mask_input) {
            return;
        }
        self.prev_input = *input;
    }

    fn tick_playing(&mut self, input: &Input, dt: f32) {
        self.world_ticks += 1;
        let scroll_dy = self.advance_scroll(dt);

        if input.fire != self.player.firing {
            self.player.firing = input.fire;
            self.events
                .push(GameEvent::FiringChanged { on: input.fire });
        }
        self.player.update(input, dt, &mut self.events);
        self.tick_respawn();
        if let Some((_, t)) = &mut self.hint {
            *t -= 1;
            if *t == 0 {
                self.hint = None;
            }
        }
        let fired_megablast = std::mem::take(&mut self.megablast_latch)
            && self.state.is_playing()
            && self.try_megablast();
        let fire = input.fire && self.player.alive;
        let (px, py, focus) = (self.player.x, self.player.y, self.player.focus);
        weapons::update_drones(&mut self.drones, px, py, focus, dt);
        weapons::update(
            &mut self.loadout,
            &self.drones,
            &mut self.player_shots,
            (px, py),
            focus,
            fire,
            &mut self.events,
        );
        weapons::advance_shots(&mut self.player_shots, dt);
        self.player_shots
            .retain(|s| inside(s.x, s.y, SHOT_CULL_MARGIN));

        let target = (self.player.x, self.player.y);
        // Enemy fire, telegraphs and boss clocks freeze under a shockwave.
        let frozen = self.megablast.shockwave.is_some();
        let mut world = enemies::World {
            emitter: patterns::Emitter {
                bullets: &mut self.enemy_bullets,
                telemetry: &mut self.telemetry,
                player: target,
            },
            events: &mut self.events,
            scroll_dy,
            fire_frozen: frozen,
        };
        enemies::update(&mut self.enemies, &mut world, dt);
        self.cull_enemies();
        let defeated = self.state == GameState::Playing(PlayPhase::BossDefeated);
        self.tick_boss(frozen);
        enemies::advance_bullets(&mut self.enemy_bullets, dt);
        if !frozen {
            self.tick_beams();
            self.tick_heavies();
        }
        self.enemy_bullets
            .retain(|b| inside(b.x, b.y, BULLET_CULL_MARGIN + b.radius) && b.age < BULLET_LIFETIME);
        self.advance_pickups(dt);

        self.tick_scheduler();

        if !fired_megablast {
            self.tick_shockwave();
        }
        if !defeated {
            self.resolve_collisions();
        }
        self.collect_pickups();
        self.tick_chain();
        self.rebuild_telegraph_prims();
        self.tick_boss_rules();
        self.check_boss_defeated();
        self.tick_boss_defeated();
        self.check_extends();
        self.raise_high_score();
    }

    /// Removes enemies that left the field after entering it, or never
    /// entered within `ENEMY_ENTRY_LIMIT` ticks (§7.3 rule 4).
    fn cull_enemies(&mut self) {
        let mut escaped = Vec::new();
        self.enemies.retain(|e| {
            let gone = (e.entered && !inside(e.x, e.y, ENEMY_CULL_MARGIN))
                || e.leaving == enemies::Leaving::Retract(0)
                || (!e.entered && e.age > ENEMY_ENTRY_LIMIT);
            if gone {
                escaped.push((e.id, e.kind));
            }
            !gone
        });
        for (id, kind) in escaped {
            self.events.push(GameEvent::EnemyEscaped { id, kind });
        }
    }

    /// Clears everything a sector leaves behind and rewinds the scroll
    /// (§9.1: fixes the v1 level-2 spawn-all bug).
    pub(crate) fn reset_arena(&mut self) {
        self.scroll_y = 0.0;
        self.enemies.clear();
        self.enemy_bullets.clear();
        self.beams.clear();
        self.beam_active.clear();
        self.player_shots.clear();
        self.pickups.clear();
        self.edge_warnings.clear();
        self.collect_line_y = None;
        self.boss = None;
        self.chain = Chain {
            best: 0,
            ..Chain::default()
        };
    }

    fn resolve_collisions(&mut self) {
        self.resolve_shots();
        self.resolve_bullet_hits();
        self.resolve_contact();
    }

    /// Each shot hits the nearest overlapping enemy body, boss core or part,
    /// ties broken by the lowest id; shots pass through hull capsules (§3).
    fn resolve_shots(&mut self) {
        let mut si = 0;
        while si < self.player_shots.len() {
            let s = self.player_shots[si];
            let mut best: Option<(f32, u32, Target)> = None;
            let mut consider = |x: f32, y: f32, r: f32, id: u32, t: Target| {
                let d = (x - s.x).hypot(y - s.y);
                if d <= r + s.radius && best.is_none_or(|(bd, bid, _)| (d, id) < (bd, bid)) {
                    best = Some((d, id, t));
                }
            };
            for (i, e) in self.enemies.iter().enumerate() {
                consider(e.x, e.y, e.radius, e.id, Target::Enemy(i));
            }
            if let Some(b) = &self.boss {
                consider(b.x, b.y, b.radius, BOSS_CORE_ID, Target::BossCore);
                for p in b.parts.iter().filter(|p| p.alive) {
                    let id = BOSS_CORE_ID + 1 + p.id as u32;
                    consider(p.x, p.y, p.radius, id, Target::Part(p.id));
                }
            }
            let Some((_, _, target)) = best else {
                si += 1;
                continue;
            };
            self.player_shots.remove(si);
            match target {
                Target::Enemy(i) => self.damage_enemy(i, s.damage),
                Target::BossCore | Target::Part(_) => self.damage_boss(target, s.damage),
            }
        }
    }

    /// Shot damage to a boss collider.
    fn damage_boss(&mut self, target: Target, dmg: f32) {
        let tick = self.world_ticks;
        let Some(boss) = &mut self.boss else { return };
        let (part, x, y) = match target {
            Target::Part(id) => {
                let Some(p) = boss.parts.iter_mut().find(|p| p.id == id) else {
                    return;
                };
                p.hp -= dmg;
                p.hit_flash = 4;
                (Some(id), p.x, p.y)
            }
            _ => {
                if boss.invulnerable {
                    return;
                }
                boss.phase_hp -= dmg;
                boss.hit_flash = 4;
                (None, boss.x, boss.y)
            }
        };
        let kind = boss.kind;
        self.chain_refresh();
        self.add_charge(dmg * scoring::BOSS_DAMAGE_CHARGE);
        if tick.is_multiple_of(6) {
            self.events.push(GameEvent::BossDamaged {
                boss: kind,
                part,
                x,
                y,
            });
        }
    }

    fn damage_enemy(&mut self, i: usize, dmg: f32) {
        let e = &mut self.enemies[i];
        e.hp -= dmg;
        e.hit_flash = 4;
        if e.hp > 0.0 {
            let quiet = e
                .last_damaged
                .is_some_and(|t| e.age < t + enemies::DAMAGED_EVENT_TICKS);
            if !quiet {
                e.last_damaged = Some(e.age);
                let (id, kind, x, y) = (e.id, e.kind, e.x, e.y);
                self.events.push(GameEvent::EnemyDamaged { id, kind, x, y });
            }
            return;
        }
        let e = self.enemies.remove(i);
        self.kill_enemy(e, KillCause::Shot);
    }

    /// Score, chain, charge and chips for a dead enemy (§5, §6, §7.1).
    pub(crate) fn kill_enemy(&mut self, e: Enemy, cause: KillCause) {
        let st = enemies::stats(e.kind);
        if e.leaving != enemies::Leaving::No {
            // Leftovers sent away by a gate are worth nothing (§9.1).
            self.events.push(GameEvent::EnemyDied {
                id: e.id,
                kind: e.kind,
                x: e.x,
                y: e.y,
                credit_value: 0,
                score: 0,
                cause,
                facing: e.facing,
            });
            return;
        }
        self.stats.kills += 1;
        self.chain_add(1);
        let score = self.add_score_mult(st.score);
        if cause == KillCause::Shot {
            self.add_charge(st.charge);
        }
        self.events.push(GameEvent::EnemyDied {
            id: e.id,
            kind: e.kind,
            x: e.x,
            y: e.y,
            credit_value: st.credits,
            score,
            cause,
            facing: e.facing,
        });
        self.drop_chips(e.x, e.y, st.credits);
    }

    fn check_boss_defeated(&mut self) {
        if self.state == GameState::Playing(PlayPhase::BossDefeated) {
            return;
        }
        let Some(boss) = &mut self.boss else { return };
        let overload_pending = boss.kind == levels::BossKind::Megalith && !boss.overload_done;
        if boss.phase_hp > 0.0
            || boss.phase < boss.phase_count
            || boss.retreating
            || overload_pending
        {
            return;
        }
        boss.phase_hp = 0.0;
        boss.invulnerable = true;
        boss.telegraph = None;
        let (kind, x, y) = (boss.kind, boss.x, boss.y);
        let time_s = boss.fight_ticks as f32 / 120.0;
        self.add_score(boss::defeat_score(kind));
        if !kind.is_midboss() {
            self.stats.boss_time_s = Some(time_s);
        }
        self.add_hitstop(boss::defeat_hitstop(kind));
        self.events.push(GameEvent::BossDefeated {
            boss: kind,
            x,
            y,
            time_s,
        });
        let cause = if kind.is_midboss() {
            CancelCause::MidBossDefeat
        } else {
            CancelCause::BossDefeat
        };
        self.auto_cancel(cause);
        self.drop_chips(x, y, boss_bounty(kind));
        self.set_state(GameState::Playing(PlayPhase::BossDefeated));
    }

    /// The explosion chain plus 1 s, and until every pickup is collected
    /// (§6.2 vacuum), then the sector is cleared.
    fn tick_boss_defeated(&mut self) {
        if self.state != GameState::Playing(PlayPhase::BossDefeated) {
            return;
        }
        let Some(boss) = &mut self.boss else { return };
        let chain = defeat_chain_ticks(boss.kind);
        boss.defeat_progress = (self.state_ticks as f32 / chain as f32).min(1.0);
        // The explosion chain: 6 blasts spread over it.
        let every = (chain / DEFEAT_BLASTS).max(1);
        if !boss.retreating
            && chain > 0
            && self.state_ticks < chain
            && self.state_ticks.is_multiple_of(every)
        {
            let i = (self.state_ticks / every) as f32;
            let (x, y) = (
                boss.x + 40.0 * (i * 2.4).sin(),
                boss.y + 30.0 * (i * 1.7).cos(),
            );
            let size = if i as u32 == DEFEAT_BLASTS - 1 {
                2.0
            } else {
                1.0
            };
            self.events.push(GameEvent::BossExplosion { x, y, size });
        }
        // A mid-boss ends once its bounty is vacuumed or it has escaped
        // off the top (§6.2, §10.1).
        if boss.kind.is_midboss() {
            let gone = !boss.retreating || boss.y < -boss.radius * 3.0;
            if self.state_ticks >= chain && gone && self.pickups.is_empty() {
                self.end_midboss();
            }
            return;
        }
        if self.state_ticks >= chain + DEFEAT_LINGER_TICKS && self.pickups.is_empty() {
            self.clear_sector();
        }
    }
}

/// What a player shot hit.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    Enemy(usize),
    BossCore,
    Part(PartId),
}

/// Tie-break ids of boss colliders: after every enemy id.
pub(crate) const BOSS_CORE_ID: u32 = u32::MAX - 16;

/// Inside the playfield grown by `margin` on every side.
fn inside(x: f32, y: f32, margin: f32) -> bool {
    (-margin..=PLAYFIELD_WIDTH + margin).contains(&x)
        && (-margin..=PLAYFIELD_HEIGHT + margin).contains(&y)
}

/// Credits a boss drops when defeated (§6.1).
fn boss_bounty(kind: levels::BossKind) -> u32 {
    use levels::BossKind::*;
    match kind {
        Sentinel => 150,
        SentinelMk2 => 200,
        Warden => 300,
        Crucible => 450,
        Megalith => 600,
    }
}

/// Length of a boss's explosion chain in ticks (§10).
/// Blasts in a defeat explosion chain (§10.2).
const DEFEAT_BLASTS: u32 = 6;

fn defeat_chain_ticks(kind: levels::BossKind) -> u32 {
    use levels::BossKind::*;
    match kind {
        Sentinel | SentinelMk2 => 0,
        Warden => 300,
        Crucible => 360,
        Megalith => 480,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scripted_input(tick: usize) -> Input {
        Input {
            up: tick % 40 < 20,
            down: tick % 40 >= 20,
            fire: true,
            confirm: tick == 1,
            ..Default::default()
        }
    }

    fn run_script(ticks: usize, seed: u64) -> Game {
        let mut game = Game::with_seed(seed);
        for tick in 0..ticks {
            game.tick(&scripted_input(tick), crate::FIXED_DT);
        }
        game
    }

    fn fingerprint(g: &Game) -> String {
        format!(
            "{:?} {} {} {} {} {:?} {:?}",
            g.state,
            g.score,
            g.credits,
            g.scroll_y,
            g.player.hull,
            g.enemies
                .iter()
                .map(|e| (e.kind, e.x, e.y))
                .collect::<Vec<_>>(),
            g.pickups.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(),
        )
    }

    #[test]
    fn deterministic_replay_same_input_script_produces_identical_state_twice() {
        let a = run_script(3000, 0xC0FFEE);
        let b = run_script(3000, 0xC0FFEE);
        assert!(a.state.is_playing());
        assert!(a.score > 0);
        assert_eq!(fingerprint(&a), fingerprint(&b));
    }

    /// Ticks idle in a fresh Playing state of `game`.
    fn idle(game: &mut Game, ticks: u32) {
        for _ in 0..ticks {
            game.tick(&Input::default(), crate::FIXED_DT);
        }
    }

    #[test]
    fn level_2_spawns_nothing_on_its_first_tick() {
        let mut g = Game::with_seed(1);
        g.scroll_y = 5000.0;
        g.enemies.push(enemies::spawn(
            1,
            levels::EnemyKind::Mote,
            300.0,
            300.0,
            0.0,
            0.0,
        ));
        g.state = GameState::Shop;
        g.start_sector(2);
        assert_eq!((g.sector, g.scroll_y), (2, 0.0));
        assert!(g.enemies.is_empty());
        idle(&mut g, 1);
        assert!(g.enemies.is_empty(), "level 2 must not spawn on tick 1");
    }

    #[test]
    fn nothing_outlives_the_margins_after_60_s_with_side_shots() {
        let mut g = Game::with_seed(1);
        g.state = GameState::Playing(PlayPhase::Waves);
        g.loadout.wing_lv = 1;
        g.loadout.tail_lv = 1;
        g.player.invuln = u16::MAX;
        let fire = Input {
            fire: true,
            ..Input::default()
        };
        for _ in 0..60 * 120 {
            g.tick(&fire, crate::FIXED_DT);
        }
        assert!(g
            .player_shots
            .iter()
            .all(|s| inside(s.x, s.y, SHOT_CULL_MARGIN + 16.0)));
        assert!(g
            .enemies
            .iter()
            .all(|e| inside(e.x, e.y, ENEMY_CULL_MARGIN + 8.0)));
        assert!(g.player_shots.len() < 256);
    }

    #[test]
    fn a_boss_drop_is_collected_before_the_shop() {
        let mut g = Game::with_seed(1);
        g.state = GameState::Playing(PlayPhase::Boss);
        let mut b = warden::new_warden();
        (b.y, b.phase, b.phase_hp) = (150.0, 2, 0.0);
        g.boss = Some(b);
        g.player.invuln = u16::MAX;
        let before = g.credits;
        let mut ticks = 0;
        while g.state != GameState::Shop {
            idle(&mut g, 1);
            ticks += 1;
            assert!(ticks < 2000, "BossDefeated never ended");
        }
        assert_eq!(g.credits - before, 300, "the Warden bounty is vacuumed");
        assert!(g.pickups.is_empty());
        assert!(ticks >= 300 + 120);
    }

    #[test]
    fn the_final_death_does_not_respawn() {
        let mut g = Game::with_seed(1);
        g.state = GameState::Playing(PlayPhase::Waves);
        g.lives = 1;
        g.player.hull = 1;
        g.hit_player();
        assert_eq!(g.state, GameState::GameOver);
        assert!(!g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::PlayerRespawned { .. })));
    }

    #[test]
    fn input_bits_round_trip() {
        for bits in [0u16, 1, 0x155, 0x3FF] {
            assert_eq!(Input::from_bits(bits).to_bits(), bits);
        }
        assert_eq!(Input::ALL_HELD.to_bits(), 0x3FF);
    }
}
