# Portable numerical kernels

These safe Rust kernels preserve the arithmetic order of the fdlibm-based V8
implementation shipped in Node v26.7.0. They must compile without fast-math or
floating-point contraction. The base entry points do not use fused multiply-add. The scoped
Clippy allowance preserves coefficient literals and expressions from the source;
the workspace prohibition on unsafe Rust still applies.

Sources:

- Node v26.7.0 `deps/v8/src/base/ieee754.cc`:
  https://raw.githubusercontent.com/nodejs/node/v26.7.0/deps/v8/src/base/ieee754.cc
  SHA256 `badd30a2643ed785dcfbbce42f95c2522ccea3605cd39e2933467688aae1de14`.
- Safe Rust translation scaffold: rust-lang/libm 0.2.8,
  https://static.crates.io/crates/libm/libm-0.2.8.crate .
- The original Sun notices remain in derived sources. V8 and Rust translation
  licenses are reproduced in LICENSE-V8 and LICENSE-RUST-MIT.

V8 adaptations include argument-reduction cancellation tests, polynomial order,
atan2 exponent thresholds, acos rounding order, exp(1), and ECMAScript pow special
cases. Correctly rounded square root and scaling, plus non-critical support
functions, use the workspace-pinned libm crate.

Node's default `--use-std-math-pow` calls host pow. The original VectorFS corpus
therefore differs from legacy V8 pow at a few inputs. The original VectorFS
double-double power kernel uses error-free sums, Dekker products, a centered
atanh logarithm series, and a reduced exponential series without FMA. It handles
ordinary finite inputs with exponent magnitude at most 1048576; special and
extreme inputs use the retained legacy implementation. Subnormal results use
explicit ties-to-even rounding. Matching a corpus does not establish correctly
rounded power for every binary64 input.

Verification:

- The unchanged original 172 Node/V8 vectors match bit for bit.
- 6550 separate edge vectors match an independent portable reference bit for bit,
  excluding NaN payloads. Non-power expected results come from pinned V8 C source
  compiled with contraction disabled. Power expected results use Python decimal
  at 150 digits, exact binary inputs, and explicit power-of-two ties.
- The same broad corpus has 16 one-ulp differences from the default Node build
  on the recording Mac. Its contracted/host arithmetic is not the portable
  reference. Flight fixtures and their previously frozen tolerances are unchanged.

Run `python3 tools/golden-ts/portable-reference.py` to independently rebuild and
verify the checked-in portable expected outputs. The standalone C++ program is
test tooling; the simulator links only safe Rust. `math-edges.ts` records the
separate Node comparison corpus. Neither tool rebaselines flight fixtures.

## Native source-oracle compatibility

The native simulation and geometry helpers select the explicit contractions in
`fdlibm::oracle` for sin, cos, atan and atan2. Each multiply-add is one
correctly rounded `libm::fma`, independent of compiler contraction decisions and
of the platform C runtime; fast-math remains disabled. `libm::fma` uses the FMA
instruction where the CPU has one and a correctly rounded software fallback
elsewhere. `f64::mul_add` is not used: on x86_64 without the FMA target feature
it calls the C runtime's `fma`, and mingw-w64's is not correctly rounded. On
x86_64-pc-windows-gnu a third of random operands came out one ULP off, and the
oracle's trig drifted from Node by one ULP on 17 of 3038 edge vectors. The base entry points and their independent
non-contracted reference tests remain unchanged.

This was necessary after the original takeoff trace exposed a low-speed angle
failure: a one-ulp difference first appeared at tick 9 and grew through tire
contact to an alpha error of 2.576e-6 rad at tick 480, above the frozen 1e-6 limit,
while TAS was 0.001393 m/s. Explicit source contractions resolve the full takeoff
trace without loosening a tolerance or suppressing the low-speed angle.

The independent C reference compiled with contraction enabled matched all 27859
distinct traced transcendental inputs on the recording Mac. The four explicit
trigonometric entry points also match all 3038 applicable edge-corpus inputs
exactly. Both reference modes are retained: the original 6550-vector portable
test and the separate Node-oracle test. This does not claim every transcendental
input is bit-identical to every Node platform build.
