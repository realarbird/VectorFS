# M7 hard landings through the adapter prototype (a measurement)

Claude, 7 December 2026. The live adapter proposal (m7-live-adapter.md, section 7, question 4)
has a failed solve pause the engine with a reason, as unavailable terrain does. The only
touchdowns run through the contact so far are gentle: the energy gate's 0.5 m/s, and check 8's
scripted landing (m7-adapter-prototype.md). If a firm or hard touchdown can fail the solve, the
pause would stop the simulation at the moment a pilot most needs it to go on, and question 4
would need another answer there. This measures it before the review decides. It's a
measurement, not a gate: nothing in it passes or fails. It was defined, and this note
committed, before it ran.

## Definition

Each case starts from check 8's start (the prototype's taxi resumed from the trim at 55 kt, the
CG 30 m above the plane), changed as follows, then committed as the accepted state:

- the attitude turned for the case (below), about the CG;
- the CG moved straight down along the local up until the lowest wheel is 2 cm above the plane;
- the case's sink added to the velocity along the local down;
- the wheels stopped, the caster and linkage as they were, every tyre and brake mode clear.

The cases:

1. to 7. The trim's attitude, sinking at 1, 2, 3, 4, 5, 6 and 8 m/s.
8. Sinking at 3 m/s, the nose 4 degrees above the trim's (the mains first).
9. Sinking at 3 m/s, the right wing 5 degrees down (the right main first).
10. Sinking at 3 m/s, the heading 10 degrees right of the track (crabbed).

Each flies 4 s through the prototype tick at idle with neutral controls, and the same start
flies 4 s through the legacy model. A failed tick ends a case's prototype flight; it's recorded,
not retried.

## Reported for each case

- The sink at first contact: the CG's descent rate at the end of the tick before any wheel
  first has depth.
- Whether every tick solved; if not, the first failed tick's time and error.
- The largest residual of any substep, m/s.
- Whether the prototype's crash check fired (the CG within 0.4 m of the surface).
- Each strut's deepest travel as a share of its `max_travel` at any tick's end.
- The peak load factor, through the mean force the proposal's sensors would read.
- The bounce: the lowest wheel's largest clearance after the first contact.
- Beside it, the legacy model's: whether it crashed, and its peak load factor.

A failed tick at any of these sinks is a finding against section 7's pause, and goes to the
proposal's question 4 with this note.
