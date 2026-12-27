"""Give a vanilla server creative stacks with NBT that does not decode, and print what is left.

Usage: MINECRAFT_EULA=true VANILLA_PORT=25585 python3 run.py OUT.jsonl [RELEASE]

Each case joins a new creative player. The player sends one set_creative_mode_slot, places the item
and clicks on the block with an empty hand. In a case with the word "setblock", the console places the
block with the same NBT. RELEASE is 26.4 when it is absent. For 1.21.4 and 1.21.5, the cases are the
forms of a test of free NBT in a lock.
"""
import json
import os
import shutil
import struct
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import harness
from bot import Bot, PLAY, read_varint, varint

PROTOCOLS = {"1.21.4": 769, "1.21.5": 770, "26.3": 777, "26.4": 778}
RELEASE = (sys.argv[2:] or ["26.4"])[0]
PROTOCOL = PROTOCOLS[RELEASE]
PORT = int(os.environ.get("VANILLA_PORT", "25585"))
TABLES = harness.ROOT / f"assets/mcrs/protocol_translation/{PROTOCOL}"
REGISTRIES = json.loads((TABLES / "registries.json").read_text())
HOTBAR = 36
FLOOR, SPOT = (2, 100, 0), (2, 101, 0)
UP = 1
PROPERTIES = f"""online-mode=false
white-list=false
server-ip=127.0.0.1
server-port={PORT}
level-type=minecraft\\:flat
generate-structures=false
spawn-monsters=false
gamemode=creative
view-distance=3
network-compression-threshold=-1
enforce-secure-profile=false
"""


class Byte(int):
    pass


def tag(value):
    if isinstance(value, Byte):
        return 1, struct.pack(">b", value)
    if isinstance(value, int):
        return 3, struct.pack(">i", value)
    if isinstance(value, str):
        raw = value.encode()
        return 8, struct.pack(">H", len(raw)) + raw
    if isinstance(value, list):
        items = [tag(item) for item in value]
        return 9, struct.pack(">Bi", items[0][0] if items else 0, len(items)) + b"".join(raw for _, raw in items)
    body = b""
    for key, child in value.items():
        kind, raw = tag(child)
        body += struct.pack(">BH", kind, len(key.encode())) + key.encode() + raw
    return 10, body + b"\0"


def nbt(value):
    kind, raw = tag(value)
    return bytes([kind]) + raw


def key_id(registry, key):
    return varint(REGISTRIES[f"minecraft:{registry}"].index(f"minecraft:{key}"))


def stack(item, component, value):
    """The network form of one stack with one added component."""
    head = varint(1) + key_id("item", item)
    if component is None:
        return head + varint(0) + varint(0)
    raw = key_id("block_entity_type", item) if component == "block_entity_data" and PROTOCOL >= 773 else b""
    raw += nbt(value)
    if PROTOCOL >= 770:
        raw = varint(len(raw)) + raw
    return head + varint(1) + varint(0) + key_id("data_component_type", component) + raw


def click(position, sequence):
    x, y, z = position
    packed = (x & 0x3FFFFFF) << 38 | (z & 0x3FFFFFF) << 12 | y & 0xFFF
    return varint(0) + struct.pack(">Q", packed) + varint(UP) + struct.pack(">fff??", 0.5, 1.0, 0.5, False, False) + varint(sequence)


UNKNOWN_COMPONENT = {"components": {"mcrs:none": 1}}
LOCKS = {
    "no lock": None,
    "valid": {"items": "minecraft:stick"},
    "unknown component type": UNKNOWN_COMPONENT,
    "item and unknown component type": {"items": "minecraft:stick", **UNKNOWN_COMPONENT},
    "component with a wrong value": {"items": "minecraft:stick", "components": {"minecraft:max_stack_size": "x"}},
    "unknown partial predicate type": {"items": "minecraft:stick", "predicates": {"mcrs:none": {}}},
    "partial predicate with a wrong value": {"items": "minecraft:stick", "predicates": {"minecraft:damage": {"durability": "x"}}},
    "unknown item": {"items": "mcrs:none"},
    "Int in place of the Compound": 5,
    "String in place of the Compound": "x",
}
GOOD = {"Slot": Byte(1), "id": "minecraft:dirt", "count": 1}
STONE = {"Slot": Byte(0), "id": "minecraft:stone", "count": 1}


PARTS = {
    "valid": {"minecraft:max_stack_size": 16},
    "unknown component type": {"mcrs:none": 1, "minecraft:max_stack_size": 16},
    "component with a wrong value": {"minecraft:max_stack_size": "x", "minecraft:damage": 1},
    "invalid nested lock": {"minecraft:lock": UNKNOWN_COMPONENT, "minecraft:damage": 1},
}
SNBT = {
    "String, plain": '{a:"x"}',
    "String, line break": '{a:"x\ny"}',
    "String, escape": '{a:"x\\ny"}',
    "String, digit key": "{1a:1b}",
    "String, plus key": "{+a:1b}",
    "String, word key": "{true:1b}",
    "String, mixed list": '{a:[1,"b"]}',
    "Compound, line break": {"a": "x\ny\tz"},
    "Compound, keys": {"1a": 1, "+a": 1, "true": 1},
    "Compound, mixed list": {"a": [{"": 1}, {"": "b"}]},
}


def cases():
    if PROTOCOL < 778:
        for name, value in SNBT.items():
            yield name, "chest", "lock", {"predicates": {"minecraft:custom_data": value}}
            tests = [{"blocks": "minecraft:stone", "nbt": value}]
            can_break = {"predicates": tests} if PROTOCOL == 769 else tests
            yield f"can_break, nbt, {name}", "chest", "lock", {"components": {"minecraft:can_break": can_break}}
        return
    for name, lock in LOCKS.items():
        yield f"component lock: {name}", "chest", None if lock is None else "lock", lock
        if lock is not None:
            yield f"block entity data, lock: {name}", "chest", "block_entity_data", {"lock": lock}
            yield f"setblock, lock: {name}", "chest", None, {"lock": lock}
    for name, components in PARTS.items():
        stacks = {"Items": [{**STONE, "components": components}, GOOD]}
        hover = {"text": "n", "hover_event": {"action": "show_item", "id": "minecraft:stone", "components": components}}
        record = {"RecordItem": {"id": "minecraft:music_disc_cat", "count": 1, "components": components}}
        yield f"component custom_name, hover: {name}", "chest", "custom_name", hover
        yield f"block entity data, Items: {name}", "chest", "block_entity_data", stacks
        yield f"block entity data, RecordItem: {name}", "jukebox", "block_entity_data", record
        for kind, value in {"Items": stacks, "CustomName": {"CustomName": hover}, "components": {"components": components}}.items():
            yield f"setblock, {kind}: {name}", "chest", None, value


def pump(bot, seconds):
    seen, end = [], time.monotonic() + seconds
    while time.monotonic() < end:
        for packet in bot.receive():
            if bot.state == PLAY:
                seen.append(bot.name_of(packet))
            bot.handle(packet, True)
    return seen


def said(server, command):
    start = len(server.lines)
    server.run(command, f"say mark-{start}")
    server.wait(f"mark-{start}", 30, start)
    return " ".join(line.split("]: ", 1)[-1] for line in server.lines[start:] if "mark-" not in line)


def play(server, console, item, component, value, capture):
    said(server, f"setblock {' '.join(map(str, SPOT))} air")
    bot = Bot(PORT, PROTOCOL, json.loads((TABLES / "packets.json").read_text()), capture, "Bot")
    row, start = {}, len(server.lines)
    try:
        bot.hello()
        while not bot.loaded:
            pump(bot, 0.2)
        server.run("tp Bot 0.5 101 0.5", "clear Bot")
        pump(bot, 1)
        bot.send("set_creative_mode_slot", struct.pack(">h", HOTBAR) + stack(item, component, value))
        pump(bot, 0.7)
        row["inventory"] = said(server, "data get entity Bot Inventory")
        if console:
            said(server, f"setblock {' '.join(map(str, SPOT))} {item}{json.dumps(value)}")
        else:
            bot.send("use_item_on", click(FLOOR, 1))
        pump(bot, 0.7)
        row["block"] = said(server, f"data get block {' '.join(map(str, SPOT))}")
        server.run("clear Bot")
        pump(bot, 0.5)
        bot.send("use_item_on", click(SPOT, 2))
        row["click"] = [
            f"{name} {body.hex()}" if name != "open_screen" else name
            for name, body in pump(bot, 0.7) if name in ("open_screen", "system_chat", "set_action_bar_text", "sound")
        ]
        row["session"] = "open"
    except (EOFError, ConnectionError):
        row["session"] = "closed"
    finally:
        bot.out.close()
        bot.sock.close()
    server.wait("Bot left the game", 30, start)
    row["log"] = [line for line in server.lines[start:] if any(word in line for word in ("WARN", "ERROR", "Serialization", "lost connection"))]
    return row


def main():
    os.environ["VANILLA_RELEASE"] = RELEASE
    jar = harness.server_jar(PORT)
    work = Path(tempfile.mkdtemp(prefix="creative-invalid-nbt-"))
    (work / "eula.txt").write_text("eula=true\n")
    (work / "server.properties").write_text(PROPERTIES)
    server = harness.Server(jar, work)
    try:
        server.wait(r"Done \(", 300)
        server.ask("forceload add -16 -16 16 16", "force loaded")
        server.ask("fill -3 100 -3 5 100 3 stone", "Successfully filled")
        with open(sys.argv[1], "w") as out:
            for name, item, component, value in cases():
                row = play(server, name.startswith("setblock"), item, component, value, work / "session.cap")
                out.write(json.dumps({"case": name, "value": value, **row}) + "\n")
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


main()
