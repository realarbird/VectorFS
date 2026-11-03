# Frozen terrain inputs

Small Terrarium PNG subsets at Jackson Hole (KJAC) and Boston Logan (KBOS), accessed 3 November 2026 from Mapzen Terrain Tiles on AWS. Each airport includes its 5 by 5 level-14 contact preparation footprint and 3 by 3 parent footprints at levels 11, 8 and 5. The manifest contains the exact tile coordinates, source URLs, PNG SHA-256, decoded f32 SHA-256, region membership and byte count. The two regions total less than the agreed 10 MB limit.

The existing GeographicLib EGM96 grid remains at `public/assets/geoid-egm96-15.pgm`; its pinned hash is in the manifest. See `public/assets/geoid-NOTICE.txt` for its original provenance. OurAirports runway geometry remains the original source subset, with its notice in `public/assets/airports-NOTICE.txt`.

Attribution: Mapzen; United States 3DEP (formerly NED), GMTED2010 and SRTM terrain data courtesy of the U.S. Geological Survey; global ETOPO1 terrain data from NOAA. Coarse North American parent tiles can include Canadian terrain containing information licensed under the Open Government Licence – Canada. Source-specific attribution and license details are maintained by the dataset publisher:

- https://registry.opendata.aws/terrain-tiles/
- https://github.com/tilezen/joerd/blob/master/docs/attribution.md

These fixtures retain their data-source terms; the repository's code license does not replace them. No imagery or scanned cities are included.

The oracle injects a deterministic PNG transport/decoder into the unchanged WorldTerrain implementation. All available tiles are loaded before simulation. An absent key remains absent and never causes a live request. Separate resident, parent-only and missing cases exercise source fallback behavior. The frozen tile boundary is part of each test, not an unlimited scenery dataset.
