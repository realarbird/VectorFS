//! Vendored cockpit typography (`B612`, `B612 Mono`, `Barlow`) for steam gauges and avionics displays.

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

use crate::palette;

const B612_REGULAR: &[u8] = include_bytes!("../../vfs-ui/fonts/B612-Regular.ttf");
const B612_BOLD: &[u8] = include_bytes!("../../vfs-ui/fonts/B612-Bold.ttf");
const B612_MONO_REGULAR: &[u8] = include_bytes!("../../vfs-ui/fonts/B612Mono-Regular.ttf");
const B612_MONO_BOLD: &[u8] = include_bytes!("../../vfs-ui/fonts/B612Mono-Bold.ttf");
const BARLOW_REGULAR: &[u8] = include_bytes!("../../vfs-ui/fonts/Barlow-Regular.ttf");
const BARLOW_SEMIBOLD: &[u8] = include_bytes!("../../vfs-ui/fonts/Barlow-SemiBold.ttf");
const BARLOW_BOLD: &[u8] = include_bytes!("../../vfs-ui/fonts/Barlow-Bold.ttf");

/// Horizontal text alignment relative to the anchor point `(x, y)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

/// Brush wrapper implementing `Default` for `parley`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AvionicsBrush(pub Color);

impl Default for AvionicsBrush {
    fn default() -> Self {
        Self(palette::DIAL_WHITE)
    }
}

/// Shared `parley` font & layout context initialized strictly with vendored `B612` and `Barlow` fonts.
pub struct AvionicsFonts {
    pub font_cx: FontContext,
    pub layout_cx: LayoutContext<AvionicsBrush>,
}

impl Default for AvionicsFonts {
    fn default() -> Self {
        Self::new()
    }
}

impl AvionicsFonts {
    pub fn new() -> Self {
        let mut collection = Collection::new(CollectionOptions { shared: false, system_fonts: false });

        for bytes in [
            B612_REGULAR,
            B612_BOLD,
            B612_MONO_REGULAR,
            B612_MONO_BOLD,
            BARLOW_REGULAR,
            BARLOW_SEMIBOLD,
            BARLOW_BOLD,
        ] {
            let blob = Blob::new(Arc::new(bytes));
            collection.register_fonts(blob, None);
        }

        let b612_id = collection.family_id("B612");
        let b612_mono_id = collection.family_id("B612 Mono");
        let barlow_id = collection.family_id("Barlow");

        let sans_ids: Vec<_> = [b612_id, barlow_id].into_iter().flatten().collect();
        collection.set_generic_families(GenericFamily::SansSerif, sans_ids.into_iter());

        let mono_ids: Vec<_> = [b612_mono_id, b612_id, barlow_id].into_iter().flatten().collect();
        collection.set_generic_families(GenericFamily::Monospace, mono_ids.into_iter());

        let font_cx = FontContext { collection, source_cache: Default::default() };
        Self { font_cx, layout_cx: LayoutContext::new() }
    }

    /// Shapes `text` using the cockpit `B612` tabular face (`weight` `400` or `700`).
    pub fn shape(&mut self, text: &str, size: f32, weight: u16, color: Color) -> Layout<AvionicsBrush> {
        let mut builder = self.layout_cx.ranged_builder(&mut self.font_cx, text, 1.0, false);
        builder.push_default(StyleProperty::FontFamily(FontFamily::Source(Cow::Borrowed("B612, Barlow"))));
        builder.push_default(StyleProperty::FontSize(size));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(f32::from(weight))));
        builder.push_default(StyleProperty::Brush(AvionicsBrush(color)));
        builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(1.0)));
        builder.push_default(StyleProperty::FontFeatures(FontFeatures::Source(Cow::Borrowed(
            "\"tnum\" 1, \"zero\" 1",
        ))));
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        layout.align(Alignment::Start, AlignmentOptions::default());
        layout
    }

    /// Shapes and draws `text` vertically centered on `y` (`textBaseline = 'middle'`) with horizontal
    /// `align` at `(x, y)`, transformed by `base_transform`.
    pub fn draw_aligned_transformed(
        &mut self,
        scene: &mut Scene,
        base_transform: Affine,
        text: &str,
        pos: (f64, f64),
        style: (f32, u16, Color, TextAlign),
    ) -> (f32, f32) {
        let (x, y) = pos;
        let (size, weight, color, align) = style;
        let layout = self.shape(text, size, weight, color);
        let w = f64::from(layout.width());
        let h = f64::from(layout.height());
        let dx = match align {
            TextAlign::Left => x,
            TextAlign::Center => x - w * 0.5,
            TextAlign::Right => x - w,
        };
        let dy = y - h * 0.5;
        draw_layout_with_transform(scene, &layout, base_transform * Affine::translate((dx, dy)));
        (layout.width(), layout.height())
    }

    /// Shapes and draws `text` vertically centered on `y` with horizontal `align` at `(x, y)`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_mid(
        &mut self,
        scene: &mut Scene,
        text: &str,
        x: f64,
        y: f64,
        size: f32,
        color: Color,
        align: TextAlign,
    ) -> (f32, f32) {
        self.draw_aligned_transformed(scene, Affine::IDENTITY, text, (x, y), (size, 600, color, align))
    }

    /// Shapes and draws bold (`700`) `text` vertically centered on `y` with horizontal `align` at `(x, y)`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_mid_bold(
        &mut self,
        scene: &mut Scene,
        text: &str,
        x: f64,
        y: f64,
        size: f32,
        color: Color,
        align: TextAlign,
    ) -> (f32, f32) {
        self.draw_aligned_transformed(scene, Affine::IDENTITY, text, (x, y), (size, 700, color, align))
    }
}

/// Renders a positioned `parley::Layout<AvionicsBrush>` into `scene` under `transform`.
pub fn draw_layout_with_transform(scene: &mut Scene, layout: &Layout<AvionicsBrush>, transform: Affine) {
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
                    .hint(false)
                    .draw(
                        Fill::NonZero,
                        glyph_run.positioned_glyphs().map(|g| Glyph { id: g.id, x: g.x, y: g.y }),
                    );
            }
        }
    }
}
