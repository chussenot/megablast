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
        img.close(2, 790, palette::ambient(1).void, 1),
        "{:?}",
        img.at(2, 790)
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
            if !(0.0..600.0).contains(&bl.x) || !(0.0..800.0).contains(&bl.y) {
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
                if !isolated || !(20.0..580.0).contains(&bl.x) || !(20.0..780.0).contains(&bl.y) {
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
