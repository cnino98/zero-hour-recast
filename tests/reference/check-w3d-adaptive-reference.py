#!/usr/bin/env python3
"""Regenerate binary32 adaptive-channel results with the pinned WW3D reader."""
import argparse
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile

from native_real_reference import function
import reference_support
from w3d_animation_reference import quaternion_math

FIXTURE = Path(__file__).with_name("fixtures") / "w3d-adaptive-delta.tsv"


def channel(width):
    base = [1.25] if width == 1 else [0.125, -0.25, 0.125, 0.95]
    data = bytearray(struct.pack("<IHBBf", 32, 1, width, 0 if width == 1 else 6, 0.000125))
    data.extend(struct.pack(f"<{width}f", *base))
    for packet in range(2):
        for component in range(width):
            data.append([8, 22, 45, 120][component] + packet)
            data.extend((byte * 37 + 17 * component + 23 * packet) % 256 for byte in range(8))
    data.extend(bytes(-len(data) % 4))
    return data


def native():
    root = reference_support.UPSTREAM
    directory = root / "GeneralsMD/Code/Libraries/Source/WWVegas/WW3D2"
    implementation = (directory / "motchan.cpp").read_text()
    math = (root / "Core/Libraries/Source/WWVegas/WWMath/wwmath.h").read_text()
    file_header = (directory / "w3d_file.h").read_text()
    name = "AdaptiveDeltaMotionChannelClass"
    table = implementation[implementation.index("#define FILTER_TABLE_SIZE"):implementation.index("static bool table_valid = false;") + len("static bool table_valid = false;")]
    declarations = [function(implementation, signature) for signature in (
        f"{name}::{name}() :", f"bool {name}::Load_W3D(", f"void {name}::decompress(uint32 frame_idx",
        f"void {name}::decompress(uint32 src_idx", f"float {name}::getframe(", f"void\t{name}::Get_Vector(",
        f"Quaternion {name}::Get_QuatVector(")]
    return "\n".join([
        quaternion_math(), "#include <cstdint>\n#include <cstring>\n#include <vector>\n#include <algorithm>",
        "using uint32=std::uint32_t; using uint16=std::uint16_t; using uint8=std::uint8_t; using float32=float;",
        "#define MSGW3DNEWARRAY(label) new",
        next(line for line in math.splitlines() if re.match(r"#define DEG_TO_RAD\(", line)),
        function(file_header, "struct W3dAdaptiveDeltaAnimChannelStruct\n") + ";",
        """struct ChunkLoadClass {
 std::vector<uint8> data;
 size_t pos{};
 int Cur_Chunk_Length() const {return static_cast<int>(data.size());}
 size_t Read(void* out,size_t size) {
  size=std::min(size,data.size()-pos); std::memcpy(out,data.data()+pos,size);pos+=size;return size;
 }
};
class AdaptiveDeltaMotionChannelClass {
 uint32 PivotIdx, Type; int VectorLen; uint32* Data; uint32 NumFrames;
 float* CacheData; float Scale; uint32 CacheFrame;
 void Free(){delete[] Data;delete[] CacheData;}
 void decompress(uint32,float*);void decompress(uint32,float*,uint32,float*);
 float getframe(uint32,uint32=0);
public:
 AdaptiveDeltaMotionChannelClass();~AdaptiveDeltaMotionChannelClass(){Free();}
 bool Load_W3D(ChunkLoadClass&);void Get_Vector(float,float*);Quaternion Get_QuatVector(float);
};""",
        table, next(line for line in implementation.splitlines() if line.startswith("#define PACKET_SIZE")),
        *declarations,
        """int main() {
 WWMath::Init(); int count,width;std::string hex;
 while(std::cin>>width>>hex>>count) {
  ChunkLoadClass source;
  for(size_t i=0;i<hex.size();i+=2) source.data.push_back(std::stoul(hex.substr(i,2),nullptr,16));
  AdaptiveDeltaMotionChannelClass channel;
  if(!channel.Load_W3D(source))return 1;
  for(int i=0;i<count;i++) {
   float frame;std::cin>>frame;
   if (width==1) {float result;channel.Get_Vector(frame,&result);std::cout<<std::bit_cast<uint32>(result);}
   else {auto q=channel.Get_QuatVector(frame);std::cout<<std::bit_cast<uint32>(q.X)<<' '<<std::bit_cast<uint32>(q.Y)<<' '<<std::bit_cast<uint32>(q.Z)<<' '<<std::bit_cast<uint32>(q.W);}
   std::cout<<'\\n';
  }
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
    runs = [(width, sequence) for width in (1, 4) for sequence in
            ([0, 0.5, 1, 2, 17, 3, 18, 31], [17, 17.5, 16, 0.25])]
    inputs = "".join(f"{width} {channel(width).hex()} {len(sequence)} {' '.join(map(str, sequence))}\n"
                     for width, sequence in runs)
    with tempfile.TemporaryDirectory(dir=cache) as folder:
        work = Path(folder)
        src, executable = work / "motion.cpp", work / "motion"
        src.write_text(native())
        subprocess.run([reference_support.compiler("CXX", "clang++"), "-std=c++20", "-ffp-contract=off",
                        str(src), "-o", str(executable)], env=env, check=True)
        output = subprocess.check_output([executable], input=inputs, text=True, env=env).splitlines()
    header = [f"# channel {width} {channel(width).hex()}" for width in (1, 4)]
    cases = [(run, width, frame) for run, (width, sequence) in enumerate(runs) for frame in sequence]
    rows = ["\t".join([str(run), str(width), str(struct.unpack("<I", struct.pack("<f", frame))[0]),
                       *result.split()]) for (run, width, frame), result in zip(cases, output, strict=True)]
    content = "\n".join(header + rows) + "\n"
    if args.regenerate:
        reference_support.write_fixture(FIXTURE, content)
    elif FIXTURE.read_text() != content:
        raise RuntimeError("Pinned adaptive-channel results differ from Rust test fixture")
    print(f"PASS: {len(rows)} native adaptive scalar and quaternion samples across four cache histories")


if __name__ == "__main__":
    main()
