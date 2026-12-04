//! Screens, menus and transitions (ART_DIRECTION §6.5, §6.6). Screen
//! quads are L11 with HUD-layer text; the sector intro and the boss
//! WARNING are field text over L2 quads, so live bullets read over them;
//! the beam wipe is L12, above text.

use std::f32::consts::{PI, TAU};

use super::entities::{silhouette, sine01};
use super::frame::{Ctx, DT};
use super::hud::{boss_name, keycap, prompt, smoothstep, thousands};
use super::layers::{InstanceSink, Layer};
use super::logo;
use super::palette::*;
use super::scene::*;
use super::shapes::*;
use super::text::{approx_width, Align, TextItem, TextLayer, TextStyle};

/// UI-time age of the newest logged event matching `f`.
fn ui_age(ctx: &Ctx, f: impl Fn(&SceneEvent) -> bool) -> Option<f32> {
    ctx.log
        .iter()
        .rev()
        .find(|l| f(&l.event))
        .map(|l| (ctx.ui_time - l.ui).max(0.0))
}

struct Ui<'a, 'b> {
    sink: &'a mut InstanceSink,
    texts: &'b mut Vec<TextItem>,
}

impl Ui<'_, '_> {
    fn quad(&mut self, i: Instance) {
        self.sink.push(Layer::L11, i);
    }
    fn text(&mut self, t: TextItem) {
        self.texts.push(t);
    }
    fn centred(&mut self, s: impl Into<String>, style: TextStyle, y: f32, c: Srgba) {
        self.text(
            TextItem::new(TextLayer::Hud, s, style, 300.0, y)
                .align(Align::Center)
                .color(c),
        );
    }
    fn panel(&mut self, c: [f32; 2], half: [f32; 2], chamfer: f32, alpha: f32) {
        self.quad(
            Instance::new(CHAMFER, c, half)
                .param(chamfer)
                .stroke(1.0, UI_RULE)
                .fill(UI_PANEL)
                .fade(alpha),
        );
    }
    fn scrim(&mut self, c: Srgba) {
        self.quad(Instance::new(RECT, [300.0, 400.0], [300.0, 400.0]).fill(c));
    }
}

pub fn build(ctx: &Ctx, sink: &mut InstanceSink, texts: &mut Vec<TextItem>) {
    let s = ctx.scene;
    let st = s.state_ticks as f32 * DT;
    let mut ui = Ui { sink, texts };
    match s.state {
        ViewState::Title => title(ctx, &mut ui),
        ViewState::Attract => {
            logo::build(ui.sink, [300.0, 40.0], 4.0, 10.0, 1.0, 0.6);
            let a = 0.55 + 0.45 * sine01(ctx.ui_time, 1.0);
            ui.text(
                TextItem::new(TextLayer::Hud, "DEMO", TextStyle::DisplayM, 286.0, 712.0)
                    .align(Align::Right)
                    .color(UI_TEXT.a(a)),
            );
            ui.quad(Instance::new(RECT, [300.0, 722.0], [1.5, 1.5]).fill(UI_TEXT.a(a)));
            ui.text(
                TextItem::new(
                    TextLayer::Hud,
                    "PRESS ANY KEY",
                    TextStyle::DisplayM,
                    314.0,
                    712.0,
                )
                .color(UI_TEXT.a(a)),
            );
        }
        ViewState::SectorIntro => sector_intro(ctx, &mut ui, st),
        ViewState::BossWarning => warning(ctx, &mut ui, st),
        ViewState::SectorClear => tally(ctx, &mut ui, st, "SECTOR CLEAR"),
        ViewState::Shop => shop(ctx, &mut ui),
        ViewState::Paused => {
            let k = (st / 0.12).min(1.0);
            ui.scrim(UI_PANEL.a(0.6 * k));
            ui.panel([300.0, 400.0], [160.0, 120.0], 14.0, k);
            ui.centred("PAUSED", TextStyle::DisplayL, 300.0, UI_TEXT.fade(k));
            if let Some(m) = &s.menu {
                menu(ctx, &mut ui, m, 352.0);
            }
        }
        ViewState::GameOver => game_over(ctx, &mut ui, st),
        ViewState::Victory => tally(ctx, &mut ui, st, "VICTORY"),
        _ => {}
    }
    wipe(ctx, ui.sink);
}

/// The shared vertical menu: 280×36 chamfered rows; the highlight eases
/// between rows over 0.08 s from `MenuMoved`'s stamp.
fn menu(ctx: &Ctx, ui: &mut Ui, m: &MenuView, y0: f32) {
    if m.confirm_prompt {
        ui.quad(Instance::new(RECT, [300.0, y0 - 6.0], [140.0, 0.5]).fill(WARN));
    }
    let items: Vec<&str> = if m.confirm_prompt {
        vec!["NO", "YES"]
    } else {
        m.items.iter().map(String::as_str).collect()
    };
    let row_y = |i: f32| y0 + 18.0 + i * 44.0;
    let ease = ui_age(ctx, |e| matches!(e, SceneEvent::MenuMoved { .. }))
        .map_or(1.0, |a| smoothstep(0.0, 0.08, a));
    let prev = ctx
        .log
        .iter()
        .rev()
        .filter_map(|l| match l.event {
            SceneEvent::MenuMoved { index } => Some(index),
            _ => None,
        })
        .nth(1)
        .unwrap_or(m.cursor) as f32;
    let hy = row_y(prev + (m.cursor as f32 - prev) * ease);
    for (i, item) in items.iter().enumerate() {
        let y = row_y(i as f32);
        ui.quad(
            Instance::new(CHAMFER, [300.0, y], [140.0, 18.0])
                .param(6.0)
                .stroke(1.0, UI_RULE)
                .fill(UI_PANEL.a(0.6)),
        );
        let c = if i == m.cursor { YOU_HI } else { UI_TEXT };
        ui.text(
            TextItem::new(TextLayer::Hud, *item, TextStyle::Item, 300.0, y - 9.0)
                .align(Align::Center)
                .color(c),
        );
    }
    ui.quad(
        Instance::new(CHAMFER, [300.0, hy], [140.0, 18.0])
            .param(6.0)
            .stroke(1.5, YOU_CYAN)
            .glow(6.0, 0.5),
    );
    ui.quad(Instance::new(RECT, [162.0, hy], [1.5, 12.0]).fill(YOU_CYAN));
}

fn title(ctx: &Ctx, ui: &mut Ui) {
    let s = ctx.scene;
    // Decorative enemy outlines at α 0.25: no bullets on the title.
    for (k, (kind, x, y)) in [
        (EnemyKind::Lancer, 90.0, 380.0),
        (EnemyKind::Bulwark, 500.0, 360.0),
        (EnemyKind::Loom, 110.0, 620.0),
        (EnemyKind::Mote, 480.0, 640.0),
    ]
    .into_iter()
    .enumerate()
    {
        let (c, _) = super::entities::tier(kind);
        let drift = 6.0 * (ctx.ui_time * 0.3 + k as f32).sin();
        for inst in silhouette(kind) {
            let mut i = inst;
            i.center = place([x, y + drift], PI, inst.center);
            i.rot += PI;
            ui.sink.push(Layer::L5, i.stroke(1.5, c.a(0.25)));
        }
    }
    let start = ui_age(ctx, |e| {
        matches!(
            e,
            SceneEvent::StateChanged {
                to: ViewState::SectorIntro
            }
        )
    });
    let (scale, fade) = start.map_or((1.0, 1.0), |a| {
        let k = (a / 0.35).min(1.0);
        (1.0 + 0.06 * k, 1.0 - k)
    });
    logo::build(ui.sink, [300.0, 210.0], 10.0, ctx.ui_time, scale, fade);
    ui.centred(
        "THE STORM PAYS",
        TextStyle::DisplayM,
        252.0,
        UI_DIM.fade(fade),
    );
    if let Some(m) = &s.menu {
        menu(ctx, ui, m, 470.0);
    }
    // The HI line sits under the last menu row (the sim's title menu has
    // 3 or 4 rows depending on VOLUME).
    let rows = s.menu.as_ref().map_or(3, |m| m.items.len().max(1));
    let hi_y = 470.0 + 18.0 + (rows - 1) as f32 * 44.0 + 26.0;
    ui.text(TextItem::new(TextLayer::Hud, "HI", TextStyle::Label, 236.0, hi_y + 2.0).color(UI_DIM));
    ui.text(
        TextItem::new(
            TextLayer::Hud,
            format!("{:09}", s.high_score.min(999_999_999)),
            TextStyle::NumS,
            256.0,
            hi_y,
        )
        .color(UI_DIM),
    );
    // Controls in keycaps, and the one-line photosensitivity notice.
    let mut x = 60.0;
    for (key, label) in [
        ("ARROWS", "MOVE"),
        ("Z", "FIRE"),
        ("SHIFT", "FOCUS"),
        ("X", "MEGABLAST"),
    ] {
        x += keycap(
            ui.sink,
            Layer::L11,
            ui.texts,
            TextLayer::Hud,
            x,
            736.0,
            key,
            1.0,
        ) + 6.0;
        ui.text(TextItem::new(TextLayer::Hud, label, TextStyle::Hint, x, 737.0).color(UI_DIM));
        x += approx_width(label, TextStyle::Hint) + 18.0;
    }
    ui.centred(
        "SENSITIVE TO FLASHES? SET EFFECTS TO REDUCED",
        TextStyle::Hint,
        770.0,
        UI_DIM,
    );
}

fn sector_intro(ctx: &Ctx, ui: &mut Ui, t: f32) {
    let s = ctx.scene;
    let a = if t > 2.0 {
        (1.0 - (t - 2.0) / 0.5).max(0.0)
    } else {
        1.0
    };
    let grow = smoothstep(0.0, 0.3, t);
    for y in [330.0, 410.0] {
        ui.sink.push(
            Layer::L2,
            Instance::new(RECT, [300.0, y], [240.0 * grow, 0.5]).fill(UI_TEXT.a(0.6 * a)),
        );
    }
    ui.texts.push(
        TextItem::new(
            TextLayer::Field,
            format!("SECTOR {}", s.sector),
            TextStyle::DisplayL,
            300.0,
            346.0 - 17.0,
        )
        .align(Align::Center)
        .color(UI_TEXT.a(a)),
    );
    ui.texts.push(
        TextItem::new(
            TextLayer::Field,
            s.sector_name.clone(),
            TextStyle::DisplayM,
            300.0,
            386.0 - 10.0,
        )
        .align(Align::Center)
        .color(ambient(s.sector).accent.a(a)),
    );
}

fn warning(ctx: &Ctx, ui: &mut Ui, t: f32) {
    let s = ctx.scene;
    let sentinel = s
        .boss
        .as_ref()
        .is_some_and(|b| matches!(b.kind, BossKind::Sentinel | BossKind::SentinelMk2));
    let len = if sentinel { 1.5 } else { 3.0 };
    let io = smoothstep(0.0, 0.25, t).min(smoothstep(0.0, 0.25, len - t));
    let scroll = ctx.world_time * 80.0;
    for (y, dir) in [(318.0, 1.0), (454.0, -1.0)] {
        ui.sink.push(
            Layer::L2,
            Instance::new(STRIPES, [300.0, y], [300.0, 14.0])
                .fill(WARN.a(0.5 * io))
                .param(scroll * dir),
        );
    }
    // The 24 px border band, 1.5 Hz sine at α ≤ 0.18.
    let band = WARN.a(0.18 * io * sine01(t, 1.5));
    for (cx, cy, hx, hy) in [
        (300.0, 12.0, 300.0, 12.0),
        (300.0, 788.0, 300.0, 12.0),
        (12.0, 400.0, 12.0, 376.0),
        (588.0, 400.0, 12.0, 376.0),
    ] {
        ui.sink.push(
            Layer::L2,
            Instance::new(RECT, [cx, cy], [hx, hy])
                .fill(band)
                .flags(ADDITIVE),
        );
    }
    let pulse = 0.55 + 0.45 * sine01(t, 1.5);
    ui.texts.push(
        TextItem::new(
            TextLayer::Field,
            "WARNING",
            TextStyle::DisplayXl,
            300.0,
            368.0 - 24.0,
        )
        .align(Align::Center)
        .color(WARN.a(io * pulse)),
    );
    if let Some(b) = &s.boss {
        ui.texts.push(
            TextItem::new(
                TextLayer::Field,
                boss_name(b.kind),
                TextStyle::Label,
                300.0,
                424.0 - 7.0,
            )
            .align(Align::Center)
            .color(UI_TEXT.a(io)),
        );
    }
}

fn tally(ctx: &Ctx, ui: &mut Ui, t: f32, title: &str) {
    let Some(ty) = &ctx.scene.tally else {
        return;
    };
    let rise = smoothstep(0.0, 0.3, t);
    let dy = 24.0 * (1.0 - rise);
    ui.panel([300.0, 380.0 + dy], [220.0, 200.0], 14.0, rise);
    ui.centred(
        title,
        if title == "VICTORY" {
            TextStyle::DisplayXl
        } else {
            TextStyle::DisplayL
        },
        196.0 + dy,
        UI_TEXT.fade(rise),
    );
    for (i, (label, value, bonus)) in ty.lines.iter().take(ty.revealed).enumerate() {
        let y = 262.0 + i as f32 * 30.0 + dy;
        let reveal = ctx
            .log
            .iter()
            .filter(|l| matches!(l.event, SceneEvent::TallyLine))
            .nth(i)
            .map_or(1.0, |l| ((ctx.ui_time - l.ui) / 0.3).clamp(0.0, 1.0));
        ui.text(TextItem::new(
            TextLayer::Hud,
            label.clone(),
            TextStyle::Body,
            104.0,
            y + 2.0,
        ));
        ui.text(
            TextItem::new(
                TextLayer::Hud,
                thousands((*value as f32 * reveal) as u64),
                TextStyle::NumM,
                330.0,
                y,
            )
            .align(Align::Right),
        );
        ui.text(
            TextItem::new(
                TextLayer::Hud,
                format!("+{}", thousands((*bonus as f32 * reveal) as u64)),
                TextStyle::NumM,
                496.0,
                y,
            )
            .align(Align::Right)
            .color(GOLD),
        );
    }
    if let Some(rank) = ty.rank {
        let slam = ui_age(ctx, |e| matches!(e, SceneEvent::TallyDone))
            .map_or(1.0, |a| (a / 0.12).min(1.0));
        let k = 1.3 - 0.3 * slam;
        let (c, glow) = match rank {
            'S' => (WHITE, 0.5),
            'A' => (YOU_HI, 0.0),
            _ => (UI_DIM, 0.0),
        };
        ui.quad(
            Instance::new(CHAMFER, [300.0, 500.0 + dy], [32.0 * k, 32.0 * k])
                .param(8.0)
                .stroke(1.5, YOU_CYAN.a(if glow > 0.0 { 1.0 } else { 0.5 }))
                .glow(10.0, glow),
        );
        ui.text(
            TextItem::new(
                TextLayer::Hud,
                rank.to_string(),
                TextStyle::Rank,
                300.0,
                470.0 + dy - 10.0 * (k - 1.0),
            )
            .align(Align::Center)
            .color(c)
            .scale(k),
        );
        let done = ui_age(ctx, |e| matches!(e, SceneEvent::TallyDone)).unwrap_or(0.0);
        if done >= 1.0 {
            prompt(
                ui.sink,
                Layer::L11,
                ui.texts,
                TextLayer::Hud,
                300.0,
                550.0 + dy,
                Some("ENTER"),
                "CONTINUE",
                TextStyle::Item,
                UI_TEXT,
            );
        }
    }
}

/// The 40×40 SDF icon of shop row `i` (§6.5).
fn shop_icon(ui: &mut Ui, i: usize, c: [f32; 2]) {
    let cyan = |inst: Instance| inst.stroke(1.5, YOU_CYAN).fill(YOU_DEEP.a(0.35));
    let mut q: Vec<Instance> = match i {
        0 => (0..3)
            .map(|k| {
                Instance::new(CAPSULE, [c[0] - 8.0 + 8.0 * k as f32, c[1]], [2.0, 12.0])
                    .fill(YOU_CYAN.a(0.8))
            })
            .collect(),
        1 => [-9.0, 9.0]
            .iter()
            .map(|&dx| cyan(Instance::new(CHEVRON, [c[0] + dx, c[1]], [7.0, 9.0]).param(3.5)))
            .collect(),
        2 => vec![Instance::new(CAPSULE, c, [2.0, 12.0])
            .rot(PI)
            .fill(YOU_CYAN.a(0.8))],
        3 => vec![cyan(Instance::new(CHEVRON, c, [7.0, 8.0]).param(3.5))],
        4 => vec![
            Instance::new(ARC, [c[0], c[1] + 6.0], [14.0, 14.0])
                .param(2.4)
                .stroke(2.0, YOU_CYAN),
            Instance::new(DIAMOND, [c[0], c[1] + 2.0], [4.0, 5.0])
                .stroke(1.0, GOLD_HI)
                .fill(GOLD.a(0.85)),
        ],
        5 => (0..3)
            .map(|k| {
                cyan(Instance::new(
                    HEXAGON,
                    [c[0] - 12.0 + 12.0 * k as f32, c[1]],
                    [5.0, 5.0],
                ))
            })
            .collect(),
        6 => vec![Instance::new(RECT, c, [14.0, 4.5]).fill(YOU_CYAN.a(0.85))],
        7 => vec![cyan(Instance::new(CHEVRON, c, [14.0, 16.0]).param(7.0))],
        _ => vec![cyan(Instance::new(CHEVRON, c, [10.0, 12.0]).param(5.0)).glow(6.0, 0.4)],
    };
    for inst in q.drain(..) {
        ui.quad(inst);
    }
}

fn shop(ctx: &Ctx, ui: &mut Ui) {
    let s = ctx.scene;
    let Some(sh) = &s.shop else {
        return;
    };
    ui.quad(Instance::new(RECT, [300.0, 400.0], [300.0, 400.0]).fill(UI_PANEL.a(0.6)));
    ui.text(TextItem::new(
        TextLayer::Hud,
        "SHOP",
        TextStyle::DisplayL,
        32.0,
        24.0,
    ));
    ui.text(
        TextItem::new(
            TextLayer::Hud,
            thousands(s.credits as u64),
            TextStyle::NumL,
            568.0,
            30.0,
        )
        .align(Align::Right)
        .color(GOLD),
    );
    ui.quad(Instance::new(RECT, [300.0, 76.0], [268.0, 0.5]).fill(UI_RULE));
    let failed = ui_age(ctx, |e| matches!(e, SceneEvent::ShopPurchaseFailed { .. }));
    let bought = ui_age(ctx, |e| matches!(e, SceneEvent::ShopItemBought));
    for row in 0..=sh.items.len().min(8) {
        let top = 88.0 + row as f32 * 60.0;
        let sel = row == sh.cursor;
        let shake = match failed {
            Some(a) if sel && a < 0.18 => 4.0 * (a / 0.18 * 3.0 * TAU).sin(),
            _ => 0.0,
        };
        let c = [300.0 + shake, top + 27.0];
        let mut card = Instance::new(CHAMFER, c, [268.0, 27.0]).param(8.0);
        card = if sel {
            card.stroke(1.5, YOU_CYAN)
                .fill(hex(0x0E1830, 230))
                .glow(6.0, 0.5)
        } else {
            card.stroke(1.0, UI_RULE).fill(UI_PANEL.a(0.8))
        };
        ui.quad(card);
        if sel {
            ui.quad(Instance::new(RECT, [33.5 + shake, c[1]], [1.5, 20.0]).fill(YOU_CYAN));
            if let Some(a) = bought.filter(|&a| a < 0.1) {
                ui.quad(
                    Instance::new(CHAMFER, c, [268.0, 27.0])
                        .param(8.0)
                        .fill(WHITE.a(0.35 * (1.0 - a / 0.1)))
                        .flags(ADDITIVE),
                );
            }
        }
        let x = 32.0 + shake;
        shop_icon(ui, row, [x + 28.0, c[1]]);
        let Some(item) = sh.items.get(row) else {
            let next = ["HALO DRIFT", "FOUNDRY WARD", "THE CORE"][(s.sector as usize).min(2)];
            ui.text(
                TextItem::new(
                    TextLayer::Hud,
                    format!("LAUNCH · SECTOR {}: {next}", (s.sector + 1).min(3)),
                    TextStyle::Item,
                    x + 56.0,
                    top + 18.0,
                )
                .color(if sel { YOU_HI } else { YOU_CYAN }),
            );
            continue;
        };
        let maxed = item.level >= item.max_level && item.max_level > 0;
        let name_c = if maxed {
            UI_DIM
        } else if sel {
            YOU_HI
        } else {
            UI_TEXT
        };
        ui.text(
            TextItem::new(
                TextLayer::Hud,
                item.name.clone(),
                TextStyle::Item,
                x + 56.0,
                top + 7.0,
            )
            .color(name_c),
        );
        let desc: String = item.desc.chars().take(52).collect();
        ui.text(
            TextItem::new(TextLayer::Hud, desc, TextStyle::Body, x + 56.0, top + 29.0)
                .color(UI_DIM),
        );
        for l in 0..item.max_level {
            let pip = Instance::new(
                RECT,
                [x + 400.0 - (item.max_level - l) as f32 * 9.0, top + 14.0],
                [3.0, 3.0],
            );
            ui.quad(if l < item.level {
                pip.fill(YOU_CYAN)
            } else {
                pip.stroke(1.0, UI_FAINT)
            });
        }
        if maxed {
            ui.text(
                TextItem::new(
                    TextLayer::Hud,
                    "MAX",
                    TextStyle::Label,
                    x + 520.0,
                    top + 20.0,
                )
                .align(Align::Right)
                .color(YOU_CYAN),
            );
        } else if let Some(price) = item.price {
            let flash = failed.is_some_and(|a| sel && a < 0.2);
            let c = if flash {
                WARN
            } else if item.affordable {
                GOLD
            } else {
                GOLD.a(0.4)
            };
            ui.text(
                TextItem::new(
                    TextLayer::Hud,
                    thousands(price as u64),
                    TextStyle::NumM,
                    x + 520.0,
                    top + 8.0,
                )
                .align(Align::Right)
                .color(c),
            );
            if !item.affordable {
                let need = price.saturating_sub(s.credits);
                ui.text(
                    TextItem::new(
                        TextLayer::Hud,
                        format!("NEED {}", thousands(need as u64)),
                        TextStyle::NumS,
                        x + 520.0,
                        top + 30.0,
                    )
                    .align(Align::Right)
                    .color(UI_DIM),
                );
            }
        }
        if sel && sh.sell_hold > 0.0 && item.owned {
            let w = 60.0 * sh.sell_hold.clamp(0.0, 1.0);
            ui.quad(
                Instance::new(
                    CAPSULE,
                    [x + 460.0 + w * 0.5, top + 46.0],
                    [2.0, (0.5 * w).max(2.0)],
                )
                .rot(PI / 2.0)
                .fill(GOLD.a(0.9)),
            );
        }
    }
    // Detail strip: the selected item's text, its sell value or the
    // failure reason (1.5 s), then the keycap hint bar.
    let (detail, colour) = match ctx.log.iter().rev().find_map(|l| match &l.event {
        SceneEvent::ShopPurchaseFailed { reason } if ctx.ui_time - l.ui < 1.5 => {
            Some(reason.clone())
        }
        _ => None,
    }) {
        Some(reason) => (reason, WARN),
        None => match sh.items.get(sh.cursor) {
            Some(it) if it.owned => (
                format!(
                    "{}  ·  SELLS FOR {}",
                    it.desc,
                    thousands(it.sell_value as u64)
                ),
                UI_TEXT,
            ),
            Some(it) => (it.desc.clone(), UI_TEXT),
            None => ("CLOSE THE SHOP AND FLY ON".into(), UI_TEXT),
        },
    };
    ui.text(TextItem::new(TextLayer::Hud, detail, TextStyle::Body, 32.0, 652.0).color(colour));
    let mut x = 120.0;
    for (key, label) in [
        ("ARROWS", "SELECT"),
        ("ENTER", "BUY"),
        ("BACKSPACE", "HOLD TO SELL"),
    ] {
        x += keycap(
            ui.sink,
            Layer::L11,
            ui.texts,
            TextLayer::Hud,
            x,
            756.0,
            key,
            1.0,
        ) + 6.0;
        ui.text(TextItem::new(TextLayer::Hud, label, TextStyle::Hint, x, 757.0).color(UI_DIM));
        x += approx_width(label, TextStyle::Hint) + 18.0;
    }
}

fn game_over(ctx: &Ctx, ui: &mut Ui, t: f32) {
    let s = ctx.scene;
    ui.scrim(VOID.a(0.75 * (t / 2.0).min(1.0)));
    let rules = smoothstep(0.0, 0.4, t);
    for y in [286.0, 352.0] {
        ui.quad(Instance::new(RECT, [300.0, y], [200.0 * rules, 0.5]).fill(UI_TEXT.a(0.6)));
    }
    ui.centred("GAME OVER", TextStyle::DisplayXl, 294.0, UI_TEXT);
    ui.text(
        TextItem::new(
            TextLayer::Hud,
            format!("{:09}", s.score.min(999_999_999)),
            TextStyle::NumL,
            300.0,
            372.0,
        )
        .align(Align::Center)
        .scale(1.3),
    );
    let record = s.score >= s.high_score && s.score > 0;
    if record {
        ui.centred("NEW RECORD", TextStyle::DisplayM, 412.0, YOU_HI);
        ui.quad(Instance::new(RECT, [300.0, 436.0], [70.0, 0.75]).fill(YOU_CYAN));
    }
    ui.centred(
        format!("SECTOR {} · BEST CHAIN {}", s.sector, s.chain.best),
        TextStyle::Body,
        448.0,
        UI_TEXT.a(0.9),
    );
    if let Some(m) = &s.menu {
        menu(ctx, ui, m, 490.0);
    }
}

/// The beam wipe (§6.6): on a state change a white 600×2 beam sweeps down
/// covering with `VOID` (0.25 s), then sweeps again revealing (0.25 s).
fn wipe(ctx: &Ctx, sink: &mut InstanceSink) {
    let Some(a) = ui_age(ctx, |e| {
        matches!(
            e,
            SceneEvent::StateChanged {
                to: ViewState::SectorIntro | ViewState::Shop | ViewState::Title
            }
        )
    })
    .filter(|&a| a < 0.5) else {
        return;
    };
    let (y, covered_from_top) = if a < 0.25 {
        (800.0 * a / 0.25, true)
    } else {
        (800.0 * (a - 0.25) / 0.25, false)
    };
    let (c0, c1) = if covered_from_top {
        (0.0, y)
    } else {
        (y, 800.0)
    };
    if c1 > c0 {
        sink.push(
            Layer::L12,
            Instance::new(RECT, [300.0, 0.5 * (c0 + c1)], [300.0, 0.5 * (c1 - c0)]).fill(VOID),
        );
    }
    sink.push(
        Layer::L12,
        Instance::new(CAPSULE, [300.0, y], [1.0, 300.0])
            .rot(PI / 2.0)
            .fill(WHITE)
            .glow(10.0, 0.6)
            .flags(GLOW_FROM_FILL),
    );
}
