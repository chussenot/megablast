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
