"""How the airplane stands on three sets of wheels, by hand sums (m7-stance-plan.md). Standard library only.
The struts' balance is m8-runs/runway-attitude-check.py's, on a level runway in calm air, engine off."""
import math

IN = 0.0254
DRY, FUEL_X, FUEL_Z, G = 1013.0, -0.12, 0.15, 9.80665
RADII, SPRINGS = (0.23, 0.30), (75000.0, 200000.0)   # the nose, and the two mains as one
QUARTER_X, HUB, R = 0.12, (1.865, -0.02), 0.965      # the wing's quarter chord, the propeller's hub and radius
TAIL = (-5.1918, 0.05)                               # what strikes first (strips/diagnostic.rs)
WING_Z = -0.75

# The 172S handbook: Section 6's equipment list, stations of the wheels; Figure 6-1, the mean chord.
STATION = {"nose": -6.8, "mains": 58.2, "quarter chord": 25.90 + 0.25 * 58.80}
x_of = lambda station: QUARTER_X - (station - STATION["quarter chord"]) * IN
CLEARANCE, NOSE_UP = 11.25 * IN, 5.0


def stand(nose, mains, fuel):
    """Pitch, rad; loads, N; sinks, m; the CG's height over the ground, m. A wheel is (x, its center's z)."""
    mass = DRY + fuel
    cg = (FUEL_X * fuel / mass, FUEL_Z * fuel / mass)
    weight, wheels, pitch = mass * G, [(x - cg[0], z - cg[1]) for x, z in (nose, mains)], 0.0
    for _ in range(200):
        s, c = math.sin(pitch), math.cos(pitch)
        ahead = [x * c + z * s for x, z in wheels]
        load = -ahead[1] * weight / (ahead[0] - ahead[1])
        loads = (load, weight - load)
        sinks = [f / k for f, k in zip(loads, SPRINGS)]
        asks = [r - d - x * s + z * c for (x, z), r, d in zip(wheels, RADII, sinks)]
        pitch += (asks[0] - asks[1]) / (ahead[0] - ahead[1])
    return pitch, loads, sinks, asks[1], cg


def height(point, pitch, high, cg):
    """How high a point of the body is over the ground."""
    x, z = point[0] - cg[0], point[1] - cg[1]
    return high + x * math.sin(pitch) - z * math.cos(pitch)


def legs(nose_x, mains_x, fuel):
    """The two centers' z that give the printed pitch and the printed clearance, with `fuel` aboard."""
    a, b = 1.0, 1.0
    for _ in range(200):
        pitch, _, _, high, cg = stand((nose_x, a), (mains_x, b), fuel)
        clear = height((HUB[0], HUB[1] + R), pitch, high, cg)
        lift, turn = CLEARANCE - clear, math.radians(NOSE_UP) - pitch
        a += lift + turn * (nose_x - HUB[0])
        b += lift + turn * (mains_x - HUB[0])
    return a, b


def report(name, nose, mains, half_track):
    print(f"\n{name}: nose at x {nose[0]:.3f}, its center {nose[1]:.3f} down; mains at x {mains[0]:.3f}, "
          f"{half_track:.3f} out, {mains[1]:.3f} down; wheelbase {(nose[0]-mains[0])/IN:.1f} in")
    print(f"  the tires' bottoms hang {nose[1]+RADII[0]:.3f} and {mains[1]+RADII[1]:.3f} m under the datum")
    for what, fuel in (("full fuel", 144.0), ("light, 5 kg", 5.0)):
        pitch, loads, sinks, high, cg = stand(nose, mains, fuel)
        clear = height((HUB[0], HUB[1] + R), pitch, high, cg)
        # The line from the nose wheel to a main wheel, and how far the CG is inside it.
        base, back = nose[0] - mains[0], nose[0] - cg[0]
        inside = back * half_track / math.hypot(base, half_track)
        print(f"  {what}: {math.degrees(pitch):+.2f} deg; the nose carries {100*loads[0]/sum(loads):.1f}%; "
              f"the CG {high:.2f} m up; propeller {clear/IN:.1f} in clear; the wing {height((QUARTER_X, WING_Z), pitch, high, cg):.2f} m up; "
              f"tips over sideways at {inside/high:.2f} g; braking at 0.3 g puts {100*0.3*high/base:.0f}% more on the nose")
    # The nose strut at the end of its travel, the mains as they stand.
    pitch, _, sinks, _, _ = stand(nose, mains, 144.0)
    for label, down in (("the nose strut at its stop", 0.22),):
        zn, zm = nose[1] + RADII[0] - down, mains[1] + RADII[1] - sinks[1]
        tilt = math.atan2(zn - zm, nose[0] - mains[0])
        ground = zn + (HUB[0] - nose[0]) * math.tan(tilt)
        print(f"  {label}: {math.degrees(tilt):+.1f} deg, the propeller {(ground - HUB[1] - R)*math.cos(tilt)/IN:.1f} in clear")
    strike = math.degrees(math.atan((mains[1] + RADII[1] - TAIL[1]) / (mains[0] - TAIL[0])))
    print(f"  the tail strikes at {strike:.1f} deg nose-up, struts out")
    own = math.degrees(math.atan2(nose[1] + RADII[0] - mains[1] - RADII[1], nose[0] - mains[0]))
    print(f"  all three wheels just touch at {own:+.2f} deg; on_ground's formula pitches it {-own:+.2f}, and its landings {-own+2:+.2f}; "
          f"with the sign mended they'd start at {own+2:+.2f}")


print(f"the printed stations, in our axes: nose x {x_of(STATION['nose']):.3f}, mains x {x_of(STATION['mains']):.3f}")
print("Figure 6-1 (600 dpi; 7.788 px an inch up, 7.755 along): the tires' bottoms at waterline "
      f"{(2967.5-3321)/7.788:.1f} (nose) and {(2967.5-3270)/7.788:.1f} (mains), "
      f"{math.degrees(math.atan(((3321-3270)/7.788)/65)):.1f} deg over 65 in; the spinner's middle at {(2967.5-2940)/7.788:+.1f}, "
      f"the wing root's chord at {(2967.5-2715.5)/7.788:+.1f}")
report("today", (1.40, 1.02), (-0.25, 1.08), 1.22)
nose_z = 1.02
for _ in range(100):
    nose_z += (math.radians(NOSE_UP) - stand((1.40, nose_z), (-0.25, 1.08), 144.0)[0]) * 1.65
report("the nose leg alone, to 5 degrees", (1.40, nose_z), (-0.25, 1.08), 1.22)
a, b = legs(1.40, -0.25, 144.0)
report("today's places along, both legs from the printed numbers", (1.40, a), (-0.25, b), 1.22)
n, m = x_of(STATION["nose"]), x_of(STATION["mains"])
a, b = legs(n, m, 144.0)
report("everything from the printed numbers", (n, a), (m, b), 1.275)
report("the same, rounded to 5 mm", tuple(round(v / .005) * .005 for v in (n, a)), tuple(round(v / .005) * .005 for v in (m, b)), 1.275)
