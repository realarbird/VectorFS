//! Input validation matches the original public bounds.
use crate::{error::SimError, types::*};
use vfs_core::fdlibm::oracle as fdlibm;
use vfs_core::math::{clamp, hypot, norm};
pub fn checked_controls(value: &Controls) -> Result<Controls, SimError> {
    let mut out = *value;
    for (key, x, signed) in [
        ("elevator", &mut out.elevator, true),
        ("aileron", &mut out.aileron, true),
        ("rudder", &mut out.rudder, true),
        ("throttle", &mut out.throttle, false),
        ("trim", &mut out.trim, true),
        ("flaps", &mut out.flaps, false),
        ("brakeLeft", &mut out.brake_left, false),
        ("brakeRight", &mut out.brake_right, false),
    ] {
        if !x.is_finite() {
            return Err(SimError::InvalidInput(key));
        }
        *x = clamp(*x, if signed { -1.0 } else { 0.0 }, 1.0);
    }
    if let Some(c) = out.systems.as_mut() {
        for x in
            [&mut c.engine.mixture, &mut c.engine.carb_heat].into_iter().chain(c.lights.dimmers.iter_mut())
        {
            if !x.is_finite() {
                return Err(SimError::InvalidInput("systems control bounds"));
            }
            *x = clamp(*x, 0.0, 1.0);
        }
    }
    Ok(out)
}
pub fn checked_weather(w: &Weather) -> Result<Weather, SimError> {
    for (key, x, lo, hi) in [
        ("windDirection", w.wind_direction, 0.0, 360.0),
        ("windSpeed", w.wind_speed, 0.0, 100.0),
        ("gust", w.gust, 0.0, 150.0),
        ("turbulence", w.turbulence, 0.0, 1.0),
        ("temperatureDelta", w.temperature_delta, -60.0, 60.0),
        ("qnh", w.qnh, 800.0, 1100.0),
        ("visibility", w.visibility, 0.0, 200000.0),
        ("cloudBase", w.cloud_base, 0.0, 20000.0),
        ("cloudCoverage", w.cloud_coverage, 0.0, 1.0),
    ] {
        if !x.is_finite() || x < lo || x > hi {
            return Err(SimError::InvalidInput(key));
        }
    }
    Ok(*w)
}
pub fn checked_autopilot(a: &AutopilotCommand) -> Result<AutopilotCommand, SimError> {
    if ![a.heading, a.altitude, a.vertical_speed, a.airspeed].iter().all(|v| v.is_finite())
        || a.heading < 0.0
        || a.heading >= 360.0
        || a.altitude < -1000.0
        || a.altitude > 20000.0
        || fdlibm::fabs(a.vertical_speed) > 30.0
        || a.airspeed < 0.0
        || a.airspeed > 200.0
    {
        return Err(SimError::InvalidInput("autopilot command"));
    }
    if let Some(guide) = &a.guide {
        checked_guide(guide)?;
    }
    Ok(*a)
}
fn checked_guide(g: &Guide) -> Result<(), SimError> {
    use std::f64::consts::{FRAC_PI_2, PI};
    // A range has no number that isn't one.
    let line = (-FRAC_PI_2..=FRAC_PI_2).contains(&g.latitude)
        && (-PI..=PI).contains(&g.longitude)
        && (0.0..360.0).contains(&g.course);
    let slope = g.slope.is_none_or(|slope| {
        slope.along.is_finite()
            && (-1_000.0..=20_000.0).contains(&slope.elevation)
            && (1.0..=10.0).contains(&slope.angle)
    });
    if line && slope { Ok(()) } else { Err(SimError::InvalidInput("autopilot guide")) }
}
/// The types land before the opt-in evaluator. Never treat an explicit new model as legacy.
pub(crate) fn checked_flight_model(
    s: Option<&SimulationState>,
    a: &AircraftDefinition,
) -> Result<(), SimError> {
    if a.flight_model.is_some() || s.is_some_and(|s| s.flight_model.is_some()) {
        return Err(SimError::InvalidInput("flight model evaluator unavailable"));
    }
    Ok(())
}
/// A state's flight model: none on either, as `checked_flight_model` requires, or an admitted M7
/// installation with matching memory (`m7-adapter-step4.md`, `m7-wind-admission.md`). Anything
/// else is refused with the same error as before.
fn checked_state_flight_model(s: &SimulationState, a: &AircraftDefinition) -> Result<(), SimError> {
    if a.flight_model.is_none() && s.flight_model.is_none() {
        return Ok(());
    }
    if crate::strips::live::checked_memory(a, s).is_err() {
        return Err(SimError::InvalidInput("flight model evaluator unavailable"));
    }
    let has_wind = a.flight_model.as_ref().is_some_and(|f| f.wind.is_some())
        || s.flight_model.as_ref().is_some_and(|f| f.wind.is_some());
    if has_wind {
        if crate::wind::field::checked_wind_installation(a).is_ok()
            && crate::wind::field::checked_wind_memory(s).is_ok()
        {
            let has_ground = a.flight_model.as_ref().is_some_and(|f| f.ground.is_some())
                || s.flight_model.as_ref().is_some_and(|f| f.ground.is_some());
            if !has_ground {
                return Ok(());
            }
            if let Ok(profile) = crate::ground::live::checked_installation(a)
                && crate::ground::live::checked_memory(s, a, profile).is_ok()
            {
                return Ok(());
            }
        }
        return Err(SimError::InvalidInput("flight model evaluator unavailable"));
    }
    if let Ok(profile) = crate::ground::live::checked_installation(a)
        && crate::ground::live::checked_memory(s, a, profile).is_ok()
    {
        return Ok(());
    }
    Err(SimError::InvalidInput("flight model evaluator unavailable"))
}
pub fn checked_state(s: &SimulationState, a: &AircraftDefinition) -> Result<(), SimError> {
    checked_state_flight_model(s, a)?;
    if !crate::dynamics::pack(s).iter().chain([s.time].iter()).all(|v| v.is_finite()) {
        return Err(SimError::InvalidInput("state numbers"));
    }
    if fdlibm::fabs(hypot(&s.attitude) - 1.0) > 1e-6
        || norm(s.position) < 6000000.0
        || s.fuel < 0.0
        || s.fuel > a.fuel_capacity
        || s.rpm < 0.0
        || s.rpm > 10000.0
    {
        return Err(SimError::InvalidInput("state bounds"));
    }
    crate::systems::checked_definition(a)?;
    match (&a.systems, &s.systems) {
        (None, None) => Ok(()),
        (Some(d), Some(_)) => crate::systems::checked_memory(s, d),
        _ => Err(SimError::InvalidInput("systems definition/state mismatch")),
    }
}
