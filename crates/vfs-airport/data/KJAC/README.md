# KJAC runway holding positions

`holding-positions.json` holds the four runway holding-position lines OpenStreetMap maps at KJAC
(ways tagged `aeroway=holding_position`, `holding_position:type=runway`: A1 to A4 at runway
01/19). vfs-airport paints the FAA runway holding position marking along them. It is drawing data
only: the physics surface and its replay identity come from the separate pavement bake in
`crates/vfs-world/data/pavement/KJAC`, which this does not touch.

The data are © OpenStreetMap contributors, under the
[ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/) (https://www.openstreetmap.org/copyright),
like the pavement bake. The app's credits name OpenStreetMap for its airport data. Way ids,
versions, timestamps, names and node coordinates are kept, so the extract can be checked against
the map; contributor names and changeset ids are not copied.

Reproduce it, with the bounding box and date recorded in the file:

```sh
curl -sS -o map.xml "https://api.openstreetmap.org/api/0.6/map?bbox=-110.750,43.592,-110.726,43.622"
python3 -I crates/vfs-airport/data/osm_holding_positions.py map.xml KJAC \
  "https://api.openstreetmap.org/api/0.6/map?bbox=-110.750,43.592,-110.726,43.622" 2026-11-09 \
  > crates/vfs-airport/data/KJAC/holding-positions.json
```

The lines lie 104 to 116 m from the runway centreline. Their positions are as mapped, not
surveyed; comparing them with imagery is part of the visual sign-off.
