"""Compares the entity data of the captures of 1.21.5 and 1.21.6, by entity type and index.

usage: python3 -I ents.py ROOT CAP_770 CAP_771 [CAP_770 CAP_771]...

ROOT is the repository root. The script prints the serializer ids and the first values of each pair
of an entity type and an index that differs between the two versions or that only one has. A value
of an item stack with a patch ends the decode of its packet.
"""
import collections
import importlib.util
import json
import sys

root = sys.argv[1]
spec = importlib.util.spec_from_file_location("d", f"{root}/tools/vanilla-server/experiments/translation-776/decode.py")
d = importlib.util.module_from_spec(spec)
spec.loader.exec_module(d)
KINDS = ["byte", "varint", "varlong", "float", "string", "nbt", "optnbt", "item", "bool", "rot", "pos", "optpos",
         "varint", "optuuid", "varint", "varint", "nbt", "particle", "particles", "villager"] + ["varint"] * 9 + [
         "optgpos"] + ["varint"] * 3 + ["vec3", "quat"]
SIZE = {"byte": 1, "bool": 1, "float": 4, "rot": 12, "vec3": 12, "quat": 16, "pos": 8}


def table(protocol, name):
    return json.load(open(f"{root}/assets/mcrs/protocol_translation/{protocol}/registries.json"))["minecraft:" + name]


def particle(body, pos, names):
    kind, pos = d.varint(body, pos)
    key = names[kind][len("minecraft:"):]
    if key in ("block", "block_marker", "falling_dust", "dust_pillar", "block_crumble", "shriek"):
        return d.varint(body, pos)[1]
    if key in ("item", "vibration", "trail"):
        return None
    return pos + {"entity_effect": 4, "tinted_leaves": 4, "dust": 8, "dust_color_transition": 12, "sculk_charge": 4}.get(key, 0)


def value(kind, body, pos, names):
    if kind in SIZE:
        return pos + SIZE[kind]
    if kind == "varint":
        return d.varint(body, pos)[1]
    if kind == "varlong":
        while body[pos] & 0x80:
            pos += 1
        return pos + 1
    if kind == "string":
        return d.string(body, pos)[1]
    if kind == "nbt":
        return d.nbt(body, pos)[1]
    if kind == "optnbt":
        return d.nbt(body, pos + 1)[1] if body[pos] else pos + 1
    if kind in ("optpos", "optuuid"):
        return pos + 1 + (body[pos] and {"optpos": 8, "optuuid": 16}[kind])
    if kind == "optgpos":
        return d.string(body, pos + 1)[1] + 8 if body[pos] else pos + 1
    if kind == "villager":
        for _ in range(3):
            _, pos = d.varint(body, pos)
        return pos
    if kind == "particle":
        return particle(body, pos, names)
    if kind == "particles":
        count, pos = d.varint(body, pos)
        for _ in range(count):
            pos = particle(body, pos, names)
            if pos is None:
                return None
        return pos
    if kind == "item":
        count, pos = d.varint(body, pos)
        if count == 0:
            return pos
        _, pos = d.varint(body, pos)
        added, pos = d.varint(body, pos)
        removed, pos = d.varint(body, pos)
        return pos if added == removed == 0 else None


def pairs(protocol, cap, out, cut):
    types, names, particles = {}, table(protocol, "entity_type"), table(protocol, "particle_type")
    packets = f"{root}/assets/mcrs/protocol_translation/{protocol}/packets.json"
    for _, _, _, name, body in d.packets(protocol, packets, cap):
        if name == "add_entity":
            entity, pos = d.varint(body, 0)
            types[entity] = names[d.varint(body, pos + 16)[0]]
        elif name == "set_entity_data":
            entity, pos = d.varint(body, 0)
            kind = types.get(entity, "minecraft:player")
            while body[pos] != 0xFF:
                index = body[pos]
                serializer, pos = d.varint(body, pos + 1)
                end = value(KINDS[serializer], body, pos, particles)
                out[kind, index].setdefault(serializer, []).append(body[pos:end].hex()[:40])
                if end is None:
                    cut.add((kind, index))
                    break
                pos = end


sides = []
for offset, protocol in ((0, 770), (1, 771)):
    out, cut = collections.defaultdict(dict), set()
    for cap in sys.argv[2 + offset :: 2]:
        pairs(protocol, cap, out, cut)
    print(protocol, "pairs", len(out), "types", len({k[0] for k in out}), "cut at", sorted(cut))
    sides.append(out)
for key in sorted(set(sides[0]) | set(sides[1])):
    a, b = ({s: sorted(set(v))[:4] for s, v in side.get(key, {}).items()} for side in sides)
    if set(a) != set(b):
        print(key, "770", a, "771", b)
print("serializers of both", sorted({s for v in sides[0].values() for s in v} & {s for v in sides[1].values() for s in v}))
