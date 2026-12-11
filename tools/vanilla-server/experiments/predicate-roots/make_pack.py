"""Write the data pack of the experiment on the standalone predicate roots.

Usage: python3 -I make_pack.py <repository root> <output folder>
"""
import json
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
out = pathlib.Path(sys.argv[2]) / "predicate-roots"
fixtures = root / "docs/spec/fixtures"
limits = json.loads((root / "tools/item-component-samples/limits.json").read_text())
shapes = json.loads((fixtures / "item-component-shapes.json").read_text())
samples = json.loads((fixtures / "item-component-samples.json").read_text())["samples"]

has_keys = json.loads(limits["values"][0]["input"])["predicates"]
assert len(has_keys) == 65

exact = {}
for name, shape in shapes["types"].items():
    if (isinstance(shape, dict) and shape.get("saved") == "none") or name in shapes["predicates"]:
        continue
    usable = [s for s in samples.get(name, []) if "json" in s and s.get("saved_source") != "nbt"
              and s.get("wire_source") != "read"]
    if usable:
        exact[name] = json.loads(usable[0]["json"])
    if len(exact) == 65:
        break
assert len(exact) == 65

long_value = "a" * 32768
cases = {
    "entity_predicates_65": {"type": "minecraft:entity_properties", "entity": "this",
                             "predicate": {"predicates": has_keys}},
    "entity_components_65": {"type": "minecraft:entity_properties", "entity": "this",
                             "predicate": {"components": exact}},
    "entity_predicates_bad_key": {"type": "minecraft:entity_properties", "entity": "this",
                                  "predicate": {"predicates": {"minecraft:zzz": {}}}},
    "location_block_65": {"type": "minecraft:location_check",
                          "predicate": {"block": {"predicates": has_keys}}},
    "location_block_list": {"type": "minecraft:location_check",
                            "predicate": {"block": [{"blocks": "minecraft:stone"}]}},
    "location_block_long_state": {"type": "minecraft:location_check",
                                  "predicate": {"block": {"state": {"facing": long_value}}}},
    "match_block_65": {"type": "minecraft:match_block", "predicates": has_keys},
    "control": {"type": "minecraft:location_check",
                "predicate": {"block": {"blocks": "minecraft:stone"}}},
}

folder = out / "data/mcrs/predicate"
folder.mkdir(parents=True, exist_ok=True)
version = json.loads((root / "assets/minecraft/version.json").read_text())
pack_format = version["pack_version"]["data_major"]
(out / "pack.mcmeta").write_text(json.dumps(
    {"pack": {"description": "predicate roots", "min_format": pack_format, "max_format": pack_format}}))
for name, value in cases.items():
    (folder / f"{name}.json").write_text(json.dumps(value))
print(out)
