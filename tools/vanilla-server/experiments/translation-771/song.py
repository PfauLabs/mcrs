"""Writes the frame of an injected registry data packet of jukebox songs.

usage: python3 -I song.py MODE SOUND_KEY

MODE is `key` for a sound as a reference by key, or `direct` for the direct form of a sound event.
The output is one line for the injector of `../translation-776/inject.py`: the marker
`@configuration`, the packet name and the body as hex.
"""
import struct
import sys


def short_string(text):
    data = text.encode()
    return struct.pack(">H", len(data)) + data


def varint(value):
    out = bytearray()
    while True:
        byte = value & 0x7F
        value >>= 7
        if value:
            out.append(byte | 0x80)
        else:
            out.append(byte)
            return bytes(out)


def tag(kind, name, payload):
    return bytes([kind]) + short_string(name) + payload


def main():
    mode, sound = sys.argv[1], sys.argv[2]
    if mode == "key":
        sound_tag = tag(8, "sound_event", short_string(sound))
    else:
        sound_tag = tag(10, "sound_event", tag(8, "sound_id", short_string(sound)) + b"\x00")
    body = b"\x0a" + sound_tag
    body += tag(8, "description", short_string("t"))
    body += tag(5, "length_in_seconds", struct.pack(">f", 10.0))
    body += tag(3, "comparator_output", struct.pack(">i", 1)) + b"\x00"
    registry = b"minecraft:jukebox_song"
    packet = varint(len(registry)) + registry + varint(1)
    entry = b"mcrs:t"
    packet += varint(len(entry)) + entry + b"\x01" + body
    print("@configuration registry_data", packet.hex())


main()
