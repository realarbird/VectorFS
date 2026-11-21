#!/usr/bin/env python3
"""Compare fog.wgsl's endpoint interpolation with its curvature model along a horizontal ray."""
import json
import math

radius, eye, top, distance = 6371000.0, 500.0, 1000.0, 1e6
shader_path = distance * (top - eye) / (distance * distance / (2 * radius))
reference_path = math.sqrt(2 * radius * (top - eye))
extinction = 3.912 * (1 / 16000 - 1 / 50000)
print(json.dumps(dict(shader_path_m=shader_path, reference_path_m=reference_path,
                     shader_transmittance=math.exp(-extinction * shader_path),
                     reference_transmittance=math.exp(-extinction * reference_path)), indent=2))
assert shader_path < reference_path / 10
