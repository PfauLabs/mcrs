"""Writes the frames of two injected block entity data packets for a decorated pot.

usage: python3 -I pot.py PROTOCOL_DIR X Y Z

PROTOCOL_DIR holds `registries.json`. The frame `ok` holds the item of the music disc 13. The
frame `bad` holds the item of the new music disc. Each line is for the injector of
`../translation-776/inject.py`: the marker, the packet name and the body as hex.
"""
import json
import struct
import sys


def varint(value):
    out = bytearray()
    while True:
        byte = value & 0x7F
        value >>= 7
        out.append(byte | (0x80 if value else 0))
        if not value:
            return bytes(out)


def string(text):
    data = text.encode()
    return struct.pack(">H", len(data)) + data


def nbt(item):
    inner = b"\x03" + string("count") + struct.pack(">i", 1) + b"\x08" + string("id") + string(item) + b"\x00"
    return b"\x0a" + b"\x0a" + string("item") + inner + b"\x00"


def main():
    folder, x, y, z = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
    registries = json.load(open(folder + "/registries.json"))
    entries = registries["minecraft:block_entity_type"]
    keys = entries if isinstance(entries, list) else list(entries.get("entries", entries))
    kind = keys.index("minecraft:decorated_pot")
    position = ((x & 0x3FFFFFF) << 38) | ((z & 0x3FFFFFF) << 12) | (y & 0xFFF)
    for marker, item in (("ok", "minecraft:music_disc_13"), ("bad", "minecraft:music_disc_lava_chicken")):
        body = struct.pack(">Q", position) + varint(kind) + nbt(item)
        print(marker, "block_entity_data", body.hex())


main()
