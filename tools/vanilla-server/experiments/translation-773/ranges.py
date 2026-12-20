import copy, json, os, sys

out, which, base_path, data_major, data_minor = sys.argv[1:6]
base = json.load(open(base_path))
base["attributes"] = {}
MUSIC = {"sound": "minecraft:music.game", "min_delay": 12000, "max_delay": 24000}


def m(modifier, argument):
    return {"modifier": modifier, "argument": argument}


CASES = {
    "alpha_over": ("minecraft:visual/sky_light_factor", m("alpha_blend", {"value": 0.5, "alpha": 1.5}), False),
    "alpha_neg_zero": ("minecraft:visual/sky_light_factor", m("alpha_blend", {"value": 0.5, "alpha": -0.0}), False),
    "alpha_zero": ("minecraft:visual/sky_light_factor", m("alpha_blend", {"value": 0.5, "alpha": 0.0}), True),
    "alpha_bare": ("minecraft:visual/sky_light_factor", m("alpha_blend", 0.5), True),
    "gray_brightness_over": ("minecraft:visual/sky_color", m("blend_to_gray", {"brightness": 1.5, "factor": 0.5}), False),
    "gray_factor_neg_zero": ("minecraft:visual/sky_color", m("blend_to_gray", {"brightness": 0.5, "factor": -0.0}), False),
    "gray_one": ("minecraft:visual/sky_color", m("blend_to_gray", {"brightness": 1.0, "factor": 1.0}), True),
    "volume_over": ("minecraft:audio/music_volume", 1.5, False),
    "volume_override_over": ("minecraft:audio/music_volume", m("override", 1.5), False),
    "volume_neg_zero": ("minecraft:audio/music_volume", -0.0, True),
    "volume_add_over": ("minecraft:audio/music_volume", m("add", 0.5), True),
    "volume_min_neg": ("minecraft:audio/music_volume", m("minimum", -3.0), True),
    "volume_unknown_modifier": ("minecraft:audio/music_volume", m("append", 1.0), False),
    "bool_one": ("minecraft:gameplay/water_evaporates", 1, False),
    "bool_and_one": ("minecraft:gameplay/water_evaporates", m("and", 1), False),
    "bool_true": ("minecraft:gameplay/water_evaporates", True, True),
    "rgb_hex8": ("minecraft:visual/fog_color", "#ff112233", False),
    "rgb_list4": ("minecraft:visual/fog_color", [0.1, 0.2, 0.3, 1.0], False),
    "rgb_int": ("minecraft:visual/fog_color", 1193046, True),
    "rgb_add_hex8": ("minecraft:visual/fog_color", m("add", "#ff112233"), False),
    "rgb_blend_list4": ("minecraft:visual/sky_color", m("alpha_blend", [0.1, 0.2, 0.3, 0.5]), True),
    "rgb_blend_hex6": ("minecraft:visual/sky_color", m("alpha_blend", "#112233"), False),
    "rgb_blend_list3": ("minecraft:visual/sky_color", m("alpha_blend", [0.1, 0.2, 0.3]), False),
    "rgb_blend_int": ("minecraft:visual/sky_color", m("alpha_blend", 2130706432), True),
    "rgb_blend_alpha_over": ("minecraft:visual/sky_color", m("alpha_blend", [0.1, 0.2, 0.3, 1.5]), True),
    "music_override_object": ("minecraft:audio/background_music", m("override", {"default": MUSIC}), True),
}

root = os.path.join(out, "ranges773")
os.makedirs(os.path.join(root, "data/spec/dimension_type"), exist_ok=True)
fmt = [int(data_major), int(data_minor)]
json.dump({"pack": {"description": "ranges", "min_format": fmt, "max_format": fmt}},
          open(os.path.join(root, "pack.mcmeta"), "w"))
for name, (attribute, entry, good) in CASES.items():
    if which == "good" and not good:
        continue
    body = copy.deepcopy(base)
    body["attributes"][attribute] = entry
    json.dump(body, open(os.path.join(root, "data/spec/dimension_type", name + ".json"), "w"))
