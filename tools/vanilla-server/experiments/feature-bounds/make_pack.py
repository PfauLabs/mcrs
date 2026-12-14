"""Write the data pack of the experiments on feature writes and reads outside the vertical extent.

Usage: python3 -I make_pack.py <repository root> <output folder>

The pack `feature-bounds` adds the dimension `t:low` with `min_y` 0 and `height` 48. The terrain
is grass at y 40 over stone. In each column, the placed features of the biome `t:low` put a tree
at the north-west corner, read above the top and below the bottom, and put a chest above the top
and below the bottom. Sand above the top and below the bottom schedules a block tick, and a spring
above the top schedules a fluid tick. The same sand and the same spring at y 45 are the controls.
"""
import json
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
out = pathlib.Path(sys.argv[2])
version = json.loads((root / "assets/minecraft/version.json").read_text())
pack_format = version["pack_version"]["data_major"]

dimension_type = {
    "ambient_light": 0.0,
    "coordinate_scale": 1.0,
    "default_clock": "minecraft:overworld",
    "has_ceiling": False,
    "has_ender_dragon_fight": False,
    "has_skylight": True,
    "height": 48,
    "infiniburn": "#minecraft:infiniburn_overworld",
    "logical_height": 48,
    "min_y": 0,
    "monster_spawn_block_light_limit": 0,
    "monster_spawn_light_level": {"type": "minecraft:uniform", "max_inclusive": 7, "min_inclusive": 0},
    "timelines": "#minecraft:in_overworld",
}

settings = {
    "debug_functions": [],
    "default_fluid": "minecraft:air",
    "disable_mob_generation": True,
    "legacy_random_source": False,
    "material_rule": {
        "type": "minecraft:sequence",
        "sequence": [
            {
                "type": "minecraft:condition",
                "if_true": "minecraft:on_floor",
                "then_run": {"type": "minecraft:block", "result_state": "minecraft:grass_block"},
            },
            {"type": "minecraft:block", "result_state": "minecraft:stone"},
        ],
    },
    "noise": {"min_y": 0, "height": 48},
    "noise_router": {
        "chunk_surface_level": 0.0,
        "continents": 0.0,
        "depth": 0.0,
        "erosion": 0.0,
        "final_density": {
            "type": "minecraft:gradient",
            "axis": "y",
            "from_coordinate": 0,
            "from_value": 40.5,
            "to_coordinate": 48,
            "to_value": -7.5,
        },
        "ridges": 0.0,
        "temperature": 0.0,
        "vegetation": 0.0,
    },
    "sea_level": 0,
    "spawn_target": [],
}

tree = {
    "type": "minecraft:tree",
    "below_trunk_provider": "minecraft:soil_beneath_tree",
    "decorators": [],
    "foliage_placer": {"type": "minecraft:blob_foliage_placer", "height": 3, "offset": 3, "radius": 4},
    "foliage_provider": {
        "id": "minecraft:oak_leaves",
        "properties": {"distance": "7", "persistent": "false", "waterlogged": "false"},
    },
    "ignore_vines": True,
    "minimum_size": {"type": "minecraft:two_layers_feature_size"},
    "trunk_placer": {
        "type": "minecraft:straight_trunk_placer",
        "base_height": 6,
        "height_rand_a": 0,
        "height_rand_b": 0,
    },
    "trunk_provider": {"id": "minecraft:oak_log", "properties": {"axis": "y"}},
}

spring = {
    "type": "minecraft:spring_feature",
    "state": {"id": "minecraft:water", "properties": {"level": "8", "source": "true"}},
    "requires_block_below": True,
    "rock_count": 5,
    "hole_count": 5,
    "valid_blocks": ["minecraft:void_air", "minecraft:air"],
}

def block(name, schedule_tick=False):
    return {"type": "minecraft:simple_block", "to_place": {"id": name}, "schedule_tick": schedule_tick}

def at(y, dx, *rest):
    return [
        {"type": "minecraft:height_range", "height": {"absolute": y}},
        *rest,
        {"type": "minecraft:offset", "x": dx, "y": 0, "z": dx},
    ]

def reads(dy, blocks):
    return {
        "type": "minecraft:block_predicate_filter",
        "predicate": {"type": "minecraft:matching_blocks", "blocks": blocks, "offset": [0, dy, 0]},
    }

placed = {
    "tree": {
        "feature": tree,
        "placement": [{"type": "minecraft:heightmap", "heightmap": "WORLD_SURFACE_WG"}],
    },
    "read_top_void_air": {"feature": block("minecraft:gold_block"), "placement": at(44, 8, reads(6, "minecraft:void_air"))},
    "read_top_air": {"feature": block("minecraft:diamond_block"), "placement": at(44, 6, reads(6, "minecraft:air"))},
    "read_bottom_void_air": {"feature": block("minecraft:emerald_block"), "placement": at(10, 10, reads(-13, "minecraft:void_air"))},
    "read_bottom_air": {"feature": block("minecraft:lapis_block"), "placement": at(10, 12, reads(-13, "minecraft:air"))},
    "write_top_spring": {"feature": spring, "placement": at(48, 7)},
    "control_spring": {
        "feature": spring,
        "placement": [
            {"type": "minecraft:height_range", "height": {"absolute": 45}},
            {"type": "minecraft:offset", "x": 13, "y": 0, "z": 2},
        ],
    },
    "write_top_sand": {"feature": block("minecraft:sand", True), "placement": at(48, 4)},
    "write_bottom_sand": {"feature": block("minecraft:sand", True), "placement": at(-1, 2)},
    "control_sand": {"feature": block("minecraft:sand", True), "placement": at(45, 14)},
    "write_top_chest": {"feature": block("minecraft:chest"), "placement": at(49, 5)},
    "write_bottom_chest": {"feature": block("minecraft:chest"), "placement": at(-1, 3)},
}

biome = {
    "carvers": [],
    "downfall": 0.4,
    "effects": {"water_color": "#3f76e4"},
    "features": [[], [], [], [], [], [], [], [], [], [f"t:{name}" for name in placed], []],
    "has_precipitation": False,
    "temperature": 0.8,
}

files = {
    "dimension_type/low.json": dimension_type,
    "dimension/low.json": {
        "type": "t:low",
        "generator": {
            "type": "minecraft:noise",
            "biome_source": {"type": "minecraft:fixed", "biome": "t:low"},
            "settings": settings,
        },
    },
    "worldgen/biome/low.json": biome,
}
for name, value in placed.items():
    files[f"worldgen/placed_feature/{name}.json"] = value

folder = out / "feature-bounds"
folder.mkdir(parents=True, exist_ok=True)
(folder / "pack.mcmeta").write_text(json.dumps(
    {"pack": {"description": "feature-bounds", "min_format": pack_format, "max_format": pack_format}}))
for path, value in files.items():
    target = folder / "data/t" / path
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(value, indent=2))
print(folder)
