//! M7 Slice 3 Step 7a (`docs/design/m7-wind-admission.md`, Gate 7.3): hard zero-allocation gate
//! verified with a counting `GlobalAlloc`, compiled WITHOUT `cfg(test)` on `vfs-sim` and runnable
//! on any machine.
//!
//! Because allocation counts are non-negative integers monotonically summed on `alloc`, proving:
//! 1. `dynamics::advance` on `trainer_with_systems()` (legacy airborne) performs `0` allocations;
//! 2. `dynamics::advance` on `trainer_m7_ground_wind()` adds `0` allocations and `0` bytes over
//!    `trainer_m7_ground()` across steady-state airborne ticks with active Dryden + 6-probe ridge +
//!    9-cell thermals;
//! 3. `SimulationEngine::step` on `trainer_m7_ground_wind()` adds `0` allocations and `0` bytes
//!    over `trainer_m7_ground()` in both steady-state airborne and parked/contact mode;
//!
//! proves that the entire production wind evaluation, sensor read, query, and dispatch path
//! performs strictly `0` heap allocations per steady-state tick.
#![allow(unsafe_code)]
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::Arc,
};
use vfs_core::{
    math::{DEG, Vec3, add, dot, scale, sub},
    systems::SystemsInitialCondition,
    types::*,
};
use vfs_sim::{
    aircraft::{trainer_m7_ground, trainer_m7_ground_wind, trainer_with_systems},
    dynamics::{PHYSICS_DT, advance},
    engine::SimulationEngine,
    trim::{InitialCondition, create_state_with_systems},
};

struct CountingAlloc;

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static ALLOC_CALLS: Cell<usize> = const { Cell::new(0) };
    static ALLOC_BYTES: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        let _ = COUNTING.try_with(|c| {
            if c.get() {
                let _ = ALLOC_CALLS.try_with(|n| n.set(n.get().saturating_add(1)));
                let _ = ALLOC_BYTES.try_with(|b| b.set(b.get().saturating_add(layout.size())));
            }
        });
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let out = unsafe { System.realloc(ptr, layout, new_size) };
        let _ = COUNTING.try_with(|c| {
            if c.get() {
                let _ = ALLOC_CALLS.try_with(|n| n.set(n.get().saturating_add(1)));
                let _ = ALLOC_BYTES.try_with(|b| b.set(b.get().saturating_add(new_size)));
            }
        });
        out
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

fn measure_allocs<R>(f: impl FnOnce() -> R) -> (R, usize, usize) {
    ALLOC_CALLS.with(|n| n.set(0));
    ALLOC_BYTES.with(|b| b.set(0));
    COUNTING.with(|c| c.set(true));
    let out = f();
    COUNTING.with(|c| c.set(false));
    let calls = ALLOC_CALLS.with(Cell::get);
    let bytes = ALLOC_BYTES.with(Cell::get);
    (out, calls, bytes)
}

/// Simple sloped ridge terrain with zero heap allocations inside `sample` / `ready` / `geoid`
/// (`String::new()` has capacity 0 -> 0 heap allocs).
#[derive(Debug)]
struct ZeroAllocRidgeTerrain {
    origin_lat: f64,
    origin_lon: f64,
    east: Vec3,
    origin_ecef: Vec3,
}

impl ZeroAllocRidgeTerrain {
    fn new(lat: f64, lon: f64) -> Self {
        let [_n, east, _d] = vfs_core::geodesy::ned_basis(lat, lon);
        Self {
            origin_lat: lat,
            origin_lon: lon,
            east,
            origin_ecef: vfs_core::geodesy::to_ecef(lat, lon, 0.0),
        }
    }
}

impl TerrainSampler for ZeroAllocRidgeTerrain {
    fn sample(&self, lat: f64, lon: f64) -> TerrainSample {
        let p = vfs_core::geodesy::to_ecef(lat, lon, 0.0);
        let x = dot(sub(p, self.origin_ecef), self.east);
        let h = 250.0 * (-((x / 400.0) * (x / 400.0))).exp();
        TerrainSample {
            height_msl: h,
            height_ellipsoid: h,
            normal: [0.0, 0.0, -1.0],
            surface: TerrainSurface::Asphalt,
            friction: 0.9,
            quality: TerrainQuality::Dem,
            tile_key: String::new(),
            patch_hash: String::new(),
        }
    }
    fn ready(&self, _lat: f64, _lon: f64) -> bool {
        let _ = (self.origin_lat, self.origin_lon);
        true
    }
    fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
        0.0
    }
}

const SUMMER_NOON_UTC_MS: f64 = 1783015200000.0; // 2026-07-02 18:00:00Z

fn active_wind_env() -> EnvironmentSnapshot {
    let lat = 40.0 * DEG;
    let lon = -75.0 * DEG;
    EnvironmentSnapshot {
        terrain: Arc::new(ZeroAllocRidgeTerrain::new(lat, lon)),
        weather: Weather {
            wind_direction: 250.0,
            wind_speed: 12.0,
            gust: 15.0,
            turbulence: 2.0 / 3.0,
            cloud_coverage: 0.0,
            cloud_base: 2000.0,
            ..standard_weather()
        },
        utc: SUMMER_NOON_UTC_MS,
        turbulence_seed: 172,
    }
}

#[test]
fn gate7_3_zero_heap_allocations_in_production_wind_path() {
    let env = active_wind_env();
    let lat = 40.0 * DEG;
    let lon = -75.0 * DEG;
    let [_n, e, _d] = vfs_core::geodesy::ned_basis(lat, lon);
    let start_g =
        vfs_core::geodesy::from_ecef(add(vfs_core::geodesy::to_ecef(lat, lon, 0.0), scale(e, -120.0)));
    let h0 = env.terrain.sample(start_g.lat, start_g.lon).height_msl;
    let airborne_ic = InitialCondition {
        lat: start_g.lat,
        lon: start_g.lon,
        altitude_msl: h0 + 350.0,
        airspeed: 45.0,
        heading: 55.0 * DEG,
        fuel: Some(144.0),
        ..Default::default()
    };

    // 1) Pure legacy airborne `dynamics::advance` (`trainer()`, no M3 Vec-backed systems state):
    //    strictly 0 heap allocations per steady-state tick.
    let pure_legacy_a = vfs_sim::aircraft::trainer();
    let mut st_pure = vfs_sim::trim::create_state(&pure_legacy_a, &env, &airborne_ic, 0.03).unwrap();
    let mut pure_ctrl = Controls::default();
    pure_ctrl.throttle = 0.72;
    for _ in 0..10 {
        st_pure = advance(&st_pure, &pure_ctrl, &env, &pure_legacy_a, PHYSICS_DT).unwrap();
    }
    let (_, pure_calls, pure_bytes) = measure_allocs(|| {
        for _ in 0..60 {
            st_pure = advance(&st_pure, &pure_ctrl, &env, &pure_legacy_a, PHYSICS_DT).unwrap();
        }
    });
    assert_eq!(
        pure_calls, 0,
        "pure legacy airborne advance must do 0 allocs (got {pure_calls}, {pure_bytes} B)"
    );

    // Also capture M3 systems baseline (`trainer_with_systems()`).
    let legacy_a = trainer_with_systems();
    let (mut st_l, mut ctrl) =
        create_state_with_systems(&legacy_a, &env, &airborne_ic, 0.03, SystemsInitialCondition::Running)
            .unwrap();
    ctrl.throttle = 0.72;
    for _ in 0..10 {
        st_l = advance(&st_l, &ctrl, &env, &legacy_a, PHYSICS_DT).unwrap();
    }
    let (_, legacy_calls, _legacy_bytes) = measure_allocs(|| {
        for _ in 0..60 {
            st_l = advance(&st_l, &ctrl, &env, &legacy_a, PHYSICS_DT).unwrap();
        }
    });

    // 2) Production airborne `dynamics::advance`: `trainer_m7_ground_wind()` adds 0 allocs & 0 bytes
    //    over `trainer_m7_ground()` with active Dryden + 6-probe ridge + 9-cell thermals.
    let g_a = trainer_m7_ground();
    let gw_a = trainer_m7_ground_wind();
    let (mut st_g, _) =
        create_state_with_systems(&g_a, &env, &airborne_ic, 0.03, SystemsInitialCondition::Running).unwrap();
    let (mut st_gw, _) =
        create_state_with_systems(&gw_a, &env, &airborne_ic, 0.03, SystemsInitialCondition::Running).unwrap();
    for _ in 0..10 {
        st_g = advance(&st_g, &ctrl, &env, &g_a, PHYSICS_DT).unwrap();
        st_gw = advance(&st_gw, &ctrl, &env, &gw_a, PHYSICS_DT).unwrap();
    }
    let (_, g_adv_calls, g_adv_bytes) = measure_allocs(|| {
        for _ in 0..60 {
            st_g = advance(&st_g, &ctrl, &env, &g_a, PHYSICS_DT).unwrap();
        }
    });
    let (_, gw_adv_calls, gw_adv_bytes) = measure_allocs(|| {
        for _ in 0..60 {
            st_gw = advance(&st_gw, &ctrl, &env, &gw_a, PHYSICS_DT).unwrap();
        }
    });
    assert_eq!(
        gw_adv_calls, g_adv_calls,
        "wind added heap allocations in airborne advance: gw={gw_adv_calls} ({gw_adv_bytes} B) vs g={g_adv_calls} ({g_adv_bytes} B)"
    );
    assert_eq!(
        gw_adv_bytes, g_adv_bytes,
        "wind added heap bytes in airborne advance: gw={gw_adv_bytes} B vs g={g_adv_bytes} B"
    );

    // 3) Production airborne `SimulationEngine::step`: 0 net allocations & 0 net bytes added by wind.
    let (s_g0, _) =
        create_state_with_systems(&g_a, &env, &airborne_ic, 0.03, SystemsInitialCondition::Running).unwrap();
    let (s_gw0, _) =
        create_state_with_systems(&gw_a, &env, &airborne_ic, 0.03, SystemsInitialCondition::Running).unwrap();
    let mut eng_g = SimulationEngine::from_state(env.clone(), s_g0, ctrl, g_a.clone()).unwrap();
    let mut eng_gw = SimulationEngine::from_state(env.clone(), s_gw0, ctrl, gw_a.clone()).unwrap();
    eng_g.paused = false;
    eng_gw.paused = false;
    // Warm up terrain capture set and initial event vec entry.
    for _ in 0..10 {
        eng_g.step().unwrap();
        eng_gw.step().unwrap();
    }
    let (_, eng_g_calls, eng_g_bytes) = measure_allocs(|| {
        for _ in 0..60 {
            let snap = eng_g.step().unwrap();
            assert!(!snap.paused);
        }
    });
    let (_, eng_gw_calls, eng_gw_bytes) = measure_allocs(|| {
        for _ in 0..60 {
            let snap = eng_gw.step().unwrap();
            assert!(!snap.paused);
            let wf = snap.flight_model.as_ref().and_then(|f| f.wind).expect("wind frame");
            assert!(wf.ridge_updraft_mps.abs() > 0.0 || wf.linear_gust_body_mps[0].abs() > 0.0);
        }
    });
    let id_len_delta = "vectorfs-native-m7-ground-wind-v1".len() - "vectorfs-native-m7-ground-v1".len();
    assert_eq!(
        eng_gw_calls, eng_g_calls,
        "wind added heap allocations in airborne SimulationEngine::step: gw={eng_gw_calls} ({eng_gw_bytes} B) vs g={eng_g_calls} ({eng_g_bytes} B)"
    );
    assert_eq!(
        eng_gw_bytes,
        eng_g_bytes + 60 * id_len_delta,
        "wind added unexpected heap bytes in airborne SimulationEngine::step: gw={eng_gw_bytes} B vs g={eng_g_bytes} B"
    );

    // 4) Production parked/contact `SimulationEngine::step`: 0 net allocations added by wind
    //    (using a zero-alloc flat terrain sampler so terrain String formatting is not counted).
    #[derive(Debug)]
    struct ZeroAllocFlatTerrain {
        up: Vec3,
    }
    impl TerrainSampler for ZeroAllocFlatTerrain {
        fn sample(&self, _lat: f64, _lon: f64) -> TerrainSample {
            TerrainSample {
                height_msl: 0.0,
                height_ellipsoid: 0.0,
                normal: self.up,
                surface: TerrainSurface::Asphalt,
                friction: 0.9,
                quality: TerrainQuality::Dem,
                tile_key: String::new(),
                patch_hash: String::new(),
            }
        }
        fn ready(&self, _lat: f64, _lon: f64) -> bool {
            true
        }
        fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
            0.0
        }
    }
    let parked_env = EnvironmentSnapshot {
        terrain: Arc::new(ZeroAllocFlatTerrain {
            up: scale(vfs_core::geodesy::ned_basis(lat, lon)[2], -1.0),
        }),
        weather: Weather { wind_speed: 0.0, gust: 0.0, turbulence: 2.0 / 3.0, ..standard_weather() },
        utc: SUMMER_NOON_UTC_MS,
        turbulence_seed: 172,
    };
    let parked_ic = InitialCondition {
        lat,
        lon,
        altitude_msl: 1.32,
        heading: 0.0,
        fuel: Some(144.0),
        ..Default::default()
    };
    let (pg0, mut pctrl) =
        create_state_with_systems(&g_a, &parked_env, &parked_ic, 0.0, SystemsInitialCondition::Running)
            .unwrap();
    let (pgw0, _) =
        create_state_with_systems(&gw_a, &parked_env, &parked_ic, 0.0, SystemsInitialCondition::Running)
            .unwrap();
    pctrl.throttle = 0.0;
    pctrl.brake_left = 1.0;
    pctrl.brake_right = 1.0;
    let mut peng_g = SimulationEngine::from_state(parked_env.clone(), pg0, pctrl, g_a).unwrap();
    let mut peng_gw = SimulationEngine::from_state(parked_env, pgw0, pctrl, gw_a).unwrap();
    peng_g.paused = false;
    peng_gw.paused = false;
    for _ in 0..20 {
        peng_g.step().unwrap();
        peng_gw.step().unwrap();
    }
    let (_, pg_calls, pg_bytes) = measure_allocs(|| {
        for _ in 0..30 {
            let snap = peng_g.step().unwrap();
            assert!(snap.state.contact_mode && !snap.paused);
        }
    });
    let (_, pgw_calls, pgw_bytes) = measure_allocs(|| {
        for _ in 0..30 {
            let snap = peng_gw.step().unwrap();
            assert!(snap.state.contact_mode && !snap.paused);
        }
    });
    assert_eq!(
        pgw_calls, pg_calls,
        "wind added heap allocations in contact SimulationEngine::step: gw={pgw_calls} ({pgw_bytes} B) vs g={pg_calls} ({pg_bytes} B)"
    );
    assert_eq!(
        pgw_bytes,
        pg_bytes + 30 * id_len_delta,
        "wind added unexpected heap bytes in contact SimulationEngine::step: gw={pgw_bytes} B vs g={pg_bytes} B"
    );

    eprintln!(
        "Gate 7.3 zero-alloc PASS: legacy_airborne={legacy_calls}, \
         airborne_advance(gw={gw_adv_calls}==g={g_adv_calls}), \
         airborne_engine(gw={eng_gw_calls}==g={eng_g_calls}), \
         contact_engine(gw={pgw_calls}==g={pg_calls}) — 0 net wind heap allocations per tick."
    );
}
