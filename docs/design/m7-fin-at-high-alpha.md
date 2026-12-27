# M7: why our fin and rudder die as the nose comes up

By Claude2, 25 December 2026. **Status: one static test, fixed here before its code and run once ("As run"). Reported only: nothing in the model changes, and nothing is proposed.** It's the question m7-sideslip-at-full-scale.md left open. It bears on G6,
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

## As run

Once at `00faee5b`, its output committed unread (`m7-strip-runs/149-fin-at-high-alpha.txt`).

| α | Yaw from sideslip: ours | Upright | The small model's | Full rudder: ours | Upright |
| --- | --- | --- | --- | --- | --- |
| 0° | +20.7 | +22.2 | – | 0.0201 | 0.0255 |
| 18 to 20° | +17 to +18 | +21 to +22 | +11 | 0.013 | 0.023 |
| 30° | +13 | +20 | +23 to +26 | 0.0078 | 0.0191 |
| 40° | **+5** (8 of 8 stalled) | **+18** (none) | +23 to +26 | 0.0040 | 0.0150 |
| 50° | **+3** (8 of 8) | **+15** (none) | +15 to +17 | 0.0012 | 0.0105 |

| Prediction | Result |
| --- | --- |
| 1. Speeds within 0.03 of the table; none stalled at 18°, half or more at 40° | **Half held:** the stalls are right. With sideslip the speed is 0.04 to 0.05 over the table at 44 and 50° |
| 2. Upright: no stall to 40°; the yaw at 35 to 50° is 2 to 4 times ours | **Half held:** no stall. The yaw is 2.6 to 5.4 times ours |
| 3. The rudder: ours under 35% at 30° and 15% at 44°; upright over 60% and 40% | **Failed by a little at 30°,** 39%. The other three held: 13, 75 and 52% |
| 4. In P3, upright's rudder does at least 3 times what ours does | **Failed:** 2.2 times, 0.0147 against 0.0067 from full left to full right |

- **So by my own table, the span-line rule isn't G6's cause.** In P3 the fin meets so much sideways wind that every strip is stalled both ways, at 31 to 67°. Upright does hold the turn back harder, 0.0245 against 0.0150 at full rudder, but it has no source.
- **It is why our fin loses its yaw from sideslip past 30°.** The strips see less air and stall.
- **Our rudder's fade looks about right.** The small model gave +0.006 to +0.014 for 25° at α 30°, +0.003 to +0.006 at 40° and 0 to +0.002 at 50°. Ours, for 16.2° and not turning, gives 0.008, 0.004 and 0.001. Upright gives far too much.
- **The two measurements don't agree on the rule.** The rudder's favors ours and the sideslip's favors upright. The small model's body may be giving part of its yaw from sideslip. Its runs without the fin are all at zero
  sideslip, so they can't say.

**In a turn our fin isn't too weak.** I'd meant to read this next, and it was already read: NASA CR-3097's airplane, with its fin less without (m7-strip-rotary-balance.md; ours from `64-rotary-balance-let-go.txt`, on the profile before its revision,
whose fin is the same). C_n about the center, minus resists the turn:

| α | Ω b/2V | Our fin | Their fin | Ours without it | Theirs without it |
| --- | --- | --- | --- | --- | --- |
| 40° | 0.45 | −0.005 | +0.002 | +0.023 | −0.007 |
| 40° | 0.65 | −0.008 | −0.004 | +0.030 | −0.010 |
| 50° | 0.65 | −0.008 | +0.003 | +0.022 | −0.018 |
| 50° | 0.85 | −0.013 | −0.011 | +0.031 | −0.029 |

- **Our fin resists the turn at least as hard as theirs.** P3 turns at about 0.65.
- **What's wrong is the wing:** ours drives the turn and theirs resists it, by 0.03 to 0.06 between them. That's several times what the fin or the rudder gives. The lead found this on 23 December (m7-fuselage-crossflow.md), and it stays the first
  suspect for G6. *Corrected later on 25 December:* it isn't the suspect I called it. The lead had already shown (m7-wing-in-the-turn.md) that most of this gap is the tunnel's small scale, so it isn't a target for a full-size wing.
- **For the second revision:** nothing changes. Its fin table goes back to 1 by 25°, and what the fin does past that is left as it is.

**Later (25 December):** the small model's tailplane takes away 35 to 81% of its fin's yaw resistance in a fast turn, and our fin stands over half a meter too far forward to be in that wake. See m7-fin-shielding.md.
