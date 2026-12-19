import importlib.util, json, sys
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
root, protocol, cap, wanted = sys.argv[2], int(sys.argv[3]), sys.argv[4], sys.argv[5]
for t, state, direction, name, body in d.packets(protocol, f"{root}/assets/mcrs/protocol_translation/{protocol}/packets.json", cap):
    if name == wanted:
        value, pos = d.nbt(body, 0)
        print("%7.3f %s | rest %s | %s" % (t, json.dumps(value)[:300], body[pos:].hex(), body.hex()[:200]))
