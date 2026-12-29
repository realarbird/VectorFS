"""The 172S handbook's performance tables by cell, for M7's held-out rows (docs/design/m7-calibration-candidates.md).

    python3 -I handbook.py list <handbook.pdf>          writes the candidates beside this file: places, no values
    python3 -I handbook.py check <handbook.pdf>         compares the cells the project already used
    python3 -I handbook.py read <handbook.pdf> 12 34    prints those candidates' values: the holder's, or anyone's after the reveal
    python3 -I handbook.py seal 12 34 ...               checks a selection's counts, then prints its salt and hash
    python3 -I handbook.py unseal <salt> 12 34 ...      prints the hash again, for the reveal
    python3 -I handbook.py reveal <handbook.pdf> <salt> 12 34 ...
                                                        writes the sealed selection's values and the speeds its flights
                                                        need to reveal.json beside this file; refuses any other selection

It reads the words' places with poppler's `pdftotext -bbox`. `seal` and `unseal` read only the committed list.
"""
import csv
import hashlib
import io
import json
import re
import secrets
import subprocess
import sys
from pathlib import Path

PDF_SHA256 = "ec0738a561a5e7e173d500845b0dabc5e881fa207ebaa991990d93ba1ab721fa"
FILE = Path(__file__).with_name("candidates.csv")
REVEAL = Path(__file__).with_name("reveal.json")
# The holder's hash (SELECTION in crates/vfs-sim/src/strips/fit/real.rs).
SEALED = "2fcb2e48c6753834323fc0d0ae9812ce40efd2abb51a7e481f476cc5de34a219"
TAKEOFF = {173: ("5-15", 2550), 174: ("5-16", 2400), 175: ("5-17", 2200)}
# The policy's relative tolerance and the table's rounding step, where rounding can pass the tolerance.
ROUNDED = {"time to climb, min": (0.10, 1), "distance to climb, NM": (0.10, 1), "fuel to climb, gal": (0.15, 0.1)}
FIELDS = ["index", "page", "figure", "weight_lb", "altitude_ft", "rpm", "temperature", "channel"]


def words(pdf, page):
    text = subprocess.run(["pdftotext", "-bbox", "-f", str(page), "-l", str(page), pdf, "-"],
                          capture_output=True, text=True, check=True).stdout
    found = re.findall(r'<word xMin="([\d.-]+)" yMin="([\d.-]+)" xMax="([\d.-]+)" yMax="([\d.-]+)">([^<]*)</word>', text)
    boxes = [(*map(float, box[:4]), box[4]) for box in found]
    # The watermark's letters are taller than the tables'.
    return [((a + c) / 2, (b + d) / 2, t) for a, b, c, d, t in boxes if d - b < 16]


def lines(pdf, page):
    out = []
    for word in sorted(words(pdf, page), key=lambda w: w[1]):
        if out and abs(out[-1][0] - word[1]) < 3:
            out[-1][1].append(word)
        else:
            out.append((word[1], [word]))
    return [sorted(line) for _, line in out]


def number(text):
    text = text.replace("−", "-").replace("–", "-").replace(",", "")
    return float(text) if re.fullmatch(r"-?\d[\d.]*", text) else None


def rows(pdf, page, cells):
    """Each row's altitude, None where it isn't printed on the row, and its cells."""
    for line in lines(pdf, page):
        found = [t for _, _, t in line if number(t) is not None or re.fullmatch(r"-{2,}", t)]
        if len(found) == cells and any(t == "Level" for _, _, t in line):
            yield 0.0, found
        elif len(found) == cells + 1:
            yield number(found[0]), found[1:]
        elif len(found) == cells:
            yield None, found


def temperatures(pdf, page, count):
    heads = [[number(t.replace("°C", "")) for _, _, t in line if "°C" in t] for line in lines(pdf, page)]
    [head] = [h for h in heads if len(h) == count and None not in h]
    assert head == sorted(head)
    return head


def table(pdf):
    """{(page, figure, weight, altitude, rpm, temperature, channel): value or None}"""
    out = {}
    for page, (own, weight) in {**TAKEOFF, 182: ("5-24", 2550)}.items():
        figure = "5-11" if page == 182 else "5-5"
        kind = "landing" if page == 182 else "take-off"
        for altitude, cells in rows(pdf, page, 10):
            if altitude is None:
                continue
            for k, t in enumerate(temperatures(pdf, page, 5)):
                at = (own, figure, weight, altitude, "", f"{t:.0f} C")
                out[(*at, f"{kind} ground roll, ft")] = number(cells[2 * k])
                out[(*at, f"{kind} over 50 ft, ft")] = number(cells[2 * k + 1])
    for altitude, cells in rows(pdf, 176, 5):
        if altitude is not None:
            for t, cell in zip(temperatures(pdf, 176, 4), cells[1:], strict=True):
                out[("5-18", "5-6", 2550, altitude, "", f"{t:.0f} C", "climb rate, fpm")] = number(cell)
    for altitude, cells in rows(pdf, 177, 6):
        if altitude is not None:
            names = ["climb rate, fpm", "time to climb, min", "fuel to climb, gal", "distance to climb, NM"]
            for name, cell in zip(names, cells[2:], strict=True):
                out[("5-19", "5-7", 2550, altitude, "", "standard", name)] = number(cell)
    for page, own in ((178, "5-20"), (179, "5-21")):
        altitude = None
        for given, cells in rows(pdf, page, 10):
            altitude = altitude if given is None else given
            rpm = number(cells[0])
            for t, k in (("20 C below standard", 1), ("standard", 4), ("20 C above standard", 7)):
                at = (own, "5-8", 2550, altitude, f"{rpm:.0f}", t)
                out[(*at, "cruise, KTAS")] = number(cells[k + 1])
                out[(*at, "cruise fuel flow, gph")] = number(cells[k + 2])
    return out


def used():
    """The cells the project already used, with its values (acceptance.rs, reference_c172s)."""
    out = {}
    for a, t, fpm in ((0, -20, 855), (0, 40, 645), (2000, 20, 625), (4000, 0, 620), (6000, 20, 450),
                      (10000, 0, 300), (12000, -20, 255)):
        out[("5-18", "5-6", 2550, a, "", f"{t} C", "climb rate, fpm")] = fpm
    for a, fpm in ((0, 730), (8000, 405)):
        out[("5-19", "5-7", 2550, a, "", "standard", "climb rate, fpm")] = fpm
    for a, rpm, t, ktas, gph in ((2000, 2550, 0, 118, 10.5), (4000, 2500, 0, 115, 9.5), (4000, 2300, 0, 102, 7.7),
                                 (6000, 2500, 0, 114, 9.0), (6000, 2300, 0, 101, 7.4), (8000, 2700, -20, 125, 11.1),
                                 (8000, 2700, 20, 123, 9.7), (10000, 2700, 0, 123, 9.8), (10000, 2500, 0, 111, 8.2),
                                 (12000, 2650, 0, 119, 8.9), (12000, 2500, 0, 109, 7.8), (8000, 2700, 0, 124, 10.4),
                                 (8000, 2500, 0, 112, 8.6)):
        words_for = {-20: "20 C below standard", 0: "standard", 20: "20 C above standard"}[t]
        at = ("5-20" if a <= 6000 else "5-21", "5-8", 2550, a, str(rpm), words_for)
        out[(*at, "cruise, KTAS")] = ktas
        out[(*at, "cruise fuel flow, gph")] = gph
    for a, t, roll, over in ((0, 0, 860, 1465), (0, 30, 1070, 1810), (4000, 0, 1235, 2120), (4000, 20, 1440, 2480)):
        out[("5-15", "5-5", 2550, a, "", f"{t} C", "take-off ground roll, ft")] = roll
        out[("5-15", "5-5", 2550, a, "", f"{t} C", "take-off over 50 ft, ft")] = over
    for a, t, roll in ((0, 0, 545), (0, 40, 625), (4000, 10, 655), (8000, 0, 735), (8000, 40, 840)):
        out[("5-24", "5-11", 2550, a, "", f"{t} C", "landing ground roll, ft")] = roll
    return out


def candidates(cells):
    """The cells the policy allows, less those used, empty, or rounded more coarsely than their tolerance."""
    def allowed(key):
        if key in used() or cells[key] is None or key[6].startswith("landing over 50 ft"):
            return False
        tolerance, step = ROUNDED.get(key[6], (1, 0))
        return step / 2 <= tolerance * cells[key]
    order = ["5-5", "5-6", "5-7", "5-8", "5-11"]
    place = list(cells)
    return sorted(filter(allowed, cells), key=lambda k: (order.index(k[1]), place.index(k)))


def seal(salt, indices):
    """The hash of a selection: its indices in order, joined by commas, a colon, and the salt."""
    listed = {int(row["index"]): row for row in csv.DictReader(FILE.open())}
    chosen = sorted(map(int, indices))
    assert len(set(chosen)) == len(chosen) and all(i in listed for i in chosen), "repeated or unknown indices"
    kinds = [next(k for k in ("climb", "cruise", "take-off", "landing") if k in listed[i]["channel"]) for i in chosen]
    counts = {k: kinds.count(k) for k in ("climb", "cruise", "take-off", "landing")}
    print(len(chosen), "cells:", counts)
    assert len(chosen) >= 12 and min(counts.values()) >= 2, "at least 12 cells, two or more of each kind"
    print("salt", salt)
    found = hashlib.sha256(f"{','.join(map(str, chosen))}:{salt}".encode()).hexdigest()
    print("hash", found)
    return chosen, found


def climb_speeds(pdf):
    """The climbs' KIAS by altitude, by figure: inputs, not candidates."""
    return {figure: [[a, number(c[k])] for a, c in rows(pdf, page, count) if a is not None]
            for figure, page, count, k in (("5-6", 176, 5, 0), ("5-7", 177, 6, 1))}


def reveal(pdf, cells, keys, listed, salt, chosen):
    """The evaluation's file (docs/design/m7-held-out-evaluation.md)."""
    picked = [(i, keys[i - 1]) for i in chosen]
    # Below full throttle a fuel flow is flown at its row's published speed.
    flows = [(i, k) for i, k in picked if k[6] == "cruise fuel flow, gph" and k[4] != "2700"]
    return {
        "salt": salt,
        "cells": [{"line": listed[i], "value": cells[k]} for i, k in picked],
        "climb_kias": climb_speeds(pdf),
        "cruise_ktas": {str(i): cells[(*k[:6], "cruise, KTAS")] for i, k in flows},
    }


def main():
    if sys.argv[1] == "seal":
        seal(secrets.token_hex(32), sys.argv[2:])
        return
    if sys.argv[1] == "unseal":
        seal(sys.argv[2], sys.argv[3:])
        return
    command, pdf, *indices = sys.argv[1:]
    if command == "reveal":
        assert not REVEAL.exists(), f"{REVEAL} is there already"
        salt, *indices = indices
        chosen, found = seal(salt, indices)
        assert found == SEALED, "not the sealed selection: nothing is read"
    assert hashlib.sha256(Path(pdf).read_bytes()).hexdigest() == PDF_SHA256, "another copy of the handbook"
    cells = table(pdf)
    keys = candidates(cells)
    if command == "check":
        for key, ours in used().items():
            if cells[key] != ours:
                print("differs:", *key, "| ours", ours, "| here", cells[key])
        print(len(used()), "used cells compared")
        return
    text = io.StringIO()
    writer = csv.writer(text, lineterminator="\n")
    writer.writerow(FIELDS)
    for index, key in enumerate(keys, 1):
        writer.writerow([index, *key[:3], f"{key[3]:.0f}", *key[4:]])
    if command == "list":
        FILE.write_text(text.getvalue())
        print(len(keys), "candidates")
    elif command == "read":
        assert FILE.read_text() == text.getvalue(), "the committed list isn't this one"
        for index in map(int, indices):
            print(index, *keys[index - 1], "=", cells[keys[index - 1]])
        for figure, speeds in climb_speeds(pdf).items():
            print("figure", figure, "KIAS by altitude:", {f"{a:.0f}": kias for a, kias in speeds})
    elif command == "reveal":
        assert FILE.read_text() == text.getvalue(), "the committed list isn't this one"
        revealed = reveal(pdf, cells, keys, text.getvalue().splitlines(), salt, chosen)
        REVEAL.write_text(json.dumps(revealed, indent=1) + "\n")
        print("wrote", REVEAL)


main()
