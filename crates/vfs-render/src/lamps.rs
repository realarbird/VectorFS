//! Lamps that light the world around them, such as an aircraft's landing and taxi lights.
//!
//! Each is a spot with a peak luminous intensity in candela and a cone. The lighting resolve adds
//! the illuminance each gives a surface, `I · cone · cos θ / d²`, to the sun's, in frame units of
//! irradiance (`NITS_PER_UNIT` lux). Lamps cast no shadows; a lamp behind something it cannot
//! light through, such as a cockpit's flood behind the panel, carries a [`Hood`] instead.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};

use crate::frame::NITS_PER_UNIT;

/// The integral of the profile lamps and stars are drawn with as sprites,
/// `(1 - smoothstep(0, 1, r))^2`, over its square: a sprite of half-width `h` whose centre has
/// radiance `p` gives off `p * SPRITE_PROFILE * h^2`, as
/// `2 pi * integral of (1 - 3r^2 + 2r^3)^2 r dr from 0 to 1` is `6 pi / 35`.
pub const SPRITE_PROFILE: f32 = 6.0 * std::f32::consts::PI / 35.0;

/// How many lamps the lighting resolve evaluates; any more are left out.
pub const MAX_LAMPS: usize = 8;

/// A spot lamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub position_ecef: DVec3,
    /// The beam's axis, ECEF; need not be unit length.
    pub direction_ecef: Vec3,
    /// Luminous intensity along the axis, candela.
    pub intensity_cd: f32,
    /// Linear colour, as a fraction of the intensity in each channel.
    pub colour: [f32; 3],
    /// Half-angles from the axis, radians: full intensity within `inner`, none beyond `outer`.
    pub inner: f32,
    pub outer: f32,
    /// The plane its light stops at, if any.
    pub hood: Option<Hood>,
}

/// A plane a lamp's light stops at: points more than `distance` metres from the lamp along
/// `normal_ecef` get none of it, sharply, as the shadow of a thin edge. It stands in for the one
/// shadow that matters for a lamp tucked behind something, which lamps otherwise do not cast: a
/// cockpit's glareshield flood lights the panel under it, but not the footwell and nose beyond.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hood {
    /// Away from the lamp, ECEF; need not be unit length.
    pub normal_ecef: Vec3,
    /// From the lamp to the plane along the normal, metres.
    pub distance: f32,
}

impl Lamp {
    /// The illuminance this lamp gives a surface at `point` facing `normal`, in frame units of
    /// irradiance per channel. The shader's `lamp_light` computes the same.
    pub fn irradiance(&self, point: DVec3, normal: Vec3) -> [f32; 3] {
        if let Some(hood) = self.hood
            && (point - self.position_ecef).as_vec3().dot(hood.normal_ecef.normalize_or_zero())
                > hood.distance
        {
            return [0.0; 3];
        }
        let to_lamp = (self.position_ecef - point).as_vec3();
        let d2 = to_lamp.length_squared().max(0.01);
        let l = to_lamp / d2.sqrt();
        let axis = self.direction_ecef.normalize_or_zero();
        let cone = smoothstep(self.outer.cos(), self.inner.cos(), (-l).dot(axis));
        let e = self.intensity_cd / NITS_PER_UNIT * cone * normal.normalize_or_zero().dot(l).max(0.0) / d2;
        self.colour.map(|c| c * e)
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One lamp as the shader reads it. Matches `Lamp` in lighting.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable, PartialEq)]
pub(crate) struct LampGpu {
    /// xyz: eye-relative position, metres; w: intensity in frame irradiance units at 1 m.
    position: [f32; 4],
    /// xyz: unit beam axis; w: cosine of the outer half-angle.
    direction: [f32; 4],
    /// rgb: colour; w: cosine of the inner half-angle.
    colour: [f32; 4],
    /// xyz: unit normal of the hood's plane, or zero for none; w: its distance from the lamp.
    hood: [f32; 4],
}

/// Matches `Lamps` in lighting.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub(crate) struct LampsUniform {
    count: [u32; 4],
    lamps: [LampGpu; MAX_LAMPS],
}

/// The lamps relative to `eye`, subtracted in f64 so a lamp keeps its position to the millimetre
/// anywhere on the planet. Lamps with a non-finite field, no intensity, no axis or a hood with no
/// normal are left out, and so is any beyond the first `MAX_LAMPS`.
pub(crate) fn uniform(lamps: &[Lamp], eye: DVec3) -> LampsUniform {
    let mut out = LampsUniform { count: [0; 4], lamps: [LampGpu::default(); MAX_LAMPS] };
    let usable = lamps.iter().filter(|lamp| {
        let relative = lamp.position_ecef - eye;
        relative.is_finite()
            && lamp.direction_ecef.is_finite()
            && lamp.direction_ecef.length_squared() > 0.0
            && lamp.intensity_cd.is_finite()
            && lamp.intensity_cd > 0.0
            && lamp.colour.iter().all(|c| c.is_finite() && *c >= 0.0)
            && lamp.inner.is_finite()
            && lamp.outer.is_finite()
            && 0.0 <= lamp.inner
            && lamp.inner < lamp.outer
            && lamp.outer < std::f32::consts::PI
            && lamp.hood.is_none_or(|hood| {
                hood.normal_ecef.is_finite()
                    && hood.normal_ecef.length_squared() > 0.0
                    && hood.distance.is_finite()
            })
    });
    for (slot, lamp) in out.lamps.iter_mut().zip(usable) {
        let relative = (lamp.position_ecef - eye).as_vec3();
        // No hood is a zero normal: no point is ever more than 0 m along it.
        let hood =
            lamp.hood.map_or([0.0; 4], |hood| hood.normal_ecef.normalize().extend(hood.distance).to_array());
        *slot = LampGpu {
            position: relative.extend(lamp.intensity_cd / NITS_PER_UNIT).to_array(),
            direction: lamp.direction_ecef.normalize().extend(lamp.outer.cos()).to_array(),
            colour: [lamp.colour[0], lamp.colour[1], lamp.colour[2], lamp.inner.cos()],
            hood,
        };
        out.count[0] += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn down_lamp(height: f64, intensity_cd: f32) -> Lamp {
        Lamp {
            position_ecef: DVec3::new(0.0, 0.0, height),
            direction_ecef: Vec3::NEG_Z,
            intensity_cd,
            colour: [1.0, 1.0, 1.0],
            inner: 10f32.to_radians(),
            outer: 20f32.to_radians(),
            hood: None,
        }
    }

    /// Straight under the lamp the illuminance is I / d², in lux over `NITS_PER_UNIT`: four
    /// times the intensity at twice the height gives the same, and a tilted surface gets the
    /// cosine of its tilt.
    #[test]
    fn illuminance_falls_with_the_square_of_distance_and_the_cosine_of_incidence() {
        let up = Vec3::Z;
        let near = down_lamp(10.0, 100_000.0).irradiance(DVec3::ZERO, up)[0];
        assert!((near * NITS_PER_UNIT - 1_000.0).abs() < 1e-2, "{} lux", near * NITS_PER_UNIT);
        let far = down_lamp(20.0, 400_000.0).irradiance(DVec3::ZERO, up)[0];
        assert!((far - near).abs() < 1e-6 * near);
        let tilted = down_lamp(10.0, 100_000.0).irradiance(DVec3::ZERO, Vec3::new(0.0, 0.6, 0.8))[0];
        assert!((tilted - 0.8 * near).abs() < 1e-6 * near);
        // Facing away, nothing.
        assert_eq!(down_lamp(10.0, 100_000.0).irradiance(DVec3::ZERO, -up), [0.0; 3]);
    }

    /// Full within the inner cone, nothing beyond the outer one, part-way between.
    #[test]
    fn the_cone_is_full_inside_its_inner_angle_and_dark_outside_its_outer_one() {
        let lamp = down_lamp(10.0, 100_000.0);
        let at = |degrees: f64| {
            let off = 10.0 * degrees.to_radians().tan();
            // A surface facing the lamp, so only the cone and distance vary.
            let point = DVec3::new(off, 0.0, 0.0);
            let towards = (lamp.position_ecef - point).normalize().as_vec3();
            lamp.irradiance(point, towards)[0] * ((lamp.position_ecef - point).length_squared() as f32)
        };
        let peak = 100_000.0 / NITS_PER_UNIT;
        assert!((at(0.0) - peak).abs() < 1e-6 * peak);
        assert!((at(9.5) - peak).abs() < 1e-6 * peak);
        assert!(at(15.0) > 0.2 * peak && at(15.0) < 0.8 * peak);
        assert_eq!(at(20.5), 0.0);
    }

    #[test]
    fn the_uniform_keeps_usable_lamps_relative_to_the_eye_up_to_the_limit() {
        let eye = DVec3::new(-1_400_000.0, -4_300_000.0, 4_380_000.0);
        let lamp = Lamp { position_ecef: eye + DVec3::new(1.25, -0.5, 3.0), ..down_lamp(0.0, 64_000.0) };
        let packed = uniform(&[lamp], eye);
        assert_eq!(packed.count[0], 1);
        let gpu = packed.lamps[0];
        assert_eq!(gpu.position[..3], [1.25, -0.5, 3.0]);
        assert_eq!(gpu.position[3], 0.5);
        assert_eq!(gpu.direction, [0.0, 0.0, -1.0, 20f32.to_radians().cos()]);
        assert_eq!(gpu.colour[3], 10f32.to_radians().cos());

        let bad = [
            Lamp { intensity_cd: 0.0, ..lamp },
            Lamp { intensity_cd: f32::NAN, ..lamp },
            Lamp { direction_ecef: Vec3::ZERO, ..lamp },
            Lamp { inner: 0.4, outer: 0.3, ..lamp },
            Lamp { position_ecef: DVec3::NAN, ..lamp },
            Lamp { colour: [1.0, -1.0, 1.0], ..lamp },
        ];
        assert_eq!(uniform(&bad, eye).count[0], 0);
        let many = [lamp; MAX_LAMPS + 3];
        assert_eq!(uniform(&many, eye).count[0], MAX_LAMPS as u32);
    }

    /// A hood leaves a point short of its plane exactly as lit as without it, and one past the
    /// plane dark, inside the cone either way; it packs as a unit normal and its distance, and no
    /// hood as zeros. A hood with no normal or no distance leaves its lamp out.
    #[test]
    fn a_hood_stops_the_light_at_its_plane() {
        let open = down_lamp(10.0, 100_000.0);
        let hooded =
            Lamp { hood: Some(Hood { normal_ecef: Vec3::new(3.0, 0.0, 0.0), distance: 2.0 }), ..open };
        // On the ground 10 m under the lamp, inside its 20 degree cone out to 3.6 m.
        let at = |x: f64| DVec3::new(x, 0.0, 0.0);
        for x in [-3.0, -1.5, 0.0, 1.9] {
            assert!(open.irradiance(at(x), Vec3::Z)[0] > 0.0);
            assert_eq!(hooded.irradiance(at(x), Vec3::Z), open.irradiance(at(x), Vec3::Z), "{x} m");
        }
        for x in [2.1, 3.0] {
            assert!(open.irradiance(at(x), Vec3::Z)[0] > 0.0);
            assert_eq!(hooded.irradiance(at(x), Vec3::Z), [0.0; 3], "{x} m");
        }

        let packed = uniform(&[hooded, open], DVec3::ZERO);
        assert_eq!(packed.lamps[0].hood, [1.0, 0.0, 0.0, 2.0]);
        assert_eq!(packed.lamps[1].hood, [0.0; 4]);
        let bad = [
            Hood { normal_ecef: Vec3::ZERO, distance: 1.0 },
            Hood { normal_ecef: Vec3::splat(f32::INFINITY), distance: 1.0 },
            Hood { normal_ecef: Vec3::X, distance: f32::NAN },
        ];
        for hood in bad {
            assert_eq!(uniform(&[Lamp { hood: Some(hood), ..open }], DVec3::ZERO).count[0], 0, "{hood:?}");
        }
    }
}
