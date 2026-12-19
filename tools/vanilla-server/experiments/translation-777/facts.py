import itertools
import json
import sys

PAIRS = [
    ("brittle_ice", "ice"),
    ("ice_crystal", "amethyst_cluster"),
    ("icicle", "pointed_dripstone"),
    ("snow_bricks", "clay"),
    ("snow_brick_slab", "polished_diorite_slab"),
    ("snow_brick_stairs", "quartz_stairs"),
    ("snow_brick_wall", "sandstone_wall"),
    ("packed_ice_bricks", "calcite"),
    ("chiseled_packed_ice", "calcite"),
    ("packed_ice_brick_slab", "polished_diorite_slab"),
    ("packed_ice_brick_stairs", "quartz_stairs"),
    ("packed_ice_brick_wall", "sandstone_wall"),
    ("calcite_pillar", "quartz_pillar"),
    ("calcite_slab", "polished_diorite_slab"),
    ("calcite_stairs", "quartz_stairs"),
    ("calcite_wall", "sandstone_wall"),
    ("polished_calcite", "calcite"),
    ("polished_calcite_slab", "polished_diorite_slab"),
    ("polished_calcite_stairs", "quartz_stairs"),
    ("polished_calcite_wall", "sandstone_wall"),
    ("polished_calcite_bricks", "quartz_bricks"),
    ("polished_calcite_brick_slab", "polished_diorite_slab"),
    ("polished_calcite_brick_stairs", "quartz_stairs"),
    ("polished_calcite_brick_wall", "sandstone_wall"),
    ("chiseled_soulshale", "chiseled_nether_bricks"),
]


def blocks(path):
    return {b["name"]: b for b in json.load(open(path))["blocks"]}


def default(block):
    values = {}
    offset = block["default_offset"]
    for prop in reversed(block["properties"]):
        n = len(prop["values"])
        values[prop["name"]] = prop["values"][offset % n]
        offset //= n
    return values


def text(name, values):
    if not values:
        return name
    return name + "[" + ",".join(f"{k}={v}" for k, v in values.items()) + "]"


source = blocks(sys.argv[1])
target = blocks(sys.argv[2])
with open(sys.argv[3], "w") as a, open(sys.argv[4], "w") as b:
    for new, old in PAIRS:
        block = source["minecraft:" + new]
        sub = target["minecraft:" + old]
        names = [p["name"] for p in block["properties"]]
        for combo in itertools.product(*[p["values"] for p in block["properties"]]):
            values = dict(zip(names, combo))
            mapped = default(sub)
            for k in mapped:
                if k in values:
                    mapped[k] = values[k]
            a.write(text(block["name"], values) + "\n")
            b.write(text(sub["name"], mapped) + "\n")
