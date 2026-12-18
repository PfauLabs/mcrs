import json, math, sys
A = {json.loads(l)['registry']: dict(json.loads(l)['entries']) for l in open(sys.argv[1])}
B = {json.loads(l)['registry']: dict(json.loads(l)['entries']) for l in open(sys.argv[2])}
DEF = {"minecraft:gameplay/water_evaporates": 0, "minecraft:gameplay/respawn_anchor_works": 0,
       "minecraft:gameplay/piglins_zombify": 1, "minecraft:gameplay/can_start_raid": 1,
       "minecraft:visual/water_fog_color": "#050533", "minecraft:audio/music_volume": 1.0}
def col(v):
    if isinstance(v, str): return int(v[1:], 16) & 0xFFFFFF
    return v & 0xFFFFFF if v is not None else None
def dim(body):
    a = body.get("attributes", {}); g = lambda k: a.get(k, DEF.get(k))
    out = {k: body[k] for k in ("has_skylight", "has_ceiling", "coordinate_scale", "min_y", "height", "logical_height",
                                 "infiniburn", "ambient_light", "monster_spawn_light_level", "monster_spawn_block_light_limit")}
    if body.get("has_fixed_time"): out["fixed_time"] = 6000
    out["ultrawarm"] = g("minecraft:gameplay/water_evaporates")
    sky = body.get("skybox", "overworld")
    out["natural"] = 1 if sky == "overworld" else 0
    out["bed_works"] = 1
    out["respawn_anchor_works"] = g("minecraft:gameplay/respawn_anchor_works")
    out["piglin_safe"] = 1 - g("minecraft:gameplay/piglins_zombify")
    out["has_raids"] = g("minecraft:gameplay/can_start_raid")
    out["effects"] = "minecraft:the_end" if sky == "end" else "minecraft:the_nether" if sky == "none" and body.get("cardinal_light") == "nether" else "minecraft:overworld"
    if sky == "overworld" and "minecraft:visual/cloud_height" in a: out["cloud_height"] = math.floor(a["minecraft:visual/cloud_height"])
    return out
NETHER = {"nether_wastes", "soul_sand_valley", "crimson_forest", "warped_forest", "basalt_deltas"}
END = {"the_end", "end_highlands", "end_midlands", "small_end_islands", "end_barrens"}
def biome(key, body):
    d = A["minecraft:dimension_type"]["minecraft:" + ("the_nether" if key[10:] in NETHER else "the_end" if key[10:] in END else "overworld")]
    da, ba = d.get("attributes", {}), body.get("attributes", {})
    g = lambda k: ba.get(k, da.get(k, DEF.get(k)))
    e = dict(body["effects"]); out = {k: body[k] for k in body if k not in ("effects", "attributes")}
    e = {k: col(v) if k.endswith("color") else v for k, v in e.items()}
    fog = col(g("minecraft:visual/fog_color"))
    if d.get("skybox") == "end" and fog is not None:
        fog = sum(min(255, round(((fog >> s) & 255) / 0.15)) << s for s in (16, 8, 0))
    for k, a in (("fog_color", fog), ("sky_color", col(g("minecraft:visual/sky_color"))), ("water_fog_color", col(g("minecraft:visual/water_fog_color")))):
        if a is not None: e[k] = a
    p = g("minecraft:visual/ambient_particles")
    if p: e["particle"] = {"options": p[0]["particle"], "probability": p[0]["probability"]}
    s = g("minecraft:audio/ambient_sounds") or {}
    if "loop" in s: e["ambient_sound"] = s["loop"]
    if "mood" in s: e["mood_sound"] = s["mood"]
    if "additions" in s:
        ad = s["additions"]; e["additions_sound"] = ad[0] if isinstance(ad, list) else ad
    m = (g("minecraft:audio/background_music") or {}).get("default")
    if m: e["music"] = [{"data": dict({"replace_current_music": 0}, **m), "weight": 1}]
    e["music_volume"] = g("minecraft:audio/music_volume")
    out["effects"] = e
    return out
def diff(a, b, path=""):
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b)): yield from diff(a.get(k), b.get(k), path + "/" + k)
    elif a != b and not (isinstance(a, float) and isinstance(b, float) and abs(a - b) < 1e-6):
        yield path, a, b
from collections import Counter
c = Counter()
for k, v in A["minecraft:dimension_type"].items():
    for p, a, b in diff(dim(v), B["minecraft:dimension_type"][k]): print("dim", k, p, "hop", a, "773", b)
for k, v in A["minecraft:worldgen/biome"].items():
    for p, a, b in diff(biome(k, v), B["minecraft:worldgen/biome"][k]):
        c[(p, json.dumps(a), json.dumps(b))] += 1
        if "-v" in sys.argv: print("biome", k, p, a, b)
for (p, a, b), n in sorted(c.items()): print("biome x%d" % n, p, "hop", a, "773", b)
