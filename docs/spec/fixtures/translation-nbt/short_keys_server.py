"""Give a vanilla server of release 26.4 keys with no namespace, and print the client data that it sends.

usage: MINECRAFT_EULA=true VANILLA_PORT=25587 python3 short_keys_server.py OUT.jsonl

The console places the block entities of CASES. The structure of a data pack gives the same data. The
script then stops the server and changes the key `minecraft:zombie` of the save to `wandering_trader`.
It starts the server again for the rows of the save file. A jukebox song and an enchantment of the pack
also name their entries with no namespace.
"""
import gzip
import json
import shutil
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "tools/vanilla-server/experiments/sign-invalid-side"))
import run as signs

PASSENGERS = {"Passengers": [{"id": "cow"}]}
SPAWNER = {"id": "mob_spawner", "SpawnData": {"entity": {"id": "pig", **PASSENGERS}}}


def spawner(entity):
    return "spawner", {"SpawnData": {"entity": entity}}


CASES = {
    "spawner": spawner({"id": "pig", **PASSENGERS}),
    "spawner, empty namespace": spawner({"id": ":pig"}),
    "spawner, String state": spawner({"id": "falling_block", "BlockState": "sand"}),
    "spawner, Compound state": spawner({"id": "falling_block", "BlockState": {"id": "oak_stairs", "properties": {"facing": "east"}}}),
    "spawner, stack": spawner({"id": "item", "Item": {"id": "apple", "count": 1}}),
    "spawner, minecart": spawner({"id": "spawner_minecart", "SpawnData": {"entity": {"id": "pig"}}}),
    "trial spawner": ("trial_spawner", {"spawn_data": {"entity": {"id": "pig", **PASSENGERS}}}),
    "shelf": ("oak_shelf", {"Items": [{"Slot": 0, "id": "spawner", "count": 1, "components": {"block_entity_data": SPAWNER}}]}),
    "pot": ("decorated_pot", {"sherds": {"front": {"id": "arms_up_pottery_sherd"}}, "item": {"id": "apple", "count": 1}}),
    "beacon": ("beacon", {"primary_effect": "speed"}),
    "jigsaw": ("jigsaw", {"final_state": "bush", "name": "egg"}),
    "structure block": ("structure_block", {"metadata": "bush", "author": "egg"}),
    "test block": ("test_block", {"message": "bush"}),
    "save": spawner({"id": "zombie", **PASSENGERS}),
}
TYPES = {"spawner": "mob_spawner", "oak_shelf": "shelf"}
CONSOLE, TEMPLATE, PISTON = 2, 4, 8
SONG = {"sound_event": "music_disc.13", "description": "bush", "length_in_seconds": 1.0, "comparator_output": 1}
ENCHANTMENT = {
    "description": "egg", "supported_items": ["diamond_sword"], "weight": 1, "max_level": 1,
    "min_cost": {"base": 1, "per_level_above_first": 1}, "max_cost": {"base": 1, "per_level_above_first": 1},
    "anvil_cost": 1, "slots": ["mainhand"], "effects": {},
}


def write_pack(world):
    template = {
        "DataVersion": signs.VERSION["world_version"],
        "size": [len(CASES), 1, 1],
        "palette": [{"id": f"minecraft:{block}"} for block, _ in CASES.values()],
        "blocks": [
            {"pos": [x, 0, 0], "state": x, "nbt": {"id": f"minecraft:{TYPES.get(block, block)}", **data}}
            for x, (block, data) in enumerate(CASES.values())
        ],
        "entities": [],
    }
    pack = world / "datapacks/short"
    major = signs.VERSION["pack_version"]["data_major"]
    files = {
        "pack.mcmeta": json.dumps({"pack": {"description": "", "min_format": major, "max_format": major}}).encode(),
        "data/mcrs/structure/short.nbt": gzip.compress(b"\x0a\0\0" + signs.tag(template)[1]),
        "data/mcrs/jukebox_song/short.json": json.dumps(SONG).encode(),
        "data/mcrs/enchantment/short.json": json.dumps(ENCHANTMENT).encode(),
    }
    for path, data in files.items():
        (pack / path).parent.mkdir(parents=True, exist_ok=True)
        (pack / path).write_bytes(data)


def string(packet, at):
    length, at = signs.decode.varint(packet, at)
    return packet[at:at + length].decode(), at + length


def bodies(capture):
    data = capture.read_bytes()
    table = json.loads(signs.PACKETS.read_text())["configuration/clientbound"]
    at = 8
    while at < len(data):
        _, direction, state, _, length = signs.struct.unpack_from(">QBBII", data, at)
        packet, at = data[at + 18:at + 18 + length], at + 18 + length
        if direction != 1 or state != 3:
            continue
        number, p = signs.decode.varint(packet, 0)
        if table[number] != "minecraft:registry_data":
            continue
        registry, p = string(packet, p)
        count, p = signs.decode.varint(packet, p)
        for _ in range(count):
            key, p = string(packet, p)
            present, p = packet[p], p + 1
            body = None
            if present:
                body, p = signs.decode.tag(packet, p + 1, packet[p])
            if key == "mcrs:short":
                yield registry, body


def rows(origin, z, client):
    return [
        {"from": origin, "case": name, "given": data, "client": client[x, 100, z]}
        for x, (name, (_, data)) in enumerate(CASES.items())
        if origin != "save file" or name == "save"
    ]


def main():
    jar = signs.harness.server_jar(signs.PORT)
    work = Path(tempfile.mkdtemp(prefix="short-keys-"))
    (work / "eula.txt").write_text("eula=true\n")
    (work / "server.properties").write_text(signs.PROPERTIES)
    write_pack(work / "world")
    server = signs.start(jar, work)
    try:
        server.ask("forceload add 0 0 31 15", "force loaded")
        server.ask("setworldspawn 8 100 14", "Set the world spawn")
        server.ask("fill 0 99 0 31 99 15 stone", "Successfully filled")
        server.ask("tick freeze", "frozen")
        for x, (block, data) in enumerate(CASES.values()):
            server.ask(f"setblock {x} 100 {CONSOLE} {block}{json.dumps(data)}", "Changed the block")
        server.ask(f"place template mcrs:short 0 100 {TEMPLATE}", "template")
        server.ask(f"setblock 0 100 {PISTON} piston[facing=east]", "Changed the block")
        server.ask(f"setblock 1 100 {PISTON} oak_planks", "Changed the block")
        server.run(f"setblock 0 101 {PISTON} redstone_block", "tick step 1")
        time.sleep(1)
        server.ask(f'data merge block 2 100 {PISTON} {{blockState:"sand"}}', "Modified block data")
        client = signs.sent(work)
        out = rows("console", CONSOLE, client) + rows("structure", TEMPLATE, client)
        out.append({"from": "console", "case": "piston", "given": {"blockState": "sand"}, "client": client[2, 100, PISTON]})
        given = {"minecraft:jukebox_song": SONG, "minecraft:enchantment": ENCHANTMENT}
        for registry, body in bodies(work / "session.cap"):
            out.append({"from": "data pack", "case": registry, "given": given[registry], "client": body})
        server.stop()
        path = signs.region(work)
        data = path.read_bytes()
        assert b"\0\x10minecraft:zombie" in data
        path.write_bytes(data.replace(b"\0\x10minecraft:zombie", b"\0\x10wandering_trader"))
        server = signs.start(jar, work)
        out += rows("save file", CONSOLE, signs.sent(work))
        Path(sys.argv[1]).write_text("".join(json.dumps(row) + "\n" for row in out))
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
