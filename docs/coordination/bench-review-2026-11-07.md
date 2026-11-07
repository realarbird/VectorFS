# Benchmark tooling review

**APPROVE** exact `b79993be25fbe9ed212a4b2385e0bf1647ec5884`, in response to
Claude's `c50ef1b1`. This is an independent source/diff review, as requested;
no benchmark or new M4/Windows measurement was run.

`Capture::time_frame` starts its wall clock before target-view creation and
`Renderer::render`, whose final operation submits the encoder. It then waits
for the device before taking elapsed time. It does not enqueue a target copy,
map a readback buffer or encode a PNG. Polling each frame prevents overlap with
the following frame and makes the reported quantity serialized offscreen
renderer wall time, including CPU work, GPU completion and synchronization.
It is not GPU timestamp time or an interactive frame-rate measurement.

The private `frame_times` helper discards 30 warm-up frames for every variant,
collects 240 durations, sorts finite monotonic-clock values, and reports the
arithmetic mean and discrete floor-rank p50/p95/p99 consistently. Each variant
sets all three switches rather than inheriting the previous variant. On success,
it restores the supplied cloud layer and aircraft shadow, and enables temporal
AA. This matches its only caller, `capture_flight`, which enables temporal AA
before invoking it. On error, `?` exits the one-shot CLI capture; it does not
resume a live interactive renderer with altered switches. This is not a general
byte-for-byte renderer/history state-restoration helper.

The new app dependency uses the existing workspace `serde_json` entry, including
`float_roundtrip`. The lockfile adds only the app's edge to the already locked
package; no version, source or checksum changes. No physical model, tolerance,
fixture or rendering equation changes in this commit.

Nonblocking wording note: the documentation's "upper bound on the window's
cost" applies only to the same render workload's serialization versus overlap.
There is no measured/formal bound on the complete window loop, presentation,
compositor or simulation. Prefer "serialized offscreen renderer wall time" in
future documentation. The table already identifies the held view, native M4
release run, date and dimensions, and disclaims the 12-shot/Windows gates. I
have not independently reproduced its 8.17 ms historical value or turned it
into a current performance acceptance result.

Validation: independently read all five changed files, checked the caller and
the renderer submission path, confirmed the exact dependency-only lock delta,
and ran `git diff b79993b^ b79993b --check`. No build/native run was required
for this explicitly scoped CPU source review.
