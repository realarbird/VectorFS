//! A digest of what the evaluator returned while a test ran: every evaluation's force, moment,
//! warning and residuals, every target and time constant, and what the gates that evaluate
//! nothing read from the definition (m7-calibration-gates-rerun.md, check C4). Test-only. A gate that prints only its verdict shows by it which model it
//! evaluated.
//!
//! It's a sum over the evaluations, so it doesn't depend on the order threads run them in. A
//! thread that works for a tapped one enters its tap with [`enter`].
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::evaluate::{Failure, Output};

#[derive(Default)]
pub(crate) struct Tap {
    count: AtomicU64,
    sum: AtomicU64,
}

std::thread_local! {
    static TAP: RefCell<Option<Arc<Tap>>> = const { RefCell::new(None) };
}

/// This thread's tap, for a thread it spawns.
pub(crate) fn current() -> Option<Arc<Tap>> {
    TAP.with(|t| t.borrow().clone())
}

/// Runs `f` with `tap` as this thread's, and puts back the one before it, on a panic too.
pub(crate) fn enter<R>(tap: Option<Arc<Tap>>, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Arc<Tap>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            TAP.with(|t| *t.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(TAP.with(|t| t.replace(tap)));
    f()
}

/// Runs `f`, and returns its result, how many evaluations and targets it made, and their digest.
pub(crate) fn tapped<R>(f: impl FnOnce() -> R) -> (R, u64, u64) {
    let tap = Arc::new(Tap::default());
    let r = enter(Some(tap.clone()), f);
    (r, tap.count.load(Ordering::SeqCst), tap.sum.load(Ordering::SeqCst))
}

/// Adds one evaluation's words, by FNV-1a over their bytes.
fn add(words: impl Iterator<Item = f64>) {
    TAP.with(|t| {
        if let Some(tap) = t.borrow().as_ref() {
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for b in words.flat_map(|x| x.to_bits().to_le_bytes()) {
                hash = (hash ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
            }
            tap.count.fetch_add(1, Ordering::SeqCst);
            tap.sum.fetch_add(hash, Ordering::SeqCst);
        }
    });
}

/// One evaluation, or that it failed closed.
pub(super) fn evaluation(r: &Result<Output, Failure>) {
    match r {
        Ok(o) => {
            let solves = o.solves.iter().map(|s| s.residual);
            add(o.force.iter().chain(&o.moment).copied().chain([o.warning]).chain(solves));
        }
        Err(f) => add(std::iter::once(f64::from_bits(f.system as u64 + 1))),
    }
}

/// One set of a run's numbers: targets and time constants, or what a gate that evaluates nothing
/// read from the definition.
pub(super) fn values<'a>(values: impl Iterator<Item = &'a f64>) {
    add(values.copied());
}

mod tests {
    use super::*;

    /// The digest is the evaluations', whatever thread ran them; it's empty with no tap; and a
    /// panic inside puts back the tap before it.
    #[test]
    fn the_tap_counts_across_threads_and_ends_with_its_run() {
        let words = |x: f64| add([x, -x].into_iter());
        let (_, n, one) = tapped(|| [1.0, 2.0, 3.0].map(words));
        assert_eq!(n, 3);
        let (_, n, threads) = tapped(|| {
            let tap = current();
            std::thread::scope(|s| {
                for x in [3.0, 1.0, 2.0] {
                    let tap = tap.clone();
                    s.spawn(move || enter(tap, || words(x)));
                }
            });
        });
        assert_eq!((n, threads), (3, one));
        let (_, n, other) = tapped(|| [1.0, 2.0, 3.000_000_1].map(words));
        assert_eq!(n, 3);
        assert_ne!(other, one, "another value, another digest");
        assert!(std::panic::catch_unwind(|| tapped(|| panic!("a gate fails"))).is_err());
        assert!(current().is_none(), "nothing is tapped after a run that panics");
    }
}
