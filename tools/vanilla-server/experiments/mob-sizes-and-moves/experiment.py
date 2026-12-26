"""The console lines and the report of the experiment. See README.md.

usage: python3 -I experiment.py commands >COMMANDS
       python3 -I experiment.py report ROOT OUT >record/mob_sizes_and_moves.json
"""
import collections
import importlib.util
import json
import os
import re
import struct
import sys

EDGE = 1e-6
SPAWNS = 200
BABY = "Age:-24000"
UNDEAD = "IsBaby:1b"
BABIES = {
    "pig": (BABY, 0.45, 0.45, 0.40625),
    "nautilus": (BABY, "0.5", "0.5", "0.5"),
    "squid": (BABY, 0.5, 0.5, 0.37),
    "glow_squid": (BABY, 0.5, 0.5, 0.37),
    "cow": (BABY, 0.45, 0.7, 0.69),
    "mooshroom": (BABY, 0.45, 0.7, 0.69),
    "sheep": (BABY, 0.45, 0.65, 0.65625),
    "panda": (BABY, "0.5", "0.5", 0.28125),
    "chicken": (BABY, 0.3, 0.4, 0.28125),
    "fox": (BABY, "0.6", "0.6", 0.34375),
    "goat": (BABY, 0.45, 0.65, 0.59375),
    "wolf": (BABY, 0.3, 0.425, 0.34375),
    "ocelot": (BABY, 0.3, 0.35, 0.34375),
    "cat": (BABY, 0.3, 0.35, 0.34375),
    "dolphin": (BABY, "0.65", "0.65", 0.09375),
    "polar_bear": (BABY, 0.7, 0.7, 0.34375),
    "axolotl": (BABY, 0.375, 0.21, 0.09375),
    "hoglin": (BABY, 0.75, 0.85, 0.625),
    "zoglin": (UNDEAD, 0.75, 0.85, 0.625),
    "strider": (BABY, 0.45, 0.85, 0.4375),
    "rabbit": (BABY, 0.24, 0.4, 0.39),
    "villager": (BABY, 0.49, 0.98, 0.63),
    "zombie": (UNDEAD, 0.49, 0.98, 0.775),
    "drowned": (UNDEAD, 0.49, 0.98, 0.775),
    "frostbite": (UNDEAD, 0.49, 0.98, 0.775),
    "husk": (UNDEAD, 0.49, 0.98, 0.825),
    "zombified_piglin": (UNDEAD, 0.49, 0.98, 0.78),
    "piglin": (UNDEAD, 0.49, 0.98, 0.78),
    "zombie_villager": (UNDEAD, 0.49, 0.98, 0.67),
    "turtle": (BABY, "0.3", "0.3", "0.3"),
    "horse": (BABY, "0.7", "0.7", "0.7"),
    "zombie_horse": (BABY, "0.7", "0.7", "0.7"),
    "skeleton_horse": (BABY, "0.7", "0.7", "0.7"),
    "llama": (BABY, "0.5", "0.5", "0.5"),
    "trader_llama": (BABY, "0.5", "0.5", "0.5"),
    "donkey": (BABY, "0.5", "0.5", "0.5"),
    "mule": (BABY, "0.5", "0.5", "0.5"),
    "happy_ghast": (BABY, "0.2375", "0.2375", 0.46875),
    "armadillo": (BABY, "0.6", "0.6", 0.21875),
    "armor_stand": ("Small:1b", "0.5", "0.5", 0.9875),
    "bee": (BABY, "0.5", "0.5", "0.5"),
    "sniffer": (BABY, "0.5", "0.5", "0.5"),
}
SETUPS = (
    "pig sheep cow chicken cat wolf zombified_piglin warden frog zombie husk drowned skeleton stray spider"
    " cave_spider creeper mooshroom polar_bear villager iron_golem goat"
).split()
CLIMBS = "spider cave_spider zombie".split()
VINES = "spider cave_spider zombie horse".split()
WATERS = "pig polar_bear skeleton_horse horse wolf iron_golem creeper".split()
STEPS = 5
ONE = "@e[tag=t,limit=1]"

here = os.path.dirname(os.path.abspath(__file__))


def f32(value):
    return struct.unpack(">f", struct.pack(">f", value))[0]


def sizes(root):
    path = f"{root}/crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json"
    types = {entry["id"]: entry for entry in json.load(open(path))["types"]}
    out = {}
    for kind, (_, *values) in BABIES.items():
        adult = types[f"minecraft:{kind}"]
        adult = [adult["width"], adult["height"], adult["eye_height"]]
        out[kind] = [f32(f32(a) * f32(float(v))) if isinstance(v, str) else f32(v) for a, v in zip(adult, values)]
    return out


def probe(axis, value):
    place = {"x": f"{value!r} 0.0 0.0", "y": f"0.0 {value!r} 0.0"}[axis]
    print(f"execute positioned {place} if entity @e[tag=t,dx=0,dy=0,dz=0]")


def commands(root):
    print("gamerule spawn_mobs false\ngamerule advance_time false\ngamerule mob_griefing false")
    print("time set midnight\nforceload add -16 -16 47 47\nWAIT 5\ngamerule max_entity_cramming 0")
    for kind, (width, height, _) in sizes(root).items():
        print(f"say size {kind}")
        nbt = f'{BABIES[kind][0]},NoAI:1b,NoGravity:1b,Silent:1b,Invulnerable:1b,Tags:["t"]'
        print(f"summon minecraft:{kind} 0.0 0.0 0.0 {{{nbt}}}")
        print(f'execute as {ONE} at @s anchored eyes run summon minecraft:marker ^ ^ ^ {{Tags:["m"]}}')
        print("data get entity @e[tag=m,limit=1] Pos")
        for axis, edge in (("y", height), ("x", width / 2)):
            probe(axis, edge - EDGE)
            probe(axis, edge + EDGE)
        print("tp @e[tag=t] 0 -200 0\nkill @e[type=!player]\nWAIT 1.2")
    for at in range(SPAWNS):
        print(f'summon minecraft:marker {at % 20 * 2}.5 0 {at // 20 * 4}.5 {{Tags:["g"]}}')
    for kind in SETUPS:
        print(f"say setup {kind}")
        print(f"execute as @e[tag=g] at @s run summon minecraft:{kind}")
        for nbt in ("{}", "{LeftHanded:1b}", '{attributes:[{modifiers:[{id:"minecraft:random_spawn_bonus"}]}]}'):
            print(f"execute if entity @e[type=minecraft:{kind},nbt={nbt}]")
        print("tp @e[type=!minecraft:marker] 0 -200 0\nkill @e[type=!minecraft:marker]\nWAIT 1.5")
    print("kill @e\nfill 1 -1 -3 1 12 3 minecraft:stone\nfill -3 -1 -3 0 -1 3 minecraft:stone")
    print("JOIN\ntp Bot -2.5 14 0.5\nWAIT 2\ntick freeze\nWAIT 0.5")
    for kind in CLIMBS:
        gap = {"spider": 0.3, "cave_spider": 0.65, "zombie": 0.7}[kind]
        print(f"say climb {kind}")
        print(f'summon minecraft:{kind} {gap} 0.0 0.5 {{Silent:1b,Tags:["t"]}}\ntick step 1\nWAIT 0.2')
        for step in range(STEPS + 2):
            speed = "0.3d" if step < STEPS else "-0.3d"
            print(f"data modify entity {ONE} Motion[0] set value {speed}\ntick step 1\nWAIT 0.2")
            print(f"data get entity {ONE} Motion")
        print("kill @e[type=!player]\ntick step 25\nWAIT 1.5")
    print("fill -3 0 -3 0 4 3 minecraft:cave_vines_plant strict")
    for kind in VINES:
        print(f"say vines {kind}")
        print(f'summon minecraft:{kind} -1.5 2.0 0.5 {{Silent:1b,Motion:[0d,-0.5d,0d],Tags:["t"]}}')
        print(f"tick step 1\nWAIT 0.2\ndata get entity {ONE} Motion\nkill @e[type=!player]\ntick step 25\nWAIT 1.5")
    print("fill -16 -16 -16 -8 -4 -8 minecraft:stone\nfill -15 -15 -15 -9 -5 -9 minecraft:water")
    for kind in WATERS:
        print(f"say water {kind}")
        print(f'summon minecraft:{kind} -11.5 -12.0 -11.5 {{Silent:1b,Tags:["t"]}}\ntick step 1\nWAIT 0.2')
        print(f"data modify entity {ONE} Motion set value [0.1d,0.0d,0.0d]\ntick step 1\nWAIT 0.2")
        print(f"data get entity {ONE} Motion\nkill @e[type=!player]\ntick step 25\nWAIT 1.5")
    print("tick unfreeze")


def flags(root, out):
    path = os.path.join(here, "..", "translation-776", "decode.py")
    spec = importlib.util.spec_from_file_location("d", path)
    d = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(d)
    tables = f"{root}/assets/mcrs/protocol_translation/778"
    names = json.load(open(f"{tables}/registries.json"))
    names = names.get("entity_type") or names["minecraft:entity_type"]
    kinds, seen = {}, collections.defaultdict(list)
    for _, state, direction, name, body in d.packets(778, f"{tables}/packets.json", f"{out}/session.cap"):
        if state != "play" or direction != 1 or name not in ("add_entity", "set_entity_data"):
            continue
        entity, pos = d.varint(body, 0)
        if name == "add_entity":
            kinds[entity] = names[d.varint(body, pos + 16)[0]].removeprefix("minecraft:")
        elif kinds.get(entity) in CLIMBS[:2]:
            seen[kinds[entity]].append(body[pos:].hex())
    return seen


def report(root, out):
    said = re.compile(r"\[Server\] (size|setup|climb|vines|water) (\w+)")
    sections, lines = collections.defaultdict(dict), None
    for line in open(f"{out}/server/server.log"):
        if found := said.search(line):
            lines = sections[found[1]].setdefault(found[2], [])
        elif lines is not None:
            lines.append(line.rstrip())
    number = re.compile(r"-?\d+\.?\d*(?:E-?\d+)?(?=d)")

    def vectors(lines):
        return [[float(v) for v in number.findall(at.split("entity data:")[1])] for at in lines if "entity data:" in at]

    def tests(lines):
        found = [re.search(r"Test (passed|failed)(?:[.,] [Cc]ount: (\d+))?", at) for at in lines]
        return [int(at[2] or 1) if at[1] == "passed" else 0 for at in found if at]

    result = {"sizes": {}, "first_spawn_setup": {}}
    for kind, (width, height, eye) in sizes(root).items():
        lines = sections["size"][kind]
        measured = vectors(lines)[0][1]
        result["sizes"][kind] = {
            "eye_height": measured,
            "height": height if tests(lines)[:2] == [1, 0] else None,
            "width": width if tests(lines)[2:] == [1, 0] else None,
        }
        if measured != eye:
            print(f"{kind}: eye {measured}, expected {eye}", file=sys.stderr)
        if tests(lines) != [1, 0, 1, 0]:
            print(f"{kind}: box {tests(lines)}", file=sys.stderr)
    for kind in SETUPS:
        result["first_spawn_setup"][kind] = dict(zip(("mobs", "left_handed", "bonus"), tests(sections["setup"][kind])))
    for name in ("climb", "vines", "water"):
        result[name] = {kind: vectors(lines) for kind, lines in sections[name].items()}
    result["entity_data"] = flags(root, out)
    json.dump(result, sys.stdout, indent=1)
    print()


if __name__ == "__main__":
    if sys.argv[1] == "commands":
        commands(os.path.join(here, "..", "..", "..", ".."))
    else:
        report(*sys.argv[2:])
