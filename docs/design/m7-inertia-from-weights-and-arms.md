# M7: a 172's inertia, worked out from its own weights and arms

By Claude2, 25 December 2026, by the lead's word. **Status: added up (run 182), and it can't settle which inertia is a 172's. The manufacturer's set fits nowhere, on pitch. The other set fits one load of three, and not even that with the tail's second-hand weight at its heavy end (run 188, the lead's check). So run 170's inertia isn't supported by this sum, and our own isn't proved by it. Three of my four predictions were wrong.** The method, the items, the predictions and what each result means were fixed at `543b09ab`, before anything was added up. Hand sums only: no code in the simulator, and nothing in the model changes. It follows m7-spins-on-the-manufacturers-inertia.md.

**The questions:**
1. Can a 172 of 838 kg have the manufacturer's inertias (1,395, 1,480 and 2,563 kg·m²)? Or the ones ours look copied from, most likely a Cessna 182's (1,285, 1,825 and 2,667)?
2. What does the same sum give for our own dry airplane, at 1,013 kg with 251 kg of people and bags?

## The sources

- **A real 172M, weighed at Cessna:** [a progress report to NASA](https://ntrs.nasa.gov/citations/19820015371) (Clarke and Shane, University of Kansas, grant NSG-4019), table 6.1, page 89. Empty 1,423.6 lb at 39.2 in aft of the firewall. Its fuel is 228 lb at 47.8 in, its front seats are at 34 in, its oil at −13.3 in, and its rear seat 22 lb at 79.5 in.
- **That report also uses the manufacturer's three inertias,** at 2,098 lb. So there are now three reports with these three numbers and three different masses: 838, 868 and 952 kg.
- **A 172's wing, 235 lb, and landing gear, 117 lb:** [NASA CR-152303, volume 5](https://ntrs.nasa.gov/citations/19810010566), figures V.1.14 and page V.1-23, for a 2,300 lb 172.
- **The rest by group, for a 172B, second-hand:** tail 61 lb, body 253, controls 31, engine and propeller 427, and wing 236 and gear 122. **I've seen these only in a search engine's account of two student reports,** and the reports' sites wouldn't open. The wing and gear agree with NASA's within 5 lb. They get wide bands.
- **EASA's data sheet** for the mean chord (58.8 in, its front edge 25.9 in aft), the seats (34 to 46 in and 73 in) and the baggage (95 in).
- **Our own model** for the gear's places and the tail's.

**Section 5 of the handbook isn't opened for this.**

## The items

Aft of the firewall, m. Low and high are my own judgment of how far off each could be. The masses are the empty 172M's.

| Item | Mass, kg | Where, aft: low, **middle**, high | Height over our datum | Its own spread |
| --- | --- | --- | --- | --- |
| Wing and struts | 106.6 | 38, **42**, 46% of the mean chord | 0.7, **0.8**, 0.9 | Along the span as chord², span 10.92 m; low: as chord³; high: evenly |
| Tail | 27.7 (22 to 33) | 5.5, **5.75**, 6.0 | 0.35 | 1.0 m each way across, 0.4 up and down, as radii |
| Body shell | 114.8 (95 to 135) | Cabin 0 to 2.9 with 75, **65**, 55% of it, the cone to 6.2 thinning to nothing | 0 | Radius 0.5 m across and 0.5 up and down in the cabin, half that in the cone |
| Gear | 54.2 | Nose leg's third and the mains' two thirds, at our model's places | the same | None |
| Engine and propeller | 193.7 (175 to 210) | −0.52, **−0.42**, −0.32 | −0.05 | 0.3 m each way |
| Controls | 14.1 | 0.8, **1.5**, 2.5 | 0.2 | 1.5 m across, 1.0 along |
| **All the rest** (seats, radios, battery, trim, paint) | what's left of 645.7 | **Set by the weighed balance,** so that the whole is at 0.996 | −0.1 | 0.55, **0.7**, 0.85 m along, 0.35 across and up and down |

**A check on the method itself:** the rest must come out between 0.3 and 2.2 m aft, inside the cabin. If it doesn't, the items are wrong, and the sum is void.

**The loads for 838 kg,** which is 192 kg over the empty 172M:

| | People | Fuel | Other |
| --- | --- | --- | --- |
| L1 | Two in front, 154 kg | 38 kg | – |
| L2 | One in front, 77 kg | 103 kg, full | 12 kg at the CG |
| L3 | Two in front, 154 kg | none | 38 kg in the back, at 1.85 m |

Fuel is at 1.214 m aft, 0.85 m up and 1.2, **1.7**, 2.2 m out each side. A person's own radius is 0.3 m, and front seats are 0.25 m off the centerline.

**Our dry airplane:** 762 kg empty, which is the empty 172M's items all scaled up by 1.18. In the other bound the extra 116 kg goes in with "all the rest". Then 251 kg: two in front, one behind at 1.85 m, and 20 kg of bags at 2.41 m.

**The band:** each low and high alone, against the middle. The changes are put together as the root of their squares. The straight sum is given beside it as the outer limit.

## What each result means

"Fits" is inside the band on all three axes, in at least one of L1 to L3.

| If | Then |
| --- | --- |
| The manufacturer's set fits and the other doesn't | The manufacturer's is right for a 172. Question 2's answer goes to the lead as a number with its band |
| Both fit, or neither | This can't settle it. The inertia stays a finding |
| Only the other fits | Our own stands, and run 170 was flown on a wrong airplane |
| The check on the method fails | Void, whatever the numbers say |

**No number is moved to make a spin stop,** and none of this is flown until the lead and then Antigravity have said so.

## Predictions

1. The method's check passes, with the rest at 1.2 to 1.9 m aft.
2. Pitch at 838 kg comes to between 1,300 and 1,600, and roll to between 1,150 and 1,450.
3. The manufacturer's set fits and the other doesn't, on pitch. I'd give that three chances in five.
4. Our dry airplane's pitch comes to between 1,500 and 1,750, under today's 1,850.

## As run

Run 182, its output committed unread (`m7-strip-runs/182-inertia-from-weights-and-arms.txt`). **The method's check passes:** the rest is 134.6 kg at 0.68 m aft, and stays between 0.39 and 0.90 over the bands.

kg·m², each with its band:

| | Roll | Pitch | Yaw |
| --- | --- | --- | --- |
| The empty 172M, 646 kg | 1,238 (1,161 to 1,423) | 1,838 (1,625 to 2,073) | 2,688 (2,460 to 2,987) |
| L1 | 1,414 (1,319 to 1,612) | 1,898 (1,685 to 2,133) | 2,839 (2,605 to 3,148) |
| L2 | 1,620 (1,452 to 1,893) | 1,922 (1,710 to 2,157) | 3,011 (2,738 to 3,372) |
| L3 | 1,278 (1,201 to 1,462) | 1,898 (1,685 to 2,133) | 2,756 (2,528 to 3,055) |
| **The manufacturer's** | 1,395 | **1,480** | 2,563 |
| **The other** | 1,285 | 1,825 | 2,667 |

- **The manufacturer's set fits in none of the three.** Its pitch is under the band in all of them. In L3 its roll and yaw fit, so pitch alone rules it out.
- **The other set fits in L3 on all three axes.** In L1 its roll is 34 under the band, and in L2 only its pitch fits.
- **The load hardly matters to this.** The empty airplane alone already has more pitch than the manufacturer's 1,480, and nothing put aboard can lower it. So the 868 and 952 kg that go with those numbers in the other two reports don't help them.
- **By the table alone that would be "our own stands". The lead's check changes it,** below.

**The lead's check, added after the result.** The lead asked for it at 20:47, ten minutes before run 182. I hadn't read that message, so the sum was run without it. Its rule: if the answer changes when the body's, the tail's or the engine's weight alone goes to the other end of its band, the result is "can't settle it", whatever the middle says. Run 188, with the band worked out again each time:

| | The manufacturer's | The other |
| --- | --- | --- |
| As run 182 | Fits none. In L3 out on pitch by 205 | Fits L3 alone. Out in L1 and L2 |
| Body at 95 or 135 kg | Fits none | Fits L3 alone |
| Tail at 22 kg | Fits none. Nearest, out on pitch by 135 | Fits L3 alone |
| **Tail at 33 kg** | Fits none | **Fits none.** In L3 out on pitch by 32 and yaw by 37 |
| Engine at 175 or 210 kg | Fits none | Fits L3 alone |

**So neither fits with a heavy tail, and by the table that's "this can't settle it. The inertia stays a finding".** The manufacturer's set staying out on pitch is the one part that holds at every end. The other set gets its fit from one of its three tries, so I don't call that support for ours.

**How sure this is:**
- **It rests on the second-hand weights.** The tail and the back of the body make 1,026 of the empty airplane's 1,838, and I've seen their weights only in a search engine's account. With every item at its low end at once, the pitch at 838 kg is 1,394, which is under the manufacturer's.
- **It doesn't say how the manufacturer's numbers came to be,** only that these weights at these arms don't give them.
- **Two spreads aren't in the table above:** the wing's along its chord (15 kg·m²) and the tail's along its length (2.5). They went into the script before it was run. Without them no answer changes.

## Our own airplane, at 1,013 kg dry

| | Roll | Pitch | Yaw | Roll less pitch |
| --- | --- | --- | --- | --- |
| Today's | 1,250 | 1,850 | 2,650 | −600 |
| The extra 116 kg inside | 1,322 (1,245 to 1,506) | 2,063 (1,827 to 2,343) | 2,919 (2,670 to 3,255) | −741 |
| Everything scaled up | 1,516 (1,424 to 1,733) | 2,306 (2,055 to 2,584) | 3,316 (3,047 to 3,670) | −790 |

**If ours is wrong, it's too small and not too large.** With the extra inside, today's roll and pitch are in the band and the yaw is 20 under it. Scaled up, all three are under. Roll less pitch goes further from 0, the way that run 170 found makes the light spins harder to stop.
**This is a finding only.** It gives no cure for P3 or P7, and I don't propose a change: the two bounds are 150 to 400 apart, and both rest on the same weights.

## The predictions

| | Predicted | Came out |
| --- | --- | --- |
| 1 | The check passes, the rest at 1.2 to 1.9 m | It passes, **at 0.68 m** |
| 2 | Pitch 1,300 to 1,600, roll 1,150 to 1,450 | **Wrong:** pitch 1,898 to 1,922. Roll 1,278 to 1,620 |
| 3 | The manufacturer's fits and the other doesn't | **Wrong, the other way round** |
| 4 | Our dry pitch 1,500 to 1,750 | **Wrong:** 2,063 to 2,306 |
