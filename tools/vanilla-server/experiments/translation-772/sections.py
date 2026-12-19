import importlib.util, sys, struct
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
root = sys.argv[2]
def container(b, p, size, direct_bits, max_indirect, min_bits):
    bits = b[p]; p += 1
    if bits == 0:
        v, p = d.varint(b, p); return [v] * size, p
    pal = None
    if bits <= max_indirect:
        bits = max(bits, min_bits); n, p = d.varint(b, p); pal = []
        for _ in range(n):
            v, p = d.varint(b, p); pal.append(v)
    else:
        bits = direct_bits
    per = 64 // bits; longs = (size + per - 1) // per
    vals = []
    for i in range(longs):
        w = struct.unpack_from(">Q", b, p + 8 * i)[0]
        for j in range(per):
            if len(vals) < size: vals.append((w >> (j * bits)) & ((1 << bits) - 1))
    p += 8 * longs
    return ([pal[v] for v in vals] if pal is not None else vals), p
def decode(x):
    n, q = d.varint(x, 8); hm = []
    for _ in range(n):
        s = q; _, q = d.varint(x, q); ln, q = d.varint(x, q); q += 8 * ln; hm.append(x[s:q])
    size, q = d.varint(x, q); end = q + size; secs = []
    while q < end:
        count = struct.unpack_from(">h", x, q)[0]; q += 2
        st, q = container(x, q, 4096, 15, 8, 4)
        bi, q = container(x, q, 64, 7, 3, 1)
        secs.append((count, st, bi))
    return sorted(hm), secs, x[end:]
def chunks(protocol, cap):
    out = {}
    for t, state, direction, name, body in d.packets(protocol, f"{root}/assets/mcrs/protocol_translation/{protocol}/packets.json", cap):
        if name == "level_chunk_with_light" and t < 3: out.setdefault(body[:8], decode(body))
    return out
a, b = chunks(772, sys.argv[3]), chunks(773, sys.argv[4])
both = [k for k in a if k in b]
print("chunks in both", len(both), "sections", len(a[both[0]][1]))
print("heightmaps equal", all(a[k][0] == b[k][0] for k in both))
print("sections equal (count, states, biomes)", all(a[k][1] == b[k][1] for k in both))
print("tail (block entities, light) equal", all(a[k][2] == b[k][2] for k in both))
