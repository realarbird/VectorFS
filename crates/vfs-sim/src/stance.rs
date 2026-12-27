//! Version 2 of the airplane: version 1 on wheels that meet the handbooks' wheelbase, propeller
//! clearance and 5° at once (docs/design/m7-stance-plan.md). `VFS_STANCE=2` puts a test process on it.
//! Test-only until it's approved.
use vfs_core::geodesy::{from_ecef, ned_basis};
use vfs_core::math::{Vec3, add, dot, rotate, sub, unrotate};
use vfs_core::types::{
    AircraftDefinition, EnvironmentSnapshot, SimulationState, TerrainSample, TerrainSampler,
};

use crate::aerodynamics::mass_properties;
use crate::trim::{InitialCondition, standing};

/// The wheels' centers with the struts out, m from the datum: the nose's, and the right main's.
const NOSE: Vec3 = [1.324, 0.0, 0.976];
const MAIN: Vec3 = [-0.327, 1.275, 0.788];

pub(crate) const VERSION: u32 = 2;

/// Whether this process flies version 2.
pub(crate) fn chosen() -> bool {
    static CHOSEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CHOSEN.get_or_init(|| match std::env::var("VFS_STANCE").as_deref() {
        Err(_) => false,
        Ok("2") => true,
        Ok(other) => panic!("VFS_STANCE is 2, not {other}"),
    })
}

/// `a` as this process flies it: version 2 where it's chosen.
pub(crate) fn worn(a: AircraftDefinition) -> AircraftDefinition {
    if chosen() { version_2(a) } else { a }
}

pub(crate) fn version_2(mut a: AircraftDefinition) -> AircraftDefinition {
    a.version = VERSION;
    a.gear[0].position = NOSE;
    a.gear[1].position = [MAIN[0], -MAIN[1], MAIN[2]];
    a.gear[2].position = MAIN;
    a
}

/// `p` as version 2 begins there. A start at rest with no pitch of its own stands on its wheels: the
/// gates' height, 1.32 m, is version 1's.
pub(crate) fn begun(
    a: &AircraftDefinition,
    env: &EnvironmentSnapshot,
    p: &InitialCondition,
    alpha: f64,
) -> InitialCondition {
    if a.version != VERSION || p.airspeed != 0.0 || p.flight_path.is_some() || alpha != 0.0 {
        return *p;
    }
    // Across a grade no start with its wings level has weight on every wheel, so it's put down as on
    // level ground and rolls onto its low wheel, as version 1's does.
    standing(a, &*env.terrain, p)
        .or_else(|| standing(a, &Level(&*env.terrain, p.lat, p.lon), p))
        .expect("version 2 stands there")
}

/// A ground everywhere as high as the inner one is at one place.
#[derive(Debug)]
struct Level<'a>(&'a dyn TerrainSampler, f64, f64);

impl TerrainSampler for Level<'_> {
    fn sample(&self, _: f64, _: f64) -> TerrainSample {
        self.0.sample(self.1, self.2)
    }
    fn geoid(&self, _: f64, _: f64) -> f64 {
        self.0.geoid(self.1, self.2)
    }
    fn ready(&self, _: f64, _: f64) -> bool {
        self.0.ready(self.1, self.2)
    }
}

/// The propeller's hub, and what strikes first at the tail: our half-tail's lowest corner, and the
/// tie-down ring where the handbook's drawing has it.
const HUB: Vec3 = [1.865, 0.0, -0.02];
const TAIL: Vec3 = [-5.1918, 0.0, 0.05];
const RING: Vec3 = [-4.615, 0.0, -0.078];

/// How high over the ground under it a point of the body is, m.
fn height(a: &AircraftDefinition, s: &SimulationState, env: &EnvironmentSnapshot, point: Vec3) -> f64 {
    let cg = mass_properties(a, s.fuel).cg;
    let at = from_ecef(add(s.position, rotate(s.attitude, sub(point, cg))));
    at.altitude - env.terrain.sample(at.lat, at.lon).height_ellipsoid
}

/// The heights of the propeller's lowest tip, of our tail and of the ring, m.
pub(crate) fn clearances(a: &AircraftDefinition, s: &SimulationState, env: &EnvironmentSnapshot) -> [f64; 3] {
    let at = from_ecef(s.position);
    let down = unrotate(s.attitude, ned_basis(at.lat, at.lon)[2]);
    let across = down[1].hypot(down[2]);
    let r = 0.5 * a.prop_diameter / across;
    [add(HUB, [0.0, r * down[1], r * down[2]]), TAIL, RING].map(|p| height(a, s, env, p))
}

/// How far each strut is pressed in, m, by the smooth ground: below 0 its wheel is clear of it.
pub(crate) fn depths(a: &AircraftDefinition, s: &SimulationState, env: &EnvironmentSnapshot) -> [f64; 3] {
    [0, 1, 2].map(|i| a.gear[i].radius - height(a, s, env, a.gear[i].position))
}

/// The nose's angle over the level, rad.
pub(crate) fn pitch(s: &SimulationState) -> f64 {
    let at = from_ecef(s.position);
    (-dot(rotate(s.attitude, [1.0, 0.0, 0.0]), ned_basis(at.lat, at.lon)[2])).clamp(-1.0, 1.0).asin()
}

/// What a flight came nearest to: the least of [`clearances`], the most of [`depths`], and the largest
/// pitch with a main wheel on the ground.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Watch {
    pub clear: [f64; 3],
    pub pressed: [f64; 3],
    /// The least that any wheel was pressed in, m.
    pub lightest: f64,
    pub pitch_on_wheels: f64,
}

impl Default for Watch {
    fn default() -> Self {
        let none = f64::NEG_INFINITY;
        Self { clear: [f64::INFINITY; 3], pressed: [none; 3], lightest: f64::INFINITY, pitch_on_wheels: none }
    }
}

impl Watch {
    pub fn see(&mut self, a: &AircraftDefinition, s: &SimulationState, env: &EnvironmentSnapshot) {
        let (clear, pressed) = (clearances(a, s, env), depths(a, s, env));
        for i in 0..3 {
            self.clear[i] = self.clear[i].min(clear[i]);
            self.pressed[i] = self.pressed[i].max(pressed[i]);
            self.lightest = self.lightest.min(pressed[i]);
        }
        if pressed[1].max(pressed[2]) > 0.0 {
            self.pitch_on_wheels = self.pitch_on_wheels.max(pitch(s));
        }
    }
}

impl std::fmt::Display for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [propeller, tail, ring] = self.clear;
        let [nose, left, right] = self.pressed;
        write!(
            f,
            "least height: propeller {propeller:.3}, our tail {tail:.3}, the ring {ring:.3} m; struts in by up to \
             {nose:.3} {left:.3} {right:.3} m; pitch with a main on the ground up to {:+.1}°",
            self.pitch_on_wheels.to_degrees()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aircraft::{trainer, trainer_m7_ground_wind};

    /// Version 2 is version 1 but for its number and where its wheels are.
    #[test]
    fn version_2_moves_only_the_wheels() {
        for one in [trainer(), trainer_m7_ground_wind()] {
            let mut two = version_2(one.clone());
            assert_ne!(two, one);
            assert_eq!((two.version, one.version), (2, 1));
            assert_eq!(two.gear[1].position[1], -two.gear[2].position[1]);
            let base = two.gear[0].position[0] - two.gear[2].position[0];
            assert!((base / 0.0254 - 65.0).abs() < 0.01, "the wheelbase, {base} m");
            two.version = one.version;
            for (g, was) in two.gear.iter_mut().zip(&one.gear) {
                g.position = was.position;
            }
            assert_eq!(two, one);
        }
    }
}
