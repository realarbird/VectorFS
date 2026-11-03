# Notices

Original VectorFS source code: MIT, see LICENSE. Original procedural aircraft, runway geometry, icons and other authored visual assets are dedicated to the public domain under CC0 1.0: https://creativecommons.org/publicdomain/zero/1.0/ . Source code implementing those assets remains MIT.

External material retains its own licensing:

- CesiumJS: Apache-2.0, `public/licenses/Cesium-Apache-2.0.txt`; Three.js: MIT, `public/licenses/Three-MIT.txt`. Other npm/Rust dependencies retain their package notices and lockfile identities.
- Inter and IBM Plex Mono: SIL Open Font License 1.1, bundled in `public/licenses/`.
- B612 and B612 Mono (Airbus / Eclipse PolarSys, designed by Intactile DESIGN): SIL Open Font License 1.1, vendored in `crates/vfs-ui/fonts/` (`B612-Regular.ttf`, `B612-Bold.ttf`, `B612Mono-Regular.ttf`, `B612Mono-Bold.ttf`, and license text `B612-OFL.txt`) from https://github.com/polarsys/b612 at commit `48ac6ba67ecab8123e8e36d6aa05367db0c7b638`.
- Barlow (Copyright 2017 The Barlow Project Authors, Jeremy Tribby): SIL Open Font License 1.1, vendored in `crates/vfs-ui/fonts/` (`Barlow-Regular.ttf`, `Barlow-Medium.ttf`, `Barlow-SemiBold.ttf`, `Barlow-Bold.ttf`, and license text `Barlow-OFL.txt`) from https://github.com/jpt/barlow at commit `dc2940e2e04ef4ec96c07e23e0f02aefbddd343b`.
- EGM96: US Government data; GeographicLib grid packaging. Source and SHA256: `public/assets/geoid-NOTICE.txt`.
- OurAirports subset: public domain, community-maintained. Version/source hashes: `public/assets/airports-NOTICE.txt` and the CSV header.
- Terrarium terrain: Mapzen Terrain Tiles hosted by AWS, assembled from multiple elevation datasets. Attribution and source-specific notices: https://github.com/tilezen/joerd/blob/master/docs/attribution.md and https://registry.opendata.aws/terrain-tiles/ . Tiles are streamed and cached, not redistributed in this repository.
- NASA GIBS Blue Marble: NASA Earthdata imagery attribution. https://earthdata.nasa.gov/centers/gibs . Streamed, not bundled.
- Esri World Imagery: Esri, Vantor, Earthstar Geographics and the GIS User Community. Streamed from the public ArcGIS service; access does not transfer redistribution rights. Attribution remains visible in the simulator. Review provider terms for your deployment.
- GPWS WAV recordings: FlightGear fgdata, GPL-2.0. Unmodified files, pinned revision/source URLs and individual SHA256 hashes are in `public/assets/audio/NOTICE.json`; complete GPL-2.0 text is alongside them. These recordings form a separately licensed asset collection. The application and original source are not described as wholly MIT-licensed assets.

No manufacturer endorsement or aircraft certification is implied. The simulated airports and terrain are unsuitable for real-world navigation.
