import importlib.util, json, struct, sys, collections
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
root = sys.argv[2]
def nbt_skip(b, p):
    return d.nbt(b, p)[1]
def lp(b, p):
    return p
K773 = ["byte","varint","varlong","float","string","nbt","optnbt","item","bool","rot","pos","optpos","varint","optuuid","varint","varint",
        "particle","particles","villager","varint","varint","varint","varint","varint","varint","varint","varint","varint","optgpos","varint","varint","varint",
        "varint","varint","vec3","quat","profile"]
K772 = K773[:16] + ["nbt"] + K773[16:32] + ["vec3","quat"]
PT = {}
def particle(b, p, protocol):
    if protocol not in PT:
        PT[protocol] = json.load(open(f"{root}/assets/mcrs/protocol_translation/{protocol}/registries.json"))["minecraft:particle_type"]
    k, p = d.varint(b, p); key = PT[protocol][k][10:]
    if key in ("block", "block_marker", "falling_dust", "dust_pillar", "shriek"): return d.varint(b, p)[1]
    if key in ("entity_effect", "tinted_leaves", "flash"): return p + 4
    if key == "dust": return p + 8
    if key == "dust_color_transition": return p + 12
    if key in ("sculk_charge", "dragon_breath"): return p + 4
    if key in ("effect", "instant_effect"): return p + (8 if protocol >= 773 else 0)
    if key in ("item", "vibration", "trail"): return None
    return p
def value(kind, b, p, protocol):
    if kind == "item":
        n, p = d.varint(b, p)
        if n == 0: return p
        _, p = d.varint(b, p); a, p = d.varint(b, p); r, p = d.varint(b, p)
        return p if a == 0 and r == 0 else None
    if kind == "particle": return particle(b, p, protocol)
    if kind == "particles":
        n, p = d.varint(b, p)
        for _ in range(n):
            p = particle(b, p, protocol)
            if p is None: return None
        return p
    if kind in ("byte","bool"): return p + 1
    if kind == "float": return p + 4
    if kind in ("rot","vec3"): return p + 12
    if kind == "quat": return p + 16
    if kind == "pos": return p + 8
    if kind == "varint": return d.varint(b, p)[1]
    if kind == "varlong":
        while b[p] & 0x80: p += 1
        return p + 1
    if kind == "string": return d.string(b, p)[1]
    if kind == "nbt": return nbt_skip(b, p)
    if kind == "optnbt": return nbt_skip(b, p + 1) if b[p] else p + 1
    if kind == "optpos": return p + 9 if b[p] else p + 1
    if kind == "optuuid": return p + 17 if b[p] else p + 1
    if kind == "villager":
        for _ in range(3): p = d.varint(b, p)[1]
        return p
    return None
def pairs(protocol, cap):
    names = json.load(open(f"{root}/assets/mcrs/protocol_translation/{protocol}/registries.json"))["minecraft:entity_type"]
    K = K772 if protocol == 772 else K773
    types, out, cut = {}, {}, 0
    for t, state, direction, name, body in d.packets(protocol, f"{root}/assets/mcrs/protocol_translation/{protocol}/packets.json", cap):
        if name == "add_entity":
            eid, p = d.varint(body, 0); types[eid] = names[d.varint(body, p + 16)[0]]
        elif name == "set_entity_data":
            eid, p = d.varint(body, 0); typ = types.get(eid, "minecraft:player")
            while body[p] != 0xFF:
                idx = body[p]; ser, p = d.varint(body, p + 1)
                out.setdefault((typ, idx), set()).add(ser)
                q = value(K[ser], body, p, protocol) if ser < len(K) else None
                if q is None: cut += 1; break
                p = q
    return out, cut
caps = sys.argv[3:]
old, new = {}, {}
for i in range(0, len(caps), 2):
    a, ca = pairs(772, caps[i]); b, cb = pairs(773, caps[i + 1])
    print("cut", ca, cb)
    for k, v in a.items(): old.setdefault(k, set()).update(v)
    for k, v in b.items(): new.setdefault(k, set()).update(v)
m = collections.defaultdict(set); wit = collections.defaultdict(list)
for k in sorted(set(old) & set(new)):
    if k[0] == "minecraft:player": continue
    for s in new[k]:
        m[s].update(old[k]); wit[s].append("%s#%d" % (k[0][10:], k[1]))
for s in sorted(m): print("773 s%d -> 772 %s  (%d pairs) e.g. %s" % (s, sorted(m[s]), len(wit[s]), ", ".join(wit[s][:6] if s < 16 else wit[s])))
only = sorted((k, v) for k, v in new.items() if k not in old)
print("only 773:", [("%s#%d" % (k[0][10:], k[1]), sorted(v)) for k, v in only][:40])
only = sorted((k, v) for k, v in old.items() if k not in new)
print("only 772:", [("%s#%d" % (k[0][10:], k[1]), sorted(v)) for k, v in only][:40])
