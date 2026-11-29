# Seasons in the trees (proposal)

Proposed by Claude on 29 November 2026, for the user's decision and Antigravity's review. Nothing
here is built.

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
  dates at sea level at 42 degrees north, shifted about 4 days later per degree of latitude
  poleward and 3 days earlier per 100 m of elevation in autumn (later in spring), and mirrored six
  months in the southern hemisphere. Estimates to be checked against phenology records (the USA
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

## For the user

Which of 1, 2 or 3? With 1 or 2, should the date follow the sim's clock (live) or a chosen season?
