#!/usr/bin/env python3
"""Rebuild the native chained HTree transforms used by the Rust pose regression."""
import argparse
import os
from pathlib import Path
import struct
import subprocess
import tempfile

import reference_support
from native_real_reference import function


FIXTURE = Path(__file__).parent / "fixtures/w3d-pivot-matrices.tsv"
# Each pivot is a child of the previous pivot. Order within each input is
# base translation, base quaternion, animation translation, animation quaternion.
PIVOTS = [
    (5.2, -3.57, 14.17, .13, .541, -.275, .79, -.75, 3.13, 2.71, .152, .38, .27, .86),
    (19.02, 33.54, -22.13, .756, -.099, .515, .329, 8.88, -.005, 99.104, -.463, .335, -.144, .808),
    (-.001, .00098, 650.27, .227, -.573, -.601, .523, 5.115, 27.0001, -3.75, .38, -.451, .272, .757),
    (0, 0, 0, 0, 0, 0, 1, -6.77, 2.91, 6.145, 0, 0, 0, 0),
    (3.7, -7.25, .18, -1.5, .14, .73, 2.5, .015, -.25, 11.49, -.8, -.25, .594, -.0015),
]


def native():
    math = reference_support.UPSTREAM / "Core/Libraries/Source/WWVegas/WWMath"
    matrix = (math / "matrix3d.h").read_text()
    quat = (math / "quat.h").read_text()
    return "\n".join([
        """#include <bit>
#include <cassert>
#include <cstdint>
#include <iostream>
#define WWINLINE inline
struct Vector4 {
 float X,Y,Z,W;
 void Set(float x,float y,float z,float w){X=x;Y=y;Z=z;W=w;}
 float& operator[](int i){return i==0?X:i==1?Y:i==2?Z:W;}
 const float& operator[](int i)const{return i==0?X:i==1?Y:i==2?Z:W;}
};
using Quaternion=Vector4;
struct Vector3 {float v[3];float operator[](int i)const{return v[i];}};
struct Matrix3D {
 Vector4 Row[3];
 Vector4& operator[](int i){return Row[i];}
 const Vector4& operator[](int i)const{return Row[i];}
 void Make_Identity();void Translate(const Vector3&);void postMul(const Matrix3D&);
 void mul(const Matrix3D&,const Matrix3D&);static void Multiply(const Matrix3D&,const Matrix3D&,Matrix3D*);
};""",
        function(quat, "WWINLINE Matrix3D &Build_Matrix3D("),
        *(function(matrix, prefix) for prefix in
          ("WWINLINE void Matrix3D::Make_Identity(", "WWINLINE float submul(",
           "WWINLINE void Matrix3D::Translate(const Vector3", "WWINLINE void Matrix3D::mul(",
           "WWINLINE void Matrix3D::postMul(")),
        function((math / "matrix3d.cpp").read_text(), "void Matrix3D::Multiply("),
        """int main() {
 Matrix3D parent;parent.Make_Identity();
 uint32_t bits[14];
 while(std::cin>>bits[0]) {
  for(int i=1;i<14;i++) if(!(std::cin>>bits[i]))return 1;
  float f[14];for(int i=0;i<14;i++)f[i]=std::bit_cast<float>(bits[i]);
  Matrix3D base,matrix,current;
  base.Make_Identity();base.Translate({f[0],f[1],f[2]});
  base.postMul(Build_Matrix3D({f[3],f[4],f[5],f[6]},matrix));
  Matrix3D::Multiply(parent,base,&current);
  current.Translate({f[7],f[8],f[9]});
  current.postMul(Build_Matrix3D({f[10],f[11],f[12],f[13]},matrix));
  for(int col=0;col<4;col++)for(int row=0;row<3;row++)
   std::cout<<std::bit_cast<uint32_t>(current[row][col])<<' ';
  std::cout<<'\\n';parent=current;
 }
}""",
    ])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--regenerate", action="store_true")
    args = parser.parse_args()
    reference_support.validate_checkout()
    cache = reference_support.CACHE
    cache.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, TMPDIR=str(cache), CLANG_MODULE_CACHE_PATH=str(cache / "clang-modules"))
    inputs = ["\t".join(str(struct.unpack("<I", struct.pack("<f", v))[0]) for v in row)
              for row in PIVOTS]
    with tempfile.TemporaryDirectory(dir=cache) as directory:
        path = Path(directory) / "pivot.cpp"
        executable = path.with_suffix("")
        path.write_text(native())
        subprocess.run([reference_support.compiler("CXX", "clang++"), "-std=c++20", "-ffp-contract=off",
                        str(path), "-o", str(executable)], env=env, check=True)
        output = subprocess.check_output([executable], input="\n".join(inputs)+"\n", text=True, env=env)
    rows = [sample + "\t" + "\t".join(result.split()) for sample, result in
            zip(inputs, output.splitlines(), strict=True)]
    content = "# base_t[3] base_q[4] anim_t[3] anim_q[4] native_columns[12] (binary32 bits)\n" + "\n".join(rows) + "\n"
    if args.regenerate:
        reference_support.write_fixture(FIXTURE, content)
    elif FIXTURE.read_text() != content:
        raise RuntimeError("Pinned HTree matrix results differ from the Rust pose fixture")
    print(f"PASS: {len(rows)} chained native HTree matrices, {12*len(rows)} binary32 components")


if __name__ == "__main__":
    main()
