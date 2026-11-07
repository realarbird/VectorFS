//! Review-only straight-taxi support equilibrium; no integration or M7 evaluator.
//! Adapted from the archived m7-ground-feasibility.rs (SHA-256 5980b77b...e747f1a15).
use std::sync::Arc;
use vfs_core::{geodesy::*, math::*, systems::SystemsInitialCondition, types::*};
use vfs_sim::{
    aerodynamics::evaluate_forces,
    aircraft::trainer_with_systems,
    terrain::AnalyticTerrain,
    trim::{InitialCondition, create_state_with_systems},
};

const SPEED: f64 = 5.0 * 1852.0 / 3600.0;
const ROLL: f64 = 0.018;
// Frozen in 08f176c before running this diagnostic; see m7-profile-revision.md.
const STIFFNESS: f64 = 578.61328125;

fn frame(s: &SimulationState, env: &EnvironmentSnapshot) -> [Vec3; 3] {
    let g = from_ecef(s.position);
    let up = env.terrain.sample(g.lat, g.lon).normal;
    let x = rotate(s.attitude, [1.0, 0.0, 0.0]);
    let forward = unit(sub(x, scale(up, dot(x, up))));
    [forward, unit(cross(up, forward)), up]
}

fn solve6(mut rows: [[f64; 7]; 6]) -> [f64; 6] {
    for col in 0..6 {
        let pivot = (col..6).max_by(|&a, &b| rows[a][col].abs().total_cmp(&rows[b][col].abs())).unwrap();
        rows.swap(col, pivot);
        let divisor = rows[col][col];
        assert!(divisor.abs() > 1e-12);
        for value in &mut rows[col][col..] {
            *value /= divisor;
        }
        let normalised = rows[col];
        for (index, row) in rows.iter_mut().enumerate() {
            if index != col {
                let factor = row[col];
                for j in col..7 {
                    row[j] -= factor * normalised[j];
                }
            }
        }
    }
    std::array::from_fn(|i| rows[i][6])
}

struct Balance {
    loads: Vec3,
    r: [Vec3; 3],
    force: Vec3,
    moment: Vec3,
    mass: f64,
    thrust: f64,
    rpm_residual: f64,
}

fn balance(
    s: &mut SimulationState,
    c: &Controls,
    env: &EnvironmentSnapshot,
    a: &AircraftDefinition,
) -> Balance {
    // Disable only the old suspension/contact forces in a diagnostic copy. All
    // authored mass, aero, propulsion and system data stay identical.
    let mut smooth = a.clone();
    for gear in &mut smooth.gear {
        gear.stiffness = 0.0;
        gear.damping = 0.0;
    }
    let (mut lo, mut hi) = (0.0, 3000.0);
    for _ in 0..60 {
        s.rpm = (lo + hi) * 0.5;
        if evaluate_forces(s, c, env, &smooth).unwrap().rpm_derivative > 0.0 {
            lo = s.rpm;
        } else {
            hi = s.rpm;
        }
    }
    let f = evaluate_forces(s, c, env, &smooth).unwrap();
    let axes = frame(s, env);
    let project = |v| axes.map(|axis| dot(v, axis));
    let r: [Vec3; 3] = std::array::from_fn(|i| project(rotate(s.attitude, sub(a.gear[i].position, f.cg))));
    let g = from_ecef(s.position);
    let gravity = scale(ned_basis(g.lat, g.lon)[2], f.mass * normal_gravity(g.lat, g.altitude));
    let coriolis = scale(cross(EARTH_RATE, s.velocity), -2.0 * f.mass);
    let mut force = project(add(add(rotate(s.attitude, f.force), gravity), coriolis));
    let mut moment = project(rotate(s.attitude, sub(f.moment, cross(s.omega, mat_vec(f.inertia, s.omega)))));
    let bearings: Vec3 = std::array::from_fn(|i| -0.02 * SPEED / a.gear[i].radius.powi(2));
    for i in 0..3 {
        let bearing = [bearings[i], 0.0, 0.0];
        force = add(force, bearing);
        moment = add(moment, cross(r[i], bearing));
    }
    // Six unknowns: three normals and three lateral reactions. Balance vertical,
    // roll, pitch, side and yaw, with equal main-wheel lateral reactions. The
    // straight-line longitudinal residual determines the required taxi throttle.
    let mut rows = [[0.0; 7]; 6];
    for (wheel, arm) in r.iter().enumerate() {
        for (i, reaction) in [(wheel, [-ROLL, 0.0, 1.0]), (wheel + 3, [0.0, 1.0, 0.0])] {
            let m = cross(*arm, reaction);
            for (row, value) in [reaction[2], m[0], m[1], reaction[1], m[2]].into_iter().enumerate() {
                rows[row][i] = value;
            }
        }
    }
    rows[5][4] = 1.0;
    rows[5][5] = -1.0;
    for (i, value) in [-force[2], -moment[0], -moment[1], -force[1], -moment[2]].into_iter().enumerate() {
        rows[i][6] = value;
    }
    let reactions = solve6(rows);
    let loads = [reactions[0], reactions[1], reactions[2]];
    for i in 0..3 {
        let reaction = [-ROLL * loads[i], reactions[i + 3], loads[i]];
        force = add(force, reaction);
        moment = add(moment, cross(r[i], reaction));
    }
    Balance { loads, r, force, moment, mass: f.mass, thrust: f.thrust, rpm_residual: f.rpm_derivative }
}

fn main() {
    let a = trainer_with_systems();
    let env = EnvironmentSnapshot {
        terrain: Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
        weather: Weather::default(),
        utc: 1793545200000.0,
        turbulence_seed: 172,
    };
    let ic = InitialCondition {
        lat: 40.0 * DEG,
        lon: -75.0 * DEG,
        altitude_msl: 1.32,
        airspeed: 0.0,
        ..Default::default()
    };
    let (mut s, mut c) =
        create_state_with_systems(&a, &env, &ic, 0.0, SystemsInitialCondition::Running).unwrap();
    for iteration in 0..12 {
        let [forward, side, up] = frame(&s, &env);
        s.velocity = scale(forward, SPEED);
        s.omega = unrotate(s.attitude, EARTH_RATE);
        s.wheels = std::array::from_fn(|i| SPEED / a.gear[i].radius);
        let (mut lo, mut hi) = (0.0, 1.0);
        assert!(balance(&mut s, &c, &env, &a).force[0] < 0.0);
        for _ in 0..60 {
            c.throttle = (lo + hi) * 0.5;
            if balance(&mut s, &c, &env, &a).force[0] < 0.0 {
                lo = c.throttle;
            } else {
                hi = c.throttle;
            }
        }
        let b = balance(&mut s, &c, &env, &a);
        assert!(norm(b.force) < 1e-7 && norm(b.moment) < 1e-7);
        let actual = evaluate_forces(&s, &c, &env, &a).unwrap().gear_loads;
        let delta_load: Vec3 = std::array::from_fn(|i| (b.loads[i] - actual[i]) / a.gear[i].stiffness);
        let r = b.r;
        let matrix = [-1.0, -r[0][1], r[0][0], -1.0, -r[1][1], r[1][0], -1.0, -r[2][1], r[2][0]];
        let correction = mat_vec(inverse(matrix).unwrap(), delta_load);
        if iteration == 11 {
            // Closed-throttle bracket probes can straddle the legacy idle
            // floor's discontinuity; the final nonzero-throttle root must be
            // a genuine shaft equilibrium, not that discontinuity.
            assert!(b.rpm_residual.abs() < 1e-8);
            assert!(hypot(&delta_load) < 1e-7, "support pose did not converge");
            for (i, gear) in a.gear.iter().enumerate() {
                assert!(b.loads[i] > 0.0 && b.loads[i] / gear.stiffness < gear.max_travel);
            }
            let wheelbase = r[0][0] - (r[1][0] + r[2][0]) * 0.5;
            let g = from_ecef(s.position);
            let gravity = normal_gravity(g.lat, g.altitude);
            let coefficient = 0.08 * b.loads[0] * SPEED.powi(2) / (gravity * wheelbase);
            let (mut lower, mut upper) = (0.0, 10.0 * DEG);
            for _ in 0..60 {
                let theta = (lower + upper) * 0.5;
                if STIFFNESS * (10.0 * DEG - theta) > coefficient * theta.tan() {
                    lower = theta;
                } else {
                    upper = theta;
                }
            }
            let theta = (lower + upper) * 0.5;
            let radius = wheelbase / theta.tan();
            println!(
                "{}",
                serde_json::json!({
                    "profile_frozen_at": "08f176c", "kind": "straight-taxi static support and quasi-static steering estimate",
                    "speed_mps": SPEED, "fuel_kg": s.fuel, "mass_kg": b.mass, "throttle": c.throttle,
                    "rpm": s.rpm, "thrust_n": b.thrust, "normal_loads_n": b.loads,
                    "normal_support_error_m": hypot(&delta_load), "force_residual_n": norm(b.force),
                    "moment_residual_nm": norm(b.moment), "wheelbase_m": wheelbase,
                "rpm_residual_per_s": b.rpm_residual,
                    "nose_load_fraction": b.loads[0] / b.loads.iter().sum::<f64>(),
                    "aligning_coefficient_nm": coefficient, "frozen_stiffness_nm_per_rad": STIFFNESS,
                "quasistatic_wheel_angle_deg": theta / DEG, "quasistatic_main_axle_radius_m": radius,
                "quasistatic_cg_radius_m": hypot(&[radius, (r[1][0] + r[2][0]) * 0.5]),
                    "aligning_torque_nm": coefficient * theta.tan(),
                    "limits": "No M7 evaluator, integration, trajectory, shimmy or handling pass; compliant support uses the legacy aircraft and approved rolling coefficient."
                })
            );
            break;
        }
        let rotation = add(scale(forward, correction[1]), scale(side, correction[2]));
        let angle = norm(rotation);
        let q = if angle < 1e-15 {
            [1.0, 0.0, 0.0, 0.0]
        } else {
            let v = scale(rotation, (angle * 0.5).sin() / angle);
            [(angle * 0.5).cos(), v[0], v[1], v[2]]
        };
        s.position = add(s.position, scale(up, correction[0]));
        s.attitude = qnormalize(qmul(q, s.attitude)).unwrap();
        c.throttle = 0.0;
    }
}
