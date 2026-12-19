"""Decodes each entry of update_advancements by the layout of 776 or 777, for TR776-PLAY-010.

usage: python3 -I advancements.py DECODE_PY PROTOCOL PACKETS_JSON SESSION_CAP

Each line is a key, the display as a list that ends with its position, and the position of the
entry.
The position of a display is in 776 only, and the position of an entry is in 777 only.
"""
import sys, struct, re, importlib.util
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
proto = int(sys.argv[2])
sys.setrecursionlimit(100000)
def anynbt(b, p):
    kind = b[p]
    return d.nbt_payload(b, p + 1, kind) if kind else (None, p + 1)
def tail(body, p, key, icon, starts):
    res = []
    for p in starts:
        try:
            q = p
            typ, q = d.varint(body, q)
            flags = struct.unpack_from(">i", body, q)[0]; q += 4
            if typ > 2 or flags < 0 or flags > 7: continue
            if flags & 1: _, q = d.string(body, q)
            xy = None
            if proto == 776: xy = struct.unpack_from(">ff", body, q); q += 8
            yield q, [icon, typ, flags, xy]
        except Exception:
            continue
def entries(body, p, n, acc):
    if n == 0:
        return acc, p
    key, p = d.string(body, p)
    hp = body[p]; p += 1
    if hp: _, p = d.string(body, p)
    hd = body[p]; p += 1
    cands = [(p, None)]
    if hd:
        _, p = anynbt(body, p); _, p = anynbt(body, p)
        count, p = d.varint(body, p)
        icon = None; starts = [p]
        if count:
            icon, p = d.varint(body, p)
            add, q = d.varint(body, p); rem, q = d.varint(body, q)
            starts = [q] if add == 0 and rem == 0 else [m.start() for m in re.finditer(rb"(?=[\x00-\x02]\x00\x00\x00[\x00-\x07])", body[q:])]
            if add or rem: starts = [q + s for s in starts]
        cands = list(tail(body, p, key, icon, starts))
    for q, disp in cands:
        try:
            r, q2 = d.varint(body, q)
            for _ in range(r):
                m, q2 = d.varint(body, q2)
                for _ in range(m): _, q2 = d.string(body, q2)
            q2 += 1
            xy2 = None
            if proto == 777: xy2 = struct.unpack_from(">ff", body, q2); q2 += 8
            result = entries(body, q2, n - 1, acc + [(key, disp, xy2)])
            if result: return result
        except Exception:
            continue
    return None
for t, st, di, name, body in d.packets(proto, sys.argv[3], sys.argv[4]):
    if name != "update_advancements": continue
    n, p = d.varint(body, 1)
    got = entries(body, p, n, [])
    if got is None: print("FAILED packet"); continue
    for key, disp, xy2 in got[0]: print(key, (disp, xy2))
