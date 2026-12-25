//! Cockpit gauges and displays, drawn with `vello 0.11` into textures for the 3D cockpit and 2D panels.

pub mod atlas;
pub mod displays;
pub mod fonts;
pub mod palette;
pub mod radio_stack;
pub mod signals;
pub mod state;
pub mod steam_gauges;

pub use atlas::{
    COCKPIT_ATLAS_MIPS, COCKPIT_ATLAS_SIZE, CockpitAvionicsAtlas, GAUGE_225_ATLAS_PX, GAUGE_3125_ATLAS_PX,
    build_cockpit_atlas_scene, build_detached_panel_scene, cockpit_mesh_uv_rect, cockpit_panel_uv_rects,
    display_atlas_rect, gauge_atlas_rect, render_scene_to_png,
};
pub use displays::{draw_engine, draw_engineering, draw_nd, draw_pfd};
pub use fonts::{AvionicsFonts, TextAlign};
pub use radio_stack::{DisplayRectKind, draw_rectangular_display};
pub use signals::Signals;
pub use state::{
    AnnunMode, AvionicsState, CdiSource, ClockBottomMode, ClockTopMode, InstrumentReadings,
    KG_PER_US_GAL_100LL, NavAirport, NavRunway, PanelPower, STD_QNH_HPA, ToFromFlag, XpdrMode,
    default_teton_airports,
};
pub use steam_gauges::{
    SteamGaugeKind, altimeter_needle_degs, asi_needle_deg, dg_card_rotation_deg, draw_steam_gauge,
    egt_ff_needle_degs, fuel_qty_needle_degs, oil_tp_needle_degs, tachometer_needle_deg,
    turn_coordinator_wing_deg, vac_amp_needle_degs, vsi_needle_deg,
};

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
        let (env, ic) = sample_start();
        let engine = SimulationEngine::new(env, &ic, trainer())?;
        Ok(engine.snapshot()?)
    }

    fn sample_start() -> (EnvironmentSnapshot, InitialCondition) {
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
        (env, ic)
    }

    #[test]
    fn engine_gauges_switches_and_annunciators_read_the_aircraft_s_systems() -> Result<()> {
        use vfs_core::systems::SystemsInitialCondition;
        use vfs_sim::aircraft::trainer_with_systems;
        let (env, ic) = sample_start();
        let running = SimulationEngine::new(env.clone(), &ic, trainer_with_systems())?.snapshot()?;
        let systems = running.systems.clone().expect("systems");
        let (mut av, mut readings) = (AvionicsState::default(), InstrumentReadings::default());
        readings.update(&running, &mut av, &NavRunway::default(), 0.0);
        let fahrenheit = |kelvin: f64| (kelvin - 273.15) * 1.8 + 32.0;
        assert!((readings.egt_fahrenheit - fahrenheit(systems.engine.egt_k)).abs() < 1e-9);
        assert!((readings.oil_temp_fahrenheit - fahrenheit(systems.engine.oil_temperature_k)).abs() < 1e-9);
        assert!((readings.oil_press_psi * 6_894.757 - systems.engine.oil_pressure_pa).abs() < 1e-6);
        let left = systems.fuel.tanks.iter().find(|t| t.id == "left").unwrap().quantity_kg;
        assert!((readings.fuel_left_gal - left / KG_PER_US_GAL_100LL).abs() < 1e-9);
        assert_eq!((readings.bus_volts, readings.ammeter_amps), (28.1, systems.electrical.battery_current_a));
        assert!(
            !readings.low_oil_press && !readings.low_volts && !readings.low_fuel_l && !readings.low_fuel_r
        );

        // A step in oil pressure: the needle lags it by its own 0.3 s, not the engine's.
        let mut dropped = running.clone();
        dropped.systems.as_mut().unwrap().engine.oil_pressure_pa = 0.0;
        let before = readings.oil_press_psi;
        readings.update(&dropped, &mut av, &NavRunway::default(), 0.3);
        assert!(
            (readings.oil_press_psi / before - (-1.0_f64).exp()).abs() < 1e-9,
            "{}",
            readings.oil_press_psi
        );

        // The air-data instruments read the pitot and static lines, and the vacuum gauge the pump.
        let mut lines = running.clone();
        let systems = lines.systems.as_mut().unwrap();
        let p = systems.pitot_static.as_mut().expect("pitot-static installed");
        (p.indicated_airspeed_mps, p.pressure_altitude_m, p.vertical_speed_mps) = (20.0, 3000.0, -2.0);
        systems.vacuum.as_mut().expect("vacuum installed").suction_pa = 2.0 * 3_386.389;
        let mut read = InstrumentReadings::default();
        read.update(
            &lines,
            &mut AvionicsState { altimeter_qnh_hpa: STD_QNH_HPA, ..AvionicsState::default() },
            &NavRunway::default(),
            0.0,
        );
        assert!(
            (read.ias_knots - 20.0 / KNOT).abs() < 1e-9 && (read.vsi_fpm + 2.0 / FOOT * 60.0).abs() < 1e-9
        );
        assert!(
            (read.indicated_altitude_ft - 3000.0 / FOOT).abs() < 1e-6
                && (read.vacuum_inhg - 2.0).abs() < 1e-9
        );
        // The line says 3000 m, where ISA is -4.5 °C; the outside air is the aircraft's, lower down.
        assert!(read.oat_celsius > -2.0, "OAT is the outside air's: {}", read.oat_celsius);

        // Cold and dark, the panel's switches are the aircraft's: off, with a dead bus.
        let cold = SimulationEngine::new_with_systems(
            env,
            &ic,
            trainer_with_systems(),
            SystemsInitialCondition::ColdAndDark,
        )?
        .snapshot()?;
        let (mut av, mut readings) = (AvionicsState::default(), InstrumentReadings::default());
        readings.update(&cold, &mut av, &NavRunway::default(), 0.0);
        assert!(!av.master_bat && !av.master_alt && !av.avionics_master && av.mixture == 0.0);
        assert_eq!((readings.bus_volts, readings.oil_press_psi, readings.fuel_flow_gph), (0.0, 0.0, 0.0));
        assert!(readings.low_oil_press && readings.low_volts, "the warnings stand, on an unpowered strip");
        Ok(())
    }

    #[test]
    fn each_panel_device_has_power_only_while_its_own_circuit_does() -> Result<()> {
        use vfs_sim::aircraft::trainer_with_systems;
        let (env, ic) = sample_start();
        let aircraft = trainer_with_systems();
        let definition = aircraft.systems.clone();
        let slot = |id: &str| {
            definition.as_ref().unwrap().electrical.circuits.iter().find(|c| c.id == id).unwrap().slot
        };
        let mut engine = SimulationEngine::new(env, &ic, aircraft)?;
        let mut power_with = |pulled: &[&str]| -> Result<PanelPower> {
            let mut controls = engine.controls;
            let systems = controls.systems.as_mut().unwrap();
            systems.electrical.breakers_closed = (1 << 14) - 1;
            for id in pulled {
                systems.electrical.breakers_closed &= !(1 << slot(id));
            }
            engine.set_controls(controls)?;
            let (mut av, mut readings) = (AvionicsState::default(), InstrumentReadings::default());
            readings.update_wired(
                &engine.snapshot()?,
                definition.as_ref(),
                &mut av,
                &NavRunway::default(),
                0.0,
            );
            Ok(readings.power)
        };
        let all = PanelPower {
            annunciators: true,
            turn_coordinator: true,
            nav_com: true,
            gps: true,
            transponder: true,
            autopilot: true,
        };
        assert_eq!(power_with(&[])?, all);
        assert_eq!(power_with(&["nav_com1"])?, PanelPower { nav_com: false, ..all });
        assert_eq!(
            power_with(&["xpdr", "warn_annun"])?,
            PanelPower { transponder: false, annunciators: false, ..all }
        );
        assert_eq!(power_with(&["turn_coord"])?, PanelPower { turn_coordinator: false, ..all });
        let feed = power_with(&["avionics"])?;
        assert!(
            !feed.nav_com && !feed.gps && !feed.transponder && !feed.autopilot,
            "the feed takes all radios"
        );
        assert!(feed.annunciators && feed.turn_coordinator, "the main bus stays up");

        // Without the definition that names the loads, the radios follow the avionics master on a
        // live bus, whichever source feeds it: here the alternator alone, the battery switched off.
        let mut controls = engine.controls;
        controls.systems.as_mut().unwrap().electrical.master_battery = false;
        engine.set_controls(controls)?;
        let (mut av, mut readings) = (AvionicsState::default(), InstrumentReadings::default());
        let alternator_only = engine.snapshot()?;
        assert!(alternator_only.systems.as_ref().unwrap().electrical.main_bus_v > 27.0);
        readings.update(&alternator_only, &mut av, &NavRunway::default(), 0.0);
        assert!(!av.master_bat, "the panel's switch is the simulator's");
        assert!(readings.power.gps && readings.power.nav_com && readings.power.annunciators);
        assert!(readings.power.turn_coordinator);
        Ok(())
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

    /// A capture on a hardware adapter, or `None` where the Vello GPU checks are skipped: on a
    /// machine without a Vulkan, Metal or DX12 adapter (`Capture::for_test`), and on a software
    /// one, where Vello compute can crash (Windows CI WARP). Any other setup failure panics.
    fn hardware_capture() -> Option<Capture> {
        let capture = Capture::for_test(64, 64)?;
        if !capture.gpu().runs_capture_checks() {
            eprintln!("Skipping avionics GPU capture on software adapter {}", capture.adapter());
            return None;
        }
        Some(capture)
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

        let Some(capture) = hardware_capture() else {
            return Ok(());
        };
        let gpu = capture.gpu();

        let out_dir =
            std::env::var("VFS_ASSETS_OUT").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let cap_dir = out_dir.join("avionics-captures");

        // 1. Render 2048x2048 cockpit instrument & radio-stack atlas
        let mut atlas = CockpitAvionicsAtlas::new(gpu)?;
        atlas.update_and_render(gpu, Some(&snap), None, 0.0)?;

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

    /// In a right-rudder skid the side force pushes the airframe right (`slip` positive, as the
    /// trainer flies it), so the turn coordinator's ball, and the fuel left in the wing tanks
    /// without the systems model, go left, the outside of the skid; level, both stay centred.
    #[test]
    fn the_ball_and_the_fuel_go_against_the_side_force() -> Result<()> {
        let mut snap = sample_trimmed_snapshot()?;
        snap.sensors.fuel = 26.5 * KG_PER_US_GAL_100LL;
        snap.sensors.slip = 0.0;
        let level = InstrumentReadings::from_sensors(&snap.sensors);
        assert_eq!(level.slip_ball, 0.0);
        snap.sensors.slip = 0.06;
        let skid = InstrumentReadings::from_sensors(&snap.sensors);
        assert!((skid.slip_ball + 0.5).abs() < 1e-9, "the ball goes left: {}", skid.slip_ball);
        assert!(
            skid.fuel_left_gal > skid.fuel_right_gal,
            "the fuel goes left: {} against {}",
            skid.fuel_left_gal,
            skid.fuel_right_gal
        );
        snap.sensors.slip = -0.06;
        assert!((InstrumentReadings::from_sensors(&snap.sensors).slip_ball - 0.5).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn readings_from_sensors_drive_six_pack_and_engine_needle_angles_deterministically() -> Result<()> {
        let mut snap = sample_trimmed_snapshot()?;
        snap.sensors.ias = 120.0 * KNOT;
        snap.sensors.pressure_altitude = 2_500.0 * FOOT;
        snap.sensors.vertical_speed = 1_000.0 * FOOT / 60.0;
        snap.sensors.heading = 90.0;
        snap.sensors.yaw_rate = 3.0 * DEG;
        snap.sensors.roll_rate = 0.0;
        snap.sensors.rpm = 1_500.0;
        snap.sensors.fuel = 26.5 * KG_PER_US_GAL_100LL; // 13.25 gal per side at zero slip
        snap.sensors.slip = 0.0;
        snap.sensors.fuel_flow = (9.0 * KG_PER_US_GAL_100LL) / 3_600.0; // 9.0 GPH

        let readings = InstrumentReadings::from_sensors(&snap.sensors);
        assert!((readings.ias_knots - 120.0).abs() < 1e-6);
        assert!((readings.indicated_altitude_ft - 2_500.0).abs() < 1e-3);
        assert!((readings.vsi_fpm - 1_000.0).abs() < 1e-6);
        assert!((readings.dg_heading_deg - 90.0).abs() < 1e-6);
        assert!((readings.turn_rate_deg_per_sec - 3.0).abs() < 1e-6);
        assert!((readings.rpm - 1_500.0).abs() < 1e-6);
        assert!((readings.fuel_left_gal - 13.25).abs() < 1e-6);
        assert!((readings.fuel_right_gal - 13.25).abs() < 1e-6);
        assert!((readings.fuel_flow_gph - 9.0).abs() < 1e-6);

        // 1. ASI: 40 kt -> +22 deg, 120 kt (midpoint) -> 180 deg (6 o'clock), 200 kt -> +338 deg
        assert!((asi_needle_deg(40.0) - 22.0).abs() < 1e-9);
        assert!((asi_needle_deg(120.0) - 180.0).abs() < 1e-9);
        assert!((asi_needle_deg(200.0) - 338.0).abs() < 1e-9);
        assert!((asi_needle_deg(readings.ias_knots) - 180.0).abs() < 1e-6);

        // 2. Altimeter: 2,500 ft -> 100-ft pointer at 180 deg, 1,000-ft pointer at 90 deg, 10,000-ft at 9 deg
        let [alt_100, alt_1k, alt_10k] = altimeter_needle_degs(readings.indicated_altitude_ft);
        assert!((alt_100 - 180.0).abs() < 1e-3);
        assert!((alt_1k - 90.0).abs() < 1e-3);
        assert!((alt_10k - 9.0).abs() < 1e-3);

        // 3. Turn coordinator: +3 deg/s standard rate right turn -> +20 deg wing bank
        assert!((turn_coordinator_wing_deg(0.0) - 0.0).abs() < 1e-9);
        assert!((turn_coordinator_wing_deg(readings.turn_rate_deg_per_sec) - 20.0).abs() < 1e-6);
        assert!((turn_coordinator_wing_deg(-3.0) - (-20.0)).abs() < 1e-9);

        // 4. Directional gyro: 90 deg (East) -> -90 deg compass card rotation
        assert!((dg_card_rotation_deg(readings.dg_heading_deg) - (-90.0)).abs() < 1e-6);

        // 5. VSI: 0 FPM -> -90 deg (9 o'clock), +1,000 FPM -> -6 deg, +2,000 FPM -> +78 deg
        assert!((vsi_needle_deg(0.0) - (-90.0)).abs() < 1e-9);
        assert!((vsi_needle_deg(readings.vsi_fpm) - (-6.0)).abs() < 1e-6);
        assert!((vsi_needle_deg(2_000.0) - 78.0).abs() < 1e-9);
        assert!((vsi_needle_deg(-2_000.0) - (-258.0)).abs() < 1e-9);

        // 6. Tachometer: 0 RPM -> -130 deg, 1,500 RPM -> 0 deg (12 o'clock), 3,000 RPM -> +130 deg
        assert!((tachometer_needle_deg(0.0) - (-130.0)).abs() < 1e-9);
        assert!((tachometer_needle_deg(readings.rpm) - 0.0).abs() < 1e-6);
        assert!((tachometer_needle_deg(3_000.0) - 130.0).abs() < 1e-9);

        // 7. Engine 2.25-in dual gauges at mid-scale (50% -> -90 deg left, +90 deg right)
        let (fuel_l, fuel_r) = fuel_qty_needle_degs(readings.fuel_left_gal, readings.fuel_right_gal);
        assert!((fuel_l - (-90.0)).abs() < 1e-6);
        assert!((fuel_r - 90.0).abs() < 1e-6);

        let (egt_deg, ff_deg) = egt_ff_needle_degs(1_350.0, readings.fuel_flow_gph);
        assert!((egt_deg - (-90.0)).abs() < 1e-6);
        assert!((ff_deg - 90.0).abs() < 1e-6);

        let (oil_t_deg, oil_p_deg) = oil_tp_needle_degs(160.0, 57.5);
        assert!((oil_t_deg - (-90.0)).abs() < 1e-6);
        assert!((oil_p_deg - 90.0).abs() < 1e-6);

        let (vac_deg, amp_deg) = vac_amp_needle_degs(5.0, 0.0);
        assert!((vac_deg - (-90.0)).abs() < 1e-6);
        assert!((amp_deg - 90.0).abs() < 1e-6);

        Ok(())
    }

    #[test]
    fn cockpit_atlas_skips_redraw_when_readings_are_unchanged() -> Result<()> {
        let snap = sample_trimmed_snapshot()?;
        let readings = InstrumentReadings::from_sensors(&snap.sensors);

        let Some(capture) = hardware_capture() else {
            return Ok(());
        };
        let gpu = capture.gpu();

        let mut atlas = CockpitAvionicsAtlas::new(gpu)?;
        assert_eq!(atlas.redraw_count(), 0);
        assert!(atlas.needs_redraw());

        // First render draws into the GPU texture
        let did_draw_1 = atlas.render_readings(gpu, &readings)?;
        assert!(did_draw_1, "first render must draw");
        assert_eq!(atlas.redraw_count(), 1);
        assert!(!atlas.needs_redraw());

        // Second render with identical InstrumentReadings and AvionicsState is skipped
        let did_draw_2 = atlas.render_readings(gpu, &readings)?;
        assert!(!did_draw_2, "second render with unchanged readings must be skipped");
        assert_eq!(atlas.redraw_count(), 1);

        // Changing a single reading triggers a redraw
        let mut changed = readings.clone();
        changed.ias_knots += 5.0;
        let did_draw_3 = atlas.render_readings(gpu, &changed)?;
        assert!(did_draw_3, "changed airspeed reading must trigger a redraw");
        assert_eq!(atlas.redraw_count(), 2);

        // Repeating the changed reading is again skipped
        let did_draw_4 = atlas.render_readings(gpu, &changed)?;
        assert!(!did_draw_4, "repeated changed reading must be skipped");
        assert_eq!(atlas.redraw_count(), 2);

        Ok(())
    }
}
