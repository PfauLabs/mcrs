"""Writes the injected frames of the client runs of docs/spec/translation-770.md.

usage: python3 -I frames.py ROOT CAPTURE_770 CAPTURE_771 OUT_DIR

ROOT is the repository root. CAPTURE_770 is the file `session.cap` of a run of 1.21.5, for the bytes
of a chunk. CAPTURE_771 is that file of a run of 1.21.6, for the body of the overworld.
OUT_DIR gets one file for each client run. Each line is for ../translation-776/inject.py.
"""
import importlib.util
import json
import struct
import sys
from pathlib import Path

root, cap_770, cap_771, out = Path(sys.argv[1]), sys.argv[2], sys.argv[3], Path(sys.argv[4])
spec = importlib.util.spec_from_file_location("d", root / "tools/vanilla-server/experiments/translation-776/decode.py")
d = importlib.util.module_from_spec(spec)
spec.loader.exec_module(d)
tables = root / "assets/mcrs/protocol_translation"
registries = json.load(open(tables / "770/registries.json"))


def index(registry, key):
    return varint(registries["minecraft:" + registry].index("minecraft:" + key))


def varint(value):
    data = bytearray()
    while value > 0x7F:
        data.append(value & 0x7F | 0x80)
        value >>= 7
    return bytes(data + bytes([value]))


def text(value):
    data = value.encode()
    return varint(len(data)) + data


def payload(value):
    if isinstance(value, bool):
        return 1, bytes([value])
    if isinstance(value, int):
        return 3, struct.pack(">i", value)
    if isinstance(value, float):
        return 6, struct.pack(">d", value)
    if isinstance(value, str):
        data = value.encode()
        return 8, struct.pack(">H", len(data)) + data
    if isinstance(value, list):
        items = [payload(item) for item in value]
        return 9, bytes([items[0][0]]) + struct.pack(">i", len(items)) + b"".join(data for _, data in items)
    data = b""
    for name, item in value.items():
        kind, body = payload(item)
        data += bytes([kind]) + payload(name)[1] + body
    return 10, data + b"\0"


def nbt(value):
    kind, body = payload(value)
    return bytes([kind]) + body


def chunk():
    for _, _, _, name, body in d.packets(770, tables / "770/packets.json", cap_770):
        if name == "level_chunk_with_light":
            count, pos = d.varint(body, 8)
            for _ in range(count):
                _, pos = d.varint(body, pos)
                longs, pos = d.varint(body, pos)
                pos += 8 * longs
            size, start = d.varint(body, pos)
            data = body[start : start + size]
            cut = data[: size - 49]
            assert data[size - 49 :] == bytes(49)
            return body[:pos] + varint(len(cut)) + cut + body[start + size :]


def overworld():
    for _, _, _, name, body in d.packets(771, tables / "771/packets.json", cap_771):
        if name == "registry_data" and body[1:].startswith(b"minecraft:dimension_type"):
            pos = 1 + len("minecraft:dimension_type")
            count, pos = d.varint(body, pos)
            for _ in range(count):
                key, pos = d.string(body, pos)
                end = d.nbt(body, pos + 1)[1]
                if key == "minecraft:overworld":
                    assert b"cloud_height" in body[pos:end]
                    return text("minecraft:dimension_type") + b"\1" + text("mcrs:clouds") + body[pos:end]
                pos = end


def slot(item, added):
    patch = varint(len(added)) + b"\0" + b"".join(index("data_component_type", key) + value for key, value in added)
    return b"\0\4" + struct.pack(">h", 36) + b"\1" + index("item", item) + patch


def chat(value):
    return nbt(value) + b"\0"


def hover(item, components):
    return chat({"text": "h", "hover_event": {"action": "show_item", "id": "minecraft:" + item, "count": 1, "components": components}})


def modifier(kind):
    return {"minecraft:attribute_modifiers": [{"type": "minecraft:" + kind, "id": "mcrs:a", "amount": 1.0, "operation": "add_value", "display": {"type": "hidden"}}]}


song = {"sound_event": {"sound_id": "minecraft:music_disc.tears"}, "description": "t", "length_in_seconds": 175.0, "comparator_output": 10}
position = struct.pack(">ddd", 6.5, -58.0, 0.5)
ghast = varint(90001) + bytes(16) + index("entity_type", "ghast") + position + bytes(3) + b"\0" + bytes(6)
harness = b"\6" + b"\0" + text("minecraft:entity.happy_ghast.equip") + b"\0\1" + text("minecraft:red_harness") + b"\0\0\1\1\1\1"
restricted = varint(2) + b"\0\1\1" + b"\x25\0" + text("mcrs") + b"\0"

kept = [
    ("@configuration", "registry_data", overworld()),
    ("@configuration", "registry_data", text("minecraft:jukebox_song") + b"\1" + text("mcrs:tears") + b"\1" + nbt(song)),
    ("c1", "level_chunk_with_light", chunk()),
    ("c2", "commands", restricted),
    ("c3", "add_entity", ghast),
    ("c3", "update_attributes", varint(90001) + b"\1" + index("attribute", "scale") + struct.pack(">d", 0.2375) + b"\0"),
    ("c3", "set_entity_data", varint(90001) + b"\x0f\0\1\xff"),
    ("c4", "container_set_slot", slot("leather_horse_armor", [("equippable", harness), ("dyed_color", struct.pack(">i", 0xB02E26))])),
    ("c5", "system_chat", hover("stone", modifier("armor"))),
    ("c6", "system_chat", hover("stone", {"minecraft:equippable": {"slot": "head", "can_be_sheared": True, "shearing_sound": "minecraft:item.saddle.unequip"}})),
    ("c7", "sound", b"\0" + text("minecraft:music_disc.tears") + b"\0\0" + struct.pack(">iiiffq", 0, -480, 0, 1.0, 1.0, 1)),
    ("c8", "container_set_slot", slot("leather_horse_armor", [("jukebox_playable", b"\0" + text("minecraft:tears"))])),
]
lines = []
for number, (marker, name, body) in enumerate(kept):
    lines.append(f"{marker} {name} {body.hex()}")
    if number + 1 == len(kept) or kept[number + 1][0] != marker:
        if marker[0] == "c":
            lines.append(f"{marker} ping {0x100 + int(marker[1:]):08x}")
(out / "inject-kept.txt").write_text("\n".join(lines) + "\n")

for name, packet, body in [
    ("click-custom", "system_chat", chat({"text": "c", "click_event": {"action": "custom", "id": "mcrs:a"}})),
    ("click-dialog", "system_chat", chat({"text": "c", "click_event": {"action": "show_dialog", "dialog": "minecraft:server_links"}})),
    ("source-ui", "sound", b"\0" + text("minecraft:item.saddle.unequip") + b"\0\x0a" + struct.pack(">iiiffq", 0, -480, 0, 1.0, 1.0, 1)),
    ("hover-item", "system_chat", hover("red_harness", {})),
    ("hover-attribute", "system_chat", hover("stone", modifier("waypoint_transmit_range"))),
]:
    (out / f"inject-{name}.txt").write_text(f"c1 {packet} {body.hex()}\nc1 ping 00000101\n")
(out / "inject-disconnect.txt").write_text(f"@configuration disconnect {nbt({'text': 'The rules need 1.21.6.'}).hex()}\n")
