# M7 roughness chart: the geographic binder (slice 1)

Claude, 7 December 2026. Test-only, like the rest of M7. m7-roughness-field.md keeps the
roughness field out of the evaluator until there's a geographic binder with a distortion proof.
The binder supplies the field's metre chart from geodetic positions. This note defines that
binder for the live adapter's revised chart rule (m7-live-adapter.md, section 6). The checks
below were frozen before any ran.

## The binder

- The chart: the node of a 0.1 degree latitude and longitude lattice nearest the CG at the
  tick contact mode begins. Each coordinate is rounded to the lattice separately, in radians.
  A place has one node, its bits the same from either side: the 180th meridian is +180
  degrees, a pole's node is at longitude 0, and no angle is a negative zero (added after
  Antigravity's review, bus `0a6fa86f`, since the memory holds the node and a recording
  carries it).
  Its origin is that node on the ellipsoid, and its axes are east and north there. Wherever
  roughness is wanted, the chart is the one the ground memory holds; picking and holding it is
  the adapter's work.
- A position's chart point: its ECEF offset from the origin, projected onto the axes. That's
  an orthographic map onto the tangent plane at the node. It's linear in position, so the
  field's chart gradient `(gx, gy)` is exactly the ECEF gradient `gx east + gy north` of the
  same height function.
- A wheel's roughened surface: the macro surface's point raised along its unit normal N by the
  field's height, its normal `unit(N - g)`. Here g is the ECEF gradient projected into the macro
  surface, which is exact for a planar macro surface. On a level plane at the node this is the
  harness's construction.
- The fade: the material's RMS envelope times a quintic smoothstep that falls from 1 at 24 km
  from the origin, in the chart, to 0 at 25 km. Its gradient carries the product rule, as the
  field requires. Beyond 25 km the ground is smooth and the field isn't sampled.

## Checks

1. Scale: nodes at latitudes 0, 40, 60, 80 and 89.9 degrees (longitude -75), at the north
   pole, and on the 180th meridian at latitude 40. Points on the ellipsoid 1, 5, 10, 20 and
   25 km from each node along 16 bearings. At each point, both singular values of the chart's
   map restricted to the ellipsoid's tangent plane there lie within 0.5% of 1, the margin the
   field reserves for chart distortion. The largest deviation and the axes' rotation from the
   local east and north are reported.
2. Radius: each of those points' chart distance from the origin is at most its straight-line
   distance from the node and at least 99.5% of it. So a point within 25 km is inside the
   field's chart.
3. The 180th meridian: two points 1 km either side of it at latitude 40 are as far apart in
   the meridian node's chart as in space, to 1e-6 m.
4. The normal: on a plane rising 2% to the north through points 20 km from the node, in four
   directions at latitudes 40 and 80, with dirt's roughness unfaded. The binder's normal of the
   roughened plane is within 1e-5 rad of the normal from central differences of 1 mm on it.
5. The fade: inside 24 km the envelope is the material's, with no gradient, and at 25 km it's
   zero. In between, its gradient matches central differences of 1 m within 1e-6 of the
   material's RMS per metre. Every field sample on a radial line every metre from 23.9 to
   25 km, for dirt, passes the field's own height and grade caps.
6. Nodes: over a deterministic grid of 1 000 000 points at every latitude and longitude,
   every point's node is within 7.9 km of it, so a session has at least 17 km of chart around
   its first tick. The node of a node is itself.

A limit, not a check: the chart is horizontal, so on a sloping macro surface the field's waves
are longer along the slope by 1/cos(atan(grade)). That stays within the 0.5% margin up to a
10% grade (0.496%). Runways and taxiways are far flatter. An off-airport landing on a steeper
slope would get bumps up to 4% longer at 30%, outside the approved band's margin.

## Results

Every check passes. The binder is `Chart` in `ground/roughness.rs`, with the checks beside it.

1. Scale: at every node, both singular values stay within 7.8e-6 of 1 out to 25 km, against
   the 0.005 margin (7.79e-6 at the equator, 7.63e-6 at the pole). The chart's axes turn from
   the local east and north by up to 0.188 degrees at 40 N, 0.388 at 60 N and 1.269 at 80 N.
   Near the pole local east and north swing round entirely, up to 180 degrees, as longitude
   does. The binder uses the chart's own axes, so that's no error. It's why the field's
   gradient goes through the chart's axes in ECEF rather than local east and north.
2. Radius: every point's chart distance is at most its straight-line distance and at least
   0.999998 of it.
3. The 180th meridian: points about 1 km either side map to -1 002.508 and +1 002.508 m
   east, and they're 2 005.015263 m apart both in the chart and in space.
4. The normal: within 5.4e-7 rad of the roughened 2% plane's, against the 1e-5 allowed.
5. The fade: the gradient matches central differences within 9.9e-9 of the RMS per metre,
   and all 1 100 dirt samples from 23.9 to 25 km pass the field's caps. The first run failed
   in the test's construction, not the binder. Its point "at 25 km" was 4e-12 m inside,
   because cos and sin of 0.7 round, so it got an envelope of about 1e-49 rather than none. The
   point is now exactly 25 km out (15 km east, 20 km north), with the assertion unchanged.
6. Nodes: the farthest of the million points is 7 822.5 m from its node (4.35 N, 2.55 E), and
   every node is its own node.

Since, after the review: `a_place_has_one_node` takes 40 N either side of the 180th meridian,
points 0.01 degrees from each pole at five longitudes, and both signs of a nanoradian at
0 N 0 E; each set gets one node, bit for bit. Without the rule the meridian's two sides got
nodes at +180 and -180 degrees, whose axes differ in the sign of a 1.2e-16 term. The binder's
other checks pass unchanged.
