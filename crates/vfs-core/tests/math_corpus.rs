use serde_json::Value;
use vfs_core::math::hypot;

fn decode(value: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(value.as_str().expect("hex input"), 16).expect("valid f64 bits"))
}
#[test]
fn libm_and_v8_math_corpus() {
    let document: Value =
        serde_json::from_str(include_str!("math-vectors.json")).expect("valid frozen corpus");
    let mut exact = 0;
    let mut total = 0;
    for row in document["vectors"].as_array().expect("vector array") {
        let input: Vec<f64> = row["input"].as_array().expect("inputs").iter().map(decode).collect();
        let op = row["operation"].as_str().expect("operation");
        let expected = decode(&row["output"]);
        let actual = match op {
            "hypot" => hypot(&input),
            "pow" => vfs_core::fdlibm::pow(input[0], input[1]),
            "sin" => vfs_core::fdlibm::sin(input[0]),
            "cos" => vfs_core::fdlibm::cos(input[0]),
            "exp" => vfs_core::fdlibm::exp(input[0]),
            "log" => vfs_core::fdlibm::log(input[0]),
            "sqrt" => vfs_core::fdlibm::sqrt(input[0]),
            "tanh" => vfs_core::fdlibm::tanh(input[0]),
            "asin" => vfs_core::fdlibm::asin(input[0]),
            other => panic!("unexpected corpus operation {other}"),
        };
        total += 1;
        if expected.is_nan() {
            assert!(actual.is_nan());
            exact += 1;
            continue;
        }
        if actual.to_bits() == expected.to_bits() {
            exact += 1;
            continue;
        }
        assert_eq!(actual.to_bits(), expected.to_bits(), "{op} {input:?}");
    }
    assert_eq!(exact, total, "original math corpus must be bit-exact");
    println!("V8 corpus: {exact}/{total} bit-exact");
}
