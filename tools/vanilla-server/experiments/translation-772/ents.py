import importlib.util, json, struct, sys
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
root, protocol, cap = sys.argv[2], int(sys.argv[3]), sys.argv[4]
want = set(sys.argv[5:])
reg = json.load(open(f"{root}/assets/mcrs/protocol_translation/{protocol}/registries.json"))
names = reg["minecraft:entity_type"]
if protocol == 772:
    V = {1, 12, 14, 15, 20, 21, 22, 23, 24, 25, 26, 27, 28, 31, 32}
    VEC3, QUAT = 33, 34
else:
    V = {1, 12, 14, 15, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 30, 31, 32, 33}
    VEC3, QUAT = 34, 35
FIX = {0: 1, 3: 4, 8: 1, 9: 12, 10: 8, VEC3: 12, QUAT: 16}
types = {}
for t, state, direction, name, body in d.packets(protocol, f"{root}/assets/mcrs/protocol_translation/{protocol}/packets.json", cap):
    if name == "add_entity":
        eid, pos = d.varint(body, 0)
        typ, _ = d.varint(body, pos + 16)
        types[eid] = names[typ]
        if not want or names[typ] in want:
            print("%7.3f add %d %s %s" % (t, eid, names[typ], body.hex()))
    elif name == "set_entity_data":
        eid, pos = d.varint(body, 0)
        typ = types.get(eid, "?")
        if want and typ not in want:
            continue
        out = []
        while body[pos] != 0xFF:
            idx = body[pos]; pos += 1
            ser, pos = d.varint(body, pos)
            start = pos
            if ser in FIX: pos += FIX[ser]
            elif ser in V: pos = d.varint(body, pos)[1]
            elif ser == 4: pos = d.string(body, pos)[1]
            elif ser == 2:
                while body[pos] & 0x80: pos += 1
                pos += 1
            else:
                out.append("%d:s%d:%s..." % (idx, ser, body[start:].hex()))
                break
            out.append("%d:s%d:%s" % (idx, ser, body[start:pos].hex()))
        print("%7.3f data %d %s %s" % (t, eid, typ, " ".join(out)))
