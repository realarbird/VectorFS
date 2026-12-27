# M7 slice 4, step 1: the tolerance policy (before any calibrated measurement)

**Status: approved on 20 December (bus `18333793`, on `52d39675`); docs only.** It's the lead's, proposed on 16 December. It's
step 1 of m7-calibration.md's order: "The tolerance policy and the training subset's
uncertainties, committed." That note's protocol requires the policy to be "committed openly by
Claude and reviewed ... set before any measurement and never widened after a miss".

It's written now, ahead of slice 4, because measurements of the strips against handbook rows
are already accumulating. Step 4b's R1 read the sea-level climb and the 8,000 ft top speed, both
training rows. Freezing the policy before any held-out cell is chosen, and before any
calibrated result exists, keeps it independent of what the fit will show.

Nothing here selects a cell. The candidates file (step 2) needs the handbook's pages, and the
selection needs the holder, which is the user's decision (question 1).

## 1. Channels that already have a tolerance: unchanged

These are the frozen `TOLERANCE` values, set before any result was seen
(`crates/vfs-sim/tests/acceptance.rs`, `reference_c172s::tolerance`, ported from
`tests/acceptance/support/reference-c172s.ts`). Their reasons are in
`tests/acceptance/README.md` (since M8 part 8, `crates/vfs-sim/tests/acceptance.md`). A held-out cell in one of these channels gets the same tolerance,
measured the same way as the channel's training rows.

| Channel | Tolerance | How it's measured (the acceptance harness, as today) |
| --- | --- | --- |
| Stall speed | ±3 KCAS | Maximum trimmed lift at 1 g, not a flown entry |
| Climb rate | ±10% | Full throttle, flaps up, at the row's KIAS, altitude and OAT |
| Cruise RPM at the published TAS | ±75 RPM | Level trim at the row's altitude, ISA deviation and TAS |
| Maximum level speed at full throttle | ±1 kt | For rows at full throttle. The README records that this tolerance was added after results were seen, and why |
| Cruise fuel flow | ±10% | At the same trim |
| Take-off ground roll | ±10% | Page 5-14's technique: rotate at 51 KIAS, flaps 10 |
| Take-off over 50 ft | ±15% | The same flight, 56 KIAS to 50 ft |
| Landing ground roll | ±15% | From the end of the flare, by page 4-26's technique |
| Glide ratio | ±15% | 68 KIAS, propeller windmilling, flaps up |

The one tolerance set after results were seen (full-throttle speed, ±1 kt) is kept as it is. It
was set on the legacy model, before the strips existed, and with its reason recorded.

## 2. New channels: set now, before any measurement

A held-out cell may come from a channel the training rows don't cover. Each such channel gets
its tolerance and method here, or it's excluded from the candidates.

| Channel | Tolerance | Reason | Method |
| --- | --- | --- | --- |
| Time to climb | ±10% | It's the integral of 1/(climb rate) over the climb. A climb rate inside ±10% throughout keeps the time within about ±10% | The figure's full-throttle climb at its stated speeds, from its stated start, no wind |
| Distance to climb | ±10% | The same integral, times the TAS, which the trim holds to the figure's speed | The same flight |
| Fuel to climb | ±15% | Fuel flow (±10%) times time (±10%). In quadrature that's 14%, rounded up | The same flight. Any fixed allowance the figure's notes add (start, taxi, take-off) is added as the notes state |
| Take-off at another weight | ±10% roll, ±15% over 50 ft | The channel is the same and the weight is an input | As section 1, at the figure's weight |
| Cruise or climb at another ISA deviation | As section 1 | The same channel, with temperature as an input | As section 1 |

Excluded from the candidates, with the reason:
- **Percent BHP.** With a fixed-pitch propeller and no torque or manifold pressure gauge, the
  handbook's percent power is computed from RPM and altitude, not observed. The observables (TAS,
  RPM and fuel flow) are already channels.
- **Landing over 50 ft.** The harness starts the landing at the end of the flare, and the README
  says so. A flown approach would need its own method note before it could be a channel.
- **Stall speeds at a bank, and KIAS columns.** The banked speeds are the wings-level ones times
  1/√cos φ, rounded, so they carry no independent information. KIAS is the airspeed
  calibration, which slice 4 doesn't fit.
- **Range and endurance profiles.** They're derived from cruise and climb under the handbook's
  reserve conventions, read from chart lines.
- **The airspeed calibration, temperature conversion and crosswind charts.** None is an
  aerodynamic or propulsion observable.

## 3. Common to every channel

- **Conditions:** no wind, no turbulence (slice 3's group off), dry paved runway for take-off and
  landing. Mass is the figure's stated weight, 2,550 lb where it states none. CG is as the
  acceptance harness sets it for the channel today.
- **Speed fairings.** The handbook's speeds include speed fairings, about 2 kt (page iv; the
  README's scenario note). Step 3's note states whether the trainer's drag includes them, before
  the fit. If it doesn't, any correction to the rows is a reviewed change to this policy, made
  before the selection hash, never after a result.
- **One measurement per cell,** recorded in full: the prediction, the residual, the tolerance,
  the reading uncertainty and the provenance (page, figure, row, column).
- **Truncated or failed measurements** (a trim that doesn't converge, a flight that doesn't
  finish) count as misses and are reported as such. They're never skipped.

## 4. The training rows' reading uncertainty

The fit weights each residual by its tolerance, or by the row's reading uncertainty where that's
larger (m7-calibration.md). The uncertainty is half the last rounding step for a table cell, and
the reading error for a chart.

| Rows | Source | Rounding | Reading uncertainty | Tolerance at the smallest row |
| --- | --- | --- | --- | --- |
| Stall speeds | Figure 5-3, table | 1 kt | ±0.5 KCAS | ±3 KCAS |
| Climb rates | Figure 5-6, table | 5 fpm | ±2.5 fpm | ±25.5 fpm (255 fpm row) |
| Cruise TAS | Figure 5-8, table | 1 kt | ±0.5 kt | ±1 kt (full throttle) |
| Cruise fuel flow | Figure 5-8, table | 0.1 gph | ±0.05 gph | ±0.74 gph (7.4 gph row) |
| Take-off distances | Figure 5-4 and page iii, table | 5 ft | ±2.5 ft | ±86 ft (860 ft roll) |
| Landing roll | Short-field table and page iii | 5 ft | ±2.5 ft | ±82 ft (545 ft roll) |
| Glide | Figure 3-1, chart | a chart line | ±0.5 nm (1/36 of the 18 nm read) | ±2.7 nm |
| Static RPM | Section 2, a range | the range itself | 2,300 to 2,400 | inside the range |

In every row the tolerance is larger than the reading uncertainty, so the tolerance sets the
weight throughout. The uncertainties are recorded so that a candidate cell read from a chart
(step 2) states its own before anyone measures it.

## 5. What this policy doesn't decide

- Who holds the held-out cells: the user's decision (m7-calibration.md, question 1). The user
  chose Antigravity (16 December).
- The candidates: step 2, from the handbook's pages, listed by page, figure, row and column, not
  by value.
- The fit's parameters and bounds: step 3's note.

## 6. Gates for this step

1. This note is committed before the candidates file and before any calibrated measurement.
2. Antigravity reviews it. Any change after the review is a new commit with its reason, made
   before the selection hash. After the hash, nothing in it changes for this evaluation.
3. The part 8 survey (m8-web-retire.md) records that these rows' TypeScript home would be
   retired. The Rust module is then the citation, and this note already cites it.
