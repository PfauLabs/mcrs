import importlib.util, sys
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
root = sys.argv[2]
def first(protocol, cap):
    out = {}
    for t, state, direction, name, body in d.packets(protocol, f"{root}/assets/mcrs/protocol_translation/{protocol}/packets.json", cap):
        if name == "level_chunk_with_light" and t < 3:
            out.setdefault(body[:8], body)
    return out
a, b = first(772, sys.argv[3]), first(773, sys.argv[4])
def norm(x):
    n, q = d.varint(x, 8); hm = []
    for _ in range(n):
        s = q; _, q = d.varint(x, q); ln, q = d.varint(x, q); q += 8 * ln; hm.append(x[s:q])
    return x[:8], sorted(hm), x[q:]
a = {k: norm(v) for k, v in a.items()}; b = {k: norm(v) for k, v in b.items()}
same = sum(1 for k in a if k in b and a[k] == b[k]); both = sum(1 for k in a if k in b)
print("chunks 772", len(a), "773", len(b), "both", both, "byte-equal", same)
for k in a:
    if k in b and a[k] != b[k]:
        print("heightmaps equal", a[k][1] == b[k][1]); x, y = a[k][2], b[k][2]; i = next((i for i in range(min(len(x), len(y))) if x[i] != y[i]), min(len(x), len(y)))
        print("first diff at", i, len(x), len(y), x[i-8:i+16].hex(), y[i-8:i+16].hex())
