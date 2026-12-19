import struct
import sys

STONE = 1
TYPES = {"intangible_projectile": 19, "map_decorations": 38, "debug_stick_state": 48, "recipes": 57, "lock": 69, "container_loot": 70}


def string(value):
    data = value.encode()
    return struct.pack(">H", len(data)) + data


def tag(kind, name, payload):
    return bytes([kind]) + string(name) + payload


def compound(entries):
    return b"".join(entries) + b"\x00"


def strings(values):
    return b"\x08" + struct.pack(">i", len(values)) + b"".join(string(v) for v in values)


def decoration(key):
    return compound([
        tag(8, "type", string(key)),
        tag(6, "x", struct.pack(">d", 0.0)),
        tag(6, "z", struct.pack(">d", 0.0)),
        tag(5, "rotation", struct.pack(">f", 0.0)),
    ])


def value(kind, arg):
    if kind == "intangible_projectile":
        return b"\x0a" + compound([])
    if kind == "map_decorations":
        return b"\x0a" + compound([tag(10, "a", decoration(arg))])
    if kind == "debug_stick_state":
        block, prop = arg.split("=")
        return b"\x0a" + compound([tag(8, block, string(prop))])
    if kind == "recipes":
        return b"\x09" + strings([arg])
    if kind == "lock":
        return b"\x0a" + compound([tag(8, "items", string(arg))])
    if kind == "lock_list":
        keys = arg.split("/")
        return b"\x0a" + compound([tag(9, "items", strings(keys))])
    if kind == "lock_components":
        return b"\x0a" + compound([tag(10, "components", compound([tag(10, arg, compound([]))]))])
    if kind == "container_loot":
        return b"\x0a" + compound([tag(8, "loot_table", string(arg))])
    raise SystemExit("unknown kind " + kind)


def slot(kind, arg):
    type_id = TYPES["lock" if kind.startswith("lock_") else kind]
    return bytes([0, 4]) + struct.pack(">h", 36) + bytes([1, STONE, 1, 0, type_id]) + value(kind, arg)


def entity(uuid):
    if uuid.startswith("ints:"):
        ints = [int(v) for v in uuid[5:].split("/")]
        payload = tag(11, "uuid", struct.pack(">i", len(ints)) + b"".join(struct.pack(">i", v) for v in ints))
    elif uuid.startswith("list:"):
        ints = [int(v) for v in uuid[5:].split("/")]
        payload = tag(9, "uuid", b"\x03" + struct.pack(">i", len(ints)) + b"".join(struct.pack(">i", v) for v in ints))
    else:
        payload = tag(8, "uuid", string(uuid))
    hover = compound([tag(8, "action", string("show_entity")), tag(8, "id", string("minecraft:pig")), payload])
    return b"\x0a" + compound([tag(8, "text", string("h")), tag(10, "hover_event", hover)]) + b"\x00"


def main():
    for arg in sys.argv[1:]:
        marker, kind, rest = arg.split(",", 2)
        if kind == "ping":
            print(marker, "ping", "000001%02x" % int(rest))
        elif kind == "show_entity":
            print(marker, "system_chat", entity(rest).hex())
        else:
            print(marker, "container_set_slot", slot(kind, rest).hex())


if __name__ == "__main__":
    main()
