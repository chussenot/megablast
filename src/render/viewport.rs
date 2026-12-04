//! Letterboxing (ART_DIRECTION §7.7): integer maths, so the playfield
//! viewport, scissor and text scale agree to the pixel.

pub const FIELD_W: f32 = 600.0;
pub const FIELD_H: f32 = 800.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Letterbox {
    pub surface: [u32; 2],
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    /// Text scale `vp_w / 600`.
    pub text_scale: f32,
}

impl Letterbox {
    pub fn new(width: u32, height: u32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        let s = (width as f64 / 600.0).min(height as f64 / 800.0);
        let w = ((600.0 * s).floor() as u32).clamp(1, width);
        let h = ((800.0 * s).floor() as u32).clamp(1, height);
        Self {
            surface: [width, height],
            x: (width - w) / 2,
            y: (height - h) / 2,
            w,
            h,
            text_scale: w as f32 / 600.0,
        }
    }

    /// The two bars as `(x0, y0, x1, y1)` boxes in logical full-surface
    /// coordinates (the bars draw with a full-surface viewport, where the
    /// shader maps 600x800 onto the whole target). Zero-area at native
    /// aspect.
    pub fn bars(&self) -> [[f32; 4]; 2] {
        let sx = FIELD_W / self.surface[0] as f32;
        let sy = FIELD_H / self.surface[1] as f32;
        if self.w < self.surface[0] {
            let l = self.x as f32 * sx;
            let r = (self.x + self.w) as f32 * sx;
            [[0.0, 0.0, l, FIELD_H], [r, 0.0, FIELD_W, FIELD_H]]
        } else {
            let t = self.y as f32 * sy;
            let b = (self.y + self.h) as f32 * sy;
            [[0.0, 0.0, FIELD_W, t], [0.0, b, FIELD_W, FIELD_H]]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_size_fills_the_surface() {
        let v = Letterbox::new(600, 800);
        assert_eq!((v.x, v.y, v.w, v.h), (0, 0, 600, 800));
        assert_eq!(v.text_scale, 1.0);
    }

    #[test]
    fn wide_window_letterboxes_left_and_right() {
        let v = Letterbox::new(1000, 700);
        assert_eq!((v.x, v.y, v.w, v.h), (237, 0, 525, 700));
        let [l, r] = v.bars();
        assert!((l[2] - 237.0 * 0.6).abs() < 1e-3);
        assert!((r[0] - 762.0 * 0.6).abs() < 1e-3);
    }

    #[test]
    fn hidpi_and_minimum_sizes() {
        let v = Letterbox::new(1200, 1600);
        assert_eq!((v.w, v.h, v.text_scale), (1200, 1600, 2.0));
        let m = Letterbox::new(450, 600);
        assert_eq!((m.w, m.h, m.text_scale), (450, 600, 0.75));
    }
}
