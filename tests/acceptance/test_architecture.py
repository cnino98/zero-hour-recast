"""Repository contracts that Cargo cannot infer from a successful build."""

from pathlib import Path
import re
import tomllib
import unittest


CRATES = Path(__file__).resolve().parents[2] / "crates"


def runtime_dependencies(manifest):
    """Resolve package aliases, including dependencies enabled on another OS."""
    for section in (manifest, *manifest.get("target", {}).values()):
        for name, spec in section.get("dependencies", {}).items():
            yield spec.get("package", name) if isinstance(spec, dict) else name


class ArchitectureTests(unittest.TestCase):
    def test_readers_and_simulation_remain_independent_of_the_client_and_each_other(self):
        for crate in ("generals-assets", "generals-sim"):
            manifest = tomllib.loads((CRATES / crate / "Cargo.toml").read_text(encoding="utf-8"))
            with self.subTest(crate=crate):
                forbidden = {
                    package for package in runtime_dependencies(manifest)
                    if package in {"generals-client", "generals-sim", "generals-assets", "bevy"}
                    or package.startswith("bevy_")
                }
                self.assertEqual(forbidden, set())

    def test_embedded_shader_urls_match_registration_paths(self):
        # Bevy makes these paths relative to the source file registering the
        # shader. A moved module with an old URL still compiles successfully.
        source = CRATES / "generals-client" / "src"
        registered = set()
        requested = set()
        for file in source.rglob("*.rs"):
            code = file.read_text(encoding="utf-8")
            for name in re.findall(r'\bembedded_asset!\(\s*\w+,\s*"([^"]+\.wgsl)"', code):
                shader = file.parent / name
                self.assertTrue(shader.is_file(), shader)
                registered.add(shader.relative_to(source).as_posix())
            requested.update(re.findall(r'"embedded://generals_client/([^"]+\.wgsl)"', code))
        self.assertTrue(registered)
        self.assertEqual(requested - registered, set())
