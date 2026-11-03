//! Independent Node 26.7 kernel vectors and the explicitly approved portable-pow policy.
use serde_json::Value;
use vfs_core::fdlibm::oracle;
fn bits(value: &Value) -> u64 {
    u64::from_str_radix(value.as_str().expect("hex f64"), 16).expect("binary64")
}
#[test]
fn world_oracle_kernels_match_node_and_portable_pow_policy() {
    let doc: Value = serde_json::from_str(include_str!("oracle-world-math.json")).unwrap();
    assert_eq!(doc["oracle"]["node"], "v26.7.0");
    assert_eq!(doc["oracle"]["platform"], "darwin");
    let rows = doc["vectors"].as_array().unwrap();
    let exceptions = doc["powPolicy"]["platformDifferences"].as_array().unwrap();
    assert_eq!(exceptions.len(), 4);
    assert!(rows.len() > 8000);
    let mut mismatches = Vec::new();
    let mut differences = 0;
    for (index, row) in rows.iter().enumerate() {
        let op = row["op"].as_str().unwrap();
        let input = row["input"].as_array().unwrap();
        let x = f64::from_bits(bits(&input[0]));
        let got = match op {
            "tan" => oracle::tan(x),
            "asinh" => oracle::asinh(x),
            "sinh" => oracle::sinh(x),
            "pow" => oracle::pow(x, f64::from_bits(bits(&input[1]))),
            _ => panic!("unknown operation {op}"),
        };
        let node = bits(&row["output"]);
        let exception =
            (op == "pow").then(|| exceptions.iter().find(|e| e["input"] == row["input"])).flatten();
        let want = if let Some(exception) = exception {
            assert_eq!(node, bits(&exception["node"]));
            assert_eq!(bits(&exception["portable"]).abs_diff(node), 1);
            differences += 1;
            bits(&exception["portable"])
        } else {
            node
        };
        if got.to_bits() != want && !(got.is_nan() && f64::from_bits(want).is_nan()) {
            mismatches
                .push(format!("#{index} {op} {input:?}: got {:016x}, expected {want:016x}", got.to_bits()));
        }
    }
    assert_eq!(differences, 4, "all four independently checked pow differences must be exercised");
    assert!(
        mismatches.is_empty(),
        "{} mismatches / {} vectors:\n{}",
        mismatches.len(),
        rows.len(),
        mismatches.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
    println!(
        "{} exact oracle vectors; four explicit host-pow differences use independent Decimal results",
        rows.len()
    );
}
