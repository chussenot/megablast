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
