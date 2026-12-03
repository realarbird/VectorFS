# Shadow Rank 3 Prototype Evidence (3a, 3b, and `CASTER_SPLIT_TEXELS=64`)

- **Prototype branch**: `origin/antigravity/shadow-rank3-proto`
- **Base commit**: `513517822e409e0a9e34ec4613a6e6e5c8c4f980` (`origin/main` with Rank 1 landed)
- **Variant 3a commit**: `3e311034d91dd22097f0c8e95f5850d0dd0ce052` (strided 16x16 index buffer for non-receiver extras + Rank 1 fall-through only; all receivers stay full 32x32)
- **Variant 3b commit**: `e7c75615c5198aa6bbaac812ab366cea31cb5a7e` (3a + strided 16x16 for c1/c2 drawn receivers; c0 receivers stay full 32x32)
- **Comparison (`split64`)**: uncommitted scratch build of `5135178` with `CASTER_SPLIT_TEXELS = 64.0` (full 32x32 everywhere)
- **Environment**: 2-core Linux x86_64 cloud VM, `llvmpipe (LLVM 20.1.2, 256 bits) (Vulkan, Cpu)`, `--release`, `1600x900`, `--frames 5`, restored runtime cache (`openfreemap` + `terrarium`), KJAC building kit (7/7 models) and `trainer180` loaded. `terrain/detail.ktx2` not present (procedural detail only; identical across all runs).

## 1. 12-Shot Bench Suite (`--bench-suite DIR --frames 5`)

- All 12 shots settled cleanly in all four runs (`base`, `3a`, `3b`, `split64`).
- **Variant 3a PNGs**: **12 / 12 byte-identical** to `5135178` (including KBOS 11 and 12).
- **`split64` PNGs**: **12 / 12 byte-identical** to `5135178` (including KBOS 11 and 12).
- **Variant 3b PNGs**: 3/12 byte-identical (`05`, `06`, `07`), 4/12 have 0 px > 4 LSB (`04`, `10`, `11`, `12`; the 1-LSB global shifts in `04-kjac-dusk` and `10-kjac-cockpit-night` come from auto-exposure carryover across shots since `Renderer::restart()` keeps `exposure.initialised`), and 5 sunlit KJAC shots have 3–111 px > 4 LSB (max terrain diff 13/255 on distant foothills in `03-kjac-evening`; max 22/255 on a single tailplane silhouette pixel in `02` / 16/255 on A-pillar edge in `09` from tiny EV/TAA shifts).

| Shot | Base TS (ms) | 3a TS (ms, %) | 3b TS (ms, %) | split64 TS (ms, %) | Base All (ms) | 3a All (ms) | 3b All (ms) | split64 All (ms) | 3b PNG (>4 LSB / max) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `01-kjac-final` | 502.8 | 462.8 (-7.9%) | 337.0 (-33.0%) | 485.6 (-3.4%) | 3199.8 | 3199.3 | 2999.8 | 3162.2 | 4 / 11 |
| `02-kjac-short-final` | 415.7 | 417.9 (+0.5%) | 268.9 (-35.3%) | 388.2 (-6.6%) | 2913.5 | 3106.0 | 2754.9 | 2780.0 | 11 / 22 |
| `03-kjac-evening` | 563.0 | 535.1 (-4.9%) | 386.8 (-31.3%) | 571.5 (+1.5%) | 3296.2 | 3258.8 | 3010.6 | 3345.5 | 111 / 13 |
| `04-kjac-dusk` | — | — | — | — | 2752.3 | 2868.1 | 2728.1 | 2680.3 | 0 / 1 |
| `05-kjac-night` | — | — | — | — | 2652.2 | 2667.8 | 2663.5 | 2714.6 | identical |
| `06-kjac-rain-final` | 491.8 | 458.0 (-6.9%) | 342.4 (-30.4%) | 474.7 (-3.5%) | 3392.3 | 3309.2 | 3177.8 | 3291.9 | identical |
| `07-kjac-rain-takeoff` | 403.2 | 367.7 (-8.8%) | 254.5 (-36.9%) | 387.7 (-3.9%) | 3280.2 | 3212.2 | 3169.1 | 3249.3 | identical |
| `08-kjac-apron` | 409.5 | 364.0 (-11.1%) | 258.4 (-36.9%) | 405.0 (-1.1%) | 2581.7 | 2567.2 | 2508.3 | 2635.4 | 3 / 6 |
| `09-kjac-cockpit-day` | 485.3 | 424.5 (-12.5%) | 323.7 (-33.3%) | 504.2 (+3.9%) | 3295.7 | 3178.7 | 3068.1 | 3319.2 | 41 / 16 |
| `10-kjac-cockpit-night` | — | — | — | — | 2682.8 | 2690.5 | 2758.6 | 2720.0 | 0 / 1 |
| `11-kbos-final` | 637.4 | 618.0 (-3.0%) | 522.5 (-18.0%) | 632.5 (-0.8%) | 4606.8 | 4599.2 | 4603.6 | 4577.1 | 0 / 2 |
| `12-kbos-sunset-over-deck` | 464.1 | 424.5 (-8.5%) | 333.5 (-28.1%) | 445.9 (-3.9%) | 3544.4 | 3566.7 | 3476.9 | 3513.2 | 0 / 1 |
| **Sum** | **4372.8** | **4072.6 (-6.9%)** | **3027.9 (-30.8%)** | **4295.4 (-1.8%)** | **38197.9** | **38223.8 (+0.1%)** | **36919.4 (-3.3%)** | **37988.6 (-0.5%)** | — |

## 2. Constructed Low-Sun Worst Cases (`--capture-terrain`, `w1`–`w8`)

Exact recipe from `docs/cloud/handoffs/claude-handoff-2026-12-02.md` (`SETTLE_LIMIT = 900s`, settle with `dt = 0.0`, then `dt = 0.5`, `restart()`, 16 frames). Baseline binary run twice (`before1`, `before2`) on warm `VFS_CACHE`; **all 8/8 scenes are 100% byte-identical between `before1` and `before2` (zero noise floor)**.

Added three lit-slope worst cases targeting `3b` receiver-vs-caster self-shadowing:
- `w6-teton-front-morning-c1` `(43.7450, -110.7200, 2300, 270/+8, 98/6)`: steep east face of Grand Teton & Teewinot 2.8–6.6 km out (`c1`), morning sun 6° up.
- `w7-gros-ventre-evening-c1` `(43.5350, -110.6400, 2350, 75/+5, 255/5)`: rugged west slopes of Gros Ventre / Curtis Canyon 2.5–6 km out (`c1`), evening sun 5° up.
- `w8-teton-front-morning-c2` `(43.6900, -110.6200, 2300, 285/+2, 98/6)`: Teton front & Mount Moran 9–15 km out (`c2`), morning sun 6° up.

| Scene | Noise (`b1` vs `b2`) | 3a (`>4 LSB` / max / any) | 3b (`>4 LSB` / max / any) | `split64` (`>4 LSB` / max / any) |
| --- | --- | --- | --- | --- |
| `w1-blacktail-north` | identical | 555 / 53 (36598) | 4677 / 71 (149306) | identical |
| `w2-blacktail-east` | identical | identical | 1 / 5 (2582) | identical |
| `w3-gros-ventre-north` | identical | 29632 / 152 (1306337) | 31100 / 152 (1311788) | 25967 / 152 (1284850) |
| `w4-teton-crest-c2` | identical | 9498 / 163 (501048) | 23896 / 163 (817241) | identical |
| `w5-teton-crest-c1` | identical | 3079 / 153 (80776) | 27887 / 153 (638111) | identical |
| `w6-teton-front-morning-c1` | identical | identical | 5486 / 132 (223102) | identical |
| `w7-gros-ventre-evening-c1` | identical | 0 / 1 (11) | 334 / 33 (13074) | identical |
| `w8-teton-front-morning-c2` | identical | 6833 / 54 (185341) | 8504 / 54 (217893) | 400 / 17 (3630) |

## 3. Analysis & Key Findings

### Why 3a (`-6.9%`) beats `split64` (`-1.8%`) on triangles while `split64` beats 3a on draw calls & worst-case fidelity
- `select_casters` produces two distinct kinds of `extras`: (a) **floor extras** in open unseen ground stopped by `spacing / texel <= CASTER_SPLIT_TEXELS` (at 43.6° N: z15/z12/z10 under 32 vs z14/z11/z9 under 64), and (b) **ancestor-forced fringe siblings** beside/behind camera-drawn nodes (z13–z18), forced by `ancestors.contains(&key)`.
- On **floor extras**, `split64` emits the same triangle density at **1/4 the draw calls** and **1/4 the caster mesh builds** (better for Apple M4's tiler).
- On **ancestor-forced fringe siblings**, `split64` does **nothing** (they are already finer than 64 texels/cell), whereas **3a** cuts every fringe sibling from 2,048 to 512 triangles. That is why 3a saves `-11.1%` on `08-kjac-apron` and `-12.5%` on `09-kjac-cockpit-day` where `split64` saves `-1.1%` and `+3.9%` (noise), and why `split64` kept **6/8** worst cases (`w1, w2, w4, w5, w6, w7`) byte-identical while 3a shifted unseen fringe-ridge shadow edges in `w1, w4, w5, w8`.
- No T-junction light leaks along c0 node boundaries were observed in `w1`–`w8` under 3a; every 3a diff in `w1, w3, w4, w5, w8` is a smooth cast-shadow silhouette edge shift from an unseen ridge.

### Variant 3b self-shadowing & light leaks on steep lit slopes
- **Performance**: **-30.8% terrain shadow** (`4,372.8 -> 3,027.9 ms`), **-3.35% all passes** (`38,197.9 -> 36,919.4 ms`, up to `-8.7%` on `03-kjac-evening`).
- **Bench suite**: visually indistinguishable at 1x (max terrain diff 111 px > 4 / max 13 on distant foothills in `03-kjac-evening`).
- **Torture tests (`w6`–`w8`, `w1`, `w4`, `w5`)**: breaking `receiver == caster` in c1/c2 produces real, localized geometric artifacts on steep sunlit ridges under a 5–6° sun:
  - `w6-teton-front-morning-c1` (`5,486` px > 4, max `132/255`, vs `0` on 3a): localized dark self-shadow blotches and light leaks in steep rocky couloirs.
  - `w8-teton-front-morning-c2` (`8,504` px > 4, max `54/255`): faint horizontal zebra/rib self-shadowing bands across the sunlit upper faces of Mount Moran.
  - `w7-gros-ventre-evening-c1` (`334` px > 4, max `33/255`, vs `0` > 4 on 3a): one small localized ridge patch.

## 4. Recommendations per Variant

1. **Variant 3a (`3e31103`)**: **Safe, zero-artifact option** (12/12 bench PNGs byte-identical, zero self-shadowing acne, zero T-junction leaks, `-6.9%` terrain shadow on llvmpipe). Because it does not reduce draw count on floor extras, M4 profiling should confirm whether `-6.9%` on llvmpipe translates well on M4's tiler vs `split64`.
2. **`split64` (`CASTER_SPLIT_TEXELS = 64`)**: **Lowest-risk / lowest-code alternative** (1-line change, 12/12 bench identical, 6/8 worst cases identical, 4x fewer floor-extra draws & builds for M4), but only `-1.8%` terrain shadow on triangle-bound llvmpipe.
3. **Variant 3b (`e7c7561`)**: **Biggest win (`-30.8%` terrain shadow, `-3.35%` all passes) with a clear user look decision.** Do not land without user sign-off on the `w6`/`w8` crops (`worst-cases/cmp-w-3b/crops/w6-teton-front-morning-c1_peak_crop.png` and `w8-teton-front-morning-c2_peak_crop.png`). If the user accepts localized steep-mountain couloir/zebra shifts under a 5–6° sun in exchange for ~31% faster terrain shadows (updating `select_casters`' receiver==caster doc comment to document c1/c2), 3b delivers 4.5x the speedup of 3a; otherwise keep 3a (or `split64`).
