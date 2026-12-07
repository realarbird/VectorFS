# M7 roughness generator candidate

`ground/roughness.rs` supplies the positional field and differentiable material
envelope, under the existing test-only ground module. Production M7 admission
still refuses it. The earlier Python certificate remains unchanged and is not
the generator. The approved RMS values, wavelength band and caps are unchanged.

Eight plane waves retain the approved amplitude proportional to frequency^-2
spectrum. Each frequency band has an orthogonal pair, rotated differently from
the other bands. The wave numbers are 8, 13+sqrt(2)/100, 23+sqrt(3)/100 and
41+sqrt(5)/100, expressed as fixed f64 constants; their pair angles are 0.37,
0.83, 1.21 and 1.66 rad. The maximum wavelength is 1.99 m, leaving 0.5% for
chart distortion; the shortest is about 0.388 m. SplitMix64 maps a supplied u64
seed to phases, using the scalar fdlibm kernels. Nothing advances with time.
Normalization follows the distinct-wave spatial mean, not clipping or a measured
trajectory. These are sparse engineering waves, not an isotropic or measured
road spectrum. The particular directions and non-integral ratios are proposed
generator choices for independent review.

The caller supplies metres in ONE immutable geographic chart shared by wheels,
tiles and a resumed recording. The field rejects coordinates outside a 25 km
radius; changing chart/seed at a tile boundary is not permitted. The live
geographic binder, chart distortion proof, dependency hash and v4 recording
adapter remain required before this can enter the evaluator. This module does
not silently invent a chart from the current eye or aircraft position.

For a unit-RMS field F and RMS envelope a(x), height is aF and its derivative is
`a grad(F) + F grad(a)`. A supplied signed-distance boundary can use the quintic
blend helper. Its gradient is evaluated from the same distance function. The
nearer-endpoint polynomial avoids cancellation creating a negative RMS at a
smooth endpoint. Multiple boundaries need a differentiable partition of unity
from the material binder; nesting arbitrary material switches is not supported.

Continuous bounds are obtained before sampling: the height is at most
2.85503567067 times RMS; the unit-field gradient is at most 8.40894756387 per
metre. The latter enumerates all vertices of the sum of the eight gradient
segments, bounding every phase combination. Each sample checks the product-rule
blend bound against the definition's grade cap. An envelope above the declared
maximum RMS or an excessively narrow blend fails closed. No grade/height clamp
changes the achieved RMS. A 16 m blend width is proposed: even dirt to zero has
a conservative grade bound about 0.030602, below both 0.04 and the earlier
certificate's 0.031169. This width describes the roughness amplitude envelope,
not the friction or paved footprint.

On a deterministic 512-square grid over about one square kilometre, unit RMS is
1.000006518734, mean -0.000033875654, peak height 2.771873264351 and peak grade
8.144712825130. Multiplying by the four approved RMS values gives their achieved
height RMS within 0.001%. This is finite-area evidence, not an exact local RMS
guarantee at every material blend. Derivative checks include both endpoints and
interior of a dirt-to-zero blend. Taxi traces at four headings reject the old
16/32/128 m repetitions and 1/10/40 km shifts; queries are bit-identical when
repeated and differ with a different seed. These finite tests do not assert an
infinite aperiodicity theorem for floating-point sinusoids.

Roughness height and derivative must be bound to the macro surface's coordinate
Jacobian before constructing its final unit normal. The live caller must
normalize that normal before `Assembly::new`. No aircraft suspension, material
crossing replay, physical gate or native performance result is claimed here.

In the harness the roughened unit normal moves the struts only: each wheel's strut is loaded
along it, while the tyre rows of all three wheels stay on the macro plane, so rigid rows on
nearly parallel tilted planes don't squeeze the mains against each other
(m7-bumps-and-materials.md, `Taxi::bind`). Compliant tyre sidewalls would revisit that.
