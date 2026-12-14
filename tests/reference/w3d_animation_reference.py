"""Active portable WWMath rotation functions from the pinned source checkout."""
import re
import reference_support
from native_real_reference import function


def quaternion_math():
    math = reference_support.UPSTREAM / "Core/Libraries/Source/WWVegas/WWMath"
    header = (math / "wwmath.h").read_text()
    quat = (math / "quat.cpp").read_text()
    # The hand-written x86 path is disabled by #if 0. Extract the portable definition.
    signature = "void __cdecl Fast_Slerp("
    portable = quat[quat.rindex(signature):]
    needed = ("WWMATH_PI", "WWMATH_EPSILON", "WWMATH_FLOAT_MAX", "ARC_TABLE_SIZE", "SIN_TABLE_SIZE")
    constants = [next(line for line in header.splitlines()
                      if re.match(r"(?:#define|const int)\s+" + name + r"\b", line)) for name in needed]
    return "\n".join([
        """#include <cassert>
#include <cfloat>
#include <cmath>
#include <bit>
#include <iostream>
#define WWINLINE inline
#define __cdecl
struct LookupTableMgrClass { static void Init() {} };
struct Quaternion {
 float X, Y, Z, W;
 Quaternion() = default;
 explicit Quaternion(int) : X(0), Y(0), Z(0), W(1) {}
 Quaternion(float x, float y, float z, float w) : X(x), Y(y), Z(z), W(w) {}
 void Set(float x, float y, float z, float w) { X=x; Y=y; Z=z; W=w; }
};
struct WWMath {
 static void Init();
 static float Sin(float);
 static float Lerp(float, float, float);
 static float Fast_Sin(float), Fast_Acos(float), Acos(float);
 static float Fabs(float x) { return std::fabs(x); }
 static int Float_To_Int_Floor(float x) { return static_cast<int>(std::floor(x)); }
};""",
        *constants,
        "float _FastAcosTable[ARC_TABLE_SIZE], _FastAsinTable[ARC_TABLE_SIZE];",
        "float _FastSinTable[SIN_TABLE_SIZE], _FastInvSinTable[SIN_TABLE_SIZE];",
        "void " + function((math / "wwmath.cpp").read_text(), "WWMath::Init()"),
        *(function(header, "WWINLINE float WWMath::" + name + "(")
          for name in ("Fast_Sin", "Acos", "Fast_Acos")),
        function(portable, signature),
        function(header[header.rindex("WWINLINE float WWMath::Sin("):], "WWINLINE float WWMath::Sin("),
        function(header, "WWINLINE float WWMath::Lerp("),
    ])
