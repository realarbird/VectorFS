# World math audit, 2026-11-03

At the start of this audit, the world source already imported `vfs_core::fdlibm::oracle as math`. All terrain/airport calls to
`tan`, `asinh`, `sinh`, and any `pow` therefore already name that module. The underlying exports
mattered: `tan` and `pow` were parent fdlibm implementations; `asinh` and `sinh` were libm
reexports. A name-only import rewrite would not improve numerical parity.

The baseline scratch diagnostic compared those exports to local Node v26.7.0, V8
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

Claude approved narrow changes in `oracle.rs` and its tests through mesh message
`msg_1793718454359_62e65f`. New explicit IEEE fused tangent and hyperbolic kernels, including
private V8 log helpers for asinh, now pass 12,075 permanent independent Node vectors. Existing
non-oracle functions and vectors are unchanged. The new corpus records 3,257 cases per unary
kernel and 2,304 power cases, including edge/special values and the four approved power differences.

Claude's power policy (`msg_1793718815371_b06555`) retains portable correctly rounded DD pow.
[Pinned Node calls host std::pow by default](https://github.com/nodejs/node/blob/v26.7.0/deps/v8/src/numbers/ieee754.cc#L11-L45),
confirmed by `node --v8-options` (`--use-std-math-pow`). A host powf call would make native results
platform dependent. No input-specific implementation patches are used, and no tolerance changes.
The following x values at exponent 1.5 (`3ff8000000000000`) were independently checked with
Python Decimal at precision 120; DD matches the correctly rounded result in each case.

| x bits | Portable DD / Decimal bits | Pinned Node bits |
| --- | --- | --- |
| 3fe3eb3333333333 | 3fdf6e26400d1e00 | 3fdf6e26400d1dff |
| 3ff461999999999a | 3ff700cab1d4daae | 3ff700cab1d4daad |
| 3ff5f9999999999a | 3ff9c0da01d7d9d0 | 3ff9c0da01d7d9cf |
| 3ff819999999999a | 3ffd93e961cf77b6 | 3ffd93e961cf77b5 |

Golden comparisons touching pow carry this documented operation-level divergence. Every frozen
comparison limit remains unchanged; a trajectory miss is still reported by the existing gate.

The earlier world-only safeguard refuses conditioning truncation if the horizon is before
tick 100 or fewer than 10 source checkpoints matched. All 22 world tests pass their current gates.
Before the core correction, KJAC glide reported a conditioning horizon at tick 5,542 and its first source loadFactor miss
at tick 8,425, with 974 matched checkpoints. It remains a truncated trace, not a full pass. The
safeguard changes no tolerance, fixture, surface classification or horizon calculation.

## Measured post-correction parity

- 240 analytic derivative/step vectors: 6,000 / 6,000 derivative channels bit-exact; force diagnostics
  12,240 / 12,240 bit-exact. All ten analytic flight/AP traces pass unchanged limits, without truncation.
  These trajectory gates are tolerance comparisons; they are not relabelled as bit-exact trajectories.
- Both airport derivative corpora: 6,000 / 6,000 derivative channels exact each; force/moment
  diagnostics 1,440 / 1,440 exact each.
- All 22 world gates pass their existing rules: 21 full passes and one KJAC glide truncation.
- **KJAC glide first source miss moved earlier: tick 8,425 -> 5,705.** The conditioning horizon stays
  at tick 5,542, and matched checkpoints decrease from 974 to 695. At tick 5,705 loadFactor is
  1.59836786411341381 vs source 1.59836950376600551, error 1.640e-6 against the frozen 1e-6 limit.
  This is not a trajectory-match improvement or a full pass, even though the elementary kernels now
  match the new independent vectors. Limits, source-only contact classification and probe rules stay fixed.

Detailed logs: `/private/tmp/vectorfs-oracle-sim-gates.log` and
`/private/tmp/vectorfs-oracle-world-gates.log`. The world integration test adds one diagnostic print
when the existing conditioning probe finds its horizon, including on otherwise full-passing traces.

Final validation on the Codex M4 lane: `cargo xtask verify` passed (format, source scan,
workspace Clippy with warnings denied, all workspace tests and doc tests). The dedicated
analytic and world runs above used `--locked --offline -- --nocapture`.
