"""Applies the body rules of docs/spec/translation-776.md, TR776-CFG-004, to registry bodies of 26.3.

usage: python3 -I bodies.py IN OUT [--cases]

IN has one line "<registry> <key> <NBT as hex>" for each body, as the report registry-nbt of
decode.py writes it. OUT gets the same lines with each body in the 26.2 form. A registry that the
down hop does not send (TR776-CFG-002) gives no line. Give OUT to the golden registry_bodies of
tools/vanilla-oracle/older-release with RELEASE 26.2: each line must decode.

With --cases, IN also gets copies of some bodies:
  - minecraft:frost_walker_<name>: the field block_state names an entry of
    minecraft:worldgen/block_state_provider by key, or holds the body of that entry, or holds a case
    of PROVIDERS. Each copy must decode.
  - minecraft:frost_walker_extra_field: the effect has a field that no release has. It must decode.
  - minecraft:admire_goat_horn_durability: the instrument has the field durability_damage of 26.3.
    It must decode.
  - minecraft:admire_goat_horn_unknown_sound: the sound event is a key that 26.2 does not have.
    The decode must fail.
  - minecraft:admire_goat_horn_zero_duration: the use duration is 0, as 26.3 allows. The decode
    must fail.
"""
import struct
import sys

DROPPED = {"minecraft:block_transformer", "minecraft:worldgen/block_state_provider", "minecraft:decorated_pot_pattern"}
DARKER = {"iron", "netherite", "copper", "gold", "diamond"}
END, BYTE, INT, STRING, LIST, COMPOUND = 0, 1, 3, 8, 9, 10
def read(data, pos, kind):
    fixed = {1: ">b", 2: ">h", 3: ">i", 4: ">q", 5: ">f", 6: ">d"}
    if kind in fixed:
        return struct.unpack_from(fixed[kind], data, pos)[0], pos + struct.calcsize(fixed[kind])
    if kind in (7, 11, 12):
        count = struct.unpack_from(">i", data, pos)[0]
        size = {7: 1, 11: 4, 12: 8}[kind]
        return data[pos : pos + 4 + count * size], pos + 4 + count * size
    if kind == STRING:
        length = struct.unpack_from(">H", data, pos)[0]
        return data[pos + 2 : pos + 2 + length].decode("utf-8"), pos + 2 + length
    if kind == LIST:
        element, count = data[pos], struct.unpack_from(">i", data, pos + 1)[0]
        pos += 5
        items = []
        for _ in range(count):
            value, pos = read(data, pos, element)
            items.append((element, value))
        return items, pos
    if kind == COMPOUND:
        fields = {}
        while data[pos] != END:
            element = data[pos]
            name, pos = read(data, pos + 1, STRING)
            fields[name], pos = read(data, pos, element)
            fields[name] = (element, fields[name])
        return fields, pos + 1
    raise ValueError(kind)


def write(kind, value):
    fixed = {1: ">b", 2: ">h", 3: ">i", 4: ">q", 5: ">f", 6: ">d"}
    if kind in fixed:
        return struct.pack(fixed[kind], value)
    if kind in (7, 11, 12):
        return value
    if kind == STRING:
        raw = value.encode("utf-8")
        return struct.pack(">H", len(raw)) + raw
    if kind == LIST:
        element = value[0][0] if value else END
        return bytes([element]) + struct.pack(">i", len(value)) + b"".join(write(k, v) for k, v in value)
    if kind == COMPOUND:
        out = b""
        for name, (element, item) in value.items():
            out += bytes([element]) + write(STRING, name) + write(element, item)
        return out + bytes([END])
    raise ValueError(kind)


def text(value):
    return (STRING, value)


def block_state(state):
    kind, value = state
    if kind == STRING:
        return (COMPOUND, {"Name": text(value)})
    out = {"Name": value["id"]}
    if "properties" in value:
        out["Properties"] = value["properties"]
    return (COMPOUND, out)


def condition(node):
    kind, value = node
    if kind == LIST:
        return (LIST, [condition(item) for item in value])
    if kind != COMPOUND:
        return node
    out = {}
    for name, item in value.items():
        if name == "type":
            out["condition"] = item
        elif name in ("terms", "term"):
            out[name] = condition(item)
        elif name == "predicate" and item[0] == COMPOUND and "tags" in item[1]:
            predicate = dict(item[1])
            tags = []
            for tag_kind, tag in predicate["tags"][1]:
                tag = dict(tag)
                tag["id"] = text(tag["id"][1].removeprefix("#"))
                tags.append((tag_kind, tag))
            predicate["tags"] = (LIST, tags)
            out[name] = (COMPOUND, predicate)
        else:
            out[name] = item
    return (COMPOUND, out)


def provider(node):
    kind, value = node
    if kind == COMPOUND and "type" not in value:
        state = node
    else:
        state = text("minecraft:air")
    return (COMPOUND, {"type": text("minecraft:simple_state_provider"), "state": block_state(state)})


def enchantment(node):
    kind, value = node
    if kind == LIST:
        return (LIST, [enchantment(item) for item in value])
    if kind != COMPOUND:
        return node
    out = {}
    for name, item in value.items():
        if name == "requirements":
            out[name] = condition(item)
        elif name == "block_state":
            out[name] = provider(item)
        else:
            out[name] = enchantment(item)
    return (COMPOUND, out)


def biome(body):
    attributes = body.get("attributes")
    if attributes:
        mapped = {}
        for name, item in attributes[1].items():
            if item[0] == COMPOUND and item[1].get("modifier") == text("append"):
                item = item[1]["argument"]
            mapped[name] = item
        body["attributes"] = (COMPOUND, mapped)
    return body


def trim_material(body):
    palette = body.pop("palette_id")[1]
    name = palette.rsplit("/", 1)[-1]
    out = {"asset_name": text(name)}
    out.update(body)
    if name in DARKER:
        out["override_armor_assets"] = (COMPOUND, {"minecraft:" + name: text(name + "_darker")})
    return out


PROVIDERS = {
    "rotated_direction": (COMPOUND, {
        "type": text("minecraft:rotated"),
        "state": (COMPOUND, {"id": text("minecraft:oak_log")}),
        "direction": text("up"),
    }),
    "rotated": (COMPOUND, {"type": text("minecraft:rotated"), "state": text("minecraft:oak_log")}),
    "random_block": (COMPOUND, {"type": text("minecraft:random_block"), "blocks": text("minecraft:stone")}),
}


def copy(body):
    return read(bytes([COMPOUND]) + write(COMPOUND, body), 1, COMPOUND)[0]


def cases(entries):
    bodies = {key: body for registry, key, body in entries}
    frost = copy(bodies["minecraft:frost_walker"])
    effect = frost["effects"][1]["minecraft:location_changed"][1][0][1]["effect"][1]
    providers = list(PROVIDERS.items())
    for registry, key, body in entries:
        if registry == "minecraft:worldgen/block_state_provider":
            name = key.split(":")[1]
            providers += [(name + "_key", text(key)), (name, (COMPOUND, body))]
    for name, value in providers:
        effect["block_state"] = value
        yield ("minecraft:enchantment", "minecraft:frost_walker_" + name, copy(frost))
    frost = copy(bodies["minecraft:frost_walker"])
    frost["effects"][1]["minecraft:location_changed"][1][0][1]["effect"][1]["mcrs_extra"] = (INT, 1)
    yield ("minecraft:enchantment", "minecraft:frost_walker_extra_field", frost)
    horn = copy(bodies["minecraft:admire_goat_horn"])
    horn["durability_damage"] = (INT, 2)
    yield ("minecraft:instrument", "minecraft:admire_goat_horn_durability", horn)
    horn = copy(bodies["minecraft:admire_goat_horn"])
    horn["sound_event"] = text("minecraft:mcrs.no_such_sound")
    yield ("minecraft:instrument", "minecraft:admire_goat_horn_unknown_sound", horn)
    horn = copy(bodies["minecraft:admire_goat_horn"])
    horn["use_duration"] = (5, 0.0)
    yield ("minecraft:instrument", "minecraft:admire_goat_horn_zero_duration", horn)


def main():
    source, target = sys.argv[1:3]
    entries = []
    for line in open(source):
        registry, key, raw = line.split()
        data = bytes.fromhex(raw)
        entries.append((registry, key, read(data, 1, data[0])[0]))
    if "--cases" in sys.argv[3:]:
        entries += list(cases(entries))
    lines = []
    for registry, key, body in entries:
        if registry in DROPPED:
            continue
        if registry == "minecraft:trim_material":
            body = trim_material(body)
        elif registry == "minecraft:worldgen/biome":
            body = biome(body)
        elif registry == "minecraft:enchantment":
            body = enchantment((COMPOUND, body))[1]
        lines.append("%s %s %s\n" % (registry, key, (bytes([COMPOUND]) + write(COMPOUND, body)).hex()))
    open(target, "w").writelines(lines)


if __name__ == "__main__":
    main()
