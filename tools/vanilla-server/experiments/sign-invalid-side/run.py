"""Give a vanilla server signs and sign stacks with an invalid side text, and print what it holds.

Usage: MINECRAFT_EULA=true VANILLA_PORT=25587 python3 run.py OUT.jsonl

Each case of CASES is the front text of a sign and the component sign_text_front of a stack in a chest.
The console places both with setblock, and place template places both from a structure template. The
last three rows of values come from a save file: the script stops the server, changes the colour in the region file
and starts the server again. Each row holds the value of the sent chunk and of the next save.
"""
import gzip
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

EXPERIMENTS = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(EXPERIMENTS), str(EXPERIMENTS / "block-entity-client-data")]
import decode
import harness
from bot import Bot

PORT = int(os.environ.get("VANILLA_PORT", "25587"))
REPORTS = harness.ROOT / "assets/mcrs/reports"
PACKETS = harness.ROOT / "assets/mcrs/protocol_translation/778/packets.json"
VERSION = json.loads((harness.ROOT / "assets/minecraft/version.json").read_text())
PROPERTIES = f"""online-mode=false
white-list=false
server-ip=127.0.0.1
server-port={PORT}
level-type=minecraft\\:flat
generate-structures=false
spawn-monsters=false
gamemode=creative
view-distance=4
network-compression-threshold=-1
region-file-compression=none
enforce-secure-profile=false
"""
SIDE = {"messages": ["a", "b", "c", "d"], "filtered_messages": ["w", "b", "c", "d"], "color": "blue", "has_glowing_text": 1}
BACK = {"messages": ["e", "f", "g", "h"], "color": "red", "has_glowing_text": 1}
CASES = {
    "valid": SIDE,
    "unknown colour": {**SIDE, "color": "blurp"},
    "colour in upper case": {**SIDE, "color": "BLUE"},
    "colour as an Int": {**SIDE, "color": 14},
    "glowing flag as a String": {**SIDE, "has_glowing_text": "x"},
    "glowing flag as the Int 256": {**SIDE, "has_glowing_text": 256},
    "glowing flag as the Double 0.5": {**SIDE, "has_glowing_text": 0.5},
    "3 filtered messages": {**SIDE, "filtered_messages": ["w", "x", "y"]},
    "5 filtered messages": {**SIDE, "filtered_messages": ["w", "x", "y", "z", "v"]},
    "invalid filtered message": {**SIDE, "filtered_messages": ["w", 5, "y", "z"]},
    "filtered message with an unknown text colour": {**SIDE, "filtered_messages": [{"text": "w", "color": "nope"}, "x", "y", "z"]},
    "no messages": {key: SIDE[key] for key in ("filtered_messages", "color", "has_glowing_text")},
    "3 messages": {**SIDE, "messages": ["a", "b", "c"]},
    "5 messages": {**SIDE, "messages": ["a", "b", "c", "d", "e"]},
    "5 messages with an invalid message": {**SIDE, "messages": ["a", 5, "c", "d", "e"]},
    "messages as a String": {**SIDE, "messages": "a"},
    "invalid message": {**SIDE, "messages": ["a", 5, "c", "d"]},
    "message with an unknown text colour": {**SIDE, "messages": [{"text": "a", "color": "nope", "bold": 1}, "b", "c", "d"]},
    "message with other invalid style fields": {**SIDE, "messages": [{"text": "a", "color": "gold", "bold": "x", "font": 5, "click_event": {"action": "nope"}}, "b", "c", "d"]},
    "message with an invalid element of extra": {**SIDE, "messages": [{"text": "a", "bold": 1, "extra": ["x", 5]}, "b", "c", "d"]},
    "message with no content": {**SIDE, "messages": [{"bold": 1}, "b", "c", "d"]},
    "unknown colour and glowing flag as a String": {**SIDE, "color": "blurp", "has_glowing_text": "x"},
}
SIGNS, CHESTS = {"console": 2, "template": 6}, {"console": 4, "template": 8}
SAVED = 10


class Byte(int):
    pass


def tag(value):
    if isinstance(value, Byte):
        return 1, struct.pack(">b", value)
    if isinstance(value, int):
        return 3, struct.pack(">i", value)
    if isinstance(value, float):
        return 6, struct.pack(">d", value)
    if isinstance(value, str):
        return 8, struct.pack(">H", len(value.encode())) + value.encode()
    if isinstance(value, list):
        items = [tag(item) for item in value]
        if len({kind for kind, _ in items}) > 1:
            items = [tag({"": item}) for item in value]
        return 9, struct.pack(">Bi", items[0][0] if items else 0, len(items)) + b"".join(raw for _, raw in items)
    body = b""
    for key, child in value.items():
        kind, raw = tag(child)
        body += struct.pack(">BH", kind, len(key.encode())) + key.encode() + raw
    return 10, body + b"\0"


def sign(front):
    return {"front_text": front, "back_text": BACK, "is_waxed": 1}


def chest(front):
    return {"Items": [{"Slot": 0, "id": "minecraft:oak_sign", "count": 1, "components": {"minecraft:sign_text_front": front, "minecraft:sign_text_back": BACK}}]}


def write_pack(world):
    blocks = []
    for index, front in enumerate(CASES.values()):
        blocks.append({"pos": [index, 0, 0], "state": 0, "nbt": {"id": "minecraft:sign", **sign(front)}})
        blocks.append({"pos": [index, 0, 2], "state": 1, "nbt": {"id": "minecraft:chest", **chest(front)}})
    template = {
        "DataVersion": VERSION["world_version"],
        "size": [len(CASES), 1, 3],
        "palette": [{"id": "minecraft:oak_sign"}, {"id": "minecraft:chest"}],
        "blocks": blocks,
        "entities": [],
    }
    pack = world / "datapacks/signs"
    (pack / "data/mcrs/structure").mkdir(parents=True)
    major = VERSION["pack_version"]["data_major"]
    (pack / "pack.mcmeta").write_text(json.dumps({"pack": {"description": "", "min_format": major, "max_format": major}}))
    (pack / "data/mcrs/structure/signs.nbt").write_bytes(gzip.compress(b"\x0a\0\0" + tag(template)[1]))


def region(work):
    found = [path for path in (work / "world").rglob("region/r.0.0.mca") if "nether" not in str(path) and "the_end" not in str(path)]
    assert len(found) == 1, found
    return found[0]


def saved(work):
    data = region(work).read_bytes()
    held = {}
    for (location,) in struct.iter_unpack(">I", data[:4096]):
        if location:
            start = (location >> 8) * 4096
            assert data[start + 4] == 3
            chunk, _ = decode.tag(data, start + 8, 10)
            for entity in chunk["block_entities"]:
                held[entity["x"], entity["y"], entity["z"]] = entity
    return held


def sent(work):
    capture = work / "session.cap"
    bot = Bot(PORT, VERSION["protocol_version"], json.loads(PACKETS.read_text()), capture, "Bot")
    ended, _ = bot.run(8, [], True)
    assert not ended
    script = EXPERIMENTS / "block-entity-client-data/decode.py"
    text = subprocess.run(
        [sys.executable, str(script), str(capture), str(REPORTS / "registries.json"), str(REPORTS / "packets.json")],
        check=True, stdout=subprocess.PIPE, text=True,
    ).stdout
    held = {}
    for line in text.splitlines():
        place, value = line.split(" ", 1)[1].split(") ", 1)
        value = value.split(" ", 1)[1]
        held[tuple(map(int, place[1:].split(",")))] = None if value == "END" else json.loads(value)
    return held


def start(jar, work):
    server = harness.Server(jar, work)
    try:
        server.wait(r"Done \(", 300)
    except BaseException:
        server.stop()
        raise
    return server


def rows(kind, name, at, client, disk):
    place = (at[0], 100, at[1])
    entity = disk[place]
    if entity["id"] == "minecraft:chest":
        yield {"from": kind, "case": name, "stack": entity["Items"][0].get("components")}
    else:
        keys = ("front_text", "back_text", "is_waxed")
        yield {"from": kind, "case": name, "client": client[place], "save": {key: entity.get(key) for key in keys}}


def place(server, x, z, block, value):
    server.ask(f"setblock {x} 100 {z} {block}{json.dumps(value)}", "Changed the block")


def main():
    jar = harness.server_jar(PORT)
    work = Path(tempfile.mkdtemp(prefix="sign-invalid-side-"))
    (work / "eula.txt").write_text("eula=true\n")
    (work / "server.properties").write_text(PROPERTIES)
    write_pack(work / "world")
    out = []
    server = start(jar, work)
    try:
        server.ask("forceload add 0 0 31 15", "force loaded")
        server.ask("setworldspawn 8 100 14", "Set the world spawn")
        server.ask("fill 0 99 0 31 99 15 stone", "Successfully filled")
        for index, front in enumerate(CASES.values()):
            place(server, index, SIGNS["console"], "oak_sign", sign(front))
            place(server, index, CHESTS["console"], "chest", chest(front))
        server.ask(f"place template mcrs:signs 0 100 {SIGNS['template']}", "(Loaded|Generated|Placed) template")
        place(server, 0, SAVED, "oak_sign", sign({**SIDE, "color": "white"}))
        place(server, 1, SAVED, "chest", chest({**SIDE, "color": "white"}))
        place(server, 2, SAVED, "oak_sign", {"front_text": SIDE, "back_text": {**SIDE, "color": "white"}})
        for name, front in CASES.items():
            answer = server.ask(
                f"item replace block 1 100 {SAVED} container.1 with oak_sign[sign_text_front={json.dumps(front)}]",
                "Malformed 'minecraft:sign_text_front'|with \\[Oak Sign\\]",
            )
            out.append({"from": "command argument", "case": name, "accepted": answer[0].startswith("with")})
        client = sent(work)
        server.stop()
        disk = saved(work)
        for index, name in enumerate(CASES):
            for table in (SIGNS, CHESTS):
                for kind, z in table.items():
                    out += rows(kind, name, (index, z), client, disk)
        path = region(work)
        data = path.read_bytes()
        old, new = b"\x00\x05color\x00\x05white", b"\x00\x05color\x00\x05whitf"
        assert data.count(old) == 3, data.count(old)
        path.write_bytes(data.replace(old, new))
        server = start(jar, work)
        client = sent(work)
        server.ask("setblock 0 101 12 stone", "Changed the block")
        server.stop()
        assert new not in region(work).read_bytes()
        disk = saved(work)
        for x, name in enumerate(("unknown colour", "unknown colour", "unknown colour of the back text")):
            out += rows("save file", name, (x, SAVED), client, disk)
        Path(sys.argv[1]).write_text("".join(json.dumps(row) + "\n" for row in out))
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
