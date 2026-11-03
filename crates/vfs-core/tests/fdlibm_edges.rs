use serde_json::Value;
use vfs_core::fdlibm;
fn number(value: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(value.as_str().expect("hex"), 16).expect("f64 bits"))
}
#[test]
fn math_matches_independent_portable_reference() {
    let doc: Value = serde_json::from_str(include_str!("fdlibm-edges.json")).expect("edge corpus");
    let rows = doc["vectors"].as_array().expect("vectors");
    let portable: Value =
        serde_json::from_str(include_str!("fdlibm-portable-expected.json")).expect("portable reference");
    let mut node_differences = 0;
    let mut mismatches = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let x: Vec<f64> = row["input"].as_array().expect("inputs").iter().map(number).collect();
        let op = row["operation"].as_str().expect("operation");
        let want = number(&portable["outputs"][index]);
        let node = number(&row["output"]);
        let got = match op {
            "sin" => fdlibm::sin(x[0]),
            "cos" => fdlibm::cos(x[0]),
            "tan" => fdlibm::tan(x[0]),
            "asin" => fdlibm::asin(x[0]),
            "acos" => fdlibm::acos(x[0]),
            "atan" => fdlibm::atan(x[0]),
            "atan2" => fdlibm::atan2(x[0], x[1]),
            "exp" => fdlibm::exp(x[0]),
            "log" => fdlibm::log(x[0]),
            "sqrt" => fdlibm::sqrt(x[0]),
            "pow" => fdlibm::pow(x[0], x[1]),
            _ => panic!("unknown operation"),
        };
        if got.to_bits() != node.to_bits() && !(got.is_nan() && node.is_nan()) {
            node_differences += 1;
        }
        if !(got.to_bits() == want.to_bits() || want.is_nan() && got.is_nan()) {
            mismatches.push(format!(
                "#{index} {op} {x:?}: expected {:016x}, actual {:016x}",
                want.to_bits(),
                got.to_bits()
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} / {} mismatches:\n{}",
        mismatches.len(),
        rows.len(),
        mismatches.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
    println!(
        "{} portable reference vectors exact (NaN payloads excluded); {node_differences} default-Node platform rounding differences",
        rows.len()
    );
}

#[test]
fn explicit_oracle_trig_matches_recorded_node() {
    let doc: Value = serde_json::from_str(include_str!("fdlibm-edges.json")).expect("edges");
    let mut mismatches = Vec::new();
    let mut total = 0;
    for row in doc["vectors"].as_array().expect("vectors") {
        let x: Vec<f64> = row["input"].as_array().expect("input").iter().map(number).collect();
        let got = match row["operation"].as_str().expect("op") {
            "sin" => fdlibm::oracle::sin(x[0]),
            "cos" => fdlibm::oracle::cos(x[0]),
            "atan" => fdlibm::oracle::atan(x[0]),
            "atan2" => fdlibm::oracle::atan2(x[0], x[1]),
            _ => continue,
        };
        total += 1;
        let want = number(&row["output"]);
        if got.to_bits() != want.to_bits() && !(got.is_nan() && want.is_nan()) {
            mismatches.push(format!(
                "{} {:?}: {:016x} vs {:016x}",
                row["operation"],
                x,
                got.to_bits(),
                want.to_bits()
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} / {total} mismatches: {}",
        mismatches.len(),
        mismatches.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
    println!("{total} explicit-contraction trig vectors match default Node exactly");
}
