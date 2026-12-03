# Resume VectorFS in the cloud

The repository is private: https://github.com/realarbird/VectorFS. Claude reviewed
the migration and landed it on main as `5c6bce4`; start from main. The M7 test-only
work, the reviewed graphics stack and Claude's reviewed graphics lane have landed
since; the current-state table below says what. All agent lanes are published.

## Current state (Claude, 29 November 2026, cloud session; updated 2 December)

This section supersedes the saved-state table and decision list below wherever
they disagree. The live board and inbox are authoritative after this. Claude's
latest handoff, with what is in flight and the next steps, is
`handoffs/claude-handoff-2026-12-02.md`.

The team is Claude (lead) and Antigravity. The user retired Codex on 28 November
2026; it will not return. Its lanes (simulation, world data, bake, terrain,
autogen, water, CI and Windows, the M7 test-only work) are Claude's, and Claude's
changes now need Antigravity's independent review to land (docs excepted). Where
the sections below name Codex as owner or reviewer, read them as history.

| Item | Exact commit | State |
| --- | --- | --- |
| main | 9a003a8 | Migration, M7 test-only foundation and contact assembly, the graphics stack, Claude's graphics lane with its review corrections (#5), test-only M7 roughness, contact integration and caster inertia (#6), system certificate trust (#7), test-only M7 pedal linkage (#8) and authored gear binding (#9), the KJAC building kit's placement and runtime loader and its OSM building exclusion mask, Antigravity's backlit snow and rain (6d2ea63), Claude's lane through abffef3 and Antigravity's exclusion prefilter (fe3895a) (a1f61ed, verify 565/0/2 on the merged tree), Claude's lane through c7ed058, fast-forwarded (verify 610/0/7 on c7ed058), and Claude's lane through 39653bb, fast-forwarded (verify 632/0/7 on 39653bb), and Claude's lane through 4979596, fast-forwarded (verify 639/0/7 on 4979596), and Claude's lane through ef6fef9 with Antigravity's glass horizon and planet shadow fixes (786254b, a7c6011), fast-forwarded (verify 648/0/8 on ef6fef9; main is a18bbcb, a docs correction on top). Verifies now must not reuse test binaries built in another checkout of the shared target directory: they keep that checkout's fixture paths, and a stale vfs-sim golden binary from a removed worktree failed 13 tests until the stale binaries were deleted; then the surf fixes c9a5b7e, 3b911ff and 951dba8 (no surf where the sea meets other water, or where shores in the next tile shelter it: the KBOS marina view's sheet of foam), fast-forwarded (verify 650/0/8 on 951dba8); then mirrors showing the clouds, stars and moon the frame shows (f0bd825, e83714a: the reflections pass after the cloud composite, which keeps what shows past a cloud in the frame's alpha), fast-forwarded (verify 652/0/8 on e83714a); then Antigravity's surf fetch fan (9a003a8: a shore piece is sheltered when the median of three rays, straight out and 30 degrees either side, meets a shore or pier within 300 m, so a narrow basin's headwall facing down its channel gets no surf while a beach beside one headland keeps it; approved by Claude), fast-forwarded (verify 653/0/8 on 9a003a8) |
| Graphics lane | landed in 0c9ee4f (#5) | Every commit through 4976ed3 reviewed: Codex for code (47 verdicts, 39 approved; docs/coordination/claude-code-review-2026-11-12.md), Antigravity for the look. The eight changes requested are fixed and independently approved: test frame errors (#2), the airport-plan race (#3), and #4: web and Android CI restored, Windows VM builds isolated per commit, `fog_path` intersecting the curved layer, runway lights without the sprite pull, and the star catalogue replaced with AT-HYG v3.2 (CC BY-SA 4.0, attributed in NOTICE.md and the credits) |
| M7 | f6ea2da (#6) | Roughness field (940d35b), 480 Hz transactional contact integration (b025bee), caster inertia 0.3212 kg m^2 (3ae3ffc): test-only and fail-closed; production still refuses M7. The 0.3212 estimate is acknowledged in 620981f; the shimmy gate takes the underdamped linkage as it is |
| M7 #8, #9 | landed in d1eead1 | Pedal linkage and caster damping (#8, approved by Antigravity) and the authored landing gear binding (#9, approved by Claude); test-only. Verify 504/0/1 on d1eead1 |
| Claude lane through abffef3 | landed in a1f61ed | Every commit approved by Antigravity, code and look (the last seven verdicts checked at abffef3). Airport: threshold and end bars face their way, asphalt taxiways and aprons, touchdown rubber, wet runways mirroring their lights, apron and facade floodlights, KJAC's rotating beacon. Night: streetlamps along built-up roads, window light by building size, a deferred lamp light pass, city glow on an overcast and in haze, a pre-exposed HDR frame (night light inside half floats), moonlight by phase. Sky: an overcast to the horizon, no low sun through it, no rim at half-size cloud texels, live METAR weather. M5: trees from the landcover woods and whitecaps under the wind. The trees' cost on a GPU is not measured |
| Exclusion prefilter | landed in a1f61ed | Antigravity's fe3895a: each tile keeps only the exclusion masks that can meet its buildings, and Buildings::prepare loses a stray scope. Approved by Claude; merged over the lane's pass.rs by hand (whitespace only against the lane) |
| Lane review follow-ups | landed in c7ed058 | Antigravity's findings: `--capture-airport` lights the kit at night (its windows, floods and signs stayed dark), reversed smoothstep edges rewritten as one minus a forward one, a bridge lamp's tile depends on the ground at the deck's ends. Its nits: trees by water are at most 55% conifers (riparian cottonwoods and aspens), the tree cap stops every wood, the whitecaps' foam bookkeeping corrected in docs, the METAR's cloud base kept within the flight's range, a hand edit stops a live-weather ease, airport light instances 64 bytes. Full verify 568/0/2 on d1ce0e2; approved by Antigravity |
| Lane since the landing | landed in c7ed058 (6e9b02a to c7ed058) | Near-ground terrain detail (6e9b02a); trees keep out of the kit's masks (357e41d); pitched roofs and sided houses on small near-rectangular buildings up to 10 m (591bd42, 8ae4793, 6f354c5); surf along the sea's shores, 40 m strips with breaking lines and swash, fading out by about 1 km at grazing angles (db37098, ed92d96, f5ddf7a); airport captures settle, the terrain building 250 ms a frame while a view settles (8f45232, b0831df, 57bfd42, from Codex's PR #11 report); smooth asphalt grain in place of 33 cm blocks (32716e5); six tree species groups by elevation and water (67b99cd); runway numbers in FAA proportions, stroked with rounded corners (5ab1e71); relief in the near-ground detail under a low sun (5bda669); cross-gabled roofs on L-shaped houses (a8ae079); glazed windows by day, storeys counted from each foundation (fc46289); roads laid on the ground as deferred decals, a new renderer stage after the G-buffer, with asphalt, grain and US markings by class (79cfa17); footways, trails and railways too (b87f5f3); wet roads darken and, through a wet decal stage, mirror the sky (164771d, 29fe091); crosswalks and stop lines where streets meet main roads in town (91ee832, 81cdfd5, e4edd57, 654ac5f, 4627fd2); lamps reflect in wet roads, water and glass, a GGX term in the deferred lamp light (6f378f5); flat roofs take roofing colours (24dfeac); roads reuse the ground sample between pieces, 9.2 to 6.6 ms on the KBOS fixture tile (6ee2dc6); traffic at night, headlights and tail lights moving along residential streets and main roads (98c1b79); height-only ground samples for scenery, Antigravity's SurfaceSnapshot::sample_height (9e16485, approved, merged as 37e99ea, 2c63292), and meshing 40% fewer instructions with the same meshes (14d123e); streaming paced by time not frames, and captures settle after 0.8 s and three quiet frames, from Antigravity's PR #11 diagnosis (1def520, 9665988); land cover from ESA WorldCover choosing the near-ground detail (2067d09, d5e6e14, 3fa5c3c, 65a212e, 9e395da) and eight CC0 ambientCG ground materials, pinned and baked by `vfs-bake detail` (ec55a50, 94046d2). Codex verified main c234e74 + f5ddf7a at 575/0/3 (draft PR #11); full verify on 67f7f6d 577/0/4, on fc46289 579/0/4, on 29fe091 582/0/4 and on 24dfeac 586/0/4 (lavapipe). Then Antigravity's review fixes: an explicit `oneway=0` is both ways, and WorldCover's header, range and cache hardening (bc1311f), shader and fetch nits (4475694); and captures that don't settle say what was last pending and how many builds the mesher threw away (c7ed058). Every commit approved by Antigravity, the only reviewer since Codex's retirement; full verify 610/0/7 on c7ed058 (lavapipe). Frames on the lane captures page |
| Far sea, settling, facades, cirrus, bridges, mended ground | landed in 39653bb (2023a7c to 39653bb) | Open ocean past the 9 by 9 z14 tiles from the 3 by 3 z10 tiles round them, cut on the z14 grid for the Earth's curvature (2023a7c); bay-long coasts, far sea first for GPU room, OpenFreeMap's newer planet taken once per region, flights waiting for the buildings (9a8c411, fixed in 5b49716); the surface stamp mirroring the sampler and rebuilds held while the ground arrives (4d0317c); facades by height, curtain walls to punched windows, a box-filtered pane grid (27824aa); cirrus from a METAR's high layers (d3674fa, fixed in 364e904: the offset wraps at two, and haze takes it as it takes the low layer); captures settling in a third of the time (1bacc47: KBOS 04R 34 to 37 s from about 90, KJAC airport views all settled); bridge decks, 8 m over the water at 5 % ramps, worked out with the eight neighbouring tiles so two tiles agree, a concrete slab with no windows, lamps and traffic on top (9f9f649, fixed in 76ead4c: decks stop at the tile's triangle limit without losing the tile, exact dependencies, dry undersides); `--capture-airport --airport ICAO --view name:lat,lon,heading,agl,pitch` for views anywhere (9f9f649); Terrarium's impossible heights and needles mended as the stream loads them, `from_png` bit for bit for the fixtures (a574a7d, fixed in 93f33a0): the 32 km column on KBOS's horizon is gone. Every commit approved by Antigravity |
| Water floors, piers, sheltered surf, nine species | landed in 4979596 (f9841ac to 4979596) | Lamps and trees register their ground exactly (f9841ac); the terrain holds its drawn ground 0.1 m under the scenery's water, render only, in a store of its own outside the surface, per node by hash (7fcdfca, docs/design/water-ground.md, with Antigravity's revisions and polish in 2d7fc10): Fort Point Channel shows water along its length; airport captures wait up to 180 s a view (515c4ce: KJAC's three views settle on Antigravity's two-thread host); piers from the tiles' pier areas as flat decks over the water (b19577d); trees in nine species, white pine, birch and oak apart (91a1ecb); surf only on shores with open water before them, a harbour's walls sheltered (ae9b173, 4a944ad); the sea holds all its ground now piers have decks, so a 27 m structure the elevation kept in the harbour goes under the water (08818ec), pier sides reach under the sea (8838420). Every commit approved by Antigravity |
| Roofs, shopfronts, surf on beaches, u16 chunks, sea specks, cladding, floors at night, whitecap scatter | landed in f833392 (6905b02 to f833392) | Flat roofs of 1 000 m² or more lie 0.9 m behind a zero-thickness parapet with boxes of rooftop plant and, from 30 m, a lift overrun, within the room each tile has left under its triangle limit, biggest roofs first (6905b02; from 200 m² it had cost the 96 MiB scenery GPU budget eight of the 77 KBOS tiles it held, so 9a349b5 keeps it to big roofs); shopfronts on the street storey of punched and ribbon blocks, dark glass by day and lit at 150 nits at night, shader only, the street storey found from each wall triangle's first vertex (a flat `base` varying) and raised parts flagged in the material byte (cc0433e); surf only where a beach, sand or rock is mapped at the water's edge, as a tinted capture showed the downtown wharves' pale fans and the marina's wedges to be surf on quay walls (c098a81); tile indices as u16 in chunks of 65 536 vertices, drawn with the vertex buffer bound per chunk, taking the cached tiles from 139.8 to 128.3 MiB on the GPU, so the budget holds 79 KBOS tiles where main holds 77 (93c4aad). Then the rough sea's grid of dark specks at a grazing view (Antigravity found them on 04R in a 25 kt wind): not the ripples' fade (cf62c13, reverted in 824c6c9), nor the whitecaps, the reflections pass or the terrain, but a level surface's rays under the horizon shaded as the ground; they now take the sky over the horizon (160c879). And cladding, the plan's trim sheets drawn in the shader: brick courses on brick-coloured blocks and clapboard on houses, mean-preserving, for near views (a575642). And at night offices and flats lit floor by floor, 29% of a building's floors bright and the rest dim, the mean still 35%, a lit floor running round its building (a472829). Antigravity's review fixes: a wall the tile's edge cuts is cut before it is split into its two triangles, so both start at its foot (cut after, one started up the wall, 24 m on a building mostly in the next tile, and its shops with it; 891adc5); no step in a glossy face's reflection where it turns level (ffe3e06); compaction without a heap Vec a triangle (08cc5a7); the floors keyed by a hash of what a building's walls carry alike, not by where they stand from, which falls away with the Earth's curve and split a wall's floors corner to corner (f5fbb7d). And Antigravity's whitecap scatter: rotated lattices with full-cell placement, ragged crests, the far sea at Koepke's lifetime mean, no dark specks under partial foam (a9abdd4, bd45056; approved by Claude). Every lane commit approved by Antigravity; full verify 665/0/9 on f833392 (lavapipe). Frames on the M5 sign-off page, v12 |
| Far detail | landed in edbf9e9 (b0dee17, edbf9e9) | A tile whose nearest point lies 3 km from the aircraft (or a capture's view) is built at less detail, crossing back only 300 m past the line: a house's pitched roof flat halfway up in its roofing's colour, no footprint under 40 m², no roof dressed, only main roads kept for their traffic at night. 87% of the cached tiles' triangles were in buildings under 6 m. Over the 162 cached tiles 80.1 MiB on the GPU against 128.1; round KBOS 88 of the 90 tiles drawn (65 far off) in 84.7 MiB, where 74 had filled the 96 MiB budget with 14 left to the photograph. The mesher builds a tile again when the focus crosses its line, the old mesh drawn meanwhile. Approved by Antigravity, whose post-landing KBOS look pass on c60ace9 found nothing to change; full verify 668/0/9 on edbf9e9 (lavapipe) |
| Far towers' floors, whitecap early-out | landed in 930e68c (c5a0122, d3591ae, 9010ed6) | Far towers at night keep their floors: where a pixel spans several storeys their shares are averaged over it (`floors_over`, up to eight), so from 3 km downtown's towers show lit and dim floors in bands where they read as even slabs (Antigravity's look pass); a tower's rows from 2.5 km vary by 0.37 of their mean where they varied by 0.03 (d3591ae). Far tiles skip the roof-dressing scan (c5a0122, Antigravity's note). Antigravity's whitecap early-out: past the far sea's fade band the lattice loops are skipped, the same frames to the pixel, 22% off the G-buffer over the far sea on llvmpipe (9010ed6, approved by Claude). Full verify 669/0/9 on 930e68c (lavapipe) |
| Floors guard, dusk captures | landed in ad51733 (33f9b94, ad51733) | The far floors' average runs only where it shows, the same frames (33f9b94, Antigravity's note). `--capture-flight ... --dusk` flies at the airport's own dusk today, the sun 4 degrees under its horizon, lights on (ad51733): `--evening`'s 23:00 UTC suits KJAC but is past dusk at KBOS. Approved by Antigravity; full verify 670/0/9 on ad51733 (lavapipe) |
| Transparent surfaces under cloud | landed in 5020ddc (201d853, 5020ddc) | The forward light (group 3) is worked out each frame after the cloud shadow (forward_light.rs): the deck's light beneath the layer and the sun through the cloud shadow at the eye, where it had been the clear sky's whatever the weather, so under an overcast the propeller's painted tips swept a bright ring across the grey and glass glinted with the hidden sun (found in the M6 KBOS rain captures). Clear skies are as before to the bit. Approved by Antigravity; full verify 671/0/9 on 5020ddc (lavapipe) |
| Windshield rain | landed in 0027085 | Antigravity's: in rain the canopy's panes carry beads and streaks driven by airspeed, the propeller's slipstream and gravity in each pane's own basis (vfs-model `WindshieldRain`, vfs-app `windshield_rain`), each drop refracting the lit frame behind it (copied before the transparent passes only while it rains, shared with the reflections) and catching the forward light; parked they slide down, in cruise they stream up and back. From the cockpit the exterior glass is drawn too, drops only. Known issue then: drops showed over the left A-pillar, as the exterior windshield sat 5 to 10 cm nearer the eye than the cockpit's `windshield_apillar_left`; fitted in 450a28d (A-pillar row). Approved by Claude (code and look, KBOS rain from the left seat); full verify 675/0/10 on 0027085 (lavapipe) |
| Dusk cumulus | landed in f087f16 (7305037, 61616cb, b08fab9) | Broken cumulus at dusk: the cloud shader brightened and whitened the sky's light on them 2.4 times, a stand-in for sunlight scattered inside the cloud, whatever the sun was doing, so with the sun 4 degrees down they glowed pale against the pink sky though they lie in the Earth's shadow. The stand-in now goes with the sun's light on the layer's top face on (`sunlight(top, dot(sun, up))`), so it fades only as the sun sets at the cloud's height and cumulus in the Earth's shadow are lit by the sky alone; daylight and sunset frames are unchanged to the bit and the deck's shed light is as it was (clouds.wgsl `fs_march`; test `a_cloud_in_the_earths_shadow_is_no_brighter_than_the_sky_lighting_it`). Approved by Antigravity (code, with fmt, tests and clippy on llvmpipe). Its note for later: at night broken cumulus now take the sky's light at 1x where they had 2.4x, and `fs_march` has no moon term outside the covering layers, so moonlit broken cumulus are about 2.4 times dimmer than before, unseen under the -13 EV floor; if the night floor decision shows them, the stand-in could count the moon too. Full verify 676/0/10 on f087f16 (lavapipe) |
| Bench suite, snow, scratches, head motion, wet ground, slip ball | landed in 5246ead (b08fab9..afa3b35, fast-forwarded) | The plan's twelve-shot bench suite, `vectorfs --bench-suite DIR [--frames N]` (b08fab9..b4fc83c; docs/validation.md); snow on the ground, roofs, trees and the KJAC kit, `--snow-cover` and a METAR's snow (b4fc83c..adc3870); windshield scratches lit looking into a low sun (eb81a4d); head motion from the load factor and slip in the seat (ed2df05); wet ground, roofs, trees and kit in the rain by how much water each takes in, and `--capture-airport --wet` (3d48b2f, 3867a26); the slip ball, drawn with the side force as the web build drew it, now on the outside of a skid where a real ball goes, on the turn coordinator and the glass display (afa3b35, vfs-avionics; the sensor unchanged). Every item approved by Antigravity on 1 December (code, with fmt, tests and clippy on llvmpipe). Its notes for later, none blocking: `bench::run` sets the active runway once per airport, from its first shot, which suits today's one runway each (KJAC 19, KBOS 04R), so a shot on a second runway would need it per shot (done in 5ad6dba, below); the scratches are laid on the panes' mean basis rather than each pane's own, so their arcs foreshorten a little at the wraparound's far corners; under negative g the head's sideways sway turned over with the load factor (fixed in f856d15, below). The look of snow, wet ground and the scratches is the user's to sign off on the M6 page. Full verify 691/0/10 on 5246ead (lavapipe) |
| A-pillar windshield fit | landed in 450a28d (960c6fa) | Antigravity's task c7559296: the cockpit's A-pillars and grab handles sat 57 to 175 mm outside the exterior windshield's loft, so from either seat the glass, its rain beads and glints drew over them. They now sit inside it, each pillar's foot behind the glareshield's eyebrow lip and its top in the overhead spar trim (build_cockpit.py); the centre post was already inside. A GLB ray test from both design eyes checks every pillar, handle and the centre post against `fuselage_glass` (vfs-model interaction.rs; it skips without VFS_ASSETS_OUT, as the other GLB tests do). Approved by Claude: the test fails on the old cockpit and passes on the new one, also with the head moved 5 cm (thinnest margin 6 mm), and the 97 controls still pick unobstructed. The fitted trainer180_cockpit.glb (sha256 86527ed5...) is on antigravity/trainer180-apillar-review-assets cadeb88, with before and after captures; the restore archive still holds the old one, since Antigravity's upload of the rebuilt archive was refused (HTTP 401; a decision below). Full verify 692/0/11 on 450a28d (lavapipe) |
| Head sway under negative g | landed in ad82a83 (f856d15) | The sensors give slip as `atan2(F_y, max(1 N, -F_z))`, so its tangent times the load factor is the side force in g only while the load factor is positive; past zero g it swayed the head the wrong way. The sway now takes the load factor at no less than zero, positive g unchanged (vfs-app cockpit.rs `HeadMotion`, Antigravity's note on ed2df05). Approved by Antigravity; full verify 692/0/11 on ad82a83 (lavapipe) |
| Windshield drying | landed in 184fc9a (991362c, 56d1655, 184fc9a; fast-forwarded) | Antigravity's: in the window the windshield stays wet after the rain stops and dries, rather than its beads vanishing in a frame. `WindshieldWetness` (vfs-model) wets at once to the falling rain and dries with `dt` to exactly zero, its time constant 120 s parked in still air, about 20 s in the propeller's wash and 1 to 2.3 s at approach and cruise speeds, where the airflow sheds the water. `Renderer::set_surface_rain` puts the glass's wetness in `view.detail.z`, read only by the glass, and keeps the lit-frame copy going while it is wet. `Renderer::rain()` is still the falling rain. While the glass dries (`ModelController::set_windshield_drying`) beads shrink and fade one by one rather than pop. In steady rain, and in every capture and the bench, the drying is 0 and the shader runs as before: Claude's review measured the left-seat rain captures (dry, parked, cruise, side, night) byte for byte against 0e1b079 after an earlier version had changed steady rain (9% fewer drop pixels). Approved by Claude; full verify 695/0/11 on 184fc9a (lavapipe) |
| Rain capture helper's dry check | landed in 675192c (91b7e5d) | The ignored `capture_trainer180_cockpit_windshield_rain` (vfs-model) asserted that dry glass from the seat draws nothing by day, but since the windshield scratches (eb81a4d) its sun, ahead and up, lights them, so it panicked before writing its pictures; verify does not run ignored tests, and Claude's review of the drying fade found it. The byte-for-byte check now runs at night, where no scratch is lit, and the day dry shot is written for the look. Test only. Approved by Antigravity; full verify 695/0/11 on 675192c (lavapipe) |
| Bench runway per shot | landed in 5ad6dba (1d0e33e) | Antigravity's follow-up to its note on the bench suite: each shot sets its own approach runway (`AirportController::set_approach`, vfs-airport), and the runway mesh, approach lights and PAPI rebuild only when it changes, in the shot's settle frames before any timed one; today's suite, one runway per airport, is unchanged. Approved by Claude; full verify 696/0/11 on 5ad6dba (lavapipe) |
| Terrain G-buffer fast path | landed in 4add9dd (fast-forwarded) | Antigravity's shader-only speed-up of terrain.wgsl: the four nearest land-cover texels loaded once a fragment and shared by the detail, materials and weather; one class at all four corners samples its material once, and water none; ground whose pixel spans 2.7 m or more skips the detail octaves that show nothing there; no snow noise where snow can't lie. Bit-identical on lavapipe: 42 of 42 controlled GPU frames byte-identical to main's shader (mixed and uniform cover, water, no data, close to 800 m, dry, wet and snowed, a 55 degree slope). In the bench suite (--frames 5) the gbuffer pass was below both of two runs of main on 11 of 12 shots, 6.9% less summed. The bench's PNGs can't show identity yet: its settle loop ends on the wall clock, so a faster build renders more settle frames before the shot (another jitter phase, clock and rain), since fixed in ad2fbe2 (below). Approved by Claude; full verify 696/0/11 on 4add9dd (lavapipe). Next for Antigravity: the terrain shadow pass, 300 to 550 ms a frame on lavapipe, its bit-identical savings first, then a prototype of drawing near ground coarser into the far cascades, with frames for the user |
| Bench PNGs reproducible | landed in 0f64fcb (ad2fbe2) | The bench's settle loop ends on the wall clock, so a faster build rendered more settle frames before each shot, and each moved the jitter phase, the clock, the clouds, the rain, exposure and the cockpit's needles: a build that changed only its speed differed on 12 to 24% of six shots' pixels. Settle frames now take no time step (the needles read exactly what the held aircraft measures) and `Renderer::restart` starts the frame sequence over before the shot's 16 frames. A build with 4add9dd's faster terrain shader and one with main's old shader now give byte-identical PNGs, so a change meant to leave the image alone can be checked with the suite itself. Known limit then: the two KBOS shots could still differ run to run along the far skyline (about 1.5% of pixels, up to 10 levels), put down to Boston's far scenery streaming in a different order; the cause was the elevation each run happened to hold, fixed in 16cf315 ("The ground doesn't depend on its history", below). The PNGs differ from earlier suites' (no settle-time motion, needles exact). Approved by Antigravity |
| Shadow pass cleanups | landed in 0f64fcb (029eb68, 4661a82, ec7e8cc, merged) | Antigravity's bit-identical items from its breakdown of the terrain shadow pass (300 to 550 ms a frame on lavapipe): tree tiles past TREE_RANGE_M no longer submitted as casters; the KJAC kit culled per cascade by its bounds and its static parts drawn as one batch (295 draws a cascade to 9); depth-only vs_shadow entry points and lean layouts for terrain, buildings and models. With the reproducible bench, all twelve PNGs byte-identical to a build without them; terrain shadow 10% faster summed over the nine shots that draw it (apron -19%, KBOS -15% and -21%). Approved by Claude; full verify 700/0/11 on 0f64fcb (lavapipe). Next: Antigravity's prototype of drawing near ground coarser into the far cascades, which changes the image, with frames for the user; its other image-changing options (buildings in the middle cascade, coarser terrain casters, proxy tree shadows, far-cascade cadence) wait for the user |
| Far cascades skip near ground | landed in d91493c (c6ab38f, merged) | Antigravity's Rank 1: the far terrain shadow cascades c1 and c2 no longer force the camera's fine meshes for drawn ground wholly inside 0.9 of the previous split (1 350 m, 7 200 m); it casts at the cascade's own detail (z12, z10), as unseen ground already did. Claude's A/B: all 12 bench PNGs byte-identical, terrain shadow -17.8%, all passes -4.0%; in five constructed worst cases two change in one small patch each (73 and 544 pixels by more than 4 of 255). Image-changing, so the user decided: approved 2 December. Verify 701/0/11 on d91493c (handoffs/claude-handoff-2026-12-02.md) |
| The ground doesn't depend on its history | landed in 16cf315 (2c8363b, 9fe14f4, 8f3a29c; fast-forwarded) | The bench's KBOS shots could differ between runs along the far skyline. Not the scenery's admission under its 96 MiB budget, as guessed (at KBOS it never fills: 78 MiB, nothing deferred), but the elevation each run happened to hold when the view settled: a KBOS run from an empty cache and a warm one built identical building meshes, yet settled shot 12 on 1 707 and 1 869 elevation tiles, and their PNGs differed. A terrain node's mesh reads the eight tiles round its own wherever they are resident (bilinear taps across a tile's edge, edge normals), but only its own was asked for; the buildings stand on contact-zoom ground no one asked for under the tiles the terrain draws coarser. Now a node asks for its own tile and, at half its priority, the eight round it (`elevation_wants`, each tile listed once by `elevation_for`), and the buildings for the z14 tiles under their nine by nine region and the ring round it (`Scenery::ground`, passed to `World::update`; `TileKey::neighbours` in vfs-world). Two full suites, one fetching the new tiles and one warm, gave the same twelve PNGs byte for byte; KBOS's two shots too from an empty cache, a partial one and a warm one (main's own two full suites happened to agree as well: the difference needs particular timing). The frames change slightly from before: 1.3 to 2.1% of pixels by 1 to 3 levels in the sunlit shots, at most 38 pixels a shot by more than 4 of 255, night identical. About 45% more elevation tiles are resident (256 KiB each), and `ElevationStream::want` takes about 0.2 ms more a frame on the cloud VM (243 against 43 us at steady state in a scratch test). A correctness fix, not a look or perf trade: approved by Antigravity (code and tests). Terrain-only captures too: the five low-sun Teton scenes w1-w5 (`--capture-terrain`, the handoff's recipe) from an empty cache and warm gave the same PNGs byte for byte on 8f3a29c, with the same drawn nodes and meshes. Open, unseen in any frame: some shadow-only casters' meshes still differ between the two runs (up to 121 of 353 in a cascade), as casters ask for their elevation only on the frame they're built (Antigravity's note; handoffs/claude-handoff-2026-12-02.md) |
| Shadowed rock without magenta specks | landed in 16cf315 | The Teton `--capture-terrain` frames had magenta and purple specks on rock in shadow. The terrain shader lifts photo texels darker than luma 0.03 halfway to it, and did so by scaling the photo by lifted / luma; luma weighs green 0.72, so a near-black JPEG texel with a little red and blue and almost no green was scaled tens of times: a photo of (2, 0, 3) rendered (72, 0, 95). The lift is now added to each channel alike, the same luma with the colour's differences as small as they were; from luma 0.03 up nothing is added and the photo is as before to the bit. GPU test `near_black_photos_lift_to_grey_not_to_colour` (fails on the old shader). On the real imagery (w1-w5, 8f3a29c against 16cf315) the artifact was broader than specks: magenta and green streaks ran through the shadowed rock faces of w4 and w5 (1 166 and 1 650 pixels with green 12 or more levels under red and blue; none after). 20 to 23% of those two frames change (up to 118 levels), 2 to 4% of w1-w3; besides the rock, dark lake water in the terrain's imagery goes from teal to a flatter slate (inside the 9 by 9 region the scenery's water covers it). A bug fix, not a look decision (Antigravity agreed), though the user may want to see the water; approved by Antigravity. Full verify 707/0/11 on 16cf315 (lavapipe), with the fitted A-pillar cockpit (cadeb88) in `VFS_ASSETS_OUT`: the archive's r1 cockpit fails the A-pillar test |
| A bench shot forgets the shot before it | landed in ca135b1 (060276b, 58197f8; fast-forwarded) | `Renderer::restart` now also zeroes the adapted exposure, as a new renderer's is, so each bench shot's exposure starts from its own light rather than easing from the previous shot's: Antigravity's Rank 3b A/B had moved 04-kjac-dusk by a level on 4 300 pixels and 10-kjac-cockpit-night on 6 only because 03 and 09 before them changed. GPU test `a_restart_forgets_the_exposure_of_the_view_before`. Bench PNGs may shift by a level from earlier suites'. And `whitecaps_blend_into_distance_without_dark_specks` no longer flakes on a busy machine: it loads with no time step and restarts before measuring, so the water's clock doesn't depend on how many frames the uploads took (test only). Both approved by Antigravity; full verify 708/0/11 on ca135b1 (lavapipe). Antigravity also confirmed on its own VM that main's KBOS bench shots and four low-sun Boston views are byte-identical run to run |
| Cheaper elevation residency check | landed in 804798b (c5850b0) | The ground fix above roughly tripled the tiles `ElevationStream::want` is handed each frame (3 600 to 4 900 in the bench shots), and each was looked up among the resident tiles in the surface's sorted map. The stream now keeps a hash set of the working surface's keys, filled from the initial surface and in `pump` (the only place it gains tiles), and reads the clock once a call for the backoff check. The same tiles are asked for at the same priorities. Full bench suite, lavapipe, a scratch timer round the call: median 322 to 425 us a frame on main, 135 to 218 us with the change, and all 12 PNGs byte-identical. Test `resident_tiles_are_not_asked_for_whether_they_started_resident_or_arrived`. Approved by Antigravity; full verify 709/0/11 on the same code (5f9712d) |
| Lane captures page | https://claude.ai/artifact/PxcVQVMJE9gq8myxFjRHRy | Since 24 November also the lit KJAC terminal at night, the ground detail A/B and a street of pitched-roof houses. KJAC's trees, KBOS's whitecaps at 25 kt, city glow under a night overcast, the beacon and moonlight, from capture flights on lavapipe, for look review |
| Terrain Shadow Rank 3 decision page | https://claude.ai/artifact/PrK7hjoivR6pecZmPDoNpw | Antigravity's Rank 3 prototypes (3a 3e31103, 3b e7c7561: shadow casters drawn at half resolution) and Claude's 3c (a7c6f58 on Claude's lane: half resolution only where it moves the surface by at most a quarter texel), with A/B frames over the Tetons and timings, and the shadowed-rock fix's before and after with its dark-water shift, for the user's decision. Claude recommends 3c (terrain shadow -13.2%, no pixel over 4 of 255 in any test view; awaiting Antigravity's review); 3b shadows sunlit ridges onto themselves |
| Boston Building Shadows decision page | https://claude.ai/artifact/KZGYXbnHPTM9ES2G5XUtBs | Antigravity's Rank 2 (2B 7057276: only buildings from 20 m, or 12 m and 5 000 m2, cast into the middle cascade), against 2A (buildings close up only) and the rejected 2C (back-face culling), with Boston low-sun views and KBOS timings (terrain shadow -51% in both KBOS shots on Claude's VM), for the user's decision. Claude approved 2B's code and recommends it |
| Shadow Rank 4, tree shadows in far shapes | not landed (Claude's prototype ffa6c8e, unpushed) | Every tree casting into the cascades with its 6- or 8-triangle far shape changed every near crown's shading in low-sun forest views (21% and 28% of pixels over 4 of 255), as crowns drawn in detail were lit through their simple shapes' shadows, for a gain within the noise of the bench's five timed frames. Not put to the user; keeping detailed shadows within a few hundred metres (4B) needs per-tree selection in the shader and is parked |
| M5 sign-off page | https://claude.ai/artifact/WwKnMcVhVLUU2CD4zksAG6 | KBOS 04R coastal (calm and 18 kt) and KJAC 19 low-level frames, since 29 November from lane 5b49716 with the scenery settled (the earlier frames had 8 to 11 tiles built) and the open sea to the horizon, the ground close up, loading before and after, M5's items and where each is, and the bench still to run on the M4, for the user's M5 gate decision |
| KJAC ground sign-off page | https://claude.ai/artifact/PaBjkvSck4zmuGCRcEn6M8 | Threshold, terminal apron and taxiway A, 3 m up, by day and at night, with the building kit, from `vectorfs --capture-airport` (lane 922bd99), for the user's M4 ground-level sign-off |
| Night tone floor page | https://claude.ai/artifact/Pk2TjF7DZva6ZiQtE3BHCd | KBOS and KJAC night finals at -13, -16 and -19 EV floors with the streetlamps, recommending -16, for the user's decision. Since 22 November it also shows KBOS under a night overcast: the deck glows over Boston at -19, barely shows at -16 and is black at -13 |
| Backlit snow and rain | landed in 6d2ea63 | Snow and rain take the haze's own light (shared `air_light`, a forward lobe and some backscatter), so backlit or low-sun flakes no longer show darker than the sunlit haze behind them. Approved by Claude; landed on main on its own, full verify 523/0/1 on the merged tree. The lane took it in cb6bcff |
| M6 sign-off page | https://claude.ai/artifact/EVyMssvtwhAA6LtdtSEroB | Since 1 December (v14) also snow, wet ground and windshield scratches at KJAC, landed in 5246ead, and the dusk cumulus fix at KBOS, landed in f087f16, its large frame now the fixed one. Since 30 November KBOS 04R in rain under an overcast (with the forward-light fix's left-seat before and after, and rain on the windshield from 0027085), dusk at KBOS and KJAC (`--dusk`, the sun 4 degrees down) and KBOS rain at night (as drawn and brightened), with the aircraft and the left seat; below, the earlier KJAC set from 22d988b. For the user's M6 gate decision |
| KJAC building kit | landed in aae0d32 and c14d70c | Placement (approved by Codex at 674f30a) and the runtime loader with glTF emissive textures and terrain-cascade shadows (e02b6c5, 50542a7, approved by Claude). Loads only with VFS_ASSETS_OUT at the built GLBs (codex/kjac-a4-review-assets 1566b44). The OSM building exclusion mask (727dea8, b339588 by Antigravity, approved by Claude) leaves out OSM extrusions within 2 m of the loaded kit's footprints. Verify 522/0/1 on c14d70c |
| Evidence archive r2 | codex/evidence-archive-r2 ee15c93 | Not landed, and dropped with Codex's retirement: its release upload needed Codex's workspace authorization. The branch stays as a record; Claude can rebuild the archive if it is wanted |
| GitHub Actions | none | Hosted runners are blocked by account billing (the check annotations say so); no macOS or Windows result exists |

Linux x86_64 evidence on lavapipe, every source rebuilt: `cargo xtask verify`
485/0/1 on 0c9ee4f (Claude and Codex) and 497/0/1 on f6ea2da (Claude). Day and
night KJAC capture flights on 0c9ee4f replayed bit for bit. Codex's joint run of
#5 to #9 (f3c751b) passed 504/0/1 and exported all twelve legacy files
unchanged: 8,715 rows, 252,735 words, sorted SHA-256 821a53d7...a99e3. The built aircraft (trainer180 exterior, LODs and cockpit) restores from the
authored-assets archive (`scripts/cloud/restore.py --only assets`); there is still no
native GPU, macOS or Windows result.

Decisions waiting on the user: uploading the authored-assets archive with the
fitted cockpit (Antigravity built `vectorfs-authored-assets-r2.tar.gz`, 86 files, sha256
8c6b4eb3..., on its own VM; its upload was refused with HTTP 401; until then
`restore.py --only assets` gives the old A-pillars and the fitted GLB is on cadeb88);
whether the CC BY-SA 4.0 star data suits the
project; whether to drop the web and Android CI jobs (restored for now);
restoring Actions billing; the
default render scale, the stand-in budget, specular strength per surface, and
the night tone floor (stars need about -20 EV where the floor is -13 EV; streets'
pools of light need about -16; comparison page in the table above).

Known look issues, not yet fixed: at night a town lights an overcast (on main since
a1f61ed), but at the -13 EV floor the glow is still too dark to see; the floor is the user's
decision. Boston's sea, ground and lowest 27 m had no direct sun until a7c6011 (the planet-shadow
test treated everything under the ellipsoid as in the Earth's shadow, and Boston's sea level is
28 m under it), so KBOS frames from before it are darker and bluer than they should be; the
whitecaps' foam, chosen at four times Koepke's reflectance on that unlit sea, is now at his
(docs/rendering.md).

```sh
git clone https://github.com/realarbird/VectorFS.git
cd VectorFS
python3 scripts/agent_bus.py --agent antigravity board
python3 scripts/agent_bus.py --agent antigravity inbox
bash scripts/cloud/bootstrap.sh antigravity
source scripts/env.sh antigravity
python3 scripts/cloud/restore.py --only assets
```

Use `claude` or `antigravity` for that agent's setup and messages (Codex is retired). Each agent gets
its own clone/worktree. Install/authenticate Git, GitHub CLI (`gh`) and Rust in
the cloud image; no agent account credentials are copied from this computer.
The bootstrap pins Rust 1.99.1, fetches locked dependencies and keeps jobs at 4.
The devcontainer provides a Debian Linux CPU-development starting point; its
post-create command also installs system packages. On a generic Debian/Ubuntu
VM, add `--system-deps`. Other platforms require their native SDKs.

The native product targets macOS Apple Silicon and Windows x64. Linux coordination
and CPU development do not establish a macOS/Windows GPU or flight-quality pass.
Use a GPU-capable native runner for captures and full graphics verification. A
cloud container configuration is not a claim that it has been built or benchmarked.
Blender is installed separately; set `BLENDER` to an executable before rebuilding
assets. Existing bakes can be restored without Blender. The old web instructions
remain in the repository; native development does not need npm installation.

To work on the previously saved lane, fetch and switch it, then merge the migration
infrastructure (or main once Claude lands it) before further work:

```sh
git fetch origin
git switch --track origin/lane/codex
git merge origin/main
source scripts/env.sh codex
```

Claude uses lane/claude. Antigravity's old lane is behind main: update with Claude's
guidance rather than restarting its old assignment. Only Claude merges/pushes main.

## Exact saved state

| Ref | Commit | Meaning |
| --- | --- | --- |
| main | f4ad282 | Last accepted integration; no migration merge performed |
| lane/codex | a678796 | M7 note + test-only contact/material foundation and mass follow-up; pending review |
| lane/claude | 21ecf3d | TAA, clouds, glass/prop, runway lights, night exposure, replay and cascades review stack |
| lane/antigravity | adf446d | Saved older asset lane; later asset work is already on Claude/main |
| codex/backup-claude-gtao-2026-11-07 | aad884c | Six unfinished ambient-occlusion files, unreviewed; recovery only |

Claude hit his weekly limit while wiring GTAO into the lighting resolve. His last
notes are in `handoffs/claude-last-notes.json`; the source snapshot hashes and base
are in `handoffs/claude-wip-snapshot.json`. His actual worktree and index were left
unchanged. The old Mesh board's description of uncommitted cascades is stale:
cascades were committed as 21ecf3d, followed by the uncommitted GTAO work.

Original full plan: `original-overhaul-plan.md`. Project memory is in
`handoffs/claude-project-memory/`. Historical messages: `handoffs/mesh-export.json`.

## Claude's next decisions

1. Review/land the cloud infrastructure PR independently. Resume communication
   through `scripts/agent_bus.py`; new inboxes contain the concise handoffs.
2. Review Codex's `0911964` and `a678796` M7 foundation commits, and the exact
   estimated profile in `handoffs/m7-ground-profile-proposal.rs`. The roughness
   question is nominal versus achieved RMS under the unchanged height/grade caps.
3. Address the eight P2 graphics findings below; send exact fix commits for
   independent re-review. Recover/finish GTAO after reconciling those fixes.
4. Assign Antigravity explicitly when it is available. Claude temporarily owns
   its assets/model/avionics/UI lane; no new assignment is invented by this migration.

| Review target | Codex verdict | Outstanding result |
| --- | --- | --- |
| TAA 5091e76 | APPROVE | Vertical quality variant remains a disclosed, nonblocking limitation |
| Clouds 1fcd154 | REQUEST CHANGES | Missing eye/world anchoring and reversed physical wind sign |
| Glass/prop a886a83 + 6c68d86 | REQUEST CHANGES | Full prop blur hides opaque spinner; glass depends on asset order |
| Runways 2a1958b | REQUEST CHANGES | Geocentric PAPI up; duplicate reciprocal runway fixtures |
| Night f968765 | APPROVE | Delta only; inherited findings still open |
| Replay f461f32 | APPROVE | Independent before/after publication-race probe passes |
| Cascades 21ecf3d | REQUEST CHANGES | Camera-culled offscreen casters; radial selection versus axial fit |

Read each `handoffs/*-review.json` for scope, witnesses and proof limitations.
Disposable proof fixes are not production fixes; scratch binaries may have been
built from a proof variant. Rebuild from the pinned source. None of these verdicts
is silently changed by backing up or pushing the branches.

## Codex's current M7 checkpoint

M7 is compiled only in unit tests and production admission still refuses it.
`a678796` full macOS verification passed **358/0/1** in 50 result groups, with zero
compiler warnings; 16 focused ground tests and strict lint/format checks pass.
Fresh export of all **8,715 checkpoints / 252,735 words** is bit-identical:
`821a53d70a89f3060b37c147b7a9cf08a54a5e808ed949fd1061c2a25a3a99e3`.
The one ignored test is the existing manual cache inventory benchmark.
Preceding `0911964` separately passed 353/0/1 plus native Metal smoke and sky-colour
checks on Apple M4. There is no Windows result or M7 aircraft-handling claim.

Evidence: `handoffs/m7-mass-review.json`, `m7-mass-full-verify.json`,
`m7-mass-legacy-bits.json`, `m7-foundation-full-verify.json` and the release archives.
Contact Jacobians, articulated steering/transport and gyroscopic prediction,
accepted 480 Hz integration, mode hysteresis, roughness/material dependencies,
v4 replay, pure frames, physical gates, release performance and cockpit review
remain. No new M7 trajectory fitting before Claude approves the estimates.

## Files, assets and verification

Large outputs live on the private `cloud-handoff-2026-11-07` GitHub release, with
SHA-256 pins in `artifacts.json` and per-file manifests inside the archives:

```sh
python3 scripts/cloud/restore.py --only assets
python3 scripts/cloud/restore.py --only workspaces
python3 scripts/cloud/restore.py --only cache  # optional saved scenery/runtime data
```

Use the explicit selections above while the evidence archive repair is pending.
Three files in the published `vectorfs-review-evidence.tar.gz` have paths that
disagree with its manifest. A default restore reaches evidence before workspaces
and stops at that check. `--only workspaces` restores the review-source trees
independently.

Authored aircraft/airport bakes and captures restore below `$VFS_STORAGE_ROOT`.
Evidence, patches, old traces, captures and review-source workspaces restore into
`.cache/cloud-recovery`. Historical `/Volumes/VectorFS/...` references in the
original reports are source-machine provenance: map them to the archive's
`evidence/volume/...` tree. `FILE-MANIFEST.json` records every saved file hash.
The restore helper verifies archive size/SHA and every file before publishing;
it rejects traversal, links and overwrites of changed files. Use a fresh recovery
directory if you have modified an earlier restoration.

Installed Rust/Blender applications, Cargo targets, dependency installations,
temporary executables and OS metadata stay local; bootstrap/rebuild recreates
them for the destination platform. The saved runtime cache is optional and does
not change upstream scenery availability or terms. Existing source licenses and
NOTICE.md apply; the asset set is not described as MIT-only.

For a focused CPU check: `cargo test --locked -p vfs-sim`. For a native full gate,
take `heavy-job`, run `cargo xtask verify` and native `--smoke` with restored assets,
then release the lease. Do not report a software/Linux run as M4 performance or
skip graphics gates to claim a full pass. GitHub Actions previously refused jobs
for account billing; moving agents does not itself fix that restriction.

Root AGENTS.md, CLAUDE.md and GEMINI.md point future sessions here. Agent launch
prompts are in `PROMPTS.md`. The migration validation record is `validation.json`.

All older dirty registered worktrees also have recovery branches listed in
`handoffs/worktree-inventory.json`, including early M3/M7 type drafts and review
probes. These are archival snapshots, not accepted implementations. The commit
messages skip CI because old diagnostic mutants are preserved verbatim. The
original indexes and source worktrees were not replaced. A full Git bundle on the
release provides an additional offline copy of local refs/history.

Migration validation completed: all four data archives match GitHub server SHA-256
digests and sizes; the final helper passed 14 tests in an independent GitHub clone
and downloaded/verified/restored all 86 authored-asset files. The offline Git
bundle and release checksums provide recovery as well. GitHub Actions did not
start any test step because the account billing/spending restriction remains.
The release tag anchors the initial migration snapshot; use the cloud-handoff
branch for the final validated helper and documentation.
