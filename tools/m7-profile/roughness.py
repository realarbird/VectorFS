#!/usr/bin/env python3
"""Review-only spatial-field proposal; never called by the flight model.

Eight plane waves on a 16 m square, at integer wave numbers 8/13/23/41
on each axis. Amplitude is proportional to wave number^-2 (power^-4).
Orthogonality fixes achieved height RMS, without clipping or renormalising
after sampling. This is a sparse, axis-symmetric engineering spectrum,
not an isotropic random field or a measured/ISO 8608 road spectrum.
"""
import hashlib
import json
import math

MODES = (8, 13, 23, 41)
SEED = "vectorfs-m7-roughness-proposal-1"
PROFILES = {"asphalt": 0.0015, "concrete": 0.002, "grass": 0.003, "dirt": 0.0035}


def definition(rms, minimum=0.35, maximum=2.0, height_sigmas=3.0, grade=0.04):
    if not all(math.isfinite(x) for x in (rms, minimum, maximum, height_sigmas, grade)):
        raise ValueError("nonfinite roughness")
    if rms < 0 or minimum <= 0 or maximum < minimum or height_sigmas < 0 or grade < 0:
        raise ValueError("invalid roughness bounds")
    period = 8 * maximum
    if period / max(MODES) < minimum:
        raise ValueError("proposal spectrum lies outside the wavelength band")
    weights = [(8 / n) ** 2 for n in MODES]
    normalisation = math.sqrt(sum(w * w for w in weights))
    amplitudes = [rms * w / normalisation for w in weights]
    ks = [2 * math.pi * n / period for n in MODES]
    height_bound = 2 * sum(amplitudes)
    grade_bound = math.sqrt(2) * sum(a * k for a, k in zip(amplitudes, ks))
    if height_bound > height_sigmas * rms or grade_bound > grade:
        raise ValueError("spectrum cannot certify the requested achieved RMS under the caps")
    return period, amplitudes, ks, height_bound, grade_bound


def axis_samples(axis, period, amplitudes, ks, count):
    phases = [
        2 * math.pi * int.from_bytes(hashlib.sha256(f"{SEED}:{axis}:{n}".encode()).digest()[:8], "big") / 2**64
        for n in MODES
    ]
    return [
        (
            sum(a * math.cos(k * i * period / count + p) for a, k, p in zip(amplitudes, ks, phases)),
            -sum(a * k * math.sin(k * i * period / count + p) for a, k, p in zip(amplitudes, ks, phases)),
        )
        for i in range(count)
    ]


def measure(rms, count=512):
    period, amplitudes, ks, height_bound, grade_bound = definition(rms)
    xs = axis_samples("east", period, amplitudes, ks, count)
    ys = axis_samples("north", period, amplitudes, ks, count)
    height_sum = height_square = grade_square = height_peak = grade_peak = 0.0
    for hx, gx in xs:
        for hy, gy in ys:
            height = hx + hy
            grad2 = gx * gx + gy * gy
            # The normal is the exact gradient normal of this same field.
            normal = (-gx / math.sqrt(1 + grad2), -gy / math.sqrt(1 + grad2), 1 / math.sqrt(1 + grad2))
            assert abs(sum(n * n for n in normal) - 1) < 1e-14
            height_sum += height
            height_square += height * height
            grade_square += grad2
            height_peak = max(height_peak, abs(height))
            grade_peak = max(grade_peak, math.sqrt(grad2))
    samples = count * count
    achieved = math.sqrt(height_square / samples)
    analytic_grade_rms = math.sqrt(sum((a * k) ** 2 for a, k in zip(amplitudes, ks)))
    assert math.isclose(achieved, rms, rel_tol=1e-11)
    assert math.isclose(math.sqrt(grade_square / samples), analytic_grade_rms, rel_tol=1e-11)
    assert height_peak <= height_bound <= 3 * rms
    assert grade_peak <= grade_bound <= 0.04
    return dict(achieved_height_rms_m=achieved, mean_height_m=height_sum / samples,
                sampled_grade_rms=math.sqrt(grade_square / samples), sampled_peak_grade=grade_peak,
                sampled_peak_height_m=height_peak, continuous_height_bound_m=height_bound,
                continuous_grade_bound=grade_bound)


if __name__ == "__main__":
    for rejected in (0.008, 0.012):
        try:
            definition(rejected)
        except ValueError:
            pass
        else:
            raise AssertionError("old grass/dirt definition was not rejected")
    print(json.dumps(dict(seed=SEED, domain_m=[16, 16], grid=[512, 512],
                         minimum_wavelength_m=0.35, maximum_wavelength_m=2.0,
                         actual_wavelengths_m=[16 / n for n in MODES],
                         materials={name: measure(rms) for name, rms in PROFILES.items()}), indent=2))
