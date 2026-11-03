# World math audit, 2026-11-03

The world source already imports `vfs_core::fdlibm::oracle as math`. All terrain/airport calls to
`tan`, `asinh`, `sinh`, and any `pow` therefore already name that module. The underlying exports
matter: `tan` and `pow` are parent fdlibm implementations; `asinh` and `sinh` are still libm
reexports. A name-only import rewrite would not improve numerical parity.

A scratch diagnostic compared those exports to local Node v26.7.0, V8
14.6.202.34-node.28. Inputs and expected results used binary64 hex bits, with NaN payloads ignored.
It sampled 2,049 Mercator-related inputs per unary function, plus 19 broad boundary/special values;
`pow` sampled 2,049 positive bases in [0.1, 2.1] with exponent 1.5. These are diagnostics, not new
acceptance tolerances or replacements for the frozen trajectories.

| Export | Compared | Different | Maximum ULP difference |
| --- | ---: | ---: | ---: |
| tan | 2,068 | 19 | 1 |
| asinh | 2,068 | 12 | 1 |
| sinh | 2,068 | 1 | 1 |
| pow | 2,049 | 4 | 1 |

The sinh discrepancy was only at the broad overflow boundary; its Mercator interval matched.
Example asinh: input `bff34b70b93091d1`, current output `bff050ebf351d78d`, Node output
`bff050ebf351d78c`. The scratch recorder, Rust probe and vectors are in
`/private/tmp/vectorfs-world-math-probe/`; they do not modify core or any frozen fixture.
Pinned implementation provenance: [Node's V8 ieee754 source](https://raw.githubusercontent.com/nodejs/node/v26.7.0/deps/v8/src/base/ieee754.cc).

Claude owns `vfs-core` and required an explicit boundary check. Codex requested narrow permission
for actual oracle kernel changes through mesh; core is unchanged pending that response. Changes
would need new Node edge vectors plus all existing analytic/world gates with unchanged limits.

The authorized world-only safeguard now refuses conditioning truncation if the horizon is before
tick 100 or fewer than 10 source checkpoints matched. All 22 world tests pass their current gates.
KJAC glide still reports a conditioning horizon at tick 5,542 and its first source loadFactor miss
at tick 8,425, with 974 matched checkpoints. It remains a truncated trace, not a full pass. The
safeguard changes no tolerance, fixture, surface classification or horizon calculation.
