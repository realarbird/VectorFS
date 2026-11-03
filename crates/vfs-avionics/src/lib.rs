//! Cockpit gauges and displays, drawn with `vello 0.11` into textures for the 3D cockpit and 2D panels.

pub mod atlas;
pub mod displays;
pub mod fonts;
pub mod palette;
pub mod radio_stack;
pub mod state;
pub mod steam_gauges;

pub use atlas::{
    COCKPIT_ATLAS_SIZE, CockpitAvionicsAtlas, build_cockpit_atlas_scene, build_detached_panel_scene,
    cockpit_mesh_uv_rect, display_atlas_rect, gauge_atlas_rect, render_scene_to_png,
};
pub use displays::{draw_engine, draw_engineering, draw_nd, draw_pfd};
pub use fonts::{AvionicsFonts, TextAlign};
pub use radio_stack::{DisplayRectKind, draw_rectangular_display};
pub use state::{
    AnnunMode, AvionicsState, CdiSource, ClockBottomMode, ClockTopMode, InstrumentReadings,
    KG_PER_US_GAL_100LL, NavAirport, NavRunway, STD_QNH_HPA, ToFromFlag, XpdrMode, default_teton_airports,
};
pub use steam_gauges::{SteamGaugeKind, draw_steam_gauge};

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use anyhow::Result;
    use vello::Scene;
    use vfs_core::math::{DEG, FOOT, KNOT};
    use vfs_core::types::{EnvironmentSnapshot, Weather};
    use vfs_render::Capture;
    use vfs_sim::aircraft::trainer;
    use vfs_sim::engine::SimulationEngine;
    use vfs_sim::terrain::AnalyticTerrain;
    use vfs_sim::trim::InitialCondition;

    use super::*;

    fn sample_trimmed_snapshot() -> Result<vfs_core::types::SimulationSnapshot> {
        let env = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::new(43.6533 * DEG, -110.7300 * DEG, 1966.3)),
            weather: Weather {
                wind_direction: 210.0,
                wind_speed: 8.0 * KNOT,
                qnh: 1020.0,
                ..Weather::default()
            },
            utc: 1_700_000_000_000.0,
            turbulence_seed: 42,
        };
        let ic = InitialCondition {
            lat: 43.6533 * DEG,
            lon: -110.7300 * DEG,
            altitude_msl: 2_237.2,
            heading: 194.0 * DEG,
            airspeed: 78.0 * KNOT,
            fuel: None,
            flight_path: Some(-3.0 * DEG),
        };
        let engine = SimulationEngine::new(env, &ic, trainer())?;
        Ok(engine.snapshot()?)
    }

    #[test]
    fn all_19_cockpit_gauge_and_display_meshes_have_disjoint_uv_rects() {
        let mut rects = Vec::new();
        for g in SteamGaugeKind::ALL {
            let name = g.mesh_name();
            let uv = cockpit_mesh_uv_rect(name).expect("expected UV rect for gauge");
            assert!(uv[0] >= 0.0 && uv[1] >= 0.0 && uv[2] <= 1.0 && uv[3] <= 1.0);
            assert!(uv[2] > uv[0] && uv[3] > uv[1]);
            rects.push((name, uv));
        }
        for d in DisplayRectKind::ALL {
            let name = d.mesh_name();
            let uv = cockpit_mesh_uv_rect(name).expect("expected UV rect for display");
            assert!(uv[0] >= 0.0 && uv[1] >= 0.0 && uv[2] <= 1.0 && uv[3] <= 1.0);
            assert!(uv[2] > uv[0] && uv[3] > uv[1]);
            rects.push((name, uv));
        }
        assert_eq!(rects.len(), 19);

        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                let (n1, a) = &rects[i];
                let (n2, b) = &rects[j];
                let overlaps = a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];
                assert!(!overlaps, "cockpit atlas UV overlap between {n1} ({a:?}) and {n2} ({b:?})");
            }
        }
    }

    #[test]
    fn kollsman_qnh_and_vsi_capsule_lag_behave_physically() -> Result<()> {
        let mut snap = sample_trimmed_snapshot()?;
        let rwy = NavRunway::kjac_rwy_19();
        let mut av = AvionicsState::default();
        let mut readings = InstrumentReadings::default();

        av.altimeter_qnh_hpa = STD_QNH_HPA;
        readings.update(&snap, &mut av, &rwy, 0.0);
        let alt_std = readings.indicated_altitude_ft;

        // Increasing Kollsman QNH by +10 hPa (~280 ft) increases indicated altitude
        av.altimeter_qnh_hpa = STD_QNH_HPA + 10.0;
        for _ in 0..30 {
            readings.update(&snap, &mut av, &rwy, 0.1);
        }
        let alt_high_qnh = readings.indicated_altitude_ft;
        assert!(
            alt_high_qnh - alt_std > 240.0 && alt_high_qnh - alt_std < 310.0,
            "expected +10 hPa Kollsman increase to raise indicated altitude by ~275 ft, got {:.1} -> {:.1}",
            alt_std,
            alt_high_qnh
        );

        // Step change in vertical speed from ~-400 fpm to +1000 fpm lags behind instantaneous value
        snap.sensors.vertical_speed = 1_000.0 * FOOT / 60.0;
        readings.update(&snap, &mut av, &rwy, 1.0);
        assert!(
            readings.vsi_fpm > -400.0 && readings.vsi_fpm < 300.0,
            "expected VSI capsule lag after 1.0 s step to be intermediate, got {:.1} fpm",
            readings.vsi_fpm
        );
        for _ in 0..25 {
            readings.update(&snap, &mut av, &rwy, 1.0);
        }
        assert!(
            (readings.vsi_fpm - 1_000.0).abs() < 5.0,
            "expected VSI to converge to +1000 fpm, got {:.1}",
            readings.vsi_fpm
        );
        Ok(())
    }

    #[test]
    fn offscreen_capture_renders_cockpit_atlas_and_detached_displays() -> Result<()> {
        let snap = sample_trimmed_snapshot()?;
        let mut fonts = AvionicsFonts::new();
        let mut av = AvionicsState::default();
        let mut readings = InstrumentReadings::default();
        let rwy = NavRunway::kjac_rwy_19();
        let airports = default_teton_airports();
        readings.update(&snap, &mut av, &rwy, 0.0);

        let mut history = Vec::with_capacity(60);
        for i in 0..60 {
            let mut s = snap.clone();
            s.state.time = f64::from(i) * 0.5;
            s.sensors.msl = 2_237.2 - f64::from(i) * 1.6;
            s.sensors.location.lat -= f64::from(i) * 0.000_012;
            history.push(s);
        }

        // Always exercise CPU scene construction on all platforms (including headless CI)
        let mut cpu_atlas_scene = Scene::new();
        build_cockpit_atlas_scene(&mut cpu_atlas_scene, &mut fonts, &readings, &av, &airports, &rwy);
        let mut base_scene = Scene::new();
        build_detached_panel_scene(
            &mut base_scene,
            &mut fonts,
            Some(&snap),
            &airports,
            &rwy,
            &snap.context.as_ref().map_or(Weather::default(), |c| c.weather),
            &history,
        );

        let capture = Capture::new(64, 64)?;
        let gpu = capture.gpu();
        if gpu.adapter.get_info().device_type == wgpu::DeviceType::Cpu {
            // Skip vello GPU compute pipeline dispatch on software adapters (e.g. Windows CI WARP)
            return Ok(());
        }

        let out_dir =
            std::env::var("VFS_ASSETS_OUT").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let cap_dir = out_dir.join("avionics-captures");

        // 1. Render 2048x2048 cockpit instrument & radio-stack atlas
        let mut atlas = CockpitAvionicsAtlas::new(gpu)?;
        atlas.update_and_render(gpu, Some(&snap), 0.0)?;

        let atlas_png = cap_dir.join("cockpit-atlas-2048.png");
        let atlas_pixels = render_scene_to_png(
            gpu,
            atlas.scene(),
            COCKPIT_ATLAS_SIZE,
            COCKPIT_ATLAS_SIZE,
            palette::ATLAS_BG,
            &atlas_png,
        )?;
        assert!(atlas_png.is_file(), "expected cockpit atlas PNG at {}", atlas_png.display());

        // Verify non-background pixels inside ASI (0..480, 0..480), AI (480..960, 0..480), and GPS Map (512..1408, 1696..2032)
        let bg = palette::ATLAS_BG.to_rgba8().to_u8_array();
        for (name, rect) in [
            ("asi", gauge_atlas_rect(SteamGaugeKind::Airspeed)),
            ("ai", gauge_atlas_rect(SteamGaugeKind::Attitude)),
            ("alt", gauge_atlas_rect(SteamGaugeKind::Altimeter)),
            ("tach", gauge_atlas_rect(SteamGaugeKind::Tachometer)),
            ("gps", display_atlas_rect(DisplayRectKind::GpsMap)),
            ("navcom", display_atlas_rect(DisplayRectKind::NavCom)),
        ] {
            let mut non_bg_count = 0_usize;
            for y in (rect.y0 as u32)..(rect.y1 as u32) {
                for x in (rect.x0 as u32)..(rect.x1 as u32) {
                    let idx = ((y * COCKPIT_ATLAS_SIZE + x) * 4) as usize;
                    if atlas_pixels[idx] != bg[0]
                        || atlas_pixels[idx + 1] != bg[1]
                        || atlas_pixels[idx + 2] != bg[2]
                    {
                        non_bg_count += 1;
                    }
                }
            }
            assert!(
                non_bg_count > 5_000,
                "expected >5,000 rendered pixels in {name} atlas region, got {non_bg_count}"
            );
        }

        // 2. Render detached 2D displays sheet (PFD + ND + Engine + Engineering)
        let mut scaled_scene = Scene::new();
        scaled_scene.append(&base_scene, Some(vello::kurbo::Affine::scale(2.0)));

        let detached_png = cap_dir.join("detached-displays-1960x960.png");
        let detached_pixels =
            render_scene_to_png(gpu, &scaled_scene, 1960, 960, palette::PANEL_BG, &detached_png)?;
        assert!(detached_png.is_file(), "expected detached displays PNG at {}", detached_png.display());
        assert_eq!(detached_pixels.len(), 1960 * 960 * 4);

        Ok(())
    }
}
