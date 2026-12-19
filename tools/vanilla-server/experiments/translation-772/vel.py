import importlib.util, json, struct, sys
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
root, protocol, cap = sys.argv[2], int(sys.argv[3]), sys.argv[4]
names = json.load(open(f"{root}/assets/mcrs/protocol_translation/{protocol}/registries.json"))["minecraft:entity_type"]
def lpvec(b, p):
    b0 = b[p]
    if b0 == 0: return (0.0, 0.0, 0.0), p + 1
    b1 = b[p + 1]; w = struct.unpack_from(">I", b, p + 2)[0]; p += 6
    v = (w << 16) | (b1 << 8) | b0
    s = b0 & 3
    if b0 & 4:
        e, p = d.varint(b, p); s |= (e & 0xFFFFFFFF) << 2
    comp = lambda sh: s * (min((v >> sh) & 0x7FFF, 32766) * 2 / 32766 - 1)
    return (comp(3), comp(18), comp(33)), p
for t, state, direction, name, body in d.packets(protocol, f"{root}/assets/mcrs/protocol_translation/{protocol}/packets.json", cap):
    if name == "add_entity":
        eid, p = d.varint(body, 0); typ, p = d.varint(body, p + 16); typ = names[typ]
        if typ not in ("minecraft:arrow", "minecraft:snowball"): continue
        p += 24
        if protocol >= 773:
            vel, p = lpvec(body, p); rest = body[p:]
            print(t, typ, "lpvec", vel, "then", rest.hex())
        else:
            p += 3; data, p = d.varint(body, p)
            print(t, typ, "shorts", struct.unpack_from(">hhh", body, p), "data", data, "len-left", len(body) - p - 6)
