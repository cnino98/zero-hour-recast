"""Generated payload rotation preserves active runs, records and user changes."""
import os
from pathlib import Path
import tempfile
import subprocess
import sys
import unittest
from unittest.mock import patch

from retention import Payloads, fcntl, fingerprint, retain_payloads


@unittest.skipIf(fcntl is None, "Cleanup requires POSIX locking")
class PayloadRetentionTests(unittest.TestCase):
    def setUp(self):
        project = Path(__file__).resolve().parents[2]
        self.scratch = Path(os.environ.get("GENERALS_TEST_OUTPUT", project.parent / "private/test-results")) / "tmp"
        self.scratch.mkdir(parents=True, exist_ok=True)

    def test_expired_bundle_parents_are_pruned_only_inside_an_inactive_owned_run(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as temporary:
            parent = Path(temporary).resolve()
            run = parent / "run"
            run.mkdir()
            payloads = Payloads(run)
            binary = run / "runtime/Zero Hour Recast.app/Contents/MacOS/generals-client"
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b"verified executable")
            payloads.add(binary)
            unknown = run / "unregistered-empty"
            unknown.mkdir()
            (run / "manifest.json").write_text("retained receipt")
            (run / "session.log").write_text("retained diagnostics")
            try:
                retain_payloads(parent, keep=0)
                self.assertTrue(binary.is_file())  # Active owner prevents all expiry.
            finally:
                payloads.lock.close()
            retain_payloads(parent, keep=0)
            self.assertFalse((run / "runtime").exists())
            self.assertTrue(run.is_dir())
            self.assertTrue(unknown.is_dir())
            self.assertTrue((run / ".payloads.json").is_file())
            self.assertTrue((run / ".payload-lock").is_file())
            self.assertEqual((run / "manifest.json").read_text(), "retained receipt")
            self.assertEqual((run / "session.log").read_text(), "retained diagnostics")

    def test_bundle_metadata_modified_payloads_and_redirected_parents_survive_expiry(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as temporary:
            parent = Path(temporary).resolve()
            run = parent / "run"
            run.mkdir()
            payloads = Payloads(run)
            binary = run / "app/Contents/MacOS/runtime"
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b"generated executable")
            payloads.add(binary)
            metadata = binary.parent.parent / "Info.plist"
            metadata.write_bytes(b"unregistered metadata")
            modified = run / "changed/runtime"
            modified.parent.mkdir()
            modified.write_bytes(b"original")
            payloads.add(modified)
            modified.write_bytes(b"user replacement")
            outside = parent / "outside"
            outside.mkdir()
            external = outside / "runtime"
            external.write_bytes(b"external data")
            alias = run / "redirected"
            alias.symlink_to(outside, target_is_directory=True)
            payloads.files["redirected/runtime"] = fingerprint(external)
            payloads.record()
            payloads.lock.close()
            retain_payloads(parent, keep=0)
            self.assertFalse(binary.parent.exists())
            self.assertEqual(metadata.read_bytes(), b"unregistered metadata")
            self.assertEqual(modified.read_bytes(), b"user replacement")
            self.assertTrue(alias.is_symlink())
            self.assertEqual(external.read_bytes(), b"external data")

    def test_killed_partial_copy_expires_without_publishing_unverified_evidence(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as temporary:
            parent = Path(temporary).resolve()
            source = parent / "source"
            source.write_bytes(b"complete executable")
            program = """
import os, sys
from pathlib import Path
sys.path.insert(0, sys.argv[1])
import retention
run, source = map(Path, sys.argv[2:])
payloads = retention.Payloads(run)
def interrupted(source, staged):
    staged.write_bytes(b'partial')
    os._exit(17)
retention.shutil.copy2 = interrupted
payloads.copy(source, run / 'runtime', retention.fingerprint(source))
"""
            for index in range(6):
                run = parent / f"run-{index}"
                run.mkdir()
                result = subprocess.run([sys.executable, "-B", "-c", program,
                                         str(Path(__file__).parent), str(run), str(source)], check=False)
                self.assertEqual(result.returncode, 17)
                self.assertFalse((run / "runtime").exists())
                retain_payloads(parent)
            remaining = list(parent.glob("run-*/.payload-copy-*"))
            self.assertEqual(len(remaining), 3)
            self.assertTrue(all(path.read_bytes() == b"partial" for path in remaining))
            self.assertEqual(source.read_bytes(), b"complete executable")

    def test_copy_retries_clean_staging_and_publish_only_verified_bytes(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as temporary:
            parent = Path(temporary).resolve()
            source = parent / "source"
            source.write_bytes(b"complete executable")
            run = parent / "run"
            run.mkdir()
            payloads = Payloads(run)
            target = run / "runtime"
            def interrupted(source, staged):
                staged.write_bytes(b"partial")
                raise OSError("copy interrupted")
            try:
                for _ in range(3):
                    with patch("retention.shutil.copy2", side_effect=interrupted):
                        with self.assertRaisesRegex(OSError, "interrupted"):
                            payloads.copy(source, target, fingerprint(source))
                    self.assertFalse(target.exists())
                    self.assertEqual(list(run.glob(".payload-copy-*")), [])
                with self.assertRaisesRegex(ValueError, "expected source"):
                    payloads.copy(source, target, "wrong digest")
                self.assertFalse(target.exists())
                payloads.copy(source, target, fingerprint(source))
                self.assertEqual(target.read_bytes(), source.read_bytes())
                retain_payloads(parent, keep=0)
                self.assertTrue(target.exists())  # Active owner lock.
            finally:
                payloads.lock.close()
            target.write_bytes(b"user replacement")
            retain_payloads(parent, keep=0)
            self.assertEqual(target.read_bytes(), b"user replacement")

    def test_copy_rejects_redirected_parent_and_does_not_overwrite_existing_evidence(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as temporary:
            parent = Path(temporary).resolve()
            source = parent / "source"
            source.write_bytes(b"source")
            run = parent / "run"
            run.mkdir()
            payloads = Payloads(run)
            redirected = run / "redirected"
            redirected.symlink_to(parent, target_is_directory=True)
            target = run / "evidence"
            target.write_bytes(b"preserved")
            try:
                with self.assertRaisesRegex(ValueError, "symlinked"):
                    payloads.copy(source, redirected / "escape", fingerprint(source))
                with self.assertRaises(FileExistsError):
                    payloads.copy(source, target, fingerprint(source))
            finally:
                payloads.lock.close()
            self.assertEqual(target.read_bytes(), b"preserved")
            self.assertFalse((parent / "escape").exists())

    def test_replaced_pending_inode_and_unknown_staging_name_survive_expiry(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as temporary:
            parent = Path(temporary).resolve()
            run = parent / "run"
            run.mkdir()
            payloads = Payloads(run)
            staged = run / ".payload-copy-recorded"
            staged.write_bytes(b"pending")
            info = staged.stat()
            payloads.files[staged.name] = {"pending": True, "device": info.st_dev, "inode": info.st_ino}
            payloads.record()
            staged.rename(run / "retained")
            staged.write_bytes(b"replacement")
            unknown = run / ".payload-copy-unknown"
            unknown.write_bytes(b"unknown")
            payloads.lock.close()
            retain_payloads(parent, keep=0)
            self.assertEqual(staged.read_bytes(), b"replacement")
            self.assertEqual(unknown.read_bytes(), b"unknown")
            self.assertEqual((run / "retained").read_bytes(), b"pending")

    def test_bounds_completed_and_abandoned_payloads_without_touching_evidence(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as temporary:
            parent = Path(temporary).resolve()
            runs = []
            for index in range(6):
                directory = parent / f"run-{index}"
                directory.mkdir()
                payloads = Payloads(directory)
                image = directory / "capture.png"
                image.write_bytes(b"generated capture")
                payloads.add(image)
                (directory / "manifest.json").write_text("failed attempt")
                (directory / "session.log").write_text("failure diagnostics")
                runs.append((payloads, image))
            # First is still active even though oldest. Others mimic a killed runner.
            for payloads, _ in runs[1:]:
                payloads.lock.close()
            runs[1][1].write_bytes(b"user replacement")
            link = runs[2][1]
            link.unlink()
            link.symlink_to(runs[5][1])
            retain_payloads(parent)
            self.assertTrue(runs[0][1].exists())
            self.assertEqual(runs[1][1].read_bytes(), b"user replacement")
            self.assertTrue(link.is_symlink())
            self.assertTrue(runs[5][1].exists())
            runs[0][0].lock.close()
            retain_payloads(parent)
            self.assertFalse(runs[0][1].exists())
            for payloads, _ in runs:
                self.assertEqual((payloads.directory / "manifest.json").read_text(), "failed attempt")
                self.assertEqual((payloads.directory / "session.log").read_text(), "failure diagnostics")

    def test_unmarked_history_and_unregistered_files_are_untouched(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as temporary:
            parent = Path(temporary).resolve()
            legacy = parent / "legacy"
            legacy.mkdir()
            protected = legacy / "generals-client"
            protected.write_bytes(b"preserved build")
            directory = parent / "run"
            directory.mkdir()
            payloads = Payloads(directory)
            generated = directory / "generals-client"
            generated.write_bytes(b"duplicate verification build")
            payloads.add(generated)
            payloads.lock.close()
            retain_payloads(parent, keep=0)
            self.assertFalse(generated.exists())
            self.assertEqual(protected.read_bytes(), b"preserved build")

    def test_symlinked_runtime_ancestor_is_preserved_until_addressed_canonically(self):
        with tempfile.TemporaryDirectory(dir=self.scratch) as temporary:
            parent = Path(temporary).resolve()
            actual = parent / "actual"
            actual.mkdir()
            alias = parent / "alias"
            alias.symlink_to(actual, target_is_directory=True)
            directory = actual / "run"
            directory.mkdir()
            payloads = Payloads(directory)
            generated = directory / "capture.png"
            generated.write_bytes(b"generated capture")
            payloads.add(generated)
            payloads.lock.close()
            retain_payloads(alias, keep=0)
            self.assertTrue(generated.exists())
            self.assertTrue(alias.is_symlink())
            retain_payloads(actual, keep=0)
            self.assertFalse(generated.exists())
