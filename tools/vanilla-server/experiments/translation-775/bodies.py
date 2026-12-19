import copy
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "translation-776"))
from bodies import COMPOUND, INT, LIST, STRING, read, write

DROPPED = {"minecraft:sulfur_cube_archetype"}
SOUNDS = {
    "minecraft:music.overworld.sulfur_caves": "minecraft:music.overworld.dripstone_caves",
    "minecraft:item.bucket.empty_sulfur_cube": "minecraft:item.bucket.empty_tadpole",
    "minecraft:item.bucket.fill_sulfur_cube": "minecraft:item.bucket.fill_tadpole",
}
DIRECT = {"minecraft:music_disc.bounce"}
NESTED = {"minecraft:vehicle", "minecraft:passenger", "minecraft:targeted_entity"}
ROOTS = {"predicate", "direct_entity", "source_entity", "entity"}


def text(value):
    return (STRING, value)


def sound(node):
    kind, value = node
    if kind != STRING:
        return node
    if value in SOUNDS:
        return text(SOUNDS[value])
    if value in DIRECT:
        return (COMPOUND, {"sound_id": text(value)})
    return node


def entity_predicate(node, order):
    kind, value = node
    if kind != COMPOUND or not value or not all(name in order for name in value):
        return None
    out = {}
    specific = None
    for name, item in value.items():
        if name == "minecraft:entity_type":
            out["type"] = item
        elif name == "minecraft:entity_tags":
            continue
        elif name.startswith("minecraft:type_specific/"):
            if specific is None or order[name] < order[specific[0]]:
                specific = (name, item)
        elif name in NESTED:
            inner = entity_predicate(item, order)
            out[name.removeprefix("minecraft:")] = inner if inner is not None else item
        else:
            out[name.removeprefix("minecraft:")] = item
    if specific is not None:
        name, item = specific
        kind_name = name.removeprefix("minecraft:type_specific/")
        fields = {"type": text("minecraft:" + ("slime" if kind_name == "cube_mob" else kind_name))}
        fields.update(item[1])
        out["type_specific"] = (COMPOUND, fields)
    return (COMPOUND, out)


def walk(node, order, field=None):
    kind, value = node
    if kind == COMPOUND:
        if field in ROOTS:
            rewritten = entity_predicate(node, order)
            if rewritten is not None:
                return rewritten
        return (COMPOUND, {name: walk(item, order, name) for name, item in value.items()})
    if kind == LIST:
        return (LIST, [walk(item, order, field) for item in value])
    if kind == STRING and field in ("sound", "sound_event", "sound_id") or kind == STRING and value in SOUNDS:
        return sound(node)
    return node


def environment(node):
    kind, value = node
    if kind != COMPOUND:
        return node
    if value.get("type") == text("minecraft:difficulty"):
        return (COMPOUND, {"type": text("minecraft:all_of"), "definitions": (LIST, [])})
    out = dict(value)
    if "definitions" in out:
        out["definitions"] = (LIST, [environment(item) for item in out["definitions"][1]])
    return (COMPOUND, out)


def dimension(body):
    kind, value = body["infiniburn"]
    if kind != STRING or not value.startswith("#"):
        body["infiniburn"] = text("#minecraft:infiniburn_overworld")
    return body


def cases(bodies):
    dim = copy.deepcopy(bodies[("minecraft:dimension_type", "minecraft:overworld")])
    dim["infiniburn"] = (LIST, [text("minecraft:fire"), text("minecraft:netherrack")])
    yield ("minecraft:dimension_type", "minecraft:infiniburn_list", dim)
    dim = copy.deepcopy(bodies[("minecraft:dimension_type", "minecraft:overworld")])
    dim["infiniburn"] = text("minecraft:netherrack")
    yield ("minecraft:dimension_type", "minecraft:infiniburn_id", dim)
    yield ("minecraft:test_environment", "minecraft:difficulty_easy", {"type": text("minecraft:difficulty"), "difficulty": text("easy")})
    yield (
        "minecraft:test_environment",
        "minecraft:nested_difficulty",
        {"type": text("minecraft:all_of"), "definitions": (LIST, [(COMPOUND, {"type": text("minecraft:difficulty"), "difficulty": text("hard")})])},
    )
    base = bodies[("minecraft:enchantment", "minecraft:bane_of_arthropods")]
    parts = {
        "tags_and_cube": {
            "minecraft:entity_tags": (COMPOUND, {"any_of": (LIST, [text("a")])}),
            "minecraft:type_specific/cube_mob": (COMPOUND, {"size": (COMPOUND, {"min": (INT, 2)})}),
        },
        "two_specific": {
            "minecraft:type_specific/sheep": (COMPOUND, {"sheared": (1, 1)}),
            "minecraft:type_specific/player": (COMPOUND, {"gamemode": (LIST, [text("creative")])}),
        },
        "nested_vehicle": {
            "minecraft:vehicle": (COMPOUND, {"minecraft:entity_type": text("minecraft:pig"), "minecraft:flags": (COMPOUND, {"is_on_fire": (1, 1)})}),
        },
    }
    for name, predicate in parts.items():
        ench = copy.deepcopy(base)
        ench["effects"][1]["minecraft:damage"][1][0][1]["requirements"][1]["predicate"] = (COMPOUND, predicate)
        yield ("minecraft:enchantment", "minecraft:case_" + name, ench)


def main():
    source, target, registries = sys.argv[1:4]
    order = {key: i for i, key in enumerate(json.load(open(registries))["minecraft:entity_sub_predicate_type"])}
    entries = []
    for line in open(source):
        registry, key, raw = line.split()
        data = bytes.fromhex(raw)
        entries.append((registry, key, read(data, 1, data[0])[0]))
    if "--cases" in sys.argv[4:]:
        entries += list(cases({(r, k): b for r, k, b in entries}))
    lines = []
    raw = "--raw" in sys.argv[4:]
    for registry, key, body in entries:
        if raw:
            lines.append("%s %s %s\n" % (registry, key, (bytes([COMPOUND]) + write(COMPOUND, body)).hex()))
            continue
        if registry in DROPPED:
            continue
        if registry == "minecraft:dimension_type":
            body = dimension(dict(body))
        elif registry == "minecraft:test_environment":
            body = environment((COMPOUND, body))[1]
        body = walk((COMPOUND, body), order)[1]
        lines.append("%s %s %s\n" % (registry, key, (bytes([COMPOUND]) + write(COMPOUND, body)).hex()))
    open(target, "w").writelines(lines)


if __name__ == "__main__":
    main()
