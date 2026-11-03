use vfs_core::{geodesy::*, math::*, types::*};

#[test]
fn wgs84_poles_dateline_and_altitude_roundtrip() {
    for lat in [-90.0, -72.0, 0.0, 42.0, 89.9, 90.0] {
        for lon in [-180.0, -71.0, 0.0, 150.0] {
            let p = to_ecef(lat * DEG, lon * DEG, 1200.0);
            let g = from_ecef(p);
            assert!((g.lat / DEG - lat).abs() < 1e-8);
            assert!((g.altitude - 1200.0).abs() < 1e-5);
            assert!(norm(sub(to_ecef(g.lat, g.lon, g.altitude), p)) < 1e-5);
        }
    }
}
#[test]
fn gravity_and_coriolis_defining_values() {
    assert!((normal_gravity(0.0, 0.0) - 9.7803253359).abs() < 1e-10);
    assert!((normal_gravity(std::f64::consts::FRAC_PI_2, 0.0) - 9.8321849378).abs() < 1e-8);
    assert!((-2.0 * cross(EARTH_RATE, [0.0, 100.0, 0.0])[0] - 0.01458423).abs() < 1e-8);
}
#[test]
fn quaternion_frames_preserve_vectors_and_matrix_basis() {
    let q = q_euler(0.4, -0.3, 2.1);
    let v = [10.0, -3.0, 7.0];
    assert!(norm(sub(unrotate(q, rotate(q, v)), v)) < 1e-12);
    for (lat, lon) in [(0.0, 0.0), (42.0 * DEG, -71.0 * DEG), (90.0 * DEG, 150.0 * DEG)] {
        let [n, e, d] = ned_basis(lat, lon);
        let q = ned_quaternion(lat, lon).expect("finite NED frame");
        assert!(norm(sub(rotate(q, [1.0, 0.0, 0.0]), n)) < 1e-14);
        assert!(norm(sub(rotate(q, [0.0, 1.0, 0.0]), e)) < 1e-14);
        assert!(norm(sub(rotate(q, [0.0, 0.0, 1.0]), d)) < 1e-14);
    }
}
#[test]
fn scaled_hypot_avoids_overflow_underflow_and_honors_infinity() {
    assert_eq!(hypot(&[]), 0.0);
    assert_eq!(hypot(&[3.0, 4.0]), 5.0);
    assert!(hypot(&[1e308, 1e308]).is_finite());
    assert!(hypot(&[1e-300, 1e-300]) > 1e-300);
    assert_eq!(hypot(&[f64::NAN, f64::INFINITY]), f64::INFINITY);
    assert!(hypot(&[f64::NAN, 1.0]).is_nan());
}
#[test]
fn linear_algebra_handles_pivoting_and_rejects_bad_dimensions() {
    let m = [0.0, 2.0, 1.0, 1.0, -2.0, -3.0, 3.0, -1.0, 2.0];
    let rhs = mat_vec(m, [1.0, 2.0, 3.0]);
    let inv = inverse(m).expect("nonsingular");
    assert!(norm(sub(mat_vec(inv, rhs), [1.0, 2.0, 3.0])) < 1e-13);
    let a = vec![vec![0.0, 2.0, 1.0], vec![1.0, -2.0, -3.0], vec![3.0, -1.0, 2.0]];
    let x = solve(&a, &rhs).expect("pivoted solution");
    assert!(norm(sub([x[0], x[1], x[2]], [1.0, 2.0, 3.0])) < 1e-13);
    assert!(inverse([0.0; 9]).is_err());
    assert!(solve(&[vec![1.0]], &[1.0, 2.0]).is_err());
    assert!(qnormalize([0.0; 4]).is_err());
    assert!(qnormalize([f64::NAN, 0.0, 0.0, 1.0]).is_err());
}
#[test]
fn snapshots_are_plain_thread_safe_payloads() {
    fn plain<T: Send + Sync + Clone>() {}
    plain::<SimulationState>();
    plain::<SensorFrame>();
    plain::<SimulationSnapshot>();
    plain::<Controls>();
    plain::<AutopilotCommand>();
    assert_eq!(neutral_controls().throttle, 0.0);
    assert_eq!(standard_weather().qnh, 1013.25);
}
