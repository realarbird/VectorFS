# Simulation architecture

*A record of the web build, removed from the tree in M8 part 8 (docs/design/m8-web-retire.md). The code it describes is at the `web-final` tag, and at `a30c6a97`, the removal's parent.*

## State, frames and units

The physics module never reads the DOM or awaits network I/O. JavaScript numbers and packed `Float64Array` values carry the integrated state. Position and Earth-relative translational velocity use ECEF metres and metres per second. Body axes are forward/right/down. The Hamilton scalar-first quaternion maps body vectors into ECEF. Angular velocity is inertial body angular velocity expressed in body axes. Latitude/longitude are radians; heading sensors and UI target headings are degrees true. Euler angles are display and guidance outputs only.

`AircraftDefinition` supplies components, dimensional reference values, mass/inertia, engine/propeller, suspension, control limits, speeds and provenance. `EnvironmentSnapshot` supplies a resident synchronous terrain sampler, weather, UTC epoch and deterministic turbulence seed. `SensorFrame` is the shared interface for ADC, AHRS, GPS, engine and validity measurements. Display conversion is at the UI boundary.

Ellipsoid height is geometric WGS84 altitude. MSL altitude subtracts EGM96 undulation. AGL subtracts the shared resident contact surface. Pressure altitude inverts the standard pressure profile; indicated altitude uses selected QNH. The layered ISA uses geopotential height, hydrostatic pressure, ideal gas density and temperature-dependent sound speed/viscosity. Temperature deviation changes the column consistently.

## Integration and force evaluation

The outer clock is exactly 1/120 s. Each RK4 derivative evaluation recomputes local airflows, atmosphere, aerodynamic loads, propulsion, fuel-dependent mass/CG/inertia and actuator/shaft/wheel derivatives. Forces are built in body axes, then rotated to ECEF. ECEF acceleration adds apparent WGS84 normal gravity and `-2 Ω × v`; centrifugal acceleration is already included in apparent gravity. Quaternion propagation uses body rate minus Earth rotation transformed into body axes. Accepted steps normalize the quaternion.

Within 2 m CG AGL the contact mode switches to four 1/480 s RK4 steps; it stays active until above 3 m. The stiff tire bristle relaxation uses exact exponential half-steps around each contact RK4 step (Strang splitting). This avoids explicit stiffness instability. Fourth-order convergence is claimed only for smooth RK4 problems, not the nonsmooth contact/splitting system.

Four lifting components use local velocity including angular motion, tail propwash/downwash and deflections. A continuous separated-flow polar limits lift and adds post-stall drag and pitching response. Ground effect is bounded. The airframe includes fuselage/gear drag and damping. The fixed-pitch propeller uses advance-ratio thrust/torque curves; shaft inertia supplies RPM lag and reaction/gyroscopic moments. Fuel burn changes mass distribution. Gear uses three spring/damper contacts, rotating wheels, static/dynamic friction, rolling resistance, nose steering and differential brakes. Additional scrape contacts bound belly/tail/wingtip penetration. This is not a structural damage model.

## Worker and presentation

One worker owns the simulation and autopilot. A wall-time accumulator advances fixed ticks; rendering interpolates accepted poses and cannot alter the timestep. Suspension discards elapsed wall time and pauses. Terrain must be resident at the pinned contact zoom (or a fully patched runway) before advancing. Visual LOD is independent. Main and worker have separate elevation instances; both apply the identical geoid and runway patch rules.

A single presentation loop draws Cesium and Three. The Three camera is at zero and eye-relative ECEF transforms are calculated before Float32 upload. A depth-only shared terrain proxy provides local occlusion. No private Cesium engine interfaces are used. See `world.md` for measured surface agreement and occlusion limits.

The autopilot is cascaded PID guidance with actuator bounds, integrator anti-windup and mode capture. HDG controls bank; ALT and VS control pitch with airspeed priority; throttle assistance controls IAS. Large manual control input, excessive attitude, stall/contact conditions and invalid measurements disconnect it.

## Replay and data

Version-1 recordings contain the aircraft-definition hash, exact timestep, initial integrated state including contact/RNG fields, environment UTC/seed, runway patch-set hash and tick-indexed controls/weather/autopilot events. Import validates state shape, numeric bounds, controls, weather, modes, event order, duration and terrain compatibility before mutation. Identical recordings reproduce bit-for-bit in one build/runtime. Cross-browser comparisons require tolerances. The hash is a compatibility identifier, not a cryptographic signature. DEM tiles are immutable source inputs but are not embedded in replay; use the same resident terrain data when comparing runs.

Snapshots, including actual flight context, are broadcast to detached displays; a detached display never creates a second physics worker. CSV export contains measured SI telemetry with explicit column units. Hardware and transport adapters are isolated under `src/platform`.
