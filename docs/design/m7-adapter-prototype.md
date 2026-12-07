# M7 adapter prototype: the proposed tick in the harness (slice 1)

Claude, 7 December 2026. Test-only, like the rest of M7. m7-live-adapter.md proposes how the
contact branch would run inside `SimulationEngine`. Its step 2 keeps admission refused and
proves the tick with a test-only constructor. This note defines that prototype in the taxi
harness. The checks below were frozen before any ran. It answers part of the proposal's
second question (the engine, fuel and surfaces per substep) with evidence rather than
argument. Antigravity reviews it with the proposal.

## The prototype

`Taxi::live` builds the harness on the systems trainer (`trainer_with_systems`, its systems
initialized running) with the frozen profile, on the harness's analytic plane. Its tick follows
the proposal's sections 3 and 4:

- It reads only the public state (`SimulationState`) and the ground memory
  (`GroundHandlingState`), and writes only them. The integrator's state is rebuilt from them at
  the start of every tick (wheel rotation angles zero) and kept afterwards for observation only.
- The legacy contact-mode decision. Out of contact mode it calls the legacy airborne advance
  (`dynamics::advance_with_autopilot`), clears the mode bits and holds the steering memory.
- In contact mode, four 1/480 s substeps. Each one runs M3's `systems::prepare`, then the
  harness's loads and the integrator's substep. Then it advances the engine, fuel and control
  surfaces over the substep from the legacy rates at the new pose, and runs
  `systems::allocate` and `finish`. Finally the crash check: the CG within 0.4 m of the surface.
- The brakes take M3's parking brake as the legacy evaluator does: a main's command is at
  least 1 while it's set.
- A failure in any substep leaves the public state and memory as they were.

The harness's own tick (the systems-less trainer, its state carried between ticks, the
engine advanced once a tick) stays as it is, and every existing test keeps using it. In the
prototype, controls without a systems command take the running command the taxi was
initialized with, a test convenience.

## Checks

1. Airborne: the systems trainer trimmed at 1 000 m over the plane at 50 m/s, flown 60 s
   with a fixed schedule of elevator, aileron, rudder and throttle. Every tick's public state
   equals `advance_with_autopilot`'s from the same state, bit for bit (the 25 packed words,
   the time and the systems state), and the memory keeps its mode bits clear and its steering
   unchanged.
2. Resume: on the level with full fuel, 5 s parked on full brakes at idle, then brakes off and
   the steering gate's 5 kt hold for 15 s, then full right pedal for 10 s. A second taxi made
   at 10 s from only the first's public state and memory, with the hold's integral copied,
   matches it bit for bit at every tick to the end.
3. A failed tick: a fault injected (test-only) at the third substep of the tick at 10 s
   fails it and leaves the public state and memory bit for bit as they were. The next tick
   then matches, bit for bit, a twin that never tried the failed one.
4. The harness's gates rerun through the prototype with their frozen windows, the tests'
   own assertions unchanged: static hold (idle, no fuel, run-up, full power and the grades),
   steering at 5 kt (both ways, without and with the inside brake), shimmy (rolling, into
   the stops and parked), and energy with the engine off (for the prototype the mixture
   also goes to cut-off, so the systems engine can't relight).

Not rerun: the grade that full power overpowers, since whether it does depends on the
engine's thrust. The halving gate is also not rerun, because the prototype has no eight-substep
policy. Nor are the bumps, KJAC and frames, which wait for the roughness chart and the
world's materials (the proposal's questions). Every tick of every case must solve.

## Results

Every check passes, and every substep of every case solves.

1. Airborne: 60 s between 745 and 1 008 m, every tick's public state bit for bit the legacy
   advance's, and the memory unchanged.
2. Resume: the taxi resumed at 10 s matches the first at every tick to 30 s, bit for bit;
   the largest residual is 5.3e-9 m/s.
3. A failed tick: the fault at the third substep fails the tick, after two substeps and
   their systems had run, and leaves the public state and memory as they were. The next tick
   matches the twin's.
4. The gates, beside the harness's own runs of them:

| Gate | Harness | Prototype |
| --- | --- | --- |
| Static hold, level: drift at idle, run-up, full power (m) | 8.68e-6, 1.02e-5, 1.54e-5 | 8.54e-6, 1.02e-5, 1.54e-5 |
| Static hold, no fuel: drift (m) | 2.24e-5 | 2.25e-5 |
| Static hold, the four grades: drift (m) | 4.31e-6 to 2.26e-5 | 4.31e-6 to 2.26e-5 |
| Engine at idle, run-up, full power (rpm) | 691, 1 810, 2 344 | 691, 1 810, 2 344 |
| Steering at 5 kt, right then left, free and inside brake (m) | 10.268, 4.592; 10.228, 4.357 | 10.268, 4.592; 10.228, 4.357 |
| Shimmy: kicked 5 degrees, the envelope 5 to 10 s after it | within 0.001 degrees at every speed | the same |
| Energy with the engine off: the largest share of the allowance | 0 in every case | 0 in every case |

The steering radii agree to 2e-7 m and the energy totals to 0.1%. The per-substep engine,
fuel and surfaces (the proposal's second question) move nothing the gates measure by more
than that.

One difference shows in the energy gate's 0 kt cases. Before them, the gate's setup closes the
throttle for 25 s at rest. The systems-less trainer's engine stops with the throttle closed. The
systems trainer's idles, so its aircraft creeps, and those cases start at 0.149 m/s rather
than at rest. They give up 0.5 to 7.9 J where the harness's give up 0.0 to 1.3 J, and still
never add any. The gate still passes, but these cases aren't the "at rest" the gate means for
the systems trainer. A gate written for the systems trainer would park it on its brakes first.

Two mutations are caught. Skipping the restore after a failed tick fails check 3. Reading the
caster's rate from the carried integrator state, rather than the memory, fails check 2.

The prototype is `Taxi::live` and its tick in `ground/taxi.rs`, with the integrator's
`check` and `substep` opened to the harness. The gates rerun through a per-test switch
(`through_the_prototype`), their bodies unchanged except that the kick and the touchdown
commit the state they set into the public state and memory. That commit is a no-op for the
harness's own tick.

## Checks on rough ground

Added after checks 1 to 4 had run, and frozen before these ran. They take the prototype onto
the bumps gates' rough ground. That ground is still the harness's, charted on its plane, so
these checks say nothing about the live roughness chart (the proposal's third question).

5. Resume across a material edge: the crossing gate's setup with the edge at 30 degrees, the
   prototype taxi under that gate's 15 kt hold for 50 s. A second taxi made from only the
   first's public state and memory, with the hold's integral, 1 s before the first wheel
   reaches grass in the first run, matches it bit for bit through every wheel's crossing to
   the end.
6. The bumps gates rerun through the prototype with their assertions unchanged: grass shaking
   harder than asphalt, the engine-off energy on rough grass, the crossing at 90 and 30
   degrees, and the parked hold on rough grass.

### Results on rough ground

Both pass, and every substep solves.

5. Resume across the edge: the first wheel reaches grass at 36.067 s (the right main), then
   the nose at 36.158 s and the left main at 36.683 s. The taxi resumed at 35.067 s matches
   the first bit for bit through all three crossings to 50 s, with the largest residual
   1.3e-7 m/s.
6. The bumps gates through the prototype print the same values as the harness's own runs of
   them at their printed precision. That covers the vertical shake at every speed on both
   materials (0.050 to 1.026 m/s² RMS), each wheel's crossing time at 90 and 30 degrees, and
   the engine-off work on rough grass (every case at most 0 of its allowance, the totals within
   0.2 J). Parked on rough grass, it drifts 1.95e-4 m against the harness's 1.94e-4 m. Both
   show the same single unloaded and sliding tick at 30 kt on grass, which that gate allows
   (it requires every wheel loaded on asphalt).

## Take-off and landing

Added after checks 1 to 6, and frozen before these ran through the prototype. No check has
crossed between the legacy airborne path and the contact branch yet. These two do, under a
scripted pilot. The pilot uses the acceptance tests' pitch pilot, runway heading hold and wing
leveler, and was tuned on the legacy model only. Its first version had no wing leveler, so the
aircraft banked away after lift-off. It also landed flapless at 65 kt and floated; the frozen
version lands with full flaps at 55 kt.

- Take-off: on the level with full fuel, heading north. 5 s on the brakes at idle, then 5 s at
  full throttle on them, then the brakes are released. The elevator stays neutral until 51 kt
  over the ground, then the pitch pilot holds 8 degrees. The heading and wings are held.
- Landing: trimmed level at 55 kt with the CG 30 m above the plane, full flaps selected. The
  throttle holds 55 kt and the pitch pilot a 1.5 m/s descent, 0.4 m/s below 5 m. Once the CG
  is within 1.45 m of the ground: idle, the pitch held at 4 degrees, and 2 s later full
  brakes and the elevator neutral. The heading and wings are held.

7. Take-off through the prototype: every substep solves inside the residual gate (1e-6 m/s)
   and the aircraft never crashes. The CG climbs 50 ft (15.24 m) above its start within 70 s.
   Contact mode ends on the way, and from the tick it ends every mode bit in the memory is
   clear.
8. Landing through the prototype: every substep solves inside the residual gate, the aircraft
   never crashes, and no strut passes its travel at any tick's end. Contact mode begins once
   and never ends. The aircraft comes to rest (under 0.3 m/s) within 120 s.

Reported beside the legacy model's flights, not gated: lift-off, the 50 ft point, the ground
roll, touchdown speed and sink, and the stop. Those are slice 4's calibration, not the
adapter's.

### Results of the take-off and landing

Both pass, and every substep solves.

7. Take-off: the largest residual is 2.5e-9 m/s and nothing crashes. The CG is 50 ft up at
   45.88 s. Contact mode ends at 38.49 s, and every mode bit in the memory stays clear from
   then on.
8. Landing: the largest residual is 1.7e-7 m/s, nothing crashes and no strut passes its
   travel. Contact mode begins at 15.31 s and holds to the end. The aircraft is at rest (under
   0.3 m/s) at 34.13 s.

Beside the legacy model's flights of the same scripts:

| | Legacy | Prototype |
| --- | --- | --- |
| Take-off: lift-off (the CG 0.3 m up) | 34.17 s, 35.2 m/s | 36.55 s, 35.2 m/s |
| Take-off: ground roll from the brakes' release | 454 m | 486 m |
| Take-off: 50 ft | 43.51 s, heading -1.53 degrees | 45.88 s, heading -1.55 degrees |
| Landing: touchdown (the CG within 1.45 m) | 15.81 s, 27.2 m/s, sink up to 1.09 m/s | the same |
| Landing: at rest | 36.07 s after a 267 m roll | 34.13 s after a 247 m roll |

The landing is identical to the legacy model's until contact mode begins, at 2 m, since the
airborne path is the legacy one. The prototype's take-off roll is 32 m (7%) longer, and its
landing roll 20 m shorter on the same brakes. Neither is gated here: they are the frozen
profile's rolling resistance, tyres and brakes against the legacy contact model, which slice 4
calibrates against the handbook.

## The take-off roll, decomposed

Defined before it ran. A measurement, not a gate: it locates the 32 m by which check 7's
take-off roll through the prototype exceeds the legacy model's, for slice 4's calibration to
start from. Nothing in the profile or the pilot changes.

- The flights: check 7's script on the legacy model and through the prototype, from the
  brakes' release at 10 s to lift-off (the CG 0.3 m up).
- Each tick: the ground speed along the runway (north, the heading held), and the tick's
  along-runway acceleration from its change. The aerodynamic and propulsive force: the legacy
  evaluator on the gearless trainer (the prototype's own mask) at the tick's starting state
  with its controls, along the runway. The ground's share: the mass times the acceleration,
  less that force (the plane is level, so gravity has no share along it).
- Reported in 5 m/s bands of ground speed, for each model: the time and distance in the band,
  the mean aerodynamic-and-propulsive and ground forces along the runway, the mean pitch
  attitude and the mean propeller speed. And the same from rotation (the pitch pilot's start,
  51 kt) to lift-off.

Results (`the_take_off_roll_decomposed`, in `ground/taxi.rs`). After the first run one derived
column was added to the printout, nothing else: the support the ground must give, the weight
less the aerodynamic-and-propulsive force's upward share, so the ground's share can be read as
a coefficient of it.

| Ground speed | Legacy: time, distance | Prototype: time, distance | Air, both | Ground: legacy | Ground: prototype |
| --- | --- | --- | --- | --- | --- |
| 0-5 m/s | 3.29 s, 8.4 m | 3.85 s, 9.5 m | +1 746 N | -40 N (0.0035) | -239 N (0.0208) |
| 5-10 m/s | 3.17 s, 23.8 m | 3.58 s, 26.8 m | +1 865 N | -46 N (0.0040) | -250 N (0.0216) |
| 10-15 m/s | 3.07 s, 38.3 m | 3.43 s, 42.9 m | +1 942 N | -52 N (0.0044) | -257 N (0.0220) |
| 15-20 m/s | 3.02 s, 52.8 m | 3.39 s, 59.4 m | +1 972 N | -57 N (0.0048) | -264 N (0.0224) |
| 20-25 m/s | 3.06 s, 68.9 m | 3.43 s, 77.3 m | +1 951 N | -60 N (0.0051) | -268 N (0.0227) |
| 25-30 m/s | 3.67 s, 101.7 m | 3.93 s, 108.6 m | +1 617 N | -43 N (0.0072) | -150 N (0.0247) |
| 30-35 m/s | 4.67 s, 152.3 m | 4.72 s, 153.9 m | +1 259 N | -23 N | -36 N |
| 35-40 m/s | 0.22 s, 7.6 m | 0.21 s, 7.3 m | +1 060 N | -1 N | 0 N |

The ground's share is given with its coefficient of the support (11.5 to 11.8 kN on the roll,
falling as the wing lifts after rotation). The aerodynamic-and-propulsive force agrees within
5 N in every band, the pitch within 0.11 degrees and the propeller speed within 1 rpm. From
rotation (51 kt) to lift-off the two take 7.79 s and 241.8 m against 7.99 s and 247.5 m. The
whole difference is the ground's: about 200 N more resistance through the prototype before
rotation, where 26.3 of the 32.0 m accumulate, and less after it as the wing takes the weight
(5.7 m).

The legacy model's tyre loses its rolling resistance. Its longitudinal force has the same
0.018 rolling term, but that force also drives the wheel (`drive = -fx r - 0.02 omega`), so in
free rolling the bristle and slip terms settle the force at what the wheel's spin-up and its
bearing need. On the trainer's wheels (nose 0.4 kg m^2 at 0.23 m, mains 0.8 at 0.3) that's
25.3 a N for spin-up and 0.82 v N for the bearings: 39 N at 0-5 m/s and 60 N at 20-25 m/s,
against 40 N and 60 N measured. The prototype's wheels have the same spin-up and the same
bearing drag (`support.rs`), and its rolling resistance is a torque on the wheel against its
spin, which the tyre carries to the airframe: 0.018 of the support. At 20-25 m/s that's 212 N
of rolling, 18.5 N of bearing drag and 37 N of spin-up, 268 N against 268 N measured (at
0-5 m/s, 242 N against 239 N). So
the prototype's longer roll is the profile's rolling resistance doing what the legacy model's
can't. Slice 4 calibrates the roll against the handbook; this says which term to look at, and
that the legacy roll isn't the reference to match.

## Question 1, measured: what the sensors would read

The proposal's first question is which contact force `sensors::read_sensors` should take for an
M7 state. That force sets the cockpit's slip ball, `atan2(Fy, max(1, -Fz))`, and its load factor,
`-Fz / (m g)`, where F is the body-axis force on the airframe without gravity. The systems only
take the fuel flow from that call, so they don't depend on the answer. This is a measurement,
not a gate: nothing in it passes or fails. It was defined before it ran.

The two candidates, computed on the prototype:

- Smooth (the proposal's section 5): the masked aerodynamic and propulsive force plus the
  struts' support, with its rolling resistance, at the accepted state.
- Mean: the tick's mean, over its four substeps, of the force the integrator applied. At each
  substep's start, that's the masked aerodynamic and propulsive force and the struts' support,
  plus the tyres' and brakes' solved impulses divided by the substep's length. It's expressed in
  body axes at the accepted attitude.

Beside them is the legacy model flying the same script, read as the cockpit reads it today
(the legacy evaluator's force at each tick's state). In the turn, the kinematic lateral
acceleration (ground speed times yaw rate) is shown as well.

1. Parked: on the level with full fuel, 5 s at idle on full brakes. The mean slip and load
   factor over the last 2 s.
2. Turning: the resume check's script (parked 5 s, the 5 kt hold, full right pedal from 20 s)
   to 30 s. The mean slip and load factor over its last 5 s.
3. Braking: from rest, the hold at 15 kt for 25 s, then idle and full brakes for 15 s. The
   largest and RMS tick-to-tick change in slip and load factor while braking, and the readings
   at the end.
4. Rough grass: grass everywhere on the bumps gates' rough ground, from rest, the hold at
   15 kt for 25 s. The load factor's RMS about its mean over the last 10 s, and its largest
   tick-to-tick change. The prototype only, since the legacy model's plane has no roughness.
5. Touchdown: check 8's landing. The largest load factor and the widest slip in the 2 s after
   contact mode begins.

### What it read

Every tick solved. Slip is in degrees, positive right; L is the load factor.

| Scenario | Legacy | Smooth | Mean |
| --- | --- | --- | --- |
| Parked, the last 2 s | +0.01, L 0.998 | +0.01, L 0.999 | +0.01, L 0.998 |
| Turning, the last 5 s | +23.87, L 0.989 | +0.17, L 0.999 | +4.54, L 0.997 |
| Braking: the largest tick-to-tick change in L | 0.008 | 0.002 | 0.005 |
| Rough grass: tick-to-tick slip change, largest and RMS | (no roughness) | 0.06, 0.023 | 1.66, 0.540 |
| Rough grass: L's RMS about its mean, largest tick change | (no roughness) | 0.0526, 0.036 | 0.0523, 0.037 |
| Touchdown, 2 s: the largest L and the widest slip | 2.284, 14.06 | 2.232, 0.36 | 2.264, 13.06 |

- Turning: the prototype's turn has a kinematic lateral acceleration of 0.735 m/s², a ball of
  +4.29 degrees. The mean reads +4.54 degrees, and the smooth candidate +0.17, a centred ball
  in a turn that pushes the airframe sideways at 0.075 g. The legacy model turns far tighter
  on the same script (4.11 m/s², a ball of +22.75 degrees) and its reading follows its own
  turn.
- Braking: the slip doesn't move in either candidate, and neither is noisy in the load
  factor. The prototype stops in 5.84 s, the legacy model in 9.29 s.
- Rough grass: both carry the bumps' load factor the same way, since the struts carry them.
  The mean's ball jitters with the tyres' lateral reactions, 0.54 degrees RMS from tick to
  tick, against 0.023 for the smooth candidate.
- Touchdown: both match the legacy model's load factor peak to within 0.05. The smooth
  candidate misses the side load the legacy model shows, 0.36 degrees against 14.06. The mean
  shows it at 13.06 degrees.

So the smooth candidate would keep the ball centred in every ground turn and at touchdown,
where today's cockpit shows it swinging. That would be wrong. The mean's cost is the ball's jitter on rough
ground, at 120 Hz. A ball is a damped instrument, and how the cockpit's ball filters its input
is the display's business. This changes the proposal's answer to its first question. The
proposal now recommends the mean (m7-live-adapter.md, section 5).

### What the cockpit shows of the jitter

Measured afterwards, for the second half of question 1 (does the jitter need damping before the
display?). Not a gate, and not committed: a scratch test dumped each tick's slip and load factor
from both candidates on the prototype at 15 kt on rough grass (the last 10 s of 25, as above), at
15 kt on smooth asphalt, and through check 8's touchdown (from 1 s before contact mode begins to
5 s after), and a script ran them through the displays' own arithmetic at 120 and 60 frames a
second.

The native cockpit draws the slip ball in one place, the turn coordinator
(`vfs-avionics`, `steam_gauges.rs`), from `InstrumentReadings::slip_ball`, which already follows
the sensors' slip through a first-order lag of 0.18 s (`state.rs`), stepped each frame. The
pilot's head sway (`vfs-app`, `cockpit.rs`, `HeadMotion`) takes the raw slip through its own
1.6 Hz spring. The detached PFD (`displays.rs`) draws its ball from the raw slip, but only a
test builds that panel; the app doesn't show it.

| Rough grass, 15 kt | Smooth | Mean |
| --- | --- | --- |
| Slip, RMS about its mean | 0.19 deg | 2.35 deg |
| Slip, RMS from tick to tick | 0.023 deg | 0.54 deg |
| Turn coordinator's ball, RMS | 0.016 | 0.094 |
| Its ball, RMS from frame to frame at 60 frames a second | 0.002 | 0.030 |
| Head's side sway, RMS | 0.07 mm | 0.36 mm |

The ball's unit is its scale on the dial: one is 0.18 of the dial's radius, two and a half
times the ball's own radius. So through the mean the ball wanders about a quarter of its radius
on rough grass, and the head about a third of a millimetre. At 120 frames a second the ball's
RMS is the same. On smooth asphalt neither candidate moves anything (every RMS 0.001 or less). At
touchdown the mean's 13.06 degree side load moves the ball 0.37 and the head 3.2 mm; the smooth
candidate's 0.36 degrees, 0.027 and 0.1 mm.

So the jitter needs no new damping in the cockpit: the instrument's existing lag takes out the
tick-to-tick part, and what's left is the ball wandering with the ground's side loads. If the
detached PFD is ever shown, its ball should read `slip_ball` too: on the raw slip it would
wander 3.7 of its 5-unit radius.
