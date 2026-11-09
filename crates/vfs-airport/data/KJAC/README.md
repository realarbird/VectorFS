# KJAC painted markings

`markings.json` holds the ground markings OpenStreetMap maps at KJAC that vfs-airport paints:

- **Runway holding positions:** ways tagged `aeroway=holding_position` and
  `holding_position:type=runway`, A1 to A4 at runway 01/19, 104 to 116 m from the centreline.
  They get the FAA runway holding position marking.
- **Taxilanes** (`aeroway=taxilane`, two) and **stands' lead-in lines** (`aeroway=parking_position`
  drawn as lines, stands 1 to 11). They get a plain yellow line.

It is drawing data only. The physics surface and its replay identity come from the separate
pavement bake in `crates/vfs-world/data/pavement/KJAC`, which this does not touch.

The data are © OpenStreetMap contributors, under the
[ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/) (https://www.openstreetmap.org/copyright),
like the pavement bake. The app's credits name OpenStreetMap for its airport data. Each line's
kind, way id, version, timestamp, name or ref and node coordinates are kept, so the extract can be
checked against the map; contributor names and changeset ids are not copied.

Reproduce it, with the bounding box and date recorded in the file:

```sh
curl -sS -o map.xml "https://api.openstreetmap.org/api/0.6/map?bbox=-110.750,43.592,-110.726,43.622"
python3 -I crates/vfs-airport/data/osm_markings.py map.xml KJAC \
  "https://api.openstreetmap.org/api/0.6/map?bbox=-110.750,43.592,-110.726,43.622" 2026-11-09 \
  > crates/vfs-airport/data/KJAC/markings.json
```

The positions are as mapped, not surveyed; comparing them with imagery is part of the visual
sign-off.
