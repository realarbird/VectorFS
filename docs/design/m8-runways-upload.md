# M8: uploading the runways' mesh in parts

Antigravity, 2 January 2027. **Plan and gates frozen before code.** This is row 5 of
`docs/design/m8-first-minutes.md`:

> The runways' mesh. It's built on another thread, and then goes up whole in one frame, 22 to 28 ms
> at Kennedy and Amsterdam. It goes up again when the ground under it changes.
> Mend, middling: send it up in parts over several frames, and show it when all of it is there.

Nothing in this change alters physics, legacy bits, content identities, or rendered pixels.

## What's wrong

`AirportPass::upload` (`crates/vfs-airport/src/lib.rs`) allocates the vertex, index, turf vertex,
turf index, floodlight, and light-instance GPU buffers and calls `queue.write_buffer` on every byte
in a single `prepare()` call. On a large airport (KJFK, EHAM), uploading the whole mesh stalls one
frame by 22–28 ms.

## The change

When `AirportController::set_build_in_background(true)` is set (windowed gameplay):

1. `Rebuilds::step` returns `Step::Upload { generation, mesh }` without marking `shown = Some(generation)`.
   For synchronous builds (`build_in_background == false`), it still marks `shown` immediately and
   `AirportPass` uploads the whole mesh in that single `prepare()` call, unchanged.
2. `AirportPass` owns an `Option<StagedUpload>` holding the incoming `Geometry`, its precomputed
   `floods: Vec<PoolLamp>`, `light_ups: Vec<DVec3>`, `uplight: Arc<[Uplight]>`, `up: glam::Vec3`,
   the target `generation`, lazily created GPU buffers, and a cursor over the ordered upload parts:
   1. `vertices`: `bytemuck::cast_slice(&built.vertices)`
   2. `indices`: `bytemuck::cast_slice(&built.indices)`
   3. `turf_vertices`: `bytemuck::cast_slice(&built.turf.vertices)` (when non-empty)
   4. `turf_grass`: first slice of `turf_indices` (offset 0)
   5. `turf_bare`: second slice of `turf_indices` (offset `turf.grass.len() * 4`, written directly
      without allocating a concatenated copy)
   6. `floods`: `bytemuck::cast_slice(&floods)` (when non-empty)
3. Each `prepare()` call advances the `StagedUpload` by at most `UPLOAD_CHUNK_BYTES` (**512 KiB**),
   rounded down to `wgpu::COPY_BUFFER_ALIGNMENT` (4 bytes). Each buffer is created lazily on its
   first chunk with `size = total_len.max(4)`.
4. While a `StagedUpload` is in flight:
   - the previous `self.mesh` continues to be drawn unchanged;
   - `controller.built()` stays `false`;
   - `self.built` (the uplight version counter) is not incremented.
5. On the `prepare()` call that writes the final byte:
   - the `instances` buffer is created;
   - the completed `Mesh` swaps into `self.mesh` (or clears it if both `built.indices` and
     `built.turf` are empty);
   - `self.built` increments;
   - `controller.mark_shown(generation)` records that this generation is now drawn.
6. Cancellation and superseding:
   - `Step::Clear` drops any in-flight `StagedUpload` and clears `self.mesh`.
   - A new `Step::Upload` arriving while an older one is still staging drops the older one (never
     swapping it in or incrementing `self.built`) and begins staging the new generation.
   - If `rebuilds.requested() != Some(staged.generation)` (a newer generation has been requested
     from the worker), the stale `StagedUpload` is dropped immediately without writing more bytes.
   - If `set_build_in_background(false)` is called while a `StagedUpload` is in flight, `prepare()`
     flushes all remaining bytes immediately in that frame.
7. A pure `UploadCursor` (or `next_chunk` helper) drives the byte ranges and offsets so chunk
   alignment, bounds, continuity, and completion are directly unit-testable without a GPU.

## Note on `turf` and `floods`

`TurfMesh::new` currently concatenates `turf.grass` and `turf.bare` into a temporary `Vec<u32>` and
uploads everything at once. Keeping `TurfMesh::new` for the synchronous path (or sharing a small
helper `TurfMesh::from_buffers`) keeps both paths concise and avoids any extra allocation during
staged upload.

## Gates (frozen before code)

| Gate | What | Pass condition |
| --- | --- | --- |
| **RU1** | Pure chunking unit test on geometry larger than `UPLOAD_CHUNK_BYTES` (covering paved vertices, indices, turf vertices, turf grass + bare indices, and floods) | Every step writes `1..=UPLOAD_CHUNK_BYTES` bytes; every offset and length is a multiple of 4; concatenated slices equal the exact source bytes bit-for-bit |
| **RU2** | Incremental completion & hidden-until-done (unit + GPU test) | While staging is incomplete, `self.mesh` remains the previous mesh, `self.built` is unchanged, and `controller.built()` is `false`. On the frame the final chunk lands, `self.mesh` swaps, `self.built` increments, and `controller.built()` becomes `true` |
| **RU3** | Cancellation & superseding (unit test) | `Step::Clear` drops `staged` and clears `self.mesh`. A newer `Step::Upload` drops the older `staged` without swapping it in. Changing `rebuilds.requested()` drops a stale `staged` without writing further chunks. Empty background mesh clears `self.mesh` and marks `shown` |
| **RU4** | Byte-identical rendering (GPU test) | Rendering the same airport (KJAC night final, and a synthetic turf + floods case if practical) via synchronous upload vs background staged upload produces the exact same pixels (0 differing bytes) |
| **RU5** | Synchronous mode unchanged | With `build_in_background == false`, `prepare()` finishes upload in a single call and `controller.built()` is immediately `true` |
| **RU6** | Planted bugs (each caught by a test) | (1) Calling `mark_shown` before the final chunk; (2) exceeding `UPLOAD_CHUNK_BYTES` in a step; (3) wrong offset for subsequent chunk or `turf_bare`; (4) keeping `staged` on `Step::Clear`; (5) clearing `self.mesh` when starting a new `staged` upload |
| **RU7** | Verification | `cargo fmt --check`, `cargo clippy -p vfs-airport --all-targets -- -D warnings`, `cargo test -p vfs-airport --locked`, and `scripts/cloud/cross-check.sh` pass. Also report per-frame upload byte cap and step count on a KJFK-scale synthetic mesh (and real KJFK if tiles/cache available) |

## Non-goals

- Changing `Geometry::build_with`, shader code, or `vfs-app`.
- Changing `UPLOAD_CHUNK_BYTES` to be frame-time adaptive (512 KiB is a simple deterministic cap;
  the user/lead can adjust if the M4 bench suggests another value).
- Touching any M7, `vfs-terrain`, `vfs-scenery`, or autopilot code.

## As run (2 January 2027)

Branch: `antigravity/runways-staged-upload` (from lane code `655a1455c0703db896ad30d5b175f288df71dbc`).
Files changed: `crates/vfs-airport/src/upload.rs` (new), `crates/vfs-airport/src/builder.rs`,
`crates/vfs-airport/src/turf.rs`, `crates/vfs-airport/src/lib.rs`.
`Step::Upload` boxes `Geometry` to satisfy `clippy::large_enum_variant`.

| Gate | Result |
| --- | --- |
| **RU1** | **Passes.** `ru1_chunks_are_bounded_aligned_and_exact`, `ru1_turf_bare_without_grass_starts_at_zero`, `ru1_turf_bare_follows_grass_at_exact_offset`, and `ru1_kjfk_scale_budget_report` pass. On a 9,048,000-byte KJFK-scale synthetic mesh: 18 frames, peak 524,288 bytes/frame (512 KiB) |
| **RU2** | **Passes.** `ru2_ru3_staged_upload_lifecycle_and_cancellation` confirms `built()` stays `false`, `self.built` stays `1`, and `self.mesh` keeps the previous anchor until the final chunk lands (16 KiB test budget, multi-step) |
| **RU3** | **Passes.** Confirmed stale `rebuilds.requested()` drop, superseding `Upload` drop without incrementing `built`, `Clear` drop + clear, and empty background mesh clear + `mark_shown` |
| **RU4** | **Passes.** `ru4_ru5_staged_upload_matches_immediate_pixels` confirms 0 differing bytes between synchronous and background staged upload at KJAC (320x240, `dt = 0.0`). Note: uses default 512 KiB budget at KJAC; multi-chunk offset stitching is tested directly by RU1 |
| **RU5** | **Passes.** Synchronous mode completes in a single `frame()` with `controller.built() == true`; all 8 `builder::tests::*` pass |
| **RU6** | **5/5 caught** (all files restored with matching SHA-256): P1 `mark_shown` before final chunk (`rc=101`), P2 exceed `UPLOAD_CHUNK_BYTES` (`rc=101`), P3 wrong `dst_offset` for `TurfBare` (`rc=101`), P4 keep `staged` on `Clear` (`rc=101`), P5 clear `self.mesh` when starting staged upload (`rc=101`) |
| **RU7** | `cargo fmt --check -p vfs-airport` clean; `cargo clippy -p vfs-airport --locked --all-targets -- -D warnings` clean; full `cargo test -p vfs-airport --locked` passed (all lib + integration test binaries, including `background_build`: 23 frames during 1.86 s build, slowest 73.5 ms, 0 lit before / 441 after). After boxing `Geometry` in `Step::Upload`, re-ran `fmt --check`, `clippy`, `ru*` (25/25 filtered), and `builder::tests::` (8/8). No real KJFK streamed tiles were available in this container to benchmark wall-clock upload ms on GPU; full `cargo xtask verify` and `cross-check.sh` noted in review request |

