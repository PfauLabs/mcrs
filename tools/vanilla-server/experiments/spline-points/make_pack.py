"""Write the data packs of the experiments on the points of a density function spline.

Usage: python3 -I make_pack.py <repository root> <output folder>

The pack `spline-points` adds three density functions and one dimension for each of them.
The pack `spline-empty` adds one density function with no points.
"""
import json
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
out = pathlib.Path(sys.argv[2])
version = json.loads((root / "assets/minecraft/version.json").read_text())
pack_format = version["pack_version"]["data_major"]

height = {
    "type": "minecraft:gradient",
    "axis": "y",
    "from_coordinate": -64,
    "from_value": -64.0,
    "to_coordinate": 320,
    "to_value": 320.0,
}


def spline(points):
    return {
        "type": "minecraft:spline",
        "spline": {
            "coordinate": height,
            "points": [{"location": l, "value": v, "derivative": d} for l, v, d in points],
        },
    }


def settings(final_density):
    return {
        "debug_functions": [],
        "default_fluid": "minecraft:air",
        "disable_mob_generation": True,
        "legacy_random_source": False,
        "material_rule": {"type": "minecraft:block", "result_state": "minecraft:stone"},
        "noise": {"min_y": -64, "height": 384},
        "noise_router": {
            "chunk_surface_level": 0.0,
            "continents": 0.0,
            "depth": 0.0,
            "erosion": 0.0,
            "final_density": final_density,
            "ridges": 0.0,
            "temperature": 0.0,
            "vegetation": 0.0,
        },
        "sea_level": -64,
        "spawn_target": [],
    }


cases = {
    "unordered": [(-64.0, 1.0, 0.0), (100.0, -1.0, 0.0), (0.0, 1.0, 0.0), (320.0, -1.0, 0.0)],
    "equal": [(-64.0, 1.0, 0.0), (50.0, 1.0, 0.0), (50.0, -1.0, 0.0), (320.0, -1.0, 0.0)],
    "single": [(64.0, 10.0, -0.5)],
}


def write_pack(name, files):
    folder = out / name
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "pack.mcmeta").write_text(json.dumps(
        {"pack": {"description": name, "min_format": pack_format, "max_format": pack_format}}))
    for path, value in files.items():
        target = folder / "data/t" / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(json.dumps(value, indent=2))
    print(folder)


files = {}
for name, points in cases.items():
    files[f"worldgen/density_function/{name}.json"] = spline(points)
    files[f"dimension/{name}.json"] = {
        "type": "minecraft:overworld",
        "generator": {
            "type": "minecraft:noise",
            "biome_source": {"type": "minecraft:fixed", "biome": "minecraft:the_void"},
            "settings": settings(f"t:{name}"),
        },
    }
write_pack("spline-points", files)
write_pack("spline-empty", {"worldgen/density_function/empty.json": spline([])})
