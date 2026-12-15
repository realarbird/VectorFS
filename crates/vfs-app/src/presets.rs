//! Graphics presets (`docs/design/m8-presets.md`): the one table of what each named preset sets,
//! and which values a window starts with. The M4 bench's values go in [`values`] and nowhere
//! else.

/// A named preset. Custom isn't one: it's values set by hand. Until UI step 2's Graphics sheet
/// and part 3's settings pick one, only the tests name Performance and Quality.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Performance,
    Balanced,
    Quality,
}

impl Preset {
    #[cfg_attr(not(test), allow(dead_code))]
    pub const ALL: [Self; 3] = [Self::Performance, Self::Balanced, Self::Quality];
}

/// How big the scene is drawn before it's upscaled to the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RenderSize {
    /// This fraction of the window's size. The renderer clamps it to 0.5 to 1.
    Scale(f32),
    /// This many pixels high: a fraction of the window's height, worked out again on every
    /// resize, as `--render-height` is.
    Height(f32),
}

/// What a preset sets: the renderer's switches the bench can measure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Graphics {
    pub render: RenderSize,
    pub sharpen: bool,
    pub reflections: bool,
}

/// The table. Balanced is today's window, so a window nobody configures draws as it did before
/// presets. Performance is provisional until the M4 bench: two-thirds is the scale `--bench`
/// already times, and reflections are the one pass the Graphics sheet can turn off. Quality is
/// Balanced until something exists above today's defaults.
pub const fn values(preset: Preset) -> Graphics {
    match preset {
        Preset::Performance => {
            Graphics { render: RenderSize::Scale(2.0 / 3.0), sharpen: true, reflections: false }
        }
        Preset::Balanced | Preset::Quality => {
            Graphics { render: RenderSize::Scale(1.0), sharpen: true, reflections: true }
        }
    }
}

/// What the settings hold, as `UiSettings` keeps it: the preset, `None` for Custom, and the
/// values last set by hand, which only Custom uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Saved {
    pub preset: Option<Preset>,
    pub values: Graphics,
}

/// `--render-scale` and `--render-height`. The command line refuses both at once.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flags {
    pub render_scale: Option<f32>,
    pub render_height: Option<f32>,
}

/// The values a window starts with: Balanced without saved settings, a saved named preset's
/// values from the table whatever overrides the file holds, or a saved Custom's own. A render
/// flag then replaces the render size, for this run only, and leaves the rest.
pub fn startup(saved: Option<Saved>, flags: Flags) -> Graphics {
    let mut graphics = match saved {
        None => values(Preset::Balanced),
        Some(Saved { preset: Some(preset), .. }) => values(preset),
        Some(Saved { preset: None, values }) => values,
    };
    if let Some(scale) = flags.render_scale {
        graphics.render = RenderSize::Scale(scale);
    } else if let Some(height) = flags.render_height {
        graphics.render = RenderSize::Height(height);
    }
    graphics
}

#[cfg(test)]
mod tests {
    use super::*;

    /// m8-presets.md, gate 1: Balanced is a fresh renderer's defaults, read from the renderer.
    #[test]
    fn balanced_is_a_fresh_renderers_defaults() {
        let Some(mut capture) = vfs_render::Capture::for_test(64, 64) else { return };
        let renderer = capture.renderer_mut();
        let balanced = values(Preset::Balanced);
        assert_eq!(balanced.render, RenderSize::Scale(renderer.render_scale()));
        assert_eq!(balanced.sharpen, renderer.upscale_sharpening());
        assert_eq!(balanced.reflections, renderer.reflections());
    }

    /// m8-presets.md, gates 2 and 3: which values a window starts with.
    #[test]
    fn a_window_starts_from_the_settings_then_the_flags() {
        let none = Flags::default();
        assert_eq!(startup(None, none), values(Preset::Balanced), "nothing saved: Balanced");

        // The file's own values differ from the preset's in every field, and a named preset
        // ignores them.
        for preset in Preset::ALL {
            let table = values(preset);
            let differs = Graphics {
                render: RenderSize::Height(777.0),
                sharpen: !table.sharpen,
                reflections: !table.reflections,
            };
            let saved = Saved { preset: Some(preset), values: differs };
            assert_eq!(startup(Some(saved), none), table, "{preset:?}");
        }
        let own = Graphics { render: RenderSize::Scale(0.5), sharpen: false, reflections: false };
        let custom = Saved { preset: None, values: own };
        assert_eq!(startup(Some(custom), none), own, "Custom keeps its own");

        let scale = Flags { render_scale: Some(0.75), render_height: None };
        let height = Flags { render_scale: None, render_height: Some(1080.0) };
        let named = Saved { preset: Some(Preset::Performance), values: own };
        let saved = [None, Some(named), Some(custom)];
        for saved in saved {
            let base = startup(saved, none);
            for (flags, render) in [(scale, RenderSize::Scale(0.75)), (height, RenderSize::Height(1080.0))] {
                let started = startup(saved, flags);
                assert_eq!(started, Graphics { render, ..base }, "{saved:?} with {flags:?}");
            }
        }
    }

    /// The table's step 1 values, as the note gives them.
    #[test]
    fn step_1s_table() {
        let performance = values(Preset::Performance);
        assert_eq!(
            performance,
            Graphics { render: RenderSize::Scale(2.0 / 3.0), sharpen: true, reflections: false }
        );
        assert_eq!(values(Preset::Quality), values(Preset::Balanced));
        assert_eq!(values(Preset::Balanced).render, RenderSize::Scale(1.0));
    }
}
