"""Place a layer of blocks with random processor rules on a vanilla server, and print the seed of each `append_loot`.

Usage: MINECRAFT_EULA=true VANILLA_PORT=25587 python3 predicates.py OUT.jsonl

Each case of CASES is a processor list for a template with one layer of emerald blocks. The rule with
`append_loot` puts `minecraft:suspicious_sand`, and each other rule puts stone. Each case runs with
`place structure` and with the generation of a new world. A row is one emerald block. `floats` are the
first draws of the 48-bit generator that starts at the position seed of the block. `draw` is the number of
32-bit draws of that generator before the seed of the block, and is absent when the block got no table.
"""
import importlib.util
import json
import shutil
import sys
import tempfile
from pathlib import Path

spec = importlib.util.spec_from_file_location("draws", Path(__file__).resolve().parent / "draws.py")
draws = importlib.util.module_from_spec(spec)
spec.loader.exec_module(draws)
jigsaw, signs = draws.jigsaw, draws.signs

SOURCE = "minecraft:emerald_block"
WIDTH, DEPTH, HEIGHT = 8, 6, 100
TRUE = {"predicate_type": "minecraft:always_true"}
BLOCK = {"predicate_type": "minecraft:block_match", "block": SOURCE}


def chance(probability, block=SOURCE):
    return {"predicate_type": "minecraft:random_block_match", "block": block, "probability": probability}


def near(probability):
    return {"predicate_type": "minecraft:axis_aligned_linear_pos", "axis": "y", "min_chance": probability, "max_chance": probability, "min_dist": 0, "max_dist": 1}


def rule(where, location=TRUE, position=None, **more):
    return {"input_predicate": where, "location_predicate": location, **({"position_predicate": position} if position else {}), "output_state": "minecraft:stone", **more}


def loot(*where):
    return {**rule(*where), "output_state": "minecraft:suspicious_sand", "block_entity_modifier": {"type": "minecraft:append_loot", "loot_table": draws.APPENDED}}


def rules(*listed):
    return {"processor_type": "minecraft:rule", "rules": list(listed)}


AIR = "minecraft:air"
CASES = {
    "block": [rules(loot(BLOCK))],
    "random": [rules(loot(chance(0.5)))],
    "random, then block": [rules(rule(chance(0.5)), loot(BLOCK))],
    "random, random, then random": [rules(rule(chance(0.3)), rule(chance(0.3)), loot(chance(0.6)))],
    "random of another block, then block": [rules(rule(chance(0.5, "minecraft:gold_block")), loot(BLOCK))],
    "random state, then block": [rules(rule({"predicate_type": "minecraft:random_blockstate_match", "block_state": SOURCE, "probability": 0.5}), loot(BLOCK))],
    "random location, then block": [rules(rule(BLOCK, chance(0.5, AIR)), loot(BLOCK))],
    "random and random location, then block": [rules(rule(chance(0.5), chance(0.5, AIR)), loot(BLOCK))],
    "random position, then block": [rules(rule(BLOCK, TRUE, near(0.5)), loot(BLOCK))],
    "random, random location and random position": [rules(loot(chance(0.8), chance(0.8, AIR), near(0.8)))],
    "random in one processor, block in the next": [rules(rule(chance(0.5))), rules(loot(BLOCK))],
    "capped random, then block": [{"processor_type": "minecraft:capped", "limit": 20, "delegate": rules(rule(chance(0.5)), loot(BLOCK))}],
}


def position_seed(x, y, z):
    mixed = (draws.signed(x * 3129871 & 0xFFFFFFFF) ^ z * 116129781 ^ y) & draws.WORDS
    mixed = mixed * mixed * 42317861 + mixed * 11 & draws.WORDS
    return (mixed - (1 << 64) if mixed >> 63 else mixed) >> 16


def floats(seed, count=4):
    state = (seed ^ 0x5DEECE66D) & draws.MASK
    for _ in range(count):
        state = draws.step(state)
        yield round((state >> 24) / (1 << 24), 5)


def write_pack(world):
    pack = world / "datapacks/predicates"
    major = signs.VERSION["pack_version"]["data_major"]
    jigsaw.write_json(pack / "pack.mcmeta", {"pack": {"description": "", "min_format": major, "max_format": major}})
    ours = pack / "data/mcrs"
    cells = [(x, z) for x in range(WIDTH) for z in range(DEPTH)]
    for index, processors in enumerate(CASES.values()):
        name = f"case_{index}"
        anchors = [((x, 0, z), "furnace", {"id": "minecraft:furnace", "CustomName": name}) for x, z in cells]
        draws.write_template(ours / f"structure/{name}.nbt", anchors + [((x, 1, z), "emerald_block", None) for x, z in cells])
        element = {"element_type": "minecraft:single_pool_element", "location": f"mcrs:{name}", "projection": "rigid", "processors": {"processors": processors}}
        jigsaw.write_json(ours / f"worldgen/template_pool/{name}.json", {"fallback": "minecraft:empty", "elements": [{"weight": 1, "element": element}]})
        jigsaw.write_json(ours / f"worldgen/structure/{name}.json", {
            "type": "minecraft:jigsaw", "biomes": "#minecraft:is_overworld", "spawn_overrides": {}, "step": "surface_structures",
            "start_pool": f"mcrs:{name}", "size": 1, "start_height": {"absolute": HEIGHT}, "max_distance_from_center": 80, "use_expansion_hack": False,
        })
    jigsaw.write_json(ours / "worldgen/structure_set/all.json", {
        "structures": [{"structure": f"mcrs:case_{index}", "weight": 1} for index in range(len(CASES))],
        "placement": {"type": "minecraft:random_spread", "salt": 1, "spacing": 3, "separation": 2},
    })


def rows(entries, path):
    held = {(entry["x"], entry["y"], entry["z"]): entry for entry in entries}
    for index, case in enumerate(CASES):
        anchors = sorted(at for at, entry in held.items() if entry.get("CustomName") == f"case_{index}")
        for x, y, z in anchors[:WIDTH * DEPTH]:
            seed = position_seed(x, y + 1, z)
            line = {"path": path, "case": case, "at": [x, y + 1, z], "floats": list(floats(seed))}
            entry = held.get((x, y + 1, z))
            if entry:
                line |= {"LootTable": entry["LootTable"], "LootTableSeed": entry["LootTableSeed"], "draw": draws.draws_from(seed, 50).get(entry["LootTableSeed"])}
            yield line


def run(jar, generate):
    work = Path(tempfile.mkdtemp(prefix="template-loot-predicates-"))
    (work / "eula.txt").write_text("eula=true\n")
    settings = {**draws.FLAT, "structure_overrides": ["mcrs:all"] if generate else []}
    properties = signs.PROPERTIES.replace("generate-structures=false", f"generate-structures={str(generate).lower()}")
    (work / "server.properties").write_text(properties + f"level-seed={draws.WORLD_SEED}\ngenerator-settings={json.dumps(settings)}\n")
    write_pack(work / "world")
    server = signs.start(jar, work)
    try:
        server.ask("tick freeze", "frozen")
        draws.load_area(server)
        for index in range(0 if generate else len(CASES)):
            print(server.ask(f"place structure mcrs:case_{index} {40 + 32 * index} {HEIGHT} 40", draws.ANSWER)[0], file=sys.stderr)
        return list(rows(draws.snapshot(server, work), "world generation" if generate else "place structure"))
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


def main():
    jar = signs.harness.server_jar(signs.PORT)
    Path(sys.argv[1]).write_text("".join(json.dumps(line) + "\n" for line in run(jar, False) + run(jar, True)))


if __name__ == "__main__":
    main()
