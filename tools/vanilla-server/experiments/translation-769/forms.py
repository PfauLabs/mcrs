"""Writes the frames of the client injection for 1.21.4: a wolf variant, texts and an orb.

usage: python3 -I forms.py LAST > inject-LAST.txt

LAST names the last text, which closes the session: `page` is a page number that is not a String,
and `type` is a component type that 1.21.4 does not have.
Each line is a marker, a packet name and the body as hex, for `../translation-772/inject-log.py`.
"""
import struct
import sys


def varint(value):
    out = bytearray()
    while value > 0x7F:
        out.append(value & 0x7F | 0x80)
        value >>= 7
    return bytes(out + bytes([value]))


def short(text):
    return struct.pack(">H", len(text)) + text.encode()


def nbt(value):
    if isinstance(value, str):
        return 8, short(value)
    if isinstance(value, int):
        return 3, struct.pack(">i", value)
    if isinstance(value, list):
        return 9, b"\x00" + struct.pack(">i", 0)
    out = b""
    for key, item in value.items():
        kind, body = nbt(item)
        out += bytes([kind]) + short(key) + body
    return 10, out + b"\x00"


def network(value):
    kind, body = nbt(value)
    return bytes([kind]) + body


def string(text):
    return varint(len(text)) + text.encode()


def line(marker, name, body):
    print(marker, name, body.hex())


def chat(marker, text):
    line(marker, "system_chat", network(text) + b"\x00")


def ping(marker, number):
    line(marker, "ping", struct.pack(">i", number))


def variant(key, body):
    return string(key) + b"\x01" + network(body)


wolf = {"wild_texture": "mcrs:a", "tame_texture": "mcrs:b", "angry_texture": "mcrs:c", "biomes": []}
line("@configuration", "registry_data", string("minecraft:wolf_variant") + varint(1) + variant("mcrs:t", wolf))
chat("c1", {"text": "a", "hoverEvent": {"action": "show_text", "contents": "b"},
            "clickEvent": {"action": "change_page", "value": "2"}})
ping("c1", 1)
chat("c2", {"text": "a", "hover_event": {"action": "show_text", "value": "b"},
            "click_event": {"action": "run_command", "command": "say a"}})
ping("c2", 2)
line("c3", "add_experience_orb", varint(9000) + struct.pack(">dddh", 0.5, -59.0, 2.5, 37))
ping("c3", 3)
chat("c4", {"text": "a", "hoverEvent": {"action": "show_item", "contents": {
    "id": "minecraft:stone", "count": 1, "components": {"minecraft:unbreakable": {"show_in_tooltip": 1}}}}})
ping("c4", 4)
if sys.argv[1] == "page":
    chat("c5", {"text": "a", "clickEvent": {"action": "change_page", "value": 2}})
else:
    chat("c5", {"text": "a", "hoverEvent": {"action": "show_item", "contents": {
        "id": "minecraft:stone", "count": 1, "components": {"minecraft:tooltip_display": {}}}}})
ping("c5", 5)
