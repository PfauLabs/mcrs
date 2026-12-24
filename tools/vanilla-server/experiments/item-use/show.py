"""Prints the packets of each case of a capture.

usage: python3 -I show.py bot|client PACKETS_JSON REGISTRIES_JSON SESSION_CAP [OBSERVER_CAP]

"bot" prints the packets of the bot and the server, and the entity data entry 8 that the observer gets.
"client" prints the packets of the use key with the client tick, counted from the first of the case.
"""
import json
import re
import struct
import sys

HANDS = ("main", "off")


def varint(data, at):
    value = shift = 0
    while True:
        byte = data[at]
        at += 1
        value |= (byte & 0x7F) << shift
        shift += 7
        if byte < 0x80:
            return value - (1 << 32) if value & 0x80000000 else value, at


def packets(path, names):
    data = open(path, "rb").read()
    at = 8
    while at < len(data):
        _, clientbound, state, _, size = struct.unpack_from(">QBBII", data, at)
        at += 18
        body = data[at:at + size]
        at += size
        if state == 4:
            number, start = varint(body, 0)
            side = "clientbound" if clientbound else "serverbound"
            yield clientbound, names["play/" + side][number][10:], body[start:]


def case(name, body):
    if name in ("disguised_chat", "chat"):
        found = re.search(rb"CASE ([ -~]+)", body)
        return found and found.group(1).decode()
    return None


def text(name, body, types):
    if name in ("open_screen", "container_close", "disconnect"):
        return name
    if name == "set_carried_item":
        return f"set_carried_item {body[1]}"
    if name not in ("use_item", "use_item_on", "interact", "player_action", "block_changed_ack", "set_passengers", "add_entity"):
        return None
    first, at = varint(body, 0)
    if name == "use_item":
        return f"use_item {HANDS[first]} sequence {varint(body, at)[0]}"
    if name == "use_item_on":
        return f"use_item_on {HANDS[first]} sequence {varint(body, at + 23)[0]}"
    if name == "interact":
        return f"interact {HANDS[varint(body, at)[0]]}"
    if name == "set_passengers":
        return f"set_passengers {varint(body, at)[0]}"
    if name == "add_entity":
        return f"add_entity {types[varint(body, at + 16)[0]]}"
    return f"{name} {first}"


def flags(body):
    _, at = varint(body, 0)
    if body[at] == 0 and body[at + 1] == 0:
        at += 3
    return f"entry 8 is {body[at + 2]}" if body[at] == 8 and body[at + 1] == 0 else None


def bot(names, types, session, observer):
    cases = []
    for clientbound, name, body in packets(session, names):
        if found := case(name, body):
            cases.append([found.removesuffix("Server"), [], []])
        elif cases and (line := text(name, body, types)):
            cases[-1][1].append(("<- " if clientbound else "-> ") + line)
    seen = -1
    player = None
    for _, name, body in packets(observer, names):
        if case(name, body):
            seen += 1
        elif name == "add_entity" and types[varint(body, varint(body, 0)[1] + 16)[0]] == "player":
            player = varint(body, 0)[0]
        elif name == "set_entity_data" and seen >= 0 and varint(body, 0)[0] == player:
            if line := flags(body):
                cases[seen][2].append("observer: " + line)
    for name, sent, viewed in cases:
        print("\n".join([name, *("  " + line for line in sent + viewed), ""]))


def client(names, types, session):
    tick = 0
    start = None
    clicks = {}
    for clientbound, name, body in packets(session, names):
        if clientbound:
            continue
        if found := case(name, body):
            print("\n".join(f"  tick {at}: {', '.join(lines)}" for at, lines in clicks.items()) or "")
            print("\n" + found)
            start, clicks = None, {}
        elif name == "client_tick_end":
            tick += 1
        elif name in ("use_item", "use_item_on", "interact", "player_action"):
            start = tick if start is None else start
            clicks.setdefault(tick - start, []).append(text(name, body, types))
    print("\n".join(f"  tick {at}: {', '.join(lines)}" for at, lines in clicks.items()))


def main():
    mode, names, registries, session, *observer = sys.argv[1:]
    names = json.load(open(names))
    entries = json.load(open(registries))["minecraft:entity_type"]["entries"]
    types = {entry["protocol_id"]: name[10:] for name, entry in entries.items()}
    if mode == "bot":
        bot(names, types, session, *observer)
    else:
        client(names, types, session)


main()
