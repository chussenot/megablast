//! The Warden (§10.2), S1's boss: two phase timelines, two pods, the
//! Shutter Wall. Times are loop ticks (120 per second).

use super::boss::{Boss, Capsule, Part, PartKind, PHASE_BREAK_TICKS};
use super::bullets::BulletKind;
use super::patterns::{aim, defs, Emitter, RowsDef, DOWN};
use super::telegraph::{Telegraph, TelegraphShape};
use super::{Game, GameState, PlayPhase};
use crate::events::GameEvent;
use crate::levels::{BossKind, PatternId};

pub const PHASE_HP: [f32; 2] = [1500.0, 1700.0];
pub const POD_HP: f32 = 250.0;
pub const CORE_RADIUS: f32 = 30.0;
pub const POD_RADIUS: f32 = 20.0;
pub const POD_OFFSETS: [(f32, f32); 2] = [(-80.0, 12.0), (80.0, 12.0)];
pub const STATION_Y: f32 = 150.0;
/// Where the entrance starts, above the field.
pub const ENTRANCE_Y: f32 = -90.0;
pub const P1_LOOP: u32 = 960;
pub const P2_LOOP: u32 = 1320;
/// 120 s (§10 table).
pub const TIMEOUT_TICKS: u32 = 120 * 120;
/// Shutter rows are emitted at y 170.
const SHUTTER_Y: f32 = 170.0;
/// Gap index per row: even loops A6 → B17 → A6, odd loops A20 → B9 → A20.
const SHUTTER_GAPS: [[u8; 3]; 2] = [[6, 17, 6], [20, 9, 20]];
const SHUTTER_ROWS: [u32; 3] = [60, 180, 300];
/// Pod Crossfire streams: (start, pod).
const CROSSFIRE: [(u32, usize); 4] = [(240, 0), (312, 1), (384, 0), (456, 1)];

/// The Warden above the field, ready for its WARNING + entrance.
pub fn new_warden() -> Boss {
    let mut b = Boss::new(
        BossKind::Warden,
        300.0,
        ENTRANCE_Y,
        PHASE_HP[0],
        CORE_RADIUS,
    );
    b.phase_count = 2;
    b.timeout_ticks_left = TIMEOUT_TICKS;
    b.parts = POD_OFFSETS
        .iter()
        .enumerate()
        .map(|(i, &(dx, dy))| Part {
            id: i as u8,
            kind: PartKind::WardenPod,
            x: 300.0 + dx,
            y: ENTRANCE_Y + dy,
            prev_x: 300.0 + dx,
            prev_y: ENTRANCE_Y + dy,
            radius: POD_RADIUS,
            hp: POD_HP,
            max_hp: POD_HP,
            alive: true,
            hit_flash: 0,
            telegraph: None,
        })
        .collect();
    attach(&mut b);
    b
}

/// Pods and hull capsules follow the core.
fn attach(b: &mut Boss) {
    for (p, &(dx, dy)) in b.parts.iter_mut().zip(&POD_OFFSETS) {
        p.prev_x = p.x;
        p.prev_y = p.y;
        p.x = b.x + dx;
        p.y = b.y + dy;
        p.hit_flash = p.hit_flash.saturating_sub(1);
    }
    let cap = |ax: f32, bx: f32, dy: f32, r: f32| Capsule {
        ax: b.x + ax,
        ay: b.y + dy,
        bx: b.x + bx,
        by: b.y + dy,
        r,
    };
    let mut hull = vec![cap(-66.0, 66.0, -4.0, 38.0)];
    if b.phase >= 2 {
        hull.push(cap(-280.0, -60.0, 0.0, 8.0));
        hull.push(cap(60.0, 280.0, 0.0, 8.0));
    }
    b.hull = hull;
}

/// The movement formula at `t` ticks into the phase (§10.2).
fn formula(phase: u8, t: u32) -> (f32, f32) {
    let s = t as f32 / 120.0;
    if phase == 1 {
        return (300.0 + 90.0 * (0.35 * s).sin(), STATION_Y);
    }
    let lt = t.saturating_sub(PHASE_BREAK_TICKS) % P2_LOOP;
    let ls = lt as f32 / 120.0;
    let x = if ls < 3.0 {
        300.0
    } else {
        300.0 + 120.0 * (0.785 * (ls - 3.0)).sin()
    };
    (x, STATION_Y)
}

impl Game {
    /// One Warden tick: entrance, movement, and the phase timeline.
    pub(crate) fn tick_warden(&mut self, frozen: bool) {
        let Some(mut b) = self.boss.take() else {
            return;
        };
        b.prev_x = b.x;
        b.prev_y = b.y;
        b.hit_flash = b.hit_flash.saturating_sub(1);
        match self.state {
            GameState::Playing(PlayPhase::BossWarning) => {
                let k = b.entrance_progress;
                b.y = ENTRANCE_Y + (STATION_Y - ENTRANCE_Y) * k * k * (3.0 - 2.0 * k);
                b.from = (b.x, b.y);
            }
            GameState::Playing(PlayPhase::Boss) if b.retreating => {}
            GameState::Playing(PlayPhase::Boss) => {
                b.fight_ticks += 1;
                b.timeout_ticks_left = b.timeout_ticks_left.saturating_sub(1);
                b.blend_to(formula(b.phase, b.t));
                if !frozen {
                    b.age_telegraphs();
                    self.warden_timeline(&mut b);
                }
                b.t += 1;
            }
            GameState::Playing(PlayPhase::BossDefeated) if b.retreating => {
                b.y -= 1.5;
            }
            _ => {}
        }
        attach(&mut b);
        self.boss = Some(b);
    }

    fn warden_timeline(&mut self, b: &mut Boss) {
        let since = if b.phase == 1 {
            b.t
        } else if b.t < PHASE_BREAK_TICKS {
            return;
        } else {
            if b.t == PHASE_BREAK_TICKS {
                b.invulnerable = false;
            }
            b.t - PHASE_BREAK_TICKS
        };
        let looped = if b.phase == 1 { P1_LOOP } else { P2_LOOP };
        let (lt, loops) = (since % looped, since / looped);
        let player = (self.player.x, self.player.y);
        let mut started = None;
        let mut em = Emitter {
            bullets: &mut self.enemy_bullets,
            telemetry: &mut self.telemetry,
            player,
        };
        let (x, y) = (b.x, b.y);
        let fan = defs::WARDEN_GATE_FAN;
        let fan_step = fan.step_deg.to_radians();
        let pods: Vec<(usize, f32, f32)> = b
            .parts
            .iter()
            .enumerate()
            .filter(|(_, p)| p.alive)
            .map(|(i, p)| (i, p.x, p.y))
            .collect();
        let flash_pods = |b: &mut Boss, d: u16| {
            for p in b.parts.iter_mut().filter(|p| p.alive) {
                p.telegraph = Some(Telegraph::new(d, TelegraphShape::Flash));
            }
        };
        if b.phase == 1 {
            match lt {
                0 => {
                    b.aim = aim(x, y, player.0, player.1);
                    let shape = TelegraphShape::Fan {
                        angle: b.aim,
                        step: fan_step,
                        count: fan.count,
                    };
                    b.telegraph = Some(Telegraph::new(60, shape));
                    started = Some(PatternId::WardenGateFan);
                }
                60 | 90 | 120 => {
                    em.fan(fan.kind, x, y, b.aim, fan_step, fan.count, fan.speed);
                }
                192 if !pods.is_empty() => {
                    flash_pods(b, 48);
                    started = Some(PatternId::WardenPodCrossfire);
                }
                528 => {
                    let shape = TelegraphShape::Ring {
                        count: defs::WARDEN_HALO_RING.count,
                        angle0: 0.0,
                    };
                    b.telegraph = Some(Telegraph::new(72, shape));
                    started = Some(PatternId::WardenHaloRing);
                }
                600 | 672 => {
                    let r = defs::WARDEN_HALO_RING;
                    let a0 = if lt == 672 { 9f32.to_radians() } else { 0.0 };
                    em.ring(r.kind, x, y, a0, r.count, r.speed);
                }
                _ => {}
            }
            let st = defs::WARDEN_POD_STREAM;
            for (start, pod) in CROSSFIRE {
                let Some(&(_, px, py)) = pods.iter().find(|(i, _, _)| *i == pod) else {
                    continue;
                };
                let k = lt.wrapping_sub(start);
                if lt >= start && k % st.gap as u32 == 0 && k / (st.gap as u32) < st.count as u32 {
                    if k == 0 {
                        b.stream_aim = aim(px, py, player.0, player.1);
                    }
                    em.shot(st.kind, px, py, b.stream_aim, st.speed);
                }
            }
        } else {
            let gaps = SHUTTER_GAPS[(loops % 2) as usize];
            let row_def = |r: usize| -> &'static RowsDef {
                if r == 1 {
                    &defs::WARDEN_SHUTTER_B
                } else {
                    &defs::WARDEN_SHUTTER_A
                }
            };
            let bracket = |r: usize| {
                let d = row_def(r);
                let gx = d.x0 + d.pitch * gaps[r] as f32;
                let w = d.pitch * (d.gap as f32 + 1.0) - 2.0 * BulletKind::Orb.radius();
                Telegraph::new(60, TelegraphShape::Gap { x: gx, w })
            };
            match lt {
                0 => {
                    b.telegraph = Some(bracket(0));
                    started = Some(PatternId::WardenShutterWall);
                }
                120 | 240 => b.telegraph = Some(bracket(lt as usize / 120)),
                540 => {
                    b.telegraph = Some(Telegraph::new(72, TelegraphShape::Glow));
                    started = Some(PatternId::WardenTwinSpiral);
                }
                792 => {
                    let a = aim(x, y, player.0, player.1);
                    em.fan(fan.kind, x, y, a, fan_step, fan.count, fan.speed);
                }
                1032 if !pods.is_empty() => {
                    flash_pods(b, 48);
                    started = Some(PatternId::WardenPodSweep);
                }
                1080 | 1116 => {
                    let sw = defs::WARDEN_POD_SWEEP;
                    let shift = if lt == 1116 { 6f32.to_radians() } else { 0.0 };
                    for &(_, px, py) in &pods {
                        let step = sw.step_deg.to_radians();
                        em.fan(sw.kind, px, py, DOWN + shift, step, sw.count, sw.speed);
                    }
                }
                _ => {}
            }
            if let Some(r) = SHUTTER_ROWS.iter().position(|&t| t == lt) {
                em.rows(row_def(r), SHUTTER_Y, 0.0, Some(gaps[r]));
            }
            let sp = defs::WARDEN_TWIN_SPIRAL;
            if (612..=972).contains(&lt) && (lt - 612) % sp.every as u32 == 0 {
                em.spiral(&sp, x, y, 0.0, (lt - 612) as f32 / 120.0);
            }
        }
        if let Some(pattern) = started {
            b.pattern = pattern;
            self.events.push(GameEvent::BossPattern {
                boss: b.kind,
                pattern,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Input, PLAYFIELD_WIDTH};

    fn fight() -> Game {
        let mut g = Game::with_seed(1);
        g.new_run(1);
        g.start_sector(1);
        g.set_state(GameState::Playing(PlayPhase::Boss));
        let mut b = new_warden();
        b.y = STATION_Y;
        b.from = (300.0, STATION_Y);
        g.boss = Some(b);
        g
    }

    fn idle(g: &mut Game, n: u32) {
        for _ in 0..n {
            g.tick(&Input::default(), crate::FIXED_DT);
        }
    }

    #[test]
    fn phase_one_loop_emits_its_budget_and_patterns() {
        let mut g = fight();
        g.player.y = 760.0;
        let before = g.telemetry.bullets_fired;
        idle(&mut g, P1_LOOP);
        let fired = g.telemetry.bullets_fired - before;
        assert_eq!(fired, 21 + 20 + 40, "≈ 81 bullets per P1 loop");
        let patterns: Vec<PatternId> = g
            .events
            .iter()
            .filter_map(|e| match e {
                GameEvent::BossPattern { pattern, .. } => Some(*pattern),
                _ => None,
            })
            .collect();
        assert!(patterns.contains(&PatternId::WardenHaloRing));
    }

    #[test]
    fn phase_break_clamps_overflow_and_opens_phase_two() {
        let mut g = fight();
        idle(&mut g, 10);
        g.boss.as_mut().unwrap().phase_hp = -900.0;
        idle(&mut g, 2 + super::super::boss::PHASE_BREAK_HITSTOP as u32);
        let b = g.boss.as_ref().unwrap();
        assert_eq!((b.phase, b.phase_hp), (2, PHASE_HP[1]));
        assert!(b.invulnerable && b.hull.len() == 3);
        assert!(g.enemy_bullets.is_empty());
        idle(&mut g, 260);
        assert!(!g.boss.as_ref().unwrap().invulnerable);
    }

    #[test]
    fn shutter_rows_leave_the_scheduled_gap() {
        let mut g = fight();
        g.player.x = 20.0;
        let b = g.boss.as_mut().unwrap();
        b.phase = 2;
        b.phase_hp = PHASE_HP[1];
        b.t = PHASE_BREAK_TICKS;
        idle(&mut g, 61);
        let row: Vec<f32> = g
            .enemy_bullets
            .iter()
            .filter(|b| b.kind == BulletKind::Orb)
            .map(|b| b.x)
            .collect();
        assert_eq!(row.len(), 24);
        let gap_x = defs::WARDEN_SHUTTER_A.x0 + 22.0 * 6.0;
        assert!(row.iter().all(|&x| (x - gap_x).abs() > 30.0));
        assert!(row.iter().all(|&x| (0.0..=PLAYFIELD_WIDTH).contains(&x)));
    }

    #[test]
    fn destroyed_pod_pays_and_falls_silent() {
        let mut g = fight();
        g.boss.as_mut().unwrap().parts[0].hp = 0.0;
        let score = g.score;
        idle(&mut g, 1);
        let b = g.boss.as_ref().unwrap();
        assert!(!b.parts[0].alive && b.parts[1].alive);
        assert!(g.score - score >= 5000, "5,000 (+ charge overflow)");
        assert!(g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::BossPartDestroyed { part: 0, .. })));
    }

    #[test]
    fn timeout_retreats_with_no_bounty() {
        let mut g = fight();
        g.boss.as_mut().unwrap().timeout_ticks_left = 1;
        idle(&mut g, 2);
        assert_eq!(g.state, GameState::Playing(PlayPhase::BossDefeated));
        assert!(g
            .pickups
            .iter()
            .all(|p| p.kind == crate::game::PickupKind::Shard));
        idle(&mut g, 1000);
        assert!(matches!(g.state, GameState::SectorClear | GameState::Shop));
    }
}
