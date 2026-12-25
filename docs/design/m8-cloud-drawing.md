# M8: drawing more than one layer of cloud

Status: the plan was approved by the lead before any code, 25 December 2026, with two additions (marked). **The code is on this branch,
unreviewed and not finished:** the reruns on this code aren't all done, nor is gate 10. "Where gate 3 stands" has gate 3. It's step 2 of
[m8-layered-weather.md](m8-layered-weather.md)'s order of work. Step 1, the layers as data, is built.

**In short:** up to three layers are marched in one pass that shares its steps between them. Each keeps its own picture until
the composite, since a mountain can stand between two. One layer goes through today's code and shaders and comes out the same to
the bit. It stays behind a developer flag until it's been timed on the user's Mac and the user has seen pictures.

## What I measured first

With the clouds' own noise and density, copied into Python from `cloud_noise.rs` and `clouds.wgsl`
(`scripts/clouds/drawing.py`), over 700 rays for the march and 5,000 to 6,000 places for the rest. "Up"
is the angle over the horizon.

**1. A thin layer would be see-through.** Today every layer is 1,500 m deep, and the density is set for that. The real layers are
thinner. Looking straight up through an overcast:

| Depth | Sky hidden, today's density | Sunlight through | Sky hidden, density raised by 1,500 m / depth | Sunlight through |
| --- | --- | --- | --- | --- |
| 1,500 m | 96% | 1% | the same | the same |
| 600 m | 81% | 12% | 94% | 1% |
| 300 m | 60% | 32% | 94% | 1% |
| 150 m | 38% | 56% | 85% (raised 5 times, the most) | 8% |

**2. The gaps of two layers would line up.** Both read the same noise, whose largest pattern is 46 km across, so where one is thin the
other is too. For two half covers 2 km apart, the opacities' correlation is 0.43, and the clear sky shows through both over 38% of the
view, where 30% is right for layers that have nothing to do with each other. With the upper one's lookups moved half a pattern along,
the correlation is −0.02.

**3. How coarse the march may be.** One frame's error in opacity (rms), for scattered cloud 1,500 m deep, based at 1,000 m:

| Steps | 2° up | 5° | 15° | 60° |
| --- | --- | --- | --- | --- |
| **48, today** | **0.13** | **0.09** | **0.02** | **0.003** |
| 32 | 0.16 | 0.12 | 0.03 | 0.006 |
| 24 | 0.22 | 0.16 | 0.05 | 0.010 |
| 16 | 0.27 | 0.24 | 0.09 | 0.018 |

- It goes with the step's length. **High up, today's march is far finer than it needs to be; near the horizon it's as coarse as it
  should get.** The temporal pass averages the error out over frames, so it shows as grain while things move.
- **The earlier note was wrong here:** it said 64 shared steps are 25% to 30% longer than today's for two 1,500 m layers. Shared
  evenly they're 50% longer, and a frame's error near the horizon goes from 0.13 to 0.16.

**4. The shadow map** can't have fewer than its 16 steps. With 8, the light through a scattered layer under a sun 20° up is off by 0.11
(rms), against 0.04.

**5. The light a layer lets through isn't one minus its cover.** Under a high sun it's 0.88, 0.52, 0.32, 0.03 and 0 for covers of 0.2,
0.4, 0.5, 0.75 and 1. `1 − smoothstep(0, 0.85, cover)` gives 0.86, 0.54, 0.37, 0.04 and 0.

## What changes from the plan in the earlier note

- **All three layers are marched.** The earlier plan drew the third as a flat sheet. That needs a second look to design, a rule for which two are
  marched, and a fade as they change over, for the 10% of stations with three layers. It would save perhaps 0.6 ms on the
  Mac in those. The sheet stays as the way back if the Mac says three marches cost too much.
- The upper layers' density and noise, from 1 and 2 above.

## How it's drawn

**What the app hands over.** `set_clouds(Option<CloudLayer>)` stays, for the lowest layer, the ground, the wind, the visibility and the
cirrus. A new `set_clouds_above` takes up to two more, each a base, a top and its own cover, lowest first.

**Two paths, chosen each frame.** With nothing above, and a layer as deep as today's: today's three pipelines, untouched. Else the new
ones. The shaders' helpers (`density`, `shell`, `light_march`, `entry`) take the layer as an argument, and today's entry points pass
the one there is.

**The march.**
1. Of each layer a ray's first crossing is drawn, as today. Those never overlap, as the layers don't, so they're taken in order of
   where they start.
2. **Steps:** 48 for a ray that meets one layer, 64 to share for two, 80 for three, by the length crossed. None
   is shorter than 60 m, which saves steps high up, where 3 shows they're wasted. *(Changed while building, after gate 5 failed:)* a layer's share
   counts those beyond it only for the gaps in it, so a far layer that's mostly hidden doesn't take the near one's steps. A ray can then
   take more than what's shared, so **the code caps the total at 1.25 times it: 80 for two layers and 100 for three,** and rounding adds at most one a layer.
3. A farther layer gets fewer steps as the nearer ones hide it, down to a third, and none once 98.5% is hidden, which is where today's
   march stops.
4. Each layer writes its own target, by layer and not by nearness, so neighboring pixels that are filtered together always hold the same
   layer.

**What it writes** *(asked for by the lead)*. Each layer's target is `Rgba16Float`, light and opacity, as the one march's is today: 8 bytes a
sample. **Three are 24 bytes a sample,** under the 32 every device has to allow, and three attachments of the eight. No layer writes a
depth: the composite works out where a ray meets each layer from the ray itself, as it does now. The app asks for all its device has.

| At 4K, full scale | One layer, today | Several |
| --- | --- | --- |
| The march, at half size (1920 × 1080) | 16.6 MB | 49.8 MB |
| The shadow map | 0.5 MB | 2.1 MB, with one layer too |

The two more targets are made the first time there's a layer above, so one layer never pays for them. The composite reads three marches, the
noise, the depth and three small maps: 8 textures of the 16 a stage may have.

**The light.**
1. **The sun on a lower layer** comes through the shadow map of each one above it: one lookup each, at the sample.
2. **Past the map's edge, 24 km out, today's rule is "lit".** Under an overcast that would show as a bright lower deck beyond a gray one. With
   several layers it eases to what a layer of that cover lets through on average, by the formula in 5.
3. **The sky's light goes down through the layers,** top to bottom: under each one it's what today's `sky_light` makes of what reaches
   that one's top. So a deck under a deck is lit gray and dim, and so is the ground.
4. **The town's lamps light the lowest layer only.** Through a gap in it, an upper deck over a town stays dark. That's a simplification.

**The shadow map** gets a channel for each layer, each on its own base, all 16 steps. Its format goes from one half float to four, 0.5
to 2 MB. The ground takes the product.

**The composite** takes the layers nearest first. Each is cut by the surface in front of it and dimmed by the haze before it, as the
one is now. The cirrus goes behind them all.

**Everything else that asks about the clouds** goes through `cloud_light`, `overcast`, `sky_light`, `deck_light` and `under_cover`: the ground, water's
reflections, glass, rain and the haze. Each gets a branch for layers above, and today's line without one.

**In the app:** a new module, `cloud_stack.rs`, turns `vfs_world::clouds`' layers into the renderer's. `main.rs` and `bench.rs` each call it where they set
the clouds now, one line each. It's on only with `--cloud-layers`, for `--capture-flight --metar` and the bench suite. No layer is the
model's yet, so all are 1,500 m deep but where the next one's base cuts them short.

## What I expect it to cost

From the earlier note's timings in this container, and its ratio to the user's Mac, which is a guide and not a measurement:

| | Here | Perhaps on the Mac |
| --- | --- | --- |
| Two layers: 16 steps more, and a shadow channel | 35 to 51 ms | 0.6 to 0.9 ms |
| Two layers at the cap: 32 steps more | 70 to 102 ms | 1.2 to 1.8 ms |
| Three layers: 32 steps more, and two channels | 70 to 102 ms | 1.2 to 1.8 ms |
| Three layers at the cap: 52 steps more | 114 to 166 ms | 2.0 to 2.9 ms |
| One layer | nothing | nothing |

**This isn't the whole cost.** It counts the march's steps and the shadow map's channels. It leaves out what the review found besides: a lit sample in a lower layer also looks up one shadow for each
layer over it, and a farther layer's sky and sun are worked out once a ray. So expect more than these figures.

The rows at the cap were added with it, and are the rows above them scaled by the steps, not timed. **So three layers may miss gate 9 on the Mac:** at the cap they're
at 2.0 to 2.9 ms against choice 2's 2. Only the timing there settles it, and the cap stays where it is until then (the lead). Away from the cap, three layers in the worst view are close to 2 ms. That view has the most cloud in it, so it's also where the nearer ones hide the
farther, and the figure leaves that out. If the Mac says more than 2 ms, in this order: 64 steps for three layers and not 80, then
the third layer as a sheet.

## Where gate 3 stands

Passed as the lead has reworded it, on code that isn't reviewed. The frozen text is below, unchanged. **It has been changed six times after results, each time by the lead;** "As run" will give every
wording with its results.

**(b), fourth wording,** compares light before the tone curve: the drawn change against (1 - the nearer's opacity) times the
farther's change with the nearer taken away, 3 levels allowed.

- **From under it passes, and stays a gate:** 1.11 levels. With the farther layer planted at 1.5 times its share it's 5.39, and at half its share 9.34, so both are caught.
- **From over it failed:** 13.94 levels, 115 of 2,911 pixels over 3. Taking the nearer, upper overcast away also takes its shadow off the lower one, which is four
  times as bright without it, so the two lower layers compared aren't alike. With that shadow and the dimmed sky left out of the drawing it's 1.35. Against the
  lower one's own light as it's lit in the stack it's 0.32, but the two planted bugs only reach 0.50 and 0.45 there, so that can't serve as a gate. **From over
  all three numbers are reported only** (the fifth change, the lead's).

**(e), new, from over.** Set by the lead after seeing (b) fail from over, and before (e) had ever been run. From 8,000 m looking 40° down with the sun 40° up:
an overcast at 1,500 to 3,000 m under half cover at 4,500 to 6,000 m. At every pixel where the nearer hides 0.1 to 0.9, averaged over 32 frames, and there must
be 200 of them, the drawn light before the tone curve is within 3 levels of what the two layers' own targets give:

    nearer's own + (1 - nearer's opacity) x (farther's own + (1 - farther's opacity) x the frame with no clouds)

It's multiplied within each frame and then averaged. The farther layer planted at 1.5 times its share, and at half its share, must both go over 3.

**What I expect of (e), written before the test was:**

| | At most |
| --- | --- |
| As it is | under 2 levels, and under 1 nearly everywhere |
| Farther at 1.5 times its share | 8 to 13 levels |
| Farther at half its share | 25 to 40 levels |

The planted figures are worked out from the lower layer's own light, 0.026 in full shade and 0.105 in the sun, and the curve's slope. The most comes where the nearer hides
least, 0.1. Where it hides 0.9 even a planted share is only worth 0.6 to 2.4 levels, so not every pixel can show it. **What could push the unplanted case up:** the frame with no
clouds has sunlit ground in it, and under the clouds the ground is shaded. It only comes in where the lower overcast is thin.

**What (e) gave: it fails unplanted,** by 13.16 levels at most. 11 of 4,341 pixels are over 3, and the average is 0.06. My "under 2" was wrong.

| | At most | On average | Over 3 |
| --- | --- | --- | --- |
| As it is | **13.16** | 0.06 | 11 |
| Farther at 1.5 times its share | 12.94 | 6.36 | 3,619 |
| Farther at half its share | 41.62 | 14.42 | 3,835 |

The 11 pixels are one hole in the lower overcast, where it hides 0.37 to 0.72 and the ground shows. The cloudless frame's ground is sunlit, and the
drawn one is in the clouds' shade, as it should be. With that shade left out of the drawing, only to find the cause, the unplanted case is within 0.03 everywhere, and the two bugs
give 11.34 and 33.32. The drawing hasn't been changed.

**(e), changed by the lead after that (the sixth change):** it judges the pixels where the nearer hides 0.1 to 0.9 on average *and* the farther hides at least 98.5% in every one
of the 32 frames, as (a) takes it. They must be at least half of all the partly hidden ones. 3 levels at every one of them. The rest are left out because
the ground shows there, in the clouds' shade, which the frame with no clouds doesn't have; how many they are and how far off is reported only.

**The wrong order, from over.** (a) can't see it there: planted, (a) from over stays at 1.00 level, as unplanted, since the farther layer isn't marched where the
nearer hides 98.5%. (e) as first worded gave 88.19. So now, by the lead's condition, (e) must catch it by itself.

**What I expect of the changed (e), written before it was run:**

| | At most |
| --- | --- |
| As it is | under 0.5 levels: the ground can count for 1.5% at most |
| Farther at 1.5 times its share | 8 to 13 |
| Farther at half its share | 25 to 40 |
| Wrong order | 50 to 90 |

And 3,000 to 3,900 of the 4,341 pixels are kept.

**What it gave: it passes, and catches all three.** 3,539 pixels are judged, 82% of the partly hidden ones.

| | At most | Over 3 | The 802 left out, reported only |
| --- | --- | --- | --- |
| As it is | **0.03** | 0 | 13.16 at most, 11 over 3 |
| Farther at 1.5 times its share | 12.94 | 3,024 | 12.68, 595 |
| Farther at half its share | 41.62 | 3,181 | 40.51, 654 |
| Wrong order | 83.50 | 2,731 | 88.19, 678 |

"Half its share" is a little over what I expected, 25 to 40.

**So gate 3 passes on this code, unreviewed:** (a) 0.05, 1.00, 0.00 and 0.06 levels from under, over, between looking up and between looking down; what the nearer hides changes by
0.000000; (b) from under 1.11; (c) the unseen layer's target is empty; (d) 6 of 4,468 pixels over 3, 4.7 at most; (e) 0.03.

## Gates (frozen before code)

They're the earlier note's 1, 4, 5, 6, 9, 10 and 11, with how each is checked here, and three new ones. Where a gate compares pictures,
it's the 8-bit picture, 1/255 a level.

1. **One layer is as it was, to the bit.** Every picture of the renderer's cloud, rain, reflection and city-glow tests, and the bench suite's shots, raw
   from the commit before and after, the same bytes. A script runs both in one session on one machine, and the note gives both commits and each
   picture's SHA-256 *(the lead)*. Those tests aren't edited. One new test stays: with nothing above and a layer as deep as today's, today's
   pipelines are the ones chosen. The one-layer cost differs by
   no more than two runs of the commit before do, medians of five.
2. **The new path agrees with the old.** One layer as deep as today's sent down the new path, with the shortest step off: within 1 level
   everywhere, from under, in and over it.
3. **(4) Order.** Two overcasts, from under, between and above: moving the farther one 500 m changes no pixel by more than 2 levels. Two at
   half cover: where the nearer one alone hides under 2%, the picture is the farther one's alone within 3 levels.
4. **(5) Shadows.** Each channel is that layer's own map, drawn alone, within 0.001. The ground's sunlight under two half covers is the product
   within 3%. The lower layer is darker under the upper: under an overcast, by half at least.
5. **(6) Nothing jumps.** Climbing 1 m a frame from under three layers to over them: no pixel's change from one frame to the next is more than a tenth
   over the most that one layer gives today on the same climb.
6. **Thin layers.** An overcast 300 m deep hides 90% of the sky straight up, and lets under 3% of a high sun through.
7. **No edge at the map's.** A lower overcast under an upper one, seen from between them: across the map's edge the picture's brightness, averaged over
   a band, changes by no more than 5%.
8. **(9) The simulation:** a recording made with and without the flag is the same bytes.
9. **(10) Cost** on the user's Mac: choice 2's limits, with two reports added to the bench suite, one of two layers and one of three. Here
   it's only checked that they run.
10. **(11) The full verify and the cross-check.**

**One number to report, not a gate** *(asked for by the lead)*: the grain near the horizon. In a still view 2° to 5° up, how much a pixel changes from one frame
to the next with the temporal pass on, for one layer as today, and for two and three.

**Planted bugs, each caught by the gate named:** the layers sorted the wrong way (3); the farther layer drawn over a mountain between them (3, with a surface in
it); the upper layer's shadow left out (4); a channel read on the wrong base (4); density not raised (6); "lit" past the map's edge (7);
the new path taken for one layer (1); the sky's light not dimmed under the upper layer (4).

## Then the user's choices

The earlier note's five skies, before and after, go to the user before anything lands or the flag comes off, and with them the view 2° to 5° up where the
grain is measured *(the lead)*. Two things to ask then:
- Whether middle cloud should have finer cells than low cloud. In this plan they're the same pattern, at another height.
- Whether the third layer is worth its time on their Mac.

## Asked, and the lead's answers

1. All three marched, and the sheet only if the time says so? *Yes.*
2. Is a script's run enough for gate 1? *Yes, with what gate 1 now says.*
3. Past the map's edge, the ground under one layer is lit today, whatever the cover. *Leave it.* **Open:** with several layers it gets the average
   light their covers let through, so a second thin layer changes the far ground's light more than it should. Mending one layer is a change of its own,
   with pictures for the user.
