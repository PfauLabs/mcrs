import importlib.util, struct, sys
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
rows = list(d.packets(int(sys.argv[2]), sys.argv[3], sys.argv[4]))
def walk(sections, head):
    at = 0; n = 0
    while at < len(sections):
        at += head; n += 1
        for container in (0, 1):
            width = sections[at]; at += 1
            if width == 0:
                _, at = d.varint(sections, at)
            elif (container == 0 and width <= 8) or (container == 1 and width <= 3):
                entries, at = d.varint(sections, at)
                for _ in range(entries): _, at = d.varint(sections, at)
            if width:
                per = 64 // width; count = 4096 if container == 0 else 64
                at += 8 * (-(-count // per))
    return at == len(sections), n
res = {2: [0, 0], 4: [0, 0]}
for _, state, direction, name, body in rows:
    if name != "level_chunk_with_light": continue
    pos = 8
    hm, pos = d.varint(body, pos)
    for _ in range(hm):
        _, pos = d.varint(body, pos); length, pos = d.varint(body, pos); pos += 8 * length
    size, pos = d.varint(body, pos)
    sec = body[pos:pos + size]
    for head in (2, 4):
        try:
            ok, n = walk(sec, head)
        except Exception:
            ok, n = False, 0
        res[head][0 if ok else 1] += 1
print({h: {"fit": v[0], "fail": v[1]} for h, v in res.items()})
