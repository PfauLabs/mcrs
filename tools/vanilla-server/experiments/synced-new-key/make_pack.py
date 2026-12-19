"""Write the data pack of the experiment on a new key in a synchronized registry.

The pack gives a 26.3 server the biome `minecraft:ice_caves` of 26.4. The fields that the server
sends to a client keep their 26.4 values. The fields that only the server reads are empty, because
26.3 has no form for some of their entries.

Two parts of the pack name the new key, so a key that a side does not have is an error:
- a biome tag, which the server resolves at load and sends to the client;
- a tick function that fills the biome around each player, so the client gets chunk biomes with
  the id of the new key, and says one chat line when the player stands in the new biome.

Usage: python3 -I make_pack.py <26.4 ice_caves.json> <output folder>
"""
import json
import pathlib
import sys

body = json.loads(pathlib.Path(sys.argv[1]).read_text())
out = pathlib.Path(sys.argv[2]) / "synced-new-key"

attributes = {k: v for k, v in body["attributes"].items() if k != "minecraft:gameplay/natural_mob_spawns"}
biome = {
    "attributes": attributes,
    "carvers": [],
    "downfall": body["downfall"],
    "effects": body["effects"],
    "features": [],
    "has_precipitation": body["has_precipitation"],
    "temperature": body["temperature"],
}

target = out / "data/minecraft/worldgen/biome/ice_caves.json"
target.parent.mkdir(parents=True, exist_ok=True)
target.write_text(json.dumps(biome, indent=2))
(out / "pack.mcmeta").write_text(json.dumps(
    {"pack": {"description": "synced-new-key", "min_format": [121, 0], "max_format": [121, 0]}}))
tag = out / "data/synced_new_key/tags/worldgen/biome/probe.json"
tag.parent.mkdir(parents=True, exist_ok=True)
tag.write_text(json.dumps({"values": ["minecraft:ice_caves"]}))

function = out / "data/synced_new_key/function/fill.mcfunction"
function.parent.mkdir(parents=True, exist_ok=True)
function.write_text(
    "execute as @a at @s run fillbiome ~-8 ~-8 ~-8 ~8 ~8 ~8 minecraft:ice_caves\n"
    "execute as @a at @s if biome ~ ~ ~ minecraft:ice_caves run say in ice_caves\n")
ticks = out / "data/minecraft/tags/function/tick.json"
ticks.parent.mkdir(parents=True, exist_ok=True)
ticks.write_text(json.dumps({"values": ["synced_new_key:fill"]}))
print(out)
