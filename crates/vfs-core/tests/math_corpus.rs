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
            "pow" => libm::pow(input[0], input[1]),
            "sin" => libm::sin(input[0]),
            "cos" => libm::cos(input[0]),
            "exp" => libm::exp(input[0]),
            "log" => libm::log(input[0]),
            "sqrt" => libm::sqrt(input[0]),
            "tanh" => libm::tanh(input[0]),
            "asin" => libm::asin(input[0]),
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
        assert!(expected.is_finite() && actual.is_finite(), "{op} {input:?}: {actual} vs {expected}");
        if op == "hypot" {
            assert_eq!(actual.to_bits(), expected.to_bits(), "V8 hypot arithmetic must be exact: {input:?}");
        }
        println!("{op} {input:?}: expected {:016x}, actual {:016x}", expected.to_bits(), actual.to_bits());
        let error = libm::fabs(actual - expected);
        assert!(
            error <= 1e-13 * libm::fmax(libm::fabs(expected), 1e-300),
            "{op} {input:?}: {actual} vs {expected}, error {error}"
        );
    }
    println!("V8/libm corpus: {exact}/{total} bit-exact; remaining results within fixed relative 1e-13");
}
