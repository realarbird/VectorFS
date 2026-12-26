//! Gate S7 (docs/design/m7-section-past-90-plan.md, "The trial, exactly"): GG2's starts with the strips and
//! the wind from 90 to 270°, at rest and moving with the wind.
use super::super::section_past_90::trial;
use super::*;

/// GG2's numbers of its starts with the strips and the wind from behind.
fn from_behind() -> Vec<usize> {
    let behind = |k: &usize| {
        let [strips, _, _, _, from] = digits(*k, [2, 2, 2, 4, 48]);
        strips == 1 && (90.0..=270.0).contains(&(7.5 * from as f64 + 3.75))
    };
    (0..1536).filter(behind).collect()
}

#[test]
fn half_of_gg2_s_starts_with_the_strips_are_from_behind() {
    assert_eq!(from_behind().len(), 384);
}

#[test]
#[ignore = "the section past 90°'s gate S7, 768 starts of 20 s: by hand, in release"]
fn gate_s7_parked_in_a_wind_from_behind() {
    println!("S7 on {:?} and {:?}", super::super::jump_180::chosen(), trial());
    let starts = from_behind();
    gate("S7, at rest", None, starts.len(), |k| gg2(starts[k]));
    gate("S7, moving with the wind", None, starts.len(), |k| drifting(|| gg2(starts[k])));
}
