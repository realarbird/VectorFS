//! Instantaneous generalized mass for a body, three relative wheel spins and one optional
//! relative caster rate. The authored body inertia is the LOCKED-rotor inertia: subtracting
//! the axial rotor terms gives the carrier inertia. Keeping these cross terms makes a brake
//! impulse internal, instead of silently deleting the opposite airframe reaction.
//!
//! Linear coordinates are ECEF, angular coordinates body axes. Rotor axes are physical positive
//! spin directions in body axes; forward rolling uses the negative wheel-right axis. Geometry
//! and axes are fixed during one impulse solve. Transport/gyroscopic forces belong to prediction.

use super::solver;
use crate::error::SimError;
use vfs_core::fdlibm::oracle::{cos, sin};
use vfs_core::math::{Mat3, Vec3, add, cross, dot, hypot, inverse, mat_vec, scale, sub};

pub(super) const DOFS: usize = 10;
pub(super) type Velocity = [f64; DOFS];
pub(super) type Jacobian = [Velocity; solver::ROWS];

#[derive(Debug, Clone, Copy)]
pub(super) struct Rotor {
    pub axis: Vec3,
    pub inertia: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Mass {
    linear: f64,
    locked: Mat3,
    carrier_inverse: Mat3,
    rotors: [Option<Rotor>; 4],
}

impl Mass {
    pub fn new(
        linear: f64,
        locked: Mat3,
        wheels: [Rotor; 3],
        caster: Option<Rotor>,
    ) -> Result<Self, SimError> {
        let rotors = [Some(wheels[0]), Some(wheels[1]), Some(wheels[2]), caster];
        if !linear.is_finite()
            || linear <= 0.0
            || !locked.iter().all(|v| v.is_finite())
            || rotors.iter().flatten().any(|r| {
                !r.inertia.is_finite()
                    || r.inertia <= 0.0
                    || !r.axis.iter().all(|v| v.is_finite())
                    || (dot(r.axis, r.axis) - 1.0).abs() > 1e-10
            })
        {
            return Err(SimError::InvalidInput("ground generalized mass"));
        }
        let mut carrier = locked;
        for i in 0..3 {
            for j in 0..3 {
                if (locked[i * 3 + j] - locked[j * 3 + i]).abs()
                    > 1e-12 * locked[i * 3 + i].abs().max(locked[j * 3 + j].abs()).max(1.0)
                {
                    return Err(SimError::InvalidInput("ground inertia symmetry"));
                }
                for r in rotors.iter().flatten() {
                    carrier[i * 3 + j] -= r.inertia * r.axis[i] * r.axis[j];
                }
            }
        }
        // Sylvester's criterion for this symmetric carrier matrix. A positive locked inertia
        // alone is insufficient if it is smaller than its installed rotor contributions.
        let [a, b, c, d, e, f, g, h, i] = carrier;
        let determinant = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
        if a <= 0.0 || a * e - b * d <= 0.0 || determinant <= 0.0 || !determinant.is_finite() {
            return Err(SimError::InvalidInput("ground carrier inertia"));
        }
        let carrier_inverse =
            inverse(carrier).map_err(|_| SimError::InvalidInput("ground carrier inertia"))?;
        Ok(Self { linear, locked, carrier_inverse, rotors })
    }

    pub fn linear(&self) -> f64 {
        self.linear
    }

    /// Wheel `0..3`, or the caster at 3.
    pub fn rotor(&self, index: usize) -> Option<Rotor> {
        self.rotors.get(index).copied().flatten()
    }

    /// The same installation with the caster turned by `turn` radians: the steered wheel's
    /// spin axis turns about the caster's axis, which it must be perpendicular to. The locked
    /// inertia stays as authored (the profile's estimate omits its small change with steering).
    pub fn steered(&self, wheel: usize, turn: f64) -> Result<Self, SimError> {
        let (Some(caster), Some(spun)) = (self.rotor(3), self.rotor(wheel).filter(|_| wheel < 3)) else {
            return Err(SimError::InvalidInput("ground steered wheel"));
        };
        if !turn.is_finite() || dot(caster.axis, spun.axis).abs() > 1e-10 {
            return Err(SimError::InvalidInput("ground steered wheel"));
        }
        let (sine, cosine) = (sin(turn), cos(turn));
        let axis = add(scale(spun.axis, cosine), scale(cross(caster.axis, spun.axis), sine));
        let mut rotors = self.rotors;
        if let Some(turned) = rotors[wheel].as_mut() {
            turned.axis = scale(axis, 1.0 / hypot(&axis));
        }
        let [Some(a), Some(b), Some(c), _] = rotors else {
            return Err(SimError::InvalidInput("ground steered wheel"));
        };
        Self::new(self.linear, self.locked, [a, b, c], Some(caster))
    }

    fn check(&self, x: &Velocity) -> Result<(), SimError> {
        if !x.iter().all(|v| v.is_finite()) || (self.rotors[3].is_none() && x[9] != 0.0) {
            return Err(SimError::InvalidInput("ground generalized coordinates"));
        }
        Ok(())
    }

    /// M^-1 times a generalized impulse, using the rotor/body Schur complement.
    pub fn response(&self, impulse: Velocity) -> Result<Velocity, SimError> {
        self.check(&impulse)?;
        let mut carrier = [impulse[3], impulse[4], impulse[5]];
        for (i, r) in self.rotors.iter().enumerate() {
            if let Some(r) = r {
                carrier = sub(carrier, scale(r.axis, impulse[6 + i]));
            }
        }
        let angular = mat_vec(self.carrier_inverse, carrier);
        let mut delta = [0.0; DOFS];
        for i in 0..3 {
            delta[i] = impulse[i] / self.linear;
            delta[3 + i] = angular[i];
        }
        for (i, r) in self.rotors.iter().enumerate() {
            if let Some(r) = r {
                delta[6 + i] = impulse[6 + i] / r.inertia - dot(r.axis, angular);
            }
        }
        self.check(&delta)?;
        Ok(delta)
    }

    /// M times generalized velocity. The angular triplet is TOTAL angular momentum,
    /// including the relative spins. Wheel-only brake impulses leave that triplet unchanged.
    pub fn momentum(&self, velocity: Velocity) -> Result<Velocity, SimError> {
        self.check(&velocity)?;
        let angular = [velocity[3], velocity[4], velocity[5]];
        let mut body = mat_vec(self.locked, angular);
        let mut momentum = [0.0; DOFS];
        for i in 0..3 {
            momentum[i] = self.linear * velocity[i];
        }
        for (i, r) in self.rotors.iter().enumerate() {
            if let Some(r) = r {
                body = add(body, scale(r.axis, r.inertia * velocity[6 + i]));
                momentum[6 + i] = r.inertia * (velocity[6 + i] + dot(r.axis, angular));
            }
        }
        momentum[3..6].copy_from_slice(&body);
        self.check(&momentum)?;
        Ok(momentum)
    }

    pub fn kinetic_energy(&self, velocity: Velocity) -> Result<f64, SimError> {
        let momentum = self.momentum(velocity)?;
        let energy = 0.5 * (0..DOFS).map(|i| velocity[i] * momentum[i]).sum::<f64>();
        if !energy.is_finite() {
            return Err(SimError::NonFinite("ground kinetic energy"));
        }
        if energy < 0.0 {
            return Err(SimError::InvalidInput("ground kinetic energy"));
        }
        Ok(energy)
    }

    /// J M^-1 J' with one evaluation per triangle entry; explicitly copying the symmetric
    /// half prevents reduction-order differences between mirrored row/column evaluations.
    pub fn effective_mass(&self, rows: &Jacobian) -> Result<solver::Matrix, SimError> {
        let mut matrix = [[0.0; solver::ROWS]; solver::ROWS];
        for i in 0..solver::ROWS {
            let response = self.response(rows[i])?;
            for j in i..solver::ROWS {
                let value = (0..DOFS).map(|k| rows[j][k] * response[k]).sum::<f64>();
                if !value.is_finite() {
                    return Err(SimError::NonFinite("ground effective mass"));
                }
                matrix[i][j] = value;
                matrix[j][i] = value;
            }
        }
        Ok(matrix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(caster: bool) -> Mass {
        let wheel = Rotor { axis: [0.0, -1.0, 0.0], inertia: 0.4 };
        Mass::new(
            1000.0,
            [12.0, 0.1, 0.0, 0.1, 15.0, 0.2, 0.0, 0.2, 18.0],
            [Rotor { axis: vfs_core::math::unit([0.2, -1.0, 0.15]), ..wheel }, wheel, wheel],
            caster.then_some(Rotor { axis: [0.0, 0.0, 1.0], inertia: 0.06 }),
        )
        .unwrap()
    }

    #[test]
    fn the_schur_inverse_reconstructs_every_generalized_impulse() {
        let mass = example(true);
        for coordinate in 0..DOFS {
            let mut impulse = [0.0; DOFS];
            impulse[coordinate] = 1.0;
            let reconstructed = mass.momentum(mass.response(impulse).unwrap()).unwrap();
            for i in 0..DOFS {
                assert!(
                    (reconstructed[i] - impulse[i]).abs() < 1e-12,
                    "coordinate{coordinate}, row{i}: {}",
                    reconstructed[i]
                );
            }
        }
    }

    #[test]
    fn internal_wheel_and_caster_impulses_preserve_total_body_angular_momentum() {
        let mass = example(true);
        for rotor in 0..4 {
            let mut velocity = [0.0; DOFS];
            velocity[6 + rotor] = 10.0;
            let before = mass.momentum(velocity).unwrap();
            let mut impulse = [0.0; DOFS];
            impulse[6 + rotor] = -0.1;
            let delta = mass.response(impulse).unwrap();
            let after_velocity = std::array::from_fn(|i| velocity[i] + delta[i]);
            let after = mass.momentum(after_velocity).unwrap();
            assert!(delta[3..6].iter().any(|v| v.abs() > 1e-6), "airframe reaction is real");
            for i in 3..6 {
                assert!((after[i] - before[i]).abs() < 1e-12, "rotor{rotor}, row{i}");
            }
            assert!(mass.kinetic_energy(after_velocity).unwrap() < mass.kinetic_energy(velocity).unwrap());
        }
    }

    #[test]
    fn impulse_work_equals_the_full_body_plus_rotor_kinetic_energy_change() {
        let mass = example(true);
        let velocity: Velocity = std::array::from_fn(|i| (i as f64 - 3.0) * 0.3);
        let impulse: Velocity = std::array::from_fn(|i| (i as f64 - 5.0) * 0.1);
        let delta = mass.response(impulse).unwrap();
        let after = std::array::from_fn(|i| velocity[i] + delta[i]);
        let measured = mass.kinetic_energy(after).unwrap() - mass.kinetic_energy(velocity).unwrap();
        let work = (0..DOFS).map(|i| impulse[i] * (velocity[i] + 0.5 * delta[i])).sum::<f64>();
        assert!((measured - work).abs() < 1e-10, "{measured} vs{work}");
    }

    #[test]
    fn the_contact_operator_is_exactly_symmetric_and_keeps_rotor_body_coupling() {
        let mass = example(true);
        let rows: Jacobian = std::array::from_fn(|i| std::array::from_fn(|j| f64::from(u8::from(i == j))));
        let matrix = mass.effective_mass(&rows).unwrap();
        for (i, row) in matrix.iter().enumerate() {
            for (j, value) in row.iter().enumerate() {
                assert_eq!(value.to_bits(), matrix[j][i].to_bits());
            }
        }
        assert!(matrix[4][6].abs() > 1e-4, "braking must couple into the body reaction");
    }

    #[test]
    fn invalid_mass_axes_and_uninstalled_caster_coordinates_are_rejected() {
        let wheel = Rotor { axis: [0.0, -1.0, 0.0], inertia: 0.4 };
        assert!(Mass::new(1000.0, [0.1, 0.0, 0.0, 0.0, 0.1, 0.0, 0.0, 0.0, 0.1], [wheel; 3], None).is_err());
        assert!(
            Mass::new(
                1000.0,
                [12.0, 0.0, 0.0, 0.0, 15.0, 0.0, 0.0, 0.0, 18.0],
                [Rotor { axis: [0.0, -2.0, 0.0], ..wheel }; 3],
                None
            )
            .is_err()
        );
        let mass = example(false);
        let mut impulse = [0.0; DOFS];
        impulse[9] = 1.0;
        assert!(mass.response(impulse).is_err());
    }
}
