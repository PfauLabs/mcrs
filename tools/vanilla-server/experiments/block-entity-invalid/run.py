"""Give a vanilla server block entities that are not valid, and print what it holds.

Usage: MINECRAFT_EULA=true VANILLA_PORT=25587 python3 run.py OUT.jsonl

The world has a data pack from its first start. The template `mcrs:broken` has one block for each case
of TEMPLATE. `place template` places it, and the structure `mcrs:house` places it through a template
pool. The file of the template `mcrs:unreadable` is no NBT, and the structure `mcrs:ruin` names it.
Then the script stops the server and changes the list `block_entities` of the column 0 0. Each case of
STORED changes one entry. The script starts the server, changes one block of the column and stops the
server again. A chest of a case holds one stack of stone, and its count is the number of the case. A
row holds the answer of `data get block`, and each entry of the next save that has the count or the
position of the case. The log has no names of the code of the game.
"""
import gzip
import json
import re
import shutil
import struct
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "sign-invalid-side"))
import run as signs

NUMBERS = {1: ">b", 2: ">h", 3: ">i", 4: ">q", 5: ">f", 6: ">d"}
ARRAYS = {7: ">b", 11: ">i", 12: ">q"}
SHORT, LONG, DOUBLE = 2, 4, 6
TABLE = "minecraft:chests/simple_dungeon"
UNREADABLE = b"no NBT"
TEMPLATE_Z, HOUSE_Z = 2, 20


def parse(data, at, kind):
    if kind in NUMBERS:
        size = struct.calcsize(NUMBERS[kind])
        return struct.unpack(NUMBERS[kind], data[at:at + size])[0], at + size
    if kind == 8:
        end = at + 2 + int.from_bytes(data[at:at + 2], "big")
        return data[at + 2:end], end
    if kind in ARRAYS:
        size = struct.calcsize(ARRAYS[kind])
        end = at + 4 + size * int.from_bytes(data[at:at + 4], "big")
        return data[at:end], end
    if kind == 9:
        element, count, at = data[at], int.from_bytes(data[at + 1:at + 5], "big"), at + 5
        items = []
        for _ in range(count):
            item, at = parse(data, at, element)
            items.append(item)
        return (element, items), at
    fields = {}
    while data[at]:
        kind, end = data[at], at + 3 + int.from_bytes(data[at + 1:at + 3], "big")
        name = data[at + 3:end].decode()
        value, at = parse(data, end, kind)
        fields[name] = (kind, value)
    return fields, at + 1


def write(kind, value):
    if kind in NUMBERS:
        return struct.pack(NUMBERS[kind], value)
    if kind == 8:
        return len(value).to_bytes(2, "big") + value
    if kind in ARRAYS:
        return value
    if kind == 9:
        element, items = value
        return struct.pack(">Bi", element, len(items)) + b"".join(write(element, item) for item in items)
    named = (struct.pack(">BH", kind, len(key.encode())) + key.encode() + write(kind, item) for key, (kind, item) in value.items())
    return b"".join(named) + b"\0"


def tag(value):
    if isinstance(value, tuple):
        return value
    kind, raw = signs.tag(value)
    return kind, parse(raw, 0, kind)[0]


def plain(kind, value):
    if kind == 8:
        return value.decode()
    if kind == 9:
        return [plain(value[0], item) for item in value[1]]
    if kind == 10:
        return {key: plain(*item) for key, item in value.items()}
    return value


def stacks(count):
    return [{"Slot": 0, "id": "minecraft:stone", "count": count}]


def chest(count, **fields):
    return {"id": "minecraft:chest", "Items": stacks(count), **fields}


def without(entry, *keys):
    return {key: value for key, value in entry.items() if key not in keys}


TEMPLATE = {
    "valid": ("chest", chest(1)),
    "no id": ("chest", without(chest(2), "id")),
    "unknown id": ("chest", chest(3, id="mcrs:secret")),
    "id of another type": ("chest", chest(4, id="minecraft:furnace")),
    "id as an Int": ("chest", chest(5, id=1)),
    "table and stacks": ("chest", chest(6, LootTable=TABLE)),
    "table and a stack of a pot": ("decorated_pot", {"id": "minecraft:decorated_pot", "item": stacks(7)[0], "LootTable": TABLE}),
    "table as an Int, with stacks": ("chest", chest(8, LootTable=1)),
    "table with an invalid name, with stacks": ("chest", chest(9, LootTable="A B")),
    "seed with no table, with stacks": ("chest", chest(10, LootTableSeed=5)),
    "stacks as a String": ("chest", chest(11, Items="x", CustomName="n")),
    "unknown item in one stack": ("chest", chest(12, Items=stacks(12) + [{"Slot": 1, "id": "mcrs:secret", "count": 1}])),
    "time of a furnace as a String": ("furnace", {"id": "minecraft:furnace", "cooking_time_spent": "x", "Items": stacks(13)}),
    "block with no block entity": ("stone", chest(14)),
}
STORED = {
    "valid": lambda entry: entry,
    "no id": lambda entry: without(entry, "id"),
    "id as an Int": lambda entry: {**entry, "id": tag(1)},
    "unknown id": lambda entry: {**entry, "id": tag("mcrs:secret")},
    "id of another type": lambda entry: {**entry, "id": tag("minecraft:furnace")},
    "no x": lambda entry: without(entry, "x"),
    "no y": lambda entry: without(entry, "y"),
    "x as a Short": lambda entry: {**entry, "x": (SHORT, entry["x"][1])},
    "x as a Long": lambda entry: {**entry, "x": (LONG, entry["x"][1])},
    "x as a Long past the Int range": lambda entry: {**entry, "x": (LONG, entry["x"][1] + (1 << 32))},
    "x as a Double with a fraction": lambda entry: {**entry, "x": (DOUBLE, entry["x"][1] + 0.7)},
    "x as a String": lambda entry: {**entry, "x": tag("x")},
    "x in the next column": lambda entry: {**entry, "x": tag(entry["x"][1] + 16)},
    "z in another column": lambda entry: {**entry, "z": tag(entry["z"][1] - 160)},
    "y above the dimension": lambda entry: {**entry, "y": tag(1000)},
    "position of stone": lambda entry: {**entry, "y": tag(99)},
    "table and stacks": lambda entry: {**entry, "LootTable": tag(TABLE)},
    "stacks as a String": lambda entry: {**entry, "Items": tag("x")},
    "first of two entries with one position": lambda entry: entry,
    "second of two entries with one position": lambda entry: {**entry, "x": tag(entry["x"][1] - 2)},
}


def place_of(index):
    return 1 + index % 7 * 2, 100, 2 + index // 7 * 3


def write_pack(world):
    blocks = [
        {"pos": [index, 0, 0], "state": index, "nbt": nbt} for index, (_, nbt) in enumerate(TEMPLATE.values())
    ]
    template = {
        "DataVersion": signs.VERSION["world_version"],
        "size": [len(TEMPLATE), 1, 1],
        "palette": [{"id": f"minecraft:{block}"} for block, _ in TEMPLATE.values()],
        "blocks": blocks,
        "entities": [],
    }
    major = signs.VERSION["pack_version"]["data_major"]
    data = world / "datapacks/broken/data/mcrs"
    for name in ("structure", "worldgen/structure", "worldgen/structure_set", "worldgen/template_pool"):
        (data / name).mkdir(parents=True)
    (data.parents[1] / "pack.mcmeta").write_text(json.dumps({"pack": {"description": "", "min_format": major, "max_format": major}}))
    (data / "structure/broken.nbt").write_bytes(gzip.compress(b"\x0a\0\0" + signs.tag(template)[1]))
    (data / "structure/unreadable.nbt").write_bytes(UNREADABLE)
    for structure, name in (("house", "broken"), ("ruin", "unreadable")):
        element = {"element_type": "minecraft:single_pool_element", "location": f"mcrs:{name}", "processors": "minecraft:empty", "projection": "rigid"}
        pool = {"fallback": "minecraft:empty", "elements": [{"weight": 1, "element": element}]}
        jigsaw = {
            "type": "minecraft:jigsaw", "biomes": "#minecraft:is_overworld", "spawn_overrides": {}, "step": "surface_structures",
            "start_pool": f"mcrs:{structure}", "size": 1, "start_height": {"absolute": 120},
            "max_distance_from_center": 80, "use_expansion_hack": False,
        }
        spread = {"structures": [{"structure": f"mcrs:{structure}", "weight": 1}], "placement": {"type": "minecraft:random_spread", "salt": 1, "spacing": 32, "separation": 8}}
        (data / f"worldgen/template_pool/{structure}.json").write_text(json.dumps(pool))
        (data / f"worldgen/structure/{structure}.json").write_text(json.dumps(jigsaw))
        (data / f"worldgen/structure_set/{structure}.json").write_text(json.dumps(spread))


def column(data):
    start = (struct.unpack(">I", data[:4])[0] >> 8) * 4096
    assert data[start + 4] == 3
    return parse(data, start + 8, 10)[0]


def saved_entities(work):
    data = signs.region(work).read_bytes()
    entries = []
    for (location,) in struct.iter_unpack(">I", data[:4096]):
        if location:
            start = (location >> 8) * 4096
            assert data[start + 4] == 3
            entries += parse(data, start + 8, 10)[0]["block_entities"][1][1]
    return [plain(10, entry) for entry in entries]


def change_column(work):
    path = signs.region(work)
    data = bytearray(path.read_bytes())
    fields = column(data)
    element, entries = fields["block_entities"][1]
    by_place = {tuple(entry[axis][1] for axis in "xyz"): entry for entry in entries}
    used = [change(by_place[place_of(index)]) for index, change in enumerate(STORED.values())]
    fields["block_entities"] = (9, (10, used))
    payload = b"\x0a\0\0" + write(10, fields)
    data += bytes(-len(data) % 4096)
    sector, sectors = len(data) // 4096, (len(payload) + 5 + 4095) // 4096
    data[:4] = struct.pack(">I", sector << 8 | sectors)
    data += (struct.pack(">IB", len(payload) + 1, 3) + payload).ljust(sectors * 4096, b"\0")
    path.write_bytes(data)
    return [plain(10, entry) for entry in used]


def log(server, start):
    said = (re.sub(r"^\[[\d:]+\] \[[^]]*/(\w+)\]:? ?", r"\1 ", line) for line in server.lines[start:])
    problems = [line for line in said if re.match(r"WARN |ERROR |  \S|minecraft:\w+ //", line) and not re.search("OFFLINE|authenticate|internet access|online-mode", line)]
    named = (re.sub(r"\[[a-z]+(\.[\w$]+){2,}\] ?|( //)? \b[a-z]+(\.[\w$]+){3,}(@[0-9a-f]+)?|@?\b[A-Z]\w+(?=\{x=)|\b[A-Z]\w+(?=\[\{)", "", line) for line in problems)
    return [re.sub(r"\w+\[minecraft:root / ([^]]+)\]", r"\1", line) for line in named]


def held(server, x, y, z):
    return server.ask(f"data get block {x} {y} {z}", "has the following block data: .*|is not a block entity|not loaded")[0]


def of_case(entries, index):
    def count(entry):
        stacks = entry["Items"] if isinstance(entry.get("Items"), list) else [entry.get("item", {})]
        return [stack.get("count") for stack in stacks]

    place = dict(zip("xyz", place_of(index)))
    return [entry for entry in entries if index + 1 in count(entry) and entry["y"] <= 100 or place.items() <= entry.items()]


def main():
    jar = signs.harness.server_jar(signs.PORT)
    work = Path(tempfile.mkdtemp(prefix="block-entity-invalid-"))
    (work / "eula.txt").write_text("eula=true\n")
    (work / "server.properties").write_text(signs.PROPERTIES)
    write_pack(work / "world")
    out = []
    server = signs.start(jar, work)
    try:
        out.append({"step": "start with the pack", "log": log(server, 0)})
        server.ask("forceload add 0 0 95 63", "force loaded")
        start = len(server.lines)
        answer = server.ask(f"place template mcrs:broken 0 110 {TEMPLATE_Z}", "Loaded template.*|There is no.*|Failed to place.*")[0]
        out.append({"step": "place template mcrs:broken", "answer": answer})
        for x, name in enumerate(TEMPLATE):
            out.append({"from": "template", "case": name, "data": held(server, x, 110, TEMPLATE_Z)})
        out[1]["log"] = log(server, start)
        for command in ("template mcrs:unreadable", "template mcrs:missing", "structure mcrs:house", "structure mcrs:ruin"):
            start = len(server.lines)
            answer = server.ask(f"place {command} 40 110 {HOUSE_Z}", "Generated structure.*|Loaded template.*|There is no.*|Failed to place.*")[0]
            out.append({"step": f"place {command}", "answer": answer, "log": log(server, start)})
        server.ask("fill 0 99 0 15 99 15 stone", "Successfully filled")
        for index in range(len(STORED)):
            x, y, z = place_of(index)
            server.ask(f"setblock {x} {y} {z} chest{{Items:{json.dumps(stacks(index + 1))}}}", "Changed the block")
        server.ask("setblock 0 100 2 chest", "Changed the block")
        server.stop()
        entries = [entry for entry in saved_entities(work) if entry["y"] == 119]
        out.append({"step": "save of the structure mcrs:house", "entries": entries})
        written = change_column(work)
        server = signs.start(jar, work)
        answers = [held(server, *place_of(index)) for index in range(len(STORED))]
        server.ask("setblock 0 101 15 stone", "Changed the block")
        out.append({"step": "load of the changed column", "log": log(server, 0)})
        server.stop()
        after = saved_entities(work)
        for index, (name, entry) in enumerate(zip(STORED, written)):
            out.append({"from": "save file", "case": name, "written": entry, "data": answers[index], "next save": of_case(after, index)})
        Path(sys.argv[1]).write_text("".join(json.dumps(line) + "\n" for line in out))
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
