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

/// The three bundled OFL faces (§6.1, §7.11; licences beside them).
const FONTS: [&[u8]; 3] = [
    include_bytes!("../../assets/fonts/Orbitron-Variable.ttf"),
    include_bytes!("../../assets/fonts/ShareTechMono-Regular.ttf"),
    include_bytes!("../../assets/fonts/ChakraPetch-SemiBold.ttf"),
];

/// Font database for the text layers: only the bundled faces, no system
/// scan, so text renders identically everywhere (§7.11).
pub fn font_system() -> glyphon::FontSystem {
    let mut db = glyphon::fontdb::Database::new();
    for bytes in FONTS {
        db.load_font_source(glyphon::fontdb::Source::Binary(std::sync::Arc::new(bytes)));
    }
    glyphon::FontSystem::new_with_locale_and_db("en-US".into(), db)
}

impl Face {
    pub fn family_name(self) -> &'static str {
        match self {
            Face::Orbitron => "Orbitron",
            Face::ShareTechMono => "Share Tech Mono",
            Face::ChakraPetch => "Chakra Petch",
        }
    }

    /// Average advance per char in em, measured from the bundled faces at
    /// their style weights (tracking excluded). Used to place quads next
    /// to text in the pure builder, which never shapes.
    fn advance_em(self) -> f32 {
        match self {
            Face::Orbitron => ADV_ORBITRON,
            Face::ShareTechMono => ADV_MONO,
            Face::ChakraPetch => ADV_CHAKRA,
        }
    }
}

const ADV_ORBITRON: f32 = 0.75;
const ADV_MONO: f32 = 0.54;
const ADV_CHAKRA: f32 = 0.58;

/// Approximate laid-out width of `text` in `style`, logical px.
/// shortcut: average advance, not shaping; good to a few px for caps and
/// digits, which is all the HUD places quads against.
pub fn approx_width(text: &str, style: TextStyle) -> f32 {
    let spec = style.spec();
    let n = text.chars().count() as f32;
    n * spec.size * (spec.face.advance_em() + spec.tracking)
}

fn family(face: Face) -> glyphon::Family<'static> {
    glyphon::Family::Name(face.family_name())
}

/// Shapes `text` in `style` at logical size (glyphon scales it).
pub fn shape(fs: &mut glyphon::FontSystem, text: &str, style: TextStyle) -> glyphon::Buffer {
    let spec = style.spec();
    let mut buffer = glyphon::Buffer::new(fs, glyphon::Metrics::new(spec.size, spec.line));
    buffer.set_size(None, None);
    let attrs = glyphon::Attrs::new()
        .family(family(spec.face))
        .weight(glyphon::Weight(spec.weight))
        .letter_spacing(spec.tracking);
    buffer.set_text(text, &attrs, glyphon::Shaping::Advanced, None);
    buffer.shape_until_scroll(fs, false);
    buffer
}

/// Width of the widest line of a shaped buffer, logical px.
pub fn width(buffer: &glyphon::Buffer) -> f32 {
    buffer.layout_runs().map(|r| r.line_w).fold(0.0, f32::max)
}

/// Shaped buffers keyed by (text, style), reshaped only on change (§7.11).
/// Entries not used for a while are evicted.
#[derive(Default)]
pub struct ShapeCache {
    entries: std::collections::HashMap<(String, TextStyle), (glyphon::Buffer, f32, u64)>,
    frame: u64,
}

impl ShapeCache {
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        let frame = self.frame;
        if frame.is_multiple_of(120) {
            self.entries.retain(|_, e| frame - e.2 < 240);
        }
    }

    pub fn ensure(&mut self, fs: &mut glyphon::FontSystem, text: &str, style: TextStyle) {
        let frame = self.frame;
        let key = (text.to_string(), style);
        if let Some(e) = self.entries.get_mut(&key) {
            e.2 = frame;
            return;
        }
        let buf = shape(fs, text, style);
        let w = width(&buf);
        self.entries.insert(key, (buf, w, frame));
    }

    pub fn get(&self, text: &str, style: TextStyle) -> Option<(&glyphon::Buffer, f32)> {
        self.entries
            .get(&(text.to_string(), style))
            .map(|(b, w, _)| (b, *w))
    }
}

/// The font id `face` resolves to in `fs`.
pub fn face_id(fs: &glyphon::FontSystem, face: Face) -> Option<glyphon::fontdb::ID> {
    fs.db()
        .faces()
        .find(|f| f.families.iter().any(|(n, _)| n == face.family_name()))
        .map(|f| f.id)
}

/// Chars of `text` that shape to another face or to `.notdef` in `style`
/// (the §6.1 glyph-coverage rule).
pub fn fallback_chars(fs: &mut glyphon::FontSystem, text: &str, style: TextStyle) -> Vec<char> {
    let want = face_id(fs, style.spec().face);
    let buffer = shape(fs, text, style);
    let mut bad = Vec::new();
    for run in buffer.layout_runs() {
        for g in run.glyphs {
            if Some(g.font_id) != want || g.glyph_id == 0 {
                bad.extend(run.text[g.start..g.end].chars());
            }
        }
    }
    bad
}

/// Summed glyph alpha of `text` rasterised at `weight` in `face` (the §8
/// step-4 ink-coverage check).
pub fn ink(fs: &mut glyphon::FontSystem, text: &str, face: Face, weight: u16, size: f32) -> f64 {
    let mut buffer = glyphon::Buffer::new(fs, glyphon::Metrics::new(size, size * 1.2));
    buffer.set_size(None, None);
    let attrs = glyphon::Attrs::new()
        .family(family(face))
        .weight(glyphon::Weight(weight));
    buffer.set_text(text, &attrs, glyphon::Shaping::Advanced, None);
    buffer.shape_until_scroll(fs, false);
    let mut swash = glyphon::SwashCache::new();
    let mut sum = 0.0;
    for run in buffer.layout_runs() {
        for g in run.glyphs {
            let key = g.physical((0.0, 0.0), 1.0).cache_key;
            if let Some(img) = swash.get_image_uncached(fs, key) {
                sum += img.data.iter().map(|&a| a as f64 / 255.0).sum::<f64>();
            }
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_faces_load_without_a_system_scan() {
        let fs = font_system();
        assert_eq!(fs.db().faces().count(), 3);
        for face in [Face::Orbitron, Face::ShareTechMono, Face::ChakraPetch] {
            assert!(face_id(&fs, face).is_some(), "{face:?}");
        }
    }

    #[test]
    fn orbitron_800_inks_at_least_a_quarter_more_than_400() {
        let mut fs = font_system();
        let heavy = ink(&mut fs, "MEGABLAST SECTOR", Face::Orbitron, 800, 44.0);
        let light = ink(&mut fs, "MEGABLAST SECTOR", Face::Orbitron, 400, 44.0);
        assert!(heavy >= 1.25 * light, "800 {heavy} vs 400 {light}");
    }

    #[test]
    fn approx_width_is_within_a_tenth_of_shaped_width() {
        let mut fs = font_system();
        for (style, t) in [
            (TextStyle::NumM, "1,250"),
            (TextStyle::Label, "SECTOR 2 · FOUNDRY WARD"),
            (TextStyle::DisplayM, "OVERLOAD"),
        ] {
            let real = width(&shape(&mut fs, t, style));
            let est = approx_width(t, style);
            assert!(
                (est - real).abs() <= 0.1 * real + 2.0,
                "{t}: {est} vs {real}"
            );
        }
    }
}
