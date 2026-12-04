//! Level data and the kinds shared by the sim, the scripts and the
//! render/audio contract (GAMEPLAY_DESIGN.md §9.1, §14). No wgpu/winit.
//!
//! Every field of every group is written out (no defaults): a reader sees
//! the whole wave, and `tests` check the totals against the spec.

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

/// How a group's members are laid out (§9.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Formation {
    Single,
    /// Explicit offsets along the edge, spawned `stagger_s` apart.
    At {
        xs: &'static [f32],
        stagger_s: f32,
    },
    /// Side by side along the edge, centred on the offset.
    Line {
        spacing: f32,
    },
    /// One behind another, entering through the same point.
    Column {
        spacing: f32,
    },
    /// A V pointing into the field.
    V {
        spacing: f32,
    },
    /// The same point, released every `interval_s`.
    Train {
        interval_s: f32,
    },
}

/// One group of a wave (§9.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Group {
    pub kind: EnemyKind,
    pub count: u32,
    pub edge: Edge,
    /// x for Top/Bottom, y for Left/Right; ignored by `At`.
    pub offset: f32,
    pub formation: Formation,
    pub path: Path,
    pub delay_s: f32,
    /// ⇋: a mirrored copy (600 − offset, or the opposite side).
    pub mirror: bool,
    pub ov: Ov,
}

/// A wave: its scroll trigger, pace and groups.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wave {
    /// Scroll px.
    pub trigger: f32,
    pub pace: Pace,
    pub groups: &'static [Group],
}

/// A sector's script (§9.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sector {
    pub name: &'static str,
    /// (from_px, px/s) segments.
    pub scroll: &'static [(f32, f32)],
    pub defaults: SectorDefaults,
    pub stock_cost: u32,
    pub waves: &'static [Wave],
    pub midboss: Option<(f32, BossKind)>,
    pub boss: (f32, BossKind),
}

impl Sector {
    /// Scroll speed at scroll position `y`.
    pub fn scroll_speed(&self, y: f32) -> f32 {
        self.scroll
            .iter()
            .rev()
            .find(|(from, _)| *from <= y)
            .map_or(0.0, |(_, v)| *v)
    }
}

/// Number of sectors.
pub const SECTORS: u8 = 3;

/// 1-based sector lookup; `None` outside 1..=3 (never panics).
pub fn sector(n: u8) -> Option<Sector> {
    match n {
        1 => Some(SECTOR_1),
        2 => Some(SECTOR_2),
        3 => Some(SECTOR_3),
        _ => None,
    }
}

// --- Notation helpers: every parameter stays explicit at the call site.

#[allow(clippy::too_many_arguments)]
const fn g(
    kind: EnemyKind,
    count: u32,
    edge: Edge,
    offset: f32,
    formation: Formation,
    path: Path,
    delay_s: f32,
    mirror: bool,
    ov: Ov,
) -> Group {
    Group {
        kind,
        count,
        edge,
        offset,
        formation,
        path,
        delay_s,
        mirror,
        ov,
    }
}

const fn w(trigger: f32, pace: Pace, groups: &'static [Group]) -> Wave {
    Wave {
        trigger,
        pace,
        groups,
    }
}

use EnemyKind::*;
use Formation::*;

const N: Ov = Ov::NONE;
const NO: bool = false;
const MIR: bool = true;
const T: Edge = Edge::Top;
const B: Edge = Edge::Bottom;
const L: Edge = Edge::Left;
const R: Edge = Edge::Right;
const SINGLE: Formation = Formation::Single;
const fn at(xs: &'static [f32]) -> Formation {
    At { xs, stagger_s: 0.0 }
}
const fn fall(v: f32) -> Path {
    Path::Fall { v }
}
const fn sine(v: f32, amp: f32, w: f32) -> Path {
    Path::Sine { v, amp, w }
}
const fn sweep_r(v: f32) -> Path {
    Path::Sweep { to: Side::Right, v }
}
const fn hook(turn_y: f32) -> Path {
    Path::Hook { turn_y }
}
const fn hold(y: f32, time_s: f32, amp: f32) -> Path {
    Path::Hold { y, time_s, amp }
}
const fn perch(at: f32) -> Path {
    Path::Perch { at }
}
const fn cross(v: f32, amp: f32) -> Path {
    Path::Cross { v, amp }
}
const fn rise(v: f32) -> Path {
    Path::Rise { v }
}
const GROUND: Path = Path::Ground;
const CURTAIN: Ov = Ov {
    hp_mul: 2.0,
    pattern: Some(PatternId::LoomCurtain),
};

/// Sector 1 — Halo Drift (§9.4).
pub const SECTOR_1: Sector = Sector {
    name: "HALO DRIFT",
    scroll: &[(0.0, 50.0)],
    defaults: S1_DEFAULTS,
    stock_cost: 800,
    midboss: None,
    boss: (6250.0, BossKind::Warden),
    waves: &[
        w(
            250.0,
            Pace::Teach,
            &[g(
                Mote,
                5,
                T,
                300.0,
                Line { spacing: 56.0 },
                fall(90.0),
                0.0,
                NO,
                N,
            )],
        ),
        w(
            550.0,
            Pace::Teach,
            &[g(
                Mote,
                6,
                T,
                120.0,
                Train { interval_s: 0.3 },
                sweep_r(150.0),
                0.0,
                MIR,
                N,
            )],
        ),
        w(
            900.0,
            Pace::Teach,
            &[g(
                Lancer,
                2,
                T,
                0.0,
                at(&[150.0, 450.0]),
                perch(130.0),
                0.0,
                NO,
                N,
            )],
        ),
        w(
            1250.0,
            Pace::Teach,
            &[
                g(
                    Mote,
                    8,
                    T,
                    300.0,
                    V { spacing: 44.0 },
                    sine(80.0, 40.0, 2.0),
                    0.0,
                    NO,
                    N,
                ),
                g(Lancer, 1, T, 300.0, SINGLE, perch(110.0), 2.0, NO, N),
            ],
        ),
        w(
            1600.0,
            Pace::Teach,
            &[g(
                Bastion,
                2,
                T,
                0.0,
                at(&[150.0, 450.0]),
                GROUND,
                0.0,
                NO,
                N,
            )],
        ),
        w(
            2000.0,
            Pace::Teach,
            &[g(
                Loom,
                2,
                T,
                0.0,
                at(&[180.0, 420.0]),
                hold(170.0, 8.0, 50.0),
                0.0,
                NO,
                CURTAIN,
            )],
        ),
        w(
            2350.0,
            Pace::Pressure,
            &[
                g(
                    Bastion,
                    3,
                    T,
                    0.0,
                    at(&[100.0, 300.0, 500.0]),
                    GROUND,
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Mote,
                    6,
                    T,
                    300.0,
                    Line { spacing: 60.0 },
                    sine(80.0, 40.0, 2.0),
                    1.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            2700.0,
            Pace::Pressure,
            &[
                g(
                    Loom,
                    1,
                    T,
                    300.0,
                    SINGLE,
                    hold(150.0, 7.0, 80.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Lancer,
                    3,
                    T,
                    0.0,
                    At {
                        xs: &[100.0, 300.0, 500.0],
                        stagger_s: 0.5,
                    },
                    perch(120.0),
                    2.5,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            3050.0,
            Pace::Rest,
            &[g(
                Mote,
                6,
                T,
                150.0,
                Column { spacing: 36.0 },
                hook(380.0),
                0.0,
                MIR,
                N,
            )],
        ),
        w(
            3400.0,
            Pace::Teach,
            &[
                g(
                    Skiff,
                    5,
                    L,
                    690.0,
                    Train { interval_s: 0.4 },
                    cross(170.0, 20.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Mote,
                    6,
                    T,
                    300.0,
                    Line { spacing: 56.0 },
                    fall(90.0),
                    1.5,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            3800.0,
            Pace::Pressure,
            &[
                g(
                    Loom,
                    2,
                    T,
                    0.0,
                    at(&[150.0, 450.0]),
                    hold(160.0, 6.0, 50.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Bastion,
                    2,
                    T,
                    300.0,
                    Column { spacing: 160.0 },
                    GROUND,
                    0.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            4200.0,
            Pace::Teach,
            &[
                g(
                    Riser,
                    3,
                    B,
                    90.0,
                    Train { interval_s: 0.6 },
                    rise(150.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Riser,
                    3,
                    B,
                    510.0,
                    Train { interval_s: 0.6 },
                    rise(150.0),
                    2.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            4550.0,
            Pace::Pressure,
            &[
                g(Bastion, 2, T, 0.0, at(&[120.0, 480.0]), GROUND, 0.0, NO, N),
                g(
                    Skiff,
                    4,
                    R,
                    560.0,
                    Train { interval_s: 0.4 },
                    cross(170.0, 20.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Lancer,
                    2,
                    T,
                    0.0,
                    at(&[250.0, 350.0]),
                    perch(130.0),
                    3.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            4900.0,
            Pace::Rest,
            &[g(
                Mote,
                10,
                T,
                300.0,
                V { spacing: 40.0 },
                sine(80.0, 40.0, 2.0),
                0.0,
                NO,
                N,
            )],
        ),
        w(
            5200.0,
            Pace::Peak,
            &[
                g(
                    Bulwark,
                    1,
                    T,
                    300.0,
                    SINGLE,
                    hold(150.0, 9.0, 60.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Mote,
                    4,
                    T,
                    100.0,
                    Train { interval_s: 0.3 },
                    sweep_r(150.0),
                    1.0,
                    MIR,
                    N,
                ),
            ],
        ),
        w(
            5750.0,
            Pace::Peak,
            &[
                g(
                    Loom,
                    2,
                    T,
                    0.0,
                    at(&[150.0, 450.0]),
                    hold(180.0, 6.0, 40.0),
                    0.0,
                    NO,
                    N,
                ),
                g(Bastion, 2, T, 0.0, at(&[80.0, 520.0]), GROUND, 0.0, NO, N),
                g(
                    Riser,
                    2,
                    B,
                    0.0,
                    at(&[200.0, 400.0]),
                    rise(150.0),
                    1.5,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            6050.0,
            Pace::Rest,
            &[g(
                Mote,
                6,
                T,
                300.0,
                Line { spacing: 60.0 },
                fall(90.0),
                0.0,
                NO,
                N,
            )],
        ),
    ],
};

/// Sector 2 — Foundry Ward (§9.5).
pub const SECTOR_2: Sector = Sector {
    name: "FOUNDRY WARD",
    scroll: &[(0.0, 60.0), (5600.0, 90.0), (7800.0, 60.0)],
    defaults: S2_DEFAULTS,
    stock_cost: 1200,
    midboss: Some((3840.0, BossKind::Sentinel)),
    boss: (8400.0, BossKind::Crucible),
    waves: &[
        w(
            360.0,
            Pace::Teach,
            &[
                g(
                    Mote,
                    8,
                    T,
                    300.0,
                    V { spacing: 44.0 },
                    sine(80.0, 40.0, 2.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Skiff,
                    4,
                    L,
                    690.0,
                    Train { interval_s: 0.4 },
                    cross(170.0, 20.0),
                    1.5,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            780.0,
            Pace::Pressure,
            &[
                g(
                    Bastion,
                    3,
                    T,
                    0.0,
                    at(&[150.0, 300.0, 450.0]),
                    GROUND,
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Mote,
                    6,
                    T,
                    100.0,
                    Train { interval_s: 0.3 },
                    sweep_r(150.0),
                    0.0,
                    MIR,
                    N,
                ),
            ],
        ),
        w(
            1200.0,
            Pace::Pressure,
            &[
                g(
                    Skiff,
                    5,
                    R,
                    660.0,
                    Train { interval_s: 0.35 },
                    cross(170.0, 20.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Skiff,
                    5,
                    L,
                    520.0,
                    Train { interval_s: 0.35 },
                    cross(170.0, 20.0),
                    1.2,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            1620.0,
            Pace::Pressure,
            &[
                g(
                    Loom,
                    2,
                    T,
                    0.0,
                    at(&[200.0, 400.0]),
                    hold(160.0, 6.0, 60.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Lancer,
                    2,
                    T,
                    0.0,
                    at(&[100.0, 500.0]),
                    perch(140.0),
                    2.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            2040.0,
            Pace::Teach,
            &[
                g(
                    Riser,
                    4,
                    B,
                    120.0,
                    Train { interval_s: 0.5 },
                    rise(150.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Riser,
                    4,
                    B,
                    480.0,
                    Train { interval_s: 0.5 },
                    rise(150.0),
                    1.5,
                    NO,
                    N,
                ),
                g(
                    Mote,
                    6,
                    T,
                    300.0,
                    Line { spacing: 56.0 },
                    fall(90.0),
                    0.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            2460.0,
            Pace::Peak,
            &[
                g(
                    Bulwark,
                    1,
                    T,
                    300.0,
                    SINGLE,
                    hold(140.0, 9.0, 80.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Skiff,
                    4,
                    L,
                    700.0,
                    Train { interval_s: 0.4 },
                    cross(170.0, 20.0),
                    2.0,
                    MIR,
                    N,
                ),
            ],
        ),
        w(
            2940.0,
            Pace::Pressure,
            &[
                g(
                    Bastion,
                    4,
                    T,
                    0.0,
                    at(&[80.0, 220.0, 380.0, 520.0]),
                    GROUND,
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Lancer,
                    3,
                    T,
                    300.0,
                    Train { interval_s: 0.6 },
                    perch(120.0),
                    2.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            3420.0,
            Pace::Rest,
            &[g(
                Mote,
                7,
                T,
                150.0,
                Column { spacing: 34.0 },
                hook(420.0),
                0.0,
                MIR,
                N,
            )],
        ),
        w(
            4080.0,
            Pace::Rest,
            &[g(
                Mote,
                10,
                T,
                300.0,
                V { spacing: 40.0 },
                sine(80.0, 40.0, 2.0),
                0.0,
                NO,
                N,
            )],
        ),
        w(
            4440.0,
            Pace::Pressure,
            &[
                g(
                    Loom,
                    3,
                    T,
                    0.0,
                    at(&[120.0, 300.0, 480.0]),
                    hold(170.0, 6.0, 40.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Riser,
                    3,
                    B,
                    300.0,
                    Train { interval_s: 0.5 },
                    rise(150.0),
                    2.5,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            4860.0,
            Pace::Pressure,
            &[
                g(
                    Skiff,
                    6,
                    L,
                    680.0,
                    Train { interval_s: 0.3 },
                    cross(170.0, 20.0),
                    0.0,
                    MIR,
                    N,
                ),
                g(Bastion, 2, T, 0.0, at(&[150.0, 450.0]), GROUND, 0.0, NO, N),
            ],
        ),
        w(
            5280.0,
            Pace::Teach,
            &[
                g(
                    Lancer,
                    2,
                    L,
                    180.0,
                    Train { interval_s: 0.4 },
                    perch(80.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Lancer,
                    2,
                    R,
                    180.0,
                    Train { interval_s: 0.4 },
                    perch(520.0),
                    0.8,
                    NO,
                    N,
                ),
                g(
                    Mote,
                    8,
                    T,
                    300.0,
                    V { spacing: 40.0 },
                    sine(80.0, 40.0, 2.0),
                    0.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            5700.0,
            Pace::Pressure,
            &[
                g(
                    Bastion,
                    4,
                    T,
                    0.0,
                    at(&[100.0, 250.0, 350.0, 500.0]),
                    GROUND,
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Lancer,
                    2,
                    T,
                    0.0,
                    at(&[150.0, 450.0]),
                    perch(130.0),
                    1.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            6150.0,
            Pace::Pressure,
            &[
                g(
                    Riser,
                    5,
                    B,
                    100.0,
                    Train { interval_s: 0.4 },
                    rise(150.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Riser,
                    5,
                    B,
                    500.0,
                    Train { interval_s: 0.4 },
                    rise(150.0),
                    1.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            6600.0,
            Pace::Peak,
            &[
                g(
                    Bulwark,
                    2,
                    T,
                    0.0,
                    at(&[170.0, 430.0]),
                    hold(150.0, 7.0, 40.0),
                    0.0,
                    NO,
                    N,
                ),
                g(Bastion, 2, T, 0.0, at(&[60.0, 540.0]), GROUND, 0.0, NO, N),
            ],
        ),
        w(
            7350.0,
            Pace::Peak,
            &[
                g(
                    Loom,
                    3,
                    T,
                    0.0,
                    at(&[150.0, 300.0, 450.0]),
                    hold(180.0, 6.0, 40.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Riser,
                    2,
                    B,
                    200.0,
                    Train { interval_s: 0.6 },
                    rise(150.0),
                    2.0,
                    NO,
                    N,
                ),
                g(
                    Riser,
                    2,
                    B,
                    400.0,
                    Train { interval_s: 0.6 },
                    rise(150.0),
                    2.3,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            7800.0,
            Pace::Rest,
            &[g(
                Mote,
                6,
                T,
                150.0,
                Column { spacing: 34.0 },
                hook(400.0),
                0.0,
                MIR,
                N,
            )],
        ),
    ],
};

/// Sector 3 — The Core (§9.6).
pub const SECTOR_3: Sector = Sector {
    name: "THE CORE",
    scroll: &[(0.0, 70.0), (6000.0, 100.0), (9000.0, 70.0)],
    defaults: S3_DEFAULTS,
    stock_cost: 1600,
    midboss: Some((3900.0, BossKind::SentinelMk2)),
    boss: (10200.0, BossKind::Megalith),
    waves: &[
        w(
            420.0,
            Pace::Pressure,
            &[
                g(
                    Mote,
                    10,
                    T,
                    300.0,
                    V { spacing: 40.0 },
                    sine(80.0, 40.0, 2.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Lancer,
                    2,
                    T,
                    0.0,
                    at(&[150.0, 450.0]),
                    perch(130.0),
                    1.5,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            910.0,
            Pace::Pressure,
            &[
                g(
                    Bastion,
                    4,
                    T,
                    0.0,
                    at(&[100.0, 250.0, 350.0, 500.0]),
                    GROUND,
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Skiff,
                    5,
                    L,
                    690.0,
                    Train { interval_s: 0.35 },
                    cross(170.0, 20.0),
                    2.0,
                    MIR,
                    N,
                ),
            ],
        ),
        w(
            1400.0,
            Pace::Pressure,
            &[
                g(
                    Loom,
                    3,
                    T,
                    0.0,
                    at(&[120.0, 300.0, 480.0]),
                    hold(160.0, 6.0, 50.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Riser,
                    3,
                    B,
                    300.0,
                    Train { interval_s: 0.5 },
                    rise(150.0),
                    2.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            1890.0,
            Pace::Pressure,
            &[
                g(
                    Lancer,
                    3,
                    L,
                    160.0,
                    Train { interval_s: 0.5 },
                    perch(80.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Lancer,
                    3,
                    R,
                    160.0,
                    Train { interval_s: 0.5 },
                    perch(520.0),
                    0.25,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            2380.0,
            Pace::Rest,
            &[g(
                Mote,
                7,
                T,
                150.0,
                Column { spacing: 34.0 },
                hook(420.0),
                0.0,
                MIR,
                N,
            )],
        ),
        w(
            2800.0,
            Pace::Peak,
            &[
                g(
                    Bulwark,
                    1,
                    T,
                    300.0,
                    SINGLE,
                    hold(140.0, 9.0, 60.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Skiff,
                    6,
                    R,
                    700.0,
                    Train { interval_s: 0.3 },
                    cross(170.0, 20.0),
                    1.0,
                    MIR,
                    N,
                ),
                g(
                    Riser,
                    2,
                    B,
                    0.0,
                    at(&[100.0, 500.0]),
                    rise(150.0),
                    3.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            3360.0,
            Pace::Pressure,
            &[
                g(
                    Loom,
                    2,
                    T,
                    0.0,
                    at(&[200.0, 400.0]),
                    hold(170.0, 5.0, 40.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Lancer,
                    2,
                    T,
                    0.0,
                    at(&[150.0, 450.0]),
                    perch(120.0),
                    2.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            4180.0,
            Pace::Rest,
            &[g(
                Mote,
                12,
                T,
                300.0,
                V { spacing: 36.0 },
                sine(80.0, 40.0, 2.0),
                0.0,
                NO,
                N,
            )],
        ),
        w(
            4600.0,
            Pace::Pressure,
            &[
                g(
                    Riser,
                    6,
                    B,
                    150.0,
                    Train { interval_s: 0.35 },
                    rise(150.0),
                    0.0,
                    MIR,
                    N,
                ),
                g(
                    Lancer,
                    2,
                    T,
                    300.0,
                    Train { interval_s: 0.8 },
                    perch(130.0),
                    2.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            5090.0,
            Pace::Pressure,
            &[
                g(
                    Loom,
                    4,
                    T,
                    0.0,
                    at(&[100.0, 233.0, 367.0, 500.0]),
                    hold(170.0, 6.0, 30.0),
                    0.0,
                    NO,
                    N,
                ),
                g(Bastion, 2, T, 0.0, at(&[50.0, 550.0]), GROUND, 0.0, NO, N),
            ],
        ),
        w(
            5580.0,
            Pace::Pressure,
            &[
                g(
                    Skiff,
                    8,
                    L,
                    690.0,
                    Train { interval_s: 0.3 },
                    cross(170.0, 20.0),
                    0.0,
                    MIR,
                    N,
                ),
                g(
                    Mote,
                    8,
                    T,
                    300.0,
                    V { spacing: 40.0 },
                    sine(80.0, 40.0, 2.0),
                    0.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            6100.0,
            Pace::Peak,
            &[
                g(
                    Bulwark,
                    2,
                    T,
                    0.0,
                    at(&[150.0, 450.0]),
                    hold(140.0, 8.0, 30.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Riser,
                    4,
                    B,
                    300.0,
                    Train { interval_s: 0.4 },
                    rise(150.0),
                    3.0,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            6700.0,
            Pace::Pressure,
            &[
                g(
                    Bastion,
                    6,
                    T,
                    300.0,
                    Line { spacing: 100.0 },
                    GROUND,
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Lancer,
                    3,
                    T,
                    300.0,
                    Train { interval_s: 0.5 },
                    perch(130.0),
                    1.5,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            7300.0,
            Pace::Pressure,
            &[
                g(
                    Skiff,
                    6,
                    L,
                    560.0,
                    Train { interval_s: 0.3 },
                    cross(170.0, 20.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Skiff,
                    6,
                    R,
                    680.0,
                    Train { interval_s: 0.3 },
                    cross(170.0, 20.0),
                    1.0,
                    NO,
                    N,
                ),
                g(
                    Riser,
                    2,
                    B,
                    0.0,
                    at(&[100.0, 500.0]),
                    rise(150.0),
                    2.5,
                    NO,
                    N,
                ),
            ],
        ),
        w(
            7900.0,
            Pace::Rest,
            &[g(
                Mote,
                7,
                T,
                150.0,
                Column { spacing: 34.0 },
                hook(420.0),
                0.0,
                MIR,
                N,
            )],
        ),
        w(
            8400.0,
            Pace::Peak,
            &[
                g(
                    Bulwark,
                    1,
                    T,
                    300.0,
                    SINGLE,
                    hold(130.0, 7.0, 40.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Loom,
                    2,
                    T,
                    0.0,
                    at(&[120.0, 480.0]),
                    hold(200.0, 6.0, 30.0),
                    1.0,
                    NO,
                    N,
                ),
                g(Lancer, 1, L, 200.0, SINGLE, perch(80.0), 3.0, MIR, N),
            ],
        ),
        w(
            9150.0,
            Pace::Peak,
            &[
                g(
                    Bulwark,
                    2,
                    T,
                    0.0,
                    at(&[170.0, 430.0]),
                    hold(150.0, 8.0, 30.0),
                    0.0,
                    NO,
                    N,
                ),
                g(
                    Loom,
                    2,
                    T,
                    0.0,
                    at(&[200.0, 400.0]),
                    hold(220.0, 6.0, 60.0),
                    2.0,
                    NO,
                    N,
                ),
                g(
                    Mote,
                    5,
                    T,
                    100.0,
                    Train { interval_s: 0.3 },
                    sweep_r(150.0),
                    0.0,
                    MIR,
                    N,
                ),
            ],
        ),
        w(
            9700.0,
            Pace::Rest,
            &[g(
                Mote,
                8,
                T,
                300.0,
                Line { spacing: 50.0 },
                fall(90.0),
                0.0,
                NO,
                N,
            )],
        ),
    ],
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::enemies::stats;

    /// (enemies, credits, base kill score) of a sector, mirrors included.
    pub(crate) fn totals(s: &Sector) -> (u32, u32, u32) {
        let mut out = (0, 0, 0);
        for g in s.waves.iter().flat_map(|w| w.groups) {
            let n = g.count * if g.mirror { 2 } else { 1 };
            let st = stats(g.kind);
            out.0 += n;
            out.1 += n * st.credits;
            out.2 += n * st.score;
        }
        out
    }

    #[test]
    fn sectors_exist_and_out_of_range_is_none() {
        for n in 1..=SECTORS {
            assert!(sector(n).is_some());
        }
        assert!(sector(0).is_none());
        assert!(sector(4).is_none());
    }

    #[test]
    fn sector_totals_match_the_spec() {
        assert_eq!(totals(&SECTOR_1), (117, 767, 33_300));
        assert_eq!(totals(&SECTOR_2), (166, 1_337, 61_900));
        assert_eq!(totals(&SECTOR_3), (197, 1_749, 84_800));
    }

    /// Per-kind counts (§9.5, §9.6), Mote … Bulwark.
    fn kinds(s: &Sector) -> [u32; 7] {
        let mut out = [0; 7];
        for g in s.waves.iter().flat_map(|w| w.groups) {
            let i = EnemyKind::ALL.iter().position(|&k| k == g.kind).unwrap();
            out[i] += g.count * if g.mirror { 2 } else { 1 };
        }
        out
    }

    #[test]
    fn sector_rosters_match_the_spec() {
        assert_eq!(kinds(&SECTOR_2), [70, 34, 11, 25, 8, 15, 3]);
        assert_eq!(kinds(&SECTOR_3), [76, 50, 17, 23, 13, 12, 6]);
    }

    #[test]
    fn midboss_triggers_fall_between_waves_and_after_a_clear_gap() {
        for s in [SECTOR_2, SECTOR_3] {
            let (at, _) = s.midboss.unwrap();
            assert!(s.waves.iter().any(|w| w.trigger < at));
            assert!(s.waves.iter().any(|w| w.trigger > at));
            assert!(s.waves.iter().all(|w| (w.trigger - at).abs() >= 240.0));
        }
    }

    #[test]
    fn triggers_increase_and_every_at_list_matches_its_count() {
        for n in 1..=SECTORS {
            let s = sector(n).unwrap();
            for pair in s.waves.windows(2) {
                assert!(pair[1].trigger > pair[0].trigger);
            }
            assert!(s.waves.iter().all(|w| w.trigger < s.boss.0));
            for g in s.waves.iter().flat_map(|w| w.groups) {
                if let Formation::At { xs, .. } = g.formation {
                    assert_eq!(xs.len() as u32, g.count, "{g:?}");
                }
                assert!(g.count > 0 && g.delay_s >= 0.0);
            }
        }
    }
}
