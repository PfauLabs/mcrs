"""Reads the captures of the experiment and writes the fixture land_mobs.json.

usage: python3 -I report.py ROOT SESSION_CAP... >land_mobs.json

ROOT is the repository root. For each type, the output has the entity data of the first spawn bundle,
and three measures of its rotations. An angle of a packet has a step of 360/256 degrees.

  head_turn  the largest change of the head yaw between two updates of a mob that stands
  pitch_up, pitch_down  the largest pitch in each direction
  head_yaw   the largest difference between the head yaw and the yaw of a mob that walks: its
             horizontal move is more than WALK blocks in this update and in the next one
Each measure is a list: the largest value in angle steps that at least REPEATS updates show, the number of
these updates, and the number of updates with a larger value. A limit shows as many updates at one value.
Nothing proves the cause of a single larger value: the update interval hides the ticks between two
updates. The largest six values of each measure go to the error stream, also those of the frog. The frog
is the control: its head yaw limit is not that of the other types.
"""
import collections
import importlib.util
import json
import math
import os
import struct
import sys

here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("d", os.path.join(here, "..", "translation-776", "decode.py"))
d = importlib.util.module_from_spec(spec)
spec.loader.exec_module(d)
root, *caps = sys.argv[1:]
tables = f"{root}/assets/mcrs/protocol_translation/778"
names = json.load(open(f"{tables}/registries.json"))
names = names.get("entity_type") or names["minecraft:entity_type"]
STILL = 0.1
WALK = 0.1
REPEATS = 3
CONTROL = "minecraft:frog"
MOVES = ("move_entity_pos", "move_entity_pos_rot", "entity_position_sync")


def wrap(steps):
    return (steps + 128) % 256 - 128


def walked(name, body):
    """The horizontal length of the move of a move_entity_pos or a move_entity_pos_rot with one step."""
    if name not in MOVES[:2]:
        return 0.0
    properties, pos = d.varint(body, d.varint(body, 0)[1])
    steps = properties >> 1
    if steps > 1:
        return 0.0
    if steps:
        _, pos = d.varint(body, pos + 1)
    x, _, z = struct.unpack_from(">hhh", body, pos)
    return math.hypot(x, z) / 4096


def packed(degrees):
    return int(degrees * 256 // 360) % 256


class Mob:
    def __init__(self, kind, pitch, yaw, head):
        self.kind, self.pitch, self.yaw, self.head = kind, pitch, yaw, head
        self.moved = self.turned = 0.0
        self.pending = False


bundles = {}
measures = collections.defaultdict(lambda: collections.defaultdict(collections.Counter))


def limit(counts):
    value = max(v for v, n in counts.items() if n >= REPEATS)
    return [value, counts[value], sum(n for v, n in counts.items() if v > value)]


def settle(mob, walks):
    if mob.pending and walks:
        measures[mob.kind]["head_yaw"][abs(wrap(mob.head - mob.yaw))] += 1
    mob.pending = walks


def turn(mob, time, head):
    if time - max(mob.moved, mob.turned) > STILL:
        measures[mob.kind]["head_turn"][abs(wrap(head - mob.head))] += 1
    mob.head = head


for cap in caps:
    mobs, bundle = {}, None
    for time, state, direction, name, body in d.packets(778, f"{tables}/packets.json", cap):
        if state != "play" or direction != 1:
            continue
        if name == "bundle_delimiter":
            if bundle and bundle[0][0] == "add_entity":
                mob = mobs[d.varint(bundle[0][1], 0)[0]]
                data = [b[d.varint(b, 0)[1] :].hex() for n, b in bundle if n == "set_entity_data"]
                others = [n for n, _ in bundle[1:] if n != "set_entity_data"]
                bundles.setdefault(mob.kind, {"entity_data": data, "other_packets": others})
            bundle = [] if bundle is None else None
            continue
        if bundle is not None:
            bundle.append((name, body))
        if name == "add_entity":
            entity, pos = d.varint(body, 0)
            kind, _ = d.varint(body, pos + 16)
            pitch, yaw, head = body[-4:-1]
            mobs[entity] = Mob(names[kind], pitch, yaw, head)
            mobs[entity].moved = time
            continue
        if name not in MOVES + ("move_entity_rot", "rotate_head"):
            continue
        mob = mobs.get(d.varint(body, 0)[0])
        if mob is None:
            continue
        if name == "rotate_head":
            turn(mob, time, body[-1])
            continue
        settle(mob, walked(name, body) > WALK)
        yaw, pitch, head = mob.yaw, mob.pitch, None
        if name == "entity_position_sync":
            yaw, pitch, head = (packed(v) for v in struct.unpack(">fff", body[-13:-1]))
        elif name != "move_entity_pos":
            yaw, pitch = body[-2:]
        if name in MOVES:
            mob.moved = time
        if yaw != mob.yaw:
            mob.turned = time
        mob.yaw, mob.pitch = yaw, pitch
        if head is not None:
            turn(mob, time, head)
        steps = wrap(pitch)
        measures[mob.kind]["pitch_up" if steps < 0 else "pitch_down"][abs(steps)] += 1

out = {}
for kind in sorted(k for k in measures if "head_turn" in measures[k]):
    tops = {m: sorted(c.items())[-6:] for m, c in measures[kind].items()}
    print(kind, tops, file=sys.stderr)
    if kind == CONTROL:
        continue
    out[kind] = {"bundle": bundles[kind]} | {m: limit(c) for m, c in sorted(measures[kind].items())}
json.dump(out, sys.stdout, indent=1)
print()
