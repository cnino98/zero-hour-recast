"""Bound disposable generated payloads while preserving evidence and active runs."""
try:
    import fcntl
except ModuleNotFoundError:
    fcntl = None
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import tempfile


RETAINED_PAYLOAD_RUNS = 3


def fingerprint(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


class Payloads:
    """Expire unchanged published payloads and owned staging; retain manifests/logs."""
    def __init__(self, directory):
        self.directory = directory
        self.lock = (directory / ".payload-lock").open("xb")
        if fcntl is not None:
            fcntl.flock(self.lock, fcntl.LOCK_EX)
        self.files = {}
        self.record()

    def record(self):
        pending = self.directory / ".payloads.next"
        pending.write_text(json.dumps(self.files) + "\n")
        pending.replace(self.directory / ".payloads.json")

    def add(self, path, identity=None):
        self.files[str(path.relative_to(self.directory))] = identity or fingerprint(path)
        self.record()

    def copy(self, source, destination, identity):
        """Publish a verified copy; unfinished staging is disposable, never evidence."""
        if ".." in destination.relative_to(self.directory).parts:
            raise ValueError("Payload destination escapes the run directory")
        for path in (destination, *destination.parents):
            if path.is_symlink():
                raise ValueError(f"Payload copy rejects symlinked paths: {path}")
        if destination.exists():
            raise FileExistsError(destination)
        descriptor, name = tempfile.mkstemp(prefix=".payload-copy-", dir=self.directory)
        staged = Path(name)
        with os.fdopen(descriptor, "wb") as stream:
            info = os.fstat(stream.fileno())
        pending = {"pending": True, "device": info.st_dev, "inode": info.st_ino}
        self.files[staged.name] = pending
        self.record()
        try:
            shutil.copy2(source, staged)
            if fingerprint(staged) != identity:
                raise ValueError("Staged payload differs from the expected source")
            self.add(destination, identity)
            staged.replace(destination)
        finally:
            if pending_copy(staged, pending):
                staged.unlink()
            self.files.pop(staged.name)
            self.record()

    def close(self):
        self.lock.close()
        retain_payloads(self.directory.parent)


def pending_copy(path, identity):
    """Only the recorded inode in the reserved staging namespace is disposable."""
    if (not path.name.startswith(".payload-copy-") or not isinstance(identity, dict)
            or set(identity) != {"pending", "device", "inode"} or identity["pending"] is not True):
        return False
    try:
        info = path.lstat()
        return (stat.S_ISREG(info.st_mode) and info.st_dev == identity["device"]
                and info.st_ino == identity["inode"])
    except OSError:
        return False


def prune_payload_parents(path, run):
    """After verified expiry, remove only that payload's empty real parent chain."""
    boundary = run.absolute()
    directory = path.parent.absolute()
    while directory != boundary and directory.is_relative_to(boundary):
        try:
            if directory.is_symlink() or directory.resolve() != directory:
                break
            directory.rmdir()
        except OSError:
            break  # Nonempty, replaced or unreadable directories remain intact.
        directory = directory.parent


def retain_payloads(parent, keep=RETAINED_PAYLOAD_RUNS):
    """Keep three inactive runs' payloads, including failed or abandoned runs.

    Unknown historical directories, modified files and active locked runs survive.
    POSIX locks are required for cleanup; other hosts keep all evidence.
    """
    if fcntl is None:
        return
    inactive = 0
    candidates = []
    for directory in parent.iterdir():
        try:
            candidates.append(((directory / ".payloads.json").stat().st_mtime_ns, directory))
        except OSError:
            continue
    for _, directory in sorted(candidates, reverse=True):
        marker = directory / ".payloads.json"
        lock_path = directory / ".payload-lock"
        if directory.is_symlink() or marker.is_symlink() or lock_path.is_symlink():
            continue
        try:
            with lock_path.open("rb") as lock:
                try:
                    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    continue
                files = json.loads(marker.read_text())
                if not isinstance(files, dict):
                    continue
                inactive += 1
                if inactive <= keep:
                    continue
                for relative, identity in files.items():
                    path = directory / relative
                    # Refuse traversal and symlinked parents, including replaced bundles.
                    if Path(relative).is_absolute() or ".." in Path(relative).parts:
                        continue
                    if any(part.is_symlink() for part in (path, *path.parents)):
                        continue
                    if ((len(Path(relative).parts) == 1 and pending_copy(path, identity))
                            or path.is_file() and isinstance(identity, str) and fingerprint(path) == identity):
                        path.unlink()
                        prune_payload_parents(path, directory)
        except (OSError, ValueError, TypeError):
            continue
