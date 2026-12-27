use flate2::read::GzDecoder;
use serde_json::Value;
use std::{fs, io::Read, path::Path, sync::Arc};
use vfs_core::math::{hypot, norm, sub};
use vfs_sim::{
    dynamics::{PHYSICS_DT, advance, derivatives, pack},
    terrain::AnalyticTerrain,
    types::*,
};

fn decoded(value: Value) -> Value {
    match value {
        Value::String(s) if s.len() == 16 && s.bytes().all(|c| c.is_ascii_hexdigit()) => {
            let n = f64::from_bits(u64::from_str_radix(&s, 16).expect("hex bits"));
            serde_json::Number::from_f64(n).map(Value::Number).expect("finite physics channel")
        }
        Value::Array(a) => Value::Array(a.into_iter().map(decoded).collect()),
        Value::Object(m) => Value::Object(m.into_iter().map(|(k, v)| (k, decoded(v))).collect()),
        other => other,
    }
}
fn read_rows(path: &Path) -> Vec<Value> {
    let data = fs::read(path).expect("committed golden archive");
    let mut text = String::new();
    GzDecoder::new(data.as_slice()).read_to_string(&mut text).expect("valid gzip");
    text.lines().map(|line| serde_json::from_str(line).expect("JSON row")).collect()
}

/// Optional external diagnostics for before/after native compatibility checks. This never rewrites
/// a frozen fixture or changes a comparison tolerance. Each row includes every legacy state bit.
struct LegacyBitWriter(std::io::BufWriter<std::fs::File>);
impl Drop for LegacyBitWriter {
    fn drop(&mut self) {
        use std::io::Write as _;
        self.0.flush().expect("flush legacy bit diagnostics");
    }
}
thread_local! {
    static LEGACY_BIT_WRITER: std::cell::RefCell<Option<LegacyBitWriter>> = const {
        std::cell::RefCell::new(None)
    };
}
fn trace_legacy_bits(id: &str, state: &SimulationState) {
    let Some(dir) = std::env::var_os("VFS_GOLDEN_BITS_OUT") else { return };
    use sha2::{Digest, Sha256};
    use std::fmt::Write as _;
    use std::io::Write as _;
    LEGACY_BIT_WRITER.with(|writer| {
        let mut writer = writer.borrow_mut();
        if writer.is_none() {
            let dir = std::path::PathBuf::from(dir);
            fs::create_dir_all(&dir).expect("legacy bit diagnostics directory");
            let thread = std::thread::current();
            let name = format!("{:x}.txt", Sha256::digest(thread.name().unwrap_or("golden").as_bytes()));
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join(name))
                .expect("legacy bit diagnostics file");
            *writer = Some(LegacyBitWriter(std::io::BufWriter::new(file)));
        }
        let mut row = id.to_owned();
        for word in pack(state).iter().map(|x| x.to_bits()).chain([
            state.time.to_bits(),
            u64::from(state.rng),
            u64::from(state.contact_mode),
            u64::from(state.crashed),
        ]) {
            write!(&mut row, " {word:016x}").unwrap();
        }
        row.push('\n');
        writer.as_mut().unwrap().0.write_all(row.as_bytes()).expect("legacy bit diagnostics row");
    });
}
fn state_close(id: &str, got: &SimulationState, want: &SimulationState, profile: &Value) {
    trace_legacy_bits(id, got);
    let limit = |key: &str| profile[key].as_f64().expect("frozen tolerance");
    assert!(norm(sub(got.position, want.position)) <= limit("positionNorm"), "{id} position");
    assert!(norm(sub(got.velocity, want.velocity)) <= limit("velocityNorm"), "{id} velocity");
    assert!(norm(sub(got.omega, want.omega)) <= limit("omegaNorm"), "{id} omega");
    let sign = if got.attitude.iter().zip(want.attitude).map(|(a, b)| a * b).sum::<f64>() < 0.0 {
        -1.0
    } else {
        1.0
    };
    let diff: [f64; 4] = std::array::from_fn(|i| got.attitude[i] * sign - want.attitude[i]);
    let sum: [f64; 4] = std::array::from_fn(|i| got.attitude[i] * sign + want.attitude[i]);
    assert!(4.0 * libm::atan2(hypot(&diff), hypot(&sum)) <= limit("attitudeRotation"), "{id} attitude");
    for (key, got, want) in [("fuel", got.fuel, want.fuel), ("rpm", got.rpm, want.rpm)] {
        assert!((got - want).abs() <= limit(key), "{id} {key}");
    }
    for (key, got, want) in [
        ("surfaces", got.surfaces.as_slice(), want.surfaces.as_slice()),
        ("wheels", got.wheels.as_slice(), want.wheels.as_slice()),
        ("friction", got.friction.as_slice(), want.friction.as_slice()),
    ] {
        for (i, (a, b)) in got.iter().zip(want).enumerate() {
            assert!((a - b).abs() <= limit(key), "{id} {key}[{i}] {a} vs {b}");
        }
    }
    assert_eq!(got.contact_mode, want.contact_mode, "{id} contact mode");
    assert_eq!(got.crashed, want.crashed, "{id} crashed");
    assert_eq!(got.rng, want.rng, "{id} rng");
}
#[test]
fn analytic_derivatives_and_accepted_steps_match_frozen_typescript() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let tolerances: Value =
        serde_json::from_slice(&fs::read(root.join("tolerances.json")).expect("frozen tolerances"))
            .expect("tolerance JSON");
    let rows = read_rows(&root.join("cases/analytic-derivatives.jsonl.gz"));
    let mut vectors = 0;
    let mut exact = 0;
    let mut total = 0;
    let mut force_diagnostics = ForceDiagnostics::default();
    for row in rows.into_iter().filter(|r| r["kind"] == "derivative") {
        let row = decoded(row);
        let id = row["id"].as_str().expect("case id");
        let s: SimulationState = serde_json::from_value(row["state"].clone()).expect("state");
        let c: Controls = serde_json::from_value(row["controls"].clone()).expect("controls");
        let a: AircraftDefinition = serde_json::from_value(row["aircraft"].clone()).expect("definition");
        let e = &row["environment"];
        let t = &e["terrain"];
        let number = |key: &str| t[key].as_f64().expect("analytic parameter");
        let env = EnvironmentSnapshot {
            terrain: Arc::new(AnalyticTerrain::sloped(
                number("latitude"),
                number("longitude"),
                number("elevation"),
                number("slopeNorth"),
                number("slopeEast"),
            )),
            weather: serde_json::from_value(e["weather"].clone()).expect("weather"),
            utc: e["utc"].as_f64().expect("utc"),
            turbulence_seed: e["turbulenceSeed"].as_u64().expect("seed") as u32,
        };
        force_diagnostics.observe(
            &vfs_sim::aerodynamics::evaluate_forces(&s, &c, &env, &a).expect("forces"),
            &row["force"],
        );
        let actual = derivatives(&s, &c, &env, &a).expect("finite derivatives");
        let expected: Vec<f64> = serde_json::from_value(row["derivative"].clone()).expect("derivatives");
        assert_eq!(actual.len(), expected.len());
        for (i, (got, want)) in actual.iter().zip(&expected).enumerate() {
            total += 1;
            if got.to_bits() == want.to_bits() {
                exact += 1;
            }
            let channel = match i {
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
            let atol = tolerances["derivative"]["absolute"][channel].as_f64().expect("atol");
            let rtol = tolerances["derivative"]["relative"].as_f64().expect("rtol");
            let error = (got - want).abs();
            let allowed = atol + rtol * libm::fmax(got.abs(), want.abs());
            assert!(
                got.is_finite() && error <= allowed,
                "{id} derivative[{i}] {channel}: {got:.17e} vs {want:.17e}; error {error:.3e}, limit {allowed:.3e}"
            );
        }
        let next = advance(&s, &c, &env, &a, PHYSICS_DT).expect("accepted step");
        let expected: SimulationState = serde_json::from_value(row["next"].clone()).expect("next state");
        let mode = if next.contact_mode || id.starts_with("post-stall") { "contact" } else { "smooth" };
        state_close(id, &next, &expected, &tolerances["trajectory"][mode]);
        assert!(pack(&next).iter().all(|v| v.is_finite()));
        vectors += 1;
    }
    force_diagnostics.report("analytic derivative vectors");
    assert_eq!(vectors, 240);
    println!("{vectors} analytic derivative/step vectors: {exact}/{total} derivative channels bit-exact");
}

fn analytic_env(e: &Value) -> EnvironmentSnapshot {
    let t = &e["terrain"];
    let n = |key: &str| t[key].as_f64().expect("analytic parameter");
    EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::sloped(
            n("latitude"),
            n("longitude"),
            n("elevation"),
            n("slopeNorth"),
            n("slopeEast"),
        )),
        weather: serde_json::from_value(e["weather"].clone()).expect("weather"),
        utc: e["utc"].as_f64().expect("UTC"),
        turbulence_seed: e["turbulenceSeed"].as_u64().expect("seed") as u32,
    }
}
fn scalar_close(id: &str, channel: &str, got: f64, want: f64, limit: f64) {
    assert!(
        got.is_finite() && want.is_finite() && (got - want).abs() <= limit,
        "{id} {channel}: {got:.17e} vs {want:.17e}, error {:.3e}, limit {limit:.3e}",
        (got - want).abs()
    );
}
fn sensor_close(id: &str, got: &SensorFrame, want: &Value, tol: &Value, profile: &Value) {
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
                scalar_close(
                    id,
                    field,
                    value[field].as_f64().expect("angle"),
                    expected[field].as_f64().expect("angle"),
                    tol["sensors"]["locationRadians"].as_f64().expect("limit"),
                );
            }
            scalar_close(
                id,
                "location.altitude",
                value["altitude"].as_f64().expect("altitude"),
                expected["altitude"].as_f64().expect("altitude"),
                profile["positionNorm"].as_f64().expect("limit"),
            );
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
            scalar_close(id, key, got, want, limit);
        } else if key == "gearLoads" {
            for (i, v) in value.as_array().expect("gear loads").iter().enumerate() {
                scalar_close(
                    id,
                    &format!("gearLoads[{i}]"),
                    v.as_f64().expect("load"),
                    expected[i].as_f64().expect("expected load"),
                    profile["gearLoads"].as_f64().expect("limit"),
                );
            }
        } else {
            assert_eq!(value, expected, "{id} sensor {key}");
        }
    }
}
fn advance_to(
    tick: &mut u64,
    target: u64,
    state: &mut SimulationState,
    controls: &Controls,
    env: &EnvironmentSnapshot,
    aircraft: &AircraftDefinition,
    dt: f64,
) {
    assert!(target >= *tick, "golden rows must be ordered");
    while *tick < target {
        *state = advance(state, controls, env, aircraft, dt).expect("finite trace step");
        *tick += 1;
    }
}
fn analytic_trace(name: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let tol: Value =
        serde_json::from_slice(&fs::read(root.join("tolerances.json")).expect("tolerances")).expect("JSON");
    let rows = read_rows(&root.join(format!("cases/analytic-{name}.jsonl.gz")));
    let profile = &tol["trajectory"][rows[0]["profile"].as_str().expect("profile")];
    let initial = decoded(rows.iter().find(|r| r["kind"] == "initial").expect("initial").clone());
    let mut state: SimulationState = serde_json::from_value(initial["state"].clone()).expect("state");
    let mut controls: Controls = serde_json::from_value(initial["controls"].clone()).expect("controls");
    let aircraft: AircraftDefinition = serde_json::from_value(initial["aircraft"].clone()).expect("aircraft");
    let mut env = analytic_env(&initial["environment"]);
    let dt = 1.0 / initial["stepHz"].as_f64().expect("step rate");
    let mut tick = 0;
    let mut checks = 0;
    let mut exact = 0;
    let mut channels = 0;
    for row in
        rows.iter().skip(1).filter(|r| r["kind"] == "input" || r["kind"] == "step" || r["kind"] == "final")
    {
        let row = decoded(row.clone());
        let target = row["tick"].as_u64().expect("tick");
        advance_to(&mut tick, target, &mut state, &controls, &env, &aircraft, dt);
        if row["kind"] == "input" {
            controls = serde_json::from_value(row["controls"].clone()).expect("controls");
            env.weather = serde_json::from_value(row["environment"]["weather"].clone()).expect("weather");
        } else {
            let want: SimulationState = serde_json::from_value(row["state"].clone()).expect("expected state");
            let id = format!("{name} tick {tick}");
            state_close(&id, &state, &want, profile);
            scalar_close(
                &id,
                "time",
                state.time,
                want.time,
                tol["sensors"]["time"].as_f64().expect("time limit"),
            );
            scalar_close(
                &id,
                "quaternion norm",
                hypot(&state.attitude),
                1.0,
                tol["quaternion"]["norm"].as_f64().expect("norm limit"),
            );
            for (a, b) in pack(&state).iter().zip(pack(&want)) {
                channels += 1;
                if a.to_bits() == b.to_bits() {
                    exact += 1;
                }
            }
            if row.get("sensors").is_some() {
                sensor_close(
                    &id,
                    &vfs_sim::sensors::read_sensors(&state, &controls, &env, &aircraft).expect("sensors"),
                    &row["sensors"],
                    &tol,
                    profile,
                );
            }
            checks += 1;
        }
    }
    assert_eq!(tick, rows[0]["ticks"].as_u64().expect("duration"));
    println!(
        "{name}: full trace {tick} ticks, {checks} checkpoints, {exact}/{channels} state channels exact; no truncation"
    );
}
macro_rules! trace_test {
    ($test:ident,$name:literal) => {
        #[test]
        fn $test() {
            analytic_trace($name);
        }
    };
}
trace_test!(analytic_takeoff_trace, "takeoff");
trace_test!(analytic_landing_trace, "landing");
trace_test!(analytic_sea_level_climb_trace, "climb-0");
trace_test!(analytic_high_altitude_climb_trace, "climb-8000");
trace_test!(analytic_cruise_2500_trace, "cruise-2500");
trace_test!(analytic_cruise_2700_trace, "cruise-2700");
trace_test!(analytic_glide_trace, "glide");
trace_test!(analytic_clean_stall_trace, "stall-clean");
trace_test!(analytic_flapped_stall_trace, "stall-flaps");
#[test]
fn analytic_autopilot_trace() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let tol: Value =
        serde_json::from_slice(&fs::read(root.join("tolerances.json")).expect("tolerances")).expect("JSON");
    let rows = read_rows(&root.join("cases/analytic-autopilot.jsonl.gz"));
    let profile = &tol["trajectory"]["smooth"];
    let initial = decoded(rows.iter().find(|r| r["kind"] == "initial").expect("initial").clone());
    let state: SimulationState = serde_json::from_value(initial["state"].clone()).expect("state");
    let controls: Controls = serde_json::from_value(initial["controls"].clone()).expect("controls");
    let aircraft: AircraftDefinition = serde_json::from_value(initial["aircraft"].clone()).expect("aircraft");
    let mut engine = vfs_sim::engine::SimulationEngine::from_state(
        analytic_env(&initial["environment"]),
        state,
        controls,
        aircraft,
    )
    .expect("engine");
    engine.ap = serde_json::from_value(initial["autopilot"].clone()).expect("AP");
    engine.paused = false;
    let mut last = None;
    let mut checks = 0;
    for row in rows.iter().skip(1).filter(|r| r["kind"] == "input" || r["kind"] == "step") {
        let row = decoded(row.clone());
        if row["kind"] == "input" {
            assert_eq!(u64::from(engine.ticks()), row["tick"].as_u64().expect("tick"));
            engine
                .set_controls(serde_json::from_value(row["controls"].clone()).expect("controls"))
                .expect("valid controls");
            engine.ap = serde_json::from_value(row["autopilot"].clone()).expect("AP");
            last = Some(engine.step().expect("engine step"));
        } else {
            let got = last.as_ref().expect("stepped");
            let want: SimulationSnapshot = serde_json::from_value(row["snapshot"].clone()).expect("snapshot");
            let id = format!("AP tick {}", engine.ticks());
            state_close(&id, &got.state, &want.state, profile);
            sensor_close(&id, &got.sensors, &row["snapshot"]["sensors"], &tol, profile);
            let controls = serde_json::to_value(got.controls).expect("controls");
            for (key, value) in controls.as_object().expect("controls") {
                scalar_close(
                    &id,
                    key,
                    value.as_f64().expect("control"),
                    row["snapshot"]["controls"][key].as_f64().expect("control"),
                    profile["computedControls"].as_f64().expect("limit"),
                );
            }
            assert_eq!(got.autopilot, want.autopilot, "{id} AP command");
            assert_eq!(got.paused, want.paused, "{id} pause");
            assert_eq!(got.sequence, want.sequence, "{id} sequence");
            checks += 1;
        }
    }
    assert_eq!(engine.ticks(), 12000);
    println!("autopilot: 12000 ticks, {checks} checkpoints, full trace; no truncation");
}

#[derive(Default)]
struct ForceDiagnostics {
    exact: usize,
    total: usize,
    force_max: f64,
    moment_max: f64,
}
impl ForceDiagnostics {
    fn observe(&mut self, got: &ForceResult, want: &Value) {
        let actual = serde_json::to_value(got).expect("force value");
        fn visit(stats: &mut ForceDiagnostics, path: &str, got: &Value, want: &Value) {
            match got {
                Value::Number(n) => {
                    let got = n.as_f64().expect("force scalar");
                    let want = want.as_f64().expect("expected force scalar");
                    stats.total += 1;
                    if got.to_bits() == want.to_bits() {
                        stats.exact += 1;
                    }
                    if path.starts_with("force[") {
                        stats.force_max = stats.force_max.max((got - want).abs());
                    }
                    if path.starts_with("moment[") {
                        stats.moment_max = stats.moment_max.max((got - want).abs());
                    }
                }
                Value::Array(a) => {
                    let b = want.as_array().expect("expected array");
                    assert_eq!(a.len(), b.len(), "force channel shape {path}");
                    for (i, (x, y)) in a.iter().zip(b).enumerate() {
                        visit(stats, &format!("{path}[{i}]"), x, y);
                    }
                }
                Value::Object(a) => {
                    let b = want.as_object().expect("expected object");
                    assert_eq!(
                        a.keys().collect::<Vec<_>>(),
                        b.keys().collect::<Vec<_>>(),
                        "force channel names {path}"
                    );
                    for (k, v) in a {
                        visit(stats, k, v, &b[k]);
                    }
                }
                _ => assert_eq!(got, want, "force channel {path}"),
            }
        }
        visit(self, "", &actual, want);
    }
    fn report(&self, name: &str) {
        println!(
            "{name} force diagnostics (not an acceptance gate): {}/{} channels bit-exact; max component |delta F|={:.3e}N, |delta M|={:.3e}Nm",
            self.exact, self.total, self.force_max, self.moment_max
        );
    }
}
#[test]
fn source_trim_initialization_matches_frozen_autopilot_start() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let rows = read_rows(&root.join("cases/analytic-autopilot.jsonl.gz"));
    let initial = decoded(rows.iter().find(|r| r["kind"] == "initial").expect("initial").clone());
    let expected: SimulationState = serde_json::from_value(initial["state"].clone()).expect("state");
    let aircraft: AircraftDefinition = serde_json::from_value(initial["aircraft"].clone()).expect("aircraft");
    let p = vfs_sim::trim::InitialCondition {
        lat: 40.0 * vfs_core::DEG,
        lon: -75.0 * vfs_core::DEG,
        altitude_msl: 1000.0,
        heading: 0.0,
        airspeed: 100.0 * vfs_core::KNOT,
        ..Default::default()
    };
    let engine = vfs_sim::engine::SimulationEngine::new(analytic_env(&initial["environment"]), &p, aircraft)
        .expect("trim constructor");
    let tol: Value =
        serde_json::from_slice(&fs::read(root.join("tolerances.json")).expect("tolerances")).expect("JSON");
    state_close("trim", &engine.state, &expected, &tol["trajectory"]["smooth"]);
    let actual = serde_json::to_value(engine.controls).expect("controls");
    for (key, value) in actual.as_object().expect("controls") {
        scalar_close(
            "trim",
            key,
            value.as_f64().expect("control"),
            initial["controls"][key].as_f64().expect("control"),
            tol["trajectory"]["smooth"]["computedControls"].as_f64().expect("control tolerance"),
        );
    }
    assert!(engine.paused);
}
#[test]
fn input_validation_pid_and_rk4_match_source_cases() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let rows = read_rows(&root.join("cases/math-and-validation.jsonl.gz"));
    let mut count = 0;
    for row in &rows {
        let n = |key: &str| {
            f64::from_bits(u64::from_str_radix(row["input"][key].as_str().expect("bits"), 16).expect("bits"))
        };
        let result = match row["operation"].as_str() {
            Some("controls") if row["kind"] == "validation" => {
                let c = Controls {
                    elevator: n("elevator"),
                    aileron: n("aileron"),
                    rudder: n("rudder"),
                    throttle: n("throttle"),
                    trim: n("trim"),
                    flaps: n("flaps"),
                    brake_left: n("brakeLeft"),
                    brake_right: n("brakeRight"),
                    systems: None,
                };
                vfs_sim::validation::checked_controls(&c).map(|v| serde_json::to_value(v).expect("controls"))
            }
            Some("weather") if row["kind"] == "validation" => {
                let w = Weather {
                    wind_direction: n("windDirection"),
                    wind_speed: n("windSpeed"),
                    gust: n("gust"),
                    turbulence: n("turbulence"),
                    temperature_delta: n("temperatureDelta"),
                    qnh: n("qnh"),
                    visibility: n("visibility"),
                    cloud_base: n("cloudBase"),
                    cloud_coverage: n("cloudCoverage"),
                };
                vfs_sim::validation::checked_weather(&w).map(|v| serde_json::to_value(v).expect("weather"))
            }
            Some("autopilot") if row["kind"] == "validation" => {
                let a = AutopilotCommand {
                    enabled: row["input"]["enabled"].as_bool().expect("bool"),
                    heading_hold: row["input"]["headingHold"].as_bool().expect("bool"),
                    vertical_mode: serde_json::from_value(row["input"]["verticalMode"].clone())
                        .expect("vertical mode"),
                    throttle_hold: row["input"]["throttleHold"].as_bool().expect("bool"),
                    heading: n("heading"),
                    altitude: n("altitude"),
                    vertical_speed: n("verticalSpeed"),
                    airspeed: n("airspeed"),
                    guide: None,
                };
                vfs_sim::validation::checked_autopilot(&a).map(|v| serde_json::to_value(v).expect("AP"))
            }
            _ => continue,
        };
        assert_eq!(
            result.is_ok(),
            row["result"]["accepted"].as_bool().expect("accepted"),
            "{} field {} input {}",
            row["operation"],
            row["field"],
            row["input"]
        );
        if let Ok(value) = result {
            assert_eq!(value, decoded(row["result"]["value"].clone()), "normalized result");
        }
        count += 1;
    }
    assert_eq!(count, 126);
    let pid = decoded(rows.iter().find(|r| r["kind"] == "pid").expect("PID").clone());
    let mut actual = vfs_sim::autopilot::PID::new(5.0, 2.0, 0.0, 1.0);
    for _ in 0..1200 {
        actual.update(10.0, PHYSICS_DT);
    }
    assert_eq!(actual.integral.to_bits(), pid["integral"].as_f64().expect("integral").to_bits());
    assert_eq!(
        actual.update(-0.05, PHYSICS_DT).to_bits(),
        pid["reversal"].as_f64().expect("reversal").to_bits()
    );
    let rk = decoded(rows.iter().find(|r| r["kind"] == "rk4").expect("RK4").clone());
    let mut stages = Vec::new();
    let out = vfs_sim::integrator::rk4(&[1.0], 0.0, 0.1, |time, x| {
        stages.push((time, *x));
        Ok(*x)
    })
    .expect("RK4");
    for ((time, x), expected) in stages.iter().zip(rk["stages"].as_array().expect("stages")) {
        assert_eq!(time.to_bits(), expected["time"].as_f64().expect("time").to_bits());
        assert_eq!(x[0].to_bits(), expected["state"][0].as_f64().expect("stage").to_bits());
    }
    assert_eq!(out[0].to_bits(), rk["output"][0].as_f64().expect("output").to_bits());
}
