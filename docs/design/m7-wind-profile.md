# M7 Slice 3 Step 1: Wind Profile, Realization & Frozen Gates 2–3

Antigravity, 9 December 2026. Implements Step 1 of `docs/design/m7-atmospheric-disturbances.md`
(approved in bus `b5923e58`) and freezes the exact mathematical realization and Gate 2 / Gate 3
bounds **before** Step 2's filter code is written.

Independent verifier: `docs/design/m7-wind-reference.py` (Python standard library only).
Frozen constants & provenance: `docs/design/m7-wind-profile.rs`.

## 1. Shared Data Contract (`vfs-core`)

`crates/vfs-core/src/flight_model.rs` adds optional, fail-closed `wind` payloads:

- `FlightModelDefinition.wind: Option<WindDisturbanceDefinition>` (`dryden`, optional `ridge`,
  optional `thermals`)
- `FlightModelState.wind: Option<WindDisturbanceState>` (the 8 Dryden filter states `u_state`,
  `v_state[2]`, `w_state[2]`, `p_state`, `q_state`, `r_state`, the stateless `noise_counter: u64`,
  and optional `thermal_anchor: Option<[f64; 2]>`)
- `FlightModelFrame.wind: Option<WindDisturbanceFrame>` (derived observation only; advances no
  physics)

All new structs carry `#[serde(rename_all = "camelCase", deny_unknown_fields)]` and omit
themselves when `None` (`skip_serializing_if = "Option::is_none"`), keeping all legacy and
ground-only JSON encodings byte-identical. In Step 1, no wind evaluator exists: both the legacy
guard (`validation::checked_flight_model`) and the ground adapter (`ground::live::checked_installation`,
`ground::live::checked_memory`) refuse any aircraft or state carrying a `wind` payload.

## 2. Provenance of Constants & High-Altitude Exceedance Table

### 2.1 Published MIL-F-8785C Constants

Checked against MIL-F-8785C (1980) Section 3.7.2, MathWorks R2026b Aerospace Blockset Dryden
Wind Turbulence Model (Continuous, MIL-F-8785C), and Madden (NASA LaRC, AIAA 2018-1159 /
NTRS `20190000875`, Eqs. 1–3, 6–10):

- Exact unit conversions: `1 ft = 0.3048 m`, `1 kt = 1852 / 3600 m/s = 0.5144444444444445 m/s`.
- Reference wingspan: Trainer 180 `b = 11.0 m` (`crates/vfs-sim/src/aircraft.rs`).
- Low altitude (`h <= 1,000 ft`, clamped below `10 ft` to `10 ft`):
  - `L_w = h` (ft), `L_u = L_v = h / (0.177 + 0.000823 h)^1.2` (ft)
  - `sigma_w = 0.1 W20`, `sigma_u = sigma_v = sigma_w / (0.177 + 0.000823 h)^0.4`
- Medium/high altitude (`h >= 2,000 ft`):
  - `L_u = L_v = L_w = 1,750 ft = 533.4 m`
  - `sigma_u = sigma_v = sigma_w = sigma_high(h, severity)` from Figure 7 below.
- Transition band (`1,000 < h < 2,000 ft`): linear interpolation of `L_u, L_v, L_w, sigma_u,
  sigma_v, sigma_w` between the low-altitude values at `1,000 ft` and the high-altitude values
  at `2,000 ft` (single 8-state filter bank, continuous across the band).
- Severity mapping:
  - `W20 = max(45 kt * clamp(turbulence, 0, 1), 1.73 * max(0, gust - wind_speed))`
  - Effective severity `s_eff = clamp(W20 / (45 kt), 0, 1)`, so `turbulence = 0` gives `0`,
    `1/3` gives Light (`15 kt`, `P = 10^-2`), `2/3` gives Moderate (`30 kt`, `P = 10^-3`), and
    `1.0` gives Severe (`45 kt`, `P = 10^-5`), piecewise-linear between those four knots.

### 2.2 MIL-F-8785C Figure 7 High-Altitude Exceedance Chart (p. 49)

Digitized from MIL-F-8785C Figure 7 via the public JSBSim `FGWinds.cpp` reference table (curves
3, 4, and 6 corresponding to exceedance probabilities `10^-2` Light, `10^-3` Moderate, and
`10^-5` Severe). Chart-reading uncertainty from the log-scale figure is approximately `+-0.2 ft/s`
(`+-0.06 m/s`). Altitudes below `500 ft` or above `80,000 ft` clamp to the table endpoints;
between rows, values interpolate linearly in altitude. (In normal operation this table is only
queried at `h >= 2,000 ft`, where rows `1,750 ft` and `3,750 ft` bracket `2,000 ft` and `3,000 ft`.)

| Altitude (ft) | Altitude (m) | Light `10^-2` (ft/s) | Light (m/s) | Moderate `10^-3` (ft/s) | Moderate (m/s) | Severe `10^-5` (ft/s) | Severe (m/s) |
|--------------:|-------------:|---------------------:|------------:|------------------------:|---------------:|----------------------:|-------------:|
| 500 | 152.40 | 6.6 | 2.01168 | 8.6 | 2.62128 | 15.6 | 4.75488 |
| 1,750 | 533.40 | 6.9 | 2.10312 | 9.6 | 2.92608 | 17.6 | 5.36448 |
| 3,750 | 1,143.00 | 7.4 | 2.25552 | 10.6 | 3.23088 | 23.0 | 7.01040 |
| 7,500 | 2,286.00 | 6.7 | 2.04216 | 10.1 | 3.07848 | 23.6 | 7.19328 |
| 15,000 | 4,572.00 | 4.6 | 1.40208 | 8.0 | 2.43840 | 22.1 | 6.73608 |
| 25,000 | 7,620.00 | 2.7 | 0.82296 | 6.6 | 2.01168 | 20.0 | 6.09600 |
| 35,000 | 10,668.00 | 0.4 | 0.12192 | 5.0 | 1.52400 | 16.0 | 4.87680 |
| 45,000 | 13,716.00 | 0.0 | 0.00000 | 4.2 | 1.28016 | 15.1 | 4.60248 |
| 55,000 | 16,764.00 | 0.0 | 0.00000 | 2.7 | 0.82296 | 12.1 | 3.68808 |
| 65,000 | 19,812.00 | 0.0 | 0.00000 | 0.0 | 0.00000 | 7.9 | 2.40792 |
| 75,000 | 22,860.00 | 0.0 | 0.00000 | 0.0 | 0.00000 | 6.2 | 1.88976 |
| 80,000 | 24,384.00 | 0.0 | 0.00000 | 0.0 | 0.00000 | 5.1 | 1.55448 |

### 2.3 Authored Engineering Constants

- Convection floor: `V_min = 5.0 m/s` (checked in Gate 3 at `V = 5 m/s` and Gate 6 on the ground).
- METAR gust ratio: `1.73` (`sigma_u(20 ft) = 0.193 W20 ~= 0.334 * spread`, placing the reported
  gust at approximately 3 sigma).
- Ridge lift (`min_wind_fade_start = 0.25 m/s`, `end = 0.5 m/s`, baselines `[125, 250, 500] m`,
  `s_max = 0.5`, `H = 300 m`, cap `6 m/s`) and thermals (`2.5 km` cells, `20 min` lifetime,
  `3 min` fades, `10..50 deg` solar elevation, `0.3` overcast factor, `4 m/s` cap, `500..3000 m`
  mixing depth): verbatim from `docs/design/m7-atmospheric-disturbances.md`.

## 3. Continuous Forming Filters & Verified Normalization

All six one-sided PSDs $\Phi(\omega)$ are in $\text{rad/s}$ ($\sigma^2 = \int_0^\infty \Phi(\omega)\,d\omega$)
and satisfy $|H(j\omega)|^2 = \Phi(\omega)$ when driven by white noise of unit one-sided PSD in
$\text{rad/s}$ (discrete variance $\nu = \pi / \Delta t$):

1. $H_u(s) = \sigma_u \sqrt{\dfrac{2 L_u}{\pi V}} \cdot \dfrac{1}{1 + \tau_u s}$, $\tau_u = L_u / V$.
2. $H_v(s) = \sigma_v \sqrt{\dfrac{L_v}{\pi V}} \cdot \dfrac{1 + \sqrt{3}\,\tau_v s}{(1 + \tau_v s)^2}$, $\tau_v = L_v / V$.
3. $H_w(s) = \sigma_w \sqrt{\dfrac{L_w}{\pi V}} \cdot \dfrac{1 + \sqrt{3}\,\tau_w s}{(1 + \tau_w s)^2}$, $\tau_w = L_w / V$.
4. $H_p(s) = \sigma_w \sqrt{\dfrac{0.8}{V}} \cdot \dfrac{(\pi / (4 b))^{1/6}}{L_w^{1/3}\,(1 + \tau_p s)}$, $\tau_p = \dfrac{4 b}{\pi V}$.
   Verified against both MIL-F-8785C / MathWorks and Madden (NASA, 2018) Eqs. 6 & 10:
   $|H_p(j\omega)|^2 = \dfrac{0.8\,\sigma_w^2}{V L_w}\left(\dfrac{\pi L_w}{4 b}\right)^{1/3} \dfrac{1}{1 + (\tau_p \omega)^2} = \Phi_{p_g}(\omega)$,
   with exact analytic variance $\sigma_p^2 = \dfrac{0.4 \pi \sigma_w^2}{L_w^2}\left(\dfrac{\pi L_w}{4 b}\right)^{4/3}$.
5. $H_q(s) = +\dfrac{s / V}{1 + \tau_q s}\,H_w(s)$, $\tau_q = \dfrac{4 b}{\pi V}$ (`+q` sign from
   Taylor frozen turbulence $J_{zx} = q_g = \partial w_g / \partial x = +(1/V)\dot{w}_g$).
6. $H_r(s) = -\dfrac{s / V}{1 + \tau_r s}\,H_v(s)$, $\tau_r = \dfrac{3 b}{\pi V}$ (`-r` sign from
   $J_{yx} = -r_g = \partial v_g / \partial x = +(1/V)\dot{v}_g$).

Exact cross-covariance identities (verified in both continuous and discrete Tustin time to `< 1e-12`
in `m7-wind-reference.py`):
$$\operatorname{Cov}(q_g, w_g) = +\frac{4 b}{\pi}\,\sigma_q^2, \qquad \operatorname{Cov}(r_g, v_g) = -\frac{3 b}{\pi}\,\sigma_r^2.$$

## 4. Exact 8-State Bilinear (Tustin) Realization in Output Units

At fixed tick $\Delta t = 1/120\text{ s}$ with tick parameters frozen at tick start, every channel
is realized as a continuous state-space system $(A, B, C, D)$ whose states carry output units
(`m/s` for `u, v, w`, `rad/s` for `p, q, r`) and discretized by exact bilinear substitution
$s = \frac{2}{\Delta t}\frac{z - 1}{z + 1}$.

For any $(A, B, C, D)$, with $M = (I - \frac{\Delta t}{2} A)^{-1}$ and $A_d = 2 M - I$, the exact
unit-preserving discrete realization is:
$$x_k = q_k + \left(\tfrac{\Delta t}{2} M B\right) u_k, \qquad y_k = C x_k + D u_k, \qquad q_{k+1} = A_d q_k + (\Delta t\,M^2 B)\,u_k.$$

1. **First-order channels (`u`, `p`)**, 1 state each (`q_u` in m/s, `q_p` in rad/s):
   With $\gamma = \Delta t / (2\tau)$, $\alpha = 1/(1 + \gamma)$, $d_d = K \gamma \alpha$,
   $a_d = (1 - \gamma)\alpha$, $b_d = 2 d_d \alpha$:
   $$y_k = q_k + d_d \eta_k, \qquad q_{k+1} = a_d q_k + b_d \eta_k.$$

2. **Second-order channels (`v`, `w`)**, 2 states each (`q_1, q_2` both in m/s):
   Continuous partial-fraction cascade:
   $$A = \frac{1}{\tau}\begin{pmatrix}-1 & 0 \\ 1 - \sqrt{3} & -1\end{pmatrix}, \quad B = \frac{K}{\tau}\begin{pmatrix}1 \\ \sqrt{3}\end{pmatrix}, \quad C = \begin{pmatrix}0 & 1\end{pmatrix}, \quad D = 0.$$
   With $\gamma = \Delta t / (2\tau)$, $\alpha = 1/(1 + \gamma)$, $m_{21} = \gamma(1 - \sqrt{3})\alpha^2$:
   $$M = \begin{pmatrix}\alpha & 0 \\ m_{21} & \alpha\end{pmatrix}, \quad A_d = \begin{pmatrix}(1-\gamma)\alpha & 0 \\ 2 m_{21} & (1-\gamma)\alpha\end{pmatrix},$$
   $$d_x = M \begin{pmatrix}\gamma K \\ \sqrt{3}\,\gamma K\end{pmatrix}, \quad b_d = 2 M d_x, \quad y_k = q_{2,k} + d_{x,2}\,\eta_k, \quad q_{k+1} = A_d q_k + b_d \eta_k.$$
   Because $C = [0, 1]$ is constant, parameter changes between ticks never step-jump `v_g` or `w_g`.

3. **Rotary gradient cascades (`q` from `w_g`, `r` from `v_g`)**, 1 state each (`s_q`, `s_r` in rad/s):
   Because bilinear substitution is a homomorphism on series cascades, cascading `Tustin(G_q)`
   after `Tustin(H_w)` produces the exact rational transfer function $H_q\!\left(\frac{2}{\Delta t}\frac{z-1}{z+1}\right)$.
   With $k_b = \pi/(4b)$, $\text{sign}=+1$ for `q` and $k_b = \pi/(3b)$, $\text{sign}=-1$ for `r`,
   $\gamma = \Delta t / (2\tau_{\text{span}})$, $\alpha = 1/(1+\gamma)$:
   $$c_w = k_b \alpha, \quad a_s = (1 - \gamma)\alpha, \quad b_w = 2 \gamma k_b \alpha^2,$$
   $$y_k = \text{sign}\cdot(c_w\,\text{in}_k - s_k), \qquad s_{k+1} = a_s s_k + b_w\,\text{in}_k.$$
   When `turbulence = 0` and `gust <= wind_speed`, all gains $K = 0$, so from zero states every
   output and every next state is exact IEEE-754 `0.0` (with zero sign normalized to `+0.0`).

## 5. Deterministic Counter-Based Noise Specification

- **Mixer**: SplitMix64 (Steele, Lea & Flood, OOPSLA 2014):
  - `splitmix64(x)`:
    - `x = x.wrapping_add(0x9E37_79B9_7F4A_7C15)`
    - `x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9)`
    - `x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB)`
    - `x ^ (x >> 31)`
  - Domain tag: `WIND_NOISE_DOMAIN = 0x5646_535F_5749_4E44` (`"VFS_WIND"` in ASCII).
  - Chained hash: `hash_u64(seed, counter, index) = splitmix64(splitmix64(splitmix64(seed ^ WIND_NOISE_DOMAIN) ^ counter) ^ index)`.
- **Uniform conversion (exact IEEE-754, zero rounding)**:
  - `u1(bits) = ((bits >> 12) as f64 + 0.5) * 2^-52` in `[2^-53, 1 - 2^-53]`, strictly inside `(0, 1)` so `log(u1)` is always finite and strictly negative.
  - `u2(bits) = (bits >> 11) as f64 * 2^-53` in `[0, 1)`.
- **Box-Muller via `vfs_core::fdlibm::oracle::{log, sqrt, cos, sin}`**:
  - Pair 0 (`index = 0, 1`): produces `(z_u, z_v) = (r cos(2 pi u2), r sin(2 pi u2))`, `r = sqrt(-2 log(u1))`.
  - Pair 1 (`index = 2, 3`): produces `(z_w, z_p)` identically.
  - Discrete white-noise scaling: `eta_i = z_i * oracle::sqrt(PI / dt)` (variance `pi / dt`).

## 6. Frozen Gate 2 & Gate 3 Specification (Committed Before Step 2)

### Gate 2 (Zero Intensity — Filter Bank)

With `turbulence = 0.0` and `gust = wind_speed` (so `W20 = 0.0` and `severity = 0.0`), run the
8-state filter bank from `WindDisturbanceState::default()` for 1,200 ticks (10 s) at all nine
`(h, V)` points (`h in {10, 300, 3000} ft`, `V in {5, 30, 60} m/s`):

- Every output `u_g, v_g, w_g, p_g, q_g, r_g` must have exact bits `0.0_f64.to_bits()` (`0x0`).
- Every one of the 8 filter states must stay exact `0.0_f64.to_bits()` (`0x0`).
- `noise_counter` advances by 1 per tick (equals `1200` after 1,200 ticks).

### Gate 3 (Statistics, Autocorrelation, 3-Band Spectra & Cross-Covariances)

Matrix: all **27 combinations** of:
- Heights `h in {10, 300, 3000} ft` (`3.048, 91.44, 914.4 m`)
- Airspeeds `V in {5, 30, 60} m/s` (`5 m/s` is `V_min`)
- Severities: Light (`turbulence = 1/3`), Moderate (`2/3`), Severe (`1.0`)
- Wingspan `b = 11.0 m`, `dt = 1/120 s`.

Deterministic ensemble per case `(case_idx in 0..27)`:
- `M = 8` independent seeds: `seed(case_idx, m) = 0x736c_3367_3300_0000 | ((case_idx as u64) << 8) | (m as u64)`.
- Slowest time constant `tau_max = max(L_u, L_w, 4 b / pi) / V`.
- Burn-in per seed: `burnin = ceil(10 * tau_max / dt)` ticks (discarded).
- FFT segment length: `N_fft = next_pow2(ceil(40 * tau_max / dt))` ticks (`41..64 * tau_max`).
- Sample record per seed: `2 * N_fft` contiguous ticks (`N_tot = 8 * 2 * N_fft` across all 8 seeds),
  partitioned into 3 half-overlapped Hann-windowed Welch segments of length `N_fft` per seed
  (24 Welch segments per case).
- Confidence level: **`z = 5.0` sigma** (per-check false-failure probability `5.7e-7`; across all
  ~1,700 individual checks in all 27 cases, family-wise false-failure probability `< 0.1%`).

#### Computed Tustin Discretization Variance Bias (`m7-wind-reference.py`, exact Lyapunov vs continuous)

| `h` (ft) | `V` (m/s) | `tau_max` (s) | `N_fft` | `u` bias | `v` bias | `w` bias | `p` bias | `q` bias | `r` bias |
|---------:|----------:|--------------:|--------:|---------:|---------:|---------:|---------:|---------:|---------:|
| 10 | 5 | 4.611 | 32,768 | -0.090% | -0.135% | -1.016% | -0.149% | -1.135% | -0.322% |
| 10 | 30 | 0.768 | 4,096 | -0.539% | -0.807% | -5.832% | -0.885% | -6.511% | -1.906% |
| 10 | 60 | 0.384 | 2,048 | -1.073% | -1.603% | -11.083% | -1.754% | -12.360% | -3.758% |
| 300 | 5 | 51.221 | 262,144 | -0.008% | -0.012% | -0.034% | -0.149% | -0.179% | -0.209% |
| 300 | 30 | 8.537 | 65,536 | -0.049% | -0.073% | -0.205% | -0.885% | -1.067% | -1.240% |
| 300 | 60 | 4.268 | 32,768 | -0.098% | -0.146% | -0.409% | -1.754% | -2.115% | -2.452% |
| 3,000 | 5 | 106.680 | 524,288 | -0.004% | -0.006% | -0.006% | -0.149% | -0.154% | -0.203% |
| 3,000 | 30 | 17.780 | 131,072 | -0.023% | -0.035% | -0.035% | -0.885% | -0.916% | -1.207% |
| 3,000 | 60 | 8.890 | 65,536 | -0.047% | -0.070% | -0.070% | -1.754% | -1.815% | -2.386% |

The worst-case discretization bias occurs on `w` (`-11.083%`) and `q` (`-12.360%`) at the shortest
time constant (`h = 10 ft, V = 60 m/s`, `tau_w = 0.0508 s ~= 6.1 ticks`), where Tustin's tangent
warping compresses the `1/omega^2` Dryden tail above `omega_c = 19.685 rad/s` into the Nyquist
band `[0, 377 rad/s]`. Every Gate 3 metric is checked against **both** the exact discrete Tustin
target (pure `5 * SE`, zero bias allowance) **and** the exact continuous MIL-F-8785C analytic
target (`|computed_bias| + 5 * SE`):

1. **Variance** (all 6 channels):
   - Against discrete Lyapunov variance `R_d(0)`: `|var_hat - R_d(0)| / R_d(0) <= 5.0 * SE_var`
     (worst-case `5 * SE_var = 27.6%` across all 27 cases; typical `4%..22%`).
   - Against continuous analytic variance `R_c(0)`:
     `|var_hat - R_c(0)| / R_c(0) <= |R_d(0) - R_c(0)| / R_c(0) + 5.0 * SE_var * (R_d(0) / R_c(0))`.
2. **Autocorrelation at 4 lags** (`round(m * tau_c / dt).max(1)` for `m in [0.25, 0.5, 1.0, 2.0]`,
   where `tau_c = 1 / omega_c` is the channel corner time constant):
   - Against discrete `rho_d(k) = R_d(k) / R_d(0)`: `|rho_hat(k) - rho_d(k)| <= 5.0 * SE_acf(k)`
     (worst-case `5 * SE_acf = 0.186`).
   - Against continuous `rho_c(k) = R_c(k dt) / R_c(0)`:
     `|rho_hat(k) - rho_c(k)| <= |rho_d(k) - rho_c(k)| + 5.0 * SE_acf(k)` (worst-case
     `|rho_d - rho_c| = 0.00773`).
3. **3-Band Integrated PSD** (Welch-Hann, exact bin-cell overlap weights):
   - Band 0 (below corner): `[0, 0.5 * wc]`
   - Band 1 (at corner): `[0.5 * wc, 2.0 * wc]`
   - Band 2 (above corner): `[2.0 * wc, min(8.0 * wc, 0.8 * pi / dt)]`
   - Against expected Hann-windowed discrete band integral `I_hann_d`:
     `|I_hat - I_hann_d| / I_hann_d <= 5.0 * SE_band` (worst-case `5 * SE_band`: Band 0 `72.9%`,
     Band 1 `47.2%`, Band 2 `28.5%`; typical faster channels `5%..25%`).
   - Against continuous analytic band integral `I_c`:
     `|I_hat - I_c| / I_c <= |I_hann_d - I_c| / I_c + 5.0 * SE_band * (I_hann_d / I_c)`
     (worst-case Tustin band bias: Band 0 `+0.004%`, Band 1 `-0.307%`, Band 2 `-6.910%`;
     worst-case Hann smoothing bias: Band 0 `3.09%`, Band 1 `0.35%`, Band 2 `0.27%`).
4. **All 15 Lag-0 Cross-Covariances** (normalized by exact theoretical discrete stds
   `sqrt(R_i_d(0) * R_j_d(0))`):
   - 13 independent pairs: `|C_hat_ij| <= 5.0 * SE_indep` (worst-case `5 * SE_indep = 0.169`).
   - 2 coupled pairs `(q, w)` (`rho_qw` in `+0.195..+0.946`) and `(r, v)` (`rho_rv` in
     `-0.648..-0.170`):
     - Against discrete target `rho_d`: `|C_hat - rho_d| <= 5.0 * sqrt(SE_asymp^2 + SE_bnd^2)`
       (worst-case `5 * SE_coupled = 0.095`), plus strict sign check (`C_hat_qw > 0`, `C_hat_rv < 0`).
     - Against continuous target `rho_c`: `|C_hat - rho_c| <= |rho_d - rho_c| + 5.0 * sqrt(SE_asymp^2 + SE_bnd^2)`
       (worst-case `|rho_d - rho_c| = 0.00714`).

## 7. Step 2 Results

Implemented in test-only `crates/vfs-sim/src/wind/` (`#[cfg(test)] mod wind;` in
`crates/vfs-sim/src/lib.rs`, zero production code path) and verified against the frozen Step 1
bounds above (no bound modified):

- **Deterministic noise** (`wind::tests::noise_is_deterministic_finite_and_standard_normal`):
  PASS — bit-exact repeatability, open-interval `u1 in (0, 1)` on extreme bit patterns (`0`,
  `u64::MAX`), empirical mean/variance/kurtosis/zero cross-correlation over 100,000 draws.
- **Profile & regimes** (`wind::tests::frozen_wind_profile_validates_and_matches_mil_f_8785c_regimes`):
  PASS — validates `docs/design/m7-wind-profile.rs` directly via `include!`, confirms `V_min = 5 m/s`
  floor, 10 ft clamp, 1,000–2,000 ft linear transition, 1,750 ft isotropic high-altitude regime,
  and METAR gust spread formula; rejects invalid definitions.
- **Primary-source transcription** (`wind::tests::dryden_transfer_functions_transcribe_mil_f_8785c_and_madden_exactly`):
  PASS — exact discrete Tustin frequency responses match MIL-F-8785C PSDs (`Phi_u..Phi_r`) to
  `< 1e-11` relative error across 60 log-spaced frequencies and 4 heights × 3 airspeeds; `H_p`
  matches Madden (NASA, 2018) Eq. (10) complex response to `< 1e-11`; `G_q` (`+q`) and `G_r`
  (`-r`) complex responses match to `< 1e-9`; parameter changes at `eta = 0` produce zero step
  jump in linear outputs and `p_g`.
- **Rotary gust signs & tail/fin lag** (`wind::tests::rotary_gust_signs_match_frozen_turbulence_at_wing_tail_and_fin`):
  PASS — positive `p_g` yields downward gust (`+z`) at right wing and upward (`-z`) at left wing;
  vertical/lateral ramps through `H_q` and `H_r` lag at the tail (`l = 4.25 m`) and fin
  (`l = 4.0 m`) by `l / V` to `< 1e-3`.
- **Gate 2 (zero intensity)** (`wind::tests::gate2_zero_intensity_stays_exact_zero_bits`):
  PASS — all 9 `(h, V)` pairs over 1,200 ticks hold exact `0x0` bits for all 6 outputs and all 8
  filter states while `noise_counter` advances to `1200`.
- **Gate 3 (all 27 `(h, V, severity)` cases, 1,701 individual statistical checks)**
  (`wind::tests::gate3_*`): **27/27 PASS** against both discrete Tustin (`5.0 sigma`) and
  continuous MIL-F-8785C (`|computed_bias| + 5.0 sigma`) frozen bounds in 24.7 s wall clock:
  - Maximum observed `|z|` across all 27 cases:
    - Variance (162 checks): **`2.81 sigma`** (at `h = 3000 ft, V = 5 m/s, Moderate`) `<= 5.0`
    - 4-lag autocorrelation (648 checks): **`3.83 sigma`** (at `h = 300 ft, V = 30 m/s, Moderate`) `<= 5.0`
    - 3-band Welch-Hann PSD (486 checks): **`3.52 sigma`** (at `h = 3000 ft, V = 60 m/s, Moderate`) `<= 5.0`
    - 15 lag-0 cross-covariances (405 checks, including strict sign on `q-w > 0` and `r-v < 0`): **`2.86 sigma`** (at `h = 3000 ft, V = 60 m/s, Light`) `<= 5.0`

| `h` (ft) | `V` (m/s) | Light `max z (var/acf/band/cc)` | Moderate `max z (var/acf/band/cc)` | Severe `max z (var/acf/band/cc)` |
|---------:|----------:|:-------------------------------:|:----------------------------------:|:--------------------------------:|
| 10 | 5 | 0.83 / 1.32 / 1.79 / 1.75 | 1.06 / 1.88 / 2.19 / 2.43 | 1.02 / 1.64 / 2.52 / 2.48 |
| 10 | 30 | 0.56 / 1.50 / 1.46 / 1.48 | 0.62 / 1.60 / 2.56 / 1.83 | 2.58 / 2.77 / 2.36 / 0.95 |
| 10 | 60 | 1.36 / 1.20 / 2.17 / 1.69 | 1.28 / 1.88 / 3.12 / 1.53 | 2.51 / 2.25 / 3.35 / 2.48 |
| 300 | 5 | 1.30 / 1.64 / 2.44 / 1.51 | 1.62 / 2.29 / 1.63 / 1.81 | 1.52 / 1.59 / 2.85 / 2.48 |
| 300 | 30 | 1.98 / 2.65 / 2.19 / 1.96 | 1.44 / 3.83 / 2.22 / 2.18 | 0.89 / 1.52 / 2.98 / 2.15 |
| 300 | 60 | 0.90 / 1.67 / 1.61 / 2.26 | 1.51 / 1.59 / 2.21 / 1.61 | 1.81 / 2.25 / 1.74 / 2.44 |
| 3,000 | 5 | 1.51 / 1.72 / 2.54 / 1.78 | 2.81 / 2.27 / 2.24 / 2.80 | 2.50 / 3.27 / 2.25 / 1.69 |
| 3,000 | 30 | 1.51 / 2.51 / 2.69 / 2.63 | 0.90 / 1.60 / 1.71 / 2.02 | 2.22 / 1.76 / 1.78 / 2.10 |
| 3,000 | 60 | 1.34 / 2.03 / 2.93 / 2.86 | 1.48 / 2.63 / 3.52 / 1.47 | 1.60 / 1.60 / 1.70 / 2.13 |
