"""Write the data pack of the experiment on the soil cells of a tree, docs/spec/worldgen-feature.md.

Usage: python3 -I make_pack.py <repository root> <output folder>

The pack `tree-soil` adds three tree features with a trunk of 4 logs. `t:wide` has a trunk of 2 by 2,
and `t:giant` has a `minecraft:giant_trunk_placer`.
`t:ground` has the decorator `minecraft:place_on_ground` with `height` 0, thus the decorator tests
blocks at one y only. It places `minecraft:gold_block`.
"""
import json
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
out = pathlib.Path(sys.argv[2])
version = json.loads((root / "assets/minecraft/version.json").read_text())
pack_format = version["pack_version"]["data_major"]


def tree(trunk, decorators):
    return {
        "type": "minecraft:tree",
        "trunk_provider": {"id": "minecraft:oak_log", "properties": {"axis": "y"}},
        "trunk_placer": {
            "type": "minecraft:straight_trunk_placer",
            "base_height": 4,
            "height_rand_a": 0,
            "height_rand_b": 0,
            **trunk,
        },
        "foliage_provider": {
            "id": "minecraft:oak_leaves",
            "properties": {"distance": "7", "persistent": "false", "waterlogged": "false"},
        },
        "foliage_placer": {"type": "minecraft:blob_foliage_placer", "height": 1, "offset": 0, "radius": 1},
        "minimum_size": {"type": "minecraft:two_layers_feature_size"},
        "below_trunk_provider": "minecraft:soil_beneath_tree",
        "ignore_vines": True,
        "decorators": decorators,
    }


ground = {
    "type": "minecraft:place_on_ground",
    "block_state_provider": {"id": "minecraft:gold_block"},
    "height": 0,
    "radius": 4,
    "tries": 500,
}
files = {
    "wide": tree({"trunk_width": 2}, []),
    "giant": tree({"type": "minecraft:giant_trunk_placer"}, []),
    "ground": tree({}, [ground]),
}

folder = out / "tree-soil"
target = folder / "data/t/worldgen/feature"
target.mkdir(parents=True, exist_ok=True)
(folder / "pack.mcmeta").write_text(json.dumps(
    {"pack": {"description": "tree-soil", "min_format": pack_format, "max_format": pack_format}}))
for name, value in files.items():
    (target / f"{name}.json").write_text(json.dumps(value, indent=2))
print(folder)
