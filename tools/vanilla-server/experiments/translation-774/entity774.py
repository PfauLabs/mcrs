import importlib.util, json, sys
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
root = sys.argv[2]
AGEABLE = set("armadillo axolotl bee camel camel_husk cat chicken cow dolphin donkey fox frog glow_squid goat happy_ghast hoglin horse llama mooshroom mule nautilus ocelot panda parrot pig polar_bear rabbit sheep skeleton_horse sniffer squid strider trader_llama turtle villager wandering_trader wolf zombie_horse zombie_nautilus".split())
REMOVED = {("tadpole", 17), ("cat", 24), ("chicken", 19), ("cow", 19), ("pig", 20), ("villager", 20), ("zombie_villager", 21)}
SER = {23: 22, 25: 23, 26: 24, 27: 25, 28: 26, 30: 27}
SER.update({i: i - 4 for i in range(32, 43)})
SER.update({i: i for i in range(22)})
def table(protocol):
    base = {0: "b", 1: "v", 2: "vl", 3: "f", 4: "s", 5: "nbt", 6: "onbt", 7: "stack", 8: "b", 9: "f3", 10: "l", 11: "ol", 12: "v",
            13: "ouuid", 14: "v", 15: "v", 16: "particle", 17: "particles", 18: "v3", 19: "v", 20: "v"}
    rest = ["v"] * 8 + ["ogp", "v", "v", "v", "v", "v", "f3", "f4", "profile", "v"] if protocol == 774 else \
           ["v"] * 12 + ["ogp", "v", "v", "v", "v", "v", "f3", "f4", "profile", "v"]
    for i, r in enumerate(rest):
        base[21 + i] = r
    return base
def skip(kind, body, pos):
    if kind == "b": return pos + 1
    if kind == "f": return pos + 4
    if kind == "f3": return pos + 12
    if kind == "f4": return pos + 16
    if kind == "l": return pos + 8
    if kind == "ol": return pos + 9 if body[pos] else pos + 1
    if kind == "ouuid": return pos + 17 if body[pos] else pos + 1
    if kind in ("v", "vl"):
        while body[pos] & 0x80: pos += 1
        return pos + 1
    if kind == "v3":
        for _ in range(3): pos = skip("v", body, pos)
        return pos
    if kind == "s": return d.string(body, pos)[1]
    if kind == "nbt": return d.nbt(body, pos)[1]
    if kind == "onbt": return d.nbt(body, pos + 1)[1] if body[pos] else pos + 1
    if kind == "stack":
        count, p = d.varint(body, pos)
        if count == 0: return p
        _, p = d.varint(body, p); a, p = d.varint(body, p); r, p = d.varint(body, p)
        return p if a == 0 and r == 0 else None
    if kind == "ogp":
        if not body[pos]: return pos + 1
        return d.string(body, pos + 1)[1] + 8
    return None
def pairs(protocol, cap):
    reg = json.load(open(f"{root}/assets/mcrs/protocol_translation/{protocol}/registries.json"))
    names = reg.get("entity_type") or reg["minecraft:entity_type"]
    t = table(protocol); types = {}; out = {}; cut = 0
    for _, _, direction, name, body in d.packets(protocol, f"{root}/assets/mcrs/protocol_translation/{protocol}/packets.json", cap):
        if direction != 1: continue
        if name == "add_entity":
            e, pos = d.varint(body, 0); types[e] = names[d.varint(body, pos + 16)[0]][10:]
        elif name == "set_entity_data":
            e, pos = d.varint(body, 0)
            if e not in types: continue
            while pos < len(body) and body[pos] != 0xFF:
                index = body[pos]; kind, pos = d.varint(body, pos + 1)
                out[(types[e], index)] = kind
                pos = skip(t.get(kind), body, pos)
                if pos is None: cut += 1; break
    print("protocol", protocol, "pairs", len(out), "cut", cut)
    return out
new, old = {}, {}
for a, b in zip(sys.argv[3::2], sys.argv[4::2]):
    new.update(pairs(775, a)); old.update(pairs(774, b))
mapped = {}
for (typ, index), kind in new.items():
    if (typ, index) in REMOVED or (typ in AGEABLE and index == 17):
        continue
    if kind not in SER:
        print("serializer of 26.1 only kept", typ, index, kind); continue
    mapped[(typ, index - 1 if typ in AGEABLE and index > 17 else index)] = SER[kind]
both = set(mapped) & set(old)
print("types", len({k[0] for k in both}), "pairs", len(both))
print("differ", sorted((k, mapped[k], old[k]) for k in both if mapped[k] != old[k]))
print("only mapped 26.1", sorted(k for k in mapped if k not in old and k[0] in {x[0] for x in old}))
print("only 1.21.11", sorted(k for k in old if k not in mapped and k[0] in {x[0] for x in mapped}))
print("removed seen", sorted(k for k in new if k in REMOVED or (k[0] in AGEABLE and k[1] == 17)))
