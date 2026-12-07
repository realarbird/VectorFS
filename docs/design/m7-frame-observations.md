# M7 frame observations (slice 1)

Claude, 7 December 2026. Test-only, like the rest of M7. flight-model-m7.md ("Shared
contracts, recording and compatibility") gives each wheel a derived frame value for sound
and rendering, `vfs_core::flight_model::WheelContactFrame`: contact, resolved material,
longitudinal slip ratio, lateral slip speed, brake mode and actual steering angle. They
are observations; nothing in them advances physics. This note defines how the taxi harness
derives them, and the checks below were frozen before any ran. The live adapter will
publish them; Antigravity reviews the definitions with the code.

## Definitions

Each is taken at the end of a tick, from the accepted state and the surfaces under the
wheels at that pose (`Taxi::bind`), in the stable gear order.

- `contact`: the wheel has a surface within the contact band and its strut carries load.
- `material`, `material_inferred`: the material resolved for the wheel's surface, when one
  was queried (within the contact band); none above it.
- `normal_load_n`: the strut's load at that pose (`support`), zero out of contact.
- `longitudinal_slip_ratio`: with `v` the tread's ground-relative speed along the wheel's
  forward direction (the airframe's and, for the nosewheel, the caster's swing, at the point
  where the tyre's rows measure slip) and `w` the tread's speed from the wheel's spin
  (spin times radius, positive rolling forwards), `(w - v) / max(|v|, |w|, r)`, `r` the
  profile's slip-ratio reference speed (0.5 m/s). Positive is overspeed; a stopped wheel on
  a moving aircraft reads -1, and the ratio stays within [-2, 2]. Zero out of contact.
- `lateral_slip_speed_mps`: the tread's ground-relative speed along the wheel's right,
  positive to the right. Zero out of contact.
- `brake_mode`: released when the wheel's brake command is zero or it has no brake;
  otherwise holding when the accepted state says the brake holds its rotor, else sliding.
- `steering_angle_rad`: the nosewheel's caster angle, positive right; zero for the mains.

## Checks

On level asphalt with the trainer at full fuel, each case from the harness's existing
setups:

1. Parked on full brakes at idle, after 5 s: every wheel in contact on inferred asphalt;
   the loads sum to within 5% of the aircraft's weight; the mains' brakes holding and the
   nose's released; every slip ratio within 1e-3 and lateral slip within 1e-3 m/s; the
   steering angle within 0.01 rad.
2. Straight at 15 kt under the throttle hold, after 25 s: every wheel in contact, every
   brake released, every slip ratio within 1e-3 (the tyres roll without slipping).
3. From 15 kt, engine cut and full brakes: while the ground speed is above 1 m/s, both
   mains' brakes sliding and their slip ratios within 1e-3 (these brakes can't lock a
   rolling wheel on asphalt); once stopped, both holding.
4. Touchdown at 15 kt, the aircraft lifted 5 cm, sinking at 0.5 m/s, its wheels stopped,
   brakes off: before the first contact, no wheel in contact and every load zero; at each
   main's first tick in contact its slip ratio below -0.5; within 1 s, every slip ratio
   back within 1e-3.
5. Full right pedal at 5 kt, after 10 s: the nosewheel's steering angle positive, and the
   heading increasing (turning right).
6. Lifted 1 m: no contact, no material, zero loads, slip and lateral speeds.

Every tick of every case must solve.

## Results

Not yet run.
