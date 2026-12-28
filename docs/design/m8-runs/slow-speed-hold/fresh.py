"""Sixty flights with no power left that the guard wasn't designed on, for m8-autopilot-slow-speed-hold.md. Every number of flight N is
taken from the SHA-256 of "no power left, fresh, N", so that nobody picks them. fresh.py > fresh.tsv, before any of them is flown.

The first 48 are judged: turbulence up to a third, as in gate 5. The last 12 are rougher than any gate asks and are only told.
"""
import hashlib

TOO_LITTLE = [0.30, 0.30, 0.33, 0.35]  # gate 5's throttle by the flaps' stop

print("n\tkg\tfeet\tflaps' stop\theading\twind from\twind, kt\tgusts over it, kt\tthrottle at most\tfrom, kt\tchosen, kt\tflown\tseed")
for n in range(1, 61):
    b = hashlib.sha256(b"no power left, fresh, %d" % n).digest()
    word = [int.from_bytes(b[2 * i : 2 * i + 2], "big") / 65536 for i in range(14)]
    stop = int(word[0] * 4)
    print(
        n,
        1000 + int(word[1] * 158),  # a player's airplane weighs 1,027 to 1,157
        1000 + 100 * int(word[2] * 81),
        stop,
        int(word[3] * 360),
        int(word[4] * 360),
        int(word[5] * 31),
        1 + int(word[6] * 4) if n <= 48 else 5 + int(word[6] * 2),  # turbulence is a twelfth of it
        "%.3f" % (TOO_LITTLE[stop] * (0.6 + 0.4 * word[7])),
        65 + int(word[8] * 11),
        50 + int(word[9] * 15),
        ["level", "level", "turning", "VS 500", "VS 1000"][int(word[10] * 5)],
        int.from_bytes(b[24:28], "big"),
        sep="\t",
    )
