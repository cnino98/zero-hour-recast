#!/usr/bin/env python3
"""Prepare declared skirmish scenarios from the player's owned original maps."""
import argparse
import hashlib
import math
import os
from pathlib import Path
import struct

MAX_MAP = 64 * 1024 * 1024
REPOSITORY = Path(__file__).resolve().parents[2]
SOURCES = {
    "fallen empire": "69fbc70a3bb2a822f66ceebf118a65129122ae5f53d5e2bdea2be0c902f96a04",
    "tournament desert": "db429b884bc593971feb9d545ada1f1d0aea114f2262b052fe46d81f9f034d01",
    "alpine assault": "cf3624b11f7c68c65837605b9799e96b48d8baa75817e2e7842df951632584ad",
    "seaside mutiny": "58b78910b417a3f53e009e2460d1e270c2278bf76dac8574f8368967966a883d",
    "hostile dawn": "de79d1709bdadbf420166d21540efc5d5494847dbe53bcfeae8f5f92717b62db",
}


class Reader:
    def __init__(self, data):
        self.data, self.position = data, 0

    def take(self, size):
        if size < 0 or size > len(self.data) - self.position:
            raise ValueError("Truncated native map data")
        start = self.position
        self.position += size
        return self.data[start:self.position]

    def number(self, kind):
        return struct.unpack("<" + kind, self.take(struct.calcsize("<" + kind)))[0]

    def string(self):
        return self.take(self.number("H")).decode("latin1")

    def value(self, kind):
        if kind == 0:
            return bool(self.number("B"))
        if kind in (1, 2):
            return self.number("i" if kind == 1 else "f")
        if kind == 3:
            return self.string()
        if kind == 4:
            return self.take(self.number("H") * 2).decode("utf-16-le")
        raise ValueError("Unsupported native dictionary type")

    def dictionary(self, symbols):
        result = {}
        for _ in range(self.number("H")):
            key = self.number("I")
            name = symbols[key >> 8]
            if name in result:
                raise ValueError("Duplicate native dictionary key")
            result[name] = self.value(key & 255)
        return result

    def chunk(self, symbols):
        name = symbols[self.number("I")]
        version, size = self.number("H"), self.number("I")
        return name, version, self.take(size)


def read_maps(archive, wanted):
    """Read only selected entries, validating bounds before seeking payloads."""
    result = {}
    with archive.open("rb") as stream:
        size = os.fstat(stream.fileno()).st_size
        header = stream.read(16)
        if len(header) != 16 or header[:4] not in (b"BIGF", b"BIG4"):
            raise ValueError("Expected an original BIG archive")
        count, = struct.unpack_from(">I", header, 8)
        if count > 1_000_000:
            raise ValueError("BIG entry count exceeds limit")
        for _ in range(count):
            entry = stream.read(8)
            if len(entry) != 8:
                raise ValueError("Truncated BIG index")
            offset, length = struct.unpack(">II", entry)
            name = bytearray()
            while True:
                byte = stream.read(1)
                if not byte or len(name) > 4096:
                    raise ValueError("Invalid BIG entry name")
                if byte == b"\0":
                    break
                name.extend(byte)
            if offset > size or length > size - offset:
                raise ValueError("BIG entry exceeds archive bounds")
            name = name.decode("latin1").replace("\\", "/").lower()
            if name not in wanted:
                continue
            if name in result or length > MAX_MAP:
                raise ValueError("Duplicate or oversized original map")
            cursor = stream.tell()
            stream.seek(offset)
            result[name] = stream.read(length)
            stream.seek(cursor)
    return result


def decode_map(data):
    if data.startswith(b"CkMp"):
        if len(data) > MAX_MAP:
            raise ValueError("Map exceeds limit")
        return data
    # The pinned originals use EAR with a five-byte RefPack header.
    reader = Reader(data)
    if reader.take(4) != b"EAR\0":
        raise ValueError("Expected native CkMp or EAR map")
    expected = reader.number("I")
    if expected > MAX_MAP or reader.take(2) != b"\x10\xfb":
        raise ValueError("Unsupported or oversized RefPack map")
    if int.from_bytes(reader.take(3), "big") != expected:
        raise ValueError("RefPack size headers disagree")
    output = bytearray()
    while True:
        first = reader.number("B")
        distance = length = 0
        if first < 0x80:
            second = reader.number("B")
            literals = first & 3
            distance = ((first & 0x60) << 3) + second + 1
            length = ((first & 0x1c) >> 2) + 3
        elif first < 0xc0:
            second, third = reader.take(2)
            literals = second >> 6
            distance = ((second & 0x3f) << 8) + third + 1
            length = (first & 0x3f) + 4
        elif first < 0xe0:
            second, third, fourth = reader.take(3)
            literals = first & 3
            distance = ((first & 0x10) << 12) + (second << 8) + third + 1
            length = ((first & 0x0c) << 6) + fourth + 5
        elif first < 0xfc:
            literals = ((first & 0x1f) << 2) + 4
        else:
            literals = first & 3
        if len(output) + literals + length > expected:
            raise ValueError("RefPack output exceeds declared size")
        output.extend(reader.take(literals))
        if length and not 0 < distance <= len(output):
            raise ValueError("Invalid RefPack back reference")
        for _ in range(length):
            output.append(output[-distance])
        if first >= 0xfc:
            break
    if reader.position != len(data) or len(output) != expected or output[:4] != b"CkMp":
        raise ValueError("RefPack lengths or decoded map signature disagree")
    return bytes(output)


def parse_map(data):
    reader = Reader(decode_map(data))
    if reader.take(4) != b"CkMp":
        raise ValueError("Expected native map signature")
    symbols = {}
    count = reader.number("I")
    if count > 65536:
        raise ValueError("Map symbol count exceeds limit")
    for _ in range(count):
        name = reader.take(reader.number("B")).decode("latin1")
        number = reader.number("I")
        if number in symbols or name in symbols.values():
            raise ValueError("Duplicate native map symbol")
        symbols[number] = name
    chunks = []
    while reader.position < len(reader.data):
        chunks.append(reader.chunk(symbols))
    return symbols, chunks


def encode_map(symbols, chunks):
    reverse = {name: number for number, name in symbols.items()}
    result = b"CkMp" + struct.pack("<I", len(symbols))
    for number, name in symbols.items():
        raw = name.encode("latin1")
        result += struct.pack("<B", len(raw)) + raw + struct.pack("<I", number)
    return result + b"".join(struct.pack("<IHI", reverse[name], version, len(body)) + body
                            for name, version, body in chunks)


def clear_title(symbols, chunks):
    updated, found = [], 0
    for name, version, body in chunks:
        if name == "WorldInfo":
            reader, fields = Reader(body), []
            count = reader.number("H")
            for _ in range(count):
                start = reader.position
                key = reader.number("I")
                value = reader.value(key & 255)
                if symbols[key >> 8] == "mapName":
                    if key & 255 != 3 or not isinstance(value, str):
                        raise ValueError("Expected original ASCII map title")
                    fields.append(struct.pack("<IH", key, 0))
                    found += 1
                else:
                    fields.append(body[start:reader.position])
            if reader.position != len(body):
                raise ValueError("WorldInfo trailing bytes")
            body = struct.pack("<H", count) + b"".join(fields)
        updated.append((name, version, body))
    if found != 1:
        raise ValueError("Expected one original map title")
    return updated


def object_records(symbols, chunks):
    result = []
    for name, _, body in chunks:
        if name != "ObjectsList":
            continue
        reader = Reader(body)
        while reader.position < len(body):
            start = reader.position
            child, version, payload = reader.chunk(symbols)
            if child != "Object" or version != 3:
                raise ValueError("Expected original Object version3")
            obj = Reader(payload)
            position = [obj.number("f") for _ in range(3)]
            obj.take(8)  # Original angle and flags.
            template = obj.string()
            properties = obj.dictionary(symbols)
            if obj.position != len(payload):
                raise ValueError("Object trailing bytes")
            result.append((position, template, properties, body[start:reader.position]))
    return result


def third_start(symbols, chunks, xy):
    records = object_records(symbols, chunks)
    starts = [obj for obj in records if obj[2].get("waypointName", "").startswith("Player_")]
    if sorted(obj[2]["waypointName"] for obj in starts) != ["Player_1_Start", "Player_2_Start"]:
        raise ValueError("Expected exactly two original player starts")
    if min(math.dist(xy, obj[0][:2]) for obj in starts) <= 400:
        raise ValueError("Third start overlaps original start area")
    _, version, heights = next(chunk for chunk in chunks if chunk[0] == "HeightMapData")
    if version != 4:
        raise ValueError("Expected original HeightMapData version4")
    terrain = Reader(heights)
    width, height, border = terrain.number("I"), terrain.number("I"), terrain.number("I")
    for _ in range(terrain.number("I")):
        terrain.take(8)
    samples = terrain.take(terrain.number("I"))
    if len(samples) != width * height:
        raise ValueError("Original height sample dimensions disagree")
    x, y = (int(value / 10) + border for value in xy)
    if not (9 <= x < width - 9 and 9 <= y < height - 9):
        raise ValueError("Third start is outside original terrain")
    patch = [samples[(y + dy) * width + x + dx] for dx in range(-9, 10) for dy in range(-9, 10)]
    if min(patch) != max(patch) or min(patch) < 15:
        raise ValueError("Third start requires the declared flat original patch")
    if min(math.dist(xy, obj[0][:2]) for obj in records if not obj[1].startswith("*")) <= 140:
        raise ValueError("Third start overlaps an original placement")
    source = next(obj for obj in starts if obj[2]["waypointName"] == "Player_1_Start")
    reverse = {name: number for number, name in symbols.items()}
    new_id = max(obj[2].get("waypointID", -1) for obj in records) + 1
    clone = bytearray(source[3])
    struct.pack_into("<fff", clone, 10, *xy, 0.0)
    for key in ("uniqueID", "waypointName"):
        before = struct.pack("<IH", reverse[key] << 8 | 3, 14) + b"Player_1_Start"
        # The native start strings are equal length; retain the object chunk size.
        if clone.count(before) != 1:
            raise ValueError("Original start property differs")
        clone = clone.replace(before, before[:6] + b"Player_3_Start")
    before = struct.pack("<Ii", reverse["waypointID"] << 8 | 1, source[2]["waypointID"])
    if clone.count(before) != 1:
        raise ValueError("Original waypoint identifier differs")
    clone = clone.replace(before, struct.pack("<Ii", reverse["waypointID"] << 8 | 1, new_id))
    return [(name, version, body + clone if name == "ObjectsList" else body)
            for name, version, body in chunks]


def water_fixture(symbols, chunks):
    """Append only declared native objects/waypoints and the timed water scripts."""
    symbols = symbols.copy()
    reverse = {name: number for number, name in symbols.items()}

    def symbol(name):
        if name not in reverse:
            number = max(symbols) + 1
            symbols[number], reverse[name] = name, number
        return reverse[name]

    def string(text):
        raw = text.encode("latin1")
        return struct.pack("<H", len(raw)) + raw

    def chunk(name, version, body):
        return struct.pack("<IHI", symbol(name), version, len(body)) + body

    def dictionary(properties):
        result = struct.pack("<H", len(properties))
        for name, value in properties.items():
            if isinstance(value, bool):
                kind, encoded = 0, struct.pack("<B", value)
            elif isinstance(value, int):
                kind, encoded = 1, struct.pack("<i", value)
            else:
                kind, encoded = 3, string(value)
            result += struct.pack("<I", symbol(name) << 8 | kind) + encoded
        return result

    def placed(template, xy, properties):
        return chunk("Object", 3, struct.pack("<ffffI", *xy, 0.0, 0.0, 0)
                     + string(template) + dictionary(properties))

    def call(name, ident, parameters):
        body = struct.pack("<iII", ident, symbol(name) << 8 | 3, len(parameters))
        for kind, text, real, *integer in parameters:
            body += struct.pack("<iif", kind, integer[0] if integer else 0, real) + string(text)
        return body

    def script(name, condition, actions):
        body = string(name) + string("") * 3 + bytes([1, 1, 1, 1, 1, 0]) + struct.pack("<i", 0)
        body += chunk("OrCondition", 1, chunk("Condition", 4, condition))
        return chunk("Script", 2, body + b"".join(chunk("ScriptAction", 2, action) for action in actions))

    def water_script(name, height, seconds):
        condition = call("TIMER_EXPIRED", 4, [(4, name + "Timer", 0.0)])
        action = call("WATER_CHANGE_HEIGHT_OVER_TIME", 200,
                      [(9, "Default Water", 0.0), (1, "", height), (1, "", seconds), (1, "", 7.0)])
        return script(name, condition, [action])

    added = b""
    for name, template, xy, owner in [
        ("P04WaterMover", "AmericaTankCrusader", [900.0, 1100.0], "teamplayer0"),
        ("P04WaterVictim", "TechOilDerrick", [950.0, 1250.0], "teamPlyrCivilian"),
        ("P04WaterObserver", "AmericaInfantryRanger", [1000.0, 1350.0], "teamplayer0"),
    ]:
        added += placed(template, xy, dict(objectName=name, uniqueID=name, originalOwner=owner,
                                         objectInitialHealth=100, objectEnabled=True,
                                         objectPowered=True, objectSelectable=True))
    for index, (name, xy) in enumerate([("P04WaterStart", [900.0, 1100.0]),
                                       ("P04WaterGoal", [900.0, 700.0]),
                                       ("P04WaterFocus", [1000.0, 1200.0])]):
        added += placed("*Waypoints/Waypoint", xy,
                        dict(waypointName=name, waypointID=900001 + index, uniqueID=name))
    updated = []
    for name, version, body in chunks:
        if name == "ObjectsList":
            body += added
        if name == "SidesList":
            sides = Reader(body)
            for _ in range(sides.number("i")):
                sides.dictionary(symbols)
                for _ in range(sides.number("i")):
                    sides.string()
                    sides.string()
                    sides.take(21)
                    if version >= 3:
                        sides.string()
                        sides.take(7)
            if version >= 2:
                for _ in range(sides.number("i")):
                    sides.dictionary(symbols)
            prefix = body[:sides.position]
            nested, nested_version, lists_body = sides.chunk(symbols)
            if nested != "PlayerScriptsList" or sides.position != len(body):
                raise ValueError("Expected original nested player scripts")
            lists, rebuilt = Reader(lists_body), []
            while lists.position < len(lists_body):
                child, child_version, scripts = lists.chunk(symbols)
                if child != "ScriptList":
                    raise ValueError("Expected original ScriptList")
                if not rebuilt:
                    condition = call("CONDITION_TRUE", 3, [])
                    actions = [call("SET_RANDOM_TIMER", 147,
                                    [(4, name + "Timer", 0.0), (0, "", 0.0, frames), (0, "", 0.0, frames)])
                               for name, frames in [("P04WaterRise", 120), ("P04WaterLower", 180)]]
                    init = script("P04WaterTimers", condition, actions)
                    scripts += init + water_script("P04WaterRise", 55.0, 0.5)
                    scripts += water_script("P04WaterLower", 7.0, -1.0)
                rebuilt.append(chunk(child, child_version, scripts))
            if not rebuilt:
                raise ValueError("Original map has no script lists")
            body = prefix + chunk(nested, nested_version, b"".join(rebuilt))
        updated.append((name, version, body))
    return encode_map(symbols, updated)


def fixtures(maps):
    result = {}
    for name, folder in [("fallen empire", "P04ObserverMemory"),
                         ("tournament desert", "P04InvalidMap"),
                         ("alpine assault", "P04 Alpine Observer"),
                         ("seaside mutiny", "P04 Seaside Observer"),
                         ("hostile dawn", "P04 Water Fixture")]:
        original = maps[f"maps/{name}/{name}.map"]
        if hashlib.sha256(original).hexdigest() != SOURCES[name]:
            raise ValueError(f"Original {name} map differs from the pinned fixture input")
        symbols, chunks = parse_map(original)
        chunks = clear_title(symbols, chunks)
        if name in ("alpine assault", "seaside mutiny"):
            chunks = third_start(symbols, chunks,
                                 (1730.0, 2130.0) if name == "alpine assault" else (1790.0, 1550.0))
        payload = water_fixture(symbols, chunks) if name == "hostile dawn" else encode_map(symbols, chunks)
        directory = Path("UserData/Maps") / folder
        result[directory / (folder + ".map")] = payload
        if name in ("fallen empire", "tournament desert"):
            ini = b"GameData\n  EnablePlayerObserver = Yes\n"
            result[directory / "map.ini"] = ini + (b"End\n" if name == "fallen empire" else b"")
    return result


def validate_runtime(root, installations=(), repository=REPOSITORY):
    root = Path(os.path.abspath(root))
    for path in (root, *root.parents):
        if path.is_symlink():
            raise ValueError(f"Refusing symlink output path: {path}")
    resolved = root.resolve()
    for protected in (repository, *installations):
        protected = protected.resolve()
        if resolved == protected or protected in resolved.parents or resolved in protected.parents:
            raise ValueError("Runtime must be separate from the checkout and original installations")
    return root


def write_fixtures(root, contents):
    """Preflight every owned path before creating any output."""
    folders = {}
    for relative, payload in contents.items():
        if relative.is_absolute() or ".." in relative.parts:
            raise ValueError("Fixture path escapes runtime")
        path = root / relative
        folders.setdefault(path.parent, set()).add(path.name)
        for ancestor in (path, *path.parents):
            if ancestor == root.parent:
                break
            if ancestor.is_symlink():
                raise ValueError(f"Refusing symlink fixture: {ancestor}")
        if path.exists() and (not path.is_file() or path.stat().st_size != len(payload)
                              or path.read_bytes() != payload):
            raise ValueError(f"Refusing unrelated fixture overwrite: {path}")
    for folder, expected in folders.items():
        if folder.exists() and (not folder.is_dir() or set(p.name for p in folder.iterdir()) - expected):
            raise ValueError(f"Refusing unrelated fixture folder contents: {folder}")
    for relative, payload in contents.items():
        path = root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        if not path.exists():
            with path.open("xb") as stream:
                stream.write(payload)
        print(f"{hashlib.sha256(payload).hexdigest()}  {relative}")


def archive(directory, name):
    matches = [p for p in directory.iterdir() if p.name.lower() == name.lower() and p.is_file()]
    if len(matches) != 1:
        raise ValueError(f"Expected one owned {name} in {directory}")
    return matches[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--generals-dir", type=Path, required=True)
    parser.add_argument("--zero-hour-dir", type=Path, required=True)
    parser.add_argument("--runtime-root", type=Path, required=True)
    args = parser.parse_args()
    root = validate_runtime(args.runtime_root, (args.generals_dir, args.zero_hour_dir))
    wanted = {f"maps/{name}/{name}.map" for name in SOURCES}
    maps = read_maps(archive(args.generals_dir, "maps.big"), wanted)
    maps.update(read_maps(archive(args.zero_hour_dir, "MapsZH.big"), wanted))
    if wanted - maps.keys():
        raise ValueError("Required original skirmish maps are absent")
    write_fixtures(root, fixtures(maps))


if __name__ == "__main__":
    main()
