"""Compares the update tags packet of two captures, tag by tag and entry by entry.

usage: python3 -I tags.py PROTOCOL_A REGISTRIES_A PACKETS_A CAP_A PROTOCOL_B REGISTRIES_B PACKETS_B CAP_B

Each tag names its entries by key. The script prints each tag that only one capture has, and for
each other tag the entries that only one capture has. It reads the packet of CONFIGURATION.
"""
import json
import sys

sys.path.insert(0, "../translation-776")
import decode


def synchronized(protocol, packets_json, cap):
    out = {}
    for _, state, direction, name, body in decode.packets(protocol, packets_json, cap):
        if name != "registry_data" or direction != 1 or state != "configuration":
            continue
        registry, pos = decode.string(body, 0)
        count, pos = decode.varint(body, pos)
        keys = []
        for _ in range(count):
            key, pos = decode.string(body, pos)
            keys.append(key)
            present = body[pos]
            pos += 1
            if present:
                _, pos = decode.nbt(body, pos)
        out[registry] = keys
    return out


def tags(protocol, registries_json, packets_json, cap):
    registries = json.load(open(registries_json))
    registries.update(synchronized(protocol, packets_json, cap))
    out = {}
    for _, state, direction, name, body in decode.packets(protocol, packets_json, cap):
        if name != "update_tags" or direction != 1 or state != "configuration":
            continue
        count, pos = decode.varint(body, 0)
        for _ in range(count):
            registry, pos = decode.string(body, pos)
            tag_count, pos = decode.varint(body, pos)
            for _ in range(tag_count):
                tag, pos = decode.string(body, pos)
                size, pos = decode.varint(body, pos)
                ids = []
                for _ in range(size):
                    value, pos = decode.varint(body, pos)
                    ids.append(value)
                names = registries.get(registry)
                out[(registry, tag)] = [
                    names[i] if names and i < len(names) else "#%d" % i for i in ids
                ]
    return out


def main():
    a = tags(int(sys.argv[1]), *sys.argv[2:5])
    b = tags(int(sys.argv[5]), *sys.argv[6:9])
    print(len(a), len(b))
    for key in sorted(set(a) | set(b)):
        if key not in a or key not in b:
            print("ONLY", "B" if key not in a else "A", key)
        elif a[key] != b[key]:
            print(key, "only A", [e for e in a[key] if e not in b[key]], "only B", [e for e in b[key] if e not in a[key]])


main()
