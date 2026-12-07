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

All six pass, every substep solving.

1. Parked: loads 2 236, 4 578 and 4 541 N (nose, left, right), 11 355 N against a weight of
   11 346 N; asphalt, inferred, on every wheel; the mains holding, the nose released; slip
   ratios within 7.5e-13 and lateral slip within 4.7e-15 m/s; the nosewheel at 0.0033 rad.
2. Rolling at 15 kt: every brake released; slip ratios within 1.2e-10; lateral slip about
   9e-6 m/s on each wheel.
3. Braking from 15 kt: for the 552 ticks above 1 m/s both mains' brakes slide and their slip
   ratios stay within 2.7e-7; stopped, both hold.
4. Touchdown at 15 kt: the mains meet the ground in the first tick (5 cm is about the
   static compression they lost) with slip ratio -1.000, the stopped wheel's value; the
   nose meets it at the fourth tick at -1.004; every slip ratio is back within 1e-3 after the
   sixth tick (0.05 s). With contact in the first tick, the check's "before the first
   contact" is empty here; check 6 covers a wheel clear of the ground.
5. Full right pedal at 5 kt: the nosewheel at 0.160 rad, right, and the heading 2.26 rad
   further right after 10 s.
6. Lifted 1 m: no contact, no material, zero loads and slips on every wheel.

A mutation is caught: the slip ratio's sign reversed fails the touchdown check.

`Taxi::observe` derives the frame from `bind` and `support` at the accepted state and the
assembly's own row speeds (with and without the wheels' spins); it reads the state and the
tick's controls and changes nothing.
