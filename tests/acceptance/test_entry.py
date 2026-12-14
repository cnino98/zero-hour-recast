"""The public entry point rejects empty scaling matches and repository outputs."""
import importlib.util
import contextlib
import io
import os
import plistlib
import tempfile
from pathlib import Path
import unittest
from unittest.mock import patch

PROJECT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("test_entry", PROJECT / "tests/run.py")
ENTRY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ENTRY)


class EntryTests(unittest.TestCase):
    def setUp(self):
        self.scratch = Path(os.environ.get("GENERALS_TEST_OUTPUT", PROJECT.parent / "private/test-results")) / "tmp"
        self.scratch.mkdir(parents=True, exist_ok=True)

    def test_empty_source_check_is_read_only_and_prune_removes_empty_chains(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as directory:
            root = Path(directory)
            source = root / "crates/example/src"
            nested = source / "obsolete/empty"
            nested.mkdir(parents=True)
            tests = root / "crates/example/tests"
            tests.mkdir()
            unused_test = tests / "obsolete"
            unused_test.mkdir()
            kept = source / "working"
            kept.mkdir()
            (kept / "code.rs").write_text("fn working() {}")
            hidden = source / ".retained/empty"
            hidden.mkdir(parents=True)
            unrelated = root / "output/empty"
            unrelated.mkdir(parents=True)
            self.assertEqual(set(ENTRY.empty_source_directories(root)), {nested, unused_test})
            self.assertTrue(nested.is_dir())
            removed = ENTRY.empty_source_directories(root, prune=True)
            self.assertEqual(set(removed), {nested, nested.parent, unused_test})
            self.assertLess(removed.index(nested), removed.index(nested.parent))
            self.assertTrue(source.is_dir())
            self.assertTrue(tests.is_dir())
            self.assertTrue(hidden.is_dir())
            self.assertTrue(unrelated.is_dir())
            self.assertEqual((kept / "code.rs").read_text(), "fn working() {}")
            self.assertEqual(ENTRY.empty_source_directories(root), [])

    @unittest.skipUnless(os.name == "posix", "POSIX directory symlinks")
    def test_empty_source_pruning_never_follows_directory_aliases(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as directory:
            root = Path(directory)
            external = root / "external"
            external.mkdir()
            (external / "empty").mkdir()
            source = root / "project/crates/example/src"
            source.mkdir(parents=True)
            (source / "alias").symlink_to(external, target_is_directory=True)
            # A directory containing a symlink is nonempty and must survive too.
            holder = source / "holder"
            holder.mkdir()
            (holder / "alias").symlink_to(external, target_is_directory=True)
            (source.parent / "tests").symlink_to(external, target_is_directory=True)
            (source.parents[1] / "aliased-crate").symlink_to(external, target_is_directory=True)
            self.assertEqual(ENTRY.empty_source_directories(root / "project", prune=True), [])
            self.assertTrue((external / "empty").is_dir())
            self.assertTrue((source / "alias").is_symlink())
            self.assertTrue(holder.is_dir())
            alias_project = root / "alias-project"
            alias_project.mkdir()
            (alias_project / "crates").symlink_to(external, target_is_directory=True)
            self.assertEqual(ENTRY.empty_source_directories(alias_project, prune=True), [])
            self.assertTrue((external / "empty").is_dir())

    def test_default_empty_source_guard_stops_before_output_setup(self):
        empty = PROJECT / "crates/example/src/obsolete"
        with patch.object(ENTRY.sys, "argv", ["tests/run.py"]), \
                patch.object(ENTRY, "empty_source_directories", return_value=[empty]) as inspect, \
                patch.object(ENTRY, "environment") as environment:
            with self.assertRaisesRegex(ValueError, "Empty source directories"):
                ENTRY.main()
            inspect.assert_called_once_with(PROJECT, False)
            environment.assert_not_called()

    def test_successful_cargo_exit_with_zero_matching_tests_is_incomplete(self):
        self.assertFalse(ENTRY.scaling_complete("test result: ok. 0 passed; 0 failed; 0 ignored; 500 filtered out;\n"))
        self.assertFalse(ENTRY.scaling_complete("test result: ok. 0 passed; 0 failed; 1 ignored; 499 filtered out;\n"))
        self.assertTrue(ENTRY.scaling_complete("test result: ok. 1 passed; 0 failed; 0 ignored; 499 filtered out; finished in 1.0s\n"))

    def test_invalid_timeout_fails_before_creating_outputs_or_running_gates(self):
        for value in ("nan", "inf", "-inf", "0", "-1", "1e300"):
            with self.subTest(timeout=value), patch.object(ENTRY.sys, "argv", [
                    "tests/run.py", f"--case-timeout={value}"]), patch.object(ENTRY, "environment") as environment:
                with self.assertRaisesRegex(ValueError, "timeout must be"):
                    ENTRY.main()
                environment.assert_not_called()

    def test_python_discovery_must_report_at_least_one_test(self):
        self.assertFalse(ENTRY.python_discovered("Ran 0 tests in 0.000s\n\nOK\n"))
        self.assertTrue(ENTRY.python_discovered("Ran 1 test in 0.001s\n\nOK\n"))
        self.assertTrue(ENTRY.python_discovered("Ran 20 tests in 1.024s\n\nOK\n"))

    @unittest.skipUnless(os.name == "posix", "Installed acceptance requires a POSIX desktop")
    def test_full_run_requires_local_harness_before_building(self):
        with patch.dict(os.environ), patch.object(ENTRY.sys, "argv", ["tests/run.py", "--full"]):
            os.environ.pop("GENERALS_LOCAL_VALIDATION", None)
            with contextlib.redirect_stderr(io.StringIO()) as error, self.assertRaises(SystemExit) as exit:
                ENTRY.main()
            self.assertEqual(exit.exception.code, 2)
            self.assertIn("GENERALS_LOCAL_VALIDATION", error.getvalue())

    def test_macos_exports_a_foreground_bundle_with_the_exact_tested_executable(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as directory:
            root = Path(directory).resolve()
            original = root / "generals-client"
            original.write_bytes(b"test executable")
            candidate = ENTRY.export_runtime(original, root / "delivery", "darwin")
            self.assertEqual(candidate.read_bytes(), original.read_bytes())
            info = plistlib.loads((candidate.parents[1] / "Info.plist").read_bytes())
            self.assertEqual(info["CFBundlePackageType"], "APPL")
            self.assertEqual(info["CFBundleExecutable"], candidate.name)
            self.assertFalse(info.get("LSBackgroundOnly", False))
            self.assertFalse(info.get("LSUIElement", False))

    def test_external_output_rejects_repository_children(self):
        with self.assertRaisesRegex(ValueError, "outside the repository"):
            ENTRY.external(PROJECT / "target")
        self.assertEqual(ENTRY.external(PROJECT.parent / "private"), (PROJECT.parent / "private").resolve())

    def test_full_export_registers_ownership_before_copying(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as directory:
            root = Path(directory).resolve()
            original = root / "original"
            original.write_bytes(b"release executable")
            destination = root / "run"
            destination.mkdir()
            payloads = ENTRY.Payloads(destination)

            def interrupted_copy(source, candidate):
                self.assertTrue(payloads.files[candidate.name]["pending"])
                self.assertTrue(candidate.name.startswith(".payload-copy-"))
                candidate.write_bytes(b"partial")
                raise RuntimeError("abandoned export")

            try:
                with patch.object(ENTRY.shutil, "copy2", side_effect=interrupted_copy):
                    with self.assertRaisesRegex(RuntimeError, "abandoned export"):
                        ENTRY.export_runtime(original, destination, "linux", payloads)
            finally:
                payloads.lock.close()
            self.assertFalse((destination / original.name).exists())
            self.assertEqual(list(destination.glob(".payload-copy-*")), [])
