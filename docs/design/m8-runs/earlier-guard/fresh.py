"""Sixty flights in which the engine weakens, for m8-autopilot-earlier-guard.md. Every number of flight N is taken from the SHA-256 of
"the engine weakens, fresh, N", so that nobody picks them. fresh.py > fresh.tsv, before any code of the earlier guard.

The first 48 are judged: turbulence up to a third. The last 12 are rougher than any gate asks and are only told.
"""
import hashlib

print("n\tkg\tfeet\tflaps' stop\theading\twind from\twind, kt\tgusts over it, kt\tthe engine keeps\tfrom when, s\tfrom, kt\tchosen, kt\tflown\tseed")
for n in range(1, 61):
    b = hashlib.sha256(b"the engine weakens, fresh, %d" % n).digest()
    word = [int.from_bytes(b[2 * i : 2 * i + 2], "big") / 65536 for i in range(14)]
    print(
        n,
        1000 + int(word[1] * 158),  # a player's airplane weighs 1,027 to 1,157
        1000 + 100 * int(word[2] * 81),
        int(word[0] * 4),
        int(word[3] * 360),
        int(word[4] * 360),
        int(word[5] * 31),
        1 + int(word[6] * 4) if n <= 48 else 5 + int(word[6] * 2),  # turbulence is a twelfth of it
        "%.2f" % (0.10 + 0.40 * word[7]),
        int(word[11] * 41),  # after the slower speed is asked for
        65 + int(word[8] * 16),
        50 + int(word[9] * 15),
        ["level", "level", "turning", "VS 500", "VS 1000"][int(word[10] * 5)],
        int.from_bytes(b[24:28], "big"),
        sep="\t",
    )
