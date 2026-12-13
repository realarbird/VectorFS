//! The cost (m7-strip-step2.md, "The cost"), reported with the diagnostic, not gated: each
//! formulation's time per evaluation on the trainer at 16, 8 and 8, in free air and in ground
//! effect, on the cloud VM.
//!
//! - The median and p99 of 10⁴ evaluations, each timed alone, after one untimed pass over the
//!   set.
//! - The iterations run and the solves factored, summed over the three solves, per evaluation.
//! - M_C's refactorizations per evaluation, median and maximum: a solve's factorizations after
//!   its first (D refactors M_C when the set outside the attached range changes).
//! - The sets: gate 4's 87 free-air cases, and the same at h/b 0.2 and 0.5 on gate 4's ground
//!   plane. Each set is cycled to 10⁴ evaluations. Not h/b 0.1: the trainer's wing is at about
//!   0.19 b on the gear, so there the fin's root is at a strike, which isn't the production
//!   cost.
//! - Allocations aren't counted here (the lead's answer 3, 13 December): they're counted at
//!   admission through the public path, as `m7_wind_alloc.rs` does. A counting allocator in
//!   the library would be its first `unsafe`, and it would count every parallel test's.
use std::hint::black_box;
use std::time::Instant;
use vfs_core::flight_model::StripAerodynamicsDefinition;

use super::cases::{Case, at_counts, gate_4, input, named};
use super::evaluate::{Input, Scratch, Settings, evaluate};
use super::geometry::{Prepared, prepare};

/// The number of evaluations timed in each set.
pub(crate) const EVALUATIONS: usize = 10_000;

/// One formulation's cost on one set.
#[derive(Clone, Debug)]
pub(crate) struct Cost {
    pub(crate) evaluations: usize,
    /// Median, p99 and the largest, µs.
    pub(crate) time_us: [f64; 3],
    /// Median and largest, per evaluation.
    pub(crate) iterations: [u32; 2],
    pub(crate) factorizations: [u32; 2],
    pub(crate) refactorizations: [u32; 2],
}

fn median_max(mut v: Vec<u32>) -> [u32; 2] {
    v.sort_unstable();
    [v[v.len() / 2], v[v.len() - 1]]
}

/// `evaluations` evaluations cycling through `inputs`, each timed alone.
pub(crate) fn cost(p: &Prepared, settings: &Settings, inputs: &[Input], evaluations: usize) -> Cost {
    let mut scratch = Scratch::new(p);
    for s in inputs {
        black_box(evaluate(p, settings, s, &mut scratch));
    }
    let mut times = Vec::with_capacity(evaluations);
    let (mut iterations, mut factorizations, mut refactorizations) =
        (Vec::with_capacity(evaluations), Vec::with_capacity(evaluations), Vec::with_capacity(evaluations));
    for i in 0..evaluations {
        let s = &inputs[i % inputs.len()];
        let start = Instant::now();
        let out = black_box(evaluate(p, settings, black_box(s), &mut scratch));
        times.push(start.elapsed().as_secs_f64() * 1e6);
        iterations.push(out.solves.iter().map(|r| r.iterations).sum());
        factorizations.push(out.solves.iter().map(|r| r.factorizations).sum());
        refactorizations.push(out.solves.iter().map(|r| r.factorizations.saturating_sub(1)).sum());
    }
    times.sort_by(f64::total_cmp);
    let p99 = times[((0.99 * evaluations as f64).ceil() as usize).max(1) - 1];
    Cost {
        evaluations,
        time_us: [times[evaluations / 2], p99, times[evaluations - 1]],
        iterations: median_max(iterations),
        factorizations: median_max(factorizations),
        refactorizations: median_max(refactorizations),
    }
}

/// The cost's sets: gate 4's free-air cases, and the same in ground effect.
pub(crate) fn sets() -> [(&'static str, Vec<Case>); 2] {
    let free: Vec<Case> = gate_4().into_iter().filter(|c| c.height.is_none()).collect();
    let ground = [0.2, 0.5]
        .iter()
        .flat_map(|&h| free.iter().map(move |c| named(Case { height: Some(h), ..c.clone() })))
        .collect();
    [("free air", free), ("ground effect", ground)]
}

/// The formulations the cost reports: B, and D at each damping.
pub(crate) fn formulations() -> [(&'static str, Settings); 4] {
    [
        ("B", Settings::bounded()),
        ("D at ω 0.05", Settings::damped(0.05)),
        ("D at ω 0.1", Settings::damped(0.1)),
        ("D at ω 0.2", Settings::damped(0.2)),
    ]
}

/// The cost's table on a definition at 16, 8 and 8, printed and returned.
pub(crate) fn table(
    d: &StripAerodynamicsDefinition,
    wing_area: f64,
    evaluations: usize,
) -> Vec<(String, Cost)> {
    let p = prepare(&at_counts(d, 16, 8, 8), wing_area).unwrap();
    let mut rows = Vec::new();
    for (set, cases) in sets() {
        let inputs: Vec<Input> = cases.iter().map(|c| input(&p, c)).collect();
        for (name, settings) in formulations() {
            let c = cost(&p, &settings, &inputs, evaluations);
            println!(
                "cost, {set}, {name}, {} evaluations of {} cases: median {:.1} µs, p99 {:.1}, max {:.1}; \
                 iterations {} (max {}); factorizations {} (max {}); refactorizations {} (max {})",
                c.evaluations,
                inputs.len(),
                c.time_us[0],
                c.time_us[1],
                c.time_us[2],
                c.iterations[0],
                c.iterations[1],
                c.factorizations[0],
                c.factorizations[1],
                c.refactorizations[0],
                c.refactorizations[1],
            );
            rows.push((format!("{set}, {name}"), c));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strips::fixture::definition;

    #[test]
    fn the_cost_s_sets_are_gate_4_s_cases() {
        let [(_, free), (_, ground)] = sets();
        assert_eq!((free.len(), ground.len()), (87, 174));
    }

    /// A code check of the harness on the fixture: a fiftieth of the run's evaluations, in debug.
    #[test]
    fn the_harness_counts_each_formulation_s_work() {
        let (d, area) = definition(16, 8, 8);
        for (name, c) in table(&d, area, EVALUATIONS / 50) {
            assert_eq!(c.evaluations, 200, "{name}");
            assert!(
                c.time_us[0] > 0.0 && c.time_us[0] <= c.time_us[1] && c.time_us[1] <= c.time_us[2],
                "{name}"
            );
            assert!(c.iterations[0] >= 1 && c.factorizations[0] >= 1, "{name}");
            assert!(c.refactorizations[1] < c.factorizations[1], "{name}");
        }
    }
}
