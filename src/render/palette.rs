//! Colour tokens (ART_DIRECTION §2). Authored as sRGB hex with straight
//! alpha; instances carry the sRGB bytes and the shader linearises them
//! (§2.4), so blending happens in linear light. Clear colours go through
//! the same EOTF on the CPU because `wgpu::Color` is linear for sRGB
//! targets.

use bytemuck::{Pod, Zeroable};

/// sRGB bytes with straight alpha.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct Srgba(pub [u8; 4]);

/// `hex(0xRRGGBB, a)`.
pub const fn hex(rgb: u32, a: u8) -> Srgba {
    Srgba([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, a])
}

/// Exact piecewise sRGB EOTF.
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

impl Srgba {
    /// Same colour, alpha `a` in 0..=1.
    pub fn a(self, a: f32) -> Self {
        let [r, g, b, _] = self.0;
        Self([r, g, b, (a.clamp(0.0, 1.0) * 255.0).round() as u8])
    }

    /// Multiplies the alpha (fades, blinks, proximity dims).
    pub fn fade(self, k: f32) -> Self {
        self.a(self.alpha() * k)
    }

    pub fn alpha(self) -> f32 {
        self.0[3] as f32 / 255.0
    }

    /// Per-channel lerp in sRGB bytes (hit-feedback "toward white" lerps).
    pub fn lerp(self, to: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mut out = [0u8; 4];
        for (i, o) in out.iter_mut().enumerate() {
            let (a, b) = (self.0[i] as f32, to.0[i] as f32);
            *o = (a + (b - a) * t).round() as u8;
        }
        Self(out)
    }

    /// Linear RGB + straight alpha.
    pub fn to_linear(self) -> [f32; 4] {
        let [r, g, b, a] = self.0;
        [
            srgb_to_linear(r as f32 / 255.0),
            srgb_to_linear(g as f32 / 255.0),
            srgb_to_linear(b as f32 / 255.0),
            a as f32 / 255.0,
        ]
    }

    /// A clear colour for an sRGB target.
    pub fn to_wgpu_linear(self) -> wgpu::Color {
        let [r, g, b, a] = self.to_linear();
        wgpu::Color {
            r: r as f64,
            g: g as f64,
            b: b as f64,
            a: a as f64,
        }
    }

    /// glyphon linearises `glyphon::Color` itself (§2.4 item 4).
    pub fn to_glyphon(self) -> glyphon::Color {
        let [r, g, b, a] = self.0;
        glyphon::Color::rgba(r, g, b, a)
    }

    /// Relative luminance of the opaque colour.
    pub fn luminance(self) -> f32 {
        let [r, g, b, _] = self.to_linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
}

pub const VOID: Srgba = hex(0x05070E, 255);
pub const LETTERBOX: Srgba = hex(0x020308, 255);
pub const INK: Srgba = hex(0x14020F, 230);
pub const YOU_CORE: Srgba = hex(0xFFFFFF, 255);
pub const YOU_HI: Srgba = hex(0xC9FBFF, 255);
pub const YOU_CYAN: Srgba = hex(0x2FE0FF, 255);
pub const YOU_DEEP: Srgba = hex(0x0B6E99, 255);
pub const YOU_FOCUS: Srgba = hex(0x8DB6FF, 255);
pub const T1_AMBER: Srgba = hex(0xFF9F1C, 255);
pub const T2_ORANGE: Srgba = hex(0xFF6B1A, 255);
pub const T3_RED: Srgba = hex(0xFF3B30, 255);
pub const T4_CRIMSON: Srgba = hex(0xE8143C, 255);
pub const HOT_CORE: Srgba = hex(0xFFF0D6, 255);
pub const BULLET_CORE: Srgba = hex(0xFFFFFF, 255);
pub const BULLET_RING: Srgba = hex(0xFF2EC8, 255);
pub const GOLD: Srgba = hex(0xFFD83A, 255);
pub const GOLD_HI: Srgba = hex(0xFFF6C2, 255);
pub const POWER: Srgba = hex(0xFFFFFF, 255);
pub const POWER_FRINGE: Srgba = hex(0xBFF6FF, 255);
pub const UI_TEXT: Srgba = hex(0xE8EEF6, 255);
pub const UI_DIM: Srgba = hex(0xA0AEC4, 255);
pub const UI_FAINT: Srgba = hex(0x46546B, 255);
pub const UI_PANEL: Srgba = hex(0x0A1022, 219);
pub const UI_RULE: Srgba = hex(0x22304A, 255);
pub const WARN: Srgba = hex(0xFF3B30, 255);
/// `DEAD` (destroyed parts, craters) is `UI_FAINT` (§2.1).
pub const DEAD: Srgba = UI_FAINT;
pub const WHITE: Srgba = hex(0xFFFFFF, 255);
pub const CLEAR: Srgba = hex(0x000000, 0);

/// Every named token with its spec hex, for the swatch scene and tests.
pub const TOKENS: [(&str, Srgba); 23] = [
    ("VOID", VOID),
    ("LETTERBOX", LETTERBOX),
    ("INK", hex(0x14020F, 255)),
    ("YOU_CORE", YOU_CORE),
    ("YOU_HI", YOU_HI),
    ("YOU_CYAN", YOU_CYAN),
    ("YOU_DEEP", YOU_DEEP),
    ("YOU_FOCUS", YOU_FOCUS),
    ("T1_AMBER", T1_AMBER),
    ("T2_ORANGE", T2_ORANGE),
    ("T3_RED", T3_RED),
    ("T4_CRIMSON", T4_CRIMSON),
    ("HOT_CORE", HOT_CORE),
    ("BULLET_RING", BULLET_RING),
    ("GOLD", GOLD),
    ("GOLD_HI", GOLD_HI),
    ("POWER_FRINGE", POWER_FRINGE),
    ("UI_TEXT", UI_TEXT),
    ("UI_DIM", UI_DIM),
    ("UI_FAINT", UI_FAINT),
    ("UI_PANEL", hex(0x0A1022, 255)),
    ("UI_RULE", UI_RULE),
    ("WARN", WARN),
];

/// Sector ambient palette (§2.2): background only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ambient {
    pub void: Srgba,
    pub stars: Srgba,
    pub structure: Srgba,
    pub grid: Srgba,
    pub body: Srgba,
    pub accent: Srgba,
}

pub const AMBIENTS: [Ambient; 3] = [
    Ambient {
        void: hex(0x050B12, 255),
        stars: hex(0x86D3DA, 140),
        structure: hex(0x2B8792, 46),
        grid: hex(0x1A5A63, 36),
        body: hex(0x3FA3AE, 15),
        accent: hex(0x7FD9E0, 255),
    },
    Ambient {
        void: hex(0x0B0708, 255),
        stars: hex(0xE0AE88, 140),
        structure: hex(0x9A4A24, 61),
        grid: hex(0x63301A, 46),
        body: hex(0xD05A22, 18),
        accent: hex(0xE8A27A, 255),
    },
    Ambient {
        void: hex(0x08061A, 255),
        stars: hex(0xB3A2FF, 140),
        structure: hex(0x6446B8, 66),
        grid: hex(0x3E2C80, 51),
        body: hex(0x8466EE, 20),
        accent: hex(0xB49CFF, 255),
    },
];

/// Ambient for sector 1..=3 (clamped).
pub fn ambient(sector: u8) -> &'static Ambient {
    &AMBIENTS[(sector.clamp(1, 3) - 1) as usize]
}

/// Constants prepended to the WGSL source at pipeline creation (§7.3), so
/// the shader can never drift from this file.
pub fn wgsl_prelude() -> String {
    let c = |name: &str, s: Srgba| {
        let [r, g, b, a] = s.to_linear();
        format!("const {name}: vec4<f32> = vec4<f32>({r:?}, {g:?}, {b:?}, {a:?});\n")
    };
    [
        c("INK", INK),
        c("VOID_C", VOID.a(0.9)),
        c("RET_ARC", YOU_HI),
        c("RET_TICK", YOU_CYAN.a(0.9)),
        c("RET_CORE", YOU_CORE),
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_through_linear_within_one_step() {
        for (_, t) in TOKENS {
            let lin = t.to_linear();
            for i in 0..3 {
                let back = (linear_to_srgb(lin[i]) * 255.0).round() as i32;
                assert!((back - t.0[i] as i32).abs() <= 1, "{t:?}");
            }
        }
        let m = hex(0xFF2EC8, 255);
        assert_eq!(m.0, [0xFF, 0x2E, 0xC8, 0xFF]);
    }

    #[test]
    fn luminances_match_the_spec_table() {
        let close = |s: Srgba, l: f32| (s.luminance() - l).abs() < 0.015;
        assert!(close(YOU_CYAN, 0.61));
        assert!(close(BULLET_RING, 0.27));
        assert!(close(UI_DIM, 0.42));
        assert!(close(T3_RED, 0.25));
        assert!(close(GOLD, 0.71));
    }

    #[test]
    fn void_clear_is_linear() {
        let c = VOID.to_wgpu_linear();
        assert!((linear_to_srgb(c.b as f32) * 255.0 - 14.0).abs() < 0.5);
    }

    #[test]
    fn prelude_declares_ink() {
        assert!(wgsl_prelude().contains("const INK"));
    }
}
