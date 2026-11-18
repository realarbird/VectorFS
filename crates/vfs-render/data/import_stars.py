"""Write stars.csv to stdout from the pinned AT-HYG v3.2 reduced-m10 CSV gzip."""

import csv
import gzip
import hashlib
from pathlib import Path
import sys

SOURCE_SHA256 = "1047d395fcd6a2298ededaf5815fbd53448d178fd3d4fcb1f98f95072f63ea4f"


def main(source):
    with source.open("rb") as archive:
        if hashlib.file_digest(archive, "sha256").hexdigest() != SOURCE_SHA256:
            sys.exit("Expected the AT-HYG v3.2 reduced-m10 archive (see NOTICE.md).")
    with gzip.open(source, "rt", encoding="utf-8", newline="") as stream:
        stars = [
            row for row in csv.DictReader(stream)
            if row["mag_src"] == "HIP" and row["pos_src"] in {"T", "HIP_X"}
            and row["ci"] and float(row["mag"]) <= 6.0
        ]

    print("# Adapted from David Nash's AT-HYG v3.2, CC BY-SA 4.0 (see NOTICE.md).")
    print("# AT-HYG ID, J2000 right ascension and declination (degrees), Hipparcos V and B-V.")
    for row in sorted(stars, key=lambda r: (float(r["mag"]), int(r["id"]))):
        ra_deg = float(row["ra"]) * 15.0
        print(f'{row["id"]},{ra_deg:.6f},{float(row["dec"]):.6f},{row["mag"]},{row["ci"]}')


if __name__ == "__main__":
    main(Path(sys.argv[1]))
