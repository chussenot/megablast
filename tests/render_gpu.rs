//! Pixel-level acceptance checks for the renderer (ART_DIRECTION §8),
//! run through the real headless renderer. They skip (pass with a note)
//! on a machine with no wgpu adapter, so `cargo test` stays green there.

use megablast::render::offscreen::OffscreenTarget;
use megablast::render::palette::{self, Srgba};
use megablast::render::scenes::{self, BuiltScene};
use megablast::render::{HeadlessOptions, Renderer};

struct Image {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

impl Image {
    fn at(&self, x: u32, y: u32) -> [u8; 4] {
        assert!(
            x < self.w && y < self.h,
            "pixel ({x}, {y}) outside the image"
        );
        let i = ((y * self.w + x) * 4) as usize;
        [self.px[i], self.px[i + 1], self.px[i + 2], self.px[i + 3]]
    }

    fn close(&self, x: u32, y: u32, c: Srgba, tol: i32) -> bool {
        let p = self.at(x, y);
        (0..3).all(|i| (p[i] as i32 - c.0[i] as i32).abs() <= tol)
    }
}

fn renderer() -> Option<Renderer> {
    match Renderer::new_headless(HeadlessOptions::default()) {
        Ok(r) => Some(r),
        Err(e) => {
            eprintln!("skipping GPU test: {e}");
            None
        }
    }
}

fn render(r: &mut Renderer, b: &BuiltScene, size: [u32; 2]) -> Image {
    let target = OffscreenTarget::new(r, size[0], size[1]);
    r.render_data(&target.frame_target(), &b.frame_at(size));
    Image {
        w: size[0],
        h: size[1],
        px: target.read_rgba(r).expect("readback"),
    }
}

#[test]
fn step1_void_and_every_token_swatch_sample_at_their_hex() {
    let Some(mut r) = renderer() else { return };
    let b = scenes::build("swatches").unwrap();
    let img = render(&mut r, &b, [600, 800]);
    assert!(img.close(3, 3, palette::VOID, 1), "{:?}", img.at(3, 3));
    let all: Vec<(&str, Srgba)> = palette::TOKENS
        .iter()
        .copied()
        .chain(palette::AMBIENTS.iter().map(|a| ("sector void", a.void)))
        .collect();
    for (i, (name, c)) in all.into_iter().enumerate() {
        let [x, y] = scenes::swatch_center(i);
        assert!(
            img.close(x as u32, y as u32, c, 1),
            "{name}: {:?} vs {:?}",
            img.at(x as u32, y as u32),
            c
        );
    }
}

#[test]
fn step1_sector_scenes_clear_to_the_sector_void() {
    let Some(mut r) = renderer() else { return };
    let b = scenes::build("showcase").unwrap();
    let img = render(&mut r, &b, [600, 800]);
    assert!(
        img.close(2, 400, palette::ambient(1).void, 1),
        "{:?}",
        img.at(2, 400)
    );
}

fn white(p: [u8; 4]) -> bool {
    p[0] >= 250 && p[1] >= 250 && p[2] >= 250
}

#[test]
fn step3_every_bullet_centre_is_white() {
    let Some(mut r) = renderer() else { return };
    for name in ["showcase", "boss_overload_focus"] {
        let b = scenes::build(name).unwrap();
        let img = render(&mut r, &b, [600, 800]);
        let mut cores = 0;
        for bl in &b.scene.enemy_bullets {
            // The HUD edge bands draw above bullets by design (C3).
            if !(0.0..600.0).contains(&bl.x) || !(76.0..744.0).contains(&bl.y) {
                continue;
            }
            let overlapped = b.scene.enemy_bullets.iter().any(|o| {
                !std::ptr::eq(o, bl)
                    && (o.x - bl.x).hypot(o.y - bl.y) < 2.0 * (o.radius + bl.radius) + 4.0
            });
            if overlapped {
                continue;
            }
            let (x, y) = (bl.x as u32, bl.y as u32);
            assert!(
                white(img.at(x, y)),
                "{name}: bullet {bl:?} centre {:?}",
                img.at(x, y)
            );
            cores += 1;
        }
        assert!(cores >= 100, "{name}: {cores} bullet cores");
    }
}

#[test]
fn step3_reticle_is_a_six_px_disc_and_reads_over_a_bullet() {
    let Some(mut r) = renderer() else { return };
    let b = scenes::build("focus_graze").unwrap();
    let img = render(&mut r, &b, [600, 800]);
    let (cx, cy) = (b.scene.player.x as u32, b.scene.player.y as u32);
    let run = (cx - 8..cx + 8).filter(|&x| white(img.at(x, cy))).count();
    assert!((5..=7).contains(&run), "reticle disc width {run}");
    // The VOID gap ring separates the core from the bullet under it.
    let gap = img.at(cx + 3, cy);
    assert!(gap.iter().take(3).all(|&c| c < 130), "gap {gap:?}");
}

// ------------------------------------------------------- step 3 leftovers

use megablast::render::frame::{FrameData, PrevFrame};
use megablast::render::layers::Layer;
use megablast::render::scene::{BulletKind, InvulnCause};

fn render_data(r: &mut Renderer, data: &FrameData, size: [u32; 2]) -> Image {
    let target = OffscreenTarget::new(r, size[0], size[1]);
    r.render_data(&target.frame_target(), data);
    Image {
        w: size[0],
        h: size[1],
        px: target.read_rgba(r).expect("readback"),
    }
}

/// Keeps only `layer`'s instances visible (and no text): the per-class
/// mask of the §8 step-3 luminance test.
fn only_layer(mut data: FrameData, layer: Layer) -> FrameData {
    let keep = data.range(layer, layer);
    for (i, inst) in data.instances.iter_mut().enumerate() {
        if !keep.contains(&(i as u32)) {
            // Off-field: composites like the reticle ignore their colours.
            inst.center = [-1.0e4, -1.0e4];
        }
    }
    data.texts.clear();
    data
}

fn lum(p: [f32; 3]) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

fn linear(p: [u8; 4]) -> [f32; 3] {
    [0, 1, 2].map(|i| palette::srgb_to_linear(p[i] as f32 / 255.0))
}

/// p99 luminance of the pixels that differ from the clear, skipping
/// pixels `skip` rejects.
fn p99_lum(img: &Image, clear: Srgba, skip: impl Fn(u32, u32) -> bool) -> f32 {
    let bg = lum(linear(clear.0));
    let mut ls: Vec<f32> = (0..img.h)
        .flat_map(|y| (0..img.w).map(move |x| (x, y)))
        .filter(|&(x, y)| !skip(x, y))
        .map(|(x, y)| lum(linear(img.at(x, y))))
        .filter(|&l| l > bg + 0.004)
        .collect();
    assert!(!ls.is_empty(), "class mask left no pixels");
    ls.sort_by(f32::total_cmp);
    ls[(ls.len() as f32 * 0.99) as usize]
}

#[test]
fn step3_masked_per_class_luminance() {
    let Some(mut r) = renderer() else { return };
    for name in ["showcase", "boss_overload_focus"] {
        let b = scenes::build(name).unwrap();
        let clear = b.frame().clear;
        let img = render_data(&mut r, &only_layer(b.frame(), Layer::L4), [600, 800]);
        let l4 = p99_lum(&img, clear, |_, _| false);
        assert!(l4 <= 0.35, "{name}: L4 p99 {l4}");
        // Core-role pixels (the hit core's disc and ring) are excluded.
        let core = b.scene.boss.as_ref().and_then(|bs| {
            bs.parts
                .iter()
                .find(|p| p.kind == megablast::render::scene::PartKind::Core)
                .map(|p| (p.x, p.y, p.radius + 12.0))
        });
        let img = render_data(&mut r, &only_layer(b.frame(), Layer::L5), [600, 800]);
        let l5 = p99_lum(&img, clear, |x, y| {
            core.is_some_and(|(cx, cy, cr)| (x as f32 - cx).hypot(y as f32 - cy) < cr)
        });
        assert!(l5 <= 0.55, "{name}: L5 p99 {l5}");
    }
}

#[test]
fn step3_reticle_stays_during_the_hit_blink() {
    let Some(mut r) = renderer() else { return };
    let mut b = scenes::build("focus_graze").unwrap();
    // World time 10.1 s: the 7.5 Hz square wave is in its α 0.45 half.
    b.scene.world_ticks = 1212;
    b.scene.player.invuln = 120;
    b.scene.player.invuln_cause = Some(InvulnCause::Hit);
    b.prev = PrevFrame::of(&b.scene);
    let img = render(&mut r, &b, [600, 800]);
    let (cx, cy) = (b.scene.player.x as u32, b.scene.player.y as u32);
    let run = (cx - 8..cx + 8).filter(|&x| white(img.at(x, cy))).count();
    assert!(
        (5..=7).contains(&run),
        "reticle disc width {run} during blink"
    );
}

/// Machado 2009 severity-1.0 matrices, linear RGB (§2.5).
const CVD: [(&str, [[f32; 3]; 3]); 3] = [
    (
        "protan",
        [
            [0.152286, 1.052583, -0.204868],
            [0.114503, 0.786281, 0.099216],
            [-0.003882, -0.048116, 1.051998],
        ],
    ),
    (
        "deutan",
        [
            [0.367322, 0.860646, -0.227968],
            [0.280085, 0.672501, 0.047413],
            [-0.011820, 0.042940, 0.968881],
        ],
    ),
    (
        "tritan",
        [
            [1.255528, -0.076749, -0.178779],
            [-0.078411, 0.930809, 0.147602],
            [0.004733, 0.691367, 0.303900],
        ],
    ),
];

fn simulate(m: &[[f32; 3]; 3], p: [f32; 3]) -> [f32; 3] {
    m.map(|row| (row[0] * p[0] + row[1] * p[1] + row[2] * p[2]).clamp(0.0, 1.0))
}

/// Protan, deutan and tritan simulations of `showcase` and
/// `boss_overload_focus` keep every isolated round bullet's
/// bright-dark-bright signature (white core, dark `INK` keyline outside
/// the ring), the cue that carries lethal vs player when hue fails.
/// Set `MEGABLAST_CVD_OUT=dir` to also write the simulated PNGs.
#[test]
fn step3_colour_blind_simulations_keep_the_bullet_signature() {
    let Some(mut r) = renderer() else { return };
    let out = std::env::var_os("MEGABLAST_CVD_OUT").map(std::path::PathBuf::from);
    for name in ["showcase", "boss_overload_focus"] {
        let b = scenes::build(name).unwrap();
        let img = render(&mut r, &b, [600, 800]);
        for (cvd, m) in &CVD {
            let sim = |x: u32, y: u32| simulate(m, linear(img.at(x, y)));
            if let Some(dir) = &out {
                let px: Vec<u8> = (0..img.h)
                    .flat_map(|y| (0..img.w).map(move |x| (x, y)))
                    .flat_map(|(x, y)| {
                        let c =
                            sim(x, y).map(|v| (palette::linear_to_srgb(v) * 255.0).round() as u8);
                        [c[0], c[1], c[2], 255]
                    })
                    .collect();
                std::fs::create_dir_all(dir).unwrap();
                let png = megablast::playtest::png::encode_rgba(img.w, img.h, &px);
                std::fs::write(dir.join(format!("{name}_{cvd}.png")), png).unwrap();
            }
            let mut checked = 0;
            for bl in &b.scene.enemy_bullets {
                let (ring, key) = match bl.kind {
                    BulletKind::Pellet => (3.4, 5.4),
                    BulletKind::Orb => (5.5, 8.4),
                    BulletKind::Heavy => (9.0, 14.0),
                    BulletKind::Needle => continue,
                };
                let isolated = b.scene.enemy_bullets.iter().all(|o| {
                    std::ptr::eq(o, bl)
                        || (o.x - bl.x).hypot(o.y - bl.y) > 2.0 * (o.radius + bl.radius) + 12.0
                });
                if !isolated || !(20.0..580.0).contains(&bl.x) || !(90.0..730.0).contains(&bl.y) {
                    continue;
                }
                let (x, y) = (bl.x.round() as u32, bl.y.round() as u32);
                let lc = lum(sim(x, y));
                let lr = lum(sim(x + ring as u32, y));
                let lk = lum(sim(x + key as u32, y));
                assert!(lc > 0.85, "{name} {cvd}: core L {lc} at {bl:?}");
                assert!(
                    lk < lr && lk < lc,
                    "{name} {cvd}: keyline {lk} ring {lr} core {lc} at {bl:?}"
                );
                checked += 1;
            }
            assert!(
                checked >= 20,
                "{name} {cvd}: only {checked} bullets checked"
            );
        }
    }
}

// ---------------------------------------------------------------- step 4

/// Bounding box (physical px) of bright pixels (L > 0.2) in a physical
/// region.
fn ink_box(img: &Image, r: [u32; 4]) -> Option<[u32; 4]> {
    let mut b: Option<[u32; 4]> = None;
    for y in r[1]..r[3] {
        for x in r[0]..r[2] {
            if lum(linear(img.at(x, y))) > 0.2 {
                let e = b.get_or_insert([x, y, x, y]);
                *e = [e[0].min(x), e[1].min(y), e[2].max(x), e[3].max(y)];
            }
        }
    }
    b
}

#[test]
fn step4_letterbox_and_hidpi_match_the_scaled_capture() {
    let Some(mut r) = renderer() else { return };
    let b = scenes::build("hud_states_2").unwrap();
    let base = render(&mut r, &b, [600, 800]);
    // Logical HUD crops: score, centre slot, credits, hull, megablast.
    let crops: [[f32; 4]; 5] = [
        [0.0, 0.0, 200.0, 40.0],
        [200.0, 0.0, 400.0, 44.0],
        [500.0, 26.0, 600.0, 48.0],
        [0.0, 750.0, 120.0, 790.0],
        [400.0, 750.0, 600.0, 790.0],
    ];
    for size in [[1000u32, 700u32], [1200, 1600]] {
        let img = render(&mut r, &b, size);
        let s = (size[0] as f32 / 600.0).min(size[1] as f32 / 800.0);
        let (vw, vh) = ((600.0 * s) as u32, (800.0 * s) as u32);
        let (vx, vy) = ((size[0] - vw) / 2, (size[1] - vh) / 2);
        if size == [1000, 700] {
            assert_eq!((vx, vw, vh), (237, 525, 700));
            for x in [5, 236, 763, 995] {
                assert!(
                    img.close(x, 350, palette::LETTERBOX, 1),
                    "bar at {x}: {:?}",
                    img.at(x, 350)
                );
            }
        }
        for c in crops {
            let phys = c.map(|v| v * s);
            let region = [
                vx + phys[0] as u32,
                vy + phys[1] as u32,
                vx + phys[2] as u32,
                vy + phys[3] as u32,
            ];
            let got = ink_box(&img, region).expect("ink in crop");
            let want = ink_box(&base, c.map(|v| v as u32)).expect("ink in base crop");
            let scaled = [
                vx as f32 + want[0] as f32 * s,
                vy as f32 + want[1] as f32 * s,
                vx as f32 + (want[2] + 1) as f32 * s - 1.0,
                vy as f32 + (want[3] + 1) as f32 * s - 1.0,
            ];
            for i in 0..4 {
                assert!(
                    // ±1 logical px.
                    (got[i] as f32 - scaled[i]).abs() <= s.max(1.0) + 0.01,
                    "{size:?} crop {c:?}: ink box {got:?} vs scaled {scaled:?}"
                );
            }
        }
    }
}

// ---------------------------------------------------------------- step 5

/// Measured silhouettes (2·half + stroke, §3.1) and tier hues of the
/// roster's normal column.
#[test]
fn step5_roster_sizes_and_tier_colours() {
    use megablast::render::scene::EnemyKind;
    let Some(mut r) = renderer() else { return };
    let b = scenes::build("roster").unwrap();
    // Background stars would widen the ink boxes: draw the roster alone.
    let mut data = b.frame();
    for i in data.range(Layer::L0, Layer::L2) {
        data.instances[i as usize].center = [-1.0e4, -1.0e4];
    }
    let img = render_data(&mut r, &data, [600, 800]);
    for (row, kind) in scenes::ROSTER.into_iter().enumerate() {
        let [cx, cy] = scenes::roster_pos(row, 0);
        let (x0, y0) = (cx as u32 - 50, cy as u32 - 40);
        let crop: Vec<(u32, u32, f32)> = (y0..y0 + 80)
            .flat_map(|y| (x0..x0 + 100).map(move |x| (x, y)))
            .map(|(x, y)| (x, y, lum(linear(img.at(x, y)))))
            .collect();
        let max = crop.iter().map(|c| c.2).fold(0.0, f32::max);
        // Tier hue at the brightest stroke pixel: G/R separates T1/T2/T3.
        let &(bx, by, _) = crop.iter().max_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
        let p = linear(img.at(bx, by));
        let gr = p[1] / p[0];
        let (tier, want) = match kind {
            EnemyKind::Mote => (palette::T1_AMBER, 0),
            EnemyKind::Skiff | EnemyKind::Lancer | EnemyKind::Riser => (palette::T2_ORANGE, 1),
            _ => (palette::T3_RED, 2),
        };
        let tiers = [palette::T1_AMBER, palette::T2_ORANGE, palette::T3_RED]
            .map(|t| linear(t.0)[1] / linear(t.0)[0]);
        let nearest = (0..3)
            .min_by(|&a, &b| (tiers[a] - gr).abs().total_cmp(&(tiers[b] - gr).abs()))
            .unwrap();
        assert_eq!(nearest, want, "{kind:?}: G/R {gr} vs {tier:?}");
        let expect = match kind {
            EnemyKind::Mote => [23.5, 21.5],
            EnemyKind::Lancer => [26.0, 32.0],
            EnemyKind::Bastion => [2.0 * 20.0 * 0.866 + 2.0, 42.0],
            _ => continue,
        };
        let ink: Vec<_> = crop.iter().filter(|c| c.2 > 0.45 * max).collect();
        let w = ink.iter().map(|c| c.0).max().unwrap() - ink.iter().map(|c| c.0).min().unwrap() + 1;
        let h = ink.iter().map(|c| c.1).max().unwrap() - ink.iter().map(|c| c.1).min().unwrap() + 1;
        assert!(
            (w as f32 - expect[0]).abs() <= 1.0 && (h as f32 - expect[1]).abs() <= 1.0,
            "{kind:?}: measured {w}x{h}, want {expect:?}"
        );
    }
}

// --------------------------------------------------------------- step 10

/// A resize storm: odd, tiny and extreme sizes render without a panic or
/// a wgpu validation error.
#[test]
fn step10_resize_storm() {
    let Some(mut r) = renderer() else { return };
    let b = scenes::build("stress").unwrap();
    for size in [
        [1u32, 1u32],
        [2, 900],
        [900, 2],
        [451, 601],
        [599, 801],
        [1000, 700],
        [37, 1913],
        [1600, 1200],
    ] {
        let img = render(&mut r, &b, size);
        assert_eq!(img.px.len() as u32, size[0] * size[1] * 4);
    }
    r.resize(winit::dpi::PhysicalSize::new(0, 0));
}

// ---------------------------------------------------------------- step 9

/// Keeps only the background layers L0-L2 (entities, FX, HUD and text
/// masked).
fn only_background(mut data: FrameData) -> FrameData {
    let keep = data.range(Layer::L0, Layer::L2);
    for (i, inst) in data.instances.iter_mut().enumerate() {
        if !keep.contains(&(i as u32)) {
            inst.center = [-1.0e4, -1.0e4];
        }
    }
    data.texts.clear();
    data
}

/// Connected pixel groups (8-neighbour) whose luminance is above `limit`,
/// as bounding boxes `[w, h]`.
fn bright_blobs(img: &Image, limit: f32) -> Vec<[u32; 2]> {
    let (w, h) = (img.w as usize, img.h as usize);
    let hot: Vec<bool> = (0..w * h)
        .map(|i| lum(linear(img.at((i % w) as u32, (i / w) as u32))) > limit)
        .collect();
    let mut seen = vec![false; w * h];
    let mut blobs = Vec::new();
    for start in 0..w * h {
        if !hot[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for (dx, dy) in [
                (-1i32, -1i32),
                (0, -1),
                (1, -1),
                (-1, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ] {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                    continue;
                }
                let j = ny as usize * w + nx as usize;
                if hot[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        blobs.push([(x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32]);
    }
    blobs
}

/// §8 step 9: with entities masked, no pixel above L 0.045 except star
/// blobs of at most 2 px. A 2 px disc off the pixel grid touches 3 pixels
/// across, so a blob may span 3 px (near streaks: 3 × 5 at 60 px/s);
/// anything structural above the cap would be far longer. Stars peak at
/// L ≤ 0.32.
#[test]
fn step9_background_stays_under_the_luminance_cap() {
    let Some(mut r) = renderer() else { return };
    for name in ["sector_1", "sector_2", "sector_3", "title"] {
        let b = scenes::build(name).unwrap();
        let img = render_data(&mut r, &only_background(b.frame()), [600, 800]);
        for [w, h] in bright_blobs(&img, 0.045) {
            assert!(
                w.min(h) <= 3 && w.max(h) <= 5,
                "{name}: a {w}x{h} px group above L 0.045"
            );
        }
        let max = (0..800)
            .flat_map(|y| (0..600).map(move |x| (x, y)))
            .map(|(x, y)| lum(linear(img.at(x, y))))
            .fold(0.0f32, f32::max);
        assert!(max <= 0.32, "{name}: star peak L {max}");
    }
}

/// §8 step 9: runs are identical (same scene, same pixels).
#[test]
fn step9_background_runs_are_identical() {
    let Some(mut r) = renderer() else { return };
    for name in ["sector_1", "sector_2", "sector_3"] {
        let b = scenes::build(name).unwrap();
        let a = render_data(&mut r, &only_background(b.frame()), [600, 800]);
        let c = render_data(
            &mut r,
            &only_background(scenes::build(name).unwrap().frame()),
            [600, 800],
        );
        assert!(a.px == c.px, "{name}: two runs differ");
    }
}

/// §8 step 10, headless: the real sim, played by the autopilot, rendered
/// frame by frame (2 ticks per frame = 60 fps) with an uncaptured-error
/// handler installed. Any wgpu validation error fails the run. The default
/// 1,500 frames keep `cargo test` quick; the documented soak is
/// `MEGABLAST_SOAK_FRAMES=36000` (10 minutes of play) in release.
#[test]
fn step10_soak_real_sim_has_no_wgpu_errors() {
    use megablast::game::Game;
    use megablast::playtest::{Autopilot, Skill};
    use megablast::render::frame::FrameInput;
    use megablast::render::scene::SceneView;
    use megablast::render::RenderState;
    use std::sync::{Arc, Mutex};

    let Some(mut r) = renderer() else { return };
    let errors = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = errors.clone();
    r.device()
        .on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            log.lock().unwrap().push(e.to_string())
        }));
    let frames: u32 = std::env::var("MEGABLAST_SOAK_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1_500);
    let target = OffscreenTarget::new(&r, 600, 800);
    let mut game = Game::with_seed(3);
    let mut bot = Autopilot::new(3, Skill::Average);
    let (mut drops, mut states) = (0u64, std::collections::BTreeSet::new());
    for _ in 0..frames {
        let prev = RenderState::from(&game);
        let mut events = Vec::new();
        for _ in 0..2 {
            let input = bot.input(&game);
            game.tick(&input, megablast::FIXED_DT);
            let t = game.world_ticks;
            events.extend(game.events.drain(..).map(|e| (t, e)));
        }
        let scene = SceneView::from_game(&game);
        states.insert(format!("{:?}", scene.state));
        let events = SceneView::events_from_game(&events);
        let input = FrameInput {
            scene: &scene,
            prev,
            alpha: 1.0,
            ui_dt: 2.0 / 120.0,
            events: &events,
            effects: r.effects(),
        };
        r.render_to_view(&target.frame_target(), &input);
        drops += r.last_stats().drops as u64;
    }
    // The readback waits for every submitted frame.
    target.read_rgba(&r).expect("readback");
    eprintln!("soak: {frames} frames, states {states:?}, {drops} dropped instances");
    let errors = errors.lock().unwrap();
    assert!(errors.is_empty(), "wgpu errors: {errors:?}");
}
