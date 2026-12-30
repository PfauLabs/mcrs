"""Give a vanilla server a column with each form of a moved block state, and with two entries of one position.

Usage: MINECRAFT_EULA=true VANILLA_PORT=25587 python3 entries.py OUT.jsonl

The script starts the server, places the blocks, and stops the server. Then it writes the list
`block_entities` of the column 0 0. Each case of STATES is the `blockState` of a moving piston. Each
case of PAIRS is a block and the entries of its position, in their order. The stack of the entry n
has the count n. A case with a `y` outside the dimension has the `y` 1000 for each entry. The script
starts the server again and freezes the ticks before the column loads, so that no piston ends its
move. A row holds the client data of the position and the entries of the next save at that position.
"""
import importlib.util
import json
import shutil
import struct
import sys
import tempfile
from pathlib import Path

spec = importlib.util.spec_from_file_location("entities", Path(__file__).with_name("run.py"))
entities = importlib.util.module_from_spec(spec)
sys.path.pop(0)
spec.loader.exec_module(entities)
signs = entities.signs

STAIRS = "minecraft:oak_stairs"
ALL = {"facing": "east", "half": "top", "shape": "straight", "waterlogged": "false"}
DEFAULT = {"facing": "north", "half": "bottom", "shape": "straight", "waterlogged": "false"}
STATES = {
    "string": "minecraft:stone",
    "string of a block with properties": STAIRS,
    "string without a namespace": "stone",
    "string with properties": f"{STAIRS}[facing=east]",
    "string with an unknown block": "mcrs:secret",
    "empty string": "",
    "compound without properties": {"id": STAIRS},
    "compound of the default state": {"id": STAIRS, "properties": DEFAULT},
    "compound of a block without properties": {"id": "minecraft:stone"},
    "compound without a namespace": {"id": "stone"},
    "compound with each property": {"id": STAIRS, "properties": ALL},
    "compound with one property": {"id": STAIRS, "properties": {"facing": "east"}},
    "unknown block": {"id": "mcrs:secret", "properties": {"facing": "east"}},
    "unknown property": {"id": STAIRS, "properties": {"facing": "east", "secret": "x"}},
    "unknown property of a block without properties": {"id": "minecraft:stone", "properties": {"secret": "x"}},
    "invalid property value": {"id": STAIRS, "properties": {"facing": "up", "half": "top"}},
    "property value as a Byte": {"id": STAIRS, "properties": {"waterlogged": signs.Byte(1), "half": "top"}},
    "property value as an Int": {"id": STAIRS, "properties": {"facing": 1, "half": "top"}},
    "properties as a String": {"id": STAIRS, "properties": "x"},
    "no id": {"properties": {"facing": "east"}},
    "id as an Int": {"id": 1, "properties": {"facing": "east"}},
    "empty compound": {},
    "old names": {"Name": STAIRS, "Properties": {"facing": "east"}},
    "Int": 1,
    "absent": None,
}
VALID = {}
UNKNOWN, NO_ID, OTHER = {"id": "mcrs:secret"}, {"id": None}, {"id": "minecraft:furnace"}
STRING = {"Items": "x"}
PACKED = {"keepPacked": signs.Byte(1)}
PAIRS = {
    "valid": ("chest", [VALID]),
    "two valid": ("chest", [VALID, VALID]),
    "valid, then unknown id": ("chest", [VALID, UNKNOWN]),
    "unknown id, then valid": ("chest", [UNKNOWN, VALID]),
    "valid, then no id": ("chest", [VALID, NO_ID]),
    "no id, then valid": ("chest", [NO_ID, VALID]),
    "valid, then id of another type": ("chest", [VALID, OTHER]),
    "id of another type, then valid": ("chest", [OTHER, VALID]),
    "valid, then stacks as a String": ("chest", [VALID, STRING]),
    "stacks as a String, then valid": ("chest", [STRING, VALID]),
    "unknown id, twice": ("chest", [UNKNOWN, UNKNOWN]),
    "keepPacked 1": ("chest", [PACKED]),
    "keepPacked 1, then valid": ("chest", [PACKED, VALID]),
    "valid, then keepPacked 1": ("chest", [VALID, PACKED]),
    "sign with an unknown id": ("oak_sign", [UNKNOWN]),
    "skull with an unknown id": ("skeleton_skull", [UNKNOWN]),
    "stone, two valid": ("stone", [VALID, VALID]),
    "y outside the dimension, two valid": ("chest", [VALID, VALID]),
    "y outside the dimension, unknown id, twice": ("chest", [UNKNOWN, UNKNOWN]),
}


def state_place(index):
    return index % 16, 100, 11 + index // 16 * 2


def pair_place(index):
    return index % 8 * 2, 100, 2 + index // 8 * 3


def entry(index, name, number, change):
    x, y, z = pair_place(index)
    fields = {"id": "minecraft:chest", "x": x, "y": 1000 if name.startswith("y outside") else y, "z": z, "Items": entities.stacks(number), "keepPacked": signs.Byte(0), **change}
    return {key: entities.tag(value) for key, value in fields.items() if value is not None}


def write_column(work):
    path = signs.region(work)
    data = bytearray(path.read_bytes())
    fields = entities.column(data)
    pistons = []
    for index, state in enumerate(STATES.values()):
        x, y, z = state_place(index)
        piston = {"id": "minecraft:piston", "x": x, "y": y, "z": z, "facing": 5, "progress": 0.0, "extending": signs.Byte(1), "source": signs.Byte(0), "keepPacked": signs.Byte(0), "blockState": state}
        pistons.append({key: entities.tag(value) for key, value in piston.items() if value is not None})
    entries = pistons + [entry(index, name, number, change) for index, (name, (_, changes)) in enumerate(PAIRS.items()) for number, change in enumerate(changes, 1)]
    fields["block_entities"] = (9, (10, entries))
    payload = b"\x0a\0\0" + entities.write(10, fields)
    data += bytes(-len(data) % 4096)
    sector, sectors = len(data) // 4096, (len(payload) + 5 + 4095) // 4096
    data[:4] = struct.pack(">I", sector << 8 | sectors)
    data += (struct.pack(">IB", len(payload) + 1, 3) + payload).ljust(sectors * 4096, b"\0")
    path.write_bytes(data)
    return [entities.plain(10, item) for item in entries[len(pistons):]]


def types(work):
    data = signs.region(work).read_bytes()
    first = entities.column(data)["block_entities"][1][1][0]
    names = {1: "Byte", 3: "Int", 8: "String", 9: "List", 10: "Compound"}
    return {key: names.get(kind, kind) for key, (kind, _) in sorted(first.items())}


def main():
    jar = signs.harness.server_jar(signs.PORT)
    work = Path(tempfile.mkdtemp(prefix="block-entity-entries-"))
    (work / "eula.txt").write_text("eula=true\n")
    (work / "server.properties").write_text(signs.PROPERTIES)
    out = []
    server = signs.start(jar, work)
    try:
        server.ask("forceload add 0 0", "force loaded")
        server.ask("setworldspawn 8 100 40", "Set the world spawn")
        server.ask("fill 0 99 0 15 99 15 stone", "Successfully filled")
        for index in range(len(STATES)):
            x, y, z = state_place(index)
            server.ask(f"setblock {x} {y} {z} moving_piston", "Changed the block")
        for index, (block, _) in enumerate(PAIRS.values()):
            if block != "stone":
                x, y, z = pair_place(index)
                server.ask(f"setblock {x} {y} {z} {block}", "Changed the block")
        server.ask("forceload remove 0 0", "Unmarked|force loaded")
        server.stop()
        out.append({"step": "tags of a saved chest", "types": types(work)})
        written = write_column(work)
        server = signs.start(jar, work)
        server.ask("tick freeze", "frozen")
        server.ask("forceload add 0 0", "force loaded")
        client = signs.sent(work)
        answers = [entities.held(server, *pair_place(index)) for index in range(len(PAIRS))]
        server.ask("setblock 15 110 15 stone", "Changed the block")
        out.append({"step": "load of the changed column", "log": entities.log(server, 0)})
        server.stop()
        after = entities.saved_entities(work)
        for index, (name, state) in enumerate(STATES.items()):
            place = state_place(index)
            sent, saved = client.get(place), next((item for item in after if (item["x"], item["y"], item["z"]) == place), None)
            out.append({"from": "save file", "case": name, "blockState": state, "client": sent and sent.get("blockState"), "next save": saved and saved.get("blockState")})
        for index, name in enumerate(PAIRS):
            x, y, z = pair_place(index)
            here = lambda items: [item for item in items if (item["x"], item["z"]) == (x, z)]
            out.append({"from": "save file", "case": name, "written": here(written), "data": answers[index], "chunk entry": (x, y, z) in client, "client": client.get((x, y, z)), "next save": here(after)})
        Path(sys.argv[1]).write_text("".join(json.dumps(line) + "\n" for line in out))
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
