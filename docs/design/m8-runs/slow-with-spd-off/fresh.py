"""Sixty flights with SPD off for gate SO9 of m8-autopilot-slow-with-spd-off.md. Every number of flight N is taken from the
SHA-256 of "SPD off, fresh, N", so that nobody picks them. fresh.py > fresh.tsv, before the law that they judge is final.

All sixty are judged. If the guard has worked in fewer than 45, `fresh.py 80` goes on by the same rule.
"""
import hashlib
import sys

LEVEL = [0.54, 0.55, 0.60, 0.66]  # about level flight's throttle at 65 to 75 kt and 1,157 kg, by the flaps' stop

print("n\tkg\tfeet\tflaps' stop\tflaps go out\theading\twind from\twind, kt\tgusts over it, kt\tturbulence\tthrottle\tfrom, kt\tflown\tseed")
for n in range(1, int(sys.argv[1]) + 1 if len(sys.argv) > 1 else 61):
    b = hashlib.sha256(b"SPD off, fresh, %d" % n).digest()
    word = [int.from_bytes(b[2 * i : 2 * i + 2], "big") / 65536 for i in range(14)]
    stop = int(word[0] * 4)
    gusts = int(word[6] * 5)
    print(
        n,
        1000 + int(word[1] * 158),  # a player's airplane weighs 1,027 to 1,157
        3000 + 100 * int(word[2] * 61),
        stop,
        "-" if stop == 0 else ["with it on", "before"][int(word[3] * 2)],  # the autopilot switched on again after them
        int(word[4] * 360),
        int(word[5] * 360),
        int(word[7] * 31),
        gusts,
        "%.3f" % (gusts / 12),
        "%.3f" % (LEVEL[stop] * 1.1 * word[8]),
        65 + int(word[9] * 11),
        ["level", "level", "turning", "VS 500", "VS 1000"][int(word[10] * 5)],
        int.from_bytes(b[24:28], "big"),
        sep="\t",
    )
