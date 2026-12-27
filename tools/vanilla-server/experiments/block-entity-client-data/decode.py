"""Print the block entity data of a frame capture: each chunk entry and each block_entity_data.

usage: python3 -I decode.py SESSION_CAP REGISTRIES_JSON PACKETS_JSON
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


def tag(b, p, t):
    fixed = {1: ">b", 2: ">h", 3: ">i", 4: ">q", 5: ">f", 6: ">d"}
    if t in fixed:
        return struct.unpack_from(fixed[t], b, p)[0], p + struct.calcsize(fixed[t])
    if t == 7:
        n = struct.unpack_from(">i", b, p)[0]
        return list(b[p + 4 : p + 4 + n]), p + 4 + n
    if t == 8:
        n = struct.unpack_from(">H", b, p)[0]
        return b[p + 2 : p + 2 + n].decode("utf8", "replace"), p + 2 + n
    if t == 9:
        et, n = b[p], struct.unpack_from(">i", b, p + 1)[0]
        p += 5
        items = []
        for _ in range(n):
            v, p = tag(b, p, et)
            items.append(v)
        return items, p
    if t == 10:
        d = {}
        while True:
            et = b[p]
            p += 1
            if et == 0:
                return d, p
            n = struct.unpack_from(">H", b, p)[0]
            k = b[p + 2 : p + 2 + n].decode()
            v, p = tag(b, p + 2 + n, et)
            d[k] = v
    if t in (11, 12):
        n = struct.unpack_from(">i", b, p)[0]
        f = ">%d%s" % (n, "i" if t == 11 else "q")
        return list(struct.unpack_from(f, b, p + 4)), p + 4 + struct.calcsize(f)
    raise ValueError("tag type %d" % t)


def signed(x, bits):
    return x - (1 << bits) if x >> (bits - 1) else x


def main():
    cap, registries, packets = sys.argv[1:4]
    entries = json.load(open(registries))["minecraft:block_entity_type"]["entries"]
    names = {v["protocol_id"]: k for k, v in entries.items()}
    table = json.load(open(packets))["play"]["clientbound"]
    chunk_id = table["minecraft:level_chunk_with_light"]["protocol_id"]
    data_id = table["minecraft:block_entity_data"]["protocol_id"]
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
        if pid == chunk_id:
            cx, cz = struct.unpack_from(">ii", pk, q)
            n, q = varint(pk, q + 8)
            for _ in range(n):
                _, q = varint(pk, q)
                m, q = varint(pk, q)
                q += 8 * m
            m, q = varint(pk, q)
            q += m
            n, q = varint(pk, q)
            for _ in range(n):
                xz, y = pk[q], struct.unpack_from(">h", pk, q + 1)[0]
                ty, q = varint(pk, q + 3)
                t = pk[q]
                q += 1
                value = "END" if t == 0 else None
                if t == 10:
                    value, q = tag(pk, q, 10)
                pos = (cx * 16 + (xz >> 4), y, cz * 16 + (xz & 15))
                print("CHUNK", pos, names[ty], json.dumps(value))
        elif pid == data_id:
            v = struct.unpack_from(">q", pk, q)[0]
            pos = (v >> 38, signed(v & 0xFFF, 12), signed((v >> 12) & 0x3FFFFFF, 26))
            ty, q = varint(pk, q + 8)
            t = pk[q]
            value, _ = tag(pk, q + 1, 10) if t == 10 else ("TYPE %d" % t, q)
            print("UPDATE", pos, names[ty], json.dumps(value))


if __name__ == "__main__":
    main()
