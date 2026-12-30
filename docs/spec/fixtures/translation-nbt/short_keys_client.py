"""Give vanilla clients and servers of older releases keys with no namespace, and print what each reads.

usage: MINECRAFT_EULA=true python3 short_keys_client.py OUT.jsonl RELEASE...

For each release, the console summons entities with such keys and reads them back. A hidden client then
gets one injected `block_entity_data` of a spawner for each marker of FRAMES. The log of a
client names a key that it does not have. A row of a client has the forms of the last key of the case in
that log. A block state has the two keys `Name`
and `id`, because one form is for 26.2 and older, and the other is for 26.3 and newer.
"""
import json
import os
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
TOOL = ROOT / "tools/vanilla-server/experiments/translation-776"
PROTOCOLS = {
    "1.21.4": 769, "1.21.5": 770, "1.21.6": 771, "1.21.8": 772, "1.21.10": 773,
    "1.21.11": 774, "26.1.2": 775, "26.2": 776, "26.3": 777, "26.4": 778,
}
SUMMONS = {
    "passenger": ("pig", '{Passengers:[{id:"cow"}]}', "Passengers[0].id"),
    "passenger, unknown": ("pig", '{Passengers:[{id:"mcrs_none"}]}', "Passengers[0].id"),
    "state Name": ("block_display", '{block_state:{Name:"oak_log",Properties:{axis:"x"}}}', "block_state"),
    "state Name, unknown": ("block_display", '{block_state:{Name:"mcrs_none"}}', "block_state"),
    "state id": ("block_display", '{block_state:{id:"oak_log",properties:{axis:"x"}}}', "block_state"),
    "state String": ("block_display", '{block_state:"sand"}', "block_state"),
    "stack": ("item_display", '{item:{id:"apple",count:1}}', "item"),
    "stack, no count": ("item_display", '{item:{id:"apple"}}', "item"),
    "stack, unknown": ("item_display", '{item:{id:"mcrs_none",count:1}}', "item"),
}
FRAMES = {
    "full": {"id": "minecraft:pig"},
    "short": {"id": "pig"},
    "empty_namespace": {"id": ":pig"},
    "full_unknown": {"id": "minecraft:mcrs_full"},
    "short_unknown": {"id": "mcrs_short"},
    "empty_namespace_unknown": {"id": ":mcrs_empty"},
    "rider_short": {"id": "minecraft:pig", "Passengers": [{"id": "cow"}]},
    "rider_short_unknown": {"id": "minecraft:pig", "Passengers": [{"id": "mcrs_rider"}]},
    "state_full_unknown": {"id": "minecraft:falling_block", "BlockState": {"Name": "minecraft:mcrs_state", "id": "minecraft:mcrs_state"}},
    "state_short_unknown": {"id": "minecraft:falling_block", "BlockState": {"Name": "mcrs_block", "id": "mcrs_block"}},
    "stack_full_unknown": {"id": "minecraft:item", "Item": {"id": "minecraft:mcrs_item"}},
    "stack_short_unknown": {"id": "minecraft:item", "Item": {"id": "mcrs_stack"}},
}
STEP = 40


def text(value):
    data = value.encode()
    return struct.pack(">H", len(data)) + data


def tag(value):
    if isinstance(value, str):
        return 8, text(value)
    if isinstance(value, list):
        items = [tag(item) for item in value]
        return 9, bytes([items[0][0]]) + struct.pack(">i", len(items)) + b"".join(body for _, body in items)
    fields = [(key, *tag(item)) for key, item in value.items()]
    return 10, b"".join(bytes([kind]) + text(key) + body for key, kind, body in fields) + b"\0"


def frame(protocol, x, entity):
    registries = json.loads((ROOT / f"assets/mcrs/protocol_translation/{protocol}/registries.json").read_text())
    entries = registries["minecraft:block_entity_type"]
    kind = list(entries if isinstance(entries, list) else entries.get("entries", entries)).index("minecraft:mob_spawner")
    position = ((x & 0x3FFFFFF) << 38) | (7 << 12) | (-60 & 0xFFF)
    return (struct.pack(">Q", position) + bytes([kind, 10]) + tag({"SpawnData": {"entity": entity}})[1]).hex()


def run(release, work):
    names = [f"case{number}" for number in range(len(SUMMONS))]
    lines = ["forceload add 0 0", "fill -6 -61 -4 8 -61 8 minecraft:stone", "setworldspawn 0 -60 0"]
    for name, (kind, data, path) in zip(names, SUMMONS.values()):
        lines += [f'summon {kind} 4 -60 8 {{Tags:["{name}"],NoAI:1b,NoGravity:1b,{data[1:]}']
        lines += [f"say {name}", f"data get entity @e[tag={name},limit=1] {path}"]
    lines += ["WAIT 1", "kill @e[type=!player]"]
    lines += [f"setblock {x - 6} -60 7 minecraft:spawner" for x in range(len(FRAMES))]
    lines += ['setblock 6 -60 -4 repeating_command_block{auto:1b,Command:"tp @a 0 -60 0 0 10"}', "JOIN"]
    end = (len(FRAMES) + 1) * STEP
    script = ["auto 200", "0 none 0 10"] + [f"chat {(at + 1) * STEP} {name}" for at, name in enumerate(FRAMES)]
    script += [f"chat {end} alive", f"{end + STEP} leave"]
    (work / "commands.txt").write_text("\n".join(lines) + "\n")
    (work / "properties.txt").write_text("enable-command-block=true\n")
    (work / "input.txt").write_text("\n".join(script) + "\n")
    (work / "frames.txt").write_text("".join(
        f"{name} block_entity_data {frame(PROTOCOLS[release], x - 6, entity)}\n"
        for x, (name, entity) in enumerate(FRAMES.items())))
    env = dict(os.environ, NO_TEE="1", CLIENT_INPUT=str(work / "input.txt"), INJECT=str(work / "frames.txt"),
               PROPERTIES=str(work / "properties.txt"), VANILLA_CLIENT_HIDDEN="true", CLIENT_SECONDS="1200")
    subprocess.run([str(TOOL / "run.sh"), release, str(work / "commands.txt"), str(work / "out")], env=env, check=True)
    yield from rows(release, work)


def keys(value):
    if isinstance(value, dict):
        return [key for name, item in value.items() for key in ([item] if name in ("id", "Name") else keys(item))]
    return [key for item in value for key in keys(item)] if isinstance(value, list) else []


def rows(release, work):
    server = (work / "out/server/server.log").read_text(errors="replace")
    for number, (case, (_, data, _)) in enumerate(SUMMONS.items()):
        answer = server.split(f"[Server] case{number}\n", 1)[1].splitlines()[0]
        read = answer.split("entity data: ")[1] if "entity data: " in answer else None
        yield {"release": release, "side": "server", "case": case, "given": data, "read": read}
    lines = (work / "out/client.out").read_text(errors="replace").split("[CHAT] <Recorder> full\n", 1)[1]
    log, alive, _ = lines.partition("[CHAT] <Recorder> alive\n")
    log = "\n".join(line for line in log.splitlines() if "[CHAT]" not in line and "input:" not in line)
    assert alive
    for name, entity in FRAMES.items():
        path = keys(entity)[-1].split(":")[-1]
        yield {"release": release, "side": "client", "case": name, "given": entity,
               "log_names": sorted(set(re.findall(rf"(?:minecraft)?:?\b{path}\b", log)))}


def main():
    with open(sys.argv[1], "w") as out:
        for release in sys.argv[2:]:
            work = Path(tempfile.mkdtemp(prefix=f"short-keys-{release}-"))
            print(release, work, flush=True)
            for row in run(release, work):
                print(json.dumps(row), file=out, flush=True)


if __name__ == "__main__":
    main()
