# KJAC airport pavement database

This directory is a separately licensed OpenStreetMap-derived database under
[ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/). Attribution:
**© OpenStreetMap contributors**, https://www.openstreetmap.org/copyright .
The Rust implementation remains MIT. These data are not original CC0 procedural assets.

`source.json` is a bounded, sanitized OSM map-API extract: 31 taxiway ways and two
apron multipolygon relations. Both relations have one closed outer member; the
main apron also has a closed inner exclusion. Their coordinates and topology are
retained in the bake. Contributor usernames, user IDs and changeset IDs are not
included. IDs, versions, feature timestamps, required tags and geometry remain.
`provenance.json` records the endpoint, fetch time and original response SHA256,
plus the sanitized-source, config and generated-data hashes. No Gateway data are used.

`config.json` explicitly supplies the initial 20 m corridor width, a common height
reference (runway 19) and per-way overrides. Every corridor width is **inferred, not
surveyed**. The empty override map is intentional: imagery comparison and width
adjustments remain part of M4 visual sign-off. Configuration errors and unknown
way IDs fail the bake rather than falling back silently.

Two taxiway ways are tagged asphalt. The other 29 taxiway ways and both apron
relations lack a surface tag. Their configured asphalt classification is also
marked inferred with its reason. Asphalt and concrete use the existing simulator
hard-surface coefficient (0.78); this is not a measured friction record.

The runtime uses the union of distance-to-segment corridors, giving analytic round
caps and joins without junction gaps. Aprons use their original outer and inner
rings. The common runway's longitudinal MSL plane supplies height; DEM blending
extends 10 m outside geometry. Only the actual pavement footprint changes the
friction class. Existing runway flattening takes priority, and full-weight runway
height calculations retain their previous bits. Terrain geometry and physics use
the same immutable surface. No HTTP, file reads or clock access occur in sampling.

Reproduce from local inputs (no network or API key):

```sh
source scripts/env.sh codex
cargo run --locked -p vfs-bake -- pavement \
  --source crates/vfs-world/data/pavement/KJAC/source.json \
  --config crates/vfs-world/data/pavement/KJAC/config.json \
  crates/vfs-world/data/pavement/KJAC/pavement.json
```

The baked JSON is committed because it defines physics and replay identity. It
contains the source/config SHA256, source IDs and versions, material assumptions
and width assumptions. Raster/GLB/texture bakes continue to live outside git.
Runtime loading validates bounds, ring topology, source/material metadata and the
height reference before publishing an airport replacement. Other airports keep
their existing runway-only behavior until a separately sourced bake is added.
