# Seasons in the trees (proposal)

Proposed by Claude on 29 November 2026; reviewed by Antigravity; the user decided on 4 December
(below). Nothing here is built yet.

## The problem

The scenery's trees (`crates/vfs-scenery/src/trees.rs`) are summer green whatever the date. The sim
knows the date (every frame carries the UTC time the sun and moon are placed by), and today, 29
November, New England's broadleaf woods are bare: grey-brown crowns of twigs, with the conifers
still dark green among them. KBOS's woods are mostly broadleaf; KJAC's mostly conifer with aspen
and cottonwood along the river, which turn gold in late September and are bare by November.

## What makes it a decision

The ground under the trees is the satellite photograph, and the photographs are mostly taken leaf-on
in summer. Bare trees standing on a summer-green photograph, or gold aspens over green grass, may
read as wrong as summer trees in November do. There are three ways to go:

1. **Trees only.** Broadleaf crowns follow the season; the photograph stays as it is. Cheapest and
   honest about the trees; the ground disagrees with them from October to April.
2. **Trees and a seasonal tint on the ground.** The same, plus a gentle shift of the photograph's
   greens towards straw and brown in late autumn and winter, by land cover (grass and cropland most,
   built-up ground and water not at all), from ESA WorldCover's classes already loaded. Closer to
   the season, but it changes how every frame's ground looks and needs tuning against real winter
   imagery.
3. **Leave it.** Summer trees all year, matching the photographs.

Snow cover (from a METAR's snow or a climatology) is a separate, later question.

## Proposal, if 1 or 2 is chosen

- **Phenology.** For each broadleaf species group: leaf-out, full green, autumn colour and bare, as
  dates at sea level at 42 degrees north. Poleward and uphill the growing season is shorter
  (Hopkins' bioclimatic law): about 4 days later per degree of latitude and per 100 m of
  elevation in spring, and about 4 days per degree and 3 days per 100 m earlier in autumn. The
  first version had the latitude shift the wrong way round in autumn (Antigravity's review).
  Mirrored six months in the southern hemisphere, and fading out towards the tropics (the
  seasonal swing scaled down between about 32 and 20 degrees), so broadleaves near the equator
  stay green rather than going bare on an extrapolated winter. Estimates to be checked against phenology records (the USA
  National Phenology Network's maps are the obvious source). Conifers stay green; larch, if added
  as a species, turns gold and bare like a broadleaf.
- **Autumn colour by species.** Maples red and orange, aspens and birches gold, cottonwoods yellow,
  oaks russet and late; the colour peaks for about two weeks and the crowns thin as leaves fall.
- **Bare crowns.** A bare broadleaf crown draws as a sparse grey-brown twig mass: darker, lower
  albedo, and partly see-through (the crown's alpha thinned, so the ground and trunks show), with
  no change to its size, so the woods keep their shape from the air.
- **Data path.** The day of year and the latitude reach the tree shader through the scenery pass's
  draw uniform (one value per tile is enough); species already ride in each tree's instance. No
  rebuild of tiles is needed when the date changes.
- **Tests.** A tree's colour on given dates at given latitudes and heights; a GPU test that a
  broadleaf wood in late November is darker and greyer than in July while a conifer wood is
  unchanged.

## Implementation notes (Antigravity's review, 29 November 2026)

Antigravity approved the proposal with revisions, ready to build once the questions below are
answered:

- **Per-tree elevation without rebuilds.** The scenery pass's draw uniform can carry the day of
  the year, the latitude and the tile centre's height; each tree's height over the sea is then the
  centre's plus its foot along the tile's up, so trees on KJAC's slopes turn at their own heights
  with no change to the tree instances and no tile rebuilt when the date changes.
- **Bare crowns in the G-buffer.** Trees are drawn opaque, thinned by a dithered discard that the
  temporal pass smooths; a bare crown thins the same way, on crown fragments only, so trunks stay
  solid. The shadow pass must thin or shrink bare crowns too, or they cast summer shadows.
- **Maples and oaks.** The species table groups them as one; splitting oaks out lets them turn
  later and hold their russet leaves longer, with no change to the instances.
- **If the ground is tinted (option 2).** Tint only where WorldCover says grass, crops, trees,
  shrubs or wetland, never built-up ground or water, and only by how green the photograph is
  there, so imagery already photographed in winter or in a dry summer isn't browned twice. The
  day of the year then belongs in the view uniform, so trees and ground keep one clock.
- **Antigravity's preference:** option 2, with that cautious tint; option 1 as a first slice to
  tune the trees before touching the ground.

## The user's decision (4 December 2026)

Option 2, built in two slices: the trees first (option 1), tuned, then the cautious ground tint.
The season follows today's real date, with a setting to override it. Captures and GPU tests set
the override, so a frame doesn't change with the day it is made. Antigravity builds slice 1.

## Slice 1: the trees (Antigravity, landed on main 5 December 2026, 0f6fad0)

Broadleaf trees leaf out, turn their species' autumn colors and go bare by the day of the year,
on the same calendar as the ground (vfs-scenery trees.rs: milestones per species at 42 N, sea
level; Hopkins' law for latitude and height; each tree up to five days either way). Conifers stay
green. Bare crowns keep 45% of their fragments by a 0.25 m cell hash fixed to the tree, in the
G-buffer and the shadow pass, and thin only as the leaves drop; the depth-only tree shadow stays
wherever no broadleaf on a tile can thin. `--season` and the developer overlay set the date; the
window follows the simulation's UTC, captures and the bench 15 July. The app sets the renderer's
day from the same date (6076c88), so trees and ground keep one clock.

- Reviews: the first version got changes requested (bus `8868b9c1`: a static screen-space
  dither, thinning before the drop, the lost depth-only shadow); v2 (fa9b3d8) answered them and
  Claude approved it. Antigravity approved the wiring (bus `bdfe6b04`).
- The user approved the look as shown on 5 December, from Boston's woods and Jackson Hole's Snake
  River on six dates (https://claude.ai/artifact/7Qd5coXMcY1zKiLvGNnuQF).
- Bench against main on 15 July: 10 of 12 byte-identical, two KJAC shots by a level on 2 and 3
  pixels (broadleaves high on the slopes still finishing leaf-out). Full verify 726/0/11.
- Fixed since: an older fault in the crown mesh (swapped pole-cap guards in `crown()`) left
  every broadleaf crown's top open, and drew no far broadleaves past 1.5 km. Antigravity's fix
  landed on main on 6 December (6b2c35c) with the user's approval of the look
  (https://claude.ai/artifact/QrqRBfCuWBSuKNcznMFt3c).

## Slice 2: the ground (Claude, landed on main 5 December 2026, 44d47b0)

Built on claude/sweet-mayer-b39vzs (964f9a8) alongside Antigravity's slice 1 fixes, as the user
asked for the two to go on at once. docs/rendering.md's "The seasons on the ground" has the
detail; in short:

- The day of the year is in the view uniform (`season.x`, negative for none, with the eye's
  latitude in `season.y`), set by `Renderer::set_season`, none by default: until the app sets it,
  every frame is as it was. The trees can read the same clock in place of their draw uniform's
  whenever slice 1 likes.
- The terrain's vertex stage gives each vertex its ground dormancy on the day from its own latitude
  and height, by the trees' calendar (the same Hopkins shifts, southern mirror and tropical fade)
  with grass dates at 42 N: greening 27 March to 6 May, browning 13 October to 27 November.
- The fragment stage turns the photo's greens towards straw, and grey-brown in the woods, at their
  own luminance: by the dormancy, by the class (grass 1, wetland 0.9, crops 0.85, shrubs 0.6,
  trees 0.35, nothing else), by how green the photo is, and at most 0.8 of the way. The caution is
  in what turns, not how far: at 0.6, fully dormant grass still read olive.
- Antigravity approved it on 5 December (bus `469cb33e`): the class shares and hues as they
  are, summer-dry climates (California, the Mediterranean, green in winter and brown in summer)
  a known limit rather than a guess from one tile, and one clock once slice 1 lands (the app
  sets both the renderer's day and the scenery's from its `Season`).
- The user chose the strength as shown, 0.8, on 5 December, from KJAC and KBOS on five dates
  against July and January at 0.6 against 0.8
  (https://claude.ai/artifact/9EH2LRwA6fNiNJoFbTm49T).
- The app wiring (the season setting's day into `set_season`, 6076c88) landed with slice 1
  (0f6fad0). Still to do: tuning against winter imagery.
