#!/usr/bin/env python3
"""Compare repeated renderer workloads, failing on any changed output geometry."""
import argparse
import math
from pathlib import Path
import re
import statistics


# render_workloads::run emits both model and particle modes at every count.
WORKLOADS = {(kind, count, mode)
             for count in (250, 1000, 4000)
             for kind, modes in (("models", ("idle", "motion")),
                                 ("particles", ("flares", "mixed")))
             for mode in modes}


def milliseconds(value):
    number = float(value)
    if not math.isfinite(number) or number < 0:
        raise ValueError(f"Expected finite nonnegative milliseconds, found {value!r}")
    return number


def records(paths):
    result = {}
    for path in paths:
        run_keys = set()
        for line in Path(path).read_text().splitlines():
            if not line.startswith(("models count=", "particles emitters=")):
                continue
            kind, *fields = line.split()
            values = {}
            for field in fields:
                name, value = field.split("=", 1)
                if name in values:
                    raise ValueError(f"Duplicate workload field in {path}: {name}")
                values[name] = value
            required = {"count" if kind == "models" else "emitters", "mode", "cpu_ms", "hash"}
            if kind == "particles":
                required.add("vertices")
            if not required <= values.keys():
                raise ValueError(f"Missing workload field in {path}")
            if not re.fullmatch(r"[0-9a-f]{16}", values["hash"]):
                raise ValueError(f"Invalid geometry hash in {path}")
            if "vertices" in values and not re.fullmatch(r"[0-9]+", values["vertices"]):
                raise ValueError(f"Invalid vertex count in {path}")
            for name, value in values.items():
                if name.endswith("_ms"):
                    milliseconds(value)
            population = values["count" if kind == "models" else "emitters"]
            key = (kind, int(population), values["mode"])
            if key not in WORKLOADS:
                raise ValueError(f"Unexpected workload in {path}: {key}")
            if key in run_keys:
                raise ValueError(f"Duplicate workload in {path}: {key}")
            run_keys.add(key)
            result.setdefault(key, []).append(values)
        if run_keys != WORKLOADS:
            raise ValueError(f"Incomplete repeated workload in {path}")
    if not result:
        raise ValueError("No renderer workload records were found")
    return result


def compare(before, after):
    if before.keys() != after.keys():
        raise ValueError("Before/after workloads differ")
    for key, old in sorted(before.items()):
        new = after[key]
        hashes = {row["hash"] for row in old + new}
        if len(hashes) != 1:
            raise ValueError(f"Output geometry changed for {key}: {sorted(hashes)}")
        if key[0] == "particles":
            if len({row["vertices"] for row in old + new}) != 1:
                raise ValueError(f"Particle vertex count changed for {key}")
        old_ms = statistics.median(milliseconds(row["cpu_ms"]) for row in old)
        new_ms = statistics.median(milliseconds(row["cpu_ms"]) for row in new)
        speedup = f"{old_ms / new_ms:.2f}x" if new_ms else "speedup unavailable: zero measured time"
        print(f"{key[0]} {key[1]} {key[2]}: {old_ms:.3f} -> {new_ms:.3f} ms "
              f"({speedup}), identical hash {next(iter(hashes))}")


def validate_profiles(paths):
    headers = []
    for path in paths:
        found = [line for line in Path(path).read_text().splitlines()
                 if line.startswith("render-workload-v")]
        if len(found) != 1:
            raise ValueError(f"Missing or repeated renderer workload header in {path}")
        headers.extend(found)
    if len(set(headers)) != 1:
        raise ValueError("Before/after build profiles or workloads differ")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", nargs="+", required=True)
    parser.add_argument("--after", nargs="+", required=True)
    args = parser.parse_args()
    validate_profiles(args.before + args.after)
    compare(records(args.before), records(args.after))


if __name__ == "__main__":
    main()
