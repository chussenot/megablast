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

use crate::events as ev;
use crate::game::{self as g, Game};
use crate::levels as lv;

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
    /// Copies the sim's §14 state field by field. Every `SceneView` field
    /// has a sim source; the sim fields render does not read are listed in
    /// docs/RENDER.md ("from_game").
    pub fn from_game(game: &Game) -> Self {
        let p = &game.player;
        let telegraph = |t: &Option<g::Telegraph>| t.as_ref().map(telegraph);
        Self {
            // The attract demo plays real sectors under the DEMO overlay.
            state: if game.attract && game.state.in_sector() {
                ViewState::Attract
            } else {
                view_state(game.state)
            },
            state_ticks: game.state_ticks,
            world_ticks: game.world_ticks,
            sector: game.sector,
            sector_name: game.sector_name.into(),
            scroll_y: game.scroll_y,
            scroll_speed: game.scroll_speed,
            bg_scroll_y: game.bg_scroll_y,
            hitstop: game.hitstop,
            score: game.score.into(),
            high_score: game.high_score.into(),
            credits: game.credits,
            lives: game.lives,
            hint: game.hint.map(|(h, t)| (hint(h), t)),
            collect_line_y: game.collect_line_y,
            edge_warnings: game
                .edge_warnings
                .iter()
                .map(|w| EdgeWarning {
                    edge: edge(w.edge),
                    offset: w.offset,
                    ticks_left: w.ticks_left.into(),
                    duration: w.duration.into(),
                    kind: enemy_kind(w.kind),
                })
                .collect(),
            menu: game.menu.as_ref().and_then(|m| menu(m, game)),
            tally: game.tally.as_ref().map(|t| TallyView {
                lines: t
                    .lines
                    .iter()
                    .map(|&(l, v, b)| (tally_label(l).to_string(), v.into(), b.into()))
                    .collect(),
                revealed: t.revealed.into(),
                rank: Some(match t.rank {
                    g::Rank::S => 'S',
                    g::Rank::A => 'A',
                    g::Rank::B => 'B',
                    g::Rank::C => 'C',
                    g::Rank::D => 'D',
                }),
                total: t.total.into(),
            }),
            shop: game.shop.as_ref().map(|sh| ShopView {
                items: sh
                    .items
                    .iter()
                    .map(|it| {
                        let (name, desc) = item_label(it.item);
                        ItemView {
                            name: name.into(),
                            desc: desc.into(),
                            level: it.level,
                            max_level: it.max_level,
                            price: it.price,
                            affordable: it.affordable,
                            owned: it.owned,
                            sell_value: it.sell_value,
                        }
                    })
                    .collect(),
                cursor: sh.cursor.into(),
                sell_hold: sh.sell_hold,
            }),
            seed: game.seed,
            attract: game.attract,
            player: PlayerView {
                x: p.x,
                y: p.y,
                prev_x: p.prev_x,
                prev_y: p.prev_y,
                alive: p.alive,
                focus: p.focus,
                firing: p.firing,
                fly_in: p.fly_in,
                hull: p.hull,
                max_hull: p.max_hull,
                invuln: p.invuln.into(),
                invuln_cause: p.invuln_cause.map(|c| match c {
                    g::InvulnCause::Hit => InvulnCause::Hit,
                    g::InvulnCause::Respawn => InvulnCause::Respawn,
                    g::InvulnCause::Megablast => InvulnCause::Megablast,
                    g::InvulnCause::Intro => InvulnCause::Intro,
                }),
                core_radius: p.core_radius,
                bank_ticks: p.bank_ticks,
            },
            loadout: LoadoutView {
                cannon_tier: game.loadout.cannon_tier,
                wing_lv: game.loadout.wing_lv,
                tail_lv: game.loadout.tail_lv,
                magnet_lv: game.loadout.magnet_lv,
                capacitor_lv: game.loadout.capacitor_lv,
                drones_owned: game.loadout.drones_owned,
            },
            drones: game
                .drones
                .iter()
                .map(|d| DroneView {
                    x: d.x,
                    y: d.y,
                    prev_x: d.prev_x,
                    prev_y: d.prev_y,
                    integrity: d.integrity,
                    max_integrity: d.max_integrity,
                    wrecked: d.wrecked,
                    shielding: d.shielding,
                })
                .collect(),
            megablast: MegablastView {
                meter: game.megablast.meter,
                stock_cost: game.megablast.stock_cost as f32,
                stocks: game.megablast.stocks,
                capacity: game.megablast.capacity,
                full: game.megablast.full,
                shockwave: game.megablast.shockwave.map(|w| Shockwave {
                    x: w.x,
                    y: w.y,
                    radius: w.radius,
                    prev_radius: w.prev_radius,
                    ticks: w.ticks.into(),
                }),
            },
            chain: ChainView {
                count: game.chain.count,
                multiplier: game.chain.multiplier.into(),
                timer: game.chain.timer.into(),
                window: game.chain.window.into(),
                best: game.chain.best,
                frozen: game.chain.frozen,
            },
            enemies: game
                .enemies
                .iter()
                .map(|e| EnemyView {
                    id: e.id,
                    kind: enemy_kind(e.kind),
                    x: e.x,
                    y: e.y,
                    prev_x: e.prev_x,
                    prev_y: e.prev_y,
                    radius: e.radius,
                    hp: e.hp.ceil() as i32,
                    max_hp: e.max_hp.ceil() as i32,
                    facing: e.facing,
                    age: e.age,
                    telegraph: telegraph(&e.telegraph),
                })
                .collect(),
            enemy_bullets: game
                .enemy_bullets
                .iter()
                .map(|b| BulletView {
                    kind: bullet_kind(b.kind),
                    x: b.x,
                    y: b.y,
                    vx: b.vx,
                    vy: b.vy,
                    radius: b.radius,
                    grazed: b.grazed,
                    age: b.age.into(),
                })
                .collect(),
            beams: game
                .beams
                .iter()
                .map(|b| BeamView {
                    id: b.id,
                    kind: match b.kind {
                        g::BeamKind::Line => BeamKind::Line,
                        g::BeamKind::Pillar => BeamKind::Pillar,
                    },
                    x0: b.x0,
                    y0: b.y0,
                    angle: b.angle,
                    length: b.length,
                    width: b.width,
                    state: match b.state {
                        g::BeamState::Telegraph => BeamState::Telegraph,
                        g::BeamState::Active => BeamState::Active,
                        g::BeamState::Fading => BeamState::Fading,
                    },
                    ticks: b.ticks.into(),
                    duration: b.duration.into(),
                })
                .collect(),
            player_shots: game
                .player_shots
                .iter()
                .map(|s| ShotView {
                    weapon: weapon(s.weapon),
                    x: s.x,
                    y: s.y,
                    vx: s.vx,
                    vy: s.vy,
                    radius: s.radius,
                    focus: s.focus,
                    // shortcut: the shot does not record its tier, so a
                    // mid-flight upgrade restyles shots already fired.
                    tier: game.loadout.cannon_tier,
                })
                .collect(),
            pickups: game
                .pickups
                .iter()
                .map(|k| PickupView {
                    id: k.id,
                    kind: match k.kind {
                        g::PickupKind::Chip1 => PickupKind::Chip1,
                        g::PickupKind::Chip5 => PickupKind::Chip5,
                        g::PickupKind::Shard => PickupKind::Shard,
                        g::PickupKind::PowerCore => PickupKind::PowerCore,
                    },
                    x: k.x,
                    y: k.y,
                    prev_x: k.prev_x,
                    prev_y: k.prev_y,
                    vx: k.vx,
                    vy: k.vy,
                    value: k.value,
                    homing: k.homing,
                    ticks_left: k.ticks_left.into(),
                    age: k.age.into(),
                    from: k.from.map(bullet_kind),
                })
                .collect(),
            boss: game.boss.as_ref().map(|b| BossView {
                kind: boss_kind(b.kind),
                x: b.x,
                y: b.y,
                prev_x: b.prev_x,
                prev_y: b.prev_y,
                phase: b.phase,
                phase_count: b.phase_count,
                phase_hp: b.phase_hp.ceil() as i32,
                phase_max_hp: b.phase_max_hp.ceil() as i32,
                invulnerable: b.invulnerable,
                overload: b.overload,
                telegraph: telegraph(&b.telegraph),
                timeout_ticks_left: b.timeout_ticks_left,
                // The sim's core is the boss body itself; render draws it
                // as the `Core` part (id `CORE_PART`), emitters follow.
                parts: std::iter::once(PartView {
                    id: CORE_PART,
                    kind: PartKind::Core,
                    x: b.x,
                    y: b.y,
                    prev_x: b.prev_x,
                    prev_y: b.prev_y,
                    radius: b.radius,
                    hp: b.phase_hp.ceil() as i32,
                    max_hp: b.phase_max_hp.ceil() as i32,
                    alive: true,
                    telegraph: None,
                })
                .chain(b.parts.iter().map(|q| PartView {
                    id: q.id.into(),
                    kind: PartKind::Emitter,
                    x: q.x,
                    y: q.y,
                    prev_x: q.prev_x,
                    prev_y: q.prev_y,
                    radius: q.radius,
                    hp: q.hp.ceil() as i32,
                    max_hp: q.max_hp.ceil() as i32,
                    alive: q.alive,
                    telegraph: telegraph(&q.telegraph),
                }))
                .collect(),
                entrance_progress: b.entrance_progress,
                defeat_progress: b.defeat_progress,
            }),
            telegraph_prims: game
                .telegraph_prims
                .iter()
                .map(|t| TelegraphPrim {
                    kind: match t.kind {
                        g::PrimKind::Line => PrimKind::Line,
                        g::PrimKind::Tick => PrimKind::Tick,
                        g::PrimKind::Bracket => PrimKind::Bracket,
                        g::PrimKind::Arc => PrimKind::Arc,
                    },
                    a: [t.a.0, t.a.1],
                    b: [t.b.0, t.b.1],
                    progress: t.progress,
                })
                .collect(),
        }
    }

    /// Maps the frame loop's stamped sim events 1:1 onto the events render
    /// reacts to; the rest (audio- or flow-only) are dropped.
    pub fn events_from_game(events: &[(u64, ev::GameEvent)]) -> Vec<(u64, SceneEvent)> {
        use ev::GameEvent as E;
        events
            .iter()
            .filter_map(|(t, e)| {
                let s = match e {
                    &E::ShotFired { weapon: w, x, y } => SceneEvent::ShotFired {
                        weapon: weapon(w),
                        x,
                        y,
                    },
                    &E::EnemyDamaged { id, kind, x, y } => SceneEvent::EnemyDamaged {
                        id,
                        kind: enemy_kind(kind),
                        x,
                        y,
                    },
                    &E::EnemyDied {
                        id,
                        kind,
                        x,
                        y,
                        cause,
                        facing,
                        ..
                    } => SceneEvent::EnemyDied {
                        id,
                        kind: enemy_kind(kind),
                        x,
                        y,
                        by_megablast: cause == ev::KillCause::Megablast,
                        facing,
                    },
                    &E::PlayerHit { x, y, hull_left } => SceneEvent::PlayerHit { x, y, hull_left },
                    &E::PlayerDied { x, y, .. } => SceneEvent::PlayerDied { x, y },
                    &E::PlayerRespawned { x, y } => SceneEvent::PlayerRespawned { x, y },
                    &E::Graze { x, y, .. } => SceneEvent::Graze { x, y },
                    &E::MegablastReady { stocks } => SceneEvent::MegablastReady { stocks },
                    &E::MegablastFired { x, y, .. } => SceneEvent::MegablastFired { x, y },
                    E::BulletsCancelled {
                        positions, credits, ..
                    } => SceneEvent::BulletsCancelled {
                        positions: positions
                            .iter()
                            .map(|&(x, y, k)| (x, y, bullet_kind(k)))
                            .collect(),
                        pays: *credits > 0,
                    },
                    &E::ChainMilestone { count, .. } => SceneEvent::ChainMilestone { count },
                    &E::ChainBroken { count, .. } => SceneEvent::ChainBroken { count },
                    &E::DroneHit { idx, .. } => SceneEvent::DroneHit { idx },
                    &E::DroneLost { idx, x, y, .. } => SceneEvent::DroneLost { idx, x, y },
                    &E::PowerCoreDropped { x, y, .. } => SceneEvent::PowerCoreDropped { x, y },
                    E::PowerCoreRecovered { .. } => SceneEvent::PowerCoreRecovered,
                    &E::PowerCoreExpired { x, y } => SceneEvent::PowerCoreExpired { x, y },
                    &E::CreditCollected { value, .. } => SceneEvent::CreditCollected { value },
                    E::CollectLineTriggered { .. } => SceneEvent::CollectLineTriggered,
                    E::Extend { .. } => SceneEvent::Extend,
                    &E::BossDamaged { part, x, y, .. } => SceneEvent::BossDamaged {
                        part: part.map(u32::from),
                        x,
                        y,
                    },
                    &E::BossPartDestroyed { part, x, y, .. } => SceneEvent::BossPartDestroyed {
                        part: part.into(),
                        x,
                        y,
                    },
                    &E::BossPhaseChanged { phase, .. } => SceneEvent::BossPhaseChanged { phase },
                    // GD §14.1 leaves `size` unscaled: 1.0 and up reads as
                    // a Death-L blast (ART §4.2), below as Death-M.
                    &E::BossExplosion { x, y, size } => SceneEvent::BossExplosion {
                        x,
                        y,
                        large: size >= 1.0,
                    },
                    &E::BossDefeated { x, y, .. } => SceneEvent::BossDefeated { x, y },
                    E::BossEngaged { .. } => SceneEvent::BossEngaged,
                    E::NewHighScore { .. } => SceneEvent::NewHighScore,
                    &E::MenuMoved { index, .. } => SceneEvent::MenuMoved {
                        index: index.into(),
                    },
                    E::ShopItemBought { .. } => SceneEvent::ShopItemBought,
                    E::ShopItemSold { .. } => SceneEvent::ShopItemSold,
                    &E::ShopPurchaseFailed { reason, .. } => SceneEvent::ShopPurchaseFailed {
                        reason: match reason {
                            g::shop::FailReason::Funds => "NOT ENOUGH CREDITS",
                            g::shop::FailReason::MaxLevel => "ALREADY AT MAX",
                            g::shop::FailReason::FullHull => "HULL ALREADY FULL",
                            g::shop::FailReason::VisitLimit => "ONE PER VISIT",
                            g::shop::FailReason::MaxLives => "LIVES AT MAX",
                        }
                        .into(),
                    },
                    E::TallyLine { .. } => SceneEvent::TallyLine,
                    E::TallyDone { .. } => SceneEvent::TallyDone,
                    &E::StateChanged { to, .. } => SceneEvent::StateChanged { to: view_state(to) },
                    E::RunStarted { .. } => SceneEvent::RunStarted,
                    _ => return None,
                };
                Some((*t, s))
            })
            .collect()
    }

    /// EFFECTS: REDUCED from the sim's menu setting, or the env override.
    pub fn effects_of(game: &Game, env: EffectsLevel) -> EffectsLevel {
        if game.effects_reduced {
            EffectsLevel::Reduced
        } else {
            env
        }
    }
}

/// `PartView.id` of the synthesized core (sim part ids are `u8`).
pub const CORE_PART: u32 = u32::MAX;

/// What the renderer keeps of the tick before this frame's (§7.12).
impl From<&Game> for super::frame::PrevFrame {
    fn from(game: &Game) -> Self {
        Self {
            scroll_y: game.scroll_y,
            bg_scroll_y: game.bg_scroll_y,
            world_ticks: game.world_ticks,
        }
    }
}

fn view_state(s: g::GameState) -> ViewState {
    use g::PlayPhase as P;
    match s {
        g::GameState::Title => ViewState::Title,
        g::GameState::Attract => ViewState::Attract,
        g::GameState::SectorIntro => ViewState::SectorIntro,
        g::GameState::Playing(P::Waves | P::MidBossGate | P::BossGate) => ViewState::Playing,
        g::GameState::Playing(P::MidBossWarning | P::BossWarning) => ViewState::BossWarning,
        g::GameState::Playing(P::MidBoss | P::Boss) => ViewState::Boss,
        g::GameState::Playing(P::BossDefeated) => ViewState::BossDefeated,
        g::GameState::Paused => ViewState::Paused,
        g::GameState::SectorClear => ViewState::SectorClear,
        g::GameState::Shop => ViewState::Shop,
        g::GameState::GameOver => ViewState::GameOver,
        g::GameState::Victory => ViewState::Victory,
    }
}

fn enemy_kind(k: lv::EnemyKind) -> EnemyKind {
    match k {
        lv::EnemyKind::Mote => EnemyKind::Mote,
        lv::EnemyKind::Skiff => EnemyKind::Skiff,
        lv::EnemyKind::Lancer => EnemyKind::Lancer,
        lv::EnemyKind::Riser => EnemyKind::Riser,
        lv::EnemyKind::Loom => EnemyKind::Loom,
        lv::EnemyKind::Bastion => EnemyKind::Bastion,
        lv::EnemyKind::Bulwark => EnemyKind::Bulwark,
    }
}

fn boss_kind(k: lv::BossKind) -> BossKind {
    match k {
        lv::BossKind::Sentinel => BossKind::Sentinel,
        lv::BossKind::SentinelMk2 => BossKind::SentinelMk2,
        lv::BossKind::Warden => BossKind::Warden,
        lv::BossKind::Crucible => BossKind::Crucible,
        lv::BossKind::Megalith => BossKind::Megalith,
    }
}

fn edge(e: lv::Edge) -> Edge {
    match e {
        lv::Edge::Top => Edge::Top,
        lv::Edge::Bottom => Edge::Bottom,
        lv::Edge::Left => Edge::Left,
        lv::Edge::Right => Edge::Right,
    }
}

fn bullet_kind(k: g::BulletKind) -> BulletKind {
    match k {
        g::BulletKind::Pellet => BulletKind::Pellet,
        g::BulletKind::Needle => BulletKind::Needle,
        g::BulletKind::Orb => BulletKind::Orb,
        g::BulletKind::Heavy => BulletKind::Heavy,
    }
}

fn weapon(w: g::Weapon) -> Weapon {
    match w {
        g::Weapon::Cannon => Weapon::Cannon,
        g::Weapon::Wing => Weapon::Wing,
        g::Weapon::Tail => Weapon::Tail,
        g::Weapon::Drone => Weapon::Drone,
    }
}

fn hint(h: g::Hint) -> Hint {
    match h {
        g::Hint::Focus => Hint::Focus,
        g::Hint::Megablast => Hint::Megablast,
        g::Hint::Graze => Hint::Graze,
        g::Hint::CollectLine => Hint::CollectLine,
        g::Hint::RearWarning => Hint::RearWarning,
        g::Hint::PowerCore => Hint::PowerCore,
    }
}

fn telegraph(t: &g::Telegraph) -> Telegraph {
    use g::TelegraphShape as S;
    Telegraph {
        ticks: t.ticks.into(),
        duration: t.duration.into(),
        shape: match t.shape {
            S::AimLine { angle } => TelegraphShape::AimLine { angle },
            S::Fan { angle, step, count } => TelegraphShape::Fan { angle, step, count },
            S::Ring { count, angle0 } => TelegraphShape::Ring { count, angle0 },
            S::Gap { x, w } => TelegraphShape::Gap { x, w },
            S::Beam { x0, y0, angle, w } => TelegraphShape::Beam { x0, y0, angle, w },
            S::Rows {
                x0,
                pitch,
                count,
                zig,
            } => TelegraphShape::Rows {
                x0,
                pitch,
                count,
                zig: zig != 0.0,
            },
            S::Glow => TelegraphShape::Glow,
            S::Flash => TelegraphShape::Flash,
        },
    }
}

/// The sim's menus carry item ids; the labels are render's (UI text).
/// The Shop's own menu is drawn by the shop screen, so it maps to `None`.
fn menu(m: &g::MenuView, game: &Game) -> Option<MenuView> {
    use g::MenuItem as I;
    let kind = match m.kind {
        g::MenuKind::Title => MenuKind::Title,
        g::MenuKind::Pause => MenuKind::Pause,
        g::MenuKind::GameOver => MenuKind::GameOver,
        g::MenuKind::Victory => MenuKind::Victory,
        g::MenuKind::Shop => return None,
    };
    let items = m
        .items
        .iter()
        .map(|i| match i {
            I::Start => "START".to_string(),
            I::Volume => format!("VOLUME: {}", game.volume),
            I::Effects => format!(
                "EFFECTS: {}",
                if game.effects_reduced {
                    "REDUCED"
                } else {
                    "FULL"
                }
            ),
            I::Quit => "QUIT".into(),
            I::Resume => "RESUME".into(),
            I::RestartRun => "RESTART RUN".into(),
            I::QuitToTitle => "QUIT TO TITLE".into(),
            I::Retry => "RETRY".into(),
            I::Title => "TITLE".into(),
        })
        .collect();
    // The confirm prompt is drawn as NO / YES rows; its cursor is `yes`.
    let cursor = m
        .confirm_prompt
        .map_or(m.cursor.into(), |c| usize::from(c.yes));
    Some(MenuView {
        kind,
        items,
        cursor,
        confirm_prompt: m.confirm_prompt.is_some(),
    })
}

fn tally_label(l: g::TallyLine) -> &'static str {
    match l {
        g::TallyLine::Enemies => "ENEMIES DOWN",
        g::TallyLine::MaxChain => "BEST CHAIN",
        g::TallyLine::Grazes => "GRAZES",
        g::TallyLine::Cancels => "CANCELS",
        g::TallyLine::BossTime => "BOSS TIME",
        g::TallyLine::NoMiss => "NO-MISS BONUS",
        g::TallyLine::Untouched => "UNTOUCHED",
        g::TallyLine::Lives => "LIVES LEFT",
        g::TallyLine::Credits => "CREDITS LEFT",
    }
}

fn item_label(i: g::Item) -> (&'static str, &'static str) {
    match i {
        g::Item::MainCannon => ("MAIN CANNON", "WIDER, HEAVIER MAIN GUN"),
        g::Item::WingGuns => ("WING GUNS", "FOCUS-ONLY SIDE GUNS"),
        g::Item::TailGun => ("TAIL GUN", "COVERS THE REAR"),
        g::Item::Drone => ("DRONE", "ABSORBS BULLETS, FIRES WITH YOU"),
        g::Item::Magnet => ("MAGNET", "PULLS CREDITS FROM FURTHER AWAY"),
        g::Item::Capacitor => ("CAPACITOR", "ONE MORE MEGABLAST STOCK"),
        g::Item::Repair => ("REPAIR", "RESTORES ONE HULL SEGMENT"),
        g::Item::ExtraShip => ("EXTRA SHIP", "ONE MORE LIFE"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_game_maps_a_fresh_game() {
        let game = Game::with_seed(7);
        let scene = SceneView::from_game(&game);
        assert_eq!(scene.state, ViewState::Title);
        assert_eq!(scene.player.x, game.player.x);
        assert_eq!(scene.world_ticks, game.world_ticks);
        assert!(scene.menu.is_some(), "the title menu is mapped");
    }

    #[test]
    fn from_game_maps_a_played_game() {
        // Confirm through the title, then let the sector run a while.
        let mut game = Game::with_seed(7);
        let confirm = g::Input {
            confirm: true,
            ..Default::default()
        };
        let fire = g::Input {
            fire: true,
            ..Default::default()
        };
        let mut seen = Vec::new();
        for t in 0..3_000 {
            let input = if t % 2 == 0 && t < 400 { confirm } else { fire };
            game.tick(&input, crate::FIXED_DT);
            seen.extend(game.events.drain(..).map(|e| (game.world_ticks, e)));
        }
        let scene = SceneView::from_game(&game);
        assert_eq!(scene.player_shots.len(), game.player_shots.len());
        assert_eq!(scene.enemies.len(), game.enemies.len());
        assert_eq!(scene.enemy_bullets.len(), game.enemy_bullets.len());
        let mapped = SceneView::events_from_game(&seen);
        assert!(mapped
            .iter()
            .any(|(_, e)| matches!(e, SceneEvent::RunStarted)));
        assert!(mapped
            .iter()
            .any(|(_, e)| matches!(e, SceneEvent::ShotFired { .. })));
        assert!(mapped.windows(2).all(|w| w[0].0 <= w[1].0), "stamps kept");
    }
}
