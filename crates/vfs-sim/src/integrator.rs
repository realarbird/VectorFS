//! Classical RK4; every stage evaluates its own state and time.
use crate::error::SimError;
pub fn rk4<const N: usize, F>(
    state: &[f64; N],
    time: f64,
    dt: f64,
    mut derivative: F,
) -> Result<[f64; N], SimError>
where
    F: FnMut(f64, &[f64; N]) -> Result<[f64; N], SimError>,
{
    if !time.is_finite() || !dt.is_finite() || dt <= 0.0 {
        return Err(SimError::InvalidTimestep);
    }
    let stage = |k: &[f64; N], h: f64| std::array::from_fn(|i| state[i] + h * k[i]);
    let k1 = derivative(time, state)?;
    let k2 = derivative(time + dt / 2.0, &stage(&k1, dt / 2.0))?;
    let k3 = derivative(time + dt / 2.0, &stage(&k2, dt / 2.0))?;
    let k4 = derivative(time + dt, &stage(&k3, dt))?;
    let result = std::array::from_fn(|i| state[i] + (dt / 6.0) * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]));
    if !result.iter().all(|v| v.is_finite()) {
        return Err(SimError::NonFinite("RK4 state"));
    }
    Ok(result)
}
