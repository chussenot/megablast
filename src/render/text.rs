//! Text items and the type scale (ART_DIRECTION §6.2). Builders emit
//! `TextItem`s (pure data); the GPU side shapes and draws them in two
//! glyphon layers: field text below gameplay bullets, HUD text above.

use super::palette::Srgba;

/// Which glyphon renderer draws the item (§7.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextLayer {
    /// Hint, intro card, WARNING: below bullets.
    Field,
    /// HUD, menus, screens.
    Hud,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextStyle {
    DisplayXl,
    DisplayL,
    DisplayM,
    NumL,
    NumM,
    NumS,
    Label,
    Body,
    Item,
    Hint,
    /// The tally rank letter: Orbitron 800 at 56 px.
    Rank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Orbitron,
    ShareTechMono,
    ChakraPetch,
}

/// Face, weight, size, line height, tracking (em).
pub struct StyleSpec {
    pub face: Face,
    pub weight: u16,
    pub size: f32,
    pub line: f32,
    pub tracking: f32,
}

impl TextStyle {
    pub fn spec(self) -> StyleSpec {
        use Face::*;
        let s = |face, weight, size, line, tracking| StyleSpec {
            face,
            weight,
            size,
            line,
            tracking,
        };
        match self {
            Self::DisplayXl => s(Orbitron, 800, 44.0, 48.0, 0.22),
            Self::DisplayL => s(Orbitron, 700, 28.0, 34.0, 0.25),
            Self::DisplayM => s(Orbitron, 600, 16.0, 20.0, 0.30),
            Self::NumL => s(ShareTechMono, 400, 22.0, 24.0, 0.04),
            Self::NumM => s(ShareTechMono, 400, 16.0, 18.0, 0.04),
            Self::NumS => s(ShareTechMono, 400, 14.0, 16.0, 0.04),
            Self::Label => s(ChakraPetch, 600, 11.0, 14.0, 0.14),
            Self::Body => s(ChakraPetch, 600, 13.0, 18.0, 0.02),
            Self::Item => s(ChakraPetch, 600, 15.0, 18.0, 0.04),
            Self::Hint => s(ChakraPetch, 600, 12.0, 16.0, 0.08),
            Self::Rank => s(Orbitron, 800, 56.0, 60.0, 0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextItem {
    pub layer: TextLayer,
    pub text: String,
    pub style: TextStyle,
    /// Anchor in logical px: the top of the line box, and the left edge,
    /// centre or right edge per `align`.
    pub x: f32,
    pub y: f32,
    pub align: Align,
    pub color: Srgba,
    /// Scale factor on the style's size (score pops, GAME OVER ×1.3).
    pub scale: f32,
    /// Draw a (+1, +1) `VOID` α 0.85 shadow copy first (§6.2).
    pub shadow: bool,
}

impl TextItem {
    pub fn new(
        layer: TextLayer,
        text: impl Into<String>,
        style: TextStyle,
        x: f32,
        y: f32,
    ) -> Self {
        Self {
            layer,
            text: text.into(),
            style,
            x,
            y,
            align: Align::Left,
            color: super::palette::UI_TEXT,
            scale: 1.0,
            shadow: true,
        }
    }
    pub fn align(mut self, a: Align) -> Self {
        self.align = a;
        self
    }
    pub fn color(mut self, c: Srgba) -> Self {
        self.color = c;
        self
    }
    pub fn scale(mut self, s: f32) -> Self {
        self.scale = s;
        self
    }
}
