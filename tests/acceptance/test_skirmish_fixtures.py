"""Asset-free checks for declared skirmish map production and output safety."""
import contextlib
import errno
import importlib.util
import io
from pathlib import Path
import struct
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().with_name("skirmish_fixture_data.py")
SPEC = importlib.util.spec_from_file_location("skirmish_fixtures", SCRIPT)
FIXTURES = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(FIXTURES)


def string(text):
    raw = text.encode("latin1")
    return struct.pack("<H", len(raw)) + raw


def dictionary(symbols, values):
    reverse = {name: number for number, name in symbols.items()}
    body = struct.pack("<H", len(values))
    for name, value in values.items():
        kind = 1 if isinstance(value, int) else 3
        body += struct.pack("<I", reverse[name] << 8 | kind)
        body += struct.pack("<i", value) if kind == 1 else string(value)
    return body


def chunk(symbols, name, version, body):
    reverse = {name: number for number, name in symbols.items()}
    return struct.pack("<IHI", reverse[name], version, len(body)) + body


class ProducerTests(unittest.TestCase):
    def test_dictionary_reassigns_a_key_in_stream_order_and_consumes_every_value(self):
        symbols = {2: "waypointName", 3: "waypointID"}
        raw = struct.pack("<HIi", 3, 2 << 8 | 1, 5)
        raw += struct.pack("<I", 2 << 8 | 3) + string("Player_1_Start")
        raw += struct.pack("<Ii", 3 << 8 | 1, 17)
        reader = FIXTURES.Reader(raw)
        self.assertEqual(reader.dictionary(symbols),
                         {"waypointName": "Player_1_Start", "waypointID": 17})
        self.assertEqual(reader.position, len(raw))
        with self.assertRaisesRegex(ValueError, "Truncated"):
            FIXTURES.Reader(raw[:-1]).dictionary(symbols)

    def test_clear_title_preserves_other_fields_and_chunks(self):
        symbols = {1: "WorldInfo", 2: "mapName", 3: "other"}
        body = dictionary(symbols, {"other": 73, "mapName": "MAP:Original"})
        source = [("WorldInfo", 1, body), ("other", 5, b"unchanged")]
        result = FIXTURES.clear_title(symbols, source)
        self.assertEqual(result[1], source[1])
        self.assertEqual(FIXTURES.Reader(result[0][2]).dictionary(symbols),
                         {"other": 73, "mapName": ""})
        self.assertEqual(source[0][2], body)
        self.assertEqual(FIXTURES.parse_map(FIXTURES.encode_map(symbols, result)),
                         (symbols, result))

    def test_third_start_preserves_original_objects_and_terrain(self):
        symbols = dict(enumerate(["ObjectsList", "Object", "HeightMapData", "uniqueID",
                                  "waypointName", "waypointID"], 1))
        objects = b""
        for index, xy in enumerate([(100., 100.), (2500., 2500.)], 1):
            name = f"Player_{index}_Start"
            body = struct.pack("<ffffI", *xy, 0., 0., 0) + string("*Waypoints/Waypoint")
            body += dictionary(symbols, {"uniqueID": name, "waypointName": name,
                                         "waypointID": index})
            objects += chunk(symbols, "Object", 3, body)
        body = struct.pack("<ffffI", 50., 50., 0., 0., 0) + string("OriginalTree")
        objects += chunk(symbols, "Object", 3, body + dictionary(symbols, {}))
        heights = struct.pack("<IIIII", 300, 300, 0, 0, 90000) + bytes([20]) * 90000
        source = [("ObjectsList", 1, objects), ("HeightMapData", 4, heights)]
        result = FIXTURES.third_start(symbols, source, (1500., 1500.))
        self.assertTrue(result[0][2].startswith(objects))
        self.assertEqual(result[1], source[1])
        records = FIXTURES.object_records(symbols, result)
        self.assertEqual(len(records), 4)
        self.assertEqual(records[-1][:3], ([1500., 1500., 0.], "*Waypoints/Waypoint",
                         {"uniqueID": "Player_3_Start", "waypointName": "Player_3_Start",
                          "waypointID": 3}))
        with self.assertRaises(ValueError):
            FIXTURES.third_start(symbols, source, (110., 110.))

    def test_water_adds_declared_actors_and_timed_scripts_only(self):
        symbols = dict(enumerate(["ObjectsList", "Object", "SidesList", "PlayerScriptsList",
                                  "ScriptList", "Unchanged", "playerName", "playerFaction"], 1))
        lists = chunk(symbols, "ScriptList", 1, b"") * 2
        side_data = struct.pack("<i", 2)
        for name, faction in [("", ""), ("PlyrCivilian", "FactionCivilian")]:
            side_data += dictionary(symbols, {"playerName": name, "playerFaction": faction})
            side_data += struct.pack("<i", 0)
        side_data += struct.pack("<i", 0)
        sides = side_data + chunk(symbols, "PlayerScriptsList", 1, lists)
        source = [("ObjectsList", 1, b""), ("SidesList", 2, sides), ("Unchanged", 7, b"terrain")]
        names, result = FIXTURES.parse_map(FIXTURES.water_fixture(symbols, source))
        self.assertEqual(result[-1], source[-1])
        actors = FIXTURES.object_records(names, result)
        self.assertEqual([(obj[0][:2], obj[1]) for obj in actors[:3]],
                         [([900., 1100.], "AmericaTankCrusader"),
                          ([950., 1250.], "TechOilDerrick"),
                          ([1000., 1350.], "AmericaInfantryRanger")])
        self.assertEqual(actors[0][2]["originalOwner"], "teamplayer0")
        self.assertEqual(actors[1][2]["originalOwner"], "teamPlyrCivilian")
        self.assertEqual([(obj[2]["waypointName"], obj[0][:2]) for obj in actors[3:]],
                         [("WaterStart", [900., 1100.]), ("WaterGoal", [900., 700.]),
                          ("WaterFocus", [1000., 1200.])])
        reader = FIXTURES.Reader(result[1][2])
        self.assertEqual(reader.take(len(side_data)), side_data)
        _, _, lists = reader.chunk(names)
        lists = FIXTURES.Reader(lists)
        self.assertEqual(lists.chunk(names), ("ScriptList", 1, b""))
        _, _, scripts = lists.chunk(names)
        self.assertEqual(lists.position, len(lists.data))
        reader, script_names = FIXTURES.Reader(scripts), []
        while reader.position < len(scripts):
            name, version, body = reader.chunk(names)
            self.assertEqual((name, version), ("Script", 2))
            script_names.append(FIXTURES.Reader(body).string())
        self.assertEqual(script_names, ["WaterTimers", "WaterRise", "WaterLower"])
        for frames in (120, 180):
            self.assertIn(struct.pack("<iifH", 0, frames, 0., 0) * 2, scripts)
        for value in (55., .5, 7., -1.):
            self.assertIn(struct.pack("<iifH", 1, 0, value, 0), scripts)

    def test_refpack_rejects_invalid_back_reference_and_truncation(self):
        for payload in [b"EAR\0" + struct.pack("<I", 4) + b"\x10\xfb\0\0\4\0\0",
                        b"CkMp\x01"]:
            with self.assertRaises((ValueError, KeyError)):
                FIXTURES.parse_map(payload)


class OutputSafetyTests(unittest.TestCase):
    def test_external_paths(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            repo, original = base / "repo", base / "owned"
            repo.mkdir()
            original.mkdir()
            for invalid in (repo / "runtime", original / "runtime", base):
                with self.assertRaises(ValueError):
                    FIXTURES.validate_runtime(invalid, (original,), repo)

    def test_symlink_output_boundaries(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            repo, original = base / "repo", base / "owned"
            repo.mkdir()
            original.mkdir()
            link = base / "link"
            self.make_symlink(link, original, directory=True)
            with self.assertRaises(ValueError):
                FIXTURES.validate_runtime(link / "runtime", (), repo)

    def test_idempotence_and_all_path_preflight(self):
        with tempfile.TemporaryDirectory() as directory, contextlib.redirect_stdout(io.StringIO()):
            root = Path(directory)
            first, second = Path("UserData/Maps/One/One.map"), Path("UserData/Maps/Two/Two.map")
            contents = {first: b"one", second: b"two"}
            FIXTURES.write_fixtures(root, contents)
            before = (root / first).stat().st_mtime_ns
            FIXTURES.write_fixtures(root, contents)
            self.assertEqual((root / first).stat().st_mtime_ns, before)
            (root / second).write_bytes(b"unrelated")
            (root / first).unlink()
            with self.assertRaises(ValueError):
                FIXTURES.write_fixtures(root, contents)
            self.assertFalse((root / first).exists())
            self.assertEqual((root / second).read_bytes(), b"unrelated")
            (root / second).write_bytes(b"two")
            extra = root / second.parent / "unrelated.ini"
            extra.write_bytes(b"keep")
            with self.assertRaises(ValueError):
                FIXTURES.write_fixtures(root, contents)
            self.assertFalse((root / first).exists())
            extra.unlink()
            with self.assertRaises(ValueError):
                FIXTURES.write_fixtures(root, {Path("../escape"): b"bad"})

    def test_symlink_fixture_preflight(self):
        with tempfile.TemporaryDirectory() as directory, contextlib.redirect_stdout(io.StringIO()):
            root = Path(directory)
            first, second = Path("One/One.map"), Path("Two/Two.map")
            (root / second).parent.mkdir()
            self.make_symlink(root / second, root / "outside")
            with self.assertRaises(ValueError):
                FIXTURES.write_fixtures(root, {first: b"one", second: b"two"})
            self.assertFalse((root / first).exists())

    def make_symlink(self, link, target, directory=False):
        try:
            link.symlink_to(target, target_is_directory=directory)
        except NotImplementedError:
            self.skipTest("Symbolic links are unavailable on this platform")
        except OSError as error:
            if (getattr(error, "winerror", None) == 1314
                    or error.errno in (errno.EACCES, errno.EPERM, errno.ENOSYS, errno.ENOTSUP)):
                self.skipTest(f"Symbolic links are unavailable: {error}")
            raise


if __name__ == "__main__":
    unittest.main()
