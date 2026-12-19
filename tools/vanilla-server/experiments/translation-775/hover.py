import struct
import sys


def string(value):
    data = value.encode()
    return struct.pack(">H", len(data)) + data


def tag(kind, name, payload):
    return bytes([kind]) + string(name) + payload


def compound(entries):
    return b"".join(entries) + b"\x00"


def item(key, component):
    fields = [tag(8, "action", string("show_item")), tag(8, "id", string(key))]
    if component:
        fields.append(tag(10, "components", compound([tag(10, component, compound([]))])))
    return fields


def entity(key):
    uuid = struct.pack(">iiiii", 4, 1, 2, 3, 4)
    return [tag(8, "action", string("show_entity")), tag(8, "id", string(key)), tag(11, "uuid", uuid)]


def main():
    for arg in sys.argv[1:]:
        marker, kind, key, *component = arg.split(",")
        hover = item(key, component[0] if component else None) if kind == "item" else entity(key)
        text = b"\x0a" + compound([tag(8, "text", string("h")), tag(10, "hover_event", compound(hover))])
        print(marker, "system_chat", (text + b"\x00").hex())


if __name__ == "__main__":
    main()
