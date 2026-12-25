#!/usr/bin/env python3
"""What the receivers of docs/design/m8-radio-navigation.md hear, worked out apart from `radio.rs`.

    receivers.py --stations FILE --runways FILE --typed FILE --out FILE

--stations is reference.py's own answer, --runways the airport reference's (../airports/reference.py), and
--typed the six typed-in airports (`airport_data.rs`). Draws 2,000 fixed cases,
most of them about the edges of coverage, and writes each with what should be heard:
place, tuning, the runway in use, the wind; then the course, the slope, the distance and the marker.

The geometry is done another way than the app's: points go through the geodesic of Vincenty's formulas and
heights through the Earth's radius along the line, where the app has vectors in space.
"""
import argparse
import collections
import csv
import math
import os
import random
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../airports"))
import reference as airports  # noqa: E402  the geoid

A, F = 6378137.0, 1 / 298.257223563
B = A * (1 - F)
FT, NM = 0.3048, 1852.0
rad, deg = math.radians, math.degrees


def inverse(p, q):
    """Vincenty's inverse: metres from p to q, and the bearings there and at q, radians."""
    (la1, lo1), (la2, lo2) = (tuple(map(rad, p)), tuple(map(rad, q)))
    u1, u2 = math.atan((1 - F) * math.tan(la1)), math.atan((1 - F) * math.tan(la2))
    s1, c1, s2, c2 = math.sin(u1), math.cos(u1), math.sin(u2), math.cos(u2)
    over = (lo2 - lo1 + math.pi) % (2 * math.pi) - math.pi
    lam = over
    for _ in range(100):
        sl, cl = math.sin(lam), math.cos(lam)
        ss = math.hypot(c2 * sl, c1 * s2 - s1 * c2 * cl)
        if ss == 0:
            return 0.0, 0.0, 0.0
        cs = s1 * s2 + c1 * c2 * cl
        sigma = math.atan2(ss, cs)
        sa = c1 * c2 * sl / ss
        ca2 = 1 - sa * sa
        c2m = cs - 2 * s1 * s2 / ca2 if ca2 else 0.0
        c = F / 16 * ca2 * (4 + F * (4 - 3 * ca2))
        last, lam = lam, over + (1 - c) * F * sa * (sigma + c * ss * (c2m + c * cs * (2 * c2m * c2m - 1)))
        if abs(lam - last) < 1e-13:
            break
    k = ca2 * (A * A - B * B) / (B * B)
    a_ = 1 + k / 16384 * (4096 + k * (-768 + k * (320 - 175 * k)))
    b_ = k / 1024 * (256 + k * (-128 + k * (74 - 47 * k)))
    d = b_ * ss * (c2m + b_ / 4 * (cs * (2 * c2m * c2m - 1) - b_ / 6 * c2m * (4 * ss * ss - 3) * (4 * c2m * c2m - 3)))
    sl, cl = math.sin(lam), math.cos(lam)
    return B * a_ * (sigma - d), math.atan2(c2 * sl, c1 * s2 - s1 * c2 * cl), math.atan2(c1 * sl, c1 * s2 * cl - s1 * c2)


def direct(p, bearing, metres):
    """Vincenty's direct: the point so far from p that way, radians, by the bearing."""
    la1, lo1 = map(rad, p)
    s_a, c_a = math.sin(bearing), math.cos(bearing)
    tu = (1 - F) * math.tan(la1)
    cu = 1 / math.sqrt(1 + tu * tu)
    su = tu * cu
    s1 = math.atan2(tu, c_a)
    sa = cu * s_a
    ca2 = 1 - sa * sa
    k = ca2 * (A * A - B * B) / (B * B)
    a_ = 1 + k / 16384 * (4096 + k * (-768 + k * (320 - 175 * k)))
    b_ = k / 1024 * (256 + k * (-128 + k * (74 - 47 * k)))
    sigma = metres / (B * a_)
    for _ in range(100):
        c2m = math.cos(2 * s1 + sigma)
        ss, cs = math.sin(sigma), math.cos(sigma)
        d = b_ * ss * (c2m + b_ / 4 * (cs * (2 * c2m * c2m - 1) - b_ / 6 * c2m * (4 * ss * ss - 3) * (4 * c2m * c2m - 3)))
        last, sigma = sigma, metres / (B * a_) + d
        if abs(sigma - last) < 1e-14:
            break
    ss, cs, c2m = math.sin(sigma), math.cos(sigma), math.cos(2 * s1 + sigma)
    la2 = math.atan2(su * cs + cu * ss * c_a, (1 - F) * math.hypot(sa, su * ss - cu * cs * c_a))
    lam = math.atan2(ss * s_a, cu * cs - su * ss * c_a)
    c = F / 16 * ca2 * (4 + F * (4 - 3 * ca2))
    lo2 = lo1 + lam - (1 - c) * F * sa * (sigma + c * ss * (c2m + c * cs * (2 * c2m * c2m - 1)))
    return deg(la2), (deg(lo2) + 540) % 360 - 180


def turn(x):
    return (x + math.pi) % (2 * math.pi) - math.pi


def radius(lat, bearing):
    """The Earth's radius of curvature along a bearing."""
    e2 = F * (2 - F)
    w = 1 - e2 * math.sin(rad(lat)) ** 2
    m, n = A * (1 - e2) / w ** 1.5, A / math.sqrt(w)
    return 1 / (math.cos(bearing) ** 2 / m + math.sin(bearing) ** 2 / n)


def seen(antenna, height, place, altitude):
    """From an antenna: along the ground on its own level, the slant, the angle up and the bearing."""
    metres, bearing, _ = inverse(antenna, place)
    r = radius(antenna[0], bearing)
    turned = metres / r
    level = (r + altitude) * math.sin(turned)
    up = (r + altitude) * math.cos(turned) - (r + height)
    return level, math.hypot(level, up), math.atan2(up, level), bearing


VOLUMES = {                                     # each: over how many feet, up to how many, how far in NM
    "T": [(0, 12000, 25)], "L": [(0, 18000, 40)],
    "H": [(0, 14500, 40), (14500, 60000, 100), (18000, 45000, 130)],
    "VL": [(0, 5000, 40), (5000, 18000, 70)],
    "VH": [(0, 5000, 40), (5000, 14500, 70), (14500, 60000, 100), (18000, 45000, 130)],
    "DL": [(0, 18000, 130)], "DH": [(0, 60000, 100), (0, 45000, 130)]}


def published(volume, over):
    feet = max(over / FT, 0)
    return max([nm for low, high, nm in VOLUMES[volume] if low <= feet <= high], default=0) * NM


def sight(height, place):
    """How far off a place is in sight of an antenna, metres."""
    floor = min(height, place[3])
    return 1.23 * (math.sqrt(max(place[2] - floor, 0) / FT) + math.sqrt((height - floor) / FT + 16)) * NM


class World:
    def __init__(self, args):
        read = lambda path: csv.reader(open(path, encoding="utf-8"), delimiter="\t", quoting=csv.QUOTE_NONE)
        self.runways, self.surveyed = {}, {}
        geoid = airports.load_geoid(args.geoid)
        for v in read(args.runways):
            ends = [(int(v[2]) / 1e7, int(v[3]) / 1e7), (int(v[4]) / 1e7, int(v[5]) / 1e7)]
            for i, name in enumerate(v[1].split("/")):
                height = self.surveyed[v[0], name] = int(v[6 + i]) / 10
                if int(v[13]) & 4:              # raised with its ground, until the terrain there is corrected
                    height += geoid(*ends[i])
                self.runways[v[0], name] = (ends[i], ends[1 - i], height, int(v[9 + i]) / 10)
        code = None
        fields = {}
        for line in open(args.typed, encoding="utf-8"):
            m = re.match(r'\s*(icao|id|lat|lon|end_lat|end_lon|elevation|displaced): "?(-?[\w.]+)"?', line)
            if m and m[1] == "icao":
                code = m[2]
                self.runways = {k: r for k, r in self.runways.items() if k[0] != code}
            elif m:
                fields[m[1]] = m[2]
                if m[1] == "displaced":
                    f = {k: float(x) for k, x in fields.items() if k != "id"}
                    self.runways[code, fields["id"].zfill(3 if fields["id"][-1] in "LCR" else 2)] = ((f["lat"], f["lon"]), (f["end_lat"], f["end_lon"]), f["elevation"],
                                                        f["displaced"])
        self.stations, self.aids = [], {}
        rest = []
        for v in read(args.stations):
            if v[0] == "S":
                self.stations.append(dict(
                    ident=v[2], kind=v[5], at=(int(v[6]) / 1e7, int(v[7]) / 1e7),
                    height=None if v[8] == "" else int(v[8]) / 10, khz=int(v[9]), vor=v[10], dme=v[11],
                    dme_khz=int(v[12] or 0), dme_at=(int(v[13]) / 1e7, int(v[14]) / 1e7),
                    north=int(v[15] or 0) / 100))
            elif v[0] == "L":
                near, far, height, displaced = self.runways[v[1], v[2]]
                _, course, _ = inverse(near, far)
                aid = dict(airport=v[1], end=v[2], call=v[3], kind=v[4], khz=int(v[6]), back=v[11] == "1", near=near,
                           way=course, lift=height - self.surveyed[v[1], v[2]], slope=None, dme=None, markers=[])
                aid["at"], aid["height"] = self.lay(aid, v[8:11])
                threshold = direct(near, course, displaced)
                away, _, _ = inverse(aid["at"], threshold)
                aid["half"] = rad(3) if v[4] == "SDF" else min(max(math.atan2(350 * FT, away), rad(1.5)), rad(3))
                # The runway's own direction at the antenna, a few kilometres on, and the course's turn from it.
                _, there, _ = inverse(aid["at"], near)
                abeam = int(v[9]) != 0 or int(v[8]) <= 0
                aid["course"] = (course + self.drift(near, course, aid["at"]) if abeam else there + math.pi) + rad(int(v[7]) / 100)
                self.aids[v[1], v[2], v[3][1:] if v[4] != "SDF" else v[3]] = aid
            else:
                rest.append(v)
        for v in rest:
            aid = self.aids[v[1], v[2], v[3]]
            at, height = self.lay(aid, v[5:8])
            if v[0] == "G":
                aid["slope"] = (at, height, rad(int(v[4]) / 100))
            elif v[0] == "D":
                aid["dme"] = (at, height)
            else:
                aid["markers"].append((v[4], at, height))
        self.by_khz = collections.defaultdict(list)
        for s in self.stations:
            for khz in {s["khz"] if s["vor"] else 0, s["dme_khz"]} - {0}:
                self.by_khz[khz].append(s)
        self.aids_by_khz = collections.defaultdict(list)
        for a in self.aids.values():
            self.aids_by_khz[a["khz"]].append(a)

    @staticmethod
    def drift(near, course, at):
        """How much a straight line's bearing has turned by the meridians' leaning together."""
        return rad(((at[1] - near[1] + 540) % 360 - 180)) * math.sin(rad((at[0] + near[0]) / 2))

    def lay(self, aid, spot):
        along, across, height = (int(x) / 10 for x in spot)
        bearing = aid["way"] + math.atan2(across, along)
        return direct(aid["near"], bearing, math.hypot(along, across)), height + aid["lift"]

    def on_air(self, aid, use, wind):
        rivals = [a for a in self.aids_by_khz[aid["khz"]] if a["airport"] == aid["airport"]]
        chosen = [a for a in rivals if (a["airport"], a["end"]) == use]
        if chosen:
            return aid is chosen[0]
        into = lambda a: math.floor(wind[1] * math.cos(wind[0] - a["course"]) * 10 + 0.5)
        return aid is min(rivals, key=lambda a: (-into(a), a["end"]))

    def hear(self, khz, place, use, wind):
        """What's heard, and how near it is to the edge of being heard or not: 0 is at one."""
        at, altitude = place[:2], place[2]
        courses, distances, slack = [], [], [1.0]

        def within(*tests):
            for value, limit, scale in tests:
                slack.append(abs(value - limit) / scale)
            return all(value <= limit for value, limit, _ in tests)
        for s in self.by_khz[khz]:
            if abs(s["at"][0] - at[0]) > 2.9:
                continue
            height = place[3] if s["height"] is None else s["height"]
            if s["vor"] and s["khz"] == khz:
                level, _, up, bearing = seen(s["at"], height, at, altitude)
                if within((level, min(sight(height, place), published(s["vor"], altitude - height)), NM), (up, rad(40), rad(1))):
                    radial = (deg(bearing) - s["north"]) % 360
                    courses.append((level, "VOR", s["ident"], radial, None))
            if s["dme_khz"] == khz:
                level, slant, _, _ = seen(s["dme_at"], height, at, altitude)
                reach = published(s["dme"], altitude - height)
                if within((level, min(sight(height, place), reach), NM)):
                    distances.append((slant, s["ident"]))
        for a in self.aids_by_khz[khz]:
            if abs(a["at"][0] - at[0]) > 1 or not self.on_air(a, use, wind):
                continue
            level, _, up, bearing = seen(a["at"], a["height"], at, altitude)
            off = turn(bearing - a["course"] - math.pi)          # from the line the approach comes along
            behind = abs(off) > math.pi / 2
            slack.append(abs(abs(off) - math.pi / 2) / rad(1) if not a["back"] else 1.0)
            aside = math.pi - abs(off) if behind else abs(off)
            reach = 18 * NM if aside <= rad(10) else 10 * NM
            slack.append(abs(aside - rad(10)) / rad(1) if 9 * NM < level < 19 * NM else 1.0)
            if (a["back"] or not behind) and within((aside, rad(35), rad(1)), (level, min(reach, sight(a["height"], place)), NM),
                                                    (up, rad(7), rad(1)), (altitude - a["height"], 4500 * FT, 100)):
                # Facing the runway, a place clockwise of the line outward is to the left of it; behind the
                # antenna, to the right.
                right = -math.sin(off)
                needle = -2 * math.copysign(aside, right) / a["half"]
                courses.append((level, "ILS", a["call"], max(-2.5, min(2.5, needle)), a))
            if a["dme"]:
                level, slant, _, _ = seen(*a["dme"], at, altitude)
                if within((level, min(18 * NM, sight(a["dme"][1], place)), NM)):
                    distances.append((slant, a["call"]))
        course = min(courses, default=None, key=lambda c: c[0])
        slope = None
        if course and course[1] == "ILS" and course[4]["slope"]:
            a = course[4]
            glide, height, angle = a["slope"]
            level, _, up, bearing = seen(glide, height, at, altitude)
            # Aside of the course's line, seen from the point on it abeam the antenna.
            ahead = -level * math.cos(bearing - a["course"])
            far, _, _, line = seen(a["at"], a["height"], at, altitude)
            off = math.atan2(abs(far * math.sin(line - a["course"])), ahead)
            if within((off, rad(8), rad(1)), (level, 10 * NM, NM), (up, 1.75 * angle, rad(1)), (0.45 * angle, up, rad(1))):
                slope = max(-2.5, min(2.5, 2 * (angle - up) / (0.24 * angle)))
        return course, slope, min(distances, default=None), min(slack)

    def marker(self, place):
        best, slack = None, 1.0
        for a in self.aids.values():
            for code, at, height in a["markers"]:
                if abs(at[0] - place[0]) > 0.2 or abs(at[1] - place[1]) > 0.6:
                    continue
                level, _, up, bearing = seen(at, height, place[:2], place[2])
                h = level * math.tan(up)
                if h <= 0:
                    continue
                off = bearing - a["course"]
                deep = math.hypot(level * math.cos(off) / (1.2 * h), level * math.sin(off) / (2.1 * h))
                slack = min(slack, abs(deep - 1))
                if deep <= 1 and (best is None or deep < best[0]):
                    best = deep, code
        return best and best[1], slack


def cases(world, count):
    """Places about the edges of coverage, over every kind of station."""
    pick = random.Random(20261225)
    by_kind = collections.defaultdict(list)
    for s in world.stations:
        if s["vor"] or s["dme_khz"]:
            by_kind[s["kind"], s["vor"], s["dme"]].append(s)
    far = [s for s in world.stations if (s["vor"] or s["dme_khz"]) and (abs(s["at"][1]) > 177 or s["at"][0] > 76)]
    aids = list(world.aids.values())
    odd = [a for a in aids if a["kind"] != "LOC" or a["back"]]
    marked = [a for a in aids if a["markers"]]
    pairs = [a for a in aids if len([b for b in world.aids_by_khz[a["khz"]] if b["airport"] == a["airport"]]) > 1]
    six = [a for a in aids if a["airport"] in ("KBOS", "KJFK", "KLAX", "KJAC")]
    made = 0
    while made < count:
        use, wind = ("", ""), (rad(pick.randrange(360)), pick.choice([0, 0, 3, 8]))
        if made % 5 < 2:
            s = pick.choice(far) if made % 25 == 0 else pick.choice(by_kind[pick.choice(sorted(by_kind))])
            khz = s["khz"] if s["vor"] else s["dme_khz"]
            ground = s["height"] if s["height"] is not None else pick.uniform(0, 500)
            over = pick.choice([300, 900, 3000, 4900, 5200, 9000, 12500, 14000, 15000, 17500, 18500, 40000, 46000]) * FT
            reach = published(s["vor"] or s["dme"], over) or 30 * NM
            away = pick.choice([pick.uniform(0, 0.05), pick.uniform(0.2, 0.9), pick.uniform(0.9, 1.1)]) * reach
            at, altitude = direct(s["at"], pick.uniform(0, 2 * math.pi), away), ground + over
            ground = max(ground + pick.uniform(-200, 100), 0)
        else:
            a = pick.choice([aids, aids, odd, marked, pairs, six][made % 6])
            khz = a["khz"]
            use = pick.choice([(a["airport"], a["end"]), ("", "")])
            if made % 6 == 3 and a["markers"]:
                _, spot, height = pick.choice(a["markers"])
                at = direct(spot, pick.uniform(0, 2 * math.pi), pick.uniform(0, 900))
                altitude = height + pick.uniform(30, 700)
                ground = height
            else:
                back = math.pi if not (a["back"] and pick.random() < 0.4) else 0
                off = pick.choice([pick.gauss(0, 1.2), pick.uniform(-12, 12), pick.uniform(-40, 40)])
                away = pick.choice([pick.uniform(1, 9), pick.uniform(9, 11), pick.uniform(16, 20)]) * NM
                at = direct(a["at"], a["course"] + back + rad(off), away)
                climb = pick.choice([pick.uniform(1, 6), pick.gauss(3, 0.4), 3])
                ground = max(a["height"] + pick.uniform(-100, 50), 0)
                altitude = max(a["height"] + min(away * math.tan(rad(climb)), 1500), ground + 20)
        # Rounded as they're written, so that both programs start from the same place.
        place = (round(at[0], 8), round(at[1], 8), round(altitude, 2), round(ground, 2))
        course, slope, distance, slack = world.hear(khz, place, use, wind)
        marker, over_marker = world.marker(place)
        if min(slack, over_marker) < 0.003:
            continue                            # on the very edge, where a metre decides
        made += 1
        yield [*(f"{v:.8f}" for v in place[:2]), *(f"{v:.2f}" for v in place[2:]), khz, *use, f"{wind[0]:.6f}", wind[1],
               *(("", "", "") if course is None else (course[1], course[2], f"{course[3]:.4f}")),
               "" if slope is None else f"{slope:.4f}",
               *(("", "") if distance is None else (distance[1], f"{distance[0]:.1f}")), marker or ""]


def main():
    top = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("stations", "runways", "typed", "out"):
        top.add_argument(f"--{name}", required=True)
    here = os.path.dirname(os.path.abspath(__file__))
    top.add_argument("--geoid", default=os.path.join(here, "../../public/assets/geoid-egm96-15.pgm"))
    top.add_argument("--count", type=int, default=2000)
    args = top.parse_args()
    lines = ["\t".join(map(str, c)) + "\n" for c in cases(World(args), args.count)]
    with open(args.out, "w", encoding="utf-8", newline="") as o:
        o.writelines(lines)
    cells = [line.rstrip("\n").split("\t") for line in lines]
    print(len(cells), "cases;", dict(collections.Counter(c[9] or "flag" for c in cells)), "slopes",
          sum(c[12] != "" for c in cells), "distances", sum(c[13] != "" for c in cells), "markers",
          dict(collections.Counter(c[15] for c in cells if c[15])))


if __name__ == "__main__":
    main()
