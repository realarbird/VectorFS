//! Pure selection of the opt-in material profile. Canonical terrain is unchanged; a missing
//! detailed query is explicitly inferred. Sampling/recording the dependencies belongs to the
//! contact evaluator, so neither frame reads nor this resolver advance physical memory.

use crate::error::SimError;
use vfs_core::{
    flight_model::{
        ContactMaterialSample, GroundHandlingDefinition, GroundMaterial, GroundSurfaceDefinition,
        SurfaceRoughnessDefinition,
    },
    types::{TerrainSample, TerrainSurface},
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Properties<'a> {
    pub material: GroundMaterial,
    pub inferred: bool,
    pub explicit_identity: Option<&'a str>,
    pub static_friction: f64,
    pub kinetic_friction: f64,
    pub rolling_resistance: f64,
    pub roughness: Option<SurfaceRoughnessDefinition>,
}

/// A material's coefficients and roughness within their bounds, its static friction
/// `static_friction` (the override, or the canonical sample's).
pub(super) fn checked_surface(
    profile: &GroundSurfaceDefinition,
    static_friction: f64,
) -> Result<(), SimError> {
    if !static_friction.is_finite()
        || !(0.0..=3.0).contains(&static_friction)
        || !profile.kinetic_friction_ratio.is_finite()
        || !(0.0..=1.0).contains(&profile.kinetic_friction_ratio)
        || !profile.rolling_resistance_coefficient.is_finite()
        || !(0.0..=1.0).contains(&profile.rolling_resistance_coefficient)
    {
        return Err(SimError::InvalidInput("ground material coefficients"));
    }
    if let Some(r) = profile.roughness
        && (!r.height_rms_m.is_finite()
            || r.height_rms_m < 0.0
            || !r.minimum_wavelength_m.is_finite()
            || r.minimum_wavelength_m <= 0.0
            || !r.maximum_wavelength_m.is_finite()
            || r.maximum_wavelength_m < r.minimum_wavelength_m
            || !r.maximum_height_sigmas.is_finite()
            || r.maximum_height_sigmas < 0.0
            || !r.maximum_gradient.is_finite()
            || r.maximum_gradient < 0.0)
    {
        return Err(SimError::InvalidInput("ground roughness bounds"));
    }
    Ok(())
}

pub(super) fn resolve<'a>(
    canonical: &TerrainSample,
    detail: Option<&'a ContactMaterialSample>,
    definition: &GroundHandlingDefinition,
) -> Result<Properties<'a>, SimError> {
    let canonical_material = match canonical.surface {
        TerrainSurface::Asphalt => GroundMaterial::Asphalt,
        TerrainSurface::Grass => GroundMaterial::Grass,
        TerrainSurface::Water => GroundMaterial::Water,
    };
    let material = detail.map_or(canonical_material, |d| d.material);
    if let Some(detail) = detail
        && (detail.content_identity.len() != 64
            || !detail.content_identity.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Err(SimError::InvalidInput("ground material content identity"));
    }
    let mut profiles = definition.surfaces.iter().filter(|s| s.material == material);
    let profile = profiles.next().ok_or(SimError::InvalidInput("missing ground material profile"))?;
    if profiles.next().is_some() {
        return Err(SimError::InvalidInput("duplicate ground material profile"));
    }
    let static_friction = match profile.static_friction_override {
        Some(coefficient) => coefficient,
        None if material == canonical_material => canonical.friction,
        None => {
            return Err(SimError::InvalidInput("cross-material friction requires an override"));
        }
    };
    checked_surface(profile, static_friction)?;
    Ok(Properties {
        material,
        inferred: detail.is_none_or(|d| d.inferred),
        explicit_identity: detail.map(|d| d.content_identity.as_str()),
        static_friction,
        kinetic_friction: static_friction * profile.kinetic_friction_ratio,
        rolling_resistance: profile.rolling_resistance_coefficient,
        roughness: profile.roughness,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vfs_core::types::TerrainQuality;

    fn profile() -> GroundHandlingDefinition {
        GroundHandlingDefinition {
            surfaces: [
                (GroundMaterial::Asphalt, None, 0.018),
                (GroundMaterial::Concrete, Some(0.8), 0.018),
                (GroundMaterial::Grass, None, 0.04),
                (GroundMaterial::Dirt, Some(0.5), 0.035),
                (GroundMaterial::Water, None, 0.018),
            ]
            .map(|(material, static_friction_override, rolling_resistance_coefficient)| {
                GroundSurfaceDefinition {
                    material,
                    static_friction_override,
                    kinetic_friction_ratio: 0.85,
                    rolling_resistance_coefficient,
                    roughness: None,
                }
            })
            .to_vec(),
            brake_static_multiplier: 1.4,
            tire_recapture_speed_mps: 0.02,
            brake_recapture_speed_rad_s: 0.1,
            slip_ratio_reference_speed_mps: 0.5,
            rolling_reference_speed_mps: 0.2,
            steering: None,
        }
    }

    fn sample(surface: TerrainSurface, friction: f64) -> TerrainSample {
        TerrainSample {
            height_ellipsoid: 0.0,
            height_msl: 0.0,
            normal: [0.0, 0.0, 1.0],
            friction,
            surface,
            quality: TerrainQuality::Patched,
            tile_key: "test".to_owned(),
            patch_hash: "test".to_owned(),
        }
    }

    #[test]
    fn inference_keeps_the_canonical_coefficient_instead_of_multiplying_it_twice() {
        for (surface, friction, material) in [
            (TerrainSurface::Asphalt, 0.78, GroundMaterial::Asphalt),
            (TerrainSurface::Asphalt, 0.8, GroundMaterial::Asphalt),
            (TerrainSurface::Grass, 0.42, GroundMaterial::Grass),
            (TerrainSurface::Water, 0.08, GroundMaterial::Water),
        ] {
            let out = resolve(&sample(surface, friction), None, &profile()).unwrap();
            assert_eq!(out.material, material);
            assert!(out.inferred);
            assert_eq!(out.explicit_identity, None);
            assert_eq!(out.static_friction.to_bits(), friction.to_bits());
            assert_eq!(out.kinetic_friction.to_bits(), (friction * 0.85).to_bits());
        }
    }

    #[test]
    fn explicit_concrete_and_dirt_carry_their_own_identity_and_override_once() {
        for (material, expected_mu, expected_roll) in
            [(GroundMaterial::Concrete, 0.8, 0.018), (GroundMaterial::Dirt, 0.5, 0.035)]
        {
            let detail =
                ContactMaterialSample { material, inferred: false, content_identity: "ab".repeat(32) };
            let out = resolve(&sample(TerrainSurface::Asphalt, 0.78), Some(&detail), &profile()).unwrap();
            assert_eq!(out.material, material);
            assert!(!out.inferred);
            assert_eq!(out.explicit_identity, Some(detail.content_identity.as_str()));
            assert_eq!(out.static_friction, expected_mu);
            assert_eq!(out.rolling_resistance, expected_roll);
        }
    }

    #[test]
    fn explicit_materials_inherit_friction_only_from_the_same_canonical_class() {
        for (surface, friction, matching) in [
            (TerrainSurface::Asphalt, 0.78, GroundMaterial::Asphalt),
            (TerrainSurface::Grass, 0.42, GroundMaterial::Grass),
            (TerrainSurface::Water, 0.08, GroundMaterial::Water),
        ] {
            for material in [GroundMaterial::Asphalt, GroundMaterial::Grass, GroundMaterial::Water] {
                for inferred in [false, true] {
                    let detail =
                        ContactMaterialSample { material, inferred, content_identity: "ab".repeat(32) };
                    let result = resolve(&sample(surface, friction), Some(&detail), &profile());
                    if material == matching {
                        let out = result.unwrap();
                        assert_eq!(out.static_friction.to_bits(), friction.to_bits());
                        assert_eq!(out.inferred, inferred);
                    } else {
                        assert!(matches!(
                            result,
                            Err(SimError::InvalidInput("cross-material friction requires an override"))
                        ));
                    }
                }
            }
        }
    }

    #[test]
    fn cross_material_overrides_do_not_inherit_or_scale_the_other_surfaces_friction() {
        let mut definition = profile();
        for (profile, coefficient) in definition.surfaces.iter_mut().zip([0.78, 0.8, 0.42, 0.5, 0.08]) {
            profile.static_friction_override = Some(coefficient);
        }
        for (surface, friction) in
            [(TerrainSurface::Asphalt, 0.78), (TerrainSurface::Grass, 0.42), (TerrainSurface::Water, 0.08)]
        {
            for profile in &definition.surfaces {
                let coefficient = profile.static_friction_override.unwrap();
                let detail = ContactMaterialSample {
                    material: profile.material,
                    inferred: false,
                    content_identity: "ab".repeat(32),
                };
                let out = resolve(&sample(surface, friction), Some(&detail), &definition).unwrap();
                assert_eq!(out.static_friction.to_bits(), coefficient.to_bits());
                assert_eq!(out.kinetic_friction.to_bits(), (coefficient * 0.85).to_bits());
            }
        }
    }

    #[test]
    fn missing_identities_and_ambiguous_profiles_fail_closed() {
        let canonical = sample(TerrainSurface::Asphalt, 0.78);
        let detail = ContactMaterialSample {
            material: GroundMaterial::Concrete,
            inferred: false,
            content_identity: String::new(),
        };
        assert!(matches!(
            resolve(&canonical, Some(&detail), &profile()),
            Err(SimError::InvalidInput("ground material content identity"))
        ));
        let mut p = profile();
        p.surfaces.push(p.surfaces[0].clone());
        assert!(matches!(
            resolve(&canonical, None, &p),
            Err(SimError::InvalidInput("duplicate ground material profile"))
        ));
        p.surfaces.retain(|s| s.material != GroundMaterial::Asphalt);
        assert!(matches!(
            resolve(&canonical, None, &p),
            Err(SimError::InvalidInput("missing ground material profile"))
        ));
    }
}
