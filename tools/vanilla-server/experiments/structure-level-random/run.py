"""Generate structures on a vanilla server, and print what comes from the generator of the level.

Usage: MINECRAFT_EULA=true VANILLA_PORT=25587 python3 run.py OUT.jsonl

The first world has one desert pyramid in each chunk. A pyramid reaches 4 chunks, so a chunk places more
than one pyramid with one placement stream. A row of this world is one chunk. `pyramids` is the number of
pyramids that the chunk places, and `draws` has the number of 32-bit draws of the stream before the
seed of each chest of the chunk.

The second world has one desert pyramid in each square of 3 chunks, so no two pyramids share a chunk. A
row of this world is the cellar of one pyramid. `facing` is the orientation of the pyramid in the save.
`roof` is the roof of the cellar, `.` for sand, `#` for sandstone and `s` for the suspicious sand.
`expected` tells that the sand and the sandstone of the roof are those of a generator that starts at
`seed_of_level` in each chunk, for that orientation.

The third world has one structure of STRUCTURES in each square of 6 chunks. The script generates it two
times with the same world seed. A row of this world is the cellar of one pyramid or the mobs at one
position, with the values of the two runs. `rides` is the vehicle of a rider. `different uuids` is true
when each mob has another UUID in the second run.
"""
import hashlib
import importlib.util
import json
import struct
import sys
import tempfile
from pathlib import Path

spec = importlib.util.spec_from_file_location("draws", Path(__file__).resolve().parents[1] / "template-loot-draws/draws.py")
draws = importlib.util.module_from_spec(spec)
spec.loader.exec_module(draws)
entities, jigsaw, signs = draws.entities, draws.jigsaw, draws.signs

PYRAMID = {"type": "minecraft:desert_pyramid"}
STRUCTURES = {
    "pyramid": PYRAMID,
    "hut": {"type": "minecraft:swamp_hut"},
    "monument": {"type": "minecraft:ocean_monument"},
    "ruin": {"type": "minecraft:ocean_ruin", "biome_temp": "warm", "large_probability": 1.0, "cluster_probability": 1.0},
    "mansion": {"type": "minecraft:woodland_mansion"},
}
FACINGS = {
    0: ("south", lambda a, b: (a, b)),
    1: ("west", lambda a, b: (b, 4 - a)),
    2: ("north", lambda a, b: (a, 4 - b)),
    3: ("east", lambda a, b: (b, a)),
}
KEPT = ("LeftHanded", "IsBaby", "equipment", "variant", "sound_variant")


def write_pack(world, structures, spacing):
    pack = world / "datapacks/level_random"
    major = signs.VERSION["pack_version"]["data_major"]
    jigsaw.write_json(pack / "pack.mcmeta", {"pack": {"description": "", "min_format": major, "max_format": major}})
    ours = pack / "data/mcrs/worldgen"
    for name, fields in structures.items():
        jigsaw.write_json(ours / f"structure/{name}.json", {"biomes": "#minecraft:is_overworld", "spawn_overrides": {}, "step": "surface_structures", **fields})
    jigsaw.write_json(ours / "structure_set/all.json", {
        "structures": [{"structure": f"mcrs:{name}", "weight": 1} for name in structures],
        "placement": {"type": "minecraft:random_spread", "salt": 1, "spacing": spacing, "separation": spacing - 1},
    })
    jigsaw.write_json(pack / "data/minecraft/tags/worldgen/biome/required_ocean_monument_surrounding.json", {"values": ["minecraft:plains"]})


def region(path):
    data = path.read_bytes() if path.exists() else b""
    for (location,) in struct.iter_unpack(">I", data[:4096]):
        if location:
            yield entities.plain(10, entities.parse(data, (location >> 8) * 4096 + 8, 10)[0])


def blocks_of(chunk):
    held = {}
    for section in chunk["sections"]:
        states = section.get("block_states")
        if not states:
            continue
        entries = [entry.get("", entry) if isinstance(entry, dict) else entry for entry in states["palette"]]
        names = [entry if isinstance(entry, str) else entry["id"] for entry in entries]
        if names == ["minecraft:air"]:
            continue
        bits = max(4, (len(names) - 1).bit_length())
        packed = [word for (word,) in struct.iter_unpack(">Q", states["data"][4:])] if "data" in states else []
        for index in range(4096):
            word, at = divmod(index, 64 // bits)
            name = names[packed[word] >> at * bits & (1 << bits) - 1 if packed else 0]
            if name != "minecraft:air":
                held[chunk["xPos"] * 16 + (index & 15), section["Y"] * 16 + (index >> 8), chunk["zPos"] * 16 + (index >> 4 & 15)] = name
    return held


def generate(jar, structures, spacing):
    with tempfile.TemporaryDirectory(prefix="structure-level-random-", ignore_cleanup_errors=True) as directory:
        work = Path(directory)
        (work / "eula.txt").write_text("eula=true\n")
        settings = {**draws.FLAT, "structure_overrides": ["mcrs:all"]}
        properties = signs.PROPERTIES.replace("generate-structures=false", "generate-structures=true").replace("spawn-monsters=false", "spawn-monsters=true")
        (work / "server.properties").write_text(properties + f"level-seed={draws.WORLD_SEED}\ngenerator-settings={json.dumps(settings)}\n")
        write_pack(work / "world", structures, spacing)
        server = signs.start(jar, work)
        try:
            server.ask("tick freeze", "frozen")
            server.ask("forceload add 0 0 255 255", "force loaded")
            server.ask("save-all flush", "Saved the game", 120)
            path = signs.region(work)
            chunks = [chunk for chunk in region(path) if chunk["xPos"] < 16 and chunk["zPos"] < 16]
            mobs = [mob for chunk in region(path.parents[1] / "entities/r.0.0.mca") for mob in chunk["Entities"]]
            return chunks, mobs
        finally:
            server.stop()


def of_pyramids(chunks):
    for chunk in chunks:
        x, z = chunk["xPos"], chunk["zPos"]
        seeds = [entry["LootTableSeed"] for entry in chunk["block_entities"] if entry["id"] == "minecraft:chest" and "LootTableSeed" in entry]
        references = sum(len(words[4:]) // 8 for words in chunk["structures"]["References"].values() if isinstance(words, bytes))
        if seeds and x and z:
            known = draws.draws_in_chunk(seeds, x * 16, z * 16)
            yield {"world": "one pyramid in each chunk", "chunk": [x, z], "pyramids": references, "draws": sorted(known.get(seed, -1) for seed in seeds)}


def words_of(low, high):
    while True:
        total = low + high & draws.WORDS
        yield (total << 17 | total >> 47) + low & draws.WORDS
        high ^= low
        low = ((low << 49 | low >> 15) ^ high ^ high << 21) & draws.WORDS
        high = (high << 28 | high >> 36) & draws.WORDS


def seed_of_level(x, z):
    low = (draws.WORLD_SEED ^ 0x6A09E667F3BCC909) & draws.WORDS
    root = words_of(draws.mix(low), draws.mix(low + 0x9E3779B97F4A7C15 & draws.WORDS))
    name = struct.unpack(">QQ", hashlib.md5(b"minecraft:worldgen_region_random").digest())
    named = words_of(name[0] ^ next(root), name[1] ^ next(root))
    at = signed64(draws.signed(x * 3129871 & 0xFFFFFFFF) ^ z * 116129781)
    at = signed64(at * at * 42317861 + at * 11) >> 16
    return (at ^ next(named)) & draws.WORDS, next(named)


def signed64(value):
    return (value + (1 << 63)) % (1 << 64) - (1 << 63)


def expected(roof, x, z, turn):
    marks = {}
    for dx in range(5):
        for dz in range(5):
            block = x - 2 + dx, z - 2 + dz
            marks[dx, dz] = roof[dx * 5 + dz], (block[0] // 16 * 16, block[1] // 16 * 16)
    drawn = {}
    for chunk in {chunk for _, chunk in marks.values()}:
        source = words_of(*seed_of_level(*chunk))
        next(source)
        drawn[chunk] = ["#" if (next(source) >> 40) / (1 << 24) < 0.33 else "." for _ in range(25)]
    local = {at: turn(*at) for at in marks}
    return all(mark in ("s", drawn[chunk][local[at][0] * 5 + local[at][1]]) for at, (mark, chunk) in marks.items())


def roofs(chunks):
    blocks = {at: name for chunk in chunks for at, name in blocks_of(chunk).items()}
    marks = {"minecraft:sand": ".", "minecraft:sandstone": "#", "minecraft:suspicious_sand": "s"}
    centres = [(x, y, z) for (x, y, z), name in blocks.items() if name == "minecraft:blue_terracotta" and "sand" in blocks.get((x, y + 1, z), "")]
    return {(x, z): "".join(marks.get(blocks.get((x + dx, y + 4, z + dz)), "?") for dx in range(-2, 3) for dz in range(-2, 3)) for x, y, z in centres}


def facings(chunks):
    for chunk in chunks:
        for start in chunk["structures"]["starts"].values():
            for piece in start.get("Children", []):
                if piece["id"] == "minecraft:tedp":
                    x0, _, z0, x1, _, z1 = struct.unpack(">6i", piece["BB"][4:])
                    yield (x0, z0, x1, z1), FACINGS[piece["O"]]


def cellars(world, *runs):
    roof = [roofs(chunks) for chunks in runs]
    boxes = list(facings(runs[0]))
    for x, z in sorted(set().union(*roof)):
        values = [held.get((x, z)) for held in roof]
        name, turn = next(facing for (x0, z0, x1, z1), facing in boxes if x0 <= x <= x1 and z0 <= z <= z1)
        yield {"world": world, "cellar": [x, z], "facing": name, "roof": values, "expected": all(value and expected(value, x, z, turn) for value in values)}


def with_riders(mobs, vehicle=None):
    for mob in mobs:
        yield mob, vehicle
        yield from with_riders(mob.get("Passengers", []), mob["id"])


def of_mobs(mobs):
    held = {}
    for mob, vehicle in with_riders(mobs):
        place = tuple(int(at // 1) for at in mob["Pos"])
        if place[0] < 256 and place[2] < 256:
            kept = {key: list(value) if isinstance(value, bytes) else value for key, value in mob.items() if key in KEPT}
            held.setdefault(place, []).append(({"id": mob["id"], **({"rides": vehicle} if vehicle else {}), **kept}, mob["UUID"]))
    return held


def of_two_runs(first, second):
    yield from cellars("two runs", first[0], second[0])
    found = [of_mobs(mobs) for _, mobs in (first, second)]
    for at in sorted(found[0].keys() | found[1].keys()):
        values = [mobs.get(at, []) for mobs in found]
        uuids = [[uuid for _, uuid in mobs] for mobs in values]
        yield {"world": "two runs", "mobs at": list(at), "values": [[mob for mob, _ in mobs] for mobs in values], "different uuids": all(first != second for first, second in zip(*uuids))}


def main():
    jar = signs.harness.server_jar(signs.PORT)
    out = list(of_pyramids(generate(jar, {"pyramid": PYRAMID}, 1)[0]))
    out += cellars("one pyramid in 9 chunks", generate(jar, {"pyramid": PYRAMID}, 3)[0])
    out += of_two_runs(generate(jar, STRUCTURES, 6), generate(jar, STRUCTURES, 6))
    Path(sys.argv[1]).write_text("".join(json.dumps(line) + "\n" for line in out))


if __name__ == "__main__":
    main()
