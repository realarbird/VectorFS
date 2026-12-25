//! What reaches the panel from outside the aircraft. Whoever flies it works these out, from the
//! world's stations and its magnetic field; this crate knows neither.

/// What the aircraft's antennas and compass have to go by where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Signals {
    /// Magnetic variation, degrees, east positive: true = magnetic + variation.
    pub variation_deg: f64,
    /// The Earth's magnetic field along the ground, nanotesla.
    pub field_nt: f64,
}

impl Default for Signals {
    /// A place where magnetic north is true north, with a field like the northern US's.
    fn default() -> Self {
        Self { variation_deg: 0.0, field_nt: 20_000.0 }
    }
}

/// Below this much level field a compass card has nothing to turn it, and up to the second it's
/// sluggish: NOAA's limits for the World Magnetic Model, round the magnetic poles.
const COMPASS_DEAD_NT: f64 = 2_000.0;
const COMPASS_WEAK_NT: f64 = 6_000.0;

impl Signals {
    /// `true_deg` by the compass, degrees from 0 to 360.
    pub fn magnetic(&self, true_deg: f64) -> f64 {
        vfs_core::math::wrap360(true_deg - self.variation_deg)
    }

    /// How many times slower than usual the compass card turns; `None` where it doesn't.
    pub(crate) fn compass_lag(&self) -> Option<f64> {
        let pull = (self.field_nt - COMPASS_DEAD_NT) / (COMPASS_WEAK_NT - COMPASS_DEAD_NT);
        (pull > 0.0).then(|| 1.0 / pull.min(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_compass_slows_and_stops_near_the_magnetic_poles() {
        let lag = |field_nt| Signals { field_nt, ..Signals::default() }.compass_lag();
        assert_eq!([lag(50_000.0), lag(6_000.0)], [Some(1.0); 2]);
        assert_eq!(lag(4_000.0), Some(2.0));
        assert_eq!([lag(2_000.0), lag(0.0)], [None; 2]);
    }

    #[test]
    fn magnetic_is_true_less_an_easterly_variation() {
        let east = Signals { variation_deg: 10.0, ..Signals::default() };
        assert_eq!((east.magnetic(190.0), east.magnetic(5.0)), (180.0, 355.0));
    }
}
