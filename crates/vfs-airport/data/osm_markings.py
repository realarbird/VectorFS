#!/usr/bin/env python3
"""Extracts an airport's painted ground markings from an OpenStreetMap API map download.

Usage: osm_markings.py MAP.xml ICAO SOURCE_URL FETCHED_DATE > markings.json

Keeps the ways vfs-airport paints, with their kind:
  holding_position  aeroway=holding_position, holding_position:type=runway
  taxilane          aeroway=taxilane
  parking_position  aeroway=parking_position drawn as a line (a stand's lead-in line)
with their ids, versions, timestamps, names or refs and node coordinates, so the output can be
checked against the map. No contributor names or changeset ids are copied. Standard library only.
"""
import json
import sys
import xml.etree.ElementTree as ET


def kind_of(tags: dict) -> str | None:
    aeroway = tags.get("aeroway")
    if aeroway == "holding_position" and tags.get("holding_position:type") == "runway":
        return "holding_position"
    if aeroway in ("taxilane", "parking_position"):
        return aeroway
    return None


def main() -> None:
    path, icao, source, fetched = sys.argv[1:5]
    root = ET.parse(path).getroot()
    nodes = {n.get("id"): (float(n.get("lat")), float(n.get("lon"))) for n in root.iter("node")}
    lines = []
    for way in root.iter("way"):
        tags = {t.get("k"): t.get("v") for t in way.iter("tag")}
        kind = kind_of(tags)
        refs = [nd.get("ref") for nd in way.iter("nd")]
        # A parking position mapped as an area is not a line to paint.
        if kind is None or len(refs) < 2 or (kind == "parking_position" and refs[0] == refs[-1]):
            continue
        lines.append({
            "kind": kind,
            "id": int(way.get("id")),
            "version": int(way.get("version")),
            "timestamp": way.get("timestamp"),
            "name": tags.get("name") or tags.get("ref") or "",
            "points": [list(nodes[r]) for r in refs],
        })
    lines.sort(key=lambda line: (line["kind"], line["id"]))
    json.dump({
        "schema": 1,
        "airport": icao,
        "license": "ODbL-1.0",
        "attribution": "© OpenStreetMap contributors",
        "source": source,
        "fetched": fetched,
        "lines": lines,
    }, sys.stdout, indent=1, ensure_ascii=False)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
