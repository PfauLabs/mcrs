import importlib.util, json, sys
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
root, protocol, cap = sys.argv[2], int(sys.argv[3]), sys.argv[4]
want = set(sys.argv[5:])
reg = json.load(open(f"{root}/assets/mcrs/protocol_translation/{protocol}/registries.json"))
names = reg["minecraft:entity_type"]
if isinstance(names, dict): names = names.get("entries", names)
if isinstance(names, dict): names = sorted(names, key=lambda k: names[k]["protocol_id"] if isinstance(names[k], dict) else names[k])
vec, quat = (34, 35) if protocol == 773 else (35, 36)
ogp = vec - 1 if protocol == 773 else 29
FIXED = {0: 1, 3: 4, 8: 1, 9: 12, 10: 8, vec: 12, quat: 16}
VARINT = ({1, 12, 14, 15, 19, 20} | set(range(21, vec)) | ({38} if protocol == 774 else set())) - {ogp}
def value(kind, body, pos):
    if kind == ogp: return d.string(body, pos + 1)[1] + 8 if body[pos] else pos + 1
    if kind in FIXED: return pos + FIXED[kind]
    if kind in VARINT: return d.varint(body, pos)[1]
    if kind == 2:
        while body[pos] & 0x80: pos += 1
        return pos + 1
    if kind == 4: return d.string(body, pos)[1]
    if kind == 5: return d.nbt(body, pos)[1]
    if kind == 6: return d.nbt(body, pos + 1)[1] if body[pos] else pos + 1
    if kind == 11: return pos + 9 if body[pos] else pos + 1
    if kind == 13: return pos + 17 if body[pos] else pos + 1
    if kind == 18:
        for _ in range(3): _, pos = d.varint(body, pos)
        return pos
    return None
types = {}
for t, _, direction, name, body in d.packets(protocol, f"{root}/assets/mcrs/protocol_translation/{protocol}/packets.json", cap):
    if direction != 1: continue
    if name == "add_entity":
        e, pos = d.varint(body, 0); types[e] = names[d.varint(body, pos + 16)[0]][len("minecraft:"):]
        if types[e] in want: print("%8.3f add %d %s" % (t, e, types[e]))
    elif name == "set_entity_data":
        e, pos = d.varint(body, 0)
        ty = types.get(e, "player" if e == 1 else "?")
        if ty not in want and e != 1: continue
        out = []
        while pos < len(body) and body[pos] != 0xFF:
            idx = body[pos]; kind, pos = d.varint(body, pos + 1); end = value(kind, body, pos)
            out.append("%d:%d=%s" % (idx, kind, body[pos:end].hex() if end else body[pos:].hex() + "(cut)"))
            if end is None: break
            pos = end
        print("%8.3f %d %s %s" % (t, e, ty, " ".join(out)))
    elif name == "entity_event":
        e = struct = None
