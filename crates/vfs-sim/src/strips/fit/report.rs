//! The fitting tool's report and parameter file (docs/design/m7-calibration-fit.md, sections 3
//! and 5): text and JSON made from a run's own numbers, so a run that repeats, repeats them.
use std::fmt::Write;

use vfs_core::math::{DEG, Vec3, add, dot, sub};

use super::super::evaluate::Downwash;
use super::super::flight::Harness;
use super::optimizer::{Fitted, singular_values};
use super::rows::{self, Prediction};
use super::{NAMES, PARAMETERS};
use crate::aerodynamics::evaluate_forces;

/// A run's rows beside what they're fitted to, at the start and at the end.
pub(super) struct Run<'a> {
    pub(super) title: &'a str,
    pub(super) observed: &'a [f64],
    pub(super) start: &'a [Prediction],
    pub(super) end: &'a [Prediction],
    pub(super) fitted: &'a Fitted,
    /// The harness at the fitted values, for the intermediate forces.
    pub(super) harness: &'a Harness,
}

pub(super) fn report(run: &Run) -> Result<String, String> {
    let mut out = String::new();
    let w = &mut out;
    let f = run.fitted;
    let io = |e: std::fmt::Error| e.to_string();
    writeln!(w, "{}", run.title).map_err(io)?;
    let prior: f64 = f.prior.iter().sum();
    writeln!(w, "phi {:.9e}: data {:.9e}, prior {prior:.9e}", f.data + prior, f.data).map_err(io)?;
    let accepted = f.iterates.iter().filter(|i| i.accepted).count() - 1;
    writeln!(w, "stopped by {:?} after {} trials, {accepted} accepted", f.stop, f.iterates.len() - 1)
        .map_err(io)?;

    writeln!(
        w,
        "\nrows: source | unit | observed | u | start | end | residual at the start | at the end | note"
    )
    .map_err(io)?;
    let r0 = rows::residuals(run.observed, run.start);
    for (i, row) in rows::rows().iter().enumerate() {
        let (o, p) = (run.observed[i], &run.end[i]);
        writeln!(
            w,
            "{} | {} | {o:.4} | {:.4} | {:.4} | {:.4} | {:+.4} | {:+.3e} | {}",
            row.source,
            row.channel.unit(),
            row.channel.u(o),
            run.start[i].value,
            p.value,
            r0[i],
            f.residuals[i],
            p.note
        )
        .map_err(io)?;
    }

    writeln!(w, "\nparameters: name | start | end | bound | sigma | its prior term's share of phi")
        .map_err(io)?;
    for (j, b) in PARAMETERS.iter().enumerate() {
        let p = f.p[j];
        let at = if p == b.low || p == b.high { " (at its bound)" } else { "" };
        let share = f.prior[j] / (f.data + prior);
        writeln!(
            w,
            "{} | {} | {p:.8}{at} | {} to {} | {} | {share:.4}",
            NAMES[j], f.iterates[0].p[j], b.low, b.high, b.sigma
        )
        .map_err(io)?;
    }

    writeln!(w, "\nthe scaled Jacobian's singular values, and the combinations along the two smallest")
        .map_err(io)?;
    let values = singular_values(&f.jacobian, &PARAMETERS);
    let list: Vec<String> = values.iter().map(|(v, _)| format!("{v:.4e}")).collect();
    writeln!(w, "{}", list.join(" ")).map_err(io)?;
    for (value, along) in &values[values.len() - 2..] {
        let parts: Vec<String> =
            along.iter().zip(NAMES).map(|(x, n)| format!("{x:+.3} {}", &n[..2])).collect();
        writeln!(w, "{value:.4e}: {}", parts.join(" ")).map_err(io)?;
    }

    writeln!(w, "\ntrials: phi | lambda | accepted | the parameters").map_err(io)?;
    for i in &f.iterates {
        let phi = i.phi.map_or("a row failed".to_owned(), |v| format!("{v:.9e}"));
        let p: Vec<String> = i.p.iter().map(|x| format!("{x:.6}")).collect();
        writeln!(w, "{phi} | {:.0e} | {} | {}", i.lambda, i.accepted, p.join(" ")).map_err(io)?;
    }
    forces(run.harness, w)?;
    Ok(out)
}

/// Each steady row's lift and drag, N: the strips' by surface, with the body's and the
/// propeller's thrust, beside the legacy's airframe at the same state.
fn forces(h: &Harness, w: &mut String) -> Result<(), String> {
    let io = |e: std::fmt::Error| e.to_string();
    writeln!(
        w,
        "\nforces at each steady row, N: source | alpha, deg | thrust | drag: wing, tail, fin, body, sum, \
         the legacy's | lift: wing, tail, sum, the legacy's"
    )
    .map_err(io)?;
    for (source, env, s, c) in rows::steady(h)? {
        let mut scratch = h.scratch();
        let m = h.initial_memory(&env, &s, &c, &mut scratch).map_err(|e| e.to_string())?;
        let (f, out) =
            h.forces(&env, &s, &c, Downwash::Lagged(&m), &mut scratch).map_err(|e| e.to_string())?;
        let along = [f.alpha.cos(), 0.0, f.alpha.sin()];
        let up = [f.alpha.sin(), 0.0, -f.alpha.cos()];
        let systems: [Vec3; 3] = std::array::from_fn(|k| {
            scratch.work[k].records.iter().fold([0.0; 3], |t, r| add(t, add(r.lift, r.drag)))
        });
        let body = systems.iter().fold(out.force, |t, x| sub(t, *x));
        let legacy = evaluate_forces(&s, &c, &env, &h.a).map_err(|e| e.to_string())?;
        let airframe = sub(legacy.force, [legacy.thrust, 0.0, 0.0]);
        let drag = |x: Vec3| -dot(x, along);
        writeln!(
            w,
            "{source} | {:.3} | {:.1} | {:.1} {:.1} {:.1} {:.1} {:.1}, {:.1} | {:.0} {:.0} {:.0}, {:.0}",
            f.alpha / DEG,
            f.thrust,
            drag(systems[0]),
            drag(systems[1]),
            drag(systems[2]),
            drag(body),
            drag(out.force),
            drag(airframe),
            dot(systems[0], up),
            dot(systems[1], up),
            dot(out.force, up),
            dot(airframe, up)
        )
        .map_err(io)?;
    }
    Ok(())
}

/// The parameter file (section 3): each value with its estimate, bound and σ, the commit and run
/// it came from, and what its drag stands for (item 11).
pub(super) fn parameter_file(commit: &str, run: &str, p: &[f64]) -> String {
    let parameters: Vec<_> = PARAMETERS
        .iter()
        .zip(NAMES)
        .zip(p)
        .map(|((b, name), value)| {
            serde_json::json!({
                "name": name, "value": value, "estimate": b.estimate, "low": b.low, "high": b.high,
                "sigma": b.sigma,
            })
        })
        .collect();
    let file = serde_json::json!({
        "commit": commit,
        "run": run,
        "drag": "fitted to handbook rows flown with speed fairings; no row is corrected for them",
        "parameters": parameters,
    });
    serde_json::to_string_pretty(&file).expect("the parameter file") + "\n"
}
