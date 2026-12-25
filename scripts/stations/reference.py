#!/usr/bin/env python3
"""The radio stations as docs/design/m8-radio-navigation.md has them, worked out apart from `cargo xtask stations`.

    reference.py table --sources DIR --faa DIR --runways FILE --airports FILE --out FILE

DIR of --sources holds OurAirports' navaids.csv and NOAA's WMM2025.COF; DIR of --faa the FAA's ILS_*.csv, NAV_BASE.csv,
APT_BASE.csv and APT_RWY_END.csv, unzipped. The two FILEs are the airport reference's own answer (../airports/reference.py).
Writes one line for each station (S), localizer (L), glideslope (G), ILS DME (D) and marker (M), and prints the counts.
"""
import argparse
import collections
import csv
import json
import math
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../airports"))
import reference as airports  # noqa: E402  the magnetic model, and rounding

FT = 0.3048
A, E2 = 6378137.0, 0.00669437999014133
MEAN = 6371008.8
YEAR = 2026.98          # the pinned files' date, for a variation nobody states
USE = {"TERMINAL": "T", "LO": "L", "RNAV": "L", "": "L", "HI": "H", "BOTH": "H"}
FAA_KIND = {"VOR/DME": "VOR-DME", "NDB/DME": "NDB-DME"}
LOCALIZER = {"LS": "LOC", "LD": "LOC", "LG": "LOC", "LC": "LOC", "LE": "LOC", "LA": "LDA", "DD": "LDA", "SF": "SDF", "SD": "SDF"}


def rows(folder, name):
    with open(os.path.join(folder, name), encoding="utf-8-sig", errors="strict", newline="") as f:
        return list(csv.DictReader(f))


def faa_rows(folder, name):
    with open(os.path.join(folder, name), encoding="latin-1", newline="") as f:
        return list(csv.DictReader(f))


def paired(channel):
    """The VHF frequency, kHz, that a DME or TACAN channel is tuned by, or None for one with none."""
    m = re.fullmatch(r"0*(\d+)([XY])", channel.strip())
    if not m:
        return None
    n, half = int(m[1]), 50 if m[2] == "Y" else 0
    if 17 <= n <= 59:
        return 108000 + 100 * (n - 17) + half
    if 70 <= n <= 126:
        return 112300 + 100 * (n - 70) + half
    return None


def ecef(lat, lon):
    la, lo = math.radians(lat), math.radians(lon)
    n = A / math.sqrt(1 - E2 * math.sin(la) ** 2)
    return n * math.cos(la) * math.cos(lo), n * math.cos(la) * math.sin(lo), n * (1 - E2) * math.sin(la)


def level(near, point):
    """`point` east and north of `near`, metres, on the plane level there."""
    la, lo = map(math.radians, near)
    d = [b - a for a, b in zip(ecef(*near), ecef(*point))]
    east = -math.sin(lo) * d[0] + math.cos(lo) * d[1]
    north = -math.sin(la) * math.cos(lo) * d[0] - math.sin(la) * math.sin(lo) * d[1] + math.cos(la) * d[2]
    return east, north


def apart(p, q):
    a, b = math.radians(p[0]), math.radians(q[0])
    h = math.sin((b - a) / 2) ** 2 + math.cos(a) * math.cos(b) * math.sin(math.radians(q[1] - p[1]) / 2) ** 2
    return 2 * MEAN * math.asin(min(1.0, math.sqrt(h)))


def at(row, lat="LAT_DECIMAL", lon="LONG_DECIMAL"):
    return (float(row[lat]), float(row[lon])) if row[lat].strip() and row[lon].strip() else None


def feet(text):
    return "" if not text.strip() else airports.nearest(float(text) * FT * 10)


def e7(p):
    return [airports.nearest(p[0] * 1e7), airports.nearest(p[1] * 1e7)]


def in_band(khz):
    return khz is not None and 108000 <= khz <= 117950


def stations(args, out):
    lines, faa = [], collections.defaultdict(list)
    model = airports.load_wmm(os.path.join(args.sources, "WMM2025.COF"))

    def add(source, ident, name, country, kind, p, elevation, khz, use, dme_use, dme_khz, dme_at, variation):
        vor = kind.startswith("VOR")
        if vor and not in_band(khz):
            out["station: a VOR with no VOR frequency"] += 1
            return
        if kind in ("DME", "TACAN"):
            if not in_band(dme_khz):
                out["station: a channel with no civil frequency"] += 1
                return
            khz = dme_khz
        has = dme_khz if in_band(dme_khz) and kind not in ("VOR", "NDB") else ""
        if has == "" and kind in ("VOR-DME", "VORTAC", "NDB-DME"):
            out["(noted) station: its DME has no frequency"] += 1
        estimated = 0
        if not vor:
            variation = ""
        elif variation == "":
            variation, estimated = airports.declination(model, p[0], p[1], YEAR), 1
            out["(noted) station: variation from the model"] += 1
        if elevation == "" and not kind.startswith("NDB"):
            out["(noted) station: no elevation"] += 1
        lines.append(["S", source, ident, name, country, kind, *e7(p), elevation, khz, use if vor else "",
                      dme_use if has != "" else "", has, *e7(dme_at if has != "" and dme_at else p),
                      "" if variation == "" else airports.nearest(variation * 100), estimated])
        out[f"stations: {kind}, {'the FAA' if source == 'F' else 'OurAirports'}"] += 1

    for r in faa_rows(args.faa, "NAV_BASE.csv"):
        kind = FAA_KIND.get(r["NAV_TYPE"], r["NAV_TYPE"])
        faa[r["NAV_ID"]].append(at(r))
        if kind in ("VOT", "FAN MARKER", "MARINE NDB"):
            out[f"station: a {kind}"] += 1
        elif r["NAV_STATUS"] == "SHUTDOWN":
            out["station: shut down"] += 1
        else:
            f = float(r["FREQ"]) if r["FREQ"].strip() else None
            khz = None if f is None else airports.nearest(f if kind.startswith("NDB") else f * 1000)
            v = "" if not r["MAG_VARN"].strip() else float(r["MAG_VARN"]) * (-1 if r["MAG_VARN_HEMIS"] == "W" else 1)
            add("F", r["NAV_ID"], airports.title(r["NAME"]), r["COUNTRY_CODE"], kind, at(r), feet(r["ELEV"]), khz,
                r["ALT_CODE"] or "T", r["DME_SSV"] or r["ALT_CODE"] or "T", paired(r["CHAN"]),
                at(r, "TACAN_DME_LAT_DECIMAL", "TACAN_DME_LONG_DECIMAL"), v)
    for r in rows(args.sources, "navaids.csv"):
        p = float(r["latitude_deg"]), float(r["longitude_deg"])
        if r["iso_country"] == "US":
            out["station: OurAirports' in the US"] += 1
        elif re.search(r"\((closed|decom)", r["name"], re.IGNORECASE):
            out["station: its name says it's closed"] += 1
        elif any(apart(p, q) < 10_000 for q in faa[r["ident"]]):
            out["station: OurAirports' of one the FAA lists"] += 1
        else:
            use = USE[r["usageType"]]
            dme = paired(r["dme_channel"]) if r["dme_channel"] else int(r["dme_frequency_khz"] or 0)
            v = float(r["slaved_variation_deg"]) if r["slaved_variation_deg"] else ""
            add("O", r["ident"], r["name"], r["iso_country"], r["type"], p, feet(r["elevation_ft"]),
                int(r["frequency_khz"]), use, use, dme, at(r, "dme_latitude_deg", "dme_longitude_deg"), v)
    return lines


def landing(args, out):
    """The ILSs, each laid off along and across the FAA's survey of its runway."""
    lines = []
    have = collections.defaultdict(set)
    with open(args.runways, encoding="utf-8") as f:
        for v in csv.reader(f, delimiter="\t", quoting=csv.QUOTE_NONE):
            have[v[0]] |= {(airports.norm(i), v[1]) for i in v[1].split("/")}
    codes = {}
    with open(args.airports, encoding="utf-8") as f:
        for v in csv.reader(f, delimiter="\t", quoting=csv.QUOTE_NONE):
            if v[0] in have:
                codes.setdefault(("icao", v[1] or v[0]), (v[0], int(v[9]) / 1e7, int(v[10]) / 1e7))
                codes.setdefault(("local", v[4]), (v[0], int(v[9]) / 1e7, int(v[10]) / 1e7))
    base = {r["SITE_NO"]: r for r in faa_rows(args.faa, "APT_BASE.csv") if r["SITE_TYPE_CODE"] == "A"}
    ends, pairs = {}, collections.defaultdict(list)
    for r in faa_rows(args.faa, "APT_RWY_END.csv"):
        if r["SITE_TYPE_CODE"] == "A":
            ends[r["SITE_NO"], r["RWY_END_ID"]] = r
            pairs[r["SITE_NO"], r["RWY_ID"]].append(r)

    def airport(site):
        r = base.get(site)
        if r is None:
            return None
        found = [codes.get(("icao", r["ICAO_ID"])) if r["ICAO_ID"] else None, codes.get(("local", r["ARPT_ID"]))]
        found = [f for f in found if f and apart(f[1:], at(r)) < 10_000]
        return found[0][0] if found else None

    def runway(r):
        """The airport's ident, the end, and what lays a point off along and across the runway."""
        end = ends.get((r["SITE_NO"], r["RWY_END_ID"]))
        ident = airport(r["SITE_NO"])
        if end is None or ident is None:
            return None
        far = [e for e in pairs[r["SITE_NO"], end["RWY_ID"]] if e is not end]
        names = {name for i, name in have[ident] if i == airports.norm(r["RWY_END_ID"])}
        if len(far) != 1 or at(end) is None or at(far[0]) is None or not names:
            return None
        east, north = level(at(end), at(far[0]))
        length = math.hypot(east, north)

        def lay(p):
            e, n = level(at(end), p)
            return (e * east + n * north) / length, (e * north - n * east) / length
        name = next(i for i in min(names).split("/") if airports.norm(i) == airports.norm(r["RWY_END_ID"]))
        return ident, name, lay, math.degrees(math.atan2(east, north))

    known = {}
    for r in faa_rows(args.faa, "ILS_BASE.csv"):
        found = runway(r)
        if r["COMPONENT_STATUS"] == "SHUTDOWN":
            out["localizer: shut down"] += 1
        elif found is None:
            out["localizer: its runway isn't in the database"] += 1
        elif at(r) is None or not r["LOC_FREQ"].strip() or not r["SITE_ELEVATION"].strip():
            out["localizer: no place, height or frequency"] += 1
        else:
            ident, end, lay, bearing = found
            along, across = lay(at(r))
            turned = 0.0
            if abs(across) <= 10:
                across = 0.0
            else:
                stated = float(r["APCH_BEAR"]) + float(r["MAG_VAR"]) * (-1 if r["MAG_VAR_HEMIS"] == "W" else 1)
                turned = (stated - bearing + 180) % 360 - 180
                out["(noted) localizer: off the centerline"] += 1
            kind = LOCALIZER[r["SYSTEM_TYPE_CODE"]]
            khz = airports.nearest(float(r["LOC_FREQ"]) * 1000)
            call = r["ILS_LOC_ID"] if kind == "SDF" else "I" + r["ILS_LOC_ID"]
            back = int(r["BK_COURSE_STATUS_CODE"] in ("N", "R", "Y"))
            known[r["SITE_NO"], r["RWY_END_ID"], r["ILS_LOC_ID"]] = (ident, end, lay, khz)
            lines.append(["L", ident, end, call, kind, r["CATEGORY"], khz, airports.nearest(turned * 100),
                          airports.nearest(along * 10), airports.nearest(across * 10), feet(r["SITE_ELEVATION"]), back])
            out[f"localizers: {kind}"] += 1
    for letter, name, what in (("G", "ILS_GS.csv", "glideslope"), ("D", "ILS_DME.csv", "ILS DME"),
                               ("M", "ILS_MKR.csv", "marker")):
        for r in faa_rows(args.faa, name):
            loc = known.get((r["SITE_NO"], r["RWY_END_ID"], r["ILS_LOC_ID"]))
            if loc is None:
                out[f"{what}: its localizer isn't in the database"] += 1
            elif r["COMPONENT_STATUS"] == "SHUTDOWN":
                out[f"{what}: shut down"] += 1
            elif at(r) is None or not r["SITE_ELEVATION"].strip():
                out[f"{what}: no place or height"] += 1
            elif letter == "D" and paired(r["CHANNEL"]) != loc[3]:
                out[f"{what}: not on its localizer's channel"] += 1
            elif letter == "G" and not 2 <= float(r["G_S_ANGLE"] or 0) <= 7:
                out[f"{what}: no usable angle"] += 1
            else:
                along, across = loc[2](at(r))
                extra = {"G": lambda: airports.nearest(float(r["G_S_ANGLE"]) * 100), "D": lambda: "",
                         "M": lambda: r["ILS_COMP_TYPE_CODE"]}[letter]()
                lines.append([letter, loc[0], loc[1], r["ILS_LOC_ID"], extra, airports.nearest(along * 10),
                              airports.nearest(across * 10), feet(r["SITE_ELEVATION"])])
                out[f"{what}s"] += 1
    return lines


def table(args):
    out = collections.Counter()
    lines = sorted("\t".join(map(str, v)) + "\n" for v in stations(args, out) + landing(args, out))
    with open(args.out, "w", encoding="utf-8", newline="") as o:
        o.writelines(lines)
    print(json.dumps(dict(sorted(out.items())), indent=1))


def main():
    top = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = top.add_subparsers(dest="command", required=True)
    s = sub.add_parser("table")
    for name in ("sources", "faa", "runways", "airports", "out"):
        s.add_argument(f"--{name}", required=True)
    table(top.parse_args())


if __name__ == "__main__":
    main()
