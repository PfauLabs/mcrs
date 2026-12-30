"""Place structure templates with loot containers on a vanilla server, and print the draw of each seed.

Usage: MINECRAFT_EULA=true VANILLA_PORT=25587 python3 draws.py OUT.jsonl

A row of a container has `draw`: the number of 32-bit draws of the generator before its seed. A seed is
two 32-bit draws. For a placement with a seed, the generator starts at that seed. For `place
structure`, the script finds the state of the 48-bit generator from one seed, and the container with the
first draw has the value 0. The last rows come from a new world that generates the structures. There
the generator starts at the seed of the structure in the chunk, as docs/structures.md states it (M5). A
template of LEVELS or MARKERS is one column of blocks, and `level` is the height in the column. A marker
has its text in `marker`, and `entities` are the entities that it made. The rows of `vanilla mansions` come
from one more world, which generates mansions with the templates of the game. Such a row is one chunk:
the draws of the seeds, the number of loot containers and the entities of the markers.
"""
import gzip
import importlib.util
import io
import json
import shutil
import struct
import sys
import tempfile
import zipfile
from itertools import islice
from pathlib import Path

spec = importlib.util.spec_from_file_location("jigsaw", Path(__file__).resolve().parents[1] / "block-entity-invalid/jigsaw.py")
jigsaw = importlib.util.module_from_spec(spec)
sys.path.pop(0)
spec.loader.exec_module(jigsaw)
entities, signs = jigsaw.entities, jigsaw.signs
from bot import Bot, string

MASK = (1 << 48) - 1
TABLE = "minecraft:chests/simple_dungeon"
APPENDED = "minecraft:archaeology/trail_ruins_common"
SEED = 777
LOOT = {"LootTable": TABLE}
STACKS = {"Items": [{"Slot": 0, "id": "minecraft:stone", "count": 7}]}
POT = {"item": {"id": "minecraft:stone", "count": 7}}
BROKEN = {"Items": "x"}
TYPES = ["chest", "trapped_chest", "barrel", "shulker_box", "dispenser", "dropper", "crafter", "hopper", "decorated_pot"]
FLAT = {"layers": [{"block": "minecraft:bedrock", "height": 1}, {"block": "minecraft:stone", "height": 130}], "biome": "minecraft:plains"}
WORLD_SEED, WORDS, SURFACE_STRUCTURES = 42, (1 << 64) - 1, 4
ANSWER = jigsaw.ANSWER


def step(state):
    return (state * 0x5DEECE66D + 0xB) & MASK


def back(state):
    return (state - 0xB) * pow(0x5DEECE66D, -1, 1 << 48) & MASK


def signed(value):
    return value - (1 << 32) if value >> 31 else value


def long_at(state):
    high = step(state)
    value = (signed(high >> 16) << 32) + signed(step(high) >> 16)
    return (value + (1 << 63)) % (1 << 64) - (1 << 63)


def draws_from(seed, count=4000):
    state = (seed ^ 0x5DEECE66D) & MASK
    found = {}
    for index in range(count):
        found.setdefault(long_at(state), index)
        state = step(state)
    return found


def draws_around(seed, count=4000):
    low = signed(seed & 0xFFFFFFFF)
    high = (seed - low >> 32) & 0xFFFFFFFF
    for bits in range(1 << 16):
        state = back(high << 16 | bits)
        if long_at(state) == seed:
            for _ in range(count):
                state = back(state)
            found = {}
            for index in range(2 * count):
                found.setdefault(long_at(state), index)
                state = step(state)
            return found
    return {}


def mix(value):
    value = (value ^ value >> 30) * 0xBF58476D1CE4E5B9 & WORDS
    value = (value ^ value >> 27) * 0x94D049BB133111EB & WORDS
    return value ^ value >> 31


def words(seed):
    low = (seed ^ 0x6A09E667F3BCC909) & WORDS
    low, high = mix(low), mix(low + 0x9E3779B97F4A7C15 & WORDS)
    while True:
        total = low + high & WORDS
        yield ((total << 17 | total >> 47) + low & WORDS) >> 32
        high ^= low
        low = ((low << 49 | low >> 15) ^ high ^ high << 21) & WORDS
        high = (high << 28 | high >> 36) & WORDS


def longs(seed, count):
    source = words(seed)
    drawn = [signed(next(source)) for _ in range(count + 1)]
    return [((high << 32) + low + (1 << 63)) % (1 << 64) - (1 << 63) for high, low in zip(drawn, drawn[1:])]


def draws_in_chunk(seeds, x, z):
    first = longs(WORLD_SEED, 3)
    chunk = (x // 16 * 16 * (first[0] | 1) + z // 16 * 16 * (first[2] | 1)) ^ WORLD_SEED
    for index in range(300):
        found = {seed: at for at, seed in reversed(list(enumerate(longs(chunk + index + 10000 * SURFACE_STRUCTURES, 400))))}
        if seeds[0] in found:
            return found
    return {}


def write_template(path, blocks, mobs=()):
    size = [1 + max((pos[axis] for pos, _, _ in blocks), default=0) for axis in range(3)]
    template = {
        "DataVersion": signs.VERSION["world_version"],
        "size": size,
        "palette": [{"id": f"minecraft:{block}"} for _, block, _ in blocks] or [{"id": "minecraft:air"}],
        "blocks": [{"pos": list(pos), "state": index, **({} if nbt is None else {"nbt": nbt})} for index, (pos, _, nbt) in enumerate(blocks)],
        "entities": [{"pos": [0.5, 0.5, 0.5], "blockPos": [0, 0, 0], "nbt": {"id": f"minecraft:{mob}"}} for mob in mobs],
    }
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(gzip.compress(b"\x0a\0\0" + signs.tag(template)[1]))


def container(block, **fields):
    return block, {"id": f"minecraft:{block}", **fields}


def marker(text):
    return "structure_block", {"id": "minecraft:structure_block", "mode": "DATA", "metadata": text}


def row(blocks):
    return [((x, 0, 0), block, nbt) for x, (block, nbt) in enumerate(blocks)]


def column(case, blocks):
    return [((0, y, 0), block, nbt and {**nbt, "CustomName": f"{case}:{y}"}) for y, (block, nbt) in enumerate(blocks)]


LAST = container("chest", **LOOT)
GRID = [(x, y, z) for x in (1, 0, 2) for y in (1, 0) for z in (2, 0, 1)]
TEMPLATES = {
    "types": row([container(block, **LOOT) for block in (*TYPES, "copper_chest", "furnace", "suspicious_sand", "oak_sign", "ender_chest", "jukebox")] + [LAST]),
    "compounds": row([block for middle in (
        container("chest"), ("chest", {}), ("chest", None), container("chest", **BROKEN), container("chest", LootTable=1),
        ("chest", LOOT), ("chest", {"id": "minecraft:furnace", **LOOT}), container("chest", LootTableSeed=5, **LOOT),
        container("chest", LootTableSeed=5), container("chest", **LOOT, **STACKS), ("stone", LOOT),
    ) for block in (LAST, middle)] + [LAST]),
    "grid": [(pos, "chest", {**LAST[1], "CustomName": "".join(map(str, pos))}) for pos in GRID],
    "groups": [
        ((0, 0, 0), *LAST), ((0, 0, 0), "stone", None),
        ((1, 0, 0), "stone_slab", None), ((1, 0, 0), "stone", None),
        ((2, 0, 0), *LAST), ((2, 0, 0), "stone_slab", None),
        ((3, 0, 0), *LAST), ((3, 0, 0), "barrel", None),
        ((4, 0, 0), "stone", None), ((4, 0, 0), *LAST),
    ],
    "integrity": row([LAST] * 40),
    "tall": [((0, y, 0), *LAST) for y in range(8)],
    "with_a_mob": row([LAST] * 4),
}
LEVELS = [
    ("", LAST),
    ("to barrel", container("trapped_chest", **LOOT)), ("", LAST),
    ("to furnace", container("barrel", **LOOT)), ("", LAST),
    ("to chest", container("furnace", **LOOT)), ("", LAST),
    ("no compound, to hopper", ("cobblestone", None)), ("", LAST),
    ("to stone", container("dropper", **LOOT)), ("", LAST),
    ("removed by block_rot", container("dispenser", **LOOT)), ("", LAST),
    ("append_loot on stacks", container("crafter", **STACKS)), ("", LAST),
    ("append_loot on no compound", ("red_shulker_box", None)), ("", LAST),
    ("append_loot on the stack of a pot", container("decorated_pot", **POT)), ("", LAST),
    ("append_loot on no compound", ("suspicious_gravel", None)),
    ("append_loot on an item", container("suspicious_gravel", **POT)),
    ("append_loot with a new block", ("gold_block", None)),
    ("random_block_match", ("emerald_block", None)), ("capped", ("iron_block", None)),
    ("append_loot on no compound, a slab to barrel", ("stone_slab", None)),
    ("append_loot on no compound, a full block to barrel", ("diorite", None)), ("", LAST),
    ("append_loot on a table", container("hopper", LootTableSeed=5, **LOOT)), ("", LAST),
    ("clear", container("copper_chest", **LOOT)), ("", LAST),
    ("below a marker", container("chest")), ("", marker("chest")), ("", marker("Chest")), ("", LAST),
    ("no id", ("chest", LOOT)), ("", LAST),
    ("invalid stacks", container("chest", **BROKEN)), ("", LAST),
]
RULES = [
    ("trapped_chest", "barrel", None), ("barrel", "furnace", None), ("furnace", "chest", None), ("cobblestone", "hopper", None),
    ("dropper", "stone", None), ("crafter", "crafter", "append_loot"), ("red_shulker_box", "red_shulker_box", "append_loot"),
    ("decorated_pot", "decorated_pot", "append_loot"), ("suspicious_gravel", "suspicious_gravel", "append_loot"),
    ("gold_block", "suspicious_sand", "append_loot"), ("stone_slab", "barrel", "append_loot"), ("diorite", "barrel", "append_loot"), ("hopper", "hopper", "append_loot"), ("copper_chest", "copper_chest", "clear"),
]


def below(good, wrong, *others):
    pairs = [(container(block), good) for block in (*TYPES, "furnace")]
    pairs += [(("suspicious_sand", {}), good), (("copper_chest", None), good), (("stone", None), good)]
    pairs += [(container("chest", **fields), good) for fields in (STACKS, LOOT, BROKEN)]
    pairs += [(LAST, wrong), (LAST, "secret")]
    pairs += [pair for other in others for pair in ((LAST, other), (container("chest"), good))]
    pairs += [(container("chest"), good + "x"), (container("chest"), good)]
    return [block for pair, text in pairs for block in (pair, marker(text))]


def at_marker(good, wrong, others):
    texts = [good, good, wrong, *(text for other in others for text in (other, good)), "secret", good + "x", good]
    return [LAST] + [block for text in texts for block in (marker(text), LAST)]


HOLDERS = [LAST, container("chest"), marker("chest"), LAST, container("chest"), marker("Chest"), LAST, marker("map_chest"), LAST]
MARKERS = {
    "shipwreck": ("shipwreck/*", below("map_chest", "Map_Chest", "treasure_chest")),
    "igloo": ("igloo/top", below("chest", "Chest", "Elytra")),
    "end_city": ("end_city/base_floor", below("Chest", "chest", "Sentry", "Elytra")),
    "woodland_mansion": ("woodland_mansion/entrance", at_marker("Chest", "chest", ["Mage", "Warrior", "Group of Allays"])),
    "ocean_ruin": ("underwater_ruin/*", at_marker("chest", "Chest", ["drowned"])),
    "ruined_portal": ("ruined_portal/*", HOLDERS),
    "nether_fossil": ("nether_fossils/*", HOLDERS),
}


def pack_files(jar):
    with zipfile.ZipFile(jar) as outer:
        inner = next(name for name in outer.namelist() if name.startswith("META-INF/versions/") and name.endswith(".jar"))
        with zipfile.ZipFile(io.BytesIO(outer.read(inner))) as game:
            root = "data/minecraft/structure/"
            return [name[len(root):-4] for name in game.namelist() if name.startswith(root) and name.endswith(".nbt")]


def predicate(block):
    return {"predicate_type": "minecraft:block_match", "block": f"minecraft:{block}"}


def processors():
    rules = []
    for source, result, modifier in RULES:
        rule = {"input_predicate": predicate(source), "location_predicate": {"predicate_type": "minecraft:always_true"}, "output_state": f"minecraft:{result}"}
        if modifier:
            rule["block_entity_modifier"] = {"type": f"minecraft:{modifier}", **({"loot_table": APPENDED} if modifier == "append_loot" else {})}
        rules.append(rule)
    chance = {"input_predicate": {"predicate_type": "minecraft:random_block_match", "block": "minecraft:emerald_block", "probability": 0.5}, "location_predicate": {"predicate_type": "minecraft:always_true"}, "output_state": "minecraft:stone"}
    capped = {"processor_type": "minecraft:rule", "rules": [{**chance, "input_predicate": predicate("iron_block")}]}
    return {"processors": [
        {"processor_type": "minecraft:rule", "rules": [chance]},
        {"processor_type": "minecraft:capped", "limit": 1, "delegate": capped},
        {"processor_type": "minecraft:block_rot", "integrity": 0.0, "rottable_blocks": "minecraft:dispenser"},
        {"processor_type": "minecraft:rule", "rules": rules},
    ]}


def write_pack(world, jar, only=None):
    pack = world / "datapacks/draws"
    major = signs.VERSION["pack_version"]["data_major"]
    jigsaw.write_json(pack / "pack.mcmeta", {"pack": {"description": "", "min_format": major, "max_format": major}})
    ours, game = pack / "data/mcrs", pack / "data/minecraft"
    for name, blocks in TEMPLATES.items():
        write_template(ours / f"structure/{name}.nbt", blocks, ["armor_stand"] * (name == "with_a_mob"))
    write_template(ours / "structure/levels.nbt", column("levels", [block for _, block in LEVELS]))
    write_template(ours / "structure/low.nbt", column("low", [LAST] * 12))
    write_template(ours / "structure/high.nbt", column("high", [LAST] * 12))
    write_template(ours / "structure/wide.nbt", [((x, 0, 0), "chest", {**LAST[1], "CustomName": f"wide:{x}"}) for x in range(40)])
    jigsaw.write_json(ours / "worldgen/processor_list/levels.json", processors())
    overworld = {"biomes": "#minecraft:is_overworld", "spawn_overrides": {}, "step": "surface_structures"}
    for name, height in (("levels", 100), ("low", -70), ("high", 314), ("wide", 100)):
        element = {
            "element_type": "minecraft:single_pool_element", "location": f"mcrs:{name}", "projection": "rigid",
            "processors": "mcrs:levels" if name == "levels" else "minecraft:empty",
        }
        jigsaw.write_json(ours / f"worldgen/template_pool/{name}.json", {"fallback": "minecraft:empty", "elements": [{"weight": 1, "element": element}]})
        jigsaw.write_json(ours / f"worldgen/structure/{name}.json", {
            "type": "minecraft:jigsaw", **overworld, "start_pool": f"mcrs:{name}", "size": 1,
            "start_height": {"absolute": height}, "max_distance_from_center": 80, "use_expansion_hack": False,
        })
    for name, large in (("ruin_big", 1.0), ("ruin_small", 0.0)):
        jigsaw.write_json(ours / f"worldgen/structure/{name}.json", {
            "type": "minecraft:ocean_ruin", **overworld, "biome_temp": "warm", "large_probability": large, "cluster_probability": 0.0,
        })
    jigsaw.write_json(ours / "worldgen/structure/fossil.json", {
        "type": "minecraft:nether_fossil", **overworld, "height": {"type": "minecraft:uniform", "min_inclusive": {"absolute": 80}, "max_inclusive": {"absolute": 90}},
    })
    for name in ("mansion", "city", "house", "portal"):
        setup = {
            "air_pocket_probability": 0.0, "can_be_cold": True, "mossiness": 0.2, "overgrown": False, "placement": "on_land_surface",
            "replace_with_blackstone": False, "vines": False, "weight": 1.0,
        }
        extra = {"setups": [setup]} if name == "portal" else {}
        jigsaw.write_json(ours / f"worldgen/structure/{name}.json", {"type": f"minecraft:{GENERATED[name]}", **overworld, **extra})
    jigsaw.write_json(ours / "worldgen/structure_set/all.json", {
        "structures": [{"structure": f"mcrs:{name}", "weight": 1} for name in GENERATED if only in (None, name)],
        "placement": {"type": "minecraft:random_spread", "salt": 1, "spacing": 12 if only else 6, "separation": 11 if only else 5},
    })
    if only:
        return
    files = pack_files(jar)
    for case, (pattern, blocks) in MARKERS.items():
        folder = pattern.split("/")[0]
        for file in (file for file in files if file.startswith(folder + "/")):
            write_template(game / f"structure/{file}.nbt", column(case, blocks) if pattern in (file, folder + "/*") else [])


PLACES = [
    ("types", "", SEED), ("compounds", "", SEED), ("grid", "", SEED), ("grid", "clockwise_90 none", SEED), ("grid", "none left_right", SEED),
    ("groups", "", SEED), ("integrity", "none none 0.5", SEED), ("with_a_mob", "", SEED), ("types", "", 0), ("types", "", 0),
]
GENERATED = {"levels": "levels", "ruin_big": "ocean_ruin", "ruin_small": "ocean_ruin", "mansion": "woodland_mansion", "city": "end_city", "house": "igloo", "portal": "ruined_portal"}
STRUCTURES = [
    ("mcrs:levels", "levels", 72, 136), ("mcrs:levels", "levels", 104, 136), ("mcrs:low", "low", 40, 168), ("mcrs:high", "high", 72, 168),
    ("mcrs:wide", "wide", 136, 168), ("minecraft:shipwreck", "shipwreck", 40, 200),     ("minecraft:igloo", "igloo", 104, 200), ("mcrs:ruin_big", "ocean_ruin", 136, 200), ("mcrs:ruin_small", "ocean_ruin", 168, 200),
    ("minecraft:ruined_portal", "ruined_portal", 200, 200), ("mcrs:fossil", "nether_fossil", 40, 232),
    ("minecraft:end_city", "end_city", 392, 136), ("minecraft:mansion", "woodland_mansion", 392, 392),
]
AGAIN = [STRUCTURES[0], STRUCTURES[-1]]
REMOVED = 3
COLUMNS = 3


def fields(entry):
    kept = {key: entry[key] for key in ("id", "LootTable", "LootTableSeed", "Items", "item") if key in entry}
    kept["type"] = kept.pop("id")
    return kept


def with_draw(rows, known=None):
    seeds = [line["LootTableSeed"] for line in rows if "LootTableSeed" in line]
    if known is None:
        known = draws_around(seeds[0]) if seeds else {}
        first = min((known[seed] for seed in seeds if seed in known), default=0)
    else:
        first = 0
    for line in rows:
        if "LootTableSeed" in line:
            line["draw"] = known[line["LootTableSeed"]] - first if line["LootTableSeed"] in known else None
    return rows


def of_template(entries, name, options, seed, z):
    rows = []
    for entry in entries:
        if entry["y"] == 100 or entry["y"] == 101 and name == "grid":
            if z - 3 <= entry["z"] <= z + 3 and entry["x"] >= 16:
                label = {"template position": entry["CustomName"]} if name == "grid" else {"x": entry["x"] - 24}
                rows.append({"template": name, "options": options, "seed": seed, **label, **fields(entry)})
    rows.sort(key=lambda line: line.get("x", 0))
    if name in ("types", "compounds"):
        rows = [{**line, "block": TEMPLATES[name][line["x"]][1], "compound": TEMPLATES[name][line["x"]][2]} for line in rows]
    return with_draw(rows, draws_from(seed) if seed else None)


def columns(entries, case):
    source = {"levels": [block for _, block in LEVELS], "low": [LAST] * 12, "high": [LAST] * 12}.get(case) or MARKERS[case][1]
    named = [entry for entry in entries if str(entry.get("CustomName", "")).startswith(case + ":")]
    for x, z, base in sorted({(entry["x"], entry["z"], entry["y"] - int(entry["CustomName"].split(":")[1])) for entry in named}):
        by_level = {entry["y"] - base: entry for entry in entries if (entry["x"], entry["z"]) == (x, z)}
        rows = []
        for level, (block, nbt) in enumerate(source):
            line = {"at": [x, base, z], "level": level, "block": block}
            if block == "structure_block":
                line["marker"] = nbt["metadata"]
            elif nbt is None or nbt.get("LootTable") != TABLE or len(nbt) != 2:
                line["compound"] = nbt
            if case == "levels" and LEVELS[level][0]:
                line["case"] = LEVELS[level][0]
            if level in by_level:
                line.update(fields(by_level[level]))
            rows.append(line)
        yield rows


def of_structure(entries, structure, case, x, z, run):
    head = {"structure": structure, "place": run}
    if case == "wide":
        named = [entry for entry in entries if str(entry.get("CustomName", "")).startswith("wide:")]
        rows = [{**head, "template x": int(entry["CustomName"].split(":")[1]), "column": [entry["x"] >> 4, entry["z"] >> 4], **fields(entry)} for entry in named]
        return with_draw(sorted(rows, key=lambda line: line["template x"]))
    reach = 100 if case in ("end_city", "woodland_mansion") else 15
    found = [rows for rows in columns(entries, case) if abs(rows[0]["at"][0] - x) <= reach and abs(rows[0]["at"][2] - z) <= reach]
    return with_draw([{**head, **line} for rows in found for line in rows])


def mobs(work):
    held = []
    for path in (work / "world").rglob("entities/r.0.0.mca"):
        data = path.read_bytes()
        for (location,) in struct.iter_unpack(">I", data[:4096] if "nether" not in str(path) and "the_end" not in str(path) else b""):
            if location:
                chunk = entities.plain(10, entities.parse(data, (location >> 8) * 4096 + 8, 10)[0])
                held += [([int(at // 1) for at in entity["Pos"]], entity["id"]) for entity in chunk["Entities"]]
    return held


def of_mansions(entries, made):
    chunks = {}
    for entry in entries:
        chunks.setdefault((entry["x"] >> 4, entry["z"] >> 4), []).append(entry)
    for (x, z), held in sorted(chunks.items()):
        seeds = [entry["LootTableSeed"] for entry in held if "LootTableSeed" in entry]
        here = sorted(name for at, name in made if (at[0] >> 4, at[2] >> 4) == (x, z))
        if seeds and here:
            found = {}
            for seed in seeds:
                found = found or draws_in_chunk([seed], x * 16, z * 16)
            yield {"generated": "vanilla mansions", "chunk": [x, z], "draws": sorted(found.get(seed, -1) for seed in seeds), "containers": sum(entry["id"][10:] in TYPES for entry in held), "entities": here}


def of_generated(entries, made):
    out = []
    for case in dict.fromkeys(GENERATED.values()):
        for rows in islice(columns(entries, case), COLUMNS):
            seeds = [line["LootTableSeed"] for line in rows if "LootTableSeed" in line and line["type"] != "minecraft:brushable_block"]
            x, y, z = rows[0]["at"]
            for line in rows:
                if "marker" in line and case not in ("igloo", "levels", "ruined_portal"):
                    line["entities"] = sorted(name for at, name in made if at[0] == x and at[2] == z and at[1] == y + line["level"])
            out += with_draw([{"generated": case, **line} for line in rows], draws_in_chunk(seeds, x, z))
    return out


def snapshot(server, work):
    server.ask("save-all flush", "Saved the game", 120)
    return entities.saved_entities(work)


def new_world(jar, generate, only=None):
    work = Path(tempfile.mkdtemp(prefix="template-loot-draws-"))
    (work / "eula.txt").write_text("eula=true\n")
    settings = {**FLAT, "structure_overrides": ["mcrs:all"] if generate else []}
    properties = signs.PROPERTIES.replace("generate-structures=false", f"generate-structures={str(generate).lower()}")
    (work / "server.properties").write_text(properties + f"level-seed={WORLD_SEED}\ngenerator-settings={json.dumps(settings)}\n")
    write_pack(work / "world", jar, only)
    return work


def passes(server, condition):
    return server.ask(f"execute if {condition}", "Test (passed|failed)")[1] == "passed"


def load_area(server):
    for x in (0, 256):
        for z in (0, 256):
            server.ask(f"forceload add {x} {z} {x + 255} {z + 255}", "force loaded")


def load_by_structure_block(server, x, y, z, name, below):
    server.ask(f'setblock {x} {y} {z} structure_block{{mode:"LOAD",name:"mcrs:{name}",seed:{SEED}L,posX:0,posY:{below},posZ:0,integrity:1.0f}}', "Changed the block")
    server.ask(f"setblock {x - 1} {y} {z} redstone_block", "Changed the block")


def saved_template(server, work):
    x, y, z = 24, 99, 140
    fields = f'{{LootTable:"{TABLE}",LootTableSeed:{SEED}L}}'
    server.ask(f"setblock {x} {y} {z} structure_block", "Changed the block")
    for index, block in enumerate(("chest", "suspicious_sand", "decorated_pot")):
        server.ask(f"setblock {x + index} {y + 1} {z} {block}{fields}", "Changed the block")
    signs.sent(work)
    server.ask("op Bot", "Made Bot a server operator")
    place = struct.pack(">Q", (x & 0x3FFFFFF) << 38 | (z & 0x3FFFFFF) << 12 | y & 0xFFF)
    save = place + bytes((1, 0)) + string("mcrs:saved") + bytes((0, 1, 0, 3, 1, 1, 0, 0)) + string("") + struct.pack(">f", 1.0) + bytes((0, 0))
    bot = Bot(signs.PORT, signs.VERSION["protocol_version"], json.loads(signs.PACKETS.read_text()), work / "save.cap", "Bot")
    bot.run(6, [(3, "set_structure_block", [save.hex()])], True)
    file = next((work / "world").rglob("saved.nbt"))
    template = entities.plain(10, entities.parse(gzip.decompress(file.read_bytes()), 3, 10)[0])
    return [{"saved by a structure block": template["palette"][block["state"]], "compound": block.get("nbt")} for block in template["blocks"]]


def placed(jar):
    work = new_world(jar, False)
    out = []
    server = signs.start(jar, work)
    try:
        out.append({"step": "start with the pack", "log": entities.log(server, 0)})
        server.ask("tick freeze", "frozen")
        load_area(server)
        start = len(server.lines)
        for index, (name, options, seed) in enumerate(PLACES):
            z = 20 + 8 * index
            if name == "with_a_mob":
                server.ask(f"fill 24 100 {z} 27 100 {z} water", "Successfully filled")
            words = (options.split() + ["none", "none", "1"][len(options.split()):])
            answer = server.ask(f"place template mcrs:{name} 24 100 {z} {' '.join(words)} {seed}", ANSWER)[0]
            out.append({"step": f"place template mcrs:{name} {' '.join(words)} {seed}", "answer": answer})
        z = 20 + 8 * [name for name, _, _ in PLACES].index("with_a_mob")
        out.append({"template": "with_a_mob", "waterlogged": passes(server, f"block 24 100 {z} chest[waterlogged=true]"), "mob": passes(server, "entity @e[type=armor_stand]")})
        for x in range(5):
            z = 20 + 8 * [name for name, _, _ in PLACES].index("groups")
            blocks = [block for block in ("stone", "stone_slab", "chest", "barrel") if passes(server, f"block {24 + x} 100 {z} {block}")]
            out.append({"template": "groups", "x": x, "listed": [block for pos, block, _ in TEMPLATES["groups"] if pos[0] == x], "placed": blocks})
        load_by_structure_block(server, 24, 99, 20 + 8 * len(PLACES), "types", 1)
        load_by_structure_block(server, 24, -62, 124, "tall", -5)
        answer = server.ask(f"place template mcrs:tall 24 316 124 none none 1 {SEED}", ANSWER)[0]
        out.append({"step": "place template mcrs:tall at the build height", "answer": answer})
        for structure, case, x, z in STRUCTURES:
            answer = server.ask(f"place structure {structure} {x} 100 {z}", ANSWER)[0]
            out.append({"step": f"place structure {structure}", "answer": answer})
        out += saved_template(server, work)
        first = snapshot(server, work)
        for index, (name, options, seed) in enumerate([*PLACES, ("types", "structure block", SEED)]):
            out += of_template(first, name, options, seed, 20 + 8 * index)
        tall = [{"template": "tall", "y": entry["y"], **fields(entry)} for entry in first if (entry["x"], entry["z"]) == (24, 124)]
        for part in ([line for line in tall if line["y"] < 0], [line for line in tall if line["y"] > 0]):
            out += with_draw(sorted(part, key=lambda line: line["y"]), draws_from(SEED))
        for structure in STRUCTURES:
            out += of_structure(first, *structure, 1)
        x, y, z = next(rows[0]["at"] for rows in columns(first, "woodland_mansion"))
        server.ask(f"setblock {x} {y + REMOVED} {z} air", "Changed the block")
        out.append({"step": "remove one chest of the mansion", "level": REMOVED})
        for structure, case, x, z in AGAIN:
            server.ask(f"place structure {structure} {x} 100 {z}", ANSWER)
        second = snapshot(server, work)
        for structure in AGAIN:
            out += of_structure(second, *structure, 2)
        out.append({"step": "placements", "log": entities.log(server, start)[:40]})
        return out
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


def generated(jar, only=None):
    work = new_world(jar, True, only)
    server = signs.start(jar, work)
    try:
        server.ask("tick freeze", "frozen")
        load_area(server)
        entries = snapshot(server, work)
        return list(of_mansions(entries, mobs(work))) if only else of_generated(entries, mobs(work))
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


def main():
    jar = signs.harness.server_jar(signs.PORT)
    out = placed(jar) + generated(jar) + generated(jar, "mansion")
    Path(sys.argv[1]).write_text("".join(json.dumps(line) + "\n" for line in out))


if __name__ == "__main__":
    main()
