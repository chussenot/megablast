//! `Game`: top-level simulation state, the fixed-tick `tick()` entry point
//! and the state machine (GAMEPLAY_DESIGN.md §12). No wgpu/winit/IO types
//! anywhere under `src/game/`: headless-testable and deterministic.
//!
//! Every `pub` field here and on the structs it owns is the frozen
//! render/audio contract of §14 (see docs/CONTRACT.md).

pub mod boss;
pub mod bullets;
pub mod enemies;
pub mod megablast;
pub mod menu;
pub mod pickups;
pub mod player;
pub mod shop;
pub mod tally;
pub mod telegraph;
pub mod telemetry;
pub mod waves;
pub mod weapons;

mod collide;

use crate::events::{GameEvent, KillCause};
use crate::levels::{self, Edge, Pace};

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

const CONTACT_DAMAGE: f32 = 25.0;
/// Shots are culled outside [−16, 616]×[−16, 816] (§3).
const SHOT_CULL_MARGIN: f32 = 16.0;
/// Bullets are culled 24 px + r outside the field, or after 12 s (§8 rule 8).
const BULLET_CULL_MARGIN: f32 = 24.0;
const BULLET_LIFETIME: u16 = 12 * 120;
/// Enemies are culled 48 px outside after entering, or 12 s without
/// entering (§7.3 rule 4).
const ENEMY_CULL_MARGIN: f32 = 48.0;
const ENEMY_ENTRY_LIMIT: u32 = 12 * 120;
/// Chips are lost below this y (§6.2).
const PICKUP_LOST_Y: f32 = 820.0;
/// Vacuum homing speed (§6.2).
const VACUUM_SPEED: f32 = 900.0;
/// BossDefeated lingers this long after the explosion chain.
const DEFEAT_LINGER_TICKS: u32 = 120;
const BULLET_DAMAGE: f32 = 10.0;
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

    prev_input: Input,
    resume_state: GameState,
    scheduler: waves::Scheduler,
    next_id: u32,
    pub(crate) shop_state: shop::ShopState,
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
        let script = levels::level(1).expect("level 1 exists");
        Self {
            events: Vec::new(),
            state: GameState::Title,
            state_ticks: 0,
            world_ticks: 0,
            sector: 1,
            sector_name: "HALO DRIFT",
            scroll_y: 0.0,
            scroll_speed: script.scroll_speed,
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
            prev_input: Input::ALL_HELD,
            resume_state: GameState::Title,
            scheduler: waves::Scheduler::new(script),
            next_id: 1,
            shop_state: shop::ShopState::default(),
        }
    }

    /// True on the tick a button goes down.
    fn pressed(&self, input: &Input, b: fn(&Input) -> bool) -> bool {
        b(input) && !b(&self.prev_input)
    }

    fn next_id(&mut self) -> u32 {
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
        self.prev_input = Input::ALL_HELD;
        self.events.push(GameEvent::StateChanged { from, to });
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
        let pause = self.pressed(input, |i| i.pause);
        match self.state {
            GameState::Title | GameState::Attract => self.tick_title(input),
            GameState::Playing(_) | GameState::SectorIntro if pause => {
                self.resume_state = self.state;
                self.set_state(GameState::Paused);
                self.events.push(GameEvent::Paused);
            }
            GameState::Playing(_) | GameState::SectorIntro => self.tick_playing(input, dt),
            GameState::Paused if pause => {
                let to = self.resume_state;
                self.set_state(to);
                self.events.push(GameEvent::Resumed);
            }
            GameState::Paused => {}
            GameState::Shop => self.tick_shop(input),
            GameState::SectorClear | GameState::GameOver | GameState::Victory => {}
        }
        // A state change masks the buttons for the new state.
        if self.state_ticks > 0 {
            self.prev_input = *input;
        }
    }

    fn tick_title(&mut self, input: &Input) {
        if self.pressed(input, |i| i.confirm) || self.pressed(input, |i| i.fire) {
            self.menu = None;
            self.events.push(GameEvent::RunStarted { seed: self.seed });
            self.events.push(GameEvent::SectorStarted {
                sector: self.sector,
            });
            self.set_state(GameState::Playing(PlayPhase::Waves));
        }
    }

    fn tick_playing(&mut self, input: &Input, dt: f32) {
        self.world_ticks += 1;
        let scroll_dy = self.scroll_speed * dt;
        self.scroll_y += scroll_dy;
        self.bg_scroll_y += scroll_dy;

        if input.fire != self.player.firing {
            self.player.firing = input.fire;
            self.events
                .push(GameEvent::FiringChanged { on: input.fire });
        }
        self.player.update(input, dt);
        weapons::update(
            &mut self.loadout,
            &mut self.player_shots,
            self.player.x,
            self.player.y,
            input.fire,
            dt,
            &mut self.events,
        );
        weapons::advance_shots(&mut self.player_shots, dt);
        self.player_shots
            .retain(|s| inside(s.x, s.y, SHOT_CULL_MARGIN));

        let target = (self.player.x, self.player.y);
        enemies::update(
            &mut self.enemies,
            &mut self.enemy_bullets,
            scroll_dy,
            target.0,
            target.1,
            dt,
            &mut self.events,
        );
        self.cull_enemies();
        let defeated = self.state == GameState::Playing(PlayPhase::BossDefeated);
        if let Some(boss) = self.boss.as_mut().filter(|_| !defeated) {
            boss.legacy_update(&mut self.enemy_bullets, target, &mut self.events);
        }
        enemies::advance_bullets(&mut self.enemy_bullets, dt);
        self.enemy_bullets
            .retain(|b| inside(b.x, b.y, BULLET_CULL_MARGIN + b.radius) && b.age < BULLET_LIFETIME);
        self.advance_pickups(dt);

        for (kind, x, y) in self.scheduler.due(self.scroll_y) {
            let id = self.next_id();
            self.enemies
                .push(enemies::spawn(id, kind, x, y, target.0, target.1));
            self.events.push(GameEvent::EnemySpawned {
                id,
                kind,
                x,
                y,
                edge: Edge::Top,
            });
        }
        if self.boss.is_none()
            && self.state == GameState::Playing(PlayPhase::Waves)
            && self.scroll_y >= self.scheduler.script.boss_trigger
        {
            let kind = self.scheduler.script.boss;
            self.boss = Some(Boss::legacy(kind));
            self.events.push(GameEvent::BossWarning { boss: kind });
            self.events.push(GameEvent::BossEngaged { boss: kind });
            self.set_state(GameState::Playing(PlayPhase::Boss));
        }

        if !defeated {
            self.resolve_collisions();
        }
        self.collect_pickups();
        self.check_boss_defeated();
        self.tick_boss_defeated();
    }

    /// Removes enemies that left the field after entering it, or never
    /// entered within `ENEMY_ENTRY_LIMIT` ticks (§7.3 rule 4).
    fn cull_enemies(&mut self) {
        let mut escaped = Vec::new();
        self.enemies.retain(|e| {
            let gone = (e.entered && !inside(e.x, e.y, ENEMY_CULL_MARGIN))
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

    /// Chips fall; during a vacuum every pickup homes on the ship.
    fn advance_pickups(&mut self, dt: f32) {
        let vacuum = self.state == GameState::Playing(PlayPhase::BossDefeated);
        let (px, py) = (self.player.x, self.player.y);
        for p in &mut self.pickups {
            p.prev_x = p.x;
            p.prev_y = p.y;
            p.age = p.age.saturating_add(1);
            if vacuum {
                p.homing = true;
                let (dx, dy) = (px - p.x, py - p.y);
                let d = dx.hypot(dy).max(f32::EPSILON);
                p.vx = VACUUM_SPEED * dx / d;
                p.vy = VACUUM_SPEED * dy / d;
                let step = (VACUUM_SPEED * dt).min(d);
                p.x += dx / d * step;
                p.y += dy / d * step;
            } else {
                p.x += p.vx * dt;
                p.y += p.vy * dt;
            }
        }
        self.pickups.retain(|p| p.y <= PICKUP_LOST_Y);
    }

    fn tick_shop(&mut self, input: &Input) {
        if self.shop.is_none() {
            self.shop = Some(ShopView {
                items: Vec::new(),
                cursor: 0,
                sell_hold: 0.0,
                lockout_ticks: 0,
            });
        }
        let slots = shop::LAUNCH + 1;
        let mut cursor = self.shop.as_ref().map_or(0, |s| s.cursor);
        let moved = if self.pressed(input, |i| i.up) {
            cursor = (cursor + slots - 1) % slots;
            true
        } else if self.pressed(input, |i| i.down) {
            cursor = (cursor + 1) % slots;
            true
        } else {
            false
        };
        if moved {
            self.events.push(GameEvent::MenuMoved {
                menu: MenuKind::Shop,
                index: cursor,
            });
        }
        if self.pressed(input, |i| i.confirm) {
            if cursor == shop::LAUNCH {
                self.launch();
                return;
            }
            let _ = self.shop_buy(Item::ALL[cursor as usize]);
        } else if self.pressed(input, |i| i.back) && cursor != shop::LAUNCH {
            self.shop_sell(Item::ALL[cursor as usize]);
        }
        let items = self.shop_items();
        if let Some(view) = &mut self.shop {
            view.cursor = cursor;
            view.items = items;
        }
    }

    /// Clears everything a sector leaves behind and rewinds the scroll
    /// (§9.1: fixes the v1 level-2 spawn-all bug).
    fn reset_arena(&mut self) {
        self.scroll_y = 0.0;
        self.enemies.clear();
        self.enemy_bullets.clear();
        self.beams.clear();
        self.player_shots.clear();
        self.pickups.clear();
        self.edge_warnings.clear();
        self.boss = None;
        self.chain = Chain {
            best: 0,
            ..Chain::default()
        };
    }

    /// LAUNCH: the next sector, or Victory after the last.
    fn launch(&mut self) {
        self.events.push(GameEvent::ShopLaunched);
        self.shop = None;
        self.shop_state.ship_bought_this_visit = false;
        let next = self.sector as usize + 1;
        match levels::level(next) {
            Some(script) => {
                self.sector = next as u8;
                self.sector_name = "FOUNDRY WARD";
                self.scroll_speed = script.scroll_speed;
                self.reset_arena();
                self.scheduler = waves::Scheduler::new(script);
                self.events.push(GameEvent::SectorStarted {
                    sector: self.sector,
                });
                self.set_state(GameState::Playing(PlayPhase::Waves));
            }
            None => {
                self.events.push(GameEvent::Victory { score: self.score });
                self.set_state(GameState::Victory);
            }
        }
    }

    fn resolve_collisions(&mut self) {
        // Player shots vs enemies and the boss.
        for si in (0..self.player_shots.len()).rev() {
            let shot = self.player_shots[si];
            if let Some(i) = self.enemies.iter().position(|e| {
                collide::circle_circle(shot.x, shot.y, shot.radius, e.x, e.y, e.radius)
            }) {
                self.player_shots.remove(si);
                self.damage_enemy(i, shot.damage);
                continue;
            }
            if let Some(boss) = &mut self.boss {
                if collide::circle_circle(shot.x, shot.y, shot.radius, boss.x, boss.y, boss.radius)
                {
                    self.player_shots.remove(si);
                    boss.phase_hp -= shot.damage;
                    boss.hit_flash = 4;
                    if self.world_ticks.is_multiple_of(6) {
                        self.events.push(GameEvent::BossDamaged {
                            boss: boss.kind,
                            part: None,
                            x: boss.x,
                            y: boss.y,
                        });
                    }
                }
            }
        }

        // Enemy bullets vs the player (legacy: a drone soaks one bullet).
        let (px, py) = (self.player.x, self.player.y);
        for bi in (0..self.enemy_bullets.len()).rev() {
            let b = self.enemy_bullets[bi];
            if collide::circle_circle(b.x, b.y, b.radius, px, py, player::PLAYER_RADIUS) {
                self.enemy_bullets.remove(bi);
                if self.loadout.drones_owned > 0 {
                    self.loadout.drones_owned -= 1;
                    self.sync_loadout();
                } else {
                    self.hit_player(BULLET_DAMAGE);
                }
            }
        }

        let contact = self
            .enemies
            .iter()
            .any(|e| collide::circle_circle(e.x, e.y, e.radius, px, py, player::PLAYER_RADIUS))
            || self.boss.as_ref().is_some_and(|b| {
                collide::circle_circle(b.x, b.y, b.radius, px, py, player::PLAYER_RADIUS)
            });
        if contact {
            self.hit_player(CONTACT_DAMAGE);
        }
    }

    fn damage_enemy(&mut self, i: usize, dmg: f32) {
        let e = &mut self.enemies[i];
        e.hp -= dmg;
        e.hit_flash = 4;
        if e.hp > 0.0 {
            let (id, kind, x, y) = (e.id, e.kind, e.x, e.y);
            self.events.push(GameEvent::EnemyDamaged { id, kind, x, y });
            return;
        }
        let e = self.enemies.remove(i);
        let st = enemies::stats(e.kind);
        self.score += st.score;
        self.events.push(GameEvent::EnemyDied {
            id: e.id,
            kind: e.kind,
            x: e.x,
            y: e.y,
            credit_value: st.credits,
            score: st.score,
            cause: KillCause::Shot,
            facing: e.facing,
        });
        self.drop_chips(e.x, e.y, st.credits);
    }

    /// Drops `value` credits as Chip5s and Chip1s.
    fn drop_chips(&mut self, x: f32, y: f32, value: u32) {
        let chips = (0..value / 5)
            .map(|_| (PickupKind::Chip5, 5))
            .chain((0..value % 5).map(|_| (PickupKind::Chip1, 1)))
            .collect::<Vec<_>>();
        let n = chips.len();
        for (i, (kind, v)) in chips.into_iter().enumerate() {
            let id = self.next_id();
            let dx = (i as f32 - (n as f32 - 1.0) / 2.0) * 6.0;
            self.pickups
                .push(Pickup::new(id, kind, x + dx, y, 0.0, 100.0, v));
        }
    }

    fn hit_player(&mut self, dmg: f32) {
        if !self.player.hit(dmg, &mut self.events) {
            return;
        }
        let (x, y) = (self.player.x, self.player.y);
        self.lives = self.lives.saturating_sub(1);
        weapons::downgrade(&mut self.loadout);
        self.events.push(GameEvent::PlayerDied {
            x,
            y,
            lives_left: self.lives,
        });
        self.player.respawn();
        if self.lives > 0 {
            self.events.push(GameEvent::PlayerRespawned {
                x: self.player.x,
                y: self.player.y,
            });
        } else {
            self.events.push(GameEvent::GameOver {
                score: self.score,
                sector: self.sector,
            });
            self.set_state(GameState::GameOver);
        }
    }

    fn collect_pickups(&mut self) {
        let (px, py) = (self.player.x, self.player.y);
        let mut collected = 0;
        self.pickups.retain(|p| {
            let hit =
                collide::circle_circle(p.x, p.y, p.kind.radius(), px, py, player::PLAYER_RADIUS);
            if hit {
                collected += p.value;
            }
            !hit
        });
        if collected > 0 {
            self.credits += collected;
            self.events.push(GameEvent::CreditCollected {
                value: collected,
                x: px,
                y: py,
            });
        }
    }

    fn check_boss_defeated(&mut self) {
        if self.state == GameState::Playing(PlayPhase::BossDefeated) {
            return;
        }
        let Some(boss) = &mut self.boss else { return };
        if boss.phase_hp > 0.0 {
            return;
        }
        boss.phase_hp = 0.0;
        boss.invulnerable = true;
        let (kind, x, y) = (boss.kind, boss.x, boss.y);
        self.score += 5000;
        self.events.push(GameEvent::BossDefeated {
            boss: kind,
            x,
            y,
            time_s: 0.0,
        });
        self.enemy_bullets.clear();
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
        if self.state_ticks >= chain + DEFEAT_LINGER_TICKS && self.pickups.is_empty() {
            self.boss = None;
            self.events.push(GameEvent::SectorCleared {
                sector: self.sector,
            });
            self.set_state(GameState::Shop);
        }
    }
}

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
            g.player.hp,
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
        g.launch();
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
        g.boss = Some(Boss::legacy(levels::BossKind::Warden));
        g.player.invuln = u16::MAX;
        g.boss.as_mut().unwrap().phase_hp = 0.0;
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
        g.player.hp = 1.0;
        g.hit_player(10.0);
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
