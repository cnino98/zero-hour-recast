import contextlib
import importlib.util
import io
from pathlib import Path
import unittest
from unittest.mock import patch


source = Path(__file__).parent / "compare-render-performance.py"
spec = importlib.util.spec_from_file_location("render_performance", source)
comparison = importlib.util.module_from_spec(spec)
spec.loader.exec_module(comparison)


def workload_log(cpu_ms="1.000"):
    lines = ["render-workload-v1 profile=release counts=250,1000,4000 display_frames=20 logic_frames=10"]
    for count in (250, 1000, 4000):
        for mode in ("idle", "motion"):
            lines.append(f"models count={count} mode={mode} cpu_ms={cpu_ms} hash=0123456789abcdef")
        for mode in ("flares", "mixed"):
            lines.append(f"particles emitters={count} mode={mode} cpu_ms={cpu_ms} vertices=4000 hash=0123456789abcdef")
    return "\n".join(lines)


class RenderPerformanceTests(unittest.TestCase):
    def test_complete_native_inventory_accepts_repeated_logs(self):
        with patch.object(Path, "read_text", return_value=workload_log()):
            comparison.validate_profiles(["before", "after"])
            records = comparison.records(["first", "second"])
        self.assertEqual(len(records), 12)
        self.assertTrue(all(len(rows) == 2 for rows in records.values()))

    def test_equal_truncated_logs_cannot_establish_complete_workloads(self):
        partial = "\n".join(workload_log().splitlines()[:2])
        with patch.object(Path, "read_text", return_value=partial):
            comparison.validate_profiles(["before", "after"])
            for path in ("before", "after"):
                with self.subTest(path=path), self.assertRaisesRegex(ValueError, "Incomplete repeated"):
                    comparison.records([path])

    def test_duplicate_fields_and_invalid_timing_are_rejected(self):
        invalid = [workload_log(value) for value in ("nan", "inf", "-inf", "-1")]
        invalid.append(workload_log().replace("cpu_ms=1.000", "cpu_ms=1.000 cpu_ms=2.000", 1))
        invalid.append(workload_log().replace("cpu_ms=1.000", "cpu_ms=1.000 p95_ms=nan", 1))
        for text in invalid:
            with self.subTest(record=text.splitlines()[1]), patch.object(Path, "read_text", return_value=text):
                with self.assertRaises(ValueError):
                    comparison.records(["invalid"])

    def test_matching_logs_need_real_geometry_hashes_and_vertex_counts(self):
        for original, invalid in [
            ("hash=0123456789abcdef", "hash="),
            ("hash=0123456789abcdef", "hash=0123456789abcdeg"),
            ("vertices=4000", "vertices=-1"),
            ("vertices=4000", "vertices=missing"),
        ]:
            log = workload_log().replace(original, invalid)
            with self.subTest(invalid=invalid), patch.object(Path, "read_text", return_value=log):
                with self.assertRaises(ValueError):
                    comparison.records(["first", "second"])

    def test_zero_measured_time_is_valid_without_dividing_by_zero(self):
        with patch.object(Path, "read_text", return_value=workload_log("0.000")):
            zero = comparison.records(["rounded-zero"])
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            comparison.compare(zero, zero)
        self.assertEqual(output.getvalue().count("speedup unavailable: zero measured time"), 12)

    def test_speedup_cannot_hide_changed_geometry(self):
        key = ("models", 4000, "motion")
        before = {key: [{"cpu_ms": "100", "hash": "original"}]}
        after = {key: [{"cpu_ms": "1", "hash": "changed"}]}
        with self.assertRaisesRegex(ValueError, "Output geometry changed"):
            comparison.compare(before, after)

    def test_particle_count_loss_is_rejected_independently(self):
        key = ("particles", 1000, "mixed")
        before = {key: [{"cpu_ms": "100", "hash": "same", "vertices": "4000"}]}
        after = {key: [{"cpu_ms": "10", "hash": "same", "vertices": "3000"}]}
        with self.assertRaisesRegex(ValueError, "Particle vertex count changed"):
            comparison.compare(before, after)

    def test_repeated_samples_use_median_and_require_identical_workloads(self):
        key = ("models", 1000, "idle")
        before = {key: [{"cpu_ms": time, "hash": "same"} for time in ["10", "1000", "12"]]}
        after = {key: [{"cpu_ms": "6", "hash": "same"}]}
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            comparison.compare(before, after)
        self.assertIn("12.000 -> 6.000 ms (2.00x)", output.getvalue())
        with self.assertRaisesRegex(ValueError, "workloads differ"):
            comparison.compare(before, {})

    def test_profile_mismatch_and_incomplete_repetition_are_rejected(self):
        with patch.object(Path, "read_text", side_effect=[
                "render-workload-v1 profile=dev-opt1", "render-workload-v1 profile=release"]):
            with self.assertRaisesRegex(ValueError, "build profiles"):
                comparison.validate_profiles(["before", "after"])
        line = "models count=250 mode=idle cpu_ms=1 hash=0123456789abcdef"
        with patch.object(Path, "read_text", side_effect=[line, ""]):
            with self.assertRaisesRegex(ValueError, "Incomplete repeated"):
                comparison.records(["complete", "partial"])


if __name__ == "__main__":
    unittest.main()
