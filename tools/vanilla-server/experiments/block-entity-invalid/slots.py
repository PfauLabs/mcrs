"""Give a vanilla server stacks with each kind of Slot in a campfire, a shelf and a chest, and print what it holds.

Usage: MINECRAFT_EULA=true VANILLA_PORT=25587 python3 slots.py OUT.jsonl

Each case of CASES is the list of the Slot tags of `Items`, and None is an entry with no Slot. The stack
of an entry has its number in the list as its count. The console places each case with setblock. Then
the script stops the server, writes the same lists into the region file and starts the server again. A
row holds the written Slot tags, and the pairs of Slot and count in the client data of the chunk packet
and in the next save. The campfires are not lit, so that no stack leaves them.
"""
import importlib.util
import json
import math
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

BYTE, SHORT, INT, LONG, FLOAT, DOUBLE, STRING = 1, 2, 3, 4, 5, 6, 8
SUFFIX = {BYTE: "b", SHORT: "s", INT: "", LONG: "L", FLOAT: "f", DOUBLE: "d"}
CASES = {
    "Byte": [(BYTE, 1)],
    "Short": [(SHORT, 1)],
    "Int": [(INT, 1)],
    "Long": [(LONG, 1)],
    "Float": [(FLOAT, 1.0)],
    "Double": [(DOUBLE, 1.0)],
    "Float with a fraction": [(FLOAT, 1.75)],
    "Double with a fraction": [(DOUBLE, 1.75)],
    "negative Double above -1": [(DOUBLE, -0.5)],
    "Int 257": [(INT, 257)],
    "Short 257": [(SHORT, 257)],
    "Long 257": [(LONG, 257)],
    "Long 4294967297": [(LONG, 4294967297)],
    "Float 257": [(FLOAT, 257.0)],
    "Double 257": [(DOUBLE, 257.0)],
    "Double 4294967297": [(DOUBLE, 4294967297.0)],
    "Int -255": [(INT, -255)],
    "Double -255": [(DOUBLE, -255.0)],
    "Byte -1": [(BYTE, -1)],
    "Int -1": [(INT, -1)],
    "Int 200": [(INT, 200)],
    "last slot of a shelf": [(BYTE, 2)],
    "last slot of a campfire": [(BYTE, 3)],
    "slot 4": [(BYTE, 4)],
    "last slot of a chest": [(BYTE, 26)],
    "slot 27": [(BYTE, 27)],
    "past the last slot, then a valid entry": [(INT, 100), (INT, 1)],
    "two entries with one slot": [(BYTE, 1), (BYTE, 1)],
    "Byte and Int with one slot": [(BYTE, 1), (INT, 1)],
    "no Slot": [None],
    "no Slot, two entries": [None, None],
    "no Slot, then slot 0": [None, (BYTE, 0)],
    "String": [(STRING, b"1")],
    "String, then a valid entry": [(STRING, b"1"), (BYTE, 1)],
    "descending slots": [(BYTE, 2), (BYTE, 0)],
    "not a number": [(DOUBLE, math.nan)],
}
BLOCKS = {"campfire": "campfire[lit=false]", "shelf": "oak_shelf", "chest": "chest"}


def place_of(kind, index):
    return index % 16, 100 + 2 * list(BLOCKS).index(kind), 2 + index // 16


def text(slot):
    kind, value = slot
    return json.dumps(value.decode()) if kind == STRING else f"{value}{SUFFIX[kind]}"


def snbt(slots):
    stacks = (("" if slot is None else f"Slot:{text(slot)},") + f'id:"minecraft:apple",count:{count}' for count, slot in enumerate(slots, 1))
    return "{Items:[" + ",".join(f"{{{stack}}}" for stack in stacks) + "]}"


def nbt(slots):
    stacks = []
    for count, slot in enumerate(slots, 1):
        stack = {"id": entities.tag("minecraft:apple"), "count": entities.tag(count)}
        stacks.append(stack if slot is None else {"Slot": slot, **stack})
    return 9, (10, stacks)


def held(entity):
    return None if entity == "END" else [[stack.get("Slot"), stack["count"]] for stack in entity["Items"]]


def rows(source, used, client, disk):
    for kind in BLOCKS:
        for index, (name, slots) in enumerate(CASES.items()):
            if index in used:
                place = place_of(kind, index)
                written = [None if slot is None else text(slot) for slot in slots]
                yield {"from": source, "block": kind, "case": name, "Slot": written, "client": held(client[place]), "save": held(disk[place])}


def write_column(work):
    path = signs.region(work)
    data = bytearray(path.read_bytes())
    fields = entities.column(data)
    by_place = {tuple(entry[axis][1] for axis in "xyz"): entry for entry in fields["block_entities"][1][1]}
    for kind in BLOCKS:
        for index, slots in enumerate(CASES.values()):
            by_place[place_of(kind, index)]["Items"] = nbt(slots)
    payload = b"\x0a\0\0" + entities.write(10, fields)
    data += bytes(-len(data) % 4096)
    sector, sectors = len(data) // 4096, (len(payload) + 5 + 4095) // 4096
    data[:4] = struct.pack(">I", sector << 8 | sectors)
    data += (struct.pack(">IB", len(payload) + 1, 3) + payload).ljust(sectors * 4096, b"\0")
    path.write_bytes(data)


def main():
    jar = signs.harness.server_jar(signs.PORT)
    work = Path(tempfile.mkdtemp(prefix="block-entity-slots-"))
    (work / "eula.txt").write_text("eula=true\n")
    (work / "server.properties").write_text(signs.PROPERTIES)
    out = []
    typed = {index for index, slots in enumerate(CASES.values()) if "nan" not in snbt(slots)}
    server = signs.start(jar, work)
    try:
        server.ask("forceload add 0 0 15 15", "force loaded")
        server.ask("setworldspawn 8 100 14", "Set the world spawn")
        server.ask("fill 0 99 0 15 99 15 stone", "Successfully filled")
        for kind, block in BLOCKS.items():
            for index, slots in enumerate(CASES.values()):
                x, y, z = place_of(kind, index)
                server.ask(f"setblock {x} {y} {z} {block}{snbt(slots) if index in typed else ''}", "Changed the block")
        client = signs.sent(work)
        server.stop()
        out += rows("console", typed, client, signs.saved(work))
        write_column(work)
        server = signs.start(jar, work)
        client = signs.sent(work)
        server.ask("setblock 0 110 12 stone", "Changed the block")
        out.append({"step": "load of the changed column", "log": entities.log(server, 0)})
        server.stop()
        out += rows("save file", range(len(CASES)), client, signs.saved(work))
        Path(sys.argv[1]).write_text("".join(json.dumps(line) + "\n" for line in out))
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
