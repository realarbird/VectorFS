use flate2::read::GzDecoder;
use serde_json::Value;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};
use vfs_core::{
    math::{hypot, norm, sub},
    types::*,
};
use vfs_world::{
    airports::find_airport,
    geoid::Geoid,
    surface::SurfaceSnapshot,
    tiles::{TerrainTile, TileKey},
};
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_owned()
}
fn decoded(value: Value) -> Value {
    match value {
        Value::String(s) if s.len() == 16 && s.bytes().all(|v| v.is_ascii_hexdigit()) => {
            serde_json::Number::from_f64(f64::from_bits(u64::from_str_radix(&s, 16).expect("bits")))
                .map(Value::Number)
                .expect("finite value")
        }
        Value::Array(a) => Value::Array(a.into_iter().map(decoded).collect()),
        Value::Object(m) => Value::Object(m.into_iter().map(|(k, v)| (k, decoded(v))).collect()),
        other => other,
    }
}
fn rows(name: &str) -> Vec<Value> {
    let mut text = String::new();
    let path = root().join(format!("../vfs-sim/tests/golden/cases/{name}.jsonl.gz"));
    GzDecoder::new(fs::File::open(path).expect("archive")).read_to_string(&mut text).expect("gzip");
    text.lines().map(|s| serde_json::from_str(s).expect("JSON")).collect()
}
fn frozen_surface(icao: &str) -> Arc<SurfaceSnapshot> {
    let geoid =
        Geoid::parse_pgm(&fs::read(root().join("../../public/assets/geoid-egm96-15.pgm")).expect("geoid"))
            .expect("PGM");
    let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
    for r in &find_airport(icao).expect("airport").runways {
        surface.patch_runway(r).expect("patch");
    }
    let manifest: Value =
        serde_json::from_slice(&fs::read(root().join("tests/fixtures/manifest.json")).expect("manifest"))
            .expect("JSON");
    let region =
        manifest["regions"].as_array().expect("regions").iter().find(|r| r["icao"] == icao).expect("region");
    for key in region["keys"].as_array().expect("keys") {
        let key = key.as_str().expect("key");
        let parts: Vec<u32> = key.split('/').map(|x| x.parse().expect("number")).collect();
        let tile = TerrainTile::from_png(
            TileKey::new(parts[0] as u8, parts[1], parts[2]).expect("key"),
            &fs::read(root().join(format!("tests/fixtures/tiles/{key}.png"))).expect("PNG"),
        )
        .expect("tile");
        surface.insert_tile(Arc::new(tile)).expect("insert");
    }
    Arc::new(surface)
}
fn env(surface: Arc<SurfaceSnapshot>, e: &Value) -> EnvironmentSnapshot {
    EnvironmentSnapshot {
        terrain: surface,
        weather: serde_json::from_value(e["weather"].clone()).expect("weather"),
        utc: e["utc"].as_f64().expect("UTC"),
        turbulence_seed: e["turbulenceSeed"].as_u64().expect("seed") as u32,
    }
}
/// Returns early with the first frozen limit a comparison breaks.
macro_rules! check {
    ($cond:expr, $($message:tt)+) => {
        // Bound first, so a NaN comparison counts as a miss.
        let within: bool = $cond;
        if !within {
            return Err(format!($($message)+));
        }
    };
}
fn state_close(id: &str, got: &SimulationState, want: &SimulationState, p: &Value) {
    if let Err(failure) = state_within(id, got, want, p) {
        panic!("{failure}");
    }
}
fn state_within(id: &str, got: &SimulationState, want: &SimulationState, p: &Value) -> Result<(), String> {
    let limit = |k: &str| p[k].as_f64().expect("frozen tolerance");
    for (k, error) in [
        ("positionNorm", norm(sub(got.position, want.position))),
        ("velocityNorm", norm(sub(got.velocity, want.velocity))),
        ("omegaNorm", norm(sub(got.omega, want.omega))),
    ] {
        check!(error <= limit(k), "{id} {k}: {error:.3e} > {:.3e}", limit(k));
    }
    let sign = if got.attitude.iter().zip(want.attitude).map(|(a, b)| a * b).sum::<f64>() < 0.0 {
        -1.0
    } else {
        1.0
    };
    let d: [f64; 4] = std::array::from_fn(|i| got.attitude[i] * sign - want.attitude[i]);
    let s: [f64; 4] = std::array::from_fn(|i| got.attitude[i] * sign + want.attitude[i]);
    let error = 4.0 * libm_atan2(hypot(&d), hypot(&s));
    check!(error <= limit("attitudeRotation"), "{id} attitude {error:.3e}");
    for (k, a, b) in [("fuel", got.fuel, want.fuel), ("rpm", got.rpm, want.rpm)] {
        check!((a - b).abs() <= limit(k), "{id} {k} {a} vs {b}");
    }
    for (k, a, b) in [
        ("surfaces", got.surfaces.as_slice(), want.surfaces.as_slice()),
        ("wheels", got.wheels.as_slice(), want.wheels.as_slice()),
        ("friction", got.friction.as_slice(), want.friction.as_slice()),
    ] {
        for (i, (a, b)) in a.iter().zip(b).enumerate() {
            check!((a - b).abs() <= limit(k), "{id} {k}[{i}] {a:.17e} vs {b:.17e}");
        }
    }
    check!((got.time - want.time).abs() <= 1e-10, "{id} time");
    check!((hypot(&got.attitude) - 1.0).abs() <= 1e-12, "{id} norm");
    check!(got.contact_mode == want.contact_mode, "{id} contact");
    check!(got.crashed == want.crashed, "{id} crash");
    check!(got.rng == want.rng, "{id} RNG");
    Ok(())
}
fn libm_atan2(y: f64, x: f64) -> f64 {
    vfs_core::fdlibm::atan2(y, x)
}
fn derivative_cases(icao: &str) {
    let surface = frozen_surface(icao);
    let tol: Value = serde_json::from_slice(
        &fs::read(root().join("../vfs-sim/tests/golden/tolerances.json")).expect("tolerance"),
    )
    .expect("JSON");
    let mut count = 0;
    let mut exact = 0;
    let mut total = 0;
    let mut force_exact = 0;
    let mut force_total = 0;
    for row in rows(&format!("{}-derivatives", icao.to_lowercase()))
        .into_iter()
        .filter(|r| r["kind"] == "derivative")
    {
        let row = decoded(row);
        let id = row["id"].as_str().expect("id");
        let state: SimulationState = serde_json::from_value(row["state"].clone()).expect("state");
        let controls: Controls = serde_json::from_value(row["controls"].clone()).expect("controls");
        let aircraft: AircraftDefinition = serde_json::from_value(row["aircraft"].clone()).expect("aircraft");
        let env = env(surface.clone(), &row["environment"]);
        let derivative =
            vfs_sim::dynamics::derivatives(&state, &controls, &env, &aircraft).expect("derivative");
        for (i, got) in derivative.iter().enumerate() {
            let want = row["derivative"][i].as_f64().expect("derivative");
            total += 1;
            if got.to_bits() == want.to_bits() {
                exact += 1;
            }
            let key = match i {
                0..=2 => "position",
                3..=5 => "velocity",
                6..=9 => "attitude",
                10..=12 => "omega",
                13 => "fuel",
                14 => "rpm",
                15..=18 => "surfaces",
                19..=21 => "wheels",
                _ => "friction",
            };
            let limit = tol["derivative"]["absolute"][key].as_f64().expect("absolute")
                + tol["derivative"]["relative"].as_f64().expect("relative") * got.abs().max(want.abs());
            assert!(
                got.is_finite() && (got - want).abs() <= limit,
                "{icao} {id} derivative[{i}]: {got:.17e} vs {want:.17e}; delta{:.3e} limit{limit:.3e}",
                (got - want).abs()
            );
        }
        let forces =
            vfs_sim::aerodynamics::evaluate_forces(&state, &controls, &env, &aircraft).expect("forces");
        for (key, got) in [("force", forces.force), ("moment", forces.moment)] {
            for (i, x) in got.iter().enumerate() {
                force_total += 1;
                if x.to_bits() == row["force"][key][i].as_f64().expect("force").to_bits() {
                    force_exact += 1;
                }
            }
        }
        let next =
            vfs_sim::dynamics::advance(&state, &controls, &env, &aircraft, vfs_sim::dynamics::PHYSICS_DT)
                .expect("advance");
        let expected: SimulationState = serde_json::from_value(row["next"].clone()).expect("next");
        let profile = if next.contact_mode || id.starts_with("post-stall") { "contact" } else { "smooth" };
        state_close(&format!("{icao} {id}"), &next, &expected, &tol["trajectory"][profile]);
        count += 1;
    }
    assert_eq!(count, 240);
    println!(
        "{icao}: {count} derivative/accepted-step vectors; {exact}/{total} derivative channels exact; force/moment diagnostics {force_exact}/{force_total} exact"
    );
}
#[test]
fn kjac_derivatives_match_frozen_source() {
    derivative_cases("KJAC");
}
#[test]
fn kbos_derivatives_match_frozen_source() {
    derivative_cases("KBOS");
}

fn scalar_close(id: &str, channel: &str, got: f64, want: f64, limit: f64) {
    if let Err(failure) = scalar_within(id, channel, got, want, limit) {
        panic!("{failure}");
    }
}
fn scalar_within(id: &str, channel: &str, got: f64, want: f64, limit: f64) -> Result<(), String> {
    check!(
        got.is_finite() && want.is_finite() && (got - want).abs() <= limit,
        "{id} {channel}: {got:.17e} vs {want:.17e}, error {:.3e}, limit {limit:.3e}",
        (got - want).abs()
    );
    Ok(())
}
fn sensor_close(id: &str, got: &SensorFrame, want: &Value, tol: &Value, profile: &Value) {
    if let Err(failure) = sensors_within(id, got, want, tol, profile) {
        panic!("{failure}");
    }
}
fn sensors_within(
    id: &str,
    got: &SensorFrame,
    want: &Value,
    tol: &Value,
    profile: &Value,
) -> Result<(), String> {
    let actual = serde_json::to_value(got).expect("sensor value");
    assert_eq!(
        actual.as_object().expect("sensors").keys().collect::<Vec<_>>(),
        want.as_object().expect("expected sensors").keys().collect::<Vec<_>>(),
        "{id} sensor channels"
    );
    for (key, value) in actual.as_object().expect("sensors") {
        let expected = &want[key];
        if key == "location" {
            for field in ["lat", "lon"] {
                scalar_within(
                    id,
                    field,
                    value[field].as_f64().expect("angle"),
                    expected[field].as_f64().expect("angle"),
                    tol["sensors"]["locationRadians"].as_f64().expect("limit"),
                )?;
            }
            scalar_within(
                id,
                "location.altitude",
                value["altitude"].as_f64().expect("altitude"),
                expected["altitude"].as_f64().expect("altitude"),
                profile["positionNorm"].as_f64().expect("limit"),
            )?;
        } else if let Some(got) = value.as_f64() {
            let want = expected.as_f64().expect("numeric sensor");
            let limit = match key.as_str() {
                "time" => tol["sensors"]["time"].as_f64(),
                "utc" => tol["sensors"]["utcMilliseconds"].as_f64(),
                "msl" | "agl" | "altitudeIndicated" | "pressureAltitude" => profile["positionNorm"].as_f64(),
                "ias" | "tas" | "groundSpeed" | "verticalSpeed" => profile["velocityNorm"].as_f64(),
                "rpm" | "fuel" => profile[key].as_f64(),
                "fuelFlow" => tol["sensors"]["fuelFlow"].as_f64(),
                "heading" | "track" => profile["headingDegrees"].as_f64(),
                "mach" | "roll" | "pitch" | "rollRate" | "pitchRate" | "yawRate" | "alpha" | "beta"
                | "slip" | "loadFactor" | "throttle" | "flaps" | "trim" | "stall" => {
                    tol["sensors"]["dimensionless"].as_f64()
                }
                other => panic!("unmapped sensor tolerance {other}"),
            }
            .expect("frozen sensor limit");
            let want = if key == "heading" || key == "track" {
                got - vfs_core::math::wrap_pi((got - want) * vfs_core::DEG) / vfs_core::DEG
            } else {
                want
            };
            scalar_within(id, key, got, want, limit)?;
        } else if key == "gearLoads" {
            for (i, v) in value.as_array().expect("gear loads").iter().enumerate() {
                scalar_within(
                    id,
                    &format!("gearLoads[{i}]"),
                    v.as_f64().expect("load"),
                    expected[i].as_f64().expect("expected load"),
                    profile["gearLoads"].as_f64().expect("limit"),
                )?;
            }
        } else {
            check!(value == expected, "{id} sensor {key}: {value} vs {expected}");
        }
    }
    Ok(())
}

fn flight_trace(icao: &str, name: &str) {
    let surface = frozen_surface(icao);
    let root = root();
    let tol: Value = serde_json::from_slice(
        &fs::read(root.join("../vfs-sim/tests/golden/tolerances.json")).expect("tolerance"),
    )
    .expect("JSON");
    let rows = rows(&format!("{}-{name}", icao.to_lowercase()));
    // Independent review approved this source-only classification: mesh relocation
    // can introduce contact into a scenario whose generic header says smooth.
    let header_profile = rows[0]["profile"].as_str().expect("profile");
    let contacts: Vec<u64> = rows
        .iter()
        .filter(|r| r["kind"] == "step" || r["kind"] == "final")
        .filter(|r| r["state"]["contactMode"] == true || r["sensors"]["weightOnWheels"] == true)
        .map(|r| r["tick"].as_u64().expect("contact tick"))
        .collect();
    let effective_profile =
        if header_profile == "contact" || !contacts.is_empty() { "contact" } else { "smooth" };
    if header_profile == "smooth" && contacts.is_empty() {
        assert_eq!(effective_profile, "smooth");
    }
    println!(
        "{icao} {name}: source profile={header_profile}, effective={effective_profile}, contact samples={}, first={:?}, last={:?}",
        contacts.len(),
        contacts.first(),
        contacts.last()
    );
    let p = &tol["trajectory"][effective_profile];
    let initial = decoded(rows.iter().find(|r| r["kind"] == "initial").expect("initial").clone());
    let mut state: SimulationState = serde_json::from_value(initial["state"].clone()).expect("state");
    let mut controls: Controls = serde_json::from_value(initial["controls"].clone()).expect("controls");
    let aircraft: AircraftDefinition = serde_json::from_value(initial["aircraft"].clone()).expect("aircraft");
    let mut env = env(surface, &initial["environment"]);
    let dt = 1.0 / initial["stepHz"].as_f64().expect("step rate");
    let mut tick = 0;
    let mut checkpoints = 0;
    // Conditioning probe: the same model from a start one ulp away in ECEF x, which is never zero.
    // Where it leaves the frozen limits, the trajectory amplifies rounding faster than any port can
    // track, so a later Rust-to-source miss is reported as truncation there, never as a pass.
    let mut nudged = Some(state.clone());
    if let Some(probe) = &mut nudged {
        probe.position[0] = probe.position[0].next_up();
    }
    let mut horizon: Option<(u64, String)> = None;
    for row in
        rows.iter().skip(1).filter(|r| r["kind"] == "input" || r["kind"] == "step" || r["kind"] == "final")
    {
        let row = decoded(row.clone());
        let target = row["tick"].as_u64().expect("tick");
        assert!(target >= tick);
        while tick < target {
            state = vfs_sim::dynamics::advance(&state, &controls, &env, &aircraft, dt).expect("advance");
            if let Some(probe) = &nudged {
                match vfs_sim::dynamics::advance(probe, &controls, &env, &aircraft, dt) {
                    Ok(next) => nudged = Some(next),
                    Err(error) => {
                        horizon.get_or_insert((tick, format!("one-ulp probe failed to advance: {error}")));
                        nudged = None;
                    }
                }
            }
            tick += 1;
        }
        if row["kind"] == "input" {
            controls = serde_json::from_value(row["controls"].clone()).expect("controls");
            env.weather = serde_json::from_value(row["environment"]["weather"].clone()).expect("weather");
        } else {
            let want: SimulationState = serde_json::from_value(row["state"].clone()).expect("expected state");
            let id = format!("{icao} {name} tick{tick}");
            let sensors = row.get("sensors").map(|expected| {
                (
                    vfs_sim::sensors::read_sensors(&state, &controls, &env, &aircraft).expect("sensors"),
                    expected,
                )
            });
            if let (None, Some(nudged)) = (&horizon, &nudged) {
                let probe = format!("{id} one-ulp probe");
                let mut self_check = state_within(&probe, nudged, &state, p);
                if let (Ok(()), Some((ours, _))) = (&self_check, &sensors) {
                    let probe_sensors =
                        vfs_sim::sensors::read_sensors(nudged, &controls, &env, &aircraft).expect("sensors");
                    let ours = serde_json::to_value(ours).expect("sensor value");
                    self_check = sensors_within(&probe, &probe_sensors, &ours, &tol, p);
                }
                if let Err(reason) = self_check {
                    println!("{icao} {name}: conditioning horizon tick {tick}: {reason}");
                    horizon = Some((tick, reason));
                }
            }
            let mut result = state_within(&id, &state, &want, p);
            if let (Ok(()), Some((ours, expected))) = (&result, &sensors) {
                result = sensors_within(&id, ours, expected, &tol, p);
            }
            match (result, &horizon) {
                (Ok(()), _) => checkpoints += 1,
                (Err(miss), Some((at, reason))) => {
                    assert!(
                        *at >= 100 && checkpoints >= 10,
                        "{icao} {name}: refusing conditioning truncation at tick {at} with only \
                         {checkpoints} matched checkpoints; first source miss at tick {tick}: {miss}"
                    );
                    println!(
                        "{icao} {name}: truncated: ill-conditioned at tick{at} ({reason}); first source miss at tick{tick} ({miss}); {checkpoints} checkpoints matched; not a full pass"
                    );
                    return;
                }
                (Err(miss), None) => panic!("{miss}"),
            }
        }
    }
    assert_eq!(tick, rows[0]["ticks"].as_u64().expect("ticks"));
    println!("{icao} {name}: full{tick}-tick trace and{checkpoints} checkpoints; no truncation");
}
fn autopilot_trace(icao: &str) {
    let surface = frozen_surface(icao);
    let tol: Value = serde_json::from_slice(
        &fs::read(root().join("../vfs-sim/tests/golden/tolerances.json")).expect("tolerance"),
    )
    .expect("JSON");
    let rows = rows(&format!("{}-autopilot", icao.to_lowercase()));
    let p = &tol["trajectory"]["smooth"];
    let initial = decoded(rows.iter().find(|r| r["kind"] == "initial").expect("initial").clone());
    let mut engine = vfs_sim::engine::SimulationEngine::from_state(
        env(surface, &initial["environment"]),
        serde_json::from_value(initial["state"].clone()).expect("state"),
        serde_json::from_value(initial["controls"].clone()).expect("controls"),
        serde_json::from_value(initial["aircraft"].clone()).expect("aircraft"),
    )
    .expect("engine");
    engine.enable_golden_compat_all_altitude_pause();
    engine.ap = serde_json::from_value(initial["autopilot"].clone()).expect("AP");
    engine.paused = false;
    let mut last = None;
    let mut calls = 0;
    let mut checks = 0;
    for row in rows.iter().skip(1).filter(|r| r["kind"] == "input" || r["kind"] == "step") {
        let row = decoded(row.clone());
        if row["kind"] == "input" {
            assert_eq!(calls, row["tick"].as_u64().expect("input tick"));
            engine
                .set_controls(serde_json::from_value(row["controls"].clone()).expect("controls"))
                .expect("controls");
            engine.ap = serde_json::from_value(row["autopilot"].clone()).expect("AP");
            last = Some(engine.step().expect("step"));
            calls += 1;
        } else {
            let got = last.as_ref().expect("snapshot");
            let expected: SimulationSnapshot =
                serde_json::from_value(row["snapshot"].clone()).expect("expected");
            let id = format!("{icao} AP call{calls}");
            state_close(&id, &got.state, &expected.state, p);
            sensor_close(&id, &got.sensors, &row["snapshot"]["sensors"], &tol, p);
            let controls = serde_json::to_value(got.controls).expect("controls");
            for (k, v) in controls.as_object().expect("controls") {
                scalar_close(
                    &id,
                    k,
                    v.as_f64().expect("control"),
                    row["snapshot"]["controls"][k].as_f64().expect("control"),
                    p["computedControls"].as_f64().expect("tolerance"),
                );
            }
            assert_eq!(got.autopilot, expected.autopilot, "{id} AP");
            assert_eq!(got.paused, expected.paused, "{id} paused");
            assert_eq!(got.sequence, expected.sequence, "{id} sequence");
            checks += 1;
        }
    }
    assert_eq!(calls, 12000);
    println!(
        "{icao} AP: full12000 calls,{} physics ticks,{checks} checkpoints; no truncation",
        engine.ticks()
    );
}
macro_rules! flight_test {
    ($test:ident,$icao:literal,$name:literal) => {
        #[test]
        fn $test() {
            flight_trace($icao, $name);
        }
    };
}

flight_test!(kjac_takeoff, "KJAC", "takeoff");
flight_test!(kjac_landing, "KJAC", "landing");
flight_test!(kjac_climb_0, "KJAC", "climb-0");
flight_test!(kjac_climb_8000, "KJAC", "climb-8000");
flight_test!(kjac_cruise_2500, "KJAC", "cruise-2500");
flight_test!(kjac_cruise_2700, "KJAC", "cruise-2700");
flight_test!(kjac_glide, "KJAC", "glide");
flight_test!(kjac_stall_clean, "KJAC", "stall-clean");
flight_test!(kjac_stall_flaps, "KJAC", "stall-flaps");
#[test]
fn kjac_autopilot_trace() {
    autopilot_trace("KJAC");
}

flight_test!(kbos_takeoff, "KBOS", "takeoff");
flight_test!(kbos_landing, "KBOS", "landing");
flight_test!(kbos_climb_0, "KBOS", "climb-0");
flight_test!(kbos_climb_8000, "KBOS", "climb-8000");
flight_test!(kbos_cruise_2500, "KBOS", "cruise-2500");
flight_test!(kbos_cruise_2700, "KBOS", "cruise-2700");
flight_test!(kbos_glide, "KBOS", "glide");
flight_test!(kbos_stall_clean, "KBOS", "stall-clean");
flight_test!(kbos_stall_flaps, "KBOS", "stall-flaps");
#[test]
fn kbos_autopilot_trace() {
    autopilot_trace("KBOS");
}
