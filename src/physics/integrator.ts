export type Derivative = (time: number, state: Float64Array) => Float64Array;
/** Classical Runge–Kutta 4. Caller supplies a pure derivative; no frozen force evaluations. */
export function rk4(state: Float64Array, time: number, dt: number, derivative: Derivative): Float64Array {
  const stage = (k: Float64Array, h: number) => state.map((v, i) => v + h * k[i]);
  const k1 = derivative(time, state),
    k2 = derivative(time + dt / 2, stage(k1, dt / 2)),
    k3 = derivative(time + dt / 2, stage(k2, dt / 2)),
    k4 = derivative(time + dt, stage(k3, dt));
  return state.map((v, i) => v + (dt / 6) * (k1[i] + 2 * k2[i] + 2 * k3[i] + k4[i]));
}
