# Shadow Rank 2 Prototype Evidence (2B, 2A, and 2C evaluation)

- **Base commit**: `a84f829` (`origin/main` before `060276b`/`58197f8`, with KBOS determinism fix `5a29f77` landed)
- **Variant 2B branch**: `origin/antigravity/shadow-rank2-proto` @ `70572760c6875c36e5bc9075e244080b916597c3`
  - Commit 1 (`9df51f8`): partition building elements into tall (`0..low_first`) then low (`low_first..water_first`) before bridges, piers and water (zero extra GPU memory; `BuildingPart::first_index` updated). Fine cascades (`texel <= 2.0 m`, `c0`) draw `0..water_first`; medium cascades (`2.0 < texel <= 10.0 m`, `c1`) draw `0..low_first` and skip tiles with `low_first == 0`.
  - Commit 2 (`7057276`): Claude-requested `debug_assert_eq!` verifying `building_spans` contiguously tiles `0..mesh.vertices.len()` before reordering.
  - Threshold: `height >= 20.0 m || (height >= 12.0 m && area_m2 >= BIG_BOX_M2 (5_000 m²))`.
- **Variant 2A reference branch**: `origin/antigravity/shadow-rank2a-ref` @ `ca44d9dbdce48c703a8b663a800589f12cb602d3` (`SHADOW_TEXEL_M = TREE_SHADOW_TEXEL_M = 2.0 m`; buildings cast into `c0` only).
- **Variant 2C (evaluated & REJECTED — NOT committed)**: scratch build of `9df51f8` with `cull_mode: Some(wgpu::Face::Back)` on the building shadow pipeline.
- **Environment**: 2-core Linux x86_64 cloud VM, `llvmpipe (LLVM 20.1.2, 256 bits) (Vulkan, Cpu)`, `--release`, `1600x900`, `--frames 5`, restored runtime cache (`openfreemap` + `terrarium`), KJAC building kit (7/7 models) and `trainer180` loaded. `terrain/detail.ktx2` not present (procedural detail only; identical across all runs).

## 0. KBOS Determinism Confirmation & Threshold Justification

- **KBOS bench determinism on `main a84f829`**: ran KBOS shots 11 and 12 twice independently (`kbos-det-1`, `kbos-det-2`) plus full 12-shot `bench-main`. All three runs are **100% byte-identical** on both `11-kbos-final.png` and `12-kbos-sunset-over-deck.png` (0 changed pixels).
- **KBOS building histogram across all 70 cached z14 tiles** (justifying `2B`'s threshold):
  - In `c1` (`texel ≈ 7.1 m`), `lighting.wgsl:226` lifts receivers by `1.5 * texel ≈ 10.65 m` along their normal, so buildings `< 10 m` tall cannot cast ground shadows onto flat terrain at all.
  - Across KBOS, `< 10 m` houses account for **93.8% of parts** (`107,754` Near / `97,283` Far) and **90.0–90.4% of all building triangles** (`2.10M` Near / `1.44M` Far).
  - Pure `height >= 20 m`: `47,972` Far tris (**-97.0%**), `31/70` tiles active.
  - **`height >= 20 m || (height >= 12 m && area_m2 >= 5_000 m²)`**: adds tall wide landmarks (Logan terminals, convention halls, arenas that clear the receiver lift) for only `+54` parts / `+4.5k` Far tris (`+0.28%`), cutting **96.7%** of KBOS Far `c1` building triangles (`1.59M -> 52.5k`) and **dropping 36/70 tiles** from `c1` completely (0 draw calls, identical `87.0 MiB` GPU memory).

## 1. 12-Shot Bench Suite (`--bench-suite DIR --frames 5`)

All 12/12 shots settled cleanly in all three runs (`main`, `2B`, `2A`).

| Shot | Base TS (ms) | 2B TS (ms, %) | 2A TS (ms, %) | Base All (ms) | 2B All (ms) | 2A All (ms) | 2B PNG (>4 / max) | 2A PNG (>4 / max) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `01-kjac-final` | 476.3 | 481.9 (+1.2%) | 481.1 (+1.0%) | 3194.7 | 3193.2 | 3269.5 | 0 / 1 | 0 / 1 |
| `02-kjac-short-final` | 397.2 | 391.1 (-1.5%) | 414.2 (+4.3%) | 2778.0 | 2898.1 | 2952.9 | 7 / 27 | 7 / 27 |
| `03-kjac-evening` | 578.5 | 547.6 (-5.3%) | 533.2 (-7.8%) | 3280.0 | 3258.2 | 3254.6 | 9 / 10 | 9 / 10 |
| `04-kjac-dusk` | — | — | — | 2665.4 | 2820.6 | 2769.1 | 0 / 1 | 0 / 1 |
| `05-kjac-night` | — | — | — | 2698.4 | 2719.0 | 2805.0 | identical | identical |
| `06-kjac-rain-final` | 469.6 | 466.6 (-0.6%) | 457.4 (-2.6%) | 3266.2 | 3357.3 | 3347.7 | identical | identical |
| `07-kjac-rain-takeoff` | 405.1 | 410.9 (+1.5%) | 398.4 (-1.7%) | 3297.7 | 3461.7 | 3331.0 | identical | identical |
| `08-kjac-apron` | 407.7 | 394.9 (-3.1%) | 488.4 (+19.8%) | 2678.0 | 2630.7 | 3144.5 | identical | identical |
| `09-kjac-cockpit-day` | 444.5 | 455.8 (+2.5%) | 442.9 (-0.4%) | 3235.2 | 3429.3 | 3240.7 | identical | identical |
| `10-kjac-cockpit-night` | — | — | — | 2722.4 | 2812.3 | 2791.5 | identical | identical |
| `11-kbos-final` | 714.1 | 409.2 (-42.7%) | 386.6 (-45.9%) | 4761.7 | 4471.1 | 4454.1 | 293 / 48 | 3463 / 124 |
| `12-kbos-sunset-over-deck` | 462.4 | 278.9 (-39.7%) | 254.1 (-45.0%) | 3612.4 | 3423.8 | 3543.1 | 0 / 1 | 0 / 1 |
| **KBOS Sum (11+12)** | **1176.5** | **688.2 (-41.5%)** | **640.7 (-45.5%)** | **8374.2** | **7894.9** | **7997.1** | — | — |
| **All-9 TS / All-12 Sum** | **4355.3** | **3836.9 (-11.9%)** | **3856.3 (-11.5%)** | **38190.3** | **38475.4** | **38903.6** | — | — |

Key bench observations:
- **`11-kbos-final`**: `2B` cuts terrain shadow by **-42.7% (`714.1 -> 409.2 ms`, `-304.9 ms`)** and all-passes by **-6.1% (`4761.7 -> 4471.1 ms`, `-290.6 ms`)** — delivering **93.1% of `2A`'s shadow savings** (`-304.9 ms` vs `-327.5 ms`, only `22.6 ms` difference) while reducing `>4 LSB` pixel changes by **11.8x** (`293` px, max `48` on two tiny distant suburban specks vs `3,463` px, max `124` across the entire Boston skyline under `2A`).
- **`12-kbos-sunset-over-deck`**: `2B` cuts terrain shadow by **-39.7% (`462.4 -> 278.9 ms`, `-183.5 ms`)** and all-passes by **-5.2% (`3612.4 -> 3423.8 ms`)** with **0 px > 4** (max 1 LSB).
- **KJAC (`01`–`10`)**: `05`–`10` are byte-identical in both `2B` and `2A`. `01` (`0/1`), `02` (`7/27`, single tailplane TAA edge pixel), `03` (`9/10`), and `04` (`0/1`) match identically between `2B` and `2A` (Jackson Hole has no `>= 20 m` buildings; on pre-`060276b` `a84f829`, the tiny 16-px `01` EV shift also carries 1 LSB into `04-kjac-dusk`). Note `2A` had one transient VM jitter spike on `08-kjac-apron` (`+80.7 ms` TS / `+466 ms` all passes).

## 2. Constructed Low-Sun KBOS Views (`k1`–`k4`, 10–12° sun, 3–6 km from downtown)

Captured with `--capture-airport --airport KBOS --view ...` (scratch harness with `SETTLE_LIMIT = 900 s`, `dt = 0` settle, `restart()`, 16 frames at `dt = 0.5`, day only, per-view low sun):
- `k1-boston-west-evening`: `42.3620,-71.0080,258,350,-5`, sun `az=285°, el=10°` (Logan `c0` foreground; Financial District 3.9 km & Back Bay 6.0 km in `c1`, shadows cast ESE across Waterfront/Seaport).
- `k2-boston-morning-backbay`: `42.3700,-71.0120,245,450,-6`, sun `az=115°, el=11°` (Logan `c0`, East Boston dense houses 1.5–2.5 km, Downtown/Back Bay 3.8–6.0 km in `c1`).
- `k3-southie-seaport-low`: `42.3220,-71.0280,330,320,-5`, sun `az=245°, el=12°` (cross-lit South Boston triple-deckers, Seaport/BCEC 3 km, Downtown/Back Bay 4.3 km in `c1`).
- `k4-charlestown-downtown-low`: `42.3900,-71.0450,190,350,-5`, sun `az=260°, el=10°` (cross-lit Charlestown/East Boston, Financial District 3.9 km & Back Bay 5.3 km in `c1`).

Noise floor (`main1` vs `main2`): **4/4 byte-identical (0 changed pixels)**.

| View | Noise (`m1` vs `m2`) | 2B vs `main2` (`>4` / max / any) | 2A vs `main2` (`>4` / max / any) | 2C delta (`2BC` vs `2B`) | 2BC vs `main2` |
| --- | --- | --- | --- | --- | --- |
| `k1-boston-west-evening-day` | identical | 6793 / 63 (236554) | 16725 / 125 (625992) | 10738 / 63 (401355) | 17416 / 63 (577485) |
| `k2-boston-morning-backbay-day` | identical | 43919 / 118 (993321) | 64424 / 164 (1391138) | 13022 / 107 (515553) | 55927 / 118 (1193795) |
| `k3-southie-seaport-low-day` | identical | 15868 / 70 (473727) | 31509 / 158 (1080606) | 12434 / 114 (431157) | 27945 / 114 (779530) |
| `k4-charlestown-downtown-low-day` | identical | 15545 / 93 (507643) | 39292 / 161 (1247012) | 17568 / 111 (564115) | 32676 / 111 (897260) |

### What the `k1`–`k4` crops show
- **2B vs 2A on the Boston skyline**: in every single view (`k1`–`k4`), `2A` wipes out the Downtown, Back Bay, and Seaport tower-on-tower and tower-on-block shadows (`max 125–164/255`), leaving the skyline flat and washed out. Under `2B`, the entire Downtown/Back Bay/Seaport skyline is **pitch black in every 10x diff** (100% preserved). The only changed pixels under `2B` are low residential blocks (`< 20 m`) in East Boston and South Boston (`1.6–2.5 km` out) losing horizontal wall-on-wall shadows onto neighboring low buildings (because vertical walls' `1.5 * texel` normal lift is horizontal, not upward); at 1x `2B` is visually nearly indistinguishable from `main`.
- **Why Variant 2C (back-face culling) is REJECTED**: enabling `cull_mode: Some(wgpu::Face::Back)` on the building shadow pipeline caused **`10,738–17,568 px > 4` (max `114/255`) right in `c0`**:
  - Detached **Peter-Panning shadows** along the shaded walls of Logan Airport terminals (`views/cmp-2c-delta/crops/k1-boston-west-evening-day_peak_crop.png`),
  - **Completely vanished shadows** behind rooftop HVAC plant boxes (`views/cmp-2c-delta/crops/k2-boston-morning-backbay-day_peak_crop.png`) and hundreds of South Boston / Charlestown houses (`k3` and `k4` peak crops).
  - **Root cause**: `pass.rs` uses `DepthBiasState { constant: 4, slope_scale: 3.0 }`. Under a 10° low sun, a flat roof has shadow depth slope `cot(10°) ≈ 5.67`, so `slope_scale = 3.0` pushes the roof's depth **~17 texels (~24 m in `c0`) away from the sun**. With `cull_mode: None`, the shadow-side wall (nearly perpendicular to the sun -> low slope bias) stays in the shadow map and pins the shadow cleanly to the wall foot. Culling back faces removes that pin, detaching terminal shadows and erasing small-building/rooftop-plant shadows entirely.

## 3. Recommendations per Variant

1. **Variant 2B (`origin/antigravity/shadow-rank2-proto` @ `7057276`) — RECOMMENDED**: captures **91–93% of `2A`'s KBOS shadow speedup** (`11-kbos-final` terrain shadow `-42.7%` / `-305 ms`, all-passes `-6.1%`; `12-kbos-sunset-over-deck` `-39.7%` / `-184 ms`), zero extra GPU memory (`87.0 MiB` identical), drops 36/70 tiles from `c1`, and preserves **100% of Boston's Downtown/Back Bay/Seaport skyline and tall landmark shadows**.
2. **Variant 2A (`origin/antigravity/shadow-rank2a-ref` @ `ca44d9d`) — Reference only**: only `22.6 ms` faster than `2B` on `11-kbos-final`, at the cost of wiping out the entire Boston skyline's shadows in `c1` (`3,463` px > 4 / max `124` in `11-kbos-final`, up to `64k` px / max `164` in `k2`). Not recommended over `2B`.
3. **Variant 2C (back-face culling) — REJECTED**: severe `c0` Peter-Panning and vanished rooftop plant / house shadows under low sun due to `slope_scale: 3.0` on grazing roofs. Not committed.
