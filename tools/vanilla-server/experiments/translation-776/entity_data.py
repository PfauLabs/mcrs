"""Compares the serializer of each entity type and index in set_entity_data, for TR776-ENT-002.

usage: python3 -I entity_data.py DECODE_PY ROOT CAP_776 CAP_777 [CAP_776 CAP_777]...

ROOT is the repository root. Each further pair of captures adds its pairs to those of the first. A
value with a form that this script does not read ends the decode of its packet; the values before
it count, and the line "cut" gives the number of such packets.
"""
import importlib.util
import json
import os
import struct
import sys

spec = importlib.util.spec_from_file_location("d", sys.argv[1])
d = importlib.util.module_from_spec(spec)
spec.loader.exec_module(d)
root = sys.argv[2]
OLD, NEW = (int(p) for p in os.environ.get("PROTOCOLS", "776,777").split(","))
FIXED = {0: 1, 3: 4, 8: 1, 9: 12, 10: 8, 39: 12, 40: 16}
VARINT = {1, 12, 14, 15, 18, 19, 20, 35, 36, 37, 38, 42, 43} | set(range(21, 33))


def particle(body, pos, effect):
    kind, pos = d.varint(body, pos)
    return pos + 4 if kind == effect else None


def value(kind, body, pos, effect):
    if kind in FIXED:
        return pos + FIXED[kind]
    if kind == 18:
        for _ in range(3):
            _, pos = d.varint(body, pos)
        return pos
    if kind in VARINT:
        return d.varint(body, pos)[1]
    if kind == 2:
        while body[pos] & 0x80:
            pos += 1
        return pos + 1
    if kind == 4:
        return d.string(body, pos)[1]
    if kind == 5:
        return d.nbt(body, pos)[1]
    if kind == 6:
        return d.nbt(body, pos + 1)[1] if body[pos] else pos + 1
    if kind == 7:
        count, after = d.varint(body, pos)
        if count == 0:
            return after
        _, after = d.varint(body, after)
        added, after = d.varint(body, after)
        removed, after = d.varint(body, after)
        return after if added == 0 and removed == 0 else None
    if kind == 16:
        return particle(body, pos, effect)
    if kind == 17:
        count, pos = d.varint(body, pos)
        for _ in range(count):
            pos = particle(body, pos, effect)
            if pos is None:
                return None
        return pos
    if kind == 11:
        return pos + 9 if body[pos] else pos + 1
    if kind == 13:
        return pos + 17 if body[pos] else pos + 1
    if kind == 33:
        if not body[pos]:
            return pos + 1
        return d.string(body, pos + 1)[1] + 8
    if kind == 34:
        holder, after = d.varint(body, pos)
        if holder:
            return after
    return None


def pairs(protocol, cap):
    registries = json.load(open(f"{root}/assets/mcrs/protocol_translation/{protocol}/registries.json"))
    names = registries.get("entity_type") or registries["minecraft:entity_type"]
    particles = registries.get("particle_type") or registries["minecraft:particle_type"]
    effect = particles.index("minecraft:entity_effect")
    packets_json = f"{root}/assets/mcrs/protocol_translation/{protocol}/packets.json"
    types, out, stats, cuts = {}, {}, {"packets": 0, "cut": 0}, set()
    for _, _, direction, name, body in d.packets(protocol, packets_json, cap):
        if direction != 1:
            continue
        if name == "add_entity":
            entity, pos = d.varint(body, 0)
            types[entity] = names[d.varint(body, pos + 16)[0]]
        elif name == "set_entity_data":
            entity, pos = d.varint(body, 0)
            if entity not in types:
                continue
            stats["packets"] += 1
            while pos < len(body) and body[pos] != 0xFF:
                index = body[pos]
                kind, pos = d.varint(body, pos + 1)
                out[(types[entity], index)] = kind
                pos = value(kind, body, pos, effect)
                if pos is None:
                    stats["cut"] += 1
                    cuts.add((types[entity], index, kind))
                    break
            else:
                if pos != len(body) - 1:
                    stats["cut"] += 1
                    cuts.add((types[entity], "end"))
    print("protocol", protocol, "set_entity_data", stats["packets"], "cut", stats["cut"], sorted(cuts, key=str))
    return out


old, new = {}, {}
for cap_old, cap_new in zip(sys.argv[3::2], sys.argv[4::2]):
    old.update(pairs(OLD, cap_old))
    new.update(pairs(NEW, cap_new))
both = sorted(set(old) & set(new))
differ = [(k, old[k], new[k]) for k in both if old[k] != new[k]]
print("pairs", OLD, len(old), NEW, len(new), "both", len(both), "types", len({k[0] for k in both}))
print("serializers", OLD, sorted(set(old.values())), NEW, sorted(set(new.values())))
print("only", OLD, sorted((k, v) for k, v in old.items() if k not in new))
print("only", NEW, sorted((k, v) for k, v in new.items() if k not in old))
print("differ", differ)
