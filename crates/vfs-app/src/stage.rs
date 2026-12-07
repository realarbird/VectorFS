//! What the offscreen captures draw an airport with: the renderer and every pass the window has,
//! for `--capture-flight` and `--bench-suite`.

use std::sync::Arc;

use anyhow::{Context, Result};
use vfs_airport::AirportController;
use vfs_model::ModelController;
use vfs_render::{CAPTURE_FORMAT, Capture};
use vfs_scenery::Buildings;
use vfs_terrain::Terrain;

use crate::{cockpit, credits, kit, model, scenery, world};

/// The captures' output, width by height in pixels; the bench suite's unless `--size` says otherwise.
pub const SIZE: (u32, u32) = (1600, 900);

/// An offscreen renderer over `world`'s airport, with its passes in the window's order.
pub struct Stage {
    pub capture: Capture,
    pub runways: AirportController,
    pub aircraft: ModelController,
    /// Why the exterior model is a stand-in, if it is.
    pub model_missing: Option<String>,
    pub scenery: Option<scenery::Scenery>,
    /// KJAC's building kit, at KJAC alone.
    pub kit: Option<kit::AirportKit>,
    pub cockpit: Option<cockpit::Cockpit>,
}

impl Stage {
    /// The terrain, `runway` and the rest of `world.airport`'s runways, the aircraft, the
    /// buildings, KJAC's kit and the cockpit, drawn temporally with occlusion as the window draws
    /// them, `size` pixels wide and high, at `render_scale` (the full size without one) with
    /// `stand_in` milliseconds of stand-in load, with `snow_map`'s snow on the ground, under the
    /// imagery and data credits.
    pub fn new(
        world: &world::World,
        runway: &str,
        (width, height): (u32, u32),
        render_scale: Option<f32>,
        stand_in: Option<f32>,
        snow_map: Option<vfs_render::SnowGrid>,
    ) -> Result<Self> {
        let mut capture = Capture::new(width, height)?;
        let snow = snow_map.is_some();
        capture.renderer_mut().set_snow_map(snow_map);
        // The captures run frame after frame like the window, so they are shown the same way.
        capture.renderer_mut().set_temporal(true);
        capture.renderer_mut().set_occlusion(true);
        if let Some(scale) = render_scale {
            capture.set_render_scale(scale);
            let (inner_width, inner_height) = capture.renderer_mut().render_size();
            println!("rendering at {inner_width} by {inner_height}, upscaled to {width} by {height}");
        }
        capture.renderer_mut().set_stand_in_load(stand_in);
        let link = world.link.clone();
        capture.add_pass_with(|gpu, layout| Box::new(Terrain::new(gpu, layout, link)));
        let mut runways = None;
        capture.add_pass_with(|gpu, layout| {
            let pass = vfs_airport::AirportPass::new(gpu, layout);
            runways = Some(pass.controller());
            Box::new(pass)
        });
        let runways = runways.context("the runway pass was not built")?;
        runways.set_airport(Some(world.airport.clone()), Some(runway.to_owned()));
        let mut built = None;
        capture.add_pass_with(|gpu, layout| {
            let (pass, missing) = model::pass(gpu, layout, model::exterior());
            built = Some((pass.controller(), missing));
            Box::new(pass)
        });
        let (aircraft, model_missing) = built.context("the aircraft model pass was not built")?;
        let scenery = scenery::Scenery::new(world.terrain(), world.link.floors(), &world.airport)?;
        if let Some(scenery) = &scenery {
            let link = Arc::clone(&scenery.link);
            capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, link)));
        }
        let layout = capture.renderer_mut().view_layout().clone();
        let kit = if world.airport.icao.eq_ignore_ascii_case("KJAC") {
            let mut kit_passes = Vec::new();
            let kit = kit::AirportKit::new(capture.gpu(), &layout, |pass| kit_passes.push(pass))?;
            for pass in kit_passes {
                capture.renderer_mut().add_pass(pass);
            }
            kit
        } else {
            None
        };
        if let (Some(scenery), Some(kit)) = (&scenery, &kit) {
            scenery.set_exclusions(kit.exclusion_polygons(&world.airport))?;
        }
        let cockpit = cockpit::Cockpit::new(capture.gpu(), &layout)?.map(|(cockpit, pass)| {
            capture.renderer_mut().add_pass(Box::new(pass));
            cockpit
        });
        let credits = vfs_ui::Credits::new(capture.gpu(), CAPTURE_FORMAT, credits(scenery.is_some(), snow))?;
        capture.renderer_mut().add_overlay(Box::new(credits));
        Ok(Self { capture, runways, aircraft, model_missing, scenery, kit, cockpit })
    }
}
