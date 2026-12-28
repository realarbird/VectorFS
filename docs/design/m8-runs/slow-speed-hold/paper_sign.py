"""When LOW SPD lights with SPD on, on paper.py's law 3 (docs/design/m8-autopilot-slow-speed-hold.md). Run: python3 paper_sign.py"""
from paper import *


def sign(wants, on_s=2, off_s=10):
    """How often it changes, and the share of the time after the first minute that it's lit. `wants(tick, lit)`."""
    lit, since, changes, share = False, 0.0, 0, 0
    for i in range(wants.ticks):
        since = 0.0 if wants(i, lit) == lit else since + DT
        if since >= (off_s if lit else on_s):
            lit, since, changes = not lit, 0.0, changes + 1
        share += lit and i * DT > 60
    return changes, share / max(1, wants.ticks - 60 / DT)


class Faster:
    """SPD aims for more than was chosen."""

    def __init__(self, flown, kt, on=.5, off=.2):
        self.aims, self.kt, self.on, self.off, self.ticks = [t[4] for t in flown['ticks']], kt, on, off, len(flown['ticks'])

    def __call__(self, i, lit):
        return self.aims[i] / KT - self.kt > (self.off if lit else self.on)


class HeldBack:
    """The guard has taken half of the climb, or more."""

    def __init__(self, flown, flaps):
        self.flown, self.zero, self.ticks = flown['ticks'], FLAPS[flaps][0], len(flown['ticks'])

    def __call__(self, i, lit):
        ias, angle = self.flown[i][:2]
        return angle - min(LIMIT, self.zero + max(0, angle - self.zero) * (ias / (FLOOR * KT)) ** 2) > BAND / 2


print('SPD aims for a faster speed than chosen, ten minutes from trim: the most changes, and lit')
for flaps, turbulence, speeds in ((0, LIGHT, (58, 60, 61, 61.5, 62, 62.5, 63, 65)), (0, .67, (60, 61, 62, 63, 64, 65)), (3, LIGHT, (57, 58, 59, 60, 61, 65))):
    for kt in speeds:
        flown = [fly(kt, start=max(kt, 60), flaps=flaps, air=older_air(turbulence, seed)) for seed in SEEDS[:3]]
        first, now = [sign(Faster(r, kt, on=1, off=1), off_s=2) for r in flown], [sign(Faster(r, kt)) for r in flown]
        print(f'  flaps {flaps}, turbulence {turbulence:.2f}, {kt} kt: {max(c for c, _ in now)}, {100 * max(s for _, s in now):.0f}%   '
              f'(over 1 kt, and out after 2 s, as first planned: {max(c for c, _ in first)}, {100 * max(s for _, s in first):.0f}%)')
print('\nThe guard has taken half: no power left, five minutes at 60 kt')
for weight, kg in ((1.0, '1,157 kg'), (.888, '1,027 kg')):
    for flaps, power in ((0, .30), (1, .30), (2, .33), (3, .35)):
        r = [sign(HeldBack(fly(60, start=65, flaps=flaps, weight=weight, power=power, air=older_air(LIGHT, seed), seconds=300), flaps)) for seed in SEEDS]
        print(f'  {kg}, flaps {flaps}: {max(c for c, _ in r)} change, lit {100 * min(s for _, s in r):.0f}% of the time after a minute at least')
print('\nThe same where a climb at 300 ft/min has power in hand')
for flaps in (0, 3):
    for kt in (60, 62, 65):
        r = [sign(HeldBack(fly(kt, start=65, flaps=flaps, vs=1.5, air=older_air(LIGHT, seed), seconds=300), flaps)) for seed in SEEDS]
        print(f'  flaps {flaps}, {kt} kt: {max(c for c, _ in r)} changes, lit {100 * max(s for _, s in r):.0f}% at most')
