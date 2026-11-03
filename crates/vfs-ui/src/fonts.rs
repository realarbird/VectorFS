//! Vendored font collection (`Barlow`, `B612`, `B612 Mono`) and `parley` -> `vello` text shaping.

use std::borrow::Cow;
use std::sync::Arc;

use parley::fontique::{Blob, Collection, CollectionOptions, GenericFamily};
use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontFeatures, FontWeight, Layout, LayoutContext,
    LineHeight, PositionedLayoutItem, StyleProperty,
};
use vello::kurbo::Affine;
use vello::peniko::{Color, Fill};
use vello::{Glyph, Scene};

const BARLOW_REGULAR: &[u8] = include_bytes!("../fonts/Barlow-Regular.ttf");
const BARLOW_MEDIUM: &[u8] = include_bytes!("../fonts/Barlow-Medium.ttf");
const BARLOW_SEMIBOLD: &[u8] = include_bytes!("../fonts/Barlow-SemiBold.ttf");
const BARLOW_BOLD: &[u8] = include_bytes!("../fonts/Barlow-Bold.ttf");

const B612_REGULAR: &[u8] = include_bytes!("../fonts/B612-Regular.ttf");
const B612_BOLD: &[u8] = include_bytes!("../fonts/B612-Bold.ttf");
const B612_MONO_REGULAR: &[u8] = include_bytes!("../fonts/B612Mono-Regular.ttf");
const B612_MONO_BOLD: &[u8] = include_bytes!("../fonts/B612Mono-Bold.ttf");

/// Which of the three design-system font stacks a text span uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiFontFamily {
    /// Humanist industrial grotesk (`Barlow`, fallback `B612`) for headers, labels, and body copy.
    UiSans,
    /// Airbus-commissioned cockpit numeric face (`B612`, fallback `Barlow`) with proportional `:`, `.`, and `/`.
    DataTabular,
    /// True monospace (`B612 Mono`, fallback `B612`) for keyboard keycaps and fixed-width codes.
    MonoKeycap,
}

impl UiFontFamily {
    pub const fn stack_source(self) -> &'static str {
        match self {
            Self::UiSans => "Barlow, B612",
            Self::DataTabular => "B612, Barlow",
            Self::MonoKeycap => "'B612 Mono', B612, Barlow",
        }
    }
}

/// Parameters for shaping a single-style text block or span.
#[derive(Clone, Copy, Debug)]
pub struct TextSpec {
    pub family: UiFontFamily,
    pub size: f32,
    pub weight: u16,
    pub color: Color,
    pub line_height: LineHeight,
    pub letter_spacing: f32,
    pub tabular_nums: bool,
}

impl TextSpec {
    pub const fn ui(size: f32, weight: u16, color: Color) -> Self {
        Self {
            family: UiFontFamily::UiSans,
            size,
            weight,
            color,
            line_height: LineHeight::FontSizeRelative(1.25),
            letter_spacing: 0.0,
            tabular_nums: false,
        }
    }

    pub const fn data(size: f32, weight: u16, color: Color) -> Self {
        Self {
            family: UiFontFamily::DataTabular,
            size,
            weight,
            color,
            line_height: LineHeight::FontSizeRelative(1.15),
            letter_spacing: 0.0,
            tabular_nums: true,
        }
    }

    pub const fn mono(size: f32, weight: u16, color: Color) -> Self {
        Self {
            family: UiFontFamily::MonoKeycap,
            size,
            weight,
            color,
            line_height: LineHeight::FontSizeRelative(1.0),
            letter_spacing: 0.0,
            tabular_nums: true,
        }
    }

    #[must_use]
    pub const fn with_line_height(mut self, mult: f32) -> Self {
        self.line_height = LineHeight::FontSizeRelative(mult);
        self
    }

    #[must_use]
    pub const fn with_letter_spacing(mut self, px: f32) -> Self {
        self.letter_spacing = px;
        self
    }
}

/// Wrapper around [`vello::peniko::Color`] implementing `Default` so it satisfies `parley::Brush`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextBrush(pub Color);

impl Default for TextBrush {
    fn default() -> Self {
        Self(crate::tokens::INK_0)
    }
}

/// Shared `parley` font & layout context initialized strictly with vendored fonts.
pub struct UiFonts {
    pub font_cx: FontContext,
    pub layout_cx: LayoutContext<TextBrush>,
}

impl Default for UiFonts {
    fn default() -> Self {
        Self::new()
    }
}

impl UiFonts {
    pub fn new() -> Self {
        let mut collection = Collection::new(CollectionOptions { shared: false, system_fonts: false });

        for bytes in [
            BARLOW_REGULAR,
            BARLOW_MEDIUM,
            BARLOW_SEMIBOLD,
            BARLOW_BOLD,
            B612_REGULAR,
            B612_BOLD,
            B612_MONO_REGULAR,
            B612_MONO_BOLD,
        ] {
            let blob = Blob::new(Arc::new(bytes));
            collection.register_fonts(blob, None);
        }

        let barlow_id = collection.family_id("Barlow");
        let b612_id = collection.family_id("B612");
        let b612_mono_id = collection.family_id("B612 Mono");

        let sans_ids: Vec<_> = [barlow_id, b612_id].into_iter().flatten().collect();
        collection.set_generic_families(GenericFamily::SansSerif, sans_ids.into_iter());

        let mono_ids: Vec<_> = [b612_mono_id, b612_id, barlow_id].into_iter().flatten().collect();
        collection.set_generic_families(GenericFamily::Monospace, mono_ids.into_iter());

        let font_cx = FontContext { collection, source_cache: Default::default() };

        Self { font_cx, layout_cx: LayoutContext::new() }
    }

    /// Shapes a single-style text string with an optional max line width.
    pub fn shape(&mut self, text: &str, spec: TextSpec, max_width: Option<f32>) -> Layout<TextBrush> {
        let mut builder = self.layout_cx.ranged_builder(&mut self.font_cx, text, 1.0, false);
        builder.push_default(StyleProperty::FontFamily(FontFamily::Source(Cow::Borrowed(
            spec.family.stack_source(),
        ))));
        builder.push_default(StyleProperty::FontSize(spec.size));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(f32::from(spec.weight))));
        builder.push_default(StyleProperty::Brush(TextBrush(spec.color)));
        builder.push_default(StyleProperty::LineHeight(spec.line_height));
        if spec.letter_spacing != 0.0 {
            builder.push_default(StyleProperty::LetterSpacing(spec.letter_spacing));
        }
        if spec.tabular_nums {
            builder.push_default(StyleProperty::FontFeatures(FontFeatures::Source(Cow::Borrowed(
                "\"tnum\" 1, \"zero\" 1",
            ))));
        }
        let mut layout = builder.build(text);
        layout.break_all_lines(max_width);
        layout.align(Alignment::Start, AlignmentOptions::default());
        layout
    }

    /// Shapes and draws `text` with top-left origin `(x, y)` into `scene`. Returns `(width, height)`.
    pub fn draw_text(
        &mut self,
        scene: &mut Scene,
        text: &str,
        x: f64,
        y: f64,
        spec: TextSpec,
        max_width: Option<f32>,
    ) -> (f32, f32) {
        let layout = self.shape(text, spec, max_width);
        draw_layout(scene, &layout, x, y);
        (layout.width(), layout.height())
    }

    /// Shapes and draws `text` right-aligned so its right edge is at `right_x` and top at `y`.
    pub fn draw_text_right(
        &mut self,
        scene: &mut Scene,
        text: &str,
        right_x: f64,
        y: f64,
        spec: TextSpec,
    ) -> (f32, f32) {
        let layout = self.shape(text, spec, None);
        let w = layout.width();
        draw_layout(scene, &layout, right_x - f64::from(w), y);
        (w, layout.height())
    }

    /// Shapes a primary value (`val_spec`) and a trailing unit (`unit_spec`, separated by `gap_px`)
    /// aligned on their typographic baseline, with the top of the value box at `pos`.
    pub fn draw_value_with_unit(
        &mut self,
        scene: &mut Scene,
        value: (&str, TextSpec),
        unit: (&str, TextSpec),
        pos: (f64, f64),
        gap_px: f64,
    ) -> (f32, f32) {
        let (value_text, val_spec) = value;
        let (unit_text, unit_spec) = unit;
        let (x, y) = pos;
        let val_layout = self.shape(value_text, val_spec, None);
        let unit_layout = self.shape(unit_text, unit_spec, None);

        let val_baseline =
            val_layout.lines().next().map_or(val_spec.size * 0.8, |line| line.metrics().baseline);
        let unit_baseline =
            unit_layout.lines().next().map_or(unit_spec.size * 0.8, |line| line.metrics().baseline);

        draw_layout(scene, &val_layout, x, y);
        let unit_x = x + f64::from(val_layout.width()) + gap_px;
        let unit_y = y + f64::from(val_baseline - unit_baseline);
        draw_layout(scene, &unit_layout, unit_x, unit_y);

        let total_w = val_layout.width() + gap_px as f32 + unit_layout.width();
        (total_w, val_layout.height())
    }
}

/// Renders a positioned `parley::Layout<TextBrush>` into a `vello::Scene` at `(x, y)`.
pub fn draw_layout(scene: &mut Scene, layout: &Layout<TextBrush>, x: f64, y: f64) {
    let transform = Affine::translate((x, y));
    for line in layout.lines() {
        for item in line.items() {
            if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                let style = glyph_run.style();
                let run = glyph_run.run();
                scene
                    .draw_glyphs(run.font())
                    .font_size(run.font_size())
                    .transform(transform)
                    .brush(style.brush.0)
                    .hint(true)
                    .draw(
                        Fill::NonZero,
                        glyph_run.positioned_glyphs().map(|g| Glyph { id: g.id, x: g.x, y: g.y }),
                    );
            }
        }
    }
}

/// Formats an integer using a narrow no-break space (`\u{202F}`) thousands separator for 4+ digits,
/// matching `docs/design/ui.md` (e.g. `7340` -> `"7\u{202F}340"`, `6451` -> `"6\u{202F}451"`).
pub fn format_thin_grouped_int(value: i64) -> String {
    let negative = value < 0;
    let digits = value.unsigned_abs().to_string();
    if digits.len() < 4 {
        return value.to_string();
    }
    let mut out = String::with_capacity(digits.len() + 4);
    if negative {
        out.push('-');
    }
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (digits.len() - idx).is_multiple_of(3) {
            out.push('\u{202F}');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens;

    #[test]
    fn thin_space_grouping_matches_ui_spec() {
        assert_eq!(format_thin_grouped_int(889), "889");
        assert_eq!(format_thin_grouped_int(1020), "1\u{202F}020");
        assert_eq!(format_thin_grouped_int(6300), "6\u{202F}300");
        assert_eq!(format_thin_grouped_int(6451), "6\u{202F}451");
        assert_eq!(format_thin_grouped_int(7340), "7\u{202F}340");
        assert_eq!(format_thin_grouped_int(10500), "10\u{202F}500");
    }

    #[test]
    fn vendored_fonts_register_and_shape_nonempty_glyphs() {
        let mut fonts = UiFonts::new();
        for family in [UiFontFamily::UiSans, UiFontFamily::DataTabular, UiFontFamily::MonoKeycap] {
            let spec = TextSpec {
                family,
                size: tokens::TYPE_15,
                weight: 600,
                color: tokens::INK_0,
                line_height: LineHeight::FontSizeRelative(1.2),
                letter_spacing: 0.0,
                tabular_nums: true,
            };
            let layout = fonts.shape("Jackson Hole — 7\u{202F}340 ft · 118.075", spec, None);
            assert!(layout.width() > 50.0, "expected shaped width > 50px for {family:?}");
            let glyph_count: usize = layout
                .lines()
                .flat_map(|l| l.items())
                .filter_map(|item| match item {
                    PositionedLayoutItem::GlyphRun(run) => Some(run.positioned_glyphs().count()),
                    _ => None,
                })
                .sum();
            assert!(glyph_count >= 20, "expected >= 20 shaped glyphs for {family:?}, got {glyph_count}");
        }
    }
}
