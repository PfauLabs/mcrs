import importlib.util, sys
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
for _, state, direction, name, body in d.packets(int(sys.argv[2]), sys.argv[3], sys.argv[4]):
    if name != "update_advancements": continue
    k = b"\x1aminecraft:story/mine_stone\x01\x14minecraft:story/root\x01"
    i = body.find(k)
    if i < 0: continue
    pos = i + len(k)
    _, pos = d.nbt(body, pos); _, pos = d.nbt(body, pos)
    print(sys.argv[2], body[pos:pos + 12].hex()); break
