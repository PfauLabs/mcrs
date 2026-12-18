import importlib.util, re, sys
spec = importlib.util.spec_from_file_location("b", sys.argv[1]); b = importlib.util.module_from_spec(spec); spec.loader.exec_module(b)
DROP = {"minecraft:pig_sound_variant", "minecraft:cat_sound_variant", "minecraft:cow_sound_variant",
        "minecraft:chicken_sound_variant", "minecraft:world_clock"}
ATTRS = {"minecraft:visual/block_light_tint", "minecraft:visual/night_vision_color", "minecraft:visual/ambient_light_color"}
ASSET = [("cat", re.compile(r"^minecraft:entity/cat/cat_(.+)$"), r"minecraft:entity/cat/\1"),
         ("pig", re.compile(r"^minecraft:entity/pig/pig_(cold|temperate|warm)$"), r"minecraft:entity/pig/\1_pig"),
         ("cow", re.compile(r"^minecraft:entity/cow/cow_(cold|temperate|warm)$"), r"minecraft:entity/cow/\1_cow"),
         ("chicken", re.compile(r"^minecraft:entity/chicken/chicken_(cold|temperate|warm)$"), r"minecraft:entity/chicken/\1_chicken"),
         ("frog", re.compile(r"^minecraft:entity/frog/frog_(cold|temperate|warm)$"), r"minecraft:entity/frog/\1_frog")]

def load(path):
    out = {}
    for line in open(path):
        reg, key, hexa = line.split()
        data = bytes.fromhex(hexa)
        value, _ = b.read(data, 1, data[0])
        out.setdefault(reg, {})[key] = (data[0], value)
    return out

def strip_attrs(node):
    kind, value = node
    if kind == b.COMPOUND:
        out = {}
        for name, item in value.items():
            if name == "attributes" and item[0] == b.COMPOUND:
                item = (b.COMPOUND, {k: v for k, v in item[1].items() if k not in ATTRS})
            out[name] = strip_attrs(item)
        return (b.COMPOUND, out)
    if kind == b.LIST:
        return (b.LIST, [strip_attrs(i) for i in value])
    return node

def down(reg, node):
    kind, value = node
    if reg == "minecraft:wolf_sound_variant":
        adult = value["adult_sounds"][1]
        return (b.COMPOUND, {k: v for k, v in adult.items() if k != "step_sound"})
    for animal, pattern, repl in ASSET:
        if reg == "minecraft:%s_variant" % animal and "asset_id" in value:
            value = dict(value)
            value["asset_id"] = (b.STRING, pattern.sub(repl, value["asset_id"][1]))
            node = (kind, value)
    return strip_attrs(node)

def diff(path, a, c, out):
    if a[0] != c[0]:
        out.append("%s kind %d vs %d" % (path, a[0], c[0])); return
    if a[0] == b.COMPOUND:
        for k in sorted(set(a[1]) | set(c[1])):
            if k not in c[1]: out.append("%s.%s only 26.1" % (path, k))
            elif k not in a[1]: out.append("%s.%s only 1.21.11" % (path, k))
            else: diff(path + "." + k, a[1][k], c[1][k], out)
    elif a[0] == b.LIST:
        if len(a[1]) != len(c[1]): out.append("%s list %d vs %d" % (path, len(a[1]), len(c[1]))); return
        for i, (x, y) in enumerate(zip(a[1], c[1])): diff("%s[%d]" % (path, i), x, y, out)
    elif a[1] != c[1]:
        out.append("%s %r vs %r" % (path, a[1], c[1]))

new, old = load(sys.argv[2]), load(sys.argv[3])
print("registries 26.1.2", len(new), "1.21.11", len(old))
print("only 26.1.2", sorted(set(new) - set(old)))
print("only 1.21.11", sorted(set(old) - set(new)))
with open(sys.argv[4], "w") as f:
    for reg in new:
        if reg in DROP: continue
        if list(new[reg]) != list(old.get(reg, {})):
            print("KEYS DIFFER", reg, [k for k in new[reg] if k not in old.get(reg, {})], [k for k in old.get(reg, {}) if k not in new[reg]])
        for key, node in new[reg].items():
            rewritten = down(reg, node)
            f.write("%s %s %s\n" % (reg, key, (bytes([rewritten[0]]) + b.write(*rewritten)).hex()))
            if key in old.get(reg, {}):
                out = []
                diff("", rewritten, old[reg][key], out)
                for line in out: print(reg, key, line)
