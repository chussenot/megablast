//! `SceneView`: the render-owned mirror of the GAMEPLAY_DESIGN §14 sim ->
//! render contract (plus the §14.2 additions Art asked for), and
//! `SceneView::from_game`, the ONLY place in `src/render` that reads
//! `src/game`, `src/levels` or `src/events` (ART_DIRECTION §7.1, §7.12).
//!
//! Field and variant names follow GD §14 / §14.1 so the adapter stays a
//! field-by-field copy once the new sim lands. Until then `from_game` maps
//! the v1 `Game` onto these types and leaves everything v1 lacks at its
//! `Default`; the dependent visual is then simply skipped. Hand-built
//! scenes (`super::scenes`) fill every field directly.

use crate::events::GameEvent as V1Event;
use crate::game::{Game, GameState as V1State};
use crate::levels::EnemyKind as V1Kind;

/// Top-level state (GD §12), flattened: the Playing sub-states the
/// renderer cares about are their own variants.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ViewState {
    #[default]
    Title,
    Attract,
    SectorIntro,
    Playing,
    BossWarning,
    Boss,
    BossDefeated,
    Paused,
    SectorClear,
    Shop,
    GameOver,
    Victory,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EffectsLevel {
    #[default]
    Full,
    Reduced,
}

impl EffectsLevel {
    /// `MEGABLAST_REDUCE_MOTION=1` forces REDUCED (ART §4.5).
    pub fn from_env() -> Self {
        match std::env::var("MEGABLAST_REDUCE_MOTION").as_deref() {
            Ok("1") => Self::Reduced,
            _ => Self::Full,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvulnCause {
    Hit,
    Respawn,
    Megablast,
    Intro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyKind {
    Mote,
    Skiff,
    Lancer,
    Riser,
    Loom,
    Bastion,
    Bulwark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BulletKind {
    Pellet,
    Needle,
    Orb,
    Heavy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weapon {
    Cannon,
    Wing,
    Tail,
    Drone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickupKind {
    Chip1,
    Chip5,
    Shard,
    PowerCore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossKind {
    Sentinel,
    SentinelMk2,
    Warden,
    Crucible,
    Megalith,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    Focus,
    Megablast,
    Graze,
    CollectLine,
    RearWarning,
    PowerCore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Top,
    Left,
    Right,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TelegraphShape {
    AimLine {
        angle: f32,
    },
    Fan {
        angle: f32,
        step: f32,
        count: u8,
    },
    Ring {
        count: u8,
        angle0: f32,
    },
    Gap {
        x: f32,
        w: f32,
    },
    Beam {
        x0: f32,
        y0: f32,
        angle: f32,
        w: f32,
    },
    Rows {
        x0: f32,
        pitch: f32,
        count: u8,
        zig: bool,
    },
    Glow,
    Flash,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Telegraph {
    pub ticks: u32,
    pub duration: u32,
    pub shape: TelegraphShape,
}

impl Telegraph {
    /// 0 at the start of the telegraph, 1 when it fires.
    pub fn progress(&self) -> f32 {
        (self.ticks as f32 / self.duration.max(1) as f32).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimKind {
    Line,
    Tick,
    Bracket,
    Arc,
}

/// GD §14.2 #8: pattern telegraph geometry in world coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TelegraphPrim {
    pub kind: PrimKind,
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub progress: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerView {
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub alive: bool,
    pub focus: bool,
    pub firing: bool,
    pub fly_in: bool,
    pub hull: u8,
    pub max_hull: u8,
    pub invuln: u32,
    pub invuln_cause: Option<InvulnCause>,
    pub core_radius: f32,
    pub bank_ticks: i8,
}

impl Default for PlayerView {
    fn default() -> Self {
        Self {
            x: 300.0,
            y: 700.0,
            prev_x: 300.0,
            prev_y: 700.0,
            alive: true,
            focus: false,
            firing: false,
            fly_in: false,
            hull: 3,
            max_hull: 3,
            invuln: 0,
            invuln_cause: None,
            core_radius: 3.0,
            bank_ticks: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LoadoutView {
    pub cannon_tier: u8,
    pub wing_lv: u8,
    pub tail_lv: u8,
    pub magnet_lv: u8,
    pub capacitor_lv: u8,
    pub drones_owned: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DroneView {
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub integrity: u8,
    pub max_integrity: u8,
    pub wrecked: bool,
    pub shielding: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shockwave {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub prev_radius: f32,
    pub ticks: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MegablastView {
    pub meter: f32,
    pub stock_cost: f32,
    pub stocks: u8,
    pub capacity: u8,
    pub full: bool,
    pub shockwave: Option<Shockwave>,
}

impl Default for MegablastView {
    fn default() -> Self {
        Self {
            meter: 0.0,
            stock_cost: 1000.0,
            stocks: 0,
            capacity: 1,
            full: false,
            shockwave: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ChainView {
    pub count: u32,
    pub multiplier: u32,
    pub timer: u32,
    pub window: u32,
    pub best: u32,
    pub frozen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnemyView {
    pub id: u32,
    pub kind: EnemyKind,
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub radius: f32,
    pub hp: i32,
    pub max_hp: i32,
    /// Radians, 0 = screen-up, clockwise (Bastion barrel, Lancer nose).
    pub facing: f32,
    pub age: u32,
    pub telegraph: Option<Telegraph>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BulletView {
    pub kind: BulletKind,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub radius: f32,
    pub grazed: bool,
    pub age: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeamKind {
    Line,
    Pillar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeamState {
    Telegraph,
    Active,
    Fading,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeamView {
    pub id: u32,
    pub kind: BeamKind,
    pub x0: f32,
    pub y0: f32,
    pub angle: f32,
    pub length: f32,
    pub width: f32,
    pub state: BeamState,
    pub ticks: u32,
    pub duration: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShotView {
    pub weapon: Weapon,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub radius: f32,
    pub focus: bool,
    /// Cannon tier at firing (T1-T2 vs T3-T4 sizes, ART §3.3).
    pub tier: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickupView {
    pub id: u32,
    pub kind: PickupKind,
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub vx: f32,
    pub vy: f32,
    pub value: u32,
    pub homing: bool,
    pub ticks_left: u32,
    pub age: u32,
    pub from: Option<BulletKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    Core,
    Emitter,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartView {
    pub id: u32,
    pub kind: PartKind,
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub radius: f32,
    pub hp: i32,
    pub max_hp: i32,
    pub alive: bool,
    pub telegraph: Option<Telegraph>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BossView {
    pub kind: BossKind,
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub phase: u8,
    pub phase_count: u8,
    pub phase_hp: i32,
    pub phase_max_hp: i32,
    pub invulnerable: bool,
    pub overload: Option<u16>,
    pub telegraph: Option<Telegraph>,
    pub timeout_ticks_left: u32,
    pub parts: Vec<PartView>,
    pub entrance_progress: f32,
    pub defeat_progress: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeWarning {
    pub edge: Edge,
    pub offset: f32,
    pub ticks_left: u32,
    pub duration: u32,
    pub kind: EnemyKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    Title,
    Pause,
    GameOver,
    Victory,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MenuView {
    pub kind: MenuKind,
    pub items: Vec<String>,
    pub cursor: usize,
    pub confirm_prompt: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TallyView {
    pub lines: Vec<(String, u64, u64)>,
    pub revealed: usize,
    pub rank: Option<char>,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemView {
    pub name: String,
    pub desc: String,
    pub level: u8,
    pub max_level: u8,
    pub price: Option<u32>,
    pub affordable: bool,
    pub owned: bool,
    pub sell_value: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShopView {
    pub items: Vec<ItemView>,
    pub cursor: usize,
    pub sell_hold: f32,
}

/// Everything one frame draws (GD §14 field names).
#[derive(Debug, Clone, PartialEq)]
pub struct SceneView {
    pub state: ViewState,
    pub state_ticks: u32,
    pub world_ticks: u64,
    pub sector: u8,
    pub sector_name: String,
    pub scroll_y: f32,
    pub scroll_speed: f32,
    pub bg_scroll_y: f32,
    pub hitstop: u8,
    pub score: u64,
    pub high_score: u64,
    pub credits: u32,
    pub lives: u8,
    pub hint: Option<(Hint, u32)>,
    pub collect_line_y: Option<f32>,
    pub edge_warnings: Vec<EdgeWarning>,
    pub menu: Option<MenuView>,
    pub tally: Option<TallyView>,
    pub shop: Option<ShopView>,
    pub seed: u64,
    pub attract: bool,
    pub player: PlayerView,
    pub loadout: LoadoutView,
    pub drones: Vec<DroneView>,
    pub megablast: MegablastView,
    pub chain: ChainView,
    pub enemies: Vec<EnemyView>,
    pub enemy_bullets: Vec<BulletView>,
    pub beams: Vec<BeamView>,
    pub player_shots: Vec<ShotView>,
    pub pickups: Vec<PickupView>,
    pub boss: Option<BossView>,
    pub telegraph_prims: Vec<TelegraphPrim>,
}

impl Default for SceneView {
    fn default() -> Self {
        Self {
            state: ViewState::Playing,
            state_ticks: 0,
            world_ticks: 0,
            sector: 1,
            sector_name: "HALO DRIFT".into(),
            scroll_y: 0.0,
            scroll_speed: 60.0,
            bg_scroll_y: 0.0,
            hitstop: 0,
            score: 0,
            high_score: 0,
            credits: 0,
            lives: 3,
            hint: None,
            collect_line_y: None,
            edge_warnings: Vec::new(),
            menu: None,
            tally: None,
            shop: None,
            seed: 0,
            attract: false,
            player: PlayerView::default(),
            loadout: LoadoutView {
                cannon_tier: 1,
                ..Default::default()
            },
            drones: Vec::new(),
            megablast: MegablastView::default(),
            chain: ChainView::default(),
            enemies: Vec::new(),
            enemy_bullets: Vec::new(),
            beams: Vec::new(),
            player_shots: Vec::new(),
            pickups: Vec::new(),
            boss: None,
            telegraph_prims: Vec::new(),
        }
    }
}

/// The GD §14.1 events the renderer reacts to (same names; payloads cut
/// to what render reads). Stamped with `world_ticks` as
/// `(u64, SceneEvent)` (GD §14.2 #1).
#[derive(Debug, Clone, PartialEq)]
pub enum SceneEvent {
    ShotFired {
        weapon: Weapon,
        x: f32,
        y: f32,
    },
    EnemyDamaged {
        id: u32,
        kind: EnemyKind,
        x: f32,
        y: f32,
    },
    EnemyDied {
        id: u32,
        kind: EnemyKind,
        x: f32,
        y: f32,
        by_megablast: bool,
        facing: f32,
    },
    PlayerHit {
        x: f32,
        y: f32,
        hull_left: u8,
    },
    PlayerDied {
        x: f32,
        y: f32,
    },
    PlayerRespawned {
        x: f32,
        y: f32,
    },
    Graze {
        x: f32,
        y: f32,
    },
    MegablastReady {
        stocks: u8,
    },
    MegablastFired {
        x: f32,
        y: f32,
    },
    BulletsCancelled {
        positions: Vec<(f32, f32, BulletKind)>,
        pays: bool,
    },
    ChainMilestone {
        count: u32,
    },
    ChainBroken {
        count: u32,
    },
    DroneHit {
        idx: u8,
    },
    DroneLost {
        idx: u8,
        x: f32,
        y: f32,
    },
    PowerCoreDropped {
        x: f32,
        y: f32,
    },
    PowerCoreRecovered,
    PowerCoreExpired {
        x: f32,
        y: f32,
    },
    CreditCollected {
        value: u32,
    },
    CollectLineTriggered,
    Extend,
    BossDamaged {
        part: Option<u32>,
        x: f32,
        y: f32,
    },
    BossPartDestroyed {
        part: u32,
        x: f32,
        y: f32,
    },
    BossPhaseChanged {
        phase: u8,
    },
    BossExplosion {
        x: f32,
        y: f32,
        large: bool,
    },
    BossDefeated {
        x: f32,
        y: f32,
    },
    BossEngaged,
    NewHighScore,
    MenuMoved {
        index: usize,
    },
    ShopItemBought,
    ShopItemSold,
    ShopPurchaseFailed {
        reason: String,
    },
    TallyLine,
    TallyDone,
    StateChanged {
        to: ViewState,
    },
    RunStarted,
}

impl SceneView {
    /// Maps the sim onto the render contract. v1 lacks most §14 fields:
    /// they stay at their defaults (see the module doc), and `world_ticks`
    /// is supplied by [`V1Clock`] because v1 has no tick counter.
    pub fn from_game(game: &Game) -> Self {
        let state = match game.state {
            V1State::Menu => ViewState::Title,
            V1State::Playing => ViewState::Playing,
            V1State::Paused => ViewState::Paused,
            V1State::Shop => ViewState::Shop,
            V1State::GameOver => ViewState::GameOver,
            V1State::Victory => ViewState::Victory,
        };
        let p = &game.player;
        let player = PlayerView {
            x: p.x,
            y: p.y,
            prev_x: p.x,
            prev_y: p.y,
            alive: p.lives > 0,
            hull: (p.hp / 34.0).ceil().clamp(0.0, 3.0) as u8,
            invuln: (p.invuln_timer * 120.0) as u32,
            invuln_cause: (p.invuln_timer > 0.0).then_some(InvulnCause::Hit),
            ..Default::default()
        };
        let mut boss = None;
        let mut enemies = Vec::with_capacity(game.enemies.len());
        for (i, e) in game.enemies.iter().enumerate() {
            let kind = match e.kind {
                V1Kind::Popcorn => EnemyKind::Mote,
                V1Kind::Diver => EnemyKind::Lancer,
                V1Kind::Turret => EnemyKind::Bastion,
                V1Kind::Weaver => EnemyKind::Loom,
                V1Kind::Boss => {
                    let max = crate::game::enemies::max_hp(e.kind);
                    boss = Some(BossView {
                        kind: BossKind::Warden,
                        x: e.x,
                        y: e.y,
                        prev_x: e.x,
                        prev_y: e.y,
                        phase: 1,
                        phase_count: 1,
                        phase_hp: e.hp,
                        phase_max_hp: max,
                        invulnerable: false,
                        overload: None,
                        telegraph: None,
                        timeout_ticks_left: 0,
                        parts: vec![PartView {
                            id: 0,
                            kind: PartKind::Core,
                            x: e.x,
                            y: e.y,
                            prev_x: e.x,
                            prev_y: e.y,
                            radius: 30.0,
                            hp: e.hp,
                            max_hp: max,
                            alive: true,
                            telegraph: None,
                        }],
                        entrance_progress: 1.0,
                        defeat_progress: 0.0,
                    });
                    continue;
                }
            };
            let facing = if kind == EnemyKind::Bastion {
                (p.x - e.x).atan2(-(p.y - e.y))
            } else {
                std::f32::consts::PI
            };
            enemies.push(EnemyView {
                id: i as u32,
                kind,
                x: e.x,
                y: e.y,
                prev_x: e.x,
                prev_y: e.y,
                radius: crate::game::enemies::RADIUS,
                hp: e.hp,
                max_hp: crate::game::enemies::max_hp(e.kind),
                facing,
                age: (e.age * 120.0) as u32,
                telegraph: None,
            });
        }
        Self {
            state,
            sector: game.level.clamp(1, 3) as u8,
            sector_name: ["HALO DRIFT", "FOUNDRY WARD", "THE CORE"][game.level.clamp(1, 3) - 1]
                .into(),
            scroll_y: game.scroll_y,
            bg_scroll_y: game.scroll_y,
            score: game.score as u64,
            credits: game.shop.cash,
            lives: p.lives.min(255) as u8,
            player,
            loadout: LoadoutView {
                cannon_tier: game.loadout.cannon_tier,
                wing_lv: game.loadout.has_side as u8,
                tail_lv: game.loadout.has_rear as u8,
                drones_owned: game.loadout.drones,
                ..Default::default()
            },
            enemies,
            enemy_bullets: game
                .enemy_bullets
                .iter()
                .map(|b| BulletView {
                    kind: BulletKind::Pellet,
                    x: b.x,
                    y: b.y,
                    vx: b.vx,
                    vy: b.vy,
                    radius: crate::game::enemies::BULLET_RADIUS,
                    grazed: false,
                    age: 60,
                })
                .collect(),
            player_shots: game
                .player_shots
                .iter()
                .map(|s| ShotView {
                    weapon: if s.vx == 0.0 {
                        Weapon::Cannon
                    } else {
                        Weapon::Wing
                    },
                    x: s.x,
                    y: s.y,
                    vx: s.vx,
                    vy: s.vy,
                    radius: crate::game::weapons::SHOT_RADIUS,
                    focus: false,
                    tier: game.loadout.cannon_tier,
                })
                .collect(),
            pickups: game
                .pickups
                .iter()
                .enumerate()
                .map(|(i, k)| PickupView {
                    id: i as u32,
                    kind: if k.value >= 5 {
                        PickupKind::Chip5
                    } else {
                        PickupKind::Chip1
                    },
                    x: k.x,
                    y: k.y,
                    prev_x: k.x,
                    prev_y: k.y,
                    vx: 0.0,
                    vy: crate::game::enemies::PICKUP_FALL_SPEED,
                    value: k.value,
                    homing: false,
                    ticks_left: 600,
                    age: 60,
                    from: None,
                })
                .collect(),
            boss,
            ..Default::default()
        }
    }

    /// Maps one frame's v1 events, stamped with `world_ticks`.
    pub fn events_from_game(events: &[V1Event], world_ticks: u64) -> Vec<(u64, SceneEvent)> {
        events
            .iter()
            .filter_map(|e| {
                Some(match *e {
                    V1Event::ShotFired { x, y } => SceneEvent::ShotFired {
                        weapon: Weapon::Cannon,
                        x,
                        y,
                    },
                    V1Event::EnemyDamaged { x, y } => SceneEvent::EnemyDamaged {
                        id: u32::MAX,
                        kind: EnemyKind::Mote,
                        x,
                        y,
                    },
                    V1Event::EnemyDied { x, y, kind, .. } => SceneEvent::EnemyDied {
                        id: u32::MAX,
                        kind: match kind {
                            V1Kind::Diver => EnemyKind::Lancer,
                            V1Kind::Turret => EnemyKind::Bastion,
                            V1Kind::Weaver => EnemyKind::Loom,
                            _ => EnemyKind::Mote,
                        },
                        x,
                        y,
                        by_megablast: false,
                        facing: std::f32::consts::PI,
                    },
                    V1Event::BossHit { x, y } => SceneEvent::BossDamaged { part: None, x, y },
                    V1Event::PlayerHit { x, y } => SceneEvent::PlayerHit { x, y, hull_left: 2 },
                    V1Event::PlayerDied { x, y } => SceneEvent::PlayerDied { x, y },
                    V1Event::PlayerRespawned { x, y } => SceneEvent::PlayerRespawned { x, y },
                    V1Event::CreditCollected { value } => SceneEvent::CreditCollected { value },
                    V1Event::ShopItemBought { .. } => SceneEvent::ShopItemBought,
                    V1Event::ShopItemSold { .. } => SceneEvent::ShopItemSold,
                    V1Event::BossPatternChanged
                    | V1Event::LevelCleared
                    | V1Event::GameOver
                    | V1Event::Victory => return None,
                })
            })
            .map(|e| (world_ticks, e))
            .collect()
    }
}

/// v1 has no `world_ticks` (GD §14.2 #2): this counts unpaused playing
/// ticks from real frame time instead. Delete with the v1 adapter.
#[derive(Debug, Default, Clone, Copy)]
pub struct V1Clock {
    ticks: f64,
}

impl V1Clock {
    pub fn advance(&mut self, game: &Game, real_dt: f32) -> u64 {
        if game.state == V1State::Playing {
            self.ticks += real_dt.clamp(0.0, 0.1) as f64 * crate::TICKS_PER_SECOND as f64;
        }
        self.ticks as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_game_maps_a_fresh_v1_game() {
        let game = Game::with_seed(7);
        let scene = SceneView::from_game(&game);
        assert_eq!(scene.state, ViewState::Title);
        assert_eq!(scene.player.x, game.player.x);
        assert_eq!(scene.player.hull, 3);
        assert!(scene.enemies.is_empty());
    }

    #[test]
    fn v1_events_are_stamped() {
        let ev = SceneView::events_from_game(
            &[V1Event::PlayerHit { x: 1.0, y: 2.0 }, V1Event::LevelCleared],
            42,
        );
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].0, 42);
    }
}
