import gzip, struct, sys
def s(t): b = t.encode(); return struct.pack(">H", len(b)) + b
def tag(kind, name, payload): return bytes([kind]) + s(name) + payload
def compound(*items): return b"".join(items) + b"\x00"
def dlist(name, vals): return tag(9, name, b"\x06" + struct.pack(">i", len(vals)) + b"".join(struct.pack(">d", v) for v in vals))
parrot = lambda v: compound(tag(8, "id", s("minecraft:parrot")), tag(3, "Variant", struct.pack(">i", v)))
root = compound(
    tag(3, "DataVersion", struct.pack(">i", int(sys.argv[1]))),
    dlist("Pos", [0.5, -60.0, 0.5]),
    tag(3, "playerGameType", struct.pack(">i", 1)),
    tag(10, "ShoulderEntityLeft", parrot(2)),
    tag(10, "ShoulderEntityRight", parrot(4)),
)
open(sys.argv[2], "wb").write(gzip.compress(tag(10, "", root)[:-0] if False else b"\x0a" + s("") + root))
