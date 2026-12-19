"""Reads a capture of bot.py and prints the facts that docs/spec/translation-776.md cites.

usage: python3 -I decode.py PROTOCOL PACKETS_JSON SESSION_CAP REPORT

REPORT is one of:
  list        each packet with its time, state, direction, name and the start of its body
  registries  each registry data packet: the registry, the keys in order, and each body as JSON
  registry-nbt  one line for each body: the registry, the key and the NBT as hex, the input of the
              golden registry_bodies of tools/vanilla-oracle/older-release
  packs       the known packs of the server
  tags        the registry names of the update tags packet
  block-tags  each block tag of the update tags packet of CONFIGURATION, with the keys of its blocks
  commands    each argument node of the command tree: name, parser and properties as hex
  chunks      for each chunk packet: the bit count of each section, and the light masks as hex
  entities    each add_entity and set_entity_data packet with its body as hex
  advancements  each advancement display: the bytes after the background
"""
import json
import struct
import sys

STATES = {0: "handshake", 2: "login", 3: "configuration", 4: "play"}


def varint(data, pos):
    value = shift = 0
    while True:
        byte = data[pos]
        pos += 1
        value |= (byte & 0x7F) << shift
        shift += 7
        if byte < 0x80:
            if value >= 1 << 31:
                value -= 1 << 32
            return value, pos


def string(data, pos):
    length, pos = varint(data, pos)
    return data[pos : pos + length].decode("utf-8"), pos + length


def nbt_payload(data, pos, kind):
    if kind == 1:
        return struct.unpack_from(">b", data, pos)[0], pos + 1
    if kind == 2:
        return struct.unpack_from(">h", data, pos)[0], pos + 2
    if kind == 3:
        return struct.unpack_from(">i", data, pos)[0], pos + 4
    if kind == 4:
        return struct.unpack_from(">q", data, pos)[0], pos + 8
    if kind == 5:
        return struct.unpack_from(">f", data, pos)[0], pos + 4
    if kind == 6:
        return struct.unpack_from(">d", data, pos)[0], pos + 8
    if kind in (7, 11, 12):
        count = struct.unpack_from(">i", data, pos)[0]
        size = {7: 1, 11: 4, 12: 8}[kind]
        fmt = {7: "b", 11: "i", 12: "q"}[kind]
        pos += 4
        return list(struct.unpack_from(">%d%s" % (count, fmt), data, pos)), pos + count * size
    if kind == 8:
        length = struct.unpack_from(">H", data, pos)[0]
        pos += 2
        return data[pos : pos + length].decode("utf-8", "replace"), pos + length
    if kind == 9:
        element, count = data[pos], struct.unpack_from(">i", data, pos + 1)[0]
        pos += 5
        out = []
        for _ in range(count):
            value, pos = nbt_payload(data, pos, element)
            out.append(value)
        return out, pos
    if kind == 10:
        out = {}
        while True:
            element = data[pos]
            pos += 1
            if element == 0:
                return out, pos
            name, pos = nbt_payload(data, pos, 8)
            out[name], pos = nbt_payload(data, pos, element)
    raise ValueError("nbt type %d" % kind)


def nbt(data, pos):
    if data[pos] == 0:
        return None, pos + 1
    return nbt_payload(data, pos + 1, data[pos])


def packets(protocol, packets_json, cap):
    table = json.load(open(packets_json))
    data = open(cap, "rb").read()
    pos = 8
    start = None
    while pos < len(data):
        time, direction, state, _, length = struct.unpack_from(">QBBII", data, pos)
        pos += 18
        body = data[pos : pos + length]
        pos += length
        start = time if start is None else start
        pid, at = varint(body, 0)
        key = "%s/%s" % (STATES[state], "clientbound" if direction else "serverbound")
        name = table[key][pid][len("minecraft:") :] if key in table and pid < len(table[key]) else "?%d" % pid
        yield (time - start) / 1e6, STATES[state], direction, name, body[at:]


def report_list(rows):
    for time, state, direction, name, body in rows:
        print("%8.3f %s %s %s %d %s" % (time, state, "C" if direction else "S", name, len(body), body[:48].hex()))


def report_registries(rows, raw):
    for _, state, direction, name, body in rows:
        if state == "configuration" and name == "registry_data":
            registry, pos = string(body, 0)
            count, pos = varint(body, pos)
            entries = []
            for _ in range(count):
                key, pos = string(body, pos)
                present = body[pos]
                pos += 1
                value = None
                if present:
                    start = pos
                    value, pos = nbt(body, pos)
                    if raw:
                        print(registry, key, body[start:pos].hex())
                entries.append([key, value])
            if not raw:
                print(json.dumps({"registry": registry, "entries": entries}, sort_keys=True))


def report_packs(rows):
    for _, state, direction, name, body in rows:
        if state == "configuration" and name == "select_known_packs" and direction:
            count, pos = varint(body, 0)
            for _ in range(count):
                parts = []
                for _ in range(3):
                    text, pos = string(body, pos)
                    parts.append(text)
                print(" ".join(parts))


def report_tags(rows):
    for _, state, direction, name, body in rows:
        if name == "update_tags":
            count, pos = varint(body, 0)
            for _ in range(count):
                registry, pos = string(body, pos)
                tags, pos = varint(body, pos)
                for _ in range(tags):
                    _, pos = string(body, pos)
                    ids, pos = varint(body, pos)
                    for _ in range(ids):
                        _, pos = varint(body, pos)
                print(state, registry, tags)


def report_block_tags(rows, blocks):
    for _, state, direction, name, body in rows:
        if name == "update_tags" and state == "configuration":
            count, pos = varint(body, 0)
            for _ in range(count):
                registry, pos = string(body, pos)
                tags, pos = varint(body, pos)
                for _ in range(tags):
                    tag, pos = string(body, pos)
                    ids, pos = varint(body, pos)
                    entries = []
                    for _ in range(ids):
                        entry, pos = varint(body, pos)
                        entries.append(entry)
                    if registry == "minecraft:block":
                        print(tag, " ".join(blocks[entry] for entry in entries))


def parser_properties(parser, body, pos):
    if parser in ("brigadier:float", "brigadier:double", "brigadier:integer", "brigadier:long"):
        flags = body[pos]
        size = {"brigadier:float": 4, "brigadier:double": 8, "brigadier:integer": 4, "brigadier:long": 8}[parser]
        return pos + 1 + size * ((flags & 1) + ((flags >> 1) & 1))
    if parser in ("brigadier:string", "minecraft:time"):
        return varint(body, pos)[1] if parser == "brigadier:string" else pos + 4
    if parser in ("minecraft:entity", "minecraft:score_holder"):
        return pos + 1
    if parser in ("minecraft:resource_or_tag", "minecraft:resource_or_tag_key", "minecraft:resource",
                  "minecraft:resource_key", "minecraft:resource_selector"):
        return string(body, pos)[1]
    return pos


def report_commands(rows, argument_types):
    for _, state, direction, name, body in rows:
        if name != "commands":
            continue
        count, pos = varint(body, 0)
        for _ in range(count):
            flags = body[pos]
            pos += 1
            children, pos = varint(body, pos)
            for _ in range(children):
                _, pos = varint(body, pos)
            if flags & 8:
                _, pos = varint(body, pos)
            kind = flags & 3
            if kind in (1, 2):
                node, pos = string(body, pos)
            if kind == 2:
                pid, pos = varint(body, pos)
                parser = argument_types[pid]
                end = parser_properties(parser, body, pos)
                print("%s %s %s" % (node, parser, body[pos:end].hex()))
                pos = end
            if flags & 0x10:
                _, pos = string(body, pos)


def bitset(body, pos, longs):
    count, pos = varint(body, pos)
    size = 8 if longs else 1
    return body[pos : pos + count * size].hex(), count, pos + count * size


def report_chunks(rows, longs, header):
    for _, state, direction, name, body in rows:
        if name != "level_chunk_with_light":
            continue
        x, z = struct.unpack_from(">ii", body, 0)
        pos = 8
        heightmaps, pos = varint(body, pos)
        for _ in range(heightmaps):
            _, pos = varint(body, pos)
            length, pos = varint(body, pos)
            pos += 8 * length
        size, pos = varint(body, pos)
        sections = body[pos : pos + size]
        pos += size
        bits = []
        at = 0
        while at < len(sections):
            at += header
            for container in (0, 1):
                width = sections[at]
                at += 1
                if width == 0:
                    _, at = varint(sections, at)
                elif (container == 0 and width <= 8) or (container == 1 and width <= 3):
                    entries, at = varint(sections, at)
                    for _ in range(entries):
                        _, at = varint(sections, at)
                per_long = 64 // width if width else 0
                count = 4096 if container == 0 else 64
                at += 8 * (-(-count // per_long) if width else 0)
                if container == 0:
                    bits.append(width)
        entities, pos = varint(body, pos)
        pots = []
        for _ in range(entities):
            pos += 3
            kind, pos = varint(body, pos)
            value, pos = nbt(body, pos)
            pots.append((kind, value))
        masks = []
        for _ in range(4):
            mask_hex, count, pos = bitset(body, pos, longs)
            masks.append("%d:%s" % (count, mask_hex))
        print("chunk %d %d bits %s masks %s" % (x, z, ",".join(map(str, bits)), " ".join(masks)))
        for kind, value in pots:
            if value:
                print("  block entity %d %s" % (kind, json.dumps(value, sort_keys=True)))


def report_entities(rows):
    for time, state, direction, name, body in rows:
        if name in ("add_entity", "set_entity_data", "add_transient_block", "level_event", "sound", "explode",
                    "level_particles", "entity_event", "animate", "swing_animation", "block_update",
                    "teleport_entity", "entity_position_sync"):
            print("%8.3f %s %s" % (time, name, body.hex()))


def report_advancements(rows):
    for _, state, direction, name, body in rows:
        if name == "update_advancements":
            print(body.hex())


def report_body(rows, wanted):
    for time, state, direction, name, body in rows:
        if name == wanted:
            print("%8.3f %d %s" % (time, len(body), body.hex()))


def main():
    protocol, packets_json, cap, report = sys.argv[1:5]
    rows = list(packets(int(protocol), packets_json, cap))
    if report == "list":
        report_list(rows)
    elif report in ("registries", "registry-nbt"):
        report_registries(rows, report == "registry-nbt")
    elif report == "packs":
        report_packs(rows)
    elif report == "tags":
        report_tags(rows)
    elif report == "block-tags":
        registries = json.load(open(packets_json.replace("packets.json", "registries.json")))
        report_block_tags(rows, registries["minecraft:block"])
    elif report == "commands":
        registries = json.load(open(packets_json.replace("packets.json", "registries.json")))
        report_commands(rows, argument_types(registries))
    elif report == "chunks":
        report_chunks(rows, int(protocol) < 777, 2 if int(protocol) <= 774 else 4)
    elif report == "entities":
        report_entities(rows)
    elif report == "advancements":
        report_advancements(rows)
    elif report == "body":
        report_body(rows, sys.argv[5])


def argument_types(registries):
    entry = registries["minecraft:command_argument_type"]
    if isinstance(entry, dict) and "entries" in entry:
        entry = entry["entries"]
    if isinstance(entry, dict):
        return {value["protocol_id"] if isinstance(value, dict) else value: key for key, value in entry.items()}
    return dict(enumerate(entry))


if __name__ == "__main__":
    main()
