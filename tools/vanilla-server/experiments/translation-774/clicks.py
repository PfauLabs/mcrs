import importlib.util, json, sys
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
root, protocol, cap = sys.argv[2], int(sys.argv[3]), sys.argv[4]
r = json.load(open(f"{root}/assets/mcrs/protocol_translation/{protocol}/registries.json"))
items = r.get("item") or r["minecraft:item"]
types = r.get("data_component_type") or r["minecraft:data_component_type"]
def stack(body, pos):
    if not body[pos]:
        return "empty", pos + 1
    pos += 1
    item, pos = d.varint(body, pos); count, pos = d.varint(body, pos)
    n, pos = d.varint(body, pos); added = []
    for _ in range(n):
        t, pos = d.varint(body, pos); added.append("%s=%s" % (types[t][10:], body[pos:pos + 4].hex())); pos += 4
    n, pos = d.varint(body, pos); removed = []
    for _ in range(n):
        t, pos = d.varint(body, pos); removed.append("-" + types[t][10:])
    return "%s x%d [%s]" % (items[item][10:], count, " ".join(added + removed)), pos
for _, _, direction, name, body in d.packets(protocol, f"{root}/assets/mcrs/protocol_translation/{protocol}/packets.json", cap):
    if direction or name != "container_click":
        continue
    _, pos = d.varint(body, 0); _, pos = d.varint(body, pos)
    slot = int.from_bytes(body[pos:pos + 2], "big", signed=True); pos += 3
    _, pos = d.varint(body, pos); n, pos = d.varint(body, pos)
    changed = []
    for _ in range(n):
        s = int.from_bytes(body[pos:pos + 2], "big"); text, pos = stack(body, pos + 2); changed.append("%d:%s" % (s, text))
    carried, pos = stack(body, pos)
    print("slot", slot, "changed", "; ".join(changed), "| carried", carried, "| rest", body[pos:].hex())
