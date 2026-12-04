//! Level data and the kinds shared by the sim, the scripts and the
//! render/audio contract (GAMEPLAY_DESIGN.md §9.1, §14). No wgpu/winit.
//!
//! The legacy v1 two-level script (`LevelScript`) still drives the game
//! until the §9 wave model lands (§15 step 9); the kinds below are the
//! frozen contract.

/// The seven regular enemy kinds (§7.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemyKind {
    Mote,
    Skiff,
    Lancer,
    Riser,
    Loom,
    Bastion,
    Bulwark,
}

impl EnemyKind {
    pub const ALL: [EnemyKind; 7] = [
        EnemyKind::Mote,
        EnemyKind::Skiff,
        EnemyKind::Lancer,
        EnemyKind::Riser,
        EnemyKind::Loom,
        EnemyKind::Bastion,
        EnemyKind::Bulwark,
    ];
}

/// Bosses and mid-bosses (§10). Sentinels live in `Game.boss` too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BossKind {
    Sentinel,
    SentinelMk2,
    Warden,
    Crucible,
    Megalith,
}

impl BossKind {
    pub fn is_midboss(self) -> bool {
        matches!(self, BossKind::Sentinel | BossKind::SentinelMk2)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

/// Telemetry and music hint attached to every wave (§9.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Pace {
    #[default]
    Teach,
    Pressure,
    Rest,
    Peak,
    MidBoss,
    Boss,
}

/// Every named attack pattern (§7.2, §10). `None` = no pattern running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PatternId {
    #[default]
    None,
    // Regular enemies.
    SkiffShot,
    LancerDive,
    RiserVolley,
    LoomFan,
    LoomCurtain,
    BastionBurst,
    BulwarkRing,
    BulwarkAimed,
    // Sentinel / Mk II.
    SentinelCrossfire,
    SentinelBloom,
    SentinelWingSweep,
    // Warden.
    WardenGateFan,
    WardenPodCrossfire,
    WardenHaloRing,
    WardenShutterWall,
    WardenTwinSpiral,
    WardenPodSweep,
    // Crucible.
    CrucibleSlagPour,
    CrucibleLadleToss,
    CrucibleFurnaceFan,
    CruciblePincerPour,
    CrucibleRiserDrop,
    CrucibleRivetStream,
    CrucibleSlagColumn,
    CrucibleMeltdownRings,
    CrucibleFanStream,
    CrucibleCoreSlag,
    // Megalith.
    MegalithLattice,
    MegalithLance,
    MegalithCoreFan,
    MegalithEclipse,
    MegalithMeridianPillars,
    MegalithRearGuard,
    MegalithCollapse,
    MegalithMeridianPillar,
    MegalithCoreLattice,
    MegalithOverload,
}

/// How an enemy moves (§9.2). Speeds in px/s, times in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Path {
    /// Straight down at v.
    Fall { v: f32 },
    /// Down at v; x = x0 + amp·sin(w·t).
    Sine { v: f32, amp: f32, w: f32 },
    /// Down, then at y 160 a quarter circle of radius 220 toward `to`.
    Sweep { to: Side, v: f32 },
    /// Down at 140 to `turn_y`, U-turn (r 48) toward the centre, up at 160.
    Hook { turn_y: f32 },
    /// Down at the kind's descent speed to y, weave ±amp for `time_s`,
    /// then exit upward.
    Hold { y: f32, time_s: f32, amp: f32 },
    /// Lancer: perch at y (from the top) or x (from a side), then dive.
    Perch { at: f32 },
    /// Across toward the far edge at v with a ±amp vertical sine (ω 2).
    Cross { v: f32, amp: f32 },
    /// Up at v.
    Rise { v: f32 },
    /// Rides the scroll.
    Ground,
}

/// Per-wave overrides (§9.1); `Ov::NONE` = { 1.0, None }.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ov {
    pub hp_mul: f32,
    pub pattern: Option<PatternId>,
}

impl Ov {
    pub const NONE: Ov = Ov {
        hp_mul: 1.0,
        pattern: None,
    };
}

/// Per-sector enemy tuning (§9.3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectorDefaults {
    /// Regular HP multiplier (not Motes).
    pub hp_mul: f32,
    pub lancer_dive: f32,
    /// S3: a 3-way Pellet (±15°, 210 px/s) when the dive starts.
    pub lancer_spread: bool,
    pub bastion_burst: u8,
    pub bastion_interval_s: f32,
    pub bastion_speed: f32,
    /// S3: each burst shot is a 3-way ±10°.
    pub bastion_spread: bool,
    pub loom_count: u8,
    pub loom_step_deg: f32,
    pub loom_speed: f32,
    pub loom_interval_s: f32,
    /// S3: alternate volleys offset 5°.
    pub loom_alternate: bool,
    /// Fractions of the crossing at which a Skiff fires.
    pub skiff_shots: &'static [f32],
    pub riser_count: u8,
    pub riser_spread_deg: f32,
    /// S3: a second volley 0.8 s later.
    pub riser_second: bool,
    pub bulwark_ring: u8,
    pub bulwark_aimed: u8,
    pub bulwark_aimed_step_deg: f32,
}

pub const S1_DEFAULTS: SectorDefaults = SectorDefaults {
    hp_mul: 1.0,
    lancer_dive: 420.0,
    lancer_spread: false,
    bastion_burst: 3,
    bastion_interval_s: 1.6,
    bastion_speed: 200.0,
    bastion_spread: false,
    loom_count: 5,
    loom_step_deg: 15.0,
    loom_speed: 150.0,
    loom_interval_s: 1.8,
    loom_alternate: false,
    skiff_shots: &[1.0 / 3.0],
    riser_count: 2,
    riser_spread_deg: 5.0,
    riser_second: false,
    bulwark_ring: 18,
    bulwark_aimed: 3,
    bulwark_aimed_step_deg: 12.0,
};

pub const S2_DEFAULTS: SectorDefaults = SectorDefaults {
    hp_mul: 1.5,
    lancer_dive: 460.0,
    lancer_spread: false,
    bastion_burst: 4,
    bastion_interval_s: 1.4,
    bastion_speed: 220.0,
    bastion_spread: false,
    loom_count: 7,
    loom_step_deg: 12.0,
    loom_speed: 160.0,
    loom_interval_s: 1.6,
    loom_alternate: false,
    skiff_shots: &[1.0 / 3.0, 2.0 / 3.0],
    riser_count: 3,
    riser_spread_deg: 8.0,
    riser_second: false,
    bulwark_ring: 22,
    bulwark_aimed: 3,
    bulwark_aimed_step_deg: 12.0,
};

pub const S3_DEFAULTS: SectorDefaults = SectorDefaults {
    hp_mul: 2.0,
    lancer_dive: 500.0,
    lancer_spread: true,
    bastion_burst: 3,
    bastion_interval_s: 1.3,
    bastion_speed: 230.0,
    bastion_spread: true,
    loom_count: 9,
    loom_step_deg: 10.0,
    loom_speed: 170.0,
    loom_interval_s: 1.4,
    loom_alternate: true,
    skiff_shots: &[0.25, 0.5, 0.75],
    riser_count: 3,
    riser_spread_deg: 8.0,
    riser_second: true,
    bulwark_ring: 26,
    bulwark_aimed: 5,
    bulwark_aimed_step_deg: 10.0,
};

/// The tuning of sector `n` (clamped to 1..=3).
pub fn defaults(n: u8) -> &'static SectorDefaults {
    match n {
        0 | 1 => &S1_DEFAULTS,
        2 => &S2_DEFAULTS,
        _ => &S3_DEFAULTS,
    }
}

// ---------------------------------------------------------------------
// Legacy v1 script (replaced by the §9 wave model in step 9).
// ---------------------------------------------------------------------

/// How a legacy wave's enemies enter the playfield.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryPattern {
    Line,
    Column,
    V,
}

/// One scripted group of enemies.
#[derive(Debug, Clone)]
pub struct LegacyWave {
    pub enemy: EnemyKind,
    pub count: u32,
    pub pattern: EntryPattern,
    /// Pixels between entries along the pattern.
    pub spacing: f32,
}

/// A legacy level: scroll speed, `(trigger_scroll_y, wave)` entries and
/// the scroll position at which the boss arrives.
#[derive(Debug, Clone)]
pub struct LevelScript {
    pub scroll_speed: f32,
    pub waves: Vec<(f32, LegacyWave)>,
    pub boss_trigger: f32,
    pub boss: BossKind,
}

/// Number of legacy levels.
pub const LEGACY_LEVELS: usize = 2;

/// 1-based legacy level lookup; `None` outside the range (never panics).
pub fn level(n: usize) -> Option<LevelScript> {
    match n {
        1 => Some(level_1()),
        2 => Some(level_2()),
        _ => None,
    }
}

fn w(enemy: EnemyKind, count: u32, pattern: EntryPattern, spacing: f32) -> LegacyWave {
    LegacyWave {
        enemy,
        count,
        pattern,
        spacing,
    }
}

fn level_1() -> LevelScript {
    use EnemyKind::*;
    use EntryPattern::*;
    LevelScript {
        scroll_speed: 40.0,
        waves: vec![
            (300.0, w(Mote, 5, Line, 40.0)),
            (650.0, w(Lancer, 3, V, 60.0)),
            (1000.0, w(Mote, 6, Line, 45.0)),
            (1350.0, w(Lancer, 4, V, 55.0)),
            (1700.0, w(Bastion, 2, Column, 220.0)),
            (2100.0, w(Mote, 5, Line, 40.0)),
            (2450.0, w(Bastion, 3, Line, 260.0)),
            (2800.0, w(Lancer, 5, V, 50.0)),
        ],
        boss_trigger: 3200.0,
        boss: BossKind::Warden,
    }
}

fn level_2() -> LevelScript {
    use EnemyKind::*;
    use EntryPattern::*;
    LevelScript {
        scroll_speed: 40.0,
        waves: vec![
            (200.0, w(Loom, 4, V, 70.0)),
            (420.0, w(Bastion, 4, Column, 100.0)),
            (650.0, w(Loom, 5, Line, 60.0)),
            (870.0, w(Bastion, 5, Line, 90.0)),
            (1090.0, w(Loom, 6, V, 55.0)),
            (1300.0, w(Bastion, 6, Column, 75.0)),
            (1520.0, w(Loom, 5, Line, 60.0)),
            (1730.0, w(Bastion, 7, Line, 70.0)),
        ],
        boss_trigger: 2200.0,
        boss: BossKind::Crucible,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_levels_exist_and_out_of_range_is_none() {
        assert!(level(1).is_some());
        assert!(level(2).is_some());
        assert!(level(0).is_none());
        assert!(level(3).is_none());
    }

    #[test]
    fn legacy_triggers_increase_and_end_before_the_boss() {
        for n in 1..=LEGACY_LEVELS {
            let s = level(n).unwrap();
            for pair in s.waves.windows(2) {
                assert!(pair[1].0 > pair[0].0);
            }
            assert!(s.waves.last().unwrap().0 < s.boss_trigger);
        }
    }
}
