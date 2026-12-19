"""Print the first bytes of the entity_data and block_entity_data components of each stack that the
server sends, and the serializer of each entity data value of a block_display.

usage: python3 -I decode.py SESSION_CAP REGISTRIES_JSON PACKETS_JSON
REGISTRIES_JSON and PACKETS_JSON are the files of the protocol of the capture.
"""
import json
import struct
import sys


def varint(b, p):
    r = s = 0
    while True:
        x = b[p]
        p += 1
        r |= (x & 0x7F) << s
        s += 7
        if not x & 0x80:
            return r, p


def main():
    cap, registries, packets = sys.argv[1:4]
    reg = json.load(open(registries))
    item = reg["minecraft:item"]
    comp = reg["minecraft:data_component_type"]
    watched = {comp.index("minecraft:entity_data"): "entity_data", comp.index("minecraft:block_entity_data"): "block_entity_data"}
    display = reg["minecraft:entity_type"].index("minecraft:block_display")
    cb = json.load(open(packets))["play/clientbound"]
    ids = {n: cb.index("minecraft:" + n) for n in ["add_entity", "set_entity_data", "container_set_slot", "set_player_inventory"]}
    displays = set()
    f = open(cap, "rb").read()
    p = 8
    while p < len(f):
        _, direction, state, _, length = struct.unpack_from(">QBBII", f, p)
        p += 18
        pk = f[p : p + length]
        p += length
        if direction != 1 or state != 4 or not pk:
            continue
        pid, q = varint(pk, 0)
        if pid in (ids["container_set_slot"], ids["set_player_inventory"]):
            if pid == ids["container_set_slot"]:
                _, q = varint(pk, q)
                _, q = varint(pk, q)
                q += 2
            else:
                _, q = varint(pk, q)
            count, q = varint(pk, q)
            if count == 0:
                continue
            it, q = varint(pk, q)
            added, q = varint(pk, q)
            _, q = varint(pk, q)
            if added == 0:
                continue
            ty, q = varint(pk, q)
            if ty in watched:
                print("STACK", item[it], watched[ty], "first bytes", pk[q : q + 6].hex())
        elif pid == ids["add_entity"]:
            eid, q = varint(pk, q)
            q += 16
            ty, _ = varint(pk, q)
            if ty == display:
                displays.add(eid)
        elif pid == ids["set_entity_data"]:
            eid, q = varint(pk, q)
            if eid not in displays:
                continue
            out = []
            while pk[q] != 0xFF:
                index = pk[q]
                ser, q = varint(pk, q + 1)
                out.append((index, ser))
                size = {3: 4, 8: 1, 0: 1}.get(ser)
                if index in (11, 12):
                    size = 12
                elif index in (13, 14):
                    size = 16
                if size is None:
                    _, q = varint(pk, q)
                else:
                    q += size
            print("DISPLAY", eid, out)


main()
