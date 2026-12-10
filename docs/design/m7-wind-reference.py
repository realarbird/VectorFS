#!/usr/bin/env python3
"""Independent reference verifier for M7 Slice 3 (MIL-F-8785C Dryden turbulence).

Standard library only. Computes:
1. Exact continuous MIL-F-8785C scale lengths, intensities (including Figure 7
   high-altitude exceedance table), one-sided PSDs Phi(omega), analytic variances,
   analytic autocorrelations, analytic 3-band integrated PSDs, and analytic q-w / r-v
   cross-covariances.
2. Exact 8-state continuous state-space realizations (states in output units) and
   exact bilinear (Tustin) discretization at dt = 1/120 s.
3. Exact discrete-time Lyapunov covariance, discrete autocorrelations, discrete
   3-band integrated PSDs, and discretization bias across all Gate 3 cases:
   V in {5, 30, 60} m/s, h in {10, 300, 3000} ft, Light/Moderate/Severe, b = 11.0 m.
4. Exact Bartlett / Welch-Hann sampling standard errors at z = 5.0 sigma to freeze
   Gate 3 bounds before any Rust filter code is written.
"""

from __future__ import annotations

import math
import sys
from typing import Dict, List, Tuple

# Exact unit conversions
FT_TO_M = 0.3048
KT_TO_MPS = 1852.0 / 3600.0  # exact international knot (0.5144444444444445 m/s)
DT = 1.0 / 120.0
TRAINER_WING_SPAN_M = 11.0
V_MIN_MPS = 5.0

# Gate 3 ensemble specification (frozen in Step 1)
GATE3_SEEDS_PER_CASE = 8
GATE3_SEGMENTS_PER_SEED = 2       # contiguous record length = 2 * N_fft (3 half-overlapped Hann windows)
GATE3_MIN_SEG_TAUS = 40.0         # N_fft = smallest power of 2 >= 40 * tau_max / dt
GATE3_BURNIN_TAUS = 10.0          # burn-in = ceil(10 * tau_max / dt)
GATE3_Z_SIGMA = 5.0               # 5-sigma statistical margin (~5.7e-7 per check)

# MIL-F-8785C Figure 7 (p. 49) high-altitude turbulence intensity table (ft/s).
# Digitized from MIL-F-8785C Fig. 7 via JSBSim FGWinds.cpp (public reference)
# and verified against MIL-F-8785C exceedance probability curves:
#   Light    = P(exceedance) 10^-2 (curve 3)
#   Moderate = P(exceedance) 10^-3 (curve 4)
#   Severe   = P(exceedance) 10^-5 (curve 6)
HIGH_ALT_FT = [
    500.0, 1750.0, 3750.0, 7500.0, 15000.0, 25000.0,
    35000.0, 45000.0, 55000.0, 65000.0, 75000.0, 80000.0,
]
HIGH_ALT_SIGMA_LIGHT_FPS = [
    6.6, 6.9, 7.4, 6.7, 4.6, 2.7, 0.4, 0.0, 0.0, 0.0, 0.0, 0.0,
]
HIGH_ALT_SIGMA_MODERATE_FPS = [
    8.6, 9.6, 10.6, 10.1, 8.0, 6.6, 5.0, 4.2, 2.7, 0.0, 0.0, 0.0,
]
HIGH_ALT_SIGMA_SEVERE_FPS = [
    15.6, 17.6, 23.0, 23.6, 22.1, 20.0, 16.0, 15.1, 12.1, 7.9, 6.2, 5.1,
]


def interp_table(x: float, xs: List[float], ys: List[float]) -> float:
    if x <= xs[0]:
        return ys[0]
    if x >= xs[-1]:
        return ys[-1]
    for i in range(len(xs) - 1):
        if xs[i] <= x <= xs[i + 1]:
            t = (x - xs[i]) / (xs[i + 1] - xs[i])
            return ys[i] + t * (ys[i + 1] - ys[i])
    return ys[-1]


def high_alt_sigma_mps(h_ft: float, severity: float) -> float:
    """High-altitude isotropic sigma (m/s) from MIL-F-8785C Fig. 7.

    severity in [0, 1]:
      0     -> 0
      1/3   -> Light    (10^-2)
      2/3   -> Moderate (10^-3)
      1.0   -> Severe   (10^-5)
    Piecewise linear between knots {0, 1/3, 2/3, 1}.
    """
    if severity <= 0.0:
        return 0.0
    s = min(1.0, severity)
    s_light = interp_table(h_ft, HIGH_ALT_FT, HIGH_ALT_SIGMA_LIGHT_FPS) * FT_TO_M
    s_mod = interp_table(h_ft, HIGH_ALT_FT, HIGH_ALT_SIGMA_MODERATE_FPS) * FT_TO_M
    s_sev = interp_table(h_ft, HIGH_ALT_FT, HIGH_ALT_SIGMA_SEVERE_FPS) * FT_TO_M
    if s <= 1.0 / 3.0:
        return s_light * (3.0 * s)
    if s <= 2.0 / 3.0:
        t = 3.0 * (s - 1.0 / 3.0)
        return s_light + t * (s_mod - s_light)
    t = 3.0 * (s - 2.0 / 3.0)
    return s_mod + t * (s_sev - s_mod)


def w20_mps(turbulence: float, wind_speed_mps: float = 0.0, gust_mps: float = 0.0) -> float:
    w_turb = 45.0 * KT_TO_MPS * max(0.0, min(1.0, turbulence))
    w_gust = 1.73 * max(0.0, gust_mps - wind_speed_mps)
    return max(w_turb, w_gust)


def effective_severity(turbulence: float, wind_speed_mps: float = 0.0, gust_mps: float = 0.0) -> float:
    w20 = w20_mps(turbulence, wind_speed_mps, gust_mps)
    return min(1.0, w20 / (45.0 * KT_TO_MPS)) if w20 > 0.0 else 0.0


def dryden_params(
    h_ft: float,
    turbulence: float,
    wind_speed_mps: float = 0.0,
    gust_mps: float = 0.0,
) -> Dict[str, float]:
    """Return MIL-F-8785C scale lengths (m) and intensities (m/s) at height h_ft."""
    w20 = w20_mps(turbulence, wind_speed_mps, gust_mps)
    sev = effective_severity(turbulence, wind_speed_mps, gust_mps)

    def low_regime(hf: float) -> Tuple[float, float, float, float]:
        hc = max(10.0, min(1000.0, hf))
        denom = 0.177 + 0.000823 * hc
        lw_m = hc * FT_TO_M
        lu_m = (hc / (denom ** 1.2)) * FT_TO_M
        sw = 0.1 * w20
        su = sw / (denom ** 0.4)
        return lu_m, lw_m, su, sw

    def high_regime(hf: float) -> Tuple[float, float, float, float]:
        l_m = 1750.0 * FT_TO_M
        sig = high_alt_sigma_mps(hf, sev)
        return l_m, l_m, sig, sig

    if h_ft <= 1000.0:
        lu, lw, su, sw = low_regime(h_ft)
    elif h_ft >= 2000.0:
        lu, lw, su, sw = high_regime(h_ft)
    else:
        t = (h_ft - 1000.0) / 1000.0
        lu0, lw0, su0, sw0 = low_regime(1000.0)
        lu1, lw1, su1, sw1 = high_regime(2000.0)
        lu = lu0 + t * (lu1 - lu0)
        lw = lw0 + t * (lw1 - lw0)
        su = su0 + t * (su1 - su0)
        sw = sw0 + t * (sw1 - sw0)

    return {
        "L_u": lu, "L_v": lu, "L_w": lw,
        "sigma_u": su, "sigma_v": su, "sigma_w": sw,
        "w20": w20, "severity": sev,
    }


# ---------------------------------------------------------------------------
# Continuous one-sided PSDs Phi(omega) in rad/s (integral from 0 to inf = var)
# ---------------------------------------------------------------------------

def phi_u(w: float, p: Dict[str, float], v: float) -> float:
    tau = p["L_u"] / v
    return (p["sigma_u"] ** 2) * (2.0 * tau / math.pi) / (1.0 + (tau * w) ** 2)


def phi_v(w: float, p: Dict[str, float], v: float) -> float:
    tau = p["L_v"] / v
    tw2 = (tau * w) ** 2
    return (p["sigma_v"] ** 2) * (tau / math.pi) * (1.0 + 3.0 * tw2) / ((1.0 + tw2) ** 2)


def phi_w(w: float, p: Dict[str, float], v: float) -> float:
    tau = p["L_w"] / v
    tw2 = (tau * w) ** 2
    return (p["sigma_w"] ** 2) * (tau / math.pi) * (1.0 + 3.0 * tw2) / ((1.0 + tw2) ** 2)


def phi_p(w: float, p: Dict[str, float], v: float, b: float) -> float:
    tau_p = 4.0 * b / (math.pi * v)
    lw = p["L_w"]
    num = (p["sigma_w"] ** 2) * (0.8 / (v * lw)) * ((math.pi * lw / (4.0 * b)) ** (1.0 / 3.0))
    return num / (1.0 + (tau_p * w) ** 2)


def phi_q(w: float, p: Dict[str, float], v: float, b: float) -> float:
    tau_q = 4.0 * b / (math.pi * v)
    return ((w / v) ** 2 / (1.0 + (tau_q * w) ** 2)) * phi_w(w, p, v)


def phi_r(w: float, p: Dict[str, float], v: float, b: float) -> float:
    tau_r = 3.0 * b / (math.pi * v)
    return ((w / v) ** 2 / (1.0 + (tau_r * w) ** 2)) * phi_v(w, p, v)


# ---------------------------------------------------------------------------
# Exact analytic continuous variances and autocorrelations
# ---------------------------------------------------------------------------

def analytic_qr_var_and_acf(
    sigma: float, l_scale: float, v: float, tau_span: float, lags: List[float]
) -> Tuple[float, List[float]]:
    tau_l = l_scale / v
    a = 1.0 / tau_span
    c = 1.0 / tau_l
    pref = (sigma ** 2) * (tau_l / (math.pi * v * v)) * (a * a) * (c * c)
    diff = c * c - a * a
    if abs(diff) > 1e-8 * (c * c + a * a):
        A = (-a * a) * (c * c - 3.0 * a * a) / (diff * diff)
        C = -2.0 * (c ** 4) / diff
        B = 3.0 - A

        def acf(t: float) -> float:
            t = abs(t)
            term_a = A * (math.pi / (2.0 * a)) * math.exp(-a * t)
            term_b = B * (math.pi / (2.0 * c)) * math.exp(-c * t)
            term_c = C * (math.pi / (4.0 * c ** 3)) * (1.0 + c * t) * math.exp(-c * t)
            return pref * (term_a + term_b + term_c)

        return acf(0.0), [acf(lag) for lag in lags]
    else:
        def acf(t: float) -> float:
            t = abs(t)
            ec = math.exp(-c * t)
            t1 = 3.0 * (math.pi / (2.0 * c)) * ec
            t2 = -5.0 * (c * c) * (math.pi / (4.0 * c ** 3)) * (1.0 + c * t) * ec
            t3 = 2.0 * (c ** 4) * (math.pi / (16.0 * c ** 5)) * (3.0 + 3.0 * c * t + (c * t) ** 2) * ec
            return pref * (t1 + t2 + t3)

        return acf(0.0), [acf(lag) for lag in lags]


def analytic_continuous_stats(p: Dict[str, float], v: float, b: float) -> Dict[str, Dict[str, object]]:
    tau_u = p["L_u"] / v
    tau_v = p["L_v"] / v
    tau_w = p["L_w"] / v
    tau_p = 4.0 * b / (math.pi * v)
    tau_q = 4.0 * b / (math.pi * v)
    tau_r = 3.0 * b / (math.pi * v)

    var_u = p["sigma_u"] ** 2
    var_v = p["sigma_v"] ** 2
    var_w = p["sigma_w"] ** 2
    num_p = (p["sigma_w"] ** 2) * (0.8 / (v * p["L_w"])) * ((math.pi * p["L_w"] / (4.0 * b)) ** (1.0 / 3.0))
    var_p = num_p * (math.pi / (2.0 * tau_p))
    var_q, _ = analytic_qr_var_and_acf(p["sigma_w"], p["L_w"], v, tau_q, [])
    var_r, _ = analytic_qr_var_and_acf(p["sigma_v"], p["L_v"], v, tau_r, [])

    return {
        "u": {"var": var_u, "tau": tau_u, "wc": 1.0 / tau_u, "phi": lambda w: phi_u(w, p, v)},
        "v": {"var": var_v, "tau": tau_v, "wc": 1.0 / tau_v, "phi": lambda w: phi_v(w, p, v)},
        "w": {"var": var_w, "tau": tau_w, "wc": 1.0 / tau_w, "phi": lambda w: phi_w(w, p, v)},
        "p": {"var": var_p, "tau": tau_p, "wc": 1.0 / tau_p, "phi": lambda w: phi_p(w, p, v, b)},
        "q": {"var": var_q, "tau": tau_q, "wc": 1.0 / tau_q, "phi": lambda w: phi_q(w, p, v, b)},
        "r": {"var": var_r, "tau": tau_r, "wc": 1.0 / tau_r, "phi": lambda w: phi_r(w, p, v, b)},
        "cov_qw": (4.0 * b / math.pi) * var_q,
        "cov_rv": -(3.0 * b / math.pi) * var_r,
    }


def simpson(f, a: float, b: float, n: int = 4000) -> float:
    if b <= a:
        return 0.0
    if n % 2 == 1:
        n += 1
    h = (b - a) / n
    s = f(a) + f(b)
    for i in range(1, n):
        s += (4.0 if i % 2 == 1 else 2.0) * f(a + i * h)
    return s * h / 3.0


# ---------------------------------------------------------------------------
# Exact 8-state Tustin discretization and discrete Lyapunov covariance
# ---------------------------------------------------------------------------

def mat_mul(A: List[List[float]], B: List[List[float]]) -> List[List[float]]:
    m, k, n = len(A), len(B), len(B[0])
    out = [[0.0] * n for _ in range(m)]
    for i in range(m):
        for p in range(k):
            aip = A[i][p]
            if aip != 0.0:
                for j in range(n):
                    out[i][j] += aip * B[p][j]
    return out


def mat_T(A: List[List[float]]) -> List[List[float]]:
    return [[A[i][j] for i in range(len(A))] for j in range(len(A[0]))]


def mat_add(A: List[List[float]], B: List[List[float]]) -> List[List[float]]:
    return [[A[i][j] + B[i][j] for j in range(len(A[0]))] for i in range(len(A))]


def solve_lyapunov_discrete(Ad: List[List[float]], Q: List[List[float]]) -> List[List[float]]:
    Ak = [row[:] for row in Ad]
    Pk = [row[:] for row in Q]
    for _ in range(45):
        term = mat_mul(mat_mul(Ak, Pk), mat_T(Ak))
        Pk_next = mat_add(Pk, term)
        Ak_next = mat_mul(Ak, Ak)
        diff = max(abs(Pk_next[i][j] - Pk[i][j]) for i in range(len(Pk)) for j in range(len(Pk)))
        Pk, Ak = Pk_next, Ak_next
        if diff < 1e-18:
            break
    return Pk


def tustin_first_order(tau: float, k_gain: float, dt: float) -> Tuple[float, float, float]:
    g = dt / (2.0 * tau)
    inv = 1.0 / (1.0 + g)
    ad = (1.0 - g) * inv
    dd = k_gain * g * inv
    bd = 2.0 * dd * inv
    return ad, bd, dd


def tustin_second_order(tau: float, k_gain: float, dt: float) -> Tuple[List[List[float]], List[float], List[float]]:
    s3 = math.sqrt(3.0)
    g = dt / (2.0 * tau)
    inv = 1.0 / (1.0 + g)
    inv2 = inv * inv
    m11 = inv
    m21 = g * (1.0 - s3) * inv2
    m22 = inv
    Ad = [
        [(1.0 - g) * inv, 0.0],
        [2.0 * m21, (1.0 - g) * inv],
    ]
    hb1 = g * k_gain
    hb2 = g * k_gain * s3
    dx1 = m11 * hb1
    dx2 = m21 * hb1 + m22 * hb2
    bd1 = 2.0 * (m11 * dx1)
    bd2 = 2.0 * (m21 * dx1 + m22 * dx2)
    return Ad, [bd1, bd2], [dx1, dx2]


def tustin_span_deriv(tau_span: float, k_b: float, sign: float, dt: float) -> Tuple[float, float, float, float]:
    g = dt / (2.0 * tau_span)
    inv = 1.0 / (1.0 + g)
    a_s = (1.0 - g) * inv
    c_w = k_b * inv
    b_w = 2.0 * g * k_b * inv * inv
    return a_s, b_w, c_w, sign


def build_combined_discrete_system(p: Dict[str, float], v: float, b: float, dt: float):
    nu = math.pi / dt
    tau_u = p["L_u"] / v
    ku = p["sigma_u"] * math.sqrt(2.0 * tau_u / math.pi)
    au, bu, du = tustin_first_order(tau_u, ku, dt)

    tau_p = 4.0 * b / (math.pi * v)
    kp = p["sigma_w"] * math.sqrt(0.8 / v) * ((math.pi / (4.0 * b)) ** (1.0 / 6.0)) / (p["L_w"] ** (1.0 / 3.0))
    ap, bp, dp = tustin_first_order(tau_p, kp, dt)

    def build_coupled(tau_lin: float, sig: float, tau_span: float, k_b: float, sign: float):
        klin = sig * math.sqrt(tau_lin / math.pi)
        Al, bl, dxl = tustin_second_order(tau_lin, klin, dt)
        a_s, b_w, c_w, sgn = tustin_span_deriv(tau_span, k_b, sign, dt)
        Ad = [
            [Al[0][0], Al[0][1], 0.0],
            [Al[1][0], Al[1][1], 0.0],
            [0.0, b_w, a_s],
        ]
        Bd = [[bl[0]], [bl[1]], [b_w * dxl[1]]]
        Cd = [
            [0.0, 1.0, 0.0],
            [0.0, sgn * c_w, -sgn],
        ]
        Dd = [[dxl[1]], [sgn * c_w * dxl[1]]]
        return Ad, Bd, Cd, Dd

    vr_sys = build_coupled(p["L_v"] / v, p["sigma_v"], 3.0 * b / (math.pi * v), math.pi / (3.0 * b), -1.0)
    wq_sys = build_coupled(p["L_w"] / v, p["sigma_w"], 4.0 * b / (math.pi * v), math.pi / (4.0 * b), +1.0)

    return {
        "nu": nu,
        "u": ([[au]], [[bu]], [[1.0]], [[du]]),
        "p": ([[ap]], [[bp]], [[1.0]], [[dp]]),
        "vr": vr_sys,
        "wq": wq_sys,
    }


def discrete_stats_for_block(sys_tuple, nu: float, lag_steps: List[int]):
    Ad, Bd, Cd, Dd = sys_tuple
    Q = [[Bd[i][0] * Bd[j][0] * nu for j in range(len(Bd))] for i in range(len(Bd))]
    P = solve_lyapunov_discrete(Ad, Q)
    R0 = mat_add(
        mat_mul(mat_mul(Cd, P), mat_T(Cd)),
        [[Dd[i][0] * Dd[j][0] * nu for j in range(len(Dd))] for i in range(len(Dd))],
    )
    M0 = mat_add(
        mat_mul(mat_mul(Ad, P), mat_T(Cd)),
        [[Bd[i][0] * Dd[j][0] * nu for j in range(len(Dd))] for i in range(len(Bd))],
    )
    Rk_map = {}
    max_k = max(lag_steps) if lag_steps else 0
    if max_k > 0:
        n = len(Ad)
        Apow = [[1.0 if i == j else 0.0 for j in range(n)] for i in range(n)]
        lag_set = set(lag_steps)
        for k in range(1, max_k + 1):
            if k in lag_set:
                Rk_map[k] = mat_mul(mat_mul(Cd, Apow), M0)
            Apow = mat_mul(Apow, Ad)
    return R0, Rk_map


def discrete_psd_tustin(phi_cont, w_d: float, dt: float) -> float:
    half = 0.5 * w_d * dt
    if half >= 0.5 * math.pi - 1e-12:
        return 0.0
    omega_c = (2.0 / dt) * math.tan(half)
    return phi_cont(omega_c)


def next_pow2(n: int) -> int:
    p = 1
    while p < n:
        p <<= 1
    return p


def gate3_sizing(p: Dict[str, float], v: float, b: float) -> Tuple[float, int, int, int]:
    """Return (tau_max, burnin_ticks, n_fft, total_sample_ticks_all_seeds)."""
    tau_max = max(p["L_u"], p["L_w"], 4.0 * b / math.pi) / v
    burnin = int(math.ceil(GATE3_BURNIN_TAUS * tau_max / DT))
    n_fft = next_pow2(int(math.ceil(GATE3_MIN_SEG_TAUS * tau_max / DT)))
    n_tot = GATE3_SEEDS_PER_CASE * GATE3_SEGMENTS_PER_SEED * n_fft
    return tau_max, burnin, n_fft, n_tot


def simpson_corner_adapted(f, wc: float, w_nyq: float, n: int = 2000) -> float:
    """Integrate f(w) on [0, w_nyq] accurately even when wc << w_nyq via w = wc * tan(theta)."""
    th_max = math.atan(w_nyq / wc)
    return simpson(lambda th: f(wc * math.tan(th)) * wc / (math.cos(th) ** 2), 0.0, th_max, n)


def spectral_se_variance(phi_d_fn, wc: float, w_nyq: float, n_tot: int, r0: float) -> float:
    """Exact asymptotic relative SE of sample variance R_hat(0) via Parseval."""
    integral = simpson_corner_adapted(lambda w: phi_d_fn(w) ** 2, wc, w_nyq, 2000)
    var_r0 = (2.0 * math.pi / (n_tot * DT)) * integral
    return math.sqrt(var_r0) / r0


def spectral_se_acf_at_lag(phi_d_fn, wc: float, w_nyq: float, n_tot: int, r0: float, rk: float, lag_k: int) -> float:
    """Exact Bartlett SE of sample autocorrelation rho_hat(k) = R_hat(k) / R_hat(0)."""
    rho = rk / r0

    def integrand(w: float) -> float:
        p = phi_d_fn(w)
        c1 = math.cos(w * lag_k * DT)
        c2 = math.cos(2.0 * w * lag_k * DT)
        return p * p * max(0.0, 1.0 + c2 - 4.0 * rho * c1 + 2.0 * rho * rho)

    integral = simpson_corner_adapted(integrand, wc, w_nyq, 2000)
    var_rho = (math.pi / (n_tot * DT)) * integral / (r0 * r0)
    return math.sqrt(max(0.0, var_rho))


def spectral_se_cross_corr_indep(
    phi1_d, phi2_d, wc1: float, wc2: float, w_nyq: float, n_tot: int, r1_0: float, r2_0: float
) -> float:
    """Exact SE of lag-0 sample cross-correlation between two independent channels."""
    wc = min(wc1, wc2)
    integral = simpson_corner_adapted(lambda w: phi1_d(w) * phi2_d(w), wc, w_nyq, 2000)
    var_c = (math.pi / (n_tot * DT)) * integral
    return math.sqrt(var_c / (r1_0 * r2_0))


def spectral_se_cross_corr_coupled(
    phi_rot_d, wc_rot: float, k_span: float, w_nyq: float, n_tot: int, r_lin0: float, r_rot0: float
) -> float:
    """Exact SE of normalized lag-0 cross-covariance C_hat(rot, lin) / sqrt(r_rot0 * r_lin0)."""
    integral = simpson_corner_adapted(lambda w: 2.0 * (k_span * phi_rot_d(w)) ** 2, wc_rot, w_nyq, 2000)
    var_c = (math.pi / (n_tot * DT)) * integral
    return math.sqrt(var_c / (r_rot0 * r_lin0))


def welch_hann_band_se_rel(phi_d_fn, wa: float, wb: float, n_fft: int, n_seeds: int) -> Tuple[float, float]:
    """Compute (expected_discrete_integral, relative_SE) for Welch-Hann 3-segment/seed band integral.

    Each FFT bin k covers [max(0, (k - 0.5)*dw), min(w_nyq, (k + 0.5)*dw)].
    Its integration weight in [wa, wb] is the exact overlap length of that cell with [wa, wb].
    """
    dw = 2.0 * math.pi / (n_fft * DT)
    w_nyq = math.pi / DT
    k_lo = max(0, int(math.floor(wa / dw - 0.5)))
    k_hi = min(n_fft // 2, int(math.ceil(wb / dw + 0.5)))
    bins = []
    vals = []
    weights = []
    for k in range(k_lo, k_hi + 1):
        cell_lo = 0.0 if k == 0 else (k - 0.5) * dw
        cell_hi = w_nyq if k == n_fft // 2 else (k + 0.5) * dw
        ov = min(wb, cell_hi) - max(wa, cell_lo)
        if ov <= 0.0:
            continue
        w = k * dw
        s_m1 = phi_d_fn(abs(k - 1) * dw)
        s_0 = phi_d_fn(w)
        s_p1 = phi_d_fn(min(w_nyq, (k + 1) * dw))
        e_s = (1.0 / 6.0) * s_m1 + (2.0 / 3.0) * s_0 + (1.0 / 6.0) * s_p1
        bins.append(k)
        vals.append(e_s)
        weights.append(ov)
    total = sum(v * wt for v, wt in zip(vals, weights))
    rho_bin = {0: 1.0, 1: 4.0 / 9.0, 2: 1.0 / 36.0}
    var1 = 0.0
    n_bins = len(bins)
    for idx_i in range(n_bins):
        ki = bins[idx_i]
        vi = vals[idx_i]
        wi = weights[idx_i]
        j_lo = max(0, idx_i - 2)
        j_hi = min(n_bins - 1, idx_i + 2)
        for idx_j in range(j_lo, j_hi + 1):
            d = abs(idx_i - idx_j)
            cov = rho_bin[d] * vi * vals[idx_j]
            if ki == 0 and bins[idx_j] == 0:
                cov *= 2.0  # chi2_1 at DC
            var1 += wi * weights[idx_j] * cov
    seg_factor = (28.0 / 81.0) / n_seeds
    se_rel = math.sqrt(var1 * seg_factor) / total if total > 0.0 else 1.0
    return total, se_rel


def main() -> int:
    print("=== M7 Slice 3 Reference Verifier (MIL-F-8785C Dryden + Tustin at 120 Hz) ===")
    print(f"dt = {DT:.9f} s, b = {TRAINER_WING_SPAN_M} m, V_min = {V_MIN_MPS} m/s")
    print(f"Gate 3 ensemble: {GATE3_SEEDS_PER_CASE} seeds x {GATE3_SEGMENTS_PER_SEED}*N_fft "
          f"(min seg = {GATE3_MIN_SEG_TAUS:.0f}*tau_max, burn-in = {GATE3_BURNIN_TAUS:.0f}*tau_max, "
          f"z = {GATE3_Z_SIGMA:.1f} sigma)\n")

    w_nyq = math.pi / DT

    # 1. Analytic vs quadrature
    max_quad_err = 0.0
    for h_ft in [10.0, 300.0, 1500.0, 3000.0]:
        p = dryden_params(h_ft, 2.0 / 3.0)
        for v in [5.0, 30.0, 60.0]:
            cs = analytic_continuous_stats(p, v, TRAINER_WING_SPAN_M)
            for ch in ["u", "v", "w", "p", "q", "r"]:
                wc = cs[ch]["wc"]
                phi = cs[ch]["phi"]
                num_var = simpson(
                    lambda th: phi(wc * math.tan(th)) * wc / (math.cos(th) ** 2),
                    0.0,
                    0.5 * math.pi - 1e-9,
                    4000,
                )
                max_quad_err = max(max_quad_err, abs(num_var - cs[ch]["var"]) / cs[ch]["var"])
    print(f"[OK] Analytic continuous variance vs quadrature max rel err: {max_quad_err:.3e}")
    assert max_quad_err < 1e-7

    # 2. Compute full Gate 3 table across the 9 (h, V) cases (relative biases & SEs are severity-independent!)
    print("\n--- Gate 3 Sizing, Discretization Biases & 5-Sigma Statistical Margins ---")
    total_ticks_9cases = 0
    max_var_se = 0.0
    max_acf_se = 0.0
    max_band_se = [0.0, 0.0, 0.0]
    max_band_hann_bias = [0.0, 0.0, 0.0]
    max_indep_cc_se = 0.0
    max_coupled_cc_se = 0.0

    for h_ft in [10.0, 300.0, 3000.0]:
        p = dryden_params(h_ft, 2.0 / 3.0)
        for v in [5.0, 30.0, 60.0]:
            tau_max, burnin, n_fft, n_tot = gate3_sizing(p, v, TRAINER_WING_SPAN_M)
            ticks_this = GATE3_SEEDS_PER_CASE * (burnin + GATE3_SEGMENTS_PER_SEED * n_fft)
            total_ticks_9cases += ticks_this

            cs = analytic_continuous_stats(p, v, TRAINER_WING_SPAN_M)
            ds = build_combined_discrete_system(p, v, TRAINER_WING_SPAN_M, DT)
            nu = ds["nu"]
            Ru, _ = discrete_stats_for_block(ds["u"], nu, [])
            Rp, _ = discrete_stats_for_block(ds["p"], nu, [])
            Rvr, _ = discrete_stats_for_block(ds["vr"], nu, [])
            Rwq, _ = discrete_stats_for_block(ds["wq"], nu, [])
            d_vars = {
                "u": Ru[0][0], "v": Rvr[0][0], "w": Rwq[0][0],
                "p": Rp[0][0], "q": Rwq[1][1], "r": Rvr[1][1],
            }
            phi_d = {ch: (lambda w, f=cs[ch]["phi"]: discrete_psd_tustin(f, w, DT)) for ch in ["u", "v", "w", "p", "q", "r"]}

            # Variance SE
            var_ses = {}
            for ch in ["u", "v", "w", "p", "q", "r"]:
                se = spectral_se_variance(phi_d[ch], cs[ch]["wc"], w_nyq, n_tot, d_vars[ch])
                var_ses[ch] = se
                max_var_se = max(max_var_se, se)

            # ACF SE at 4 lags
            for ch in ["u", "v", "w", "p", "q", "r"]:
                tau_c = 1.0 / cs[ch]["wc"]
                lags_k = [max(1, round(m * tau_c / DT)) for m in [0.25, 0.5, 1.0, 2.0]]
                blk_name, idx = {"u": ("u", 0), "p": ("p", 0), "v": ("vr", 0), "w": ("wq", 0), "q": ("wq", 1), "r": ("vr", 1)}[ch]
                _, Rk = discrete_stats_for_block(ds[blk_name], nu, lags_k)
                for k in lags_k:
                    se_acf = spectral_se_acf_at_lag(phi_d[ch], cs[ch]["wc"], w_nyq, n_tot, d_vars[ch], Rk[k][idx][idx], k)
                    max_acf_se = max(max_acf_se, se_acf)

            # 3-band Welch-Hann SE & discrete Hann-vs-exact bias
            for ch in ["u", "v", "w", "p", "q", "r"]:
                wc = cs[ch]["wc"]
                w_hi = min(8.0 * wc, 0.8 * w_nyq)
                edges = [(0.0, 0.5 * wc), (0.5 * wc, 2.0 * wc), (2.0 * wc, w_hi)]
                for bi, (wa, wb) in enumerate(edges):
                    e_hann, se_rel = welch_hann_band_se_rel(phi_d[ch], wa, wb, n_fft, GATE3_SEEDS_PER_CASE)
                    exact_disc = simpson(phi_d[ch], wa, wb, 1000)
                    hann_bias = abs(e_hann - exact_disc) / exact_disc
                    max_band_se[bi] = max(max_band_se[bi], se_rel)
                    max_band_hann_bias[bi] = max(max_band_hann_bias[bi], hann_bias)

            # Cross-correlation SE (independent pairs & coupled pairs)
            chs = ["u", "v", "w", "p", "q", "r"]
            for i in range(6):
                for j in range(i + 1, 6):
                    c1, c2 = chs[i], chs[j]
                    pair = {c1, c2}
                    if pair == {"q", "w"}:
                        se_cc = spectral_se_cross_corr_coupled(
                            phi_d["q"], cs["q"]["wc"], 4.0 * TRAINER_WING_SPAN_M / math.pi,
                            w_nyq, n_tot, d_vars["w"], d_vars["q"]
                        )
                        max_coupled_cc_se = max(max_coupled_cc_se, se_cc)
                    elif pair == {"r", "v"}:
                        se_cc = spectral_se_cross_corr_coupled(
                            phi_d["r"], cs["r"]["wc"], 3.0 * TRAINER_WING_SPAN_M / math.pi,
                            w_nyq, n_tot, d_vars["v"], d_vars["r"]
                        )
                        max_coupled_cc_se = max(max_coupled_cc_se, se_cc)
                    else:
                        se_cc = spectral_se_cross_corr_indep(
                            phi_d[c1], phi_d[c2], cs[c1]["wc"], cs[c2]["wc"], w_nyq, n_tot, d_vars[c1], d_vars[c2]
                        )
                        max_indep_cc_se = max(max_indep_cc_se, se_cc)

            print(
                f"  h={h_ft:4.0f}ft V={v:4.1f}m/s: tau_max={tau_max:7.3f}s burnin={burnin:6d} "
                f"N_fft={n_fft:6d} ({n_fft*DT/tau_max:4.1f}*tau) "
                f"max_var_SE={100*max(var_ses.values()):.2f}% (5s={100*GATE3_Z_SIGMA*max(var_ses.values()):.1f}%)"
            )

    print(f"\nTotal ticks across 9 (h,V) cases (1 severity):  {total_ticks_9cases:,}")
    print(f"Total ticks across all 27 (h,V,sev) cases:      {3 * total_ticks_9cases:,}")
    print(f"\nWorst-case 1-sigma SE and {GATE3_Z_SIGMA:.1f}-sigma statistical bounds across all 27 cases:")
    print(f"  Variance (rel):           1s = {100*max_var_se:.2f}%,   5s = {100*GATE3_Z_SIGMA*max_var_se:.2f}%")
    print(f"  ACF (abs rho):            1s = {max_acf_se:.4f},  5s = {GATE3_Z_SIGMA*max_acf_se:.4f}")
    for bi, name in enumerate(["Band 0 (below wc)", "Band 1 (at wc)   ", "Band 2 (above wc)"]):
        print(
            f"  {name}:        1s = {100*max_band_se[bi]:.2f}%,  "
            f"5s = {100*GATE3_Z_SIGMA*max_band_se[bi]:.2f}%,  "
            f"max_hann_bin_bias = {100*max_band_hann_bias[bi]:.2f}%"
        )
    print(f"  Indep cross-corr (abs):   1s = {max_indep_cc_se:.4f},  5s = {GATE3_Z_SIGMA*max_indep_cc_se:.4f}")
    print(f"  Coupled cross-corr (abs): 1s = {max_coupled_cc_se:.4f},  5s = {GATE3_Z_SIGMA*max_coupled_cc_se:.4f}")

    # 3. Print exact coupled cross-correlations rho_qw and rho_rv across all 9 cases
    print("\n--- Coupled Cross-Correlations (q-w positive, r-v negative) ---")
    for h_ft in [10.0, 300.0, 3000.0]:
        p = dryden_params(h_ft, 2.0 / 3.0)
        for v in [5.0, 30.0, 60.0]:
            cs = analytic_continuous_stats(p, v, TRAINER_WING_SPAN_M)
            ds = build_combined_discrete_system(p, v, TRAINER_WING_SPAN_M, DT)
            nu = ds["nu"]
            Rvr, _ = discrete_stats_for_block(ds["vr"], nu, [])
            Rwq, _ = discrete_stats_for_block(ds["wq"], nu, [])
            rho_qw_c = cs["cov_qw"] / math.sqrt(cs["q"]["var"] * cs["w"]["var"])
            rho_qw_d = Rwq[0][1] / math.sqrt(Rwq[0][0] * Rwq[1][1])
            rho_rv_c = cs["cov_rv"] / math.sqrt(cs["r"]["var"] * cs["v"]["var"])
            rho_rv_d = Rvr[0][1] / math.sqrt(Rvr[0][0] * Rvr[1][1])
            print(
                f"  h={h_ft:4.0f}ft V={v:4.1f}: "
                f"rho_qw cont={rho_qw_c:+.5f} disc={rho_qw_d:+.5f} (diff={rho_qw_d-rho_qw_c:+.5f}) | "
                f"rho_rv cont={rho_rv_c:+.5f} disc={rho_rv_d:+.5f} (diff={rho_rv_d-rho_rv_c:+.5f})"
            )

    return 0


if __name__ == "__main__":
    sys.exit(main())
