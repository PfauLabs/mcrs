import importlib.util, json, sys, collections, struct
spec = importlib.util.spec_from_file_location("d", sys.argv[1]); d = importlib.util.module_from_spec(spec); spec.loader.exec_module(d)
proto = int(sys.argv[2]); root = sys.argv[3]
reg = json.load(open("%s/assets/mcrs/protocol_translation/%d/registries.json" % (root, proto)))
def keys(name):
    r = reg[name]; r = r.get("entries", r) if isinstance(r, dict) else r; return list(r)
SLOT = keys("minecraft:slot_display"); DISP = keys("minecraft:recipe_display")
seen = collections.Counter()
class Bad(Exception): pass
def vi(b, p): return d.varint(b, p)
def string(b, p):
    n, p = vi(b, p); return b[p:p+n].decode(), p + n
def stack(b, p, template):
    if template:
        item, p = vi(b, p); count, p = vi(b, p)
    else:
        count, p = vi(b, p)
        if count == 0: return p
        item, p = vi(b, p)
    add, p = vi(b, p); rem, p = vi(b, p)
    if add == 1 and rem == 0 and keys("minecraft:data_component_type")[vi(b, p)[0]] == "minecraft:suspicious_stew_effects":
        _, p = vi(b, p); n, p = vi(b, p)
        for _ in range(2 * n): p = vi(b, p)[1]
        return p
    if add or rem:
        t, q = vi(b, p)
        raise Bad("patch item %s type %s next %s" % (keys("minecraft:item")[item], keys("minecraft:data_component_type")[t], b[q:q+24].hex()))
    return p
def slot(b, p):
    t, p = vi(b, p); name = SLOT[t]; seen[name] += 1
    if name in ("minecraft:empty", "minecraft:any_fuel"): return p
    if name == "minecraft:item": return vi(b, p)[1]
    if name == "minecraft:item_stack": return stack(b, p, proto >= 775)
    if name == "minecraft:tag": return string(b, p)[1]
    if name == "minecraft:with_any_potion": return slot(b, p)
    if name == "minecraft:only_with_component": p = slot(b, p); return vi(b, p)[1]
    if name in ("minecraft:dyed", "minecraft:with_remainder"): return slot(b, slot(b, p))
    if name == "minecraft:smithing_trim":
        p = slot(b, slot(b, p)); h, p = vi(b, p)
        if h == 0: raise Bad("inline pattern")
        return p
    if name == "minecraft:composite":
        n, p = vi(b, p)
        for _ in range(n): p = slot(b, p)
        return p
    raise Bad(name)
def slots(b, p, n):
    for _ in range(n): p = slot(b, p)
    return p
def display(b, p):
    t, p = vi(b, p); name = DISP[t]
    if name == "minecraft:crafting_shapeless":
        n, p = vi(b, p); return slots(b, p, n + 2)
    if name == "minecraft:crafting_shaped":
        _, p = vi(b, p); _, p = vi(b, p); n, p = vi(b, p); return slots(b, p, n + 2)
    if name == "minecraft:furnace":
        p = slots(b, p, 4); _, p = vi(b, p); return p + 4
    if name == "minecraft:stonecutter": return slots(b, p, 3)
    if name == "minecraft:smithing": return slots(b, p, 5)
    raise Bad(name)
ok = bad = entries = 0; errors = collections.Counter()
for _, state, direction, name, body in d.packets(proto, "%s/assets/mcrs/protocol_translation/%d/packets.json" % (root, proto), sys.argv[4]):
    if name != "recipe_book_add": continue
    try:
        n, p = vi(body, 0)
        for _ in range(n):
            _, p = vi(body, p); p = display(body, p)
            _, p = vi(body, p)
            _, p = vi(body, p)
            has, p = body[p], p + 1
            if has:
                k, p = vi(body, p)
                for _ in range(k):
                    s, p = vi(body, p)
                    if s == 0: p = string(body, p)[1]
                    else:
                        for _ in range(s - 1): p = vi(body, p)[1]
            p += 1; entries += 1
        p += 1
        if p != len(body): raise Bad("left %d" % (len(body) - p))
        ok += 1
    except (Bad, IndexError) as e:
        bad += 1; errors[str(e)] += 1
print("packets fit", ok, "fail", bad, dict(errors), "entries", entries)
print(dict(seen))
