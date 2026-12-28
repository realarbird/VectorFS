# Notices

Original VectorFS source code: MIT, see LICENSE. Original procedural aircraft, runway geometry, icons and other authored visual assets are dedicated to the public domain under CC0 1.0: https://creativecommons.org/publicdomain/zero/1.0/ . Source code implementing those assets remains MIT.

External material retains its own licensing:

- Rust dependencies retain their package notices and lockfile identities.
- B612 and B612 Mono (Airbus / Eclipse PolarSys, designed by Intactile DESIGN): SIL Open Font License 1.1, vendored in `crates/vfs-ui/fonts/` (`B612-Regular.ttf`, `B612-Bold.ttf`, `B612Mono-Regular.ttf`, `B612Mono-Bold.ttf`, and license text `B612-OFL.txt`) from https://github.com/polarsys/b612 at commit `48ac6ba67ecab8123e8e36d6aa05367db0c7b638`.
- Barlow (Copyright 2017 The Barlow Project Authors, Jeremy Tribby): SIL Open Font License 1.1, vendored in `crates/vfs-ui/fonts/` (`Barlow-Regular.ttf`, `Barlow-Medium.ttf`, `Barlow-SemiBold.ttf`, `Barlow-Bold.ttf`, and license text `Barlow-OFL.txt`) from https://github.com/jpt/barlow at commit `dc2940e2e04ef4ec96c07e23e0f02aefbddd343b`.
- EGM96: US Government data; GeographicLib grid packaging. Source and SHA256: `public/assets/geoid-NOTICE.txt`.
- KJAC taxiway/apron pavement: OpenStreetMap-derived database, © OpenStreetMap contributors, ODbL 1.0 (https://opendatacommons.org/licenses/odbl/1-0/); https://www.openstreetmap.org/copyright . Sanitized source, original-response provenance, inferred configuration, deterministic bake and license notice are included under `crates/vfs-world/data/pavement/KJAC/`. These data are separately licensed, not MIT/CC0 procedural geometry. The native data credit remains visible even without streamed building tiles.
- Taxiway/apron pavement at other airports: generated on the user's machine from the streamed OpenFreeMap vector tiles (© OpenStreetMap contributors, ODbL 1.0; OpenMapTiles; tiles by OpenFreeMap), held in memory for the flight and never redistributed; the simulator credits the OpenStreetMap database while such a layout is in use.
- The star positions and photometry in `crates/vfs-render/data/stars.csv` are adapted from David Nash's Augmented Tycho–HYG (AT-HYG) v3.2 and shared under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). The input is the [reduced-m10 CSV](https://github.com/astronexus/ATHYG-Database/blob/650346e2bc57f664eb411bc5f44ffd94b8006af2/data/subsets/athyg_32_reduced_m10.csv.gz) under the [upstream licence](https://github.com/astronexus/ATHYG-Database/blob/650346e2bc57f664eb411bc5f44ffd94b8006af2/LICENSE). We selected Hipparcos V magnitudes through 6.0 with measured B−V colours and Tycho-2 or Hipparcos positions (ESA, The Hipparcos and Tycho Catalogues, 1997, ESA SP-1200, and Høg et al., Tycho-2, 2000). We retained AT-HYG IDs, converted right ascension to degrees, rounded both coordinates to six decimal places and sorted by magnitude. To reproduce the CSV, run `python3 crates/vfs-render/data/import_stars.py athyg_32_reduced_m10.csv.gz`. The importer checks the source SHA-256 before writing to standard output.
- The world's windsocks (`crates/vfs-world/data/windsocks/`): an OpenStreetMap-derived database, © OpenStreetMap contributors, ODbL 1.0 (https://opendatacommons.org/licenses/odbl/1-0/); https://www.openstreetmap.org/copyright . The `aeroway=windsock` nodes within 1 km of a runway in the airport database, made by `cargo xtask windsocks` from an Overpass answer; the query, the map's time, the counts and the SHA256 are in `manifest.json` there. The file is separately licensed, not MIT/CC0 geometry. OpenStreetMap is credited on screen even without streamed tiles.
- OurAirports subset: public domain, community-maintained. Version/source hashes: `public/assets/airports-NOTICE.txt` and the CSV header.
- The airport database (`crates/vfs-world/data/airports/`): made by `cargo xtask airports` from OurAirports (public domain, community-maintained, https://ourairports.com/data/), the Federal Aviation Administration's 28-day NASR subscription (a work of the US Government, not subject to copyright in the United States, 17 U.S.C. 105) and heights read from the Terrarium tiles below. Versions and SHA256: `manifest.json` there. Not for navigation.
- World Magnetic Model 2025 (`crates/vfs-world/data/magnetic/`): NOAA National Centers for Environmental Information and the British Geological Survey; US Government data in the public domain, unmodified. https://www.ncei.noaa.gov/products/world-magnetic-model .
- Terrarium terrain: Mapzen Terrain Tiles hosted by AWS, assembled from multiple elevation datasets. Attribution and source-specific notices: https://github.com/tilezen/joerd/blob/master/docs/attribution.md and https://registry.opendata.aws/terrain-tiles/ . Runtime tiles are streamed and cached; bounded numerical-test subsets with source hashes and attribution are bundled under crates/vfs-world/tests/fixtures/.
- ESA WorldCover 10 m 2021 v200 land cover: © ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium. CC BY 4.0: https://creativecommons.org/licenses/by/4.0/ ; https://esa-worldcover.org/ . Streamed and cached at runtime; the credit is shown in the simulator.
- The map of dry ground (`crates/vfs-world/data/dry-ground/`): made by `cargo xtask dry-ground` from ESA WorldCover 10 m 2021 v200 as above, CC BY 4.0, and changed: near airports at the sea's level, its classes are reduced to one bit a cell, dry or not, on cells of two pixels of a zoom 14 map tile. It's bundled with the app, and the same credit is shown in the simulator. SHA256: `manifest.json` there.
- The KJAC seed: the packaged app's `data/seed/` carries, unmodified as served, Terrarium elevation tiles at zooms 10 to 14 within 100 km of Jackson Hole Airport (KJAC) and ESA WorldCover blocks (square N42W111) for the 12 km round it, so a first flight there needs no network. At those zooms over the United States the tiles are built from SRTM and 3DEP (formerly NED): "United States 3DEP (formerly NED) and global GMTED2010 and SRTM terrain data courtesy of the U.S. Geological Survey", with Mapzen's hosted tiles credited as above; WorldCover's terms are above. Each file's path, source URL and SHA-256 are in `crates/vfs-world/data/seed/KJAC/manifest.json` (docs/design/m8-offline-seed.md).
- NASA GIBS Blue Marble: NASA Earthdata imagery attribution. https://earthdata.nasa.gov/centers/gibs . Streamed, not bundled.
- Esri World Imagery: Esri, Vantor, Earthstar Geographics and the GIS User Community. Streamed from the public ArcGIS service and held in memory only, never written to disk; access does not transfer redistribution rights. Attribution remains visible in the simulator. Review provider terms for your deployment.
- GPWS WAV recordings: FlightGear fgdata, GPL-2.0. Unmodified files, pinned revision/source URLs and individual SHA256 hashes are in `public/assets/audio/NOTICE.json`; complete GPL-2.0 text is alongside them. These recordings form a separately licensed asset collection. The application and original source are not described as wholly MIT-licensed assets.

No manufacturer endorsement or aircraft certification is implied. The simulated airports and terrain are unsuitable for real-world navigation.

## Deterministic native math

crates/vfs-core/src/fdlibm adapts the Sun fdlibm algorithms and V8 modifications from Node v26.7.0, with safe Rust translations derived in part from rust-lang/libm 0.2.8. The Sun notice is preserved in each source file. V8 BSD and Rust adaptation MIT notices are reproduced in that directory as LICENSE-V8 and LICENSE-RUST-MIT.

Copyright (C) 1993, 2004 by Sun Microsystems, Inc. All rights reserved.

Developed at SunSoft, a Sun Microsystems, Inc. business. Permission to use, copy, modify, and distribute this software is freely granted, provided that this notice is preserved.

Modified significantly by Google Inc. Copyright 2016 the V8 project authors. All rights reserved.

Sources: https://raw.githubusercontent.com/nodejs/node/v26.7.0/deps/v8/src/base/ieee754.cc and https://static.crates.io/crates/libm/libm-0.2.8.crate .

### V8 BSD license

Copyright 2014, the V8 project authors. All rights reserved.
Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

    * Redistributions of source code must retain the above copyright
      notice, this list of conditions and the following disclaimer.
    * Redistributions in binary form must reproduce the above
      copyright notice, this list of conditions and the following
      disclaimer in the documentation and/or other materials provided
      with the distribution.
    * Neither the name of Google Inc. nor the names of its
      contributors may be used to endorse or promote products derived
      from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

## MVT schema and OpenFreeMap test data

`crates/vfs-world/src/vector/mvt-schema.proto` is the Mapbox Vector Tile 2.1 schema (trailing whitespace removed)
from https://github.com/mapbox/vector-tile-spec/blob/master/2.1/vector_tile.proto .
The adjacent `wire.rs` is a Rust adaptation of its field definitions, using opaque child payloads
for bounded preflight. © Mapbox; licensed under Creative Commons Attribution 3.0 Unported.
The full license is retained in `crates/vfs-world/src/vector/MVT-LICENSE`.

`crates/vfs-world/tests/fixtures/vector/kbos-14-4960-6059.pbf` is an unchanged small data extract:
© OpenStreetMap contributors (https://www.openstreetmap.org/copyright), OpenMapTiles
(https://openmaptiles.org/), tiles by OpenFreeMap (https://openfreemap.org/).
OSM data is licensed under ODbL 1.0, https://opendatacommons.org/licenses/odbl/1-0/ .
The fixture README records its source, access date, hash and attribution. Application MIT licensing
does not replace the data license. Native scenery displays must retain this source attribution.
