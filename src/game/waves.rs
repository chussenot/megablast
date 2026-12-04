//! The wave scheduler (§9.1): scroll segments, wave triggers, group
//! layout (formations, mirror, stagger, delays), edge warnings (§7.3
//! rule 3), group fire stagger (§7.3 rule 9) and the boss gates.

use super::boss::Boss;
use super::enemies::{self, Leaving};
use super::{Game, GameState, Hint, PlayPhase, PLAYFIELD_WIDTH};
use crate::events::GameEvent;
use crate::levels::{
    BossKind, Edge, EnemyKind, Formation, Group, Ov, Pace, Path, Sector, SectorDefaults, Side,
};

/// A chevron shown at an entry point before enemies arrive (§7.3 rule 3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeWarning {
    pub edge: Edge,
    /// x for Top/Bottom, y for Left/Right.
    pub offset: f32,
    pub ticks_left: u16,
    pub duration: u16,
    pub kind: EnemyKind,
}

/// Side, Bottom entries: 1.2 s; non-Mote Top entries: 0.6 s (§7.3 rule 3).
pub const SIDE_WARNING_TICKS: u16 = 144;
pub const TOP_WARNING_TICKS: u16 = 72;
/// Gate limits (§9.1): 3 s before a mid-boss, 5 s before a boss.
pub const MIDBOSS_GATE_TICKS: u32 = 360;
pub const BOSS_GATE_TICKS: u32 = 600;
/// WARNING + entrance (§12): 2.0 s / 3.0 s.
pub const MIDBOSS_WARNING_TICKS: u32 = 240;
pub const BOSS_WARNING_TICKS: u32 = 360;

/// Megablast hint: S1, t ≥ 20 s, ≥ 12 enemy bullets (§9.7).
pub const MEGABLAST_HINT_TICKS: u32 = 20 * 120;
pub const MEGABLAST_HINT_BULLETS: usize = 12;

const TPS: f32 = 120.0;

fn secs(s: f32) -> u32 {
    (s * TPS).round() as u32
}

/// The chevron a group entering from `edge` needs (0: none).
pub fn warning_ticks(kind: EnemyKind, edge: Edge) -> u16 {
    match edge {
        Edge::Top if kind == EnemyKind::Mote => 0,
        Edge::Top => TOP_WARNING_TICKS,
        _ => SIDE_WARNING_TICKS,
    }
}

/// One enemy the scheduler will release.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpawnOrder {
    pub kind: EnemyKind,
    pub edge: Edge,
    pub offset: f32,
    /// Extra distance outside the edge (Column, V).
    pub depth: f32,
    pub path: Path,
    pub ov: Ov,
    /// Initial fire timer (§7.3 rule 9).
    pub stagger: u16,
}

impl SpawnOrder {
    /// The spawn point: r + 4 outside the edge, plus `depth` (§7.3 rule 2).
    pub fn position(&self) -> (f32, f32) {
        let r = enemies::stats(self.kind).radius;
        let (x, y) = enemies::entry_point(self.edge, self.offset, r);
        let d = self.depth;
        match self.edge {
            Edge::Top => (x, y - d),
            Edge::Bottom => (x, y + d),
            Edge::Left => (x - d, y),
            Edge::Right => (x + d, y),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Action {
    Warn(EdgeWarning),
    Spawn(SpawnOrder),
}

/// The mirrored copy of a group (§9.1): 600 − offset on Top/Bottom (each
/// `At` x is flipped in `members`), the opposite side on Left/Right;
/// Sweep and side Perch flipped (Cross follows its edge).
fn mirrored(g: &Group) -> Group {
    let mut m = *g;
    match g.edge {
        Edge::Top | Edge::Bottom => m.offset = PLAYFIELD_WIDTH - g.offset,
        Edge::Left => m.edge = Edge::Right,
        Edge::Right => m.edge = Edge::Left,
    }
    m.path = match g.path {
        Path::Sweep { to, v } => {
            let to = if to == Side::Right {
                Side::Left
            } else {
                Side::Right
            };
            Path::Sweep { to, v }
        }
        Path::Perch { at } if m.edge != g.edge => Path::Perch {
            at: PLAYFIELD_WIDTH - at,
        },
        p => p,
    };
    m
}

/// Every member of a group: (offset, depth, release tick, path).
fn members(g: &Group, flip_at: bool) -> Vec<(f32, f32, u32, Path)> {
    let n = g.count as usize;
    let centred = |i: usize| i as f32 - (n as f32 - 1.0) / 2.0;
    (0..n)
        .map(|i| {
            let (offset, depth, release) = match g.formation {
                Formation::Single => (g.offset, 0.0, 0),
                Formation::At { xs, stagger_s } => {
                    let x = xs[i.min(xs.len() - 1)];
                    let x = if flip_at { PLAYFIELD_WIDTH - x } else { x };
                    (x, 0.0, secs(stagger_s * i as f32))
                }
                Formation::Line { spacing } => (g.offset + centred(i) * spacing, 0.0, 0),
                Formation::Column { spacing } => (g.offset, i as f32 * spacing, 0),
                Formation::V { spacing } => {
                    let c = centred(i);
                    (g.offset + c * spacing, c.abs() * spacing, 0)
                }
                Formation::Train { interval_s } => (g.offset, 0.0, secs(interval_s * i as f32)),
            };
            // In a Train, member i perches 40·i px further in (§9.2).
            let path = match (g.path, g.formation) {
                (Path::Perch { at }, Formation::Train { .. }) => {
                    let s = if g.edge == Edge::Right { -1.0 } else { 1.0 };
                    Path::Perch {
                        at: at + s * 40.0 * i as f32,
                    }
                }
                (p, _) => p,
            };
            (offset, depth, release, path)
        })
        .collect()
}

/// A sector's scroll clock, wave triggers and pending releases.
pub struct Scheduler {
    pub sector: Sector,
    next_wave: usize,
    /// Ticks this scheduler has run (pause and hitstop excluded).
    ticks: u32,
    /// Ticks `scroll_y` advanced (holds excluded).
    pub(crate) scroll_ticks: u32,
    pending: Vec<(u32, Action)>,
    /// `scroll_y` is frozen (from a gate until the mid-boss leaves).
    pub(crate) held: bool,
    midboss_done: bool,
}

impl Scheduler {
    pub fn new(sector: Sector) -> Self {
        Self {
            sector,
            next_wave: 0,
            ticks: 0,
            scroll_ticks: 0,
            pending: Vec::new(),
            held: false,
            midboss_done: sector.midboss.is_none(),
        }
    }

    /// The scroll speed at `scroll_y`, 0 during a hold.
    pub fn scroll_speed(&self, scroll_y: f32) -> f32 {
        if self.held {
            0.0
        } else {
            self.sector.scroll_speed(scroll_y)
        }
    }

    /// Queues every group (mirrors included): warnings first, each spawn
    /// after its chevron.
    fn arm(&mut self, groups: &[Group], def: &SectorDefaults) {
        for g in groups {
            let copies: &[bool] = if g.mirror { &[false, true] } else { &[false] };
            for &mirror in copies {
                let group = if mirror { mirrored(g) } else { *g };
                let start = self.ticks + secs(g.delay_s);
                let warn = warning_ticks(g.kind, group.edge);
                let list = members(&group, mirror);
                let interval = enemies::fire_interval(g.kind, def) as usize;
                let n = list.len();
                let mut warned: Vec<f32> = Vec::new();
                for (i, (offset, depth, release, path)) in list.into_iter().enumerate() {
                    if warn > 0 && !warned.contains(&offset) {
                        warned.push(offset);
                        let w = EdgeWarning {
                            edge: group.edge,
                            offset,
                            ticks_left: warn,
                            duration: warn,
                            kind: g.kind,
                        };
                        self.pending.push((start + release, Action::Warn(w)));
                    }
                    let order = SpawnOrder {
                        kind: g.kind,
                        edge: group.edge,
                        offset,
                        depth,
                        path,
                        ov: g.ov,
                        stagger: (interval * i / n) as u16,
                    };
                    let at = start + warn as u32 + release;
                    self.pending.push((at, Action::Spawn(order)));
                }
            }
        }
    }

    /// Advances one tick at `scroll_y`: arms the waves whose trigger was
    /// reached and returns the releases now due, in queue order.
    fn update(&mut self, scroll_y: f32, def: &SectorDefaults) -> (Vec<Action>, Option<Pace>) {
        let mut pace = None;
        while let Some(w) = self.sector.waves.get(self.next_wave) {
            if w.trigger > scroll_y {
                break;
            }
            pace = Some(w.pace);
            self.arm(w.groups, def);
            self.next_wave += 1;
        }
        let now = self.ticks;
        let mut due = Vec::new();
        self.pending.retain(|(at, a)| {
            let ready = *at <= now;
            if ready {
                due.push(*a);
            }
            !ready
        });
        self.ticks += 1;
        (due, pace)
    }

    /// Every wave is armed and every release made.
    pub fn is_done(&self) -> bool {
        self.next_wave >= self.sector.waves.len() && self.pending.is_empty()
    }
}

impl Game {
    /// Step 3 of the tick: `scroll_y` follows the sector's segments and is
    /// frozen during a hold; far layers (`bg_scroll_y`) keep drifting.
    pub(crate) fn advance_scroll(&mut self, dt: f32) -> f32 {
        let s = &mut self.scheduler;
        self.scroll_speed = s.scroll_speed(self.scroll_y);
        let drift = s.sector.scroll_speed(self.scroll_y);
        if !s.held {
            s.scroll_ticks += 1;
        }
        let dy = self.scroll_speed * dt;
        self.scroll_y += dy;
        self.bg_scroll_y += drift * dt;
        dy
    }

    /// Step 11 of the tick: releases, edge warnings, gates and the
    /// WARNING + entrance of a boss.
    pub(crate) fn tick_scheduler(&mut self) {
        for w in &mut self.edge_warnings {
            w.ticks_left = w.ticks_left.saturating_sub(1);
        }
        self.edge_warnings.retain(|w| w.ticks_left > 0);
        self.check_hints();
        match self.state {
            GameState::SectorIntro | GameState::Playing(PlayPhase::Waves) => self.tick_waves(),
            GameState::Playing(PlayPhase::MidBossGate) => self.tick_gate(MIDBOSS_GATE_TICKS),
            GameState::Playing(PlayPhase::BossGate) => self.tick_gate(BOSS_GATE_TICKS),
            GameState::Playing(PlayPhase::MidBossWarning) => {
                self.tick_warning(MIDBOSS_WARNING_TICKS, PlayPhase::MidBoss)
            }
            GameState::Playing(PlayPhase::BossWarning) => {
                self.tick_warning(BOSS_WARNING_TICKS, PlayPhase::Boss)
            }
            _ => {}
        }
    }

    /// The Megablast and Focus hints (§9.7).
    fn check_hints(&mut self) {
        if self.sector == 1
            && self.scheduler.scroll_ticks >= MEGABLAST_HINT_TICKS
            && self.megablast.stocks >= 1
            && self.enemy_bullets.len() >= MEGABLAST_HINT_BULLETS
        {
            self.show_hint(Hint::Megablast);
        }
        let loom_telegraph = self.enemies.iter().any(|e| {
            e.kind == EnemyKind::Loom
                && e.pattern != Some(crate::levels::PatternId::LoomCurtain)
                && e.telegraph.is_some_and(|t| t.ticks == 0)
        });
        if loom_telegraph {
            self.show_hint(Hint::Focus);
        }
        // The first money run (Hook path) while its chips are on screen.
        let money_run = self
            .enemies
            .iter()
            .any(|e| matches!(e.motion.path, Path::Hook { .. }));
        if money_run && self.has_chips() {
            self.show_hint(Hint::CollectLine);
        }
    }

    fn set_pace(&mut self, pace: Pace) {
        if self.pace != pace {
            self.pace = pace;
            self.events.push(GameEvent::PaceChanged { pace });
        }
    }

    fn tick_waves(&mut self) {
        let def = crate::levels::defaults(self.sector);
        let (due, pace) = self.scheduler.update(self.scroll_y, def);
        if let Some(p) = pace {
            self.set_pace(p);
        }
        for a in due {
            match a {
                Action::Warn(w) => self.warn_edge(w),
                Action::Spawn(o) => self.spawn_order(&o, def),
            }
        }
        if self.state != GameState::Playing(PlayPhase::Waves) {
            return;
        }
        let s = &self.scheduler;
        let gate = match s.sector.midboss {
            Some((at, _)) if !s.midboss_done && self.scroll_y >= at => PlayPhase::MidBossGate,
            _ if self.scroll_y >= s.sector.boss.0 => PlayPhase::BossGate,
            _ => return,
        };
        // Releases still queued belong to waves before the gate: dropped.
        self.scheduler.pending.clear();
        self.scheduler.held = true;
        self.scroll_speed = 0.0;
        let pace = if gate == PlayPhase::MidBossGate {
            Pace::MidBoss
        } else {
            Pace::Boss
        };
        self.set_pace(pace);
        self.set_state(GameState::Playing(gate));
    }

    /// Shows an edge chevron (§7.3 rule 3).
    pub(crate) fn warn_edge(&mut self, w: EdgeWarning) {
        if w.edge == Edge::Bottom {
            self.show_hint(Hint::RearWarning);
        }
        self.events.push(GameEvent::EdgeWarning {
            edge: w.edge,
            offset: w.offset,
            kind: w.kind,
            duration: w.duration,
        });
        self.edge_warnings.push(w);
    }

    /// A boss's hatch drop (Crucible Riser Drop, Megalith Rear Guard):
    /// Risers of sector `n` from the bottom at `xs`. `warn` shows the
    /// chevrons; otherwise they enter now.
    pub(crate) fn hatch_risers(&mut self, n: u8, xs: &[f32], warn: bool) {
        for &offset in xs {
            if warn {
                self.warn_edge(EdgeWarning {
                    edge: Edge::Bottom,
                    offset,
                    ticks_left: SIDE_WARNING_TICKS,
                    duration: SIDE_WARNING_TICKS,
                    kind: EnemyKind::Riser,
                });
                continue;
            }
            let o = SpawnOrder {
                kind: EnemyKind::Riser,
                edge: Edge::Bottom,
                offset,
                depth: 0.0,
                path: enemies::default_path(EnemyKind::Riser),
                ov: Ov::NONE,
                stagger: 0,
            };
            self.spawn_order(&o, crate::levels::defaults(n));
        }
    }

    /// Spawns one released enemy.
    pub(crate) fn spawn_order(&mut self, o: &SpawnOrder, def: &'static SectorDefaults) {
        let id = self.next_id();
        let (x, y) = o.position();
        self.stats.spawned += 1;
        let e = enemies::spawn_with(id, o.kind, (x, y), o.edge, o.path, def, o.ov, o.stagger);
        self.enemies.push(e);
        self.events.push(GameEvent::EnemySpawned {
            id,
            kind: o.kind,
            x,
            y,
            edge: o.edge,
        });
    }

    /// Waits until no regular enemy is alive (at most `limit` ticks), then
    /// sends the leftovers away and starts the WARNING.
    fn tick_gate(&mut self, limit: u32) {
        let alive = self.enemies.iter().any(|e| e.leaving == Leaving::No);
        if alive && self.state_ticks < limit {
            return;
        }
        for e in &mut self.enemies {
            if e.leaving == Leaving::No {
                e.leave();
            }
        }
        let sector = self.scheduler.sector;
        let (kind, next) = if self.state == GameState::Playing(PlayPhase::MidBossGate) {
            let kind = sector.midboss.map_or(BossKind::Sentinel, |m| m.1);
            (kind, PlayPhase::MidBossWarning)
        } else {
            (sector.boss.1, PlayPhase::BossWarning)
        };
        let mut boss = Boss::spawn(kind);
        boss.invulnerable = true;
        boss.entrance_progress = 0.0;
        self.boss = Some(boss);
        self.events.push(GameEvent::BossWarning { boss: kind });
        self.set_state(GameState::Playing(next));
    }

    /// WARNING + entrance: the boss is invulnerable and silent.
    fn tick_warning(&mut self, duration: u32, fight: PlayPhase) {
        let t = self.state_ticks;
        let Some(boss) = &mut self.boss else { return };
        boss.entrance_progress = (t as f32 / duration as f32).min(1.0);
        if t >= duration {
            boss.invulnerable = false;
            let kind = boss.kind;
            self.events.push(GameEvent::BossEngaged { boss: kind });
            self.set_state(GameState::Playing(fight));
        }
    }

    /// The mid-boss is gone: scrolling resumes and the waves continue.
    pub(crate) fn end_midboss(&mut self) {
        self.boss = None;
        self.scheduler.held = false;
        self.scheduler.midboss_done = true;
        self.set_state(GameState::Playing(PlayPhase::Waves));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Input, PLAYFIELD_HEIGHT};
    use crate::levels::{self, SECTOR_1};

    fn group(
        kind: EnemyKind,
        edge: Edge,
        offset: f32,
        formation: Formation,
        mirror: bool,
    ) -> Group {
        Group {
            kind,
            count: 3,
            edge,
            offset,
            formation,
            path: enemies::default_path(kind),
            delay_s: 0.0,
            mirror,
            ov: Ov::NONE,
        }
    }

    fn armed(g: Group) -> Scheduler {
        let mut s = Scheduler::new(SECTOR_1);
        s.arm(&[g], &levels::S1_DEFAULTS);
        s
    }

    fn spawns(g: Group) -> Vec<(u32, SpawnOrder)> {
        armed(g)
            .pending
            .iter()
            .filter_map(|(t, a)| match a {
                Action::Spawn(o) => Some((*t, *o)),
                Action::Warn(_) => None,
            })
            .collect()
    }

    #[test]
    fn spawn_points_sit_r_plus_4_outside_each_edge() {
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            for (_, o) in spawns(group(
                EnemyKind::Loom,
                edge,
                200.0,
                Formation::Single,
                false,
            )) {
                let r = enemies::stats(o.kind).radius;
                let (x, y) = o.position();
                let gap = match edge {
                    Edge::Top => -y,
                    Edge::Bottom => y - PLAYFIELD_HEIGHT,
                    Edge::Left => -x,
                    Edge::Right => x - PLAYFIELD_WIDTH,
                };
                assert_eq!(gap, r + 4.0, "{edge:?}");
            }
        }
    }

    #[test]
    fn mirroring_copies_across_the_centre_and_flips_directions() {
        let mut g = group(EnemyKind::Mote, Edge::Top, 120.0, Formation::Single, true);
        g.path = Path::Sweep {
            to: Side::Right,
            v: 150.0,
        };
        let s = spawns(g);
        assert_eq!(s.len(), 6);
        assert!(s[..3].iter().all(|(_, o)| o.offset == 120.0));
        let left = Path::Sweep {
            to: Side::Left,
            v: 150.0,
        };
        assert!(s[3..]
            .iter()
            .all(|(_, o)| o.offset == 480.0 && o.path == left));
        let xs = &[100.0, 200.0, 250.0];
        let at = Formation::At { xs, stagger_s: 0.5 };
        let at = group(EnemyKind::Loom, Edge::Top, 0.0, at, true);
        let got: Vec<f32> = spawns(at).iter().map(|(_, o)| o.offset).collect();
        assert_eq!(got, [100.0, 200.0, 250.0, 500.0, 400.0, 350.0]);
        let side = spawns(group(
            EnemyKind::Skiff,
            Edge::Left,
            300.0,
            Formation::Single,
            true,
        ));
        assert!(side[3..]
            .iter()
            .all(|(_, o)| o.edge == Edge::Right && o.offset == 300.0));
    }

    #[test]
    fn warnings_trains_stagger_and_fire_stagger() {
        let train = Formation::Train { interval_s: 0.4 };
        let train = group(EnemyKind::Skiff, Edge::Left, 300.0, train, false);
        let warns = armed(train)
            .pending
            .iter()
            .filter(|(_, a)| matches!(a, Action::Warn(_)))
            .count();
        assert_eq!(warns, 1, "a Train warns once at its single entry point");
        let ticks: Vec<u32> = spawns(train).iter().map(|(t, _)| *t).collect();
        assert_eq!(ticks, [144, 192, 240]);
        let line = Formation::Line { spacing: 100.0 };
        let motes = group(EnemyKind::Mote, Edge::Top, 300.0, line, false);
        assert!(
            spawns(motes).iter().all(|(t, _)| *t == 0),
            "no chevron for top Motes"
        );
        let looms = group(EnemyKind::Loom, Edge::Top, 300.0, line, false);
        let st: Vec<(u32, u16)> = spawns(looms).iter().map(|(t, o)| (*t, o.stagger)).collect();
        assert_eq!(
            st,
            [(72, 0), (72, 72), (72, 144)],
            "Loom×3 fire 0.6 s apart"
        );
    }

    fn idle(g: &mut Game, n: u32) {
        for _ in 0..n {
            g.tick(&Input::default(), crate::FIXED_DT);
            g.enemy_bullets.clear();
        }
    }

    fn start(n: u8) -> Game {
        let mut g = Game::with_seed(1);
        g.new_run(1);
        g.start_sector(n);
        g
    }

    #[test]
    fn s2_boss_triggers_at_127_8_s_of_scroll_and_the_midboss_holds_scroll() {
        let mut g = start(2);
        g.player.invuln = u16::MAX;
        let mut held_at = None;
        for _ in 0..40_000 {
            idle(&mut g, 1);
            match g.state {
                GameState::Playing(PlayPhase::MidBoss) => {
                    let y = *held_at.get_or_insert(g.scroll_y);
                    assert_eq!(g.scroll_y, y, "a hold freezes scroll_y");
                    if g.state_ticks > 120 {
                        g.boss.as_mut().unwrap().phase_hp = 0.0;
                    }
                }
                GameState::Playing(PlayPhase::BossGate) => break,
                _ => {}
            }
        }
        assert!(held_at.is_some_and(|y| (3840.0..3841.0).contains(&y)));
        assert_eq!(g.state, GameState::Playing(PlayPhase::BossGate));
        let expect = (5600.0 / 60.0 + 2200.0 / 90.0 + 600.0 / 60.0) * TPS;
        let got = g.scheduler.scroll_ticks as f32;
        assert!(
            (got - expect).abs() <= 1.0,
            "boss gate after {got} scroll ticks"
        );
        assert!((expect / TPS - 127.8).abs() < 0.05);
    }

    #[test]
    fn gate_sends_flyers_up_and_retracts_ground_enemies() {
        let mut g = start(1);
        g.scheduler.next_wave = SECTOR_1.waves.len();
        idle(&mut g, 400);
        let fly = SpawnOrder {
            kind: EnemyKind::Loom,
            edge: Edge::Top,
            offset: 200.0,
            depth: 0.0,
            path: Path::Hold {
                y: 200.0,
                time_s: 60.0,
                amp: 0.0,
            },
            ov: Ov::NONE,
            stagger: 0,
        };
        let ground = SpawnOrder {
            kind: EnemyKind::Bastion,
            path: Path::Ground,
            offset: 400.0,
            ..fly
        };
        g.spawn_order(&fly, &levels::S1_DEFAULTS);
        g.spawn_order(&ground, &levels::S1_DEFAULTS);
        idle(&mut g, 240);
        g.scroll_y = SECTOR_1.boss.0;
        idle(&mut g, 2);
        assert_eq!(g.state, GameState::Playing(PlayPhase::BossGate));
        assert_eq!(g.enemies.len(), 2);
        idle(&mut g, BOSS_GATE_TICKS);
        assert_eq!(g.state, GameState::Playing(PlayPhase::BossWarning));
        assert!(g.enemies.iter().all(|e| e.leaving != Leaving::No));
        let y0 = g.enemies[0].y;
        idle(&mut g, 61);
        assert!(
            g.enemies.iter().all(|e| e.kind == EnemyKind::Loom),
            "the Bastion retracted"
        );
        assert!(
            (y0 - g.enemies[0].y - 61.0 * 2.0).abs() < 0.01,
            "flees at 240 px/s"
        );
        assert!(g.boss.as_ref().unwrap().invulnerable);
        idle(&mut g, BOSS_WARNING_TICKS);
        assert_eq!(g.state, GameState::Playing(PlayPhase::Boss));
        assert!(!g.boss.as_ref().unwrap().invulnerable);
    }
}
