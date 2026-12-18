import importlib.util, sys
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
for _, state, direction, name, body in d.packets(int(sys.argv[2]), sys.argv[3], sys.argv[4]):
    if name != "update_tags": continue
    count, pos = d.varint(body, 0)
    for _ in range(count):
        registry, pos = d.string(body, pos)
        tags, pos = d.varint(body, pos)
        for _ in range(tags):
            tag, pos = d.string(body, pos)
            ids, pos = d.varint(body, pos)
            vals = []
            for _ in range(ids):
                v, pos = d.varint(body, pos); vals.append(v)
            print(state, registry, tag, len(vals), ",".join(map(str,vals)))
