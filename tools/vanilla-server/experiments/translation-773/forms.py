import copy, json, os, sys

out, which, release = sys.argv[1], sys.argv[2], sys.argv[3]


def without(base, *path):
    d = copy.deepcopy(base)
    node = d
    for p in path[:-1]:
        node = node[p]
    del node[path[-1]]
    return d


def renamed(base, path, old, new):
    d = copy.deepcopy(base)
    node = d
    for p in path:
        node = node[p]
    node[new] = node.pop(old)
    return d


GEN = {"carvers": [], "features": [], "spawners": {}, "spawn_costs": {}}
CLIMATE = {"has_precipitation": False, "temperature": 0.5, "downfall": 0.5}
MOOD = {"sound": "minecraft:ambient.cave", "tick_delay": 6000, "block_search_extent": 8, "offset": 2.0}
ADDITIONS = {"sound": "minecraft:ambient.cave", "tick_chance": 0.0111}
MUSIC = {"sound": "minecraft:music.game", "min_delay": 12000, "max_delay": 24000}
ENCH = {
    "anvil_cost": 1, "description": "x", "max_cost": {"base": 21, "per_level_above_first": 11},
    "max_level": 1, "min_cost": {"base": 1, "per_level_above_first": 11}, "slots": ["mainhand"],
    "supported_items": "#minecraft:enchantable/sharp_weapon", "weight": 10,
}
DIM_KEPT = {
    "ambient_light": 0.0, "coordinate_scale": 1.0, "has_ceiling": False, "has_skylight": True,
    "height": 384, "infiniburn": "#minecraft:infiniburn_overworld", "logical_height": 384, "min_y": -64,
    "monster_spawn_block_light_limit": 0, "monster_spawn_light_level": 0,
}

if release in ("1.21.8", "1.21.10"):
    FULL = {
        "fog_color": 12638463, "sky_color": 7254527, "water_color": 4159204, "water_fog_color": 329011,
        "music_volume": 1.0, "ambient_sound": "minecraft:ambient.cave", "mood_sound": MOOD,
        "additions_sound": ADDITIONS, "particle": {"options": {"type": "minecraft:ash"}, "probability": 0.01},
        "music": [{"data": dict(MUSIC, replace_current_music=False), "weight": 1}],
    }
    MIN = {k: FULL[k] for k in ("fog_color", "sky_color", "water_color", "water_fog_color")}
    biomes = {
        "full": dict(CLIMATE, effects=FULL), "min": dict(CLIMATE, effects=MIN),
        "music_empty": dict(CLIMATE, effects=dict(MIN, music=[])),
        "music_one": dict(CLIMATE, effects=dict(MIN, music=FULL["music"])),
        "music_bare": dict(CLIMATE, effects=dict(MIN, music=FULL["music"][0]["data"])),
        "music_no_replace": dict(CLIMATE, effects=without(FULL, "music", 0, "data", "replace_current_music")),
        "music_no_weight": dict(CLIMATE, effects=without(FULL, "music", 0, "weight")),
        "music_no_min_delay": dict(CLIMATE, effects=without(FULL, "music", 0, "data", "min_delay")),
        "particle_named_particle": dict(CLIMATE, effects=renamed(FULL, ["particle"], "options", "particle")),
        "particle_no_probability": dict(CLIMATE, effects=without(FULL, "particle", "probability")),
        "mood_no_offset": dict(CLIMATE, effects=without(FULL, "mood_sound", "offset")),
        "mood_no_tick_delay": dict(CLIMATE, effects=without(FULL, "mood_sound", "tick_delay")),
        "mood_no_block_search_extent": dict(CLIMATE, effects=without(FULL, "mood_sound", "block_search_extent")),
        "additions_no_tick_chance": dict(CLIMATE, effects=without(FULL, "additions_sound", "tick_chance")),
    }
    biomes.update({"no_" + k: dict(CLIMATE, effects=without(FULL, k)) for k in MIN})
    biomes.update({"no_" + k: dict(without(CLIMATE, k), effects=MIN) for k in CLIMATE})
    biomes["no_effects"] = dict(CLIMATE)
    biomes["frozen"] = dict(CLIMATE, temperature_modifier="frozen", effects=MIN)
    GOOD = {"full", "min", "music_empty", "music_one"}
    DIM = dict(DIM_KEPT, bed_works=True, cloud_height=192, effects="minecraft:overworld", fixed_time=6000,
               has_raids=True, natural=True, piglin_safe=False, respawn_anchor_works=False, ultrawarm=False)
    dims = {"full": DIM, "min": without(without(without(DIM, "fixed_time"), "cloud_height"), "effects")}
    dims.update({"no_" + k: without(DIM, k) for k in DIM})
    DIM_GOOD = {"full", "min", "no_fixed_time", "no_cloud_height", "no_effects"}
    enchs = {"no_effects": ENCH, "empty_list": dict(ENCH, effects={"minecraft:damage": []})}
    pack = {"pack_format": 81} if release == "1.21.8" else {"pack_format": 88, "min_format": 88, "max_format": 88}
elif release == "1.21.11":
    ATTR = {
        "minecraft:audio/background_music": {"default": MUSIC},
        "minecraft:audio/ambient_sounds": {"loop": "minecraft:ambient.cave", "mood": MOOD, "additions": ADDITIONS},
        "minecraft:visual/ambient_particles": [{"particle": {"type": "minecraft:ash"}, "probability": 0.01}],
    }
    COLOURS = {
        "minecraft:visual/fog_color": [0.5, 0.25, 1.0],
        "minecraft:visual/sky_color": 1193046,
        "minecraft:visual/water_fog_color": [1.5, -0.5, 0.5],
    }
    FULL = dict(CLIMATE, effects={"water_color": "#3f76e4"}, attributes=ATTR)
    A = ("attributes",)
    biomes = {
        "full": FULL, "min": dict(CLIMATE, effects={"water_color": "#3f76e4"}),
        "colours": dict(CLIMATE, effects={"water_color": [0.5, 0.25, 1.0]}, attributes=COLOURS),
        "music_no_replace": FULL,
        "music_no_sound": without(FULL, *A, "minecraft:audio/background_music", "default", "sound"),
        "music_no_min_delay": without(FULL, *A, "minecraft:audio/background_music", "default", "min_delay"),
        "music_no_max_delay": without(FULL, *A, "minecraft:audio/background_music", "default", "max_delay"),
        "mood_no_sound": without(FULL, *A, "minecraft:audio/ambient_sounds", "mood", "sound"),
        "mood_no_offset": without(FULL, *A, "minecraft:audio/ambient_sounds", "mood", "offset"),
        "mood_no_tick_delay": without(FULL, *A, "minecraft:audio/ambient_sounds", "mood", "tick_delay"),
        "mood_no_block_search_extent": without(FULL, *A, "minecraft:audio/ambient_sounds", "mood",
                                               "block_search_extent"),
        "additions_no_sound": without(FULL, *A, "minecraft:audio/ambient_sounds", "additions", "sound"),
        "additions_no_tick_chance": without(FULL, *A, "minecraft:audio/ambient_sounds", "additions", "tick_chance"),
        "particle_no_particle": without(FULL, *A, "minecraft:visual/ambient_particles", 0, "particle"),
        "particle_no_probability": without(FULL, *A, "minecraft:visual/ambient_particles", 0, "probability"),
        "no_water_color": without(FULL, "effects", "water_color"),
    }
    biomes.update({"no_" + k: without(FULL, k) for k in CLIMATE})
    biomes["no_effects"] = without(FULL, "effects")
    biomes["frozen"] = dict(FULL, temperature_modifier="frozen")
    GOOD = {"full", "min", "colours", "music_no_replace"}
    DIM = dict(DIM_KEPT, timelines="#minecraft:in_overworld", attributes={
        "minecraft:gameplay/bed_rule": {"can_sleep": "when_dark", "can_set_spawn": "always"}})
    dims = {"full": DIM, "min": DIM_KEPT}
    dims.update({"no_" + k: without(DIM, k) for k in DIM_KEPT})
    DIM_GOOD = {"full", "min"}
    enchs = {}
    pack = {"pack_format": 94, "min_format": [94, 1], "max_format": [94, 1]}
else:
    sys.exit("release 1.21.8, 1.21.10 or 1.21.11")

pick = (lambda name, good: name in good) if which == "good" else (lambda name, good: True)
root = os.path.join(out, "forms773")
for sub in ("worldgen/biome", "dimension_type", "enchantment"):
    os.makedirs(os.path.join(root, "data/spec", sub), exist_ok=True)
json.dump({"pack": dict(pack, description="forms")}, open(os.path.join(root, "pack.mcmeta"), "w"))
for name, b in biomes.items():
    if pick(name, GOOD):
        json.dump(dict(b, **GEN), open(os.path.join(root, "data/spec/worldgen/biome", name + ".json"), "w"))
for name, d in dims.items():
    if pick(name, DIM_GOOD):
        json.dump(d, open(os.path.join(root, "data/spec/dimension_type", "dim_" + name + ".json"), "w"))
for name, e in enchs.items():
    json.dump(e, open(os.path.join(root, "data/spec/enchantment", "ench_" + name + ".json"), "w"))
