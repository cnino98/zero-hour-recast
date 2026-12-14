#!/usr/bin/env python3
"""Compare the active pinned Fast_Slerp and production Rust at the binary32 cutoff."""
import os
from pathlib import Path
import subprocess
import tempfile

import reference_support
from native_real_reference import function
from w3d_animation_reference import quaternion_math


def native():
    return "\n".join([
        quaternion_math(),
        """int main() {
 WWMath::Init();
 unsigned z, w, t;
 while (std::cin >> z >> w >> t) {
   Quaternion result;
   Fast_Slerp(result, {0,0,0,1}, {0,0,std::bit_cast<float>(z),std::bit_cast<float>(w)},
              std::bit_cast<float>(t));
   std::cout << std::bit_cast<unsigned>(result.Z) << ' ' << std::bit_cast<unsigned>(result.W) << '\\n';
 }
}""",
    ])


def rust():
    path = reference_support.PROJECT / "crates/generals-assets/src/w3d/animation.rs"
    code = path.read_text()
    constants = ("SIN_TABLE_STEPS", "SIN_TABLE_LAST_INDEX", "SIN_TABLE_LENGTH",
                 "ACOS_TABLE_LAST_INDEX", "ACOS_DIRECT_THRESHOLD", "ACOS_TABLE_SCALE",
                 "FAST_SLERP_LINEAR_THRESHOLD")
    return "\n".join([
        *(reference_support.rust_constant(code, name) for name in constants),
        # Standalone rustc has no num_traits dependency. Only the final
        # narrowing of the bounded sine and acos results needs this adapter.
        """trait ToPrimitive { fn to_f32(self) -> Option<f32>; }
impl ToPrimitive for f64 { fn to_f32(self) -> Option<f32> { Some(self as f32) } }""",
        *(function(code, "fn " + name + "(") for name in ("floor_index", "fast_sin", "fast_acos", "slerp")),
        """fn main() {
 use std::io::BufRead;
 for line in std::io::stdin().lock().lines() {
   let line = line.unwrap();
   let values: Vec<_> = line.split_whitespace().map(|bits| f32::from_bits(bits.parse().unwrap())).collect();
   let q = slerp([0.,0.,0.,1.], [0.,0.,values[0],values[1]], values[2]);
   println!("{} {}", q[2].to_bits(), q[3].to_bits());
 }
}""",
    ])


def main():
    reference_support.validate_checkout()
    root = reference_support.CACHE
    root.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, TMPDIR=str(root), CLANG_MODULE_CACHE_PATH=str(root / "clang-modules"))
    # Immediately below/at/above 1.0 and inside the old wide linear interval;
    # both hemispheres and three binary-exact interpolation parameters.
    cases = [(0x39800000, w | sign, t)
             for w in (0x3f7ffff0, 0x3f7ffff8, 0x3f7fffff, 0x3f800000, 0x3f800001)
             for sign in (0, 0x80000000) for t in (0x3e800000, 0x3f000000, 0x3f400000)]
    samples = "".join(f"{z} {w} {t}\n" for z, w, t in cases)
    with tempfile.TemporaryDirectory(dir=root) as folder:
        work = Path(folder)
        outputs = []
        for suffix, source, compiler in (
            ("cpp", native(), [reference_support.compiler("CXX", "clang++"), "-std=c++20", "-ffp-contract=off"]),
            ("rs", rust(), [reference_support.compiler("RUSTC", "rustc"), "--edition=2024"]),
        ):
            path = work / ("slerp." + suffix)
            binary = work / ("slerp-" + suffix)
            path.write_text(source)
            subprocess.run([*compiler, str(path), "-o", str(binary)], env=env, check=True)
            output = subprocess.check_output([binary], input=samples, text=True, env=env)
            outputs.append(output.splitlines())
    if any(len(values) != len(cases) for values in outputs):
        raise RuntimeError("Missing slerp output")
    for case, expected, actual in zip(cases, *outputs):
        if actual != expected:
            raise RuntimeError(f"Fast_Slerp {case}: native {expected}, Rust {actual}")
    print(f"PASS: {len(cases)} Fast_Slerp binary32 cutoff and hemisphere comparisons")


if __name__ == "__main__":
    main()
