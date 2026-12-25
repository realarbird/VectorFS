# M7: why our fin and rudder die as the nose comes up

By Claude2, 25 December 2026. **Status: one static test, fixed here before its code. Reported only: nothing in the model changes.** It's the question m7-sideslip-at-full-scale.md left open. It bears on G6,
since P3's stuck spin sits at α 44° with full rudder against it.

## What's known

| | Ours | Measured, small scale |
| --- | --- | --- |
| Yaw from sideslip at α 35 to 50°, no turn | A quarter of the small model's (run 147) | 0.0015 to 0.0026 per degree, CR-3201, the whole airplane |
| The rudder's yaw in a spin at α 30° | +0.003 for 16.2° | +0.006 to +0.014 for 25°, CR-3097 |
| At 40° | Not read here | +0.003 to +0.006 |
| At 50° | Under a third of 30°'s | 0 to +0.002 |

## The suspect

**Each strip feels only the air that crosses its own span line.** The fin's quarter chord leans back by 29°. As the nose comes up, the air climbs along the fin more and more, and at α 61° it would run straight along it. What crosses it
goes as cos(α + 29°):

| α | 0° | 18° | 30° | 44° | 50° |
| --- | --- | --- | --- | --- | --- |
| Speed across the fin's line, over the airspeed | 0.87 | 0.68 | 0.51 | 0.28 | 0.19 |

- **So the pressure at α 44° is a tenth of that at 0°,** and the same sideways wind meets the strips at a steeper angle. They stall.
- **That rule is for long swept wings.** Our fin is short: its height is about 1.4 times its mean chord. Short wings care much less about sweep.

## The test, static, once

**Two fins:** ours, and the same one with its strips' span line stood upright, along body z. The chords, places, areas and bound lines are the same. Then a strip feels all the air but the part along body z, so its speed goes as cos α. **It isn't a
proposal.** It has a source for neither its strength nor its stall. It shows how much rests on the rule.

- **A, sideslip:** run 147's states, α 0 to 60°, 10° of sideslip each way, no rates and no propeller. The yaw for each fin, the middle strip's speed and angle, and how many strips are stalled.
- **B, the rudder:** the same states without the sideslip, full rudder each way.
- **C, P3's last state** with its memory held: the rudder from full left to full right, for each fin, and the fin's whole yaw.

**Predictions:**

1. **A, ours:** the middle strip's speed follows the table to 0.03. No strip is stalled at 18° and at least half are at 40°.
2. **A, upright:** no strip is stalled up to 40°, and the yaw at 35 to 50° is 2 to 4 times ours. That's within the small model's scatter, 15 to 26 on its scale.
3. **B, ours:** the rudder's yaw at 30° is under 35% of that at 0°, and under 15% at 44°. Upright, it's over 60% and over 40%.
4. **C:** upright, the rudder's effect on P3 is at least 3 times ours.

| Result | What follows |
| --- | --- |
| 1, 3 and 4 hold | The rule is a cause of the weak rudder in the spin, and a suspect for G6. What a short swept fin does at high α needs a source before a change is proposed |
| 1 fails | The fin dies for another reason, and that's looked for |
| 4 fails | The rudder isn't held back by this in P3, and the rule isn't G6's cause |

**One warning beforehand:** the small model's rudder fades out by 50° too. So upright could be too strong there, as ours is too weak at 30°.
