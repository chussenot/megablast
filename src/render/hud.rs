//! The HUD (ART_DIRECTION §6.4): edges only. Scrims at the top of L2,
//! HUD quads on L11, HUD text in the second text layer; the hint is field
//! text (below bullets) with its keycap on L2. Every group fades toward
//! α 0.3 as the reticle nears it, a pure function of position.

use super::entities::{last_event_age, sine01};
use super::frame::Ctx;
use super::layers::{InstanceSink, Layer};
use super::palette::*;
use super::scene::*;
use super::shapes::*;
use super::text::{approx_width, Align, TextItem, TextLayer, TextStyle};

/// The clear field; HUD quads and text stay outside 76..744.
pub const FIELD_TOP: f32 = 76.0;
pub const FIELD_BOTTOM: f32 = 744.0;

/// HUD group boxes `[x0, y0, x1, y1]` for the proximity fade.
pub const G_SCORE: [f32; 4] = [0.0, 0.0, 200.0, 60.0];
pub const G_CENTRE: [f32; 4] = [200.0, 0.0, 400.0, 44.0];
pub const G_RIGHT: [f32; 4] = [470.0, 0.0, 600.0, 50.0];
pub const G_BOSS: [f32; 4] = [40.0, 44.0, 560.0, 76.0];
pub const G_HULL: [f32; 4] = [0.0, 750.0, 120.0, 790.0];
pub const G_MEGA: [f32; 4] = [400.0, 750.0, 600.0, 790.0];

pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// α = lerp(0.3, 1, smoothstep(0, 30, e)), e = the reticle's distance
/// outside the group box grown by 70 px across and 90 px vertically.
pub fn group_alpha(reticle: [f32; 2], b: [f32; 4]) -> f32 {
    let dx = (b[0] - 70.0 - reticle[0])
        .max(reticle[0] - b[2] - 70.0)
        .max(0.0);
    let dy = (b[1] - 90.0 - reticle[1])
        .max(reticle[1] - b[3] - 90.0)
        .max(0.0);
    0.3 + 0.7 * smoothstep(0.0, 30.0, dx.hypot(dy))
}

/// States that show the play HUD.
pub fn shows_hud(state: ViewState) -> bool {
    matches!(
        state,
        ViewState::Attract
            | ViewState::SectorIntro
            | ViewState::Playing
            | ViewState::BossWarning
            | ViewState::Boss
            | ViewState::BossDefeated
            | ViewState::Paused
    )
}

pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn boss_name(kind: BossKind) -> &'static str {
    match kind {
        BossKind::Sentinel => "SENTINEL",
        BossKind::SentinelMk2 => "SENTINEL MK II",
        BossKind::Warden => "WARDEN",
        BossKind::Crucible => "CRUCIBLE",
        BossKind::Megalith => "MEGALITH",
    }
}

/// Total timeout ticks, for the draining line. GD gives Sentinels 20 s.
/// shortcut: bosses assume 120 s until GD exposes timeout totals.
fn timeout_total(kind: BossKind) -> u32 {
    match kind {
        BossKind::Sentinel | BossKind::SentinelMk2 => 20 * 120,
        _ => 120 * 120,
    }
}

/// The keycap component (§6.2): a chamfered 16 px cap holding the key
/// name in LABEL. Returns its width.
#[allow(clippy::too_many_arguments)]
pub fn keycap(
    sink: &mut InstanceSink,
    layer: Layer,
    texts: &mut Vec<TextItem>,
    text_layer: TextLayer,
    x: f32,
    y: f32,
    key: &str,
    alpha: f32,
) -> f32 {
    let w = approx_width(key, TextStyle::Label) + 12.0;
    sink.push(
        layer,
        Instance::new(CHAMFER, [x + 0.5 * w, y + 8.0], [0.5 * w, 8.0])
            .param(3.0)
            .stroke(1.0, UI_DIM)
            .fill(UI_PANEL.a(0.6))
            .fade(alpha),
    );
    texts.push(
        TextItem::new(text_layer, key, TextStyle::Label, x + 0.5 * w, y + 1.5)
            .align(Align::Center)
            .color(UI_TEXT.fade(alpha)),
    );
    w
}

/// A prompt line: an optional keycap then text, centred on `cx`.
#[allow(clippy::too_many_arguments)]
pub fn prompt(
    sink: &mut InstanceSink,
    layer: Layer,
    texts: &mut Vec<TextItem>,
    text_layer: TextLayer,
    cx: f32,
    y: f32,
    key: Option<&str>,
    text: &str,
    style: TextStyle,
    color: Srgba,
) {
    let a = color.alpha();
    let kw = key.map_or(0.0, |k| approx_width(k, TextStyle::Label) + 20.0);
    let x0 = cx - 0.5 * (kw + approx_width(text, style));
    if let Some(k) = key {
        let line = style.spec().line;
        keycap(
            sink,
            layer,
            texts,
            text_layer,
            x0,
            y + 0.5 * line - 8.0,
            k,
            a,
        );
    }
    texts.push(TextItem::new(text_layer, text, style, x0 + kw, y).color(color));
}

struct Hud<'a, 'b> {
    sink: &'a mut InstanceSink,
    texts: &'b mut Vec<TextItem>,
    alpha: f32,
}

impl Hud<'_, '_> {
    fn quad(&mut self, inst: Instance) {
        self.sink.push(Layer::L11, inst.fade(self.alpha));
    }
    fn text(&mut self, t: TextItem) {
        let c = t.color.fade(self.alpha);
        self.texts.push(t.color(c));
    }
}

pub fn build(ctx: &Ctx, sink: &mut InstanceSink, texts: &mut Vec<TextItem>) {
    let s = ctx.scene;
    if !shows_hud(s.state) {
        return;
    }
    let p = &s.player;
    let reticle = ctx.lerp_pos([p.prev_x, p.prev_y], [p.x, p.y]);
    let t = ctx.ui_time;

    // Scrims and the OVERLOAD stripe: top of L2, below gameplay.
    sink.push(
        Layer::L2,
        Instance::new(GRADIENT_V, [300.0, 30.0], [300.0, 30.0])
            .stroke(0.0, VOID.a(0.55))
            .fill(VOID.a(0.0)),
    );
    sink.push(
        Layer::L2,
        Instance::new(GRADIENT_V, [300.0, 770.0], [300.0, 30.0])
            .stroke(0.0, VOID.a(0.0))
            .fill(VOID.a(0.55)),
    );
    let overload = s.boss.as_ref().is_some_and(|b| b.overload.is_some());
    if overload {
        sink.push(
            Layer::L2,
            Instance::new(STRIPES, [300.0, 4.0], [300.0, 4.0])
                .fill(WARN.a(0.5))
                .param(ctx.world_time * 80.0),
        );
    }

    let mut h = Hud {
        sink,
        texts,
        alpha: group_alpha(reticle, G_SCORE),
    };

    // Score, with UI_FAINT leading zeros (monospace: spaces keep columns).
    let digits = format!("{:09}", s.score.min(999_999_999));
    let zeros = (digits.len() - digits.trim_start_matches('0').len()).min(8);
    h.text(TextItem::new(TextLayer::Hud, "SCORE", TextStyle::Label, 12.0, 6.0).color(UI_DIM));
    if zeros > 0 {
        let faint = "0".repeat(zeros) + &" ".repeat(9 - zeros);
        h.text(TextItem::new(TextLayer::Hud, faint, TextStyle::NumL, 12.0, 18.0).color(UI_FAINT));
    }
    let bright = " ".repeat(zeros) + &digits[zeros..];
    h.text(TextItem::new(
        TextLayer::Hud,
        bright,
        TextStyle::NumL,
        12.0,
        18.0,
    ));

    // Chain.
    let c = &s.chain;
    if c.count > 0 {
        let label = format!("CHAIN {}", c.count);
        let pop = last_event_age(ctx, |e| matches!(e, SceneEvent::ChainMilestone { .. }))
            .filter(|&a| a < 0.15)
            .map_or(0.0, |a| 1.0 - a / 0.15);
        let lw = approx_width(&label, TextStyle::Label);
        h.text(TextItem::new(TextLayer::Hud, label, TextStyle::Label, 12.0, 45.0).color(UI_DIM));
        h.text(
            TextItem::new(
                TextLayer::Hud,
                format!("×{}", c.multiplier.max(1)),
                TextStyle::NumM,
                16.0 + lw,
                42.0 - 4.0 * pop,
            )
            .color(UI_TEXT.lerp(WHITE, pop))
            .scale(1.0 + 0.3 * pop),
        );
        let frac = (c.timer as f32 / c.window.max(1) as f32).clamp(0.0, 1.0);
        if frac > 0.0 {
            h.quad(
                Instance::new(RECT, [100.0 + 32.0 * frac, 52.5], [32.0 * frac, 1.5])
                    .fill(YOU_CYAN.a(0.8)),
            );
        }
    } else if let Some((age, n)) = ctx.log.iter().rev().find_map(|l| match l.event {
        SceneEvent::ChainBroken { count } => Some((ctx.age(l.tick), count)),
        _ => None,
    }) {
        if age < 0.3 {
            let k = age / 0.3;
            h.text(
                TextItem::new(
                    TextLayer::Hud,
                    format!("CHAIN {n}"),
                    TextStyle::Label,
                    12.0,
                    45.0 + 6.0 * k,
                )
                .color(UI_DIM.fade(1.0 - k)),
            );
        }
    }

    // HI and the centre slot.
    h.alpha = group_alpha(reticle, G_CENTRE);
    let record = last_event_age(ctx, |e| matches!(e, SceneEvent::NewHighScore))
        .filter(|&a| a < 1.0)
        .is_some();
    let hi_c = if record { YOU_HI } else { UI_DIM };
    h.text(TextItem::new(TextLayer::Hud, "HI", TextStyle::Label, 250.0, 9.0).color(hi_c));
    h.text(
        TextItem::new(
            TextLayer::Hud,
            format!("{:09}", s.high_score.max(s.score).min(999_999_999)),
            TextStyle::NumS,
            268.0,
            7.0,
        )
        .color(UI_DIM),
    );
    let extend = last_event_age(ctx, |e| matches!(e, SceneEvent::Extend)).filter(|&a| a < 1.5);
    let in_boss = s.boss.is_some() && matches!(s.state, ViewState::Boss | ViewState::BossDefeated);
    if overload {
        h.text(
            TextItem::new(TextLayer::Hud, "OVERLOAD", TextStyle::DisplayM, 300.0, 24.0)
                .align(Align::Center)
                .color(WARN),
        );
    } else if extend.is_some() {
        h.text(
            TextItem::new(TextLayer::Hud, "EXTEND", TextStyle::DisplayM, 300.0, 24.0)
                .align(Align::Center)
                .color(YOU_HI),
        );
    } else if let (true, Some(b)) = (in_boss, &s.boss) {
        let name = boss_name(b.kind);
        let nw = approx_width(name, TextStyle::Label);
        let w = nw + 8.0 + b.phase_count.max(1) as f32 * 10.0;
        let x0 = 300.0 - 0.5 * w;
        h.text(TextItem::new(
            TextLayer::Hud,
            name,
            TextStyle::Label,
            x0,
            28.0,
        ));
        let left = b.phase_count.saturating_sub(b.phase) + 1;
        for i in 0..b.phase_count.max(1) {
            let pip = Instance::new(RECT, [x0 + nw + 11.0 + i as f32 * 10.0, 35.0], [3.0, 3.0]);
            h.quad(if i < left {
                pip.fill(UI_TEXT)
            } else {
                pip.stroke(1.0, UI_FAINT)
            });
        }
    } else {
        h.text(
            TextItem::new(
                TextLayer::Hud,
                format!("SECTOR {} · {}", s.sector, s.sector_name),
                TextStyle::Label,
                300.0,
                28.0,
            )
            .align(Align::Center)
            .color(UI_DIM),
        );
    }

    // Lives and credits.
    h.alpha = group_alpha(reticle, G_RIGHT);
    for i in 0..s.lives.min(7) {
        h.quad(
            Instance::new(CHEVRON, [583.0 - i as f32 * 14.0, 20.0], [5.0, 6.0])
                .param(2.5)
                .stroke(1.5, YOU_CYAN)
                .fill(YOU_DEEP.a(0.35)),
        );
    }
    let rolling: f32 = ctx
        .events()
        .filter_map(|(a, e)| match e {
            SceneEvent::CreditCollected { value } => Some((*value as f32 - 400.0 * a).max(0.0)),
            _ => None,
        })
        .sum();
    let num = thousands((s.credits as f32 - rolling).max(0.0).round() as u64);
    let pulse = last_event_age(ctx, |e| matches!(e, SceneEvent::CreditCollected { .. }))
        .filter(|&a| a < 0.15)
        .map_or(0.0, |a| 1.0 - a / 0.15);
    let k = 1.0 + 0.3 * pulse;
    h.quad(
        Instance::new(
            DIAMOND,
            [578.0 - approx_width(&num, TextStyle::NumM), 39.0],
            [4.0 * k, 5.0 * k],
        )
        .stroke(1.0, GOLD_HI)
        .fill(GOLD.a(0.85)),
    );
    h.text(
        TextItem::new(TextLayer::Hud, num, TextStyle::NumM, 588.0, 30.0)
            .align(Align::Right)
            .color(GOLD),
    );

    // Boss bar, timeout line and ESCAPE / RETREAT.
    if let (true, Some(b)) = (in_boss, &s.boss) {
        h.alpha = group_alpha(reticle, G_BOSS);
        let slide = last_event_age(ctx, |e| matches!(e, SceneEvent::BossEngaged))
            .map_or(1.0, |a| (a / 0.3).clamp(0.0, 1.0));
        let y = -20.0 + 84.0 * (1.0 - (1.0 - slide) * (1.0 - slide));
        h.quad(Instance::new(RECT, [300.0, y + 2.5], [260.0, 2.5]).stroke(1.0, UI_FAINT.a(0.6)));
        let frac = (b.phase_hp as f32 / b.phase_max_hp.max(1) as f32).clamp(0.0, 1.0);
        if frac > 0.0 {
            h.quad(
                Instance::new(RECT, [40.0 + 260.0 * frac, y + 2.5], [260.0 * frac, 2.5])
                    .fill(T4_CRIMSON.a(0.9)),
            );
        }
        let left = b.timeout_ticks_left;
        let tf = (left as f32 / timeout_total(b.kind) as f32).clamp(0.0, 1.0);
        let last5 = left <= 600;
        if tf > 0.0 {
            h.quad(
                Instance::new(RECT, [40.0 + 260.0 * tf, y + 9.0], [260.0 * tf, 1.0])
                    .fill(if last5 { WARN } else { UI_DIM }),
            );
        }
        if last5 && left > 0 {
            let word = match b.kind {
                BossKind::Sentinel | BossKind::SentinelMk2 => "ESCAPE",
                _ => "RETREAT",
            };
            h.text(
                TextItem::new(
                    TextLayer::Hud,
                    format!("{word} {}", left.div_ceil(120)),
                    TextStyle::Label,
                    560.0,
                    y - 14.0,
                )
                .align(Align::Right)
                .color(WARN),
            );
        }
    }

    // Hull.
    h.alpha = group_alpha(reticle, G_HULL);
    let max_hull = p.max_hull.min(8);
    let hull = p.hull.min(max_hull);
    let critical = hull == 1;
    h.text(
        TextItem::new(TextLayer::Hud, "HULL", TextStyle::Label, 12.0, 758.0).color(if critical {
            WARN
        } else {
            UI_DIM
        }),
    );
    let hit = last_event_age(ctx, |e| matches!(e, SceneEvent::PlayerHit { .. }));
    for i in 0..max_hull {
        let c = [26.0 + i as f32 * 32.0, 778.5];
        let seg = Instance::new(RECT, c, [14.0, 4.5]);
        if i < hull {
            let mut q = seg
                .fill(YOU_CYAN.a(0.85))
                .glow(4.0, 0.3)
                .flags(GLOW_FROM_FILL);
            if critical {
                q = q.stroke(1.0, WARN.a(0.4 + 0.6 * sine01(t, 1.5)));
            }
            h.quad(q);
            continue;
        }
        h.quad(seg.stroke(1.0, UI_FAINT));
        // The segment just lost: a 0.1 s flash and 4 fragments.
        if let Some(a) = hit.filter(|&a| a < 0.3 && i == hull) {
            if a < 0.1 {
                h.quad(seg.fill(YOU_HI.a(1.0 - a / 0.1)));
            }
            for k in 0..4 {
                let ang = 0.6 + k as f32 * 0.65;
                let d = 40.0 * a;
                h.quad(
                    Instance::new(
                        CAPSULE,
                        [c[0] + ang.cos() * d * 1.5, c[1] - ang.sin() * d],
                        [0.75, 3.0],
                    )
                    .rot(ang)
                    .fill(YOU_CYAN.a(0.8 * (1.0 - a / 0.3)))
                    .flags(ADDITIVE),
                );
            }
        }
    }

    // Megablast meter, pips and the once-only shimmer.
    h.alpha = group_alpha(reticle, G_MEGA);
    let m = &s.megablast;
    h.text(
        TextItem::new(TextLayer::Hud, "MEGABLAST", TextStyle::Label, 588.0, 758.0)
            .align(Align::Right)
            .color(if m.stocks > 0 { WHITE } else { UI_DIM }),
    );
    h.quad(Instance::new(RECT, [522.0, 778.0], [66.0, 4.0]).stroke(1.0, UI_FAINT));
    let frac = if m.stocks >= m.capacity {
        1.0
    } else {
        (m.meter / m.stock_cost.max(1.0)).clamp(0.0, 1.0)
    };
    if frac > 0.0 {
        h.quad(
            Instance::new(RECT, [456.0 + 66.0 * frac, 778.0], [66.0 * frac, 4.0])
                .fill(POWER.a(0.9)),
        );
        h.quad(Instance::new(RECT, [456.0 + 132.0 * frac - 0.5, 778.0], [0.5, 4.0]).fill(YOU_HI));
    }
    if let Some(a) =
        last_event_age(ctx, |e| matches!(e, SceneEvent::MegablastReady { .. })).filter(|&a| a < 0.3)
    {
        h.quad(
            Instance::new(RECT, [456.0 + 132.0 * a / 0.3, 778.0], [6.0, 4.0])
                .fill(YOU_HI.a(0.5))
                .flags(ADDITIVE),
        );
    }
    for i in 0..m.capacity.min(3) {
        let pip = Instance::new(HEXAGON, [440.0 - i as f32 * 14.0, 778.0], [5.0, 5.0]);
        h.quad(if i < m.stocks {
            pip.stroke(1.0, WHITE).fill(WHITE)
        } else {
            pip.stroke(1.0, UI_DIM)
        });
    }

    hint(ctx, h.sink, h.texts);
}

/// The GD hint as field text at y 560 (RearWarning at 724), at most 3 s,
/// fading 0.25 s in and out.
fn hint(ctx: &Ctx, sink: &mut InstanceSink, texts: &mut Vec<TextItem>) {
    let Some((hint, ticks)) = ctx.scene.hint else {
        return;
    };
    let a = (ticks as f32 / 30.0)
        .min(1.0)
        .min((360.0 - ticks as f32) / 30.0);
    if a <= 0.0 {
        return;
    }
    let (key, text, y) = match hint {
        Hint::Focus => (Some("SHIFT"), "FOCUS TO THREAD THE FAN", 560.0),
        Hint::Megablast => (Some("X"), "MEGABLAST CLEARS THE STORM", 560.0),
        Hint::Graze => (None, "GRAZE BULLETS TO CHARGE THE MEGABLAST", 560.0),
        Hint::CollectLine => (None, "FLY ABOVE THE GOLD LINE TO COLLECT", 560.0),
        Hint::PowerCore => (None, "CATCH THE POWER CORE", 560.0),
        Hint::RearWarning => (None, "BEHIND YOU", 724.0),
    };
    if hint == Hint::RearWarning {
        sink.push(
            Layer::L2,
            Instance::new(TRIANGLE, [300.0, y - 8.0], [6.0, 5.0])
                .stroke(1.5, T2_ORANGE)
                .fade(a),
        );
    }
    prompt(
        sink,
        Layer::L2,
        texts,
        TextLayer::Field,
        300.0,
        y,
        key,
        text,
        TextStyle::Body,
        UI_TEXT.a(0.9 * a),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proximity_fade_is_a_pure_function_of_distance() {
        assert!((group_alpha([40.0, 770.0], G_HULL) - 0.3).abs() < 1e-6);
        assert_eq!(group_alpha([300.0, 400.0], G_HULL), 1.0);
        let a = group_alpha([300.0, 659.0], G_HULL);
        let b = group_alpha([300.0, 660.0], G_HULL);
        assert!((a - b).abs() < 0.05);
    }

    #[test]
    fn thousands_separators() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(1250), "1,250");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }
}
