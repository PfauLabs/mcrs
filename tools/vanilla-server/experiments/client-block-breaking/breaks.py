"""Prints the packets of a dig in a capture of ../translation-776/run.sh.

usage: python3 -I breaks.py PACKETS_JSON CAP

Each line has the time in seconds, the count of serverbound client_tick_end packets before the
packet, the direction, the name and the fields. PACKETS_JSON is
assets/mcrs/protocol_translation/<protocol>/packets.json.
"""
import json
import struct
import sys

SERVERBOUND, PLAY = 0, 4
CAPTURE_HEADER = b"MCRSCAP\x01"


def varint(data, pos):
    value = shift = 0
    while True:
        byte = data[pos]
        pos += 1
        value |= (byte & 0x7F) << shift
        shift += 7
        if byte < 0x80:
            return value, pos


def position(data, pos):
    packed = struct.unpack_from(">q", data, pos)[0]
    x, y = packed >> 38, packed & 0xFFF
    z = (packed >> 12) & 0x3FFFFFF
    z -= (z >> 25) << 26
    y -= (y >> 11) << 12
    return (x, y, z), pos + 8


def player_action(body):
    action, pos = varint(body, 0)
    where, pos = position(body, pos)
    return f"action {action} at {where} face {body[pos]} sequence {varint(body, pos + 1)[0]}"


def block_update(body):
    where, pos = position(body, 0)
    return f"{where} state {varint(body, pos)[0]}"


def block_destruction(body):
    entity, pos = varint(body, 0)
    where, pos = position(body, pos)
    return f"entity {entity} at {where} progress {body[pos]}"


def level_event(body):
    where, pos = position(body, 4)
    return f"type {struct.unpack_from('>i', body)[0]} at {where} data {struct.unpack_from('>i', body, pos)[0]}"


def chat_command(body):
    length, pos = varint(body, 0)
    return body[pos : pos + length].decode()


REPORTS = {
    "player_action": player_action,
    "block_update": block_update,
    "block_destruction": block_destruction,
    "level_event": level_event,
    "block_changed_ack": lambda body: f"sequence {varint(body, 0)[0]}",
    "chat_command": chat_command,
}


def main():
    with open(sys.argv[1]) as file:
        packets = json.load(file)
    names = {
        (direction, number): name.removeprefix("minecraft:")
        for direction, key in ((0, "play/serverbound"), (1, "play/clientbound"))
        for number, name in enumerate(packets[key])
    }
    with open(sys.argv[2], "rb") as file:
        data = file.read()
    if not data.startswith(CAPTURE_HEADER):
        sys.exit(f"{sys.argv[2]} is not a capture")
    pos, tick = len(CAPTURE_HEADER), 0
    while pos < len(data):
        time, direction, state, _, length = struct.unpack_from(">QBBII", data, pos)
        pos += 18
        packet, pos = data[pos : pos + length], pos + length
        if state != PLAY:
            continue
        number, start = varint(packet, 0)
        name = names[direction, number]
        if name == "client_tick_end" and direction == SERVERBOUND:
            tick += 1
        elif name in REPORTS:
            arrow = ">" if direction == SERVERBOUND else "<"
            print(f"{time / 1e6:9.3f} {tick:5} {arrow} {name} {REPORTS[name](packet[start:])}")


main()
