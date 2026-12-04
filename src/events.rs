//! Events emitted by the simulation (GAMEPLAY_DESIGN.md §14.1): every
//! audible or visible moment has one. `Game` owns `pub events:
//! Vec<GameEvent>`; `tick()` pushes onto it and the frame loop drains it,
//! stamping each event with `Game.world_ticks` (§14.2 #1).
//!
//! This enum is a frozen contract consumed by the render and audio lanes
//! (see docs/CONTRACT.md). Adding a variant is a contract change; the
//! exhaustive `name()` match below and `tests/contract.rs` make it loud.

use crate::game::boss::PartId;
use crate::game::bullets::{BeamKind, BulletKind};
use crate::game::menu::MenuKind;
use crate::game::shop::{FailReason, Item};
use crate::game::tally::{Rank, TallyLine};
use crate::game::telegraph::TelegraphShape;
use crate::game::weapons::Weapon;
use crate::game::{GameState, Hint};
use crate::levels::{BossKind, Edge, EnemyKind, Pace, PatternId};

/// What killed an enemy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KillCause {
    Shot,
    Megablast,
    Contact,
}

/// Why enemy bullets were cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancelCause {
    Megablast,
    PhaseBreak,
    Overload,
    BossDefeat,
    MidBossDefeat,
    PlayerHit,
    Death,
}

/// Why a kill chain ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChainBreakCause {
    Timeout,
    Hit,
    Death,
}

/// Why a drone went away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DroneLossCause {
    Destroyed,
    PlayerDied,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GameEvent {
    // -- Player weapons --
    /// Once per volley per weapon.
    ShotFired {
        weapon: Weapon,
        x: f32,
        y: f32,
    },
    /// Fire starts or stops (looped fire sound).
    FiringChanged {
        on: bool,
    },

    // -- Enemies --
    EnemySpawned {
        id: u32,
        kind: EnemyKind,
        x: f32,
        y: f32,
        edge: Edge,
    },
    /// An edge chevron starts.
    EdgeWarning {
        edge: Edge,
        offset: f32,
        kind: EnemyKind,
        duration: u16,
    },
    /// A regular enemy telegraph starts.
    EnemyTelegraph {
        id: u32,
        kind: EnemyKind,
        x: f32,
        y: f32,
        shape: TelegraphShape,
        duration: u16,
    },
    /// One per emission (counts aggregated), at most 1 per 6 ticks per emitter.
    EnemyFired {
        id: u32,
        kind: EnemyKind,
        x: f32,
        y: f32,
        bullets: u16,
        bullet: BulletKind,
    },
    /// A Heavy bursts.
    BulletBurst {
        x: f32,
        y: f32,
        count: u16,
    },
    /// A beam or pillar goes active.
    BeamStarted {
        id: u32,
        kind: BeamKind,
        x: f32,
        w: f32,
    },
    BeamEnded {
        id: u32,
    },
    /// Damaged but alive; at most once per 6 ticks per enemy.
    EnemyDamaged {
        id: u32,
        kind: EnemyKind,
        x: f32,
        y: f32,
    },
    /// `facing` (radians) orients the vector shatter (§14.2 #7).
    EnemyDied {
        id: u32,
        kind: EnemyKind,
        x: f32,
        y: f32,
        credit_value: u32,
        score: u32,
        cause: KillCause,
        facing: f32,
    },
    /// Culled, fled or retracted without being killed.
    EnemyEscaped {
        id: u32,
        kind: EnemyKind,
    },

    // -- Player --
    PlayerHit {
        x: f32,
        y: f32,
        hull_left: u8,
    },
    PlayerDied {
        x: f32,
        y: f32,
        lives_left: u8,
    },
    /// Fly-in starts, only when lives remain.
    PlayerRespawned {
        x: f32,
        y: f32,
    },
    FocusChanged {
        on: bool,
    },
    Graze {
        x: f32,
        y: f32,
        total: u32,
    },

    // -- Megablast & chain --
    MegablastReady {
        stocks: u8,
    },
    MegablastFired {
        x: f32,
        y: f32,
        stocks_left: u8,
    },
    MegablastEnded,
    /// `positions` (≤ 300) drive the cancel pops (§14.2 #3).
    BulletsCancelled {
        count: u16,
        cause: CancelCause,
        credits: u32,
        positions: Vec<(f32, f32, BulletKind)>,
    },
    ChainMilestone {
        count: u32,
        multiplier: u8,
    },
    ChainBroken {
        count: u32,
        cause: ChainBreakCause,
    },
    Hitstop {
        ticks: u8,
    },

    // -- Drones & power core --
    DroneHit {
        idx: u8,
        integrity_left: u8,
    },
    DroneLost {
        idx: u8,
        x: f32,
        y: f32,
        cause: DroneLossCause,
    },
    DroneRebuilt {
        idx: u8,
    },
    PowerCoreDropped {
        x: f32,
        y: f32,
        tier: u8,
    },
    PowerCoreRecovered {
        tier: u8,
    },
    PowerCoreExpired {
        x: f32,
        y: f32,
    },

    // -- Economy --
    /// Summed per tick; x, y = the ship.
    CreditCollected {
        value: u32,
        x: f32,
        y: f32,
    },
    CollectLineTriggered {
        chips: u16,
    },
    Extend {
        lives: u8,
    },

    // -- Pacing & hints --
    PaceChanged {
        pace: Pace,
    },
    HintShown {
        hint: Hint,
    },

    // -- Bosses --
    /// WARNING + entrance starts (Sentinels included).
    BossWarning {
        boss: BossKind,
    },
    /// Entrance ends; boss theme.
    BossEngaged {
        boss: BossKind,
    },
    /// A pattern telegraph starts.
    BossPattern {
        boss: BossKind,
        pattern: PatternId,
    },
    /// At most once per 6 ticks per collider.
    BossDamaged {
        boss: BossKind,
        part: Option<PartId>,
        x: f32,
        y: f32,
    },
    BossPartDestroyed {
        boss: BossKind,
        part: PartId,
        x: f32,
        y: f32,
    },
    BossPhaseChanged {
        boss: BossKind,
        phase: u8,
    },
    Overload {
        boss: BossKind,
    },
    BossExplosion {
        x: f32,
        y: f32,
        size: f32,
    },
    BossDefeated {
        boss: BossKind,
        x: f32,
        y: f32,
        time_s: f32,
    },
    BossTimeout {
        boss: BossKind,
    },

    // -- Flow --
    SectorStarted {
        sector: u8,
    },
    SectorCleared {
        sector: u8,
    },
    TallyLine {
        line: TallyLine,
        value: u32,
        bonus: u32,
    },
    TallyDone {
        rank: Rank,
        total: u32,
    },
    /// Every change of `Game.state` (sub-states included).
    StateChanged {
        from: GameState,
        to: GameState,
    },
    MenuMoved {
        menu: MenuKind,
        index: u8,
    },
    MenuConfirmed {
        menu: MenuKind,
        index: u8,
    },
    MenuBack {
        menu: MenuKind,
    },
    VolumeChanged {
        level: u8,
    },
    /// EFFECTS: FULL / REDUCED toggled (§14.2 #13; additive).
    EffectsChanged {
        reduced: bool,
    },
    ShopItemBought {
        item: Item,
        level: u8,
        price: u32,
    },
    ShopItemSold {
        item: Item,
        level: u8,
        refund: u32,
    },
    ShopPurchaseFailed {
        item: Item,
        reason: FailReason,
    },
    ShopLaunched,
    Paused,
    Resumed,
    RunStarted {
        seed: u64,
    },
    GameOver {
        score: u32,
        sector: u8,
    },
    Victory {
        score: u32,
    },
    NewHighScore {
        score: u32,
    },
    /// At GameOver and Victory, for `main.rs` to persist.
    RunEnded {
        score: u32,
        new_high: bool,
    },
    AttractStarted,
    AttractEnded,
    QuitRequested,
}

impl GameEvent {
    /// Stable variant name (telemetry, coverage tests). Exhaustive on
    /// purpose: a new variant must be named here.
    pub fn name(&self) -> &'static str {
        use GameEvent::*;
        match self {
            ShotFired { .. } => "ShotFired",
            FiringChanged { .. } => "FiringChanged",
            EnemySpawned { .. } => "EnemySpawned",
            EdgeWarning { .. } => "EdgeWarning",
            EnemyTelegraph { .. } => "EnemyTelegraph",
            EnemyFired { .. } => "EnemyFired",
            BulletBurst { .. } => "BulletBurst",
            BeamStarted { .. } => "BeamStarted",
            BeamEnded { .. } => "BeamEnded",
            EnemyDamaged { .. } => "EnemyDamaged",
            EnemyDied { .. } => "EnemyDied",
            EnemyEscaped { .. } => "EnemyEscaped",
            PlayerHit { .. } => "PlayerHit",
            PlayerDied { .. } => "PlayerDied",
            PlayerRespawned { .. } => "PlayerRespawned",
            FocusChanged { .. } => "FocusChanged",
            Graze { .. } => "Graze",
            MegablastReady { .. } => "MegablastReady",
            MegablastFired { .. } => "MegablastFired",
            MegablastEnded => "MegablastEnded",
            BulletsCancelled { .. } => "BulletsCancelled",
            ChainMilestone { .. } => "ChainMilestone",
            ChainBroken { .. } => "ChainBroken",
            Hitstop { .. } => "Hitstop",
            DroneHit { .. } => "DroneHit",
            DroneLost { .. } => "DroneLost",
            DroneRebuilt { .. } => "DroneRebuilt",
            PowerCoreDropped { .. } => "PowerCoreDropped",
            PowerCoreRecovered { .. } => "PowerCoreRecovered",
            PowerCoreExpired { .. } => "PowerCoreExpired",
            CreditCollected { .. } => "CreditCollected",
            CollectLineTriggered { .. } => "CollectLineTriggered",
            Extend { .. } => "Extend",
            PaceChanged { .. } => "PaceChanged",
            HintShown { .. } => "HintShown",
            BossWarning { .. } => "BossWarning",
            BossEngaged { .. } => "BossEngaged",
            BossPattern { .. } => "BossPattern",
            BossDamaged { .. } => "BossDamaged",
            BossPartDestroyed { .. } => "BossPartDestroyed",
            BossPhaseChanged { .. } => "BossPhaseChanged",
            Overload { .. } => "Overload",
            BossExplosion { .. } => "BossExplosion",
            BossDefeated { .. } => "BossDefeated",
            BossTimeout { .. } => "BossTimeout",
            SectorStarted { .. } => "SectorStarted",
            SectorCleared { .. } => "SectorCleared",
            TallyLine { .. } => "TallyLine",
            TallyDone { .. } => "TallyDone",
            StateChanged { .. } => "StateChanged",
            MenuMoved { .. } => "MenuMoved",
            MenuConfirmed { .. } => "MenuConfirmed",
            MenuBack { .. } => "MenuBack",
            VolumeChanged { .. } => "VolumeChanged",
            EffectsChanged { .. } => "EffectsChanged",
            ShopItemBought { .. } => "ShopItemBought",
            ShopItemSold { .. } => "ShopItemSold",
            ShopPurchaseFailed { .. } => "ShopPurchaseFailed",
            ShopLaunched => "ShopLaunched",
            Paused => "Paused",
            Resumed => "Resumed",
            RunStarted { .. } => "RunStarted",
            GameOver { .. } => "GameOver",
            Victory { .. } => "Victory",
            NewHighScore { .. } => "NewHighScore",
            RunEnded { .. } => "RunEnded",
            AttractStarted => "AttractStarted",
            AttractEnded => "AttractEnded",
            QuitRequested => "QuitRequested",
        }
    }
}

/// Every variant name, in declaration order (coverage tests, §15 step 14).
pub const EVENT_NAMES: [&str; 69] = [
    "ShotFired",
    "FiringChanged",
    "EnemySpawned",
    "EdgeWarning",
    "EnemyTelegraph",
    "EnemyFired",
    "BulletBurst",
    "BeamStarted",
    "BeamEnded",
    "EnemyDamaged",
    "EnemyDied",
    "EnemyEscaped",
    "PlayerHit",
    "PlayerDied",
    "PlayerRespawned",
    "FocusChanged",
    "Graze",
    "MegablastReady",
    "MegablastFired",
    "MegablastEnded",
    "BulletsCancelled",
    "ChainMilestone",
    "ChainBroken",
    "Hitstop",
    "DroneHit",
    "DroneLost",
    "DroneRebuilt",
    "PowerCoreDropped",
    "PowerCoreRecovered",
    "PowerCoreExpired",
    "CreditCollected",
    "CollectLineTriggered",
    "Extend",
    "PaceChanged",
    "HintShown",
    "BossWarning",
    "BossEngaged",
    "BossPattern",
    "BossDamaged",
    "BossPartDestroyed",
    "BossPhaseChanged",
    "Overload",
    "BossExplosion",
    "BossDefeated",
    "BossTimeout",
    "SectorStarted",
    "SectorCleared",
    "TallyLine",
    "TallyDone",
    "StateChanged",
    "MenuMoved",
    "MenuConfirmed",
    "MenuBack",
    "VolumeChanged",
    "EffectsChanged",
    "ShopItemBought",
    "ShopItemSold",
    "ShopPurchaseFailed",
    "ShopLaunched",
    "Paused",
    "Resumed",
    "RunStarted",
    "GameOver",
    "Victory",
    "NewHighScore",
    "RunEnded",
    "AttractStarted",
    "AttractEnded",
    "QuitRequested",
];
