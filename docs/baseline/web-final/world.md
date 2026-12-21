# World and renderer

*A record of the web build, removed from the tree in M8 part 8 (docs/design/m8-web-retire.md). The code it describes is at the `web-final` tag, and at `a30c6a97`, the removal's parent.*

Covers `src/world/**` (except `metar.ts`), `src/renderer/**`, and the `geoid*` and `airports*` files in `public/assets`.

## Frames and units

| Item                                                 | Convention                                            |
| ---------------------------------------------------- | ----------------------------------------------------- |
| Latitude, longitude, runway heading                  | Radians. Heading is true                              |
| `Airport.elevation`, `Runway.elevation`              | Metres MSL                                            |
| `Geodetic.altitude`, `TerrainSample.heightEllipsoid` | Metres above WGS84                                    |
| `TerrainSample.normal`                               | Unit vector, ECEF                                     |
| `SensorFrame.utc`                                    | Unix epoch milliseconds                               |
| `Weather.cloudBase`                                  | Metres above the selected runway, matching METAR base |
| Three world space                                    | ECEF axes, translated so the eye is the origin        |
| Model space                                          | x forward, y up, z right                              |

Body attitude maps FRD into ECEF, so an object's world rotation is `attitude * MODEL_TO_BODY`.

## Terrain

`WorldTerrain` is the single elevation model. Physics calls `sample()`; Cesium and the depth proxy use `tileHeights()` and `surfaceEllipsoid()`. All three pass through the same private `resolve()`, which applies DEM interpolation, then runway patches. EGM96 is then added to get ellipsoidal height.

- **Source:** Terrarium tiles, decoded with `createImageBitmap` and `OffscreenCanvas`. Raw PNGs go in a FIFO Cache Storage of at most 512 entries of at most 1 MiB each; decoded heights use an LRU of 512 tiles. `prepare()` pins its tiles.
- **Geoid:** the unmodified GeographicLib 15-minute EGM96 grid, Catmull-Rom interpolated.
- **Runway patches:** planar between the two end elevations, blended into the DEM over 120 m. Reciprocal ends share one patch. Overlapping patches are weight-averaged, so crossings stay continuous. `HybridRenderer.setRunway` patches every runway at the airport, matching the simulation worker, so `patchHash` agrees when both instances hold the same airport.

Quality reporting:

| Quality   | Meaning                                                                            |
| --------- | ---------------------------------------------------------------------------------- |
| `patched` | Inside a runway patch or its blend                                                 |
| `dem`     | Terrarium level 12 or finer; physics requires level 14 outside full runway patches |
| `parent`  | Coarser ancestor tile; `ready()` is false                                          |
| `stale`   | No tile covers the point; the last good height is held                             |

If no height has ever been known, `sample()` returns `-Infinity` with `tileKey: 'unavailable'`. There is no ground contact, and nothing pretends the Earth is flat at sea level. `prepare()` never rejects on network failure; read `status` and `ready()`. A runway patch core stays usable with no network.

`new WorldTerrain({ source: 'local-test' })` swaps the DEM for original synthetic relief. Its status and tile keys say so.

## Rendering

Cesium draws the globe on the lower canvas. Three draws to a multisampled target with a depth texture, then composites premultiplied onto a transparent upper canvas. Both are drawn in one `update()` call, and Cesium's default render loop is off. No ion asset is used: imagery, terrain and sky are explicit.

- **Imagery:** Esri World Imagery loads first. `setImagery('esri' | 'nasa')` selects a source. After 12 consecutive Esri tile errors with no success between them, the renderer switches to NASA Blue Marble and `status` says so. Cancelled requests do not count. Choosing Esri again retries it. Esri's "no data" tile is discarded, so those areas show a parent tile. Attribution for the active source sits in a fixed bar at the bottom left, independent of Cesium's credit display, so the host UI must not cover it.
- **Occlusion:** a depth-only proxy built from the shared surface covers 5 km around the aircraft, with spacing from about 1.9 m at the centre to 200 m at the edge. It sits at least 3 mm under the surface, sinking further as cells grow, so it cannot punch holes in the runway. Three uses a reversed depth buffer where `EXT_clip_control` exists. A `ShadowMaterial` copy, lifted 2 cm above paint, catches the aircraft shadow on grass and runway alike.
- **Runway surface:** the opaque mesh in `runwayGeometry.ts` has its vertices on the physics surface with no lift, at 10 m by one eighth of the width. It draws over Cesium whatever LOD Cesium has loaded. Paint rises 1 to 1.5 cm and is split every 20 m to follow the curved surface.
- **Atmosphere:** Cesium's Rayleigh and Mie ground atmosphere is on, with fog near the camera. Cesium takes its sun from the same UTC clock.
- **Clouds:** a raymarched spherical shell with Beer and powder lighting and a two-lobe phase function. The march stops at Three depth and at a shell at local ground height. Scale and step count move between 0.25/26, 0.334/38 and 0.5/56 from frame time.
- **Sun:** a low-precision almanac ephemeris in `solar.ts`, used only for Three.
- **Lighting:** the runway scene carries edge, threshold, end and sequenced approach lights, plus PAPI.
- **Aircraft:** `trainer.ts` reads gear positions from `TRAINER`, so wheels meet the physics contact points. `loadAircraftModel(url)` swaps in a glTF exterior; nodes named after a `JointName` stay articulated.

## Measured

Measured on 2026-11-01 in headless Chrome with the Metal ANGLE backend at 1280x720, using a synthetic pose at KJAC, not the simulation worker. `update()` CPU cost was 3.3 ms median, 8.0 ms p99 and 12.9 ms worst over 600 frames while holding position. That excludes GPU time, so it is not a frame-rate result.

| Check                                                                                        | Result                                                               |
| -------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| Geoid against six NGA EGM96 test points                                                      | Within 0.010 m                                                       |
| KJAC DEM against OurAirports runway elevation                                                | 0.26 m at midfield                                                   |
| Runway mesh against physics, every runway of every airport, rough synthetic DEM              | Within 5 cm at all sampled gear locations                            |
| Cesium `getHeight` against physics at 78 off-runway points within 30 m of the aircraft, KJAC | Max 2.9 mm on the ground, 2.0 mm at 150 m AGL, 5.8 cm at 2000 m AGL  |
| Finest Cesium tile triangles against physics, deliberately noisy DEM, n=400                  | Median 6 mm, p95 3.0 cm, max 5.1 cm                                  |
| Earlier 65-point grid on that same DEM                                                       | Median 7 cm, p95 22 cm, max 36 cm                                    |
| Far-field Cesium `getHeight`, earlier 65-point build, about 4 km along the runway heading    | Median 3-9 mm, p95 0.03-0.72 m, max 4.3 m; not remeasured            |
| Blocking Esri in the browser                                                                 | Switched to NASA with its attribution; re-selecting Esri restored it |
| Sunk aircraft hidden by proxy; shadow on runway                                              | Passed by visual inspection                                          |
| glTF load, `destroy()` and DOM cleanup                                                       | Passed                                                               |

The deterministic checks are in `tests/renderer/surface-match.test.ts`. Run them with `npx vitest run tests/renderer`.

## Limitations

- No fidelity gate is claimed. Nothing was tested on mobile, on non-Apple GPUs, or by a human reviewer in motion.
- There is no WebGPU backend. Clouds and compositing are GLSL. Three's WebGPU renderer would need them rewritten in TSL, and Cesium has no WebGPU path, so a compatibility adapter would fork the cloud shaders. WebGL2 is the only path.
- Esri tiles come from the public keyless ArcGIS endpoint. Check Esri's terms before any commercial release.
- Blue Marble is about 500 m per pixel, so low-level ground is blurred colour when NASA is active.
- The 5 cm surface match holds on the runway mesh, and off-runway only once level 16 Cesium tiles have loaded. Before that, or farther from the camera, terrain triangles can part from physics by the amounts in the table above, so wheels can show gaps on grass.
- The proxy ends at 5 km and stops above 2500 m AGL. Beyond that, Three objects are not occluded by terrain. Clouds fall back to a ground shell, which ignores distant ridges.
- Three objects draw on top of Cesium's fog and atmosphere, so they get no aerial perspective.
- The runway and its lights are not occluded by terrain beyond the proxy, so they can show through a ridge more than 5 km from the aircraft.
- Water is detected only where Terrarium height is at or below zero. Inland lakes read as grass.
- Terrain has no vertex normals, so the globe has no hill shading beyond what the imagery holds.
- Web Mercator stops at about 85 degrees latitude, and heights clamp to the edge beyond it.
- Runway data is OurAirports, not surveyed. End elevations are rounded to whole feet. KJFK 04L's endpoints give 3461 m against a declared 3682 m; the endpoints are used. Only the selected runway has markings and lights, and those follow generic rules. PAPI placement and its 3-degree setting are assumptions.
- `approachPoint` crosses the threshold at runway height. Add threshold crossing height at the caller, as the simulation worker does.
- The physics worker and main thread hold separate `WorldTerrain` instances with separate tile caches. They can briefly differ in loaded quality.
- Cloud edges against the aircraft are low resolution. There is no temporal accumulation.

## Regenerating airports

```sh
node src/world/tools/build-airports.mjs airports.csv runways.csv egm96-15.pgm
```

This rewrites `src/world/airportData.ts` and `public/assets/airports-ourairports-subset.csv`. The source hashes are in both files.
