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
    /// Minimal mapping of the frozen sim contract (merge shim; the full
    /// field-by-field copy follows).
    pub fn from_game(game: &Game) -> Self {
        let p = &game.player;
        Self {
            state: view_state(game.state),
            sector: game.sector,
            sector_name: game.sector_name.into(),
            scroll_y: game.scroll_y,
            bg_scroll_y: game.bg_scroll_y,
            score: game.score as u64,
            credits: game.credits,
            lives: game.lives,
            world_ticks: game.world_ticks,
            player: PlayerView {
                x: p.x,
                y: p.y,
                prev_x: p.prev_x,
                prev_y: p.prev_y,
                alive: p.alive,
                hull: p.hull,
                max_hull: p.max_hull,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Maps one frame's sim events, stamped with `world_ticks`.
    pub fn events_from_game(events: &[V1Event], world_ticks: u64) -> Vec<(u64, SceneEvent)> {
        events
            .iter()
            .filter_map(|e| {
                Some(match *e {
                    V1Event::PlayerHit { x, y, hull_left } => {
                        SceneEvent::PlayerHit { x, y, hull_left }
                    }
                    V1Event::PlayerDied { x, y, .. } => SceneEvent::PlayerDied { x, y },
                    _ => return None,
                })
            })
            .map(|e| (world_ticks, e))
            .collect()
    }
}

fn view_state(s: V1State) -> ViewState {
    match s {
        V1State::Title => ViewState::Title,
        V1State::Attract => ViewState::Attract,
        V1State::SectorIntro => ViewState::SectorIntro,
        V1State::Playing(_) => ViewState::Playing,
        V1State::Paused => ViewState::Paused,
        V1State::SectorClear => ViewState::SectorClear,
        V1State::Shop => ViewState::Shop,
        V1State::GameOver => ViewState::GameOver,
        V1State::Victory => ViewState::Victory,
    }
}

/// Reads the sim's `world_ticks` (kept for the existing call sites).
#[derive(Debug, Default, Clone, Copy)]
pub struct V1Clock;

impl V1Clock {
    pub fn advance(&mut self, game: &Game, _real_dt: f32) -> u64 {
        game.world_ticks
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
        assert!(scene.enemies.is_empty());
    }

    #[test]
    fn v1_events_are_stamped() {
        let ev = SceneView::events_from_game(
            &[
                V1Event::PlayerHit {
                    x: 1.0,
                    y: 2.0,
                    hull_left: 2,
                },
                V1Event::Paused,
            ],
            42,
        );
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].0, 42);
    }
}
