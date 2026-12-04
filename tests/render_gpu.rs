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
