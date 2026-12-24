//! The fitting tool's optimizer (docs/design/m7-calibration-fit.md, section 4): a projected
//! Levenberg–Marquardt over bounded parameters with a pull toward each estimate, in fixed order
//! and with no time or randomness, so a run repeats to the bit.
//!
//! Φ(p) = Σ rᵢ(p)² + w Σ ((pⱼ − p0ⱼ) / σⱼ)², w 1 in a real fit and 0 in gate F5.

/// A parameter's estimate, bounds and prior σ.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bounded {
    pub(crate) estimate: f64,
    pub(crate) low: f64,
    pub(crate) high: f64,
    pub(crate) sigma: f64,
}

impl Bounded {
    /// The Jacobian's step, by the fit's method.
    pub(crate) fn step(&self, method: &Method) -> f64 {
        method.step * (self.high - self.low)
    }

    pub(crate) fn clamped(&self, x: f64) -> f64 {
        x.max(self.low).min(self.high)
    }
}

/// What differs between the two fits, by how smooth their rows are.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Method {
    /// The Jacobian's step, as a part of each bound's width.
    pub(crate) step: f64,
    /// It stops at the first accepted step whose relative decrease in Φ is under this.
    pub(crate) smallest_decrease: f64,
}

/// The air fit's (section 4).
pub(crate) const SMOOTH: Method = Method { step: 1e-3, smallest_decrease: 1e-9 };

const LAMBDA_START: f64 = 1e-3;
const LAMBDA_FACTOR: f64 = 10.0;
/// Every trial step counts, accepted or not.
const MOST_ITERATIONS: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Stop {
    SmallDecrease,
    Iterations,
    /// Every parameter sits at a bound with its gradient pointing out.
    AllHeld,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Iterate {
    pub(crate) p: Vec<f64>,
    /// None where a row failed at the trial.
    pub(crate) phi: Option<f64>,
    pub(crate) lambda: f64,
    pub(crate) accepted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Fitted {
    pub(crate) p: Vec<f64>,
    pub(crate) residuals: Vec<f64>,
    /// ∂r/∂p at `p`, one column per parameter.
    pub(crate) jacobian: Vec<Vec<f64>>,
    /// Φ's data part, and each parameter's prior term.
    pub(crate) data: f64,
    pub(crate) prior: Vec<f64>,
    pub(crate) stop: Stop,
    /// Every trial in order, the start first.
    pub(crate) iterates: Vec<Iterate>,
}

/// `one` of each of 0 to `count` − 1, on `threads`, put back in order: as one thread gives them,
/// if each reads nothing the others write.
pub(crate) fn in_order<T: Send>(count: usize, threads: usize, one: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut done: Vec<(usize, T)> = std::thread::scope(|scope| {
        let work = || {
            let mut mine = vec![];
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= count {
                    return mine;
                }
                mine.push((i, one(i)));
            }
        };
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        workers.into_iter().flat_map(|w| w.join().expect("a row's thread")).collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, x)| x).collect()
}

/// As many threads as the machine has.
pub(crate) fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

fn sum_of_squares(v: &[f64]) -> f64 {
    v.iter().fold(0.0, |s, x| s + x * x)
}

/// x of A x = b for a symmetric positive definite A, by Cholesky; None if a pivot isn't
/// positive.
pub(crate) fn cholesky(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let s = (0..j).fold(a[i][j], |s, k| s - l[i][k] * l[j][k]);
            if i == j {
                if !(s > 0.0 && s.is_finite()) {
                    return None;
                }
                l[i][i] = s.sqrt();
            } else {
                l[i][j] = s / l[j][j];
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in 0..n {
        x[i] = (0..i).fold(b[i], |s, k| s - l[i][k] * x[k]) / l[i][i];
    }
    for i in (0..n).rev() {
        x[i] = (i + 1..n).fold(x[i], |s, k| s - l[k][i] * x[k]) / l[i][i];
    }
    Some(x)
}

/// The central-difference Jacobian at `p`, one column per parameter, each step `scale` times
/// the parameter's own (1 in the fit; F6 halves it). A point past a bound is brought back to it,
/// and the difference is over the distance left, so at a bound it's one-sided.
pub(crate) fn jacobian(
    method: &Method,
    bounds: &[Bounded],
    p: &[f64],
    scale: f64,
    rows: &mut impl FnMut(&[f64]) -> Result<Vec<f64>, String>,
) -> Result<Vec<Vec<f64>>, String> {
    let mut columns = Vec::with_capacity(p.len());
    for (j, b) in bounds.iter().enumerate() {
        let h = b.step(method) * scale;
        let mut at = |x: f64| {
            let mut q = p.to_vec();
            q[j] = x;
            rows(&q).map_err(|e| format!("the Jacobian's parameter {j} at {x}: {e}"))
        };
        let (high, low) = (b.clamped(p[j] + h), b.clamped(p[j] - h));
        // Inside the bounds the distance is 2h, not the rounded points' own.
        let distance = if high == p[j] + h && low == p[j] - h { 2.0 * h } else { high - low };
        let (above, below) = (at(high)?, at(low)?);
        columns.push(above.iter().zip(&below).map(|(a, b)| (a - b) / distance).collect());
    }
    Ok(columns)
}

/// Fits from `start`. A row that fails at the start or in a Jacobian ends the run with its
/// text; at a trial step it rejects the step, as a rise in Φ does.
pub(crate) fn fit(
    method: &Method,
    bounds: &[Bounded],
    start: &[f64],
    prior_weight: f64,
    mut rows: impl FnMut(&[f64]) -> Result<Vec<f64>, String>,
) -> Result<Fitted, String> {
    let priors = |p: &[f64]| -> Vec<f64> {
        p.iter()
            .zip(bounds)
            .map(|(x, b)| {
                let z = (x - b.estimate) / b.sigma;
                prior_weight * z * z
            })
            .collect()
    };
    let total = |r: &[f64], p: &[f64]| priors(p).iter().fold(sum_of_squares(r), |s, x| s + x);
    if start.iter().zip(bounds).any(|(x, b)| !(b.low..=b.high).contains(x)) {
        return Err("the start is outside a bound".into());
    }
    let n = bounds.len();
    let mut p = start.to_vec();
    let mut r = rows(&p).map_err(|e| format!("the start: {e}"))?;
    let mut phi = total(&r, &p);
    let mut lambda = LAMBDA_START;
    let mut iterates = vec![Iterate { p: p.clone(), phi: Some(phi), lambda, accepted: true }];
    let mut columns = jacobian(method, bounds, &p, 1.0, &mut rows)?;
    let mut stop = Stop::Iterations;
    for _ in 0..MOST_ITERATIONS {
        let gradient: Vec<f64> = (0..n)
            .map(|j| {
                let data = columns[j].iter().zip(&r).fold(0.0, |s, (a, b)| s + a * b);
                data + prior_weight * (p[j] - bounds[j].estimate) / (bounds[j].sigma * bounds[j].sigma)
            })
            .collect();
        // A parameter at a bound whose descent points out of it is held there for this step.
        let free: Vec<usize> = (0..n)
            .filter(|&j| {
                !(p[j] <= bounds[j].low && gradient[j] > 0.0 || p[j] >= bounds[j].high && gradient[j] < 0.0)
            })
            .collect();
        if free.is_empty() {
            stop = Stop::AllHeld;
            break;
        }
        let normal: Vec<Vec<f64>> = free
            .iter()
            .map(|&i| {
                free.iter()
                    .map(|&j| {
                        let data = columns[i].iter().zip(&columns[j]).fold(0.0, |s, (a, b)| s + a * b);
                        let prior = prior_weight / (bounds[i].sigma * bounds[i].sigma);
                        let entry = if i == j { data + prior } else { data };
                        if i == j { entry * (1.0 + lambda) } else { entry }
                    })
                    .collect()
            })
            .collect();
        let descent: Vec<f64> = free.iter().map(|&j| -gradient[j]).collect();
        let step = cholesky(&normal, &descent)
            .ok_or("the normal equations aren't positive definite: a parameter moves no row")?;
        let mut trial = p.clone();
        for (&j, d) in free.iter().zip(&step) {
            trial[j] = bounds[j].clamped(p[j] + d);
        }
        let result = rows(&trial).ok().map(|r| {
            let phi = total(&r, &trial);
            (r, phi)
        });
        let accepted = matches!(&result, Some((_, t)) if *t < phi);
        iterates.push(Iterate { p: trial.clone(), phi: result.as_ref().map(|t| t.1), lambda, accepted });
        let Some((next, t)) = result.filter(|_| accepted) else {
            lambda *= LAMBDA_FACTOR;
            continue;
        };
        let decrease = (phi - t) / phi;
        (p, r, phi) = (trial, next, t);
        lambda /= LAMBDA_FACTOR;
        columns = jacobian(method, bounds, &p, 1.0, &mut rows)?;
        if decrease < method.smallest_decrease {
            stop = Stop::SmallDecrease;
            break;
        }
    }
    let (data, prior) = (sum_of_squares(&r), priors(&p));
    Ok(Fitted { p, residuals: r, jacobian: columns, data, prior, stop, iterates })
}

/// The singular values of the Jacobian with each column times its parameter's σ, falling, each
/// with its right singular vector: the parameter combination it measures, in σ's. By Jacobi
/// rotations on JᵀJ, a fixed number of sweeps.
pub(crate) fn singular_values(columns: &[Vec<f64>], bounds: &[Bounded]) -> Vec<(f64, Vec<f64>)> {
    let n = columns.len();
    let scaled: Vec<Vec<f64>> =
        columns.iter().zip(bounds).map(|(c, b)| c.iter().map(|x| x * b.sigma).collect()).collect();
    let mut a: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| scaled[i].iter().zip(&scaled[j]).fold(0.0, |s, (x, y)| s + x * y)).collect())
        .collect();
    let mut v: Vec<Vec<f64>> =
        (0..n).map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect()).collect();
    for _ in 0..60 {
        for i in 0..n {
            for j in i + 1..n {
                if a[i][j] == 0.0 {
                    continue;
                }
                let theta = (a[j][j] - a[i][i]) / (2.0 * a[i][j]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in &mut a {
                    let (x, y) = (row[i], row[j]);
                    (row[i], row[j]) = (c * x - s * y, s * x + c * y);
                }
                for k in 0..n {
                    let (x, y) = (a[i][k], a[j][k]);
                    (a[i][k], a[j][k]) = (c * x - s * y, s * x + c * y);
                    let (x, y) = (v[k][i], v[k][j]);
                    (v[k][i], v[k][j]) = (c * x - s * y, s * x + c * y);
                }
            }
        }
    }
    let mut out: Vec<(f64, Vec<f64>)> =
        (0..n).map(|j| (a[j][j].max(0.0).sqrt(), (0..n).map(|k| v[k][j]).collect())).collect();
    out.sort_by(|x, y| y.0.total_cmp(&x.0));
    out
}

mod tests {
    use super::*;

    fn wide(estimate: f64) -> Bounded {
        Bounded { estimate, low: -10.0, high: 10.0, sigma: 1.0 }
    }

    /// Four rows of three parameters, nonlinear, zero at (1, −2, 0.5).
    fn curved(p: &[f64]) -> Result<Vec<f64>, String> {
        let [a, b, c] = [p[0] - 1.0, p[1] + 2.0, p[2] - 0.5];
        Ok(vec![a + 0.3 * a * b, 2.0 * b - 0.2 * a * a, c + 0.1 * b * c + 0.5 * a, a - b + c * c])
    }

    #[test]
    fn it_finds_a_known_answer_of_a_nonlinear_problem() {
        let bounds = [wide(0.0); 3];
        let f = fit(&SMOOTH, &bounds, &[0.0; 3], 0.0, curved).unwrap();
        for (got, want) in f.p.iter().zip([1.0, -2.0, 0.5]) {
            assert!((got - want).abs() < 1e-9, "{:?} {:?}", f.p, f.stop);
        }
        assert!(f.data < 1e-18 && f.prior == [0.0; 3]);
    }

    /// One row k (p − q): with the prior, the minimum is the two's weighted mean.
    #[test]
    fn the_prior_pulls_as_much_as_its_sigma_says() {
        let (k, q) = (3.0, 2.0);
        let bounds = [Bounded { estimate: 1.0, low: 0.0, high: 5.0, sigma: 0.25 }];
        let f = fit(&SMOOTH, &bounds, &[1.0], 1.0, |p| Ok(vec![k * (p[0] - q)])).unwrap();
        let (data, prior) = (k * k, 1.0 / (0.25 * 0.25));
        let want = (data * q + prior * 1.0) / (data + prior);
        assert!((f.p[0] - want).abs() < 1e-8, "{} {want}", f.p[0]);
        let z = (want - 1.0) / 0.25;
        assert!((f.prior[0] - z * z).abs() < 1e-7);
    }

    /// The free minimum (2, 1) is past the first bound, 1.5. On the bound the rest solves for
    /// itself: r = (x + y − 3, x − y − 1, y − 1) at x = 1.5 is least at y = (1.5 + 0.5 + 1) / 3.
    #[test]
    fn a_parameter_stops_at_its_bound_and_the_rest_solve_for_it() {
        let mut bounds = [wide(0.0); 2];
        bounds[0].high = 1.5;
        let rows = |p: &[f64]| Ok(vec![p[0] + p[1] - 3.0, p[0] - p[1] - 1.0, p[1] - 1.0]);
        let f = fit(&SMOOTH, &bounds, &[0.0; 2], 0.0, rows).unwrap();
        assert_eq!(f.p[0], 1.5);
        assert!((f.p[1] - 1.0).abs() < 1e-8, "{:?}", f.p);
        for i in &f.iterates {
            assert!(i.p.iter().zip(&bounds).all(|(x, b)| (b.low..=b.high).contains(x)), "{i:?}");
        }
    }

    /// No row is asked for past a bound: the point there is brought back, and the difference is
    /// over what's left of the step (bus 370306e9). Inside the bounds it's the plain central one,
    /// to the bit.
    #[test]
    fn the_jacobian_stays_inside_the_bounds() {
        let bounds = [Bounded { estimate: 1.0, low: 0.0, high: 2.0, sigma: 1.0 }];
        let row = |x: f64| (0.3 * x).exp();
        let slope = |x: f64| {
            let mut rows = |p: &[f64]| {
                if (0.0..=2.0).contains(&p[0]) { Ok(vec![row(p[0])]) } else { Err(format!("at {}", p[0])) }
            };
            jacobian(&SMOOTH, &bounds, &[x], 1.0, &mut rows).expect("inside")[0][0]
        };
        let h = bounds[0].step(&SMOOTH);
        assert_eq!(slope(0.7).to_bits(), ((row(0.7 + h) - row(0.7 - h)) / (2.0 * h)).to_bits());
        for x in [0.0, 0.25 * h, 2.0 - 0.25 * h, 2.0] {
            let want = 0.3 * row(x);
            assert!((slope(x) / want - 1.0).abs() < 0.3 * h, "{x}: {} {want}", slope(x));
        }
    }

    /// Everything comes back once and in order, on any number of threads.
    #[test]
    fn the_threads_keep_the_order() {
        for threads in [1, 3, 16] {
            let got = in_order(11, threads, |i| {
                std::thread::sleep(std::time::Duration::from_millis((11 - i) as u64 % 4));
                i * i
            });
            assert_eq!(got, (0..11).map(|i| i * i).collect::<Vec<_>>());
        }
    }

    #[test]
    fn it_ends_where_every_gradient_points_out() {
        let bounds = [Bounded { estimate: 0.0, low: 0.0, high: 1.0, sigma: 1.0 }];
        let f = fit(&SMOOTH, &bounds, &[0.0], 0.0, |p| Ok(vec![p[0] + 1.0])).unwrap();
        assert_eq!((f.stop, f.p[0]), (Stop::AllHeld, 0.0));
    }

    /// The full step from 0 lands at 4, where the row fails: the step is rejected, λ grows, and
    /// the fit still ends at the edge's near side of its answer.
    #[test]
    fn a_failed_row_rejects_the_step_and_one_at_the_start_or_in_a_jacobian_ends_the_run() {
        let bounds = [wide(0.0)];
        let rows = |p: &[f64]| {
            if p[0] > 3.0 { Err("past 3".to_owned()) } else { Ok(vec![0.2 * p[0] * p[0] + p[0] - 4.0]) }
        };
        let f = fit(&SMOOTH, &bounds, &[0.0], 0.0, rows).unwrap();
        let root = (-1.0 + (1.0f64 + 4.0 * 0.2 * 4.0).sqrt()) / 0.4;
        assert!((f.p[0] - root).abs() < 1e-8, "{:?}", f.p);
        assert!(f.iterates.iter().any(|i| i.phi.is_none() && !i.accepted), "no step failed");

        let start = fit(&SMOOTH, &bounds, &[4.0], 0.0, rows).unwrap_err();
        assert!(start.starts_with("the start: past 3"), "{start}");
        let probe = fit(&SMOOTH, &bounds, &[2.99], 0.0, rows).unwrap_err();
        assert!(probe.starts_with("the Jacobian's parameter 0"), "{probe}");
    }

    #[test]
    fn a_parameter_no_row_reads_is_an_error_without_a_prior() {
        let bounds = [wide(0.0); 2];
        assert!(fit(&SMOOTH, &bounds, &[0.0; 2], 0.0, |p| Ok(vec![p[0] - 1.0])).is_err());
        let f = fit(&SMOOTH, &bounds, &[0.0; 2], 1.0, |p| Ok(vec![p[0] - 1.0])).unwrap();
        assert_eq!(f.p[1], 0.0, "and with one it stays at its estimate");
    }

    #[test]
    fn it_stops_by_its_two_rules_and_repeats_to_the_bit() {
        let bounds = [wide(0.0); 3];
        let run = || {
            let rows = |p: &[f64]| {
                curved(p).map(|mut r| {
                    r.push(1.0 + p[0]);
                    r
                })
            };
            fit(&SMOOTH, &bounds, &[0.0; 3], 1.0, rows).unwrap()
        };
        let f = run();
        assert_eq!(f, run());
        assert_eq!(f.stop, Stop::SmallDecrease);
        let phis: Vec<f64> = f.iterates.iter().filter(|i| i.accepted).map(|i| i.phi.unwrap()).collect();
        assert!(phis.windows(2).all(|w| w[1] < w[0]));
        let last = &phis[phis.len() - 2..];
        assert!((last[0] - last[1]) / last[0] < SMOOTH.smallest_decrease);
        // Never better than the start: every trial is rejected, and the count ends it.
        let mut calls = 0;
        let stuck = fit(&SMOOTH, &bounds[..1], &[0.0], 0.0, |p| {
            calls += 1;
            Ok(vec![if p[0] == 0.0 { 1.0 } else { 2.0 + p[0] }])
        })
        .unwrap();
        assert_eq!((stuck.stop, stuck.iterates.len(), stuck.p[0]), (Stop::Iterations, 41, 0.0));
        assert_eq!(calls, 1 + 2 + 40);
    }

    /// J = U diag(5, 2, 0.1) Vᵀ with V a rotation, and σ's that aren't 1.
    #[test]
    fn the_singular_values_come_back_with_their_directions() {
        let (c, s) = (0.6, 0.8);
        let v = [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]];
        let d = [5.0, 2.0, 0.1];
        let bounds = [0.5, 0.1, 2.0].map(|sigma| Bounded { sigma, ..wide(0.0) });
        let columns: Vec<Vec<f64>> =
            (0..3).map(|j| (0..3).map(|i| d[i] * v[j][i] / bounds[j].sigma).collect()).collect();
        for (k, (value, direction)) in singular_values(&columns, &bounds).into_iter().enumerate() {
            assert!((value - d[k]).abs() < 1e-12, "{value}");
            let along: f64 = (0..3).map(|j| direction[j] * v[j][k]).sum();
            assert!((along.abs() - 1.0).abs() < 1e-12, "{direction:?}");
        }
    }
}
