//! Rate-limited pedal linkage and spring/damper torque for the test-only contact predictor.
use super::{
    integrate::State,
    mass::{Mass, Velocity},
};
use crate::error::SimError;
use vfs_core::flight_model::NoseSteeringDefinition;

#[derive(Clone, Copy)]
pub(super) struct Linkage<'a> {
    pub definition: &'a NoseSteeringDefinition,
    /// Right-positive, normalized pilot input held for this substep.
    pub pedal: f64,
}

impl Linkage<'_> {
    /// Apply only the internal steering impulse to the free prediction. The coupled
    /// inverse mass supplies both the caster motion and the opposite airframe response.
    /// The caller commits the new linkage angle only after the contact solve succeeds.
    pub fn predict(
        self,
        old: &State,
        mass: &Mass,
        velocity: &mut Velocity,
        caster_limit: f64,
        h: f64,
    ) -> Result<f64, SimError> {
        let d = self.definition;
        let travel = d.linkage_limit_rad;
        let slew = d.linkage_rate_rad_s * h;
        let stiffness = d.linkage_stiffness_nm_per_rad;
        let damping = d.damping_nm_s_per_rad;
        let cap = d.linkage_torque_limit_nm;
        if ![travel, slew, stiffness, damping, cap, old.linkage_angle].iter().all(|v| v.is_finite())
            || !(-1.0..=1.0).contains(&self.pedal)
            || !(0.0 < travel && travel <= caster_limit && caster_limit == d.caster_limit_rad)
            || slew <= 0.0
            || stiffness <= 0.0
            || damping < 0.0
            || cap <= 0.0
            || old.linkage_angle.abs() > travel
        {
            return Err(SimError::InvalidInput("ground steering linkage"));
        }
        let target = self.pedal * travel;
        let remaining = target - old.linkage_angle;
        let change = remaining.clamp(-slew, slew);
        let next = if remaining.abs() <= slew { target } else { old.linkage_angle + change };
        // Average the ramp and any dwell after it reaches its target within the step.
        let moving_fraction = (remaining.abs() / slew).min(1.0);
        let mean_linkage = next - 0.5 * change * moving_fraction;

        let mut unit_impulse = [0.0; super::mass::DOFS];
        unit_impulse[9] = 1.0;
        let response = mass.response(unit_impulse)?;
        // Midpoint caster rate w obeys w = w_free + a*(spring - damping*w),
        // with midpoint angle q_old + h*w/2. Eliminating w gives the free
        // deflection divided by the spring and inertial compliance. If this
        // torque crosses a cap, that cap is active in the monotone equation.
        let a = 0.5 * h * response[9];
        let free_mid = 0.5 * (old.velocity[9] + velocity[9]);
        let deflection = mean_linkage - old.caster_angle;
        let damped = 1.0 + a * damping;
        let compliance = 1.0 / stiffness + 0.5 * h * (a / damped);
        let spring = (deflection - 0.5 * h * (free_mid / damped)) / compliance;
        if !spring.is_finite() || !damped.is_finite() {
            return Err(SimError::NonFinite("ground steering torque"));
        }
        let spring = spring.clamp(-cap, cap);
        let mid = (free_mid + a * spring) / damped;
        let impulse = h * (spring - damping * mid);
        let corrected: Velocity = std::array::from_fn(|i| velocity[i] + response[i] * impulse);
        if !corrected.iter().all(|v| v.is_finite()) {
            return Err(SimError::NonFinite("ground steering prediction"));
        }
        *velocity = corrected;
        Ok(next)
    }
}
