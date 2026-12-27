#!/usr/bin/env python3
"""The airport database's reference: docs/design/m8-every-airport.md's rules, written apart from
the Rust recipe (`cargo xtask airports`) so each can check the other.

  reference.py ground --sources DIR --tiles DIR --out FILE    what the elevation tiles say (needs
                                                              numpy and Pillow, and the tiles)
  reference.py table  --sources DIR --ground FILE --out FILE  the accepted table and the counts

DIR holds the pinned sources, unpacked: airports.csv, runways.csv, countries.csv (OurAirports),
APT_BASE.csv, APT_RWY.csv, APT_RWY_END.csv (the FAA's NASR) and WMM2025.COF (NOAA).
"""
import argparse, collections, csv, gzip, io, json, math, os, re, sys

FT, NM = 0.3048, 1852.0
A, E2 = 6378137.0, 6.69437999014e-3
YEAR = 2027.0                       # the date runway numbers are judged at
LAND = {"small_airport": 2, "medium_airport": 1, "large_airport": 0}
US = {"US", "PR", "VI", "GU", "AS", "MP", "UM", "MH", "FM", "PW"}
SIX = ("KBOS", "KJFK", "KLAX", "EGLL", "RJTT", "KJAC")
SURFACES = [(name, re.compile("(?:" + words + r")\Z")) for name, words in (
    ("Water", "WAT|WATER"),
    ("Snow", "ICE|SNOW|BLUE ICE|SNO"),
    ("Asphalt", "ASP|ASPH|ASPHALT|ASHPHALT|APSH|BIT|BITUM|BITUMEN|SEALED BITUMEN|TAR|TARMAC|MAC|MACADAM|PEM|COP"
                "|COM|COMPOSITE|PER|PAVED|SURFACE PAVED|HARD|ASPHALT CONCRETE|B|BRI|BRICK"),
    ("Concrete", "CON|CONC|CONCRETE|FERRO|FERRO CONCRETE|C"),
    ("Gravel", "GRV|GVL|GRVL|GRAVEL|CRUSHED ROCK|COR|CORAL|CALICHE|OILGRAVEL|CALCRETE|PSP"),
    ("Dirt", "DIRT|CLA|CLAY|SAN|SAND|HARD SAND|EARTH|GROUND|LAT|SALT|TRTD|TREATED|TREATED DIRT|OILED DIRT"),
    ("Grass", "TURF|TORF|GRS|GRASS|GRAS|SOD|ERBA|G|GRASS CLAY|GRS EMERGENCY STRIP"),
    ("Unpaved", "GRE|UNPAVED|GRADED EARTH"))]


def surface(text):
    s = re.sub(r"\s+", " ", text.strip().upper()).rstrip(".?")
    for piece in (s, re.split(r"\s*[-/]\s*| AND ", s)[0].strip(), s.split(" ")[0]):
        for name, words in SURFACES:
            if words.match(piece):
                return name
    return "Unknown"


def num(text):
    try:
        v = float(text)
    except (TypeError, ValueError):
        return None
    return v if math.isfinite(v) else None


def nearest(x):
    return math.floor(x + 0.5)


def metres(lat):
    """Metres per radian north and east at `lat` radians."""
    w = 1 - E2 * math.sin(lat) ** 2
    return A * (1 - E2) / w ** 1.5, A / math.sqrt(w) * math.cos(lat)


def wrap(lon):
    return (lon + 540) % 360 - 180


def vector(p, q):
    n, e = metres(math.radians((p[0] + q[0]) / 2))
    return math.radians(q[0] - p[0]) * n, math.radians(wrap(q[1] - p[1])) * e


def distance(p, q):
    return math.hypot(*vector(p, q))


def apart(a, b):
    return abs((a - b + 180) % 360 - 180)


# --- the magnetic model (WMM2025, degree and order 12) -------------------------------------------
def load_wmm(path):
    g = {}
    with open(path) as f:
        epoch = float(f.readline().split()[0])
        for line in f:
            v = line.split()
            if len(v) == 6:
                g[int(v[0]), int(v[1])] = tuple(map(float, v[2:]))
    return epoch, g


def declination(model, lat, lon, year, alt_km=0.0):
    epoch, coef = model
    a, b, re_ = 6378.137, 6356.7523142, 6371.2
    phi, lam, dt = math.radians(lat), math.radians(lon), year - epoch
    rc = a * a / math.sqrt((a * math.cos(phi)) ** 2 + (b * math.sin(phi)) ** 2)
    p, z = (rc + alt_km) * math.cos(phi), (rc * (b * b) / (a * a) + alt_km) * math.sin(phi)
    r = math.hypot(p, z)
    s = z / r                                   # sine of the geocentric latitude
    c = max(p / r, 1e-10)
    P, D = {(0, 0): 1.0}, {(0, 0): 0.0}         # Schmidt semi-normalised, and d/d(colatitude)
    for n in range(1, 13):
        for m in range(n + 1):
            if n == m:
                k = 1.0 if n == 1 else math.sqrt((2 * n - 1) / (2 * n))
                P[n, m] = k * c * P[n - 1, m - 1]
                D[n, m] = k * (c * D[n - 1, m - 1] + s * P[n - 1, m - 1])
            else:
                k = math.sqrt(n * n - m * m)
                j = math.sqrt((n - 1) ** 2 - m * m)
                P[n, m] = ((2 * n - 1) * s * P[n - 1, m] - (j * P[n - 2, m] if n - 2 >= m else 0)) / k
                D[n, m] = ((2 * n - 1) * (s * D[n - 1, m] - c * P[n - 1, m]) - (j * D[n - 2, m] if n - 2 >= m else 0)) / k
    x = y = zz = 0.0
    for n in range(1, 13):
        f = (re_ / r) ** (n + 2)
        for m in range(n + 1):
            g0, h0, g1, h1 = coef[n, m]
            g, h = g0 + dt * g1, h0 + dt * h1
            cm, sm = math.cos(m * lam), math.sin(m * lam)
            x += f * (g * cm + h * sm) * D[n, m]
            y += f * m * (g * sm - h * cm) * P[n, m] / c
            zz -= f * (n + 1) * (g * cm + h * sm) * P[n, m]
    psi = math.asin(s) - phi
    north = x * math.cos(psi) - zz * math.sin(psi)
    return math.degrees(math.atan2(y, north))


# --- the sources ---------------------------------------------------------------------------------
def read(folder, name, encoding="utf-8"):
    with open(os.path.join(folder, name), encoding=encoding, newline="") as f:
        return list(csv.DictReader(f))


def norm(ident):
    return re.sub(r"^0+(?=\d)", "", ident.strip().upper())


def title(text):
    return " ".join(w[:1].upper() + w[1:].lower() for w in text.split())


def candidates(folder):
    """Every open land runway with two placed ends, and the count of what isn't one."""
    out = collections.Counter()
    air = sorted(read(folder, "airports.csv"), key=lambda a: int(a["id"]))
    runways = collections.defaultdict(list)
    for r in read(folder, "runways.csv"):
        runways[r["airport_ref"]].append(r)
    base = {b["SITE_NO"]: b for b in read(folder, "APT_BASE.csv", "latin-1") if b["SITE_TYPE_CODE"] == "A"}
    strips, ends = collections.defaultdict(list), collections.defaultdict(dict)
    for w in read(folder, "APT_RWY.csv", "latin-1"):
        if w["SITE_TYPE_CODE"] == "A":
            strips[w["SITE_NO"]].append(w)
    for e in read(folder, "APT_RWY_END.csv", "latin-1"):
        if e["SITE_TYPE_CODE"] == "A":
            ends[e["SITE_NO"], e["RWY_ID"]][e["RWY_END_ID"]] = e
    code = collections.defaultdict(list)
    for site, b in base.items():
        for k in {b["ARPT_ID"], b["ICAO_ID"]} - {""}:
            code[k].append(site)
    where = lambda b: (num(b["LAT_DECIMAL"]), num(b["LONG_DECIMAL"]))
    airports, rows, used = {}, [], set()

    def add(ident, source, ids, p, q, elev, shifted, length, width, surf, faa=None, lit=False):
        rows.append(dict(ident=ident, source=source, ids=tuple(i.strip().upper() for i in ids), p=p, q=q, elev=elev,
                         shifted=shifted, length=length, width=width, surface=surf, faa=faa, lit=lit))

    def from_faa(ident, site, others):
        seen = set()
        for w in strips[site]:
            both, ids = ends[site, w["RWY_ID"]], w["RWY_ID"].split("/")
            if len(ids) != 2 or set(both) != set(ids):
                out["runway: the FAA lists a helipad or one end"] += 1
                continue
            key = frozenset(map(norm, ids))
            seen.add(key)
            p, q = (where(both[i]) for i in ids)
            elev, source = [num(both[i]["RWY_END_ELEV"]) for i in ids], "faa"
            if None in p + q:
                r = others.get(key)
                if r is None:
                    out["runway: ends not placed"] += 1
                    continue
                p, q, theirs = placed(r)
                if norm(r["le_ident"]) != norm(ids[0]):
                    p, q, theirs = q, p, theirs[::-1]
                elev = [u if u is not None else v for u, v in zip(elev, theirs)]
                source = "faa, placed by OurAirports"
            add(ident, source, ids, p, q, elev, [num(both[i]["DISPLACED_THR_LEN"]) or 0.0 for i in ids],
                num(w["RWY_LEN"]), num(w["RWY_WIDTH"]), surface(w["SURFACE_TYPE_CODE"]), (w, [both[i] for i in ids]))
        out["runway: not on the FAA's list"] += sum(k not in seen for k in others)

    def placed(r):
        return ((num(r["le_latitude_deg"]), num(r["le_longitude_deg"])),
                (num(r["he_latitude_deg"]), num(r["he_longitude_deg"])),
                [num(r["le_elevation_ft"]), num(r["he_elevation_ft"])])

    for a in air:
        if a["type"] not in LAND:
            out["airport: " + a["type"].replace("_", " ")] += 1
            continue
        here, site = (num(a["latitude_deg"]), num(a["longitude_deg"])), None
        if a["iso_country"] in US:
            for k in (a["local_code"], a["icao_code"], a["gps_code"], a["ident"]):
                near = [(distance(here, where(base[s])), s) for s in code.get(k, ()) if s not in used] if k else []
                near = [x for x in near if x[0] <= 5000]
                if near:
                    site = min(near)[1]
                    used.add(site)
                    break
        if site is not None and base[site]["ARPT_STATUS"] != "O":
            out["airport: closed, by the FAA's list"] += 1
            continue
        airports[a["ident"]] = dict(name=a["name"], city=a["municipality"], country=a["iso_country"], at=here,
                                    kind=a["type"], field=num(a["elevation_ft"]), icao=a["icao_code"],
                                    iata=a["iata_code"], gps=a["gps_code"], local=a["local_code"], beacon="-")
        if site is not None:
            airports[a["ident"]]["beacon"] = base[site]["BCN_LENS_COLOR"]
            from_faa(a["ident"], site, {frozenset((norm(r["le_ident"]), norm(r["he_ident"]))): r for r in runways[a["id"]]
                                        if r["closed"] == "0" and None not in sum(placed(r)[:2], ())})
            continue
        for r in runways[a["id"]]:
            p, q, elev = placed(r)
            if r["closed"] != "0":
                out["runway: closed"] += 1
            elif None in p + q:
                out["runway: ends not placed"] += 1
            else:
                add(a["ident"], "ourairports", (r["le_ident"], r["he_ident"]), p, q, elev,
                    [num(r["le_displaced_threshold_ft"]) or 0.0, num(r["he_displaced_threshold_ft"]) or 0.0],
                    num(r["length_ft"]), num(r["width_ft"]), surface(r["surface"]), None, r["lighted"] == "1")
    for site in sorted(set(base) - used):
        b = base[site]
        ident = b["ICAO_ID"] or b["ARPT_ID"]
        if b["ARPT_STATUS"] != "O":
            continue
        if ident in airports or not strips[site]:
            out["airport: the FAA's alone, its code taken or no runway"] += 1
            continue
        airports[ident] = dict(name=title(b["ARPT_NAME"]), city=title(b["CITY"]), country="US", at=where(b),
                               kind="small_airport", field=num(b["ELEV"]), icao=b["ICAO_ID"], iata="", gps="",
                               local=b["ARPT_ID"], beacon=b["BCN_LENS_COLOR"])
        out["(added) airport: the FAA's alone"] += 1
        from_faa(ident, site, {})
    return airports, rows, out


def shape(airports, rows, out, wmm):
    """The rules that need no elevation, in the note's order. Sets L (length) and H (true course)."""
    kept = []
    for r in rows:
        why, p, q = None, r["p"], r["q"]
        if r["surface"] == "Water" or re.match(r"\d+W\Z", r["ids"][0]):
            why = "on water"
        elif re.match(r"H\d*", r["ids"][0]):
            why = "a helipad"
        elif max(abs(p[0]), abs(q[0])) > 85:
            why = "poleward of 85 degrees"
        else:
            L = distance(p, q)
            stated, shifted = (r["length"] or 0) * FT, [d * FT for d in r["shifted"]]
            if r["source"] != "faa" and stated and sum(shifted) > 0 and stated - L > max(100, 0.15 * stated) \
                    and abs(L + sum(shifted) - stated) <= 30:
                east = wrap(q[1] - p[1])        # the ends given are the landing thresholds
                p, q = [(p[0] + (q[0] - p[0]) * t, wrap(p[1] + east * t)) for t in (-shifted[0] / L, 1 + shifted[1] / L)]
                r["p"], r["q"], L = p, q, distance(p, q)
                out["(mended) runway: ends were its landing thresholds"] += 1
            n, e = vector(p, q)
            r["L"], r["H"] = L, math.degrees(math.atan2(e, n)) % 360
            middle = ((p[0] + q[0]) / 2, wrap(p[1] + wrap(q[1] - p[1]) / 2))
            m = re.match(r"0*(\d{1,2})(?!\d)", r["ids"][0])
            number = int(m[1]) if m and 1 <= int(m[1]) <= 36 else None
            if L < 150:
                why = "shorter than 150 m"
            elif L > 5600:
                why = "longer than 5,600 m"
            elif stated and abs(L - stated) > max(100, 0.15 * stated):
                why = "its ends disagree with its stated length"
            elif max(shifted) >= 0.5 * L:
                why = "a displaced threshold past its middle"
            elif number and min(apart(r["H"], number * 10),
                                apart(r["H"] - declination(wmm, *middle, YEAR), number * 10)) > 25:
                why = "its ends disagree with its number"
            elif distance(airports[r["ident"]]["at"], middle) > 10000:
                why = "over 10 km from its airport"
        if why:
            out["runway: " + why] += 1
        else:
            kept.append(r)
    return kept


# --- what the elevation tiles say -----------------------------------------------------------------
def key(r):
    return r["ident"], "/".join(r["ids"])


def tile_at(z, lat, lon):
    n, s = 1 << z, math.sin(math.radians(lat))
    return (lon + 180) / 360 * n, (0.5 - math.log((1 + s) / (1 - s)) / (4 * math.pi)) * n


SOURCES, GEOID = {}, []                         # each tile's header, and the geoid, for the workers


def surveyor(made, geoid):
    SOURCES.update(made)
    GEOID.append(load_geoid(geoid))


def sea_level(z, x, y, lat, lon):
    """What turns a tile's height into one over the sea. ArcticDEM's are over the ellipsoid; where a
    tile holds another land source's too, nobody can say which is where, so the higher is taken."""
    names = [n.strip().split("/")[0] for n in (SOURCES.get("%d/%d/%d" % (z, x, y)) or "").split(",")]
    if "pgdc_5m" not in names:
        return 0.0
    drop = -GEOID[0](lat, lon)
    return drop if set(names) <= {"pgdc_5m", "etopo1"} else max(drop, 0.0)


def ground_of(job):
    import numpy as np
    r, tiles, arctic = job

    def height(z, lat, lon, change=None):
        lon = wrap(lon)
        x, y = (v * 256 - 0.5 for v in tile_at(z, lat, lon))
        x0, y0, total = math.floor(x), math.floor(y), 0.0
        for dx, wx in ((0, 1 - x + x0), (1, x - x0)):
            for dy, wy in ((0, 1 - y + y0), (1, y - y0)):
                c, d = (x0 + dx) % (256 << z), min(max(y0 + dy, 0), (256 << z) - 1)
                total += wx * wy * tile(tiles, z, c >> 8, d >> 8)[d & 255, c & 255]
                if change:
                    total += wx * wy * change(z, c >> 8, d >> 8, lat, lon)
        return float(total)

    p, q, L = r["p"], r["q"], r["L"]
    east = wrap(q[1] - p[1])
    at = lambda m: (p[0] + (q[0] - p[0]) * m / L, p[1] + east * m / L)
    n = max(4, nearest(L / 30))
    y = np.array([height(12, *at(L * i / n)) for i in range(n + 1)])
    x = np.linspace(0, 1, n + 1)
    w = np.ones(n + 1)
    for _ in range(25):                         # least absolute deviations, reweighted
        c = np.linalg.lstsq(np.stack([1 - x, x], 1) * w[:, None], y * w, rcond=None)[0]
        off = np.abs(y - ((1 - x) * c[0] + x * c[1]))
        w = np.sqrt(1 / np.maximum(off, 0.5))
    row = [*key(r), round(float(c[0]), 2), round(float(c[1]), 2), round(float(np.quantile(off, 0.9)), 2), int(arctic)]
    for end in (0, 1):                          # the least threshold height each approach clears
        need = [(d, height(10, *at(-d if end == 0 else L + d), sea_level) - max(15, d * math.tan(math.radians(1.5))))
                for d in range(200, 6001, 200)]
        row += [round(max(h for d, h in need if d <= nm * NM + 600), 2) for nm in (1, 2, 3)]
    return row


def mended(z, row, h):
    """The tile as the app reads it (`tiles.rs`, `mend`): spikes and impossible heights are dropped,
    then filled from the ground around them."""
    import numpy as np
    lat = math.atan(math.sinh(math.pi * (1 - 2 * (row + 0.5) / (1 << z))))
    needle = max(300.0, 3 * 2 * math.pi * 6378137 * math.cos(lat) / (1 << z) / 256)
    gone = (h < -11500) | (h > 9000)
    pad = np.pad(h, 1, mode="edge")
    near = np.stack([pad[1 + j:257 + j, 1 + i:257 + i] for j in (-1, 0, 1) for i in (-1, 0, 1) if i or j])
    judge = {tuple(v) for v in np.argwhere(np.abs(near - h).max(axis=0) > needle)}
    if not judge and not gone.any():
        return h

    def around(j, i, r):
        return [(b, a) for b in range(max(j - r, 0), min(j + r, 255) + 1)
                for a in range(max(i - r, 0), min(i + r, 255) + 1) if (b, a) != (j, i)]
    judge |= {n for v in np.argwhere(gone) for n in around(*map(int, v), 3)}
    h = h.copy()
    while judge:
        needles = []
        for v in judge:
            if gone[v]:
                continue
            for r in (1, 2, 3):
                kept = sorted(h[n] for n in around(*v, r) if not gone[n])
                if len(kept) >= 3:
                    break
            if len(kept) >= 3 and abs(h[v] - (kept[(len(kept) - 1) // 2] + kept[len(kept) // 2]) / 2) > needle:
                needles.append(v)
        for v in needles:
            gone[v] = True
        judge = {n for v in needles for n in around(*map(int, v), 3) if not gone[n]}
    left = [tuple(map(int, v)) for v in np.argwhere(gone)]
    if len(left) == h.size:
        raise ValueError("no ground in the tile")
    while left:
        filled = [(v, [h[n] for n in around(*v, 1) if not gone[n]]) for v in left]
        for v, kept in filled:
            if kept:
                h[v] = sum(kept) / len(kept)
        for v, kept in filled:
            if kept:
                gone[v] = False
        left = [v for v in left if gone[v]]
    return h


CACHE = collections.OrderedDict()


def tile(folder, z, x, y):
    import numpy as np
    from PIL import Image
    if (z, x, y) not in CACHE:
        rgb = np.asarray(Image.open(f"{folder}/{z}/{x}/{y}").convert("RGB"), dtype=np.float64)
        CACHE[z, x, y] = mended(z, y, rgb[..., 0] * 256 + rgb[..., 1] + rgb[..., 2] / 256 - 32768)
        if len(CACHE) > 300:
            CACHE.popitem(last=False)
    return CACHE[z, x, y]


def wanted(rows):
    """The tiles `ground_of` reads."""
    out = set()
    for r in rows:
        p, q, L = r["p"], r["q"], r["L"]
        east = wrap(q[1] - p[1])
        n = max(4, nearest(L / 30))
        spots = [(12, L * i / n) for i in range(n + 1)] + [(10, m) for d in range(200, 6001, 200) for m in (-d, L + d)]
        for z, m in spots:
            x, y = tile_at(z, p[0] + (q[0] - p[0]) * m / L, wrap(p[1] + east * m / L))
            for dx in (-0.5 / 256, 0.5 / 256):
                for dy in (-0.5 / 256, 0.5 / 256):
                    out.add((z, math.floor(x + dx) % (1 << z), min(max(math.floor(y + dy), 0), (1 << z) - 1)))
    return out


def name(k):
    return "%d/%d/%d" % k


def under(z, end):
    return (z, *(math.floor(v) for v in tile_at(z, *end)))


def fetch(rows, folder, made):
    """Downloads the tiles that aren't there, and learns what the far north's were made from."""
    import urllib.request
    from concurrent.futures import ThreadPoolExecutor
    path = lambda k: f"{folder}/{name(k)}"
    missing = [k for k in wanted(rows) if not os.path.exists(path(k))]
    north = {under(z, e) for r in rows for e in (r["p"], r["q"]) if e[0] > 48
             for z in ((12, 14) if None in r["elev"] else (12,))}
    north |= {k for k in wanted(rows) if k[0] == 10 and k[2] < tile_at(10, 48, 0)[1]}

    def get(k, method):
        ask = urllib.request.Request(f"https://elevation-tiles-prod.s3.amazonaws.com/terrarium/{name(k)}.png", method=method)
        with urllib.request.urlopen(ask, timeout=60) as reply:
            made[name(k)] = reply.headers.get("x-amz-meta-x-imagery-sources")
            if method == "GET":
                os.makedirs(os.path.dirname(path(k)), exist_ok=True)
                with open(path(k) + ".part", "wb") as f:
                    f.write(reply.read())
                os.replace(path(k) + ".part", path(k))
    with ThreadPoolExecutor(24) as pool:
        list(pool.map(lambda k: get(k, "GET"), missing))
        asked = [k for k in north if name(k) not in made]
        list(pool.map(lambda k: get(k, "HEAD"), asked))
    print(len(missing), "tiles fetched,", len(asked), "more asked about")


def ground(args):
    from multiprocessing import Pool
    airports, rows, out = candidates(args.sources)
    kept = shape(airports, rows, out, load_wmm(os.path.join(args.sources, "WMM2025.COF")))
    made = {}                                   # tile -> its x-amz-meta-x-imagery-sources header
    if os.path.exists(args.tile_sources):
        with open(args.tile_sources) as f:
            made = json.load(f)
    fetch(kept, args.tiles, made)
    with open(args.tile_sources, "w") as f:
        json.dump(made, f, sort_keys=True)

    def arctic(r):
        its = [["pgdc_5m" in (made.get(name(under(z, e))) or "") for e in (r["p"], r["q"])] for z in (12, 14)]
        return any(its[0]) and (None not in r["elev"] or all(its[1]))
    kept.sort(key=lambda r: (math.floor(r["p"][0]), r["p"][1]))
    with Pool(4, surveyor, (made, args.geoid)) as pool:
        table = pool.map(ground_of, [(r, args.tiles, arctic(r)) for r in kept], chunksize=100)
    table.sort()
    with open(args.out, "w", encoding="utf-8", newline="") as f:
        f.writelines(",".join(map(str, row)) + "\n" for row in table)
    print(len(table), "runways")


# --- the rules that need the ground ----------------------------------------------------------------
def load_geoid(path):
    with open(path, "rb") as f:
        raw = f.read()[-1440 * 721 * 2:]
    at = lambda i, j: int.from_bytes(raw[(o := 2 * (j * 1440 + i % 1440)):o + 2], "big") * 0.003 - 108

    def cubic(a, b, c, d, t):                   # as `geoid.rs` reads the grid
        return b + 0.5 * t * (c - a + t * (2 * a - 5 * b + 4 * c - d + t * (3 * (b - c) + d - a)))

    def sample(lat, lon):
        x, y = lon % 360 * 4, min(max((90 - lat) * 4, 0), 720)
        i, j = math.floor(x), min(math.floor(y), 719)
        rows = [cubic(*(at(i + k, min(max(j + m, 0), 720)) for k in (-1, 0, 1, 2)), x - i) for m in (-1, 0, 1, 2)]
        return cubic(*rows, y - j)
    return sample


def heights(airports, rows, ground, geoid, out):
    kept = []
    for r in rows:
        a, b, rough, arctic, *need = ground[key(r)]
        L, u = r["L"], geoid(*r["p"])
        stated = [None if e is None else e * FT for e in r["elev"]]
        field = airports[r["ident"]]["field"]
        like, why, r["estimated"] = rough <= 8 and abs(b - a) / L <= 0.05, None, 0
        miss = lambda s: max(abs(stated[0] + s - a), abs(stated[1] + s - b))
        if None not in stated:
            r["raised"] = bool(arctic and miss(u) < miss(0))
            s = u if r["raised"] else 0.0
            if like and miss(s) > 100:
                why = "its stated elevations are over 100 m from the ground"
            elif like and miss(s) > 30 and (min(stated) <= 0 or min(a, b) >= s):    # never the sea bed's
                r["z"], r["estimated"] = [a - s, b - s], 1
                out["(mended) runway: stated elevations 30 to 100 m from the ground, the ground's used"] += 1
            elif abs(stated[1] - stated[0]) / L > 0.05 and not (rough <= 8 and miss(s) <= 30):
                why = "steeper than 5%, and the ground disagrees"
            else:
                r["z"] = stated
        else:
            r["raised"] = bool(arctic)
            s = u if arctic else 0.0
            if not like:
                why = "no elevations, and the ground isn't a runway's"
            elif field is not None and abs((a + b) / 2 - s - field * FT) > 100:
                why = "no elevations, and the ground is over 100 m from the airport's"
            else:
                r["z"], r["estimated"] = [a - s, b - s], 1
                out["(mended) runway: no elevations, the ground's used"] += 1
        if why:
            out["runway: " + why] += 1
            continue
        r["start"] = []
        for end in (0, 1):                      # 3, 2 or 1 NM out, or 0: start on the runway
            n = 0
            while n < 3 and need[3 * end + n] <= r["z"][end]:
                n += 1
            r["start"].append(n)
        kept.append(r)
    return kept


def overlaps(airports, rows, out):
    """Of two rows that are one strip, the worse is dropped."""
    order = lambda r: (LAND[airports[r["ident"]]["kind"]], r["source"] == "ourairports", -nearest(r["L"]), key(r))
    grid, drop = collections.defaultdict(list), set()
    middle = lambda r: ((r["p"][0] + r["q"][0]) / 2, wrap(r["p"][1] + wrap(r["q"][1] - r["p"][1]) / 2))
    cell = lambda r: tuple(math.floor(v * 20) for v in middle(r))
    for r in rows:
        grid[cell(r)].append(r)
    for r in rows:
        i, j = cell(r)
        for t in (t for di in (-1, 0, 1) for dj in (-1, 0, 1) for t in grid.get((i + di, j + dj), ())):
            if t is r or order(t) < order(r) or min(apart(r["H"], t["H"]), apart(r["H"], t["H"] + 180)) > 5:
                continue
            h = math.radians(r["H"])
            local = [(n * math.cos(h) + e * math.sin(h), e * math.cos(h) - n * math.sin(h))
                     for n, e in (vector(r["p"], end) for end in (t["p"], t["q"]))]
            lo, hi = sorted(x for x, _ in local)
            if min(hi, r["L"]) - max(lo, 0) > 0.5 * min(r["L"], t["L"]) \
                    and max(abs(y) for _, y in local) < max(15, (r["width"] or 60) * FT / 2):
                drop.add(key(t))
    out["runway: another runway's strip"] += len(drop)
    return [r for r in rows if key(r) not in drop]


def table(args):
    airports, rows, out = candidates(args.sources)
    wmm = load_wmm(os.path.join(args.sources, "WMM2025.COF"))
    rows = shape(airports, rows, out, wmm)
    opener = gzip.open if args.ground.endswith(".gz") else open
    with opener(args.ground, "rt", encoding="utf-8", newline="") as f:
        said = {(v[0], v[1]): [float(x) for x in v[2:]] for v in csv.reader(f)}
    rows = heights(airports, rows, said, load_geoid(args.geoid), out)
    rows = overlaps(airports, rows, out)
    lines = []
    for r in rows:
        width = r["width"] if r["width"] and 18 <= r["width"] <= 500 else None
        out["(mended) runway: no usable width, 18 m used"] += width is None
        f = r["faa"]
        lines.append([*key(r), *(nearest(v * 1e7) for v in (*r["p"], *r["q"])), *(nearest(z * 10) for z in r["z"]),
                      nearest((width * FT if width else 18) * 10), *(nearest(d * FT * 10) for d in r["shifted"]),
                      r["surface"], int(r["lit"]) if f is None else f[0]["RWY_LGT_CODE"] or "-",
                      r["estimated"] | (0 if width else 2) | (4 if r["raised"] else 0), *r["start"],
                      *("" if f is None else "|".join(e[k] for k in FIXTURES) for e in (f[1] if f else (None, None)))])
    lines.sort()
    with open(args.out, "w", encoding="utf-8", newline="") as o:
        o.writelines("\t".join(map(str, v)) + "\n" for v in lines)
    have = {r["ident"] for r in rows}
    if args.airports:
        said = []
        for ident, a in airports.items():
            if ident in have or a["kind"] != "small_airport":
                said.append([ident, a["icao"], a["iata"], a["gps"], a["local"], a["name"], a["city"], a["country"],
                             LAND[a["kind"]], *(nearest(v * 1e7) for v in a["at"]),
                             "" if a["field"] is None else nearest(a["field"] * FT * 10), a["beacon"]])
        with open(args.airports, "w", encoding="utf-8", newline="") as o:
            o.writelines("\t".join(map(str, v)) + "\n" for v in sorted(said))
    print(json.dumps({"runways": len(rows), "airports": len(have),
                      "large or medium airports with no usable runway":
                          sum(a["kind"] != "small_airport" for i, a in airports.items() if i not in have),
                      "surfaces": collections.Counter(r["surface"] for r in rows).most_common(),
                      "starts": sorted(collections.Counter(s for r in rows for s in r["start"]).items()),
                      "both approaches blocked": sum(max(r["start"]) == 0 for r in rows),
                      "on ground raised by the geoid": sum(r["raised"] for r in rows),
                      "the six": [i for i in SIX if i in have], "counts": dict(sorted(out.items()))}, indent=1))


FIXTURES = ("RWY_MARKING_TYPE_CODE", "VGSI_CODE", "VISUAL_GLIDE_PATH_ANGLE", "APCH_LGT_SYSTEM_CODE", "RWY_END_LGTS_FLAG",
            "CNTRLN_LGTS_AVBL_FLAG", "TDZ_LGT_AVBL_FLAG")


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    top = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = top.add_subparsers(dest="command", required=True)
    for name in ("ground", "table"):
        s = sub.add_parser(name)
        s.add_argument("--sources", required=True)
        s.add_argument("--out", required=True)
        s.add_argument("--geoid", default=os.path.join(here, "../../public/assets/geoid-egm96-15.pgm"))
        if name == "ground":
            s.add_argument("--tiles", required=True)
            s.add_argument("--tile-sources", required=True)
        else:
            s.add_argument("--ground", required=True)
            s.add_argument("--airports", help="also write the airports kept, with their codes")
    args = top.parse_args()
    csv.field_size_limit(1 << 24)
    (ground if args.command == "ground" else table)(args)


if __name__ == "__main__":
    main()
