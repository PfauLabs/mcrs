"""Give a vanilla server templates with a jigsaw or structure block that is not valid, and print what it places.

Usage: MINECRAFT_EULA=true VANILLA_PORT=25587 python3 jigsaw.py OUT.jsonl

Each case of CASES is a template of one block. A structure places it through a template pool, and
`place template` places it. The place of each block has glass first. The templates of the igloo have the
blocks of IGLOO, and `place structure minecraft:igloo` places them. The counts of the igloo are the
blocks of each kind in the area. Then the script starts one new world for each case of GENERATED, where
each chunk has the structure of the case. The log has no names of the code of the game.
"""
import gzip
import importlib.util
import json
import re
import shutil
import sys
import tempfile
from pathlib import Path

spec = importlib.util.spec_from_file_location("entities", Path(__file__).with_name("run.py"))
entities = importlib.util.module_from_spec(spec)
sys.path.pop(0)
spec.loader.exec_module(entities)
signs = entities.signs

JIGSAW = {"id": "minecraft:jigsaw"}
STRUCTURE = {"id": "minecraft:structure_block"}
CASES = {
    "final state stone": ("jigsaw", {**JIGSAW, "final_state": "minecraft:stone"}),
    "final state with block entity data": ("jigsaw", {**JIGSAW, "final_state": 'minecraft:chest{CustomName:"n"}'}),
    "final state structure void": ("jigsaw", {**JIGSAW, "final_state": "minecraft:structure_void"}),
    "no final state": ("jigsaw", JIGSAW),
    "final state as an Int": ("jigsaw", {**JIGSAW, "final_state": 1}),
    "empty final state": ("jigsaw", {**JIGSAW, "final_state": ""}),
    "final state with an invalid name": ("jigsaw", {**JIGSAW, "final_state": "A B"}),
    "final state with an unknown block": ("jigsaw", {**JIGSAW, "final_state": "mcrs:secret"}),
    "final state with an unknown property": ("jigsaw", {**JIGSAW, "final_state": "minecraft:stone[secret=x]"}),
    "final state with an invalid property value": ("jigsaw", {**JIGSAW, "final_state": "minecraft:oak_stairs[facing=up]"}),
    "each other key invalid": ("jigsaw", {
        **JIGSAW, "final_state": "minecraft:stone", "name": "A B", "pool": "A B", "target": "A B",
        "joint": "x", "placement_priority": "x", "selection_priority": "x",
    }),
    "jigsaw with no compound": ("jigsaw", None),
    "structure block with the mode DATA": ("structure_block", {**STRUCTURE, "mode": "DATA", "metadata": "m"}),
    "structure block with no compound": ("structure_block", None),
    "structure block with no mode": ("structure_block", STRUCTURE),
    "structure block with an unknown mode": ("structure_block", {**STRUCTURE, "mode": "x"}),
}
IGLOO = [
    ("gold_block", None),
    ("jigsaw", {**JIGSAW, "final_state": "minecraft:diamond_block"}),
    ("jigsaw", {**JIGSAW, "final_state": "A B"}),
    ("jigsaw", {**JIGSAW, "final_state": "mcrs:secret"}),
    ("jigsaw", None),
    ("structure_block", None),
]
GENERATED = [
    "final state stone", "final state with an invalid name", "jigsaw with no compound",
    "structure block with no compound", "structure block with an unknown mode",
]
PLACED = ("glass", "air", "jigsaw", "structure_block", "stone", "chest", "oak_stairs")


def write_template(path, blocks):
    template = {
        "DataVersion": signs.VERSION["world_version"],
        "size": [len(blocks), 1, 1],
        "palette": [{"id": f"minecraft:{block}"} for block, _ in blocks],
        "blocks": [
            {"pos": [index, 0, 0], "state": index, **({} if nbt is None else {"nbt": nbt})}
            for index, (_, nbt) in enumerate(blocks)
        ],
        "entities": [],
    }
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(gzip.compress(b"\x0a\0\0" + signs.tag(template)[1]))


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value))


def key(name):
    return "mcrs:" + re.sub(r"\W+", "_", name.lower())


def write_pack(world, generated=None):
    pack = world / "datapacks/jigsaw"
    major = signs.VERSION["pack_version"]["data_major"]
    write_json(pack / "pack.mcmeta", {"pack": {"description": "", "min_format": major, "max_format": major}})
    for name, block in CASES.items():
        file = key(name).removeprefix("mcrs:")
        write_template(pack / f"data/mcrs/structure/{file}.nbt", [block])
        element = {"element_type": "minecraft:single_pool_element", "location": key(name), "processors": "minecraft:empty", "projection": "rigid"}
        write_json(pack / f"data/mcrs/worldgen/template_pool/{file}.json", {"fallback": "minecraft:empty", "elements": [{"weight": 1, "element": element}]})
        write_json(pack / f"data/mcrs/worldgen/structure/{file}.json", {
            "type": "minecraft:jigsaw", "biomes": "#minecraft:is_overworld", "spawn_overrides": {}, "step": "surface_structures",
            "start_pool": key(name), "size": 1, "start_height": {"absolute": 120},
            "max_distance_from_center": 80, "use_expansion_hack": False,
        })
    for name in ("top", "middle", "bottom"):
        write_template(pack / f"data/minecraft/structure/igloo/{name}.nbt", IGLOO)
    if generated:
        write_json(pack / "data/minecraft/worldgen/structure_set/villages.json", {
            "structures": [{"structure": key(generated), "weight": 1}],
            "placement": {"type": "minecraft:random_spread", "salt": 1, "spacing": 1, "separation": 0},
        })


def new_world(generated=None):
    work = Path(tempfile.mkdtemp(prefix="jigsaw-invalid-"))
    (work / "eula.txt").write_text("eula=true\n")
    properties = signs.PROPERTIES
    if generated:
        properties = properties.replace("generate-structures=false", "generate-structures=true")
    (work / "server.properties").write_text(properties)
    write_pack(work / "world", generated)
    return work


def log(server, start):
    lines = [line for line in entities.log(server, start) if not re.match(r"\s+(at|\.\.\.) ", line)]
    kept = []
    for line in lines:
        line = re.sub(r"\b(\w+\.)+(\w*(Exception|Error))\b", "exception", line)
        line = re.sub(r"\b[A-Z]\w+(?=\[pos=)", "", line)
        if line not in kept:
            kept.append(line)
    return kept[:6]


def block_at(server, x, y, z):
    for block in PLACED:
        if server.ask(f"execute if block {x} {y} {z} {block}", "Test (passed|failed)")[1] == "passed":
            return block
    return "other"


ANSWER = "Generated structure.*|Loaded template.*|There is no.*|Failed to place.*|An unexpected error.*"


def placed(jar):
    work = new_world()
    server = signs.start(jar, work)
    try:
        yield {"step": "start with the pack", "log": log(server, 0)}
        server.ask("forceload add 0 0 255 255", "force loaded")
        server.ask("forceload add 256 0 511 63", "force loaded")
        for index, name in enumerate(CASES):
            x = 16 * index
            server.ask(f"fill {x} 118 0 {x} 121 0 glass", "Successfully filled")
            start = len(server.lines)
            answer = server.ask(f"place structure {key(name)} {x} 100 0", ANSWER)[0]
            blocks = {y: block_at(server, x, y, 0) for y in range(118, 122)}
            yield {"from": "structure", "case": name, "answer": answer, "blocks": blocks, "log": log(server, start)}
            start = len(server.lines)
            server.ask(f"setblock {x} 100 32 glass", "Changed the block")
            answer = server.ask(f"place template {key(name)} {x} 100 32", ANSWER)[0]
            data = entities.held(server, x, 100, 32)
            yield {"from": "place template", "case": name, "answer": answer, "block": block_at(server, x, 100, 32), "data": data, "log": log(server, start)}
        start = len(server.lines)
        answer = server.ask("place structure minecraft:igloo 128 100 128", ANSWER)[0]
        counts = {}
        for block in ("gold_block", "diamond_block", "jigsaw", "structure_block"):
            said = server.ask(f"fill 112 -64 112 143 -40 143 stone replace {block}", r"Successfully filled (\d+)|No blocks were filled")
            counts[block] = int(said[1] or 0)
        yield {"from": "igloo", "answer": answer, "counts": counts, "log": log(server, start)}
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


def generated(jar, name):
    work = new_world(name)
    server = signs.harness.Server(jar, work)
    try:
        with server.news:
            server.news.wait_for(lambda: server.ended or any("Done (" in line for line in server.lines), 90)
        done = any("Done (" in line for line in server.lines)
        block = None
        if done and not server.ended:
            server.ask("forceload add 0 0", "force loaded")
            with server.news:
                server.news.wait_for(lambda: server.ended, 10)
            block = None if server.ended else {y: block_at(server, 0, y, 0) for y in (119, 120)}
        return {"from": "generation", "case": name, "start done": done, "process ended": server.ended, "blocks": block, "log": log(server, 0)}
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


def main():
    jar = signs.harness.server_jar(signs.PORT)
    with open(sys.argv[1], "w") as out:
        for row in placed(jar):
            print(json.dumps(row), file=out, flush=True)
        for name in GENERATED:
            print(json.dumps(generated(jar, name)), file=out, flush=True)


if __name__ == "__main__":
    main()
