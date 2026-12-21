//! D2, the flaps' data gate (m7-strip-flaps.md, section 4): the code's table and increments,
//! computed from Report 661's reads, match the hand computation in the reads file to 1e-12 in
//! every entry. Written and committed before it runs, and run once, before the profile uses the
//! code.
use serde_json::Value;

use super::profile;

const READS: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design/m7-strip-flaps-reads.json"));

fn number(v: &Value, what: &str) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("{what} isn't a number: {v}"))
}

/// The code's entries against the hand computation's, (deflection, value) each, to 1e-12.
fn compare(name: &str, code: &[[f64; 2]], hand: &[Value], value: &str, failures: &mut Vec<String>) {
    if code.len() != hand.len() {
        failures.push(format!("{name}: {} entries in the code, {} by hand", code.len(), hand.len()));
        return;
    }
    for (c, h) in code.iter().zip(hand) {
        let want = [number(&h["deflection_rad"], "deflection_rad"), number(&h[value], value)];
        println!("{name}: code ({:.17}, {:.17}), hand ({:.17}, {:.17})", c[0], c[1], want[0], want[1]);
        for k in 0..2 {
            if (c[k] - want[k]).abs() > 1e-12 {
                failures.push(format!("{name}: code {c:?}, hand {want:?}"));
            }
        }
    }
}

#[test]
fn d2_the_codes_table_and_increments_match_the_hand_computation() {
    let reads: Value = serde_json::from_str(READS).expect("the reads file parses");
    let mut failures = Vec::new();

    // The code's constants are the reads: each of the 12 values as both passes typed it, and
    // every row of the code's read.
    let rows = profile::REPORT_661_PLAIN_FLAP;
    let values = reads["values"].as_array().expect("values");
    assert_eq!(values.len(), 12);
    for v in values {
        let (a, b) = (v["A"].as_str().expect("A"), v["B"].as_str().expect("B"));
        if a != b {
            failures.push(format!("{v}: the passes differ"));
        }
        let delta = number(&v["deflection_deg"], "deflection_deg");
        let column = v["column"].as_str().expect("column");
        let Some(row) = rows.iter().find(|r| r.0 == delta) else {
            failures.push(format!("{column} at {delta}°: no row in the code"));
            continue;
        };
        let code = if column.starts_with("c_l_max") { row.1 } else { row.2 };
        if a.parse::<f64>().expect("a number") != code {
            failures.push(format!("{column} at {delta}°: read {a}, the code's {code}"));
        }
    }
    if rows.len() * 2 != values.len() {
        failures.push(format!("the code has {} rows for {} values", rows.len(), values.len()));
    }

    let (factor, increment) = profile::report_661_flaps();
    let hand = &reads["hand_computation"];
    compare(
        "factor table",
        &factor,
        hand["factor_table"]["entries"].as_array().expect("factor entries"),
        "factor",
        &mut failures,
    );
    compare(
        "cl_max increment",
        &increment,
        hand["cl_max_increment"]["entries"].as_array().expect("increment entries"),
        "increment",
        &mut failures,
    );
    assert!(failures.is_empty(), "D2 failed:\n{}", failures.join("\n"));
}
