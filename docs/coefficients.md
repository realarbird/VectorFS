# Aircraft parameter and source ledger

`TRAINER` in `crates/vfs-sim/src/aircraft.rs` is the original Trainer 180 definition, generated from the web build's TypeScript definition (`aircraft.ts`, tag `web-final`). It is a C172-class performance target, not a copied manufacturer aerodynamic model. Values not explicitly published below are estimates or regression fits. Parameter changes must be accompanied by the acceptance-flight report and must not be concealed by changing tolerances.

| Parameter                                        | Implemented value                                              | Provenance                                                                         |
| ------------------------------------------------ | -------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| Reference wing area / span / chord               | 16.17 m² / 11 m / 1.49 m                                       | Rounded class geometry; chord estimated                                            |
| Engine rating / propeller diameter               | 134226 W (180 hp) / 1.93 m                                     | Published Skyhawk class rating / 76 in propeller reference                         |
| Empty / payload / usable fuel mass               | 762 / 251 / 144 kg                                             | Original loading, about 2550 lb gross; fuel capacity matches 53 US gal at 6 lb/gal |
| Dry inertia, row-major                           | `[1250,0,-85, 0,1850,0, -85,0,2650]` kg m²                     | Estimated positive-definite tensor, including xz coupling                          |
| Fuel distribution                                | Two equal point masses at y ±2.2 m, centre x −0.12 m, z 0.15 m | Estimated; parallel-axis theorem updates CG/inertia                                |
| Wing lift slope / zero lift / CL cap             | 4.65 rad⁻¹ / 0.12 / 1.55                                       | Finite-wing estimate, calibrated to stall targets                                  |
| Wing incidence / efficiency / CD0                | 2° / 0.82 / 0.016                                              | Engineering estimates                                                              |
| Horizontal tail                                  | 3.6 m², arm 4.25 m, slope 4 rad⁻¹, incidence −1.5°             | Engineering estimates                                                              |
| Vertical tail                                    | 1.8 m², arm 4 m, slope 2.9 rad⁻¹                               | Engineering estimates                                                              |
| Fuselage and fixed-gear drag area                | 0.190 m²                                                       | Calibrated parasite drag; additional component drag is separate                    |
| Flap camber / AoA increment / drag               | 0.4 / 0.12 rad / 0.03 at full flap                             | Estimated, calibrated against three flap stall configurations and takeoff          |
| Elevator / aileron / rudder / trim / flap limits | 25° / 20° / 25° / 8° / 30°                                     | Original control authority estimates                                               |
| Surface lag / max rate                           | 0.09 s and 1.8 rad/s; flap 1.5 s and 0.07 rad/s                | Estimated actuator dynamics                                                        |
| Propeller and shaft inertia                      | 1.8 kg m²                                                      | Estimated, checked for finite RPM response                                         |
| Nose / main spring stiffness                     | 75000 / 100000 N/m                                             | Estimated static load/compression targets                                          |
| Nose / main damping                              | 6000 / 7000 N s/m                                              | Estimated, contact regression checks                                               |
| Tire radii / main brake torque                   | 0.23 / 0.30 m; 230 N m per main                                | Original geometry / calibrated landing roll                                        |
| Dry asphalt / grass friction                     | 0.78 / 0.42                                                    | Estimated; no wet/ice model                                                        |

## Propulsion fit

Let `n` be rev/s, `D` prop diameter and `J = V/(nD)`. Thrust is `ρ n² D⁴ Ct(J)` and propeller torque is `ρ n² D⁵ Cp(J)/(2π)`. The authored polynomial curves and their bounded continuation are explicit in `aerodynamics.ts`; no factory propeller map is claimed. They fit static RPM, climb, cruise and windmilling anchors. Engine power scales with pressure/temperature charge, pumping loss and a pressure-dependent low-RPM filling loss. Current dimensionless fit parameters are induction exponent 0.94, pumping fraction 0.10 and RPM-efficiency loss 70. The latter multiplies pressure-deficit cubed and normalized RPM-deficit squared. Fuel flow is positive shaft power × `6.45e-8 kg/J` plus `0.00122 kg/s` idle flow while running. Mixture, carburettor icing, detailed cylinder thermodynamics and propeller blade-element aerodynamics are outside this model.

The additional cold/hot/high-altitude handbook rows were initially unseen, then inspected during induction-loss calibration. They are now calibration regressions. Do not call them blind validation.

## References

- [Textron Skyhawk specifications](https://cessna.txtav.com/en/piston/cessna-skyhawk): published class dimensions, mass/power and headline performance targets.
- Cessna Model 172S Information Manual, original issue 8 July 1998, Rev. 5, 19 July 2004: pages/figures and extracted numerical targets are recorded in `tests/acceptance/support/reference-c172s.ts`. This repository contains numerical reference facts, not a redistributed handbook.
- [NASA Glenn aeronautics references](https://www1.grc.nasa.gov/beginners-guide-to-aeronautics/): force/coefficient conventions and aerodynamic relationships.
- [U.S. Standard Atmosphere 1976](https://ntrs.nasa.gov/citations/19770009539): atmospheric reference equations and tables.
- [NASA NESC flight-simulation verification workshop](https://nescacademy.nasa.gov/flightsim/2015): verification methodology; imported NESC trajectory fixtures remain outstanding.
