import importlib.util, struct, sys
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
head = int(sys.argv[5])
for _, state, direction, name, body in d.packets(int(sys.argv[2]), sys.argv[3], sys.argv[4]):
    if name != "level_chunk_with_light": continue
    if struct.unpack_from(">ii", body, 0) != (0, 0): continue
    pos = 8
    hm, pos = d.varint(body, pos)
    for _ in range(hm):
        _, pos = d.varint(body, pos); length, pos = d.varint(body, pos); pos += 8 * length
    size, pos = d.varint(body, pos); s = body[pos:pos + size]; at = 0; out = []
    while at < len(s):
        out.append(s[at:at + head].hex()); at += head
        for c in (0, 1):
            w = s[at]; at += 1
            if w == 0: _, at = d.varint(s, at)
            elif (c == 0 and w <= 8) or (c == 1 and w <= 3):
                n, at = d.varint(s, at)
                for _ in range(n): _, at = d.varint(s, at)
            if w: at += 8 * (-(-(4096 if c == 0 else 64) // (64 // w)))
    print(" ".join(out)); break
