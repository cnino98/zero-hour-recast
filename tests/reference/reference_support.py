"""External source and scratch paths shared by the bounded reference checks."""
import os
import re
from pathlib import Path
import shutil
import subprocess
import tempfile

PROJECT = Path(__file__).resolve().parents[2]
UPSTREAM = Path(os.environ.get("GENERALS_REFERENCE_SOURCE",
                              PROJECT.parent / "private/references/GeneralsGameCode")).resolve()
CACHE = Path(os.environ.get("GENERALS_TEST_OUTPUT",
                           PROJECT.parent / "private/test-results")).resolve() / "reference"
for name, path in (("reference checkout", UPSTREAM), ("test output", CACHE)):
    if path == PROJECT or PROJECT in path.parents:
        raise ValueError(f"The {name} must be outside the repository: {path}")
COMMIT = "2bfaea60b3b9d5a798a0d0a1aff7ea61b6cee3ed"


def scratch_directory(name):
    """Give each run a unique workspace without leaving per-check folders behind."""
    CACHE.mkdir(parents=True, exist_ok=True)
    return tempfile.TemporaryDirectory(prefix=f"{name}-", dir=CACHE)


def rust_constant(source, name):
    """Keep standalone Rust extraction tied to its production typed declaration."""
    declaration = re.search(
        r"^(?:pub(?:\([^)]*\))?\s+)?const " + re.escape(name) + r"\s*:[^;]+;",
        source, re.MULTILINE)
    if declaration is None:
        raise ValueError(f"Missing production Rust constant: {name}")
    return re.sub(r"^pub(?:\([^)]*\))?\s+", "", declaration.group())



def without_persistence_annotations(source):
    """Extract arithmetic/state-machine code without unrelated serde adapters.

    These standalone rustc comparisons do not encode or decode state. Preserve
    every production field and statement, removing only serialization derives
    and field attributes that otherwise require the application's crate graph.
    """
    def derive(match):
        traits = [trait.strip() for trait in match.group(1).split(",")]
        traits = [trait for trait in traits if trait not in
                  ("serde::Serialize", "serde::Deserialize")]
        return "#[derive(" + ", ".join(traits) + ")]" if traits else ""
    source = re.sub(r"#\[derive\(([^)]*)\)\]", derive, source)
    return re.sub(r"^[ \t]*#\[serde\([^\n]*\)\]\n", "", source,
                  flags=re.MULTILINE)


def validate_checkout():
    environment = dict(os.environ, GIT_OPTIONAL_LOCKS="0")
    revision = subprocess.check_output(["git", "-C", str(UPSTREAM), "rev-parse", "HEAD"],
                                       text=True, env=environment).strip()
    changes = subprocess.check_output(["git", "-C", str(UPSTREAM), "status", "--porcelain", "--untracked-files=all"],
                                      text=True, env=environment)
    if revision != COMMIT or changes:
        raise RuntimeError(f"Expected clean GeneralsGameCode checkout at {COMMIT}: {UPSTREAM}")


def compiler(variable, default):
    value = os.environ.get(variable, default)
    found = shutil.which(value)
    if found is None:
        raise RuntimeError(f"Missing {default}; install it separately or set {variable}")
    return found


def write_fixture(fixture, content):
    """Stage regenerated values for review without changing checked-in fixtures."""
    destination = CACHE / "regenerated" / fixture.name
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text(content)
    print(f"Regenerated fixture for review: {destination}")
