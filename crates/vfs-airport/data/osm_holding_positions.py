#!/usr/bin/env python3
"""Extracts an airport's runway holding-position lines from an OpenStreetMap API map download.

Usage: osm_holding_positions.py MAP.xml ICAO SOURCE_URL FETCHED_DATE > holding-positions.json

Keeps only ways tagged aeroway=holding_position with holding_position:type=runway, with their
ids, versions, timestamps, names and node coordinates, so the output can be checked against the
map. No contributor names or changeset ids are copied. Standard library only.
"""
import json
import sys
import xml.etree.ElementTree as ET


def main() -> None:
    path, icao, source, fetched = sys.argv[1:5]
    root = ET.parse(path).getroot()
    nodes = {n.get("id"): (float(n.get("lat")), float(n.get("lon"))) for n in root.iter("node")}
    lines = []
    for way in root.iter("way"):
        tags = {t.get("k"): t.get("v") for t in way.iter("tag")}
        if tags.get("aeroway") != "holding_position" or tags.get("holding_position:type") != "runway":
            continue
        points = [list(nodes[nd.get("ref")]) for nd in way.iter("nd")]
        lines.append({
            "id": int(way.get("id")),
            "version": int(way.get("version")),
            "timestamp": way.get("timestamp"),
            "name": tags.get("name", ""),
            "points": points,
        })
    lines.sort(key=lambda line: line["id"])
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
