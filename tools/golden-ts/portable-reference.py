#!/usr/bin/env python3
"""Rebuild the independent, non-contracted V8 C/decimal math reference."""
import argparse
import decimal
import json
import math
import pathlib
import struct
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
TESTS = ROOT / "crates/vfs-core/tests"


def value(bits):
    return struct.unpack(">d", bytes.fromhex(bits))[0]


def bits(number):
    return struct.pack(">d", number).hex()


def power(x, y, special):
    # Preserve ECMAScript NaN, infinity, zero, and negative-domain conventions.
    if not math.isfinite(x) or not math.isfinite(y) or x == 0 or (x < 0 and not y.is_integer()):
        return special
    if y == 0:
        return bits(1.0)
    negative = x < 0 and int(y) % 2 == 1
    mantissa, exponent = math.frexp(abs(x))
    if mantissa == 0.5 and y.is_integer():
        e = (exponent - 1) * int(y)
        try:
            result = math.ldexp(1.0, e) if e >= -1074 else 0.0
        except OverflowError:
            result = math.inf
    else:
        with decimal.localcontext() as ctx:
            ctx.prec = 150
            ctx.Emax = 999999999
            ctx.Emin = -999999999
            result = float(ctx.power(decimal.Decimal.from_float(abs(x)), decimal.Decimal.from_float(y)))
    return bits(-result if negative else result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="replace the checked-in reference; otherwise verify it")
    args = parser.parse_args()
    rows = json.loads((TESTS / "fdlibm-edges.json").read_text())["vectors"]
    with tempfile.TemporaryDirectory(prefix="vectorfs-math-") as directory:
        executable = pathlib.Path(directory) / "reference"
        subprocess.run(["clang++", "-std=c++20", "-O2", "-ffp-contract=off", "-fno-fast-math",
                        str(pathlib.Path(__file__).with_name("v8-reference.cc")), "-o", str(executable)], check=True)
        inputs = "\n".join(" ".join([row["operation"], row["input"][0],
                                    row["input"][1] if len(row["input"]) > 1 else "0000000000000000"])
                           for row in rows) + "\n"
        outputs = subprocess.run([str(executable)], input=inputs, text=True, capture_output=True, check=True).stdout.splitlines()
    assert len(outputs) == len(rows)
    for index, row in enumerate(rows):
        if row["operation"] == "pow":
            outputs[index] = power(*map(value, row["input"]), row["output"])
        if math.isnan(value(outputs[index])):
            outputs[index] = "7ff8000000000000"
    path = TESTS / "fdlibm-portable-expected.json"
    document = {
        "schemaVersion": 1,
        "source": "Node v26.7.0 deps/v8/src/base/ieee754.cc",
        "sourceSha256": "badd30a2643ed785dcfbbce42f95c2522ccea3605cd39e2933467688aae1de14",
        "nonPow": "Pinned V8 C source compiled with clang++ -O2 -ffp-contract=off -fno-fast-math; IEEE sqrt/scalbn",
        "pow": "Python decimal, 150 digits, exact binary float inputs; exact power-of-two integer ties handled explicitly",
        "outputs": outputs,
    }
    if args.write:
        path.write_text(json.dumps(document, indent=2) + "\n")
    else:
        expected = json.loads(path.read_text())
        for index, (actual, wanted) in enumerate(zip(outputs, expected["outputs"], strict=True)):
            assert actual == wanted or (math.isnan(value(actual)) and math.isnan(value(wanted))), f"#{index} {rows[index]}: {actual} != {wanted}"
        assert {k: v for k, v in document.items() if k != "outputs"} == {k: v for k, v in expected.items() if k != "outputs"}
    print(f"{len(outputs)} independent reference vectors {'written' if args.write else 'verified'}")


if __name__ == "__main__":
    main()
