//! A short label beside the pointer, such as the name of the cockpit control under it.

use std::sync::{Arc, Mutex};

use anyhow::Result;
use vello::Scene;
use vello::kurbo::{Affine, Rect, RoundedRect};
use vello::peniko::Fill;
use vfs_render::{Gpu, OverlayPass};

use crate::fonts::{TextSpec, UiFonts, draw_layout};
use crate::layer::Layer;
use crate::tokens;

#[derive(Clone, Debug, PartialEq)]
struct Shown {
    text: Option<String>,
    /// The pointer, physical pixels.
    at: (f64, f64),
    /// Display points to physical pixels.
    scale: f64,
}

impl Default for Shown {
    fn default() -> Self {
        Self { text: None, at: (0.0, 0.0), scale: 1.0 }
    }
}

/// Sets what the tooltip shows, from outside the renderer that owns it.
#[derive(Clone, Default)]
pub struct TooltipHandle(Arc<Mutex<Shown>>);

impl TooltipHandle {
    /// Shows `text` beside the pointer at `at`, in physical pixels, or nothing when `None`.
    pub fn show(&self, text: Option<&str>, at: (f64, f64)) {
        let mut shown = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        shown.text = text.map(str::to_owned);
        shown.at = at;
    }

    /// Display points to physical pixels, from the window.
    pub fn set_scale_factor(&self, scale: f64) {
        if scale.is_finite() && scale > 0.0 {
            self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).scale = scale;
        }
    }

    fn get(&self) -> Shown {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }
}

/// Draws what its [`TooltipHandle`] says, redrawing only when that or the window changes.
pub struct Tooltip {
    handle: TooltipHandle,
    drawn: Option<Shown>,
    fonts: UiFonts,
    scene: Scene,
    layer: Layer,
}

impl Tooltip {
    pub fn new(gpu: &Gpu, output_format: wgpu::TextureFormat) -> Result<(Self, TooltipHandle)> {
        let handle = TooltipHandle::default();
        let tooltip = Self {
            handle: handle.clone(),
            drawn: None,
            fonts: UiFonts::new(),
            scene: Scene::new(),
            layer: Layer::new(gpu, output_format, "tooltip")?,
        };
        Ok((tooltip, handle))
    }

    /// Encodes `text` below and right of the pointer at `at` for a `width` × `height` pixel target,
    /// kept inside it. Returns the label's rectangle.
    pub fn build_scene(
        scene: &mut Scene,
        fonts: &mut UiFonts,
        text: &str,
        (x, y): (f64, f64),
        scale: f64,
        (width, height): (u32, u32),
    ) -> Option<Rect> {
        scene.reset();
        if text.is_empty() {
            return None;
        }
        let layout =
            fonts.shape(text, TextSpec::ui(tokens::TYPE_13 * scale as f32, 500, tokens::CHALK_0), None);
        let (pad_x, pad_y) = (f64::from(tokens::SP_2) * scale, f64::from(tokens::SP_1) * scale);
        let (box_width, box_height) =
            (f64::from(layout.width()) + 2.0 * pad_x, f64::from(layout.height()) + 2.0 * pad_y);
        let (offset, margin) = (f64::from(tokens::SP_4) * scale, f64::from(tokens::SP_2) * scale);
        let (width, height) = (f64::from(width), f64::from(height));
        let left = (x + offset).min(width - margin - box_width).max(margin);
        // Below the pointer, or above it when there is no room below.
        let top =
            if y + offset + box_height <= height - margin { y + offset } else { y - offset - box_height };
        let block = Rect::new(left, top.max(margin), left + box_width, top.max(margin) + box_height);
        let backing = RoundedRect::from_rect(block, tokens::RADIUS_SM * scale);
        scene.fill(Fill::NonZero, Affine::IDENTITY, tokens::SCRIM, None, &backing);
        draw_layout(scene, &layout, block.x0 + pad_x, block.y0 + pad_y);
        Some(block)
    }
}

impl OverlayPass for Tooltip {
    fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
    ) {
        let shown = self.handle.get();
        let Some(text) = shown.text.as_deref() else {
            self.drawn = None;
            return;
        };
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        if self.layer.resize(gpu, size) || self.drawn.as_ref() != Some(&shown) {
            Self::build_scene(&mut self.scene, &mut self.fonts, text, shown.at, shown.scale, size);
            if let Err(error) = self.layer.render(gpu, &self.scene) {
                log::error!("{error:#}");
                return;
            }
            self.drawn = Some(shown);
        }
        self.layer.composite(encoder, target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_label_sits_beside_the_pointer_inside_the_window_and_scales() {
        let (mut scene, mut fonts) = (Scene::new(), UiFonts::new());
        let size = (1600, 900);
        assert_eq!(Tooltip::build_scene(&mut scene, &mut fonts, "", (10.0, 10.0), 1.0, size), None);
        let text = "Throttle";
        let label = Tooltip::build_scene(&mut scene, &mut fonts, text, (400.0, 300.0), 1.0, size).unwrap();
        assert!(!scene.encoding().resources.glyph_runs.is_empty(), "label text missing");
        assert!(label.x0 > 400.0 && label.y0 > 300.0 && label.x0 < 440.0 && label.y0 < 340.0, "{label:?}");

        // In the bottom-right corner it moves left of the window edge and above the pointer.
        let corner = Tooltip::build_scene(&mut scene, &mut fonts, text, (1595.0, 895.0), 1.0, size).unwrap();
        assert!(corner.x1 <= 1600.0 - 8.0 + 1e-9 && corner.y1 < 895.0 && corner.y0 > 0.0, "{corner:?}");

        let retina =
            Tooltip::build_scene(&mut scene, &mut fonts, text, (800.0, 600.0), 2.0, (3200, 1800)).unwrap();
        assert!((retina.height() / label.height() - 2.0).abs() < 0.1, "{retina:?} vs {label:?}");
    }

    #[test]
    fn the_handle_sets_what_is_shown() {
        let handle = TooltipHandle::default();
        assert_eq!(handle.get(), Shown::default());
        handle.set_scale_factor(2.0);
        handle.show(Some("Fuel selector"), (12.0, 34.0));
        assert_eq!(handle.get(), Shown { text: Some("Fuel selector".into()), at: (12.0, 34.0), scale: 2.0 });
        handle.set_scale_factor(f64::NAN);
        handle.show(None, (0.0, 0.0));
        assert_eq!(handle.get(), Shown { scale: 2.0, ..Shown::default() });
    }
}
