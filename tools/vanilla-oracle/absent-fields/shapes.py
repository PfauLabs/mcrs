"""The shape tables of the older protocols and one full saved value for each place of a record."""

import copy
import json
import os

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", ".."))
TABLES = os.path.join(ROOT, "assets", "mcrs", "protocol_translation")
SHAPES = os.path.join(ROOT, "docs", "spec", "fixtures", "item-component-shapes.json")
NATIVE = 778
TYPES = "minecraft:data_component_type"
PREDICATES = "minecraft:data_component_predicate_type"
OLD_PREDICATES = "minecraft:item_sub_predicate_type"
LEAVES = {
    "bool": True,
    "byte": 3,
    "fixed_int": 5,
    "long": 5,
    "double": 2.5,
    "name": "mcrs:a",
    "tag": "#mcrs:a",
    "tag_name": "#mcrs:a",
    "position": [1, 2, 3],
}
WORLD_ENTRIES = {
    "context_int_provider": "minecraft:cooking/time_coal",
    "context_float_provider": "minecraft:cooking/speed_default",
}
CHOSEN = {"block": "minecraft:oak_log", "item": "minecraft:stone", "entity_type": "minecraft:pig"}
MAPS = {
    "block": {"minecraft:oak_log": "axis"},
    "string": {"axis": "x"},
}
TAG_KEYS = ("minecraft:damage_resistant", "minecraft:blocks_attacks", "minecraft:provides_banner_patterns")


def load(*path):
    with open(os.path.join(*path)) as handle:
        return json.load(handle)


class Table:
    def __init__(self, protocol):
        self.protocol = protocol
        self.shapes = load(SHAPES)
        for older in range(NATIVE - 1, protocol - 1, -1):
            delta = load(TABLES, "manifest", "shapes", f"{older}-{older + 1}.json")
            registries = load(TABLES, str(older), "registries.json")
            types = self.shapes["types"]
            types.update(delta.get("changed", {}))
            types.update(delta.get("added", {}))
            self.shapes["types"] = {k: v for k, v in types.items() if k in registries[TYPES]}
            self.shapes["nodes"].update(delta.get("nodes", {}))
            predicates = self.shapes["predicates"]
            predicates.update(delta.get("predicates", {}))
            names = registries.get(PREDICATES, registries.get(OLD_PREDICATES, []))
            self.shapes["predicates"] = {k: v for k, v in predicates.items() if k in names}
        types = self.shapes["types"]
        types["minecraft:container"] = {"slots": {"max": 256}}
        for name in TAG_KEYS:
            if name in types:
                types[name] = json.loads(json.dumps(types[name]).replace('"name"}', '"tag"}'))
                types[name] = "tag" if types[name] == "name" else types[name]
        self.registries = load(TABLES, str(protocol), "registries.json")
        self.entries = load(TABLES, str(protocol), "core_entries.json")
        self.release = load(TABLES, str(protocol), "schema.json")["release"]

    def entry(self, registry):
        if registry in CHOSEN:
            return CHOSEN[registry]
        key = "minecraft:" + registry
        return (self.registries.get(key) or self.entries[key])[0]

    @staticmethod
    def kind(shape):
        if isinstance(shape, str):
            return shape, None
        for key, value in shape.items():
            if key not in ("bare", "saved", "swap_animation"):
                return key, value
        raise ValueError(shape)

    def field(self, record, name):
        return next(field for field in record if field["name"] == name)


def optional(shape):
    return isinstance(shape, dict) and "optional" in shape


class Values:
    """Writes the full value of a shape. A `plan` gives the case of each choice on one path."""

    def __init__(self, table):
        self.table = table

    def full(self, shape, plan=(), names=(), other_than=None):
        kind, body = self.table.kind(shape)
        step, rest = (plan[0], plan[1:]) if plan else (None, ())
        full = lambda inner, inner_plan=(), **more: self.full(inner, inner_plan, names, **more)
        if kind == "use":
            return self.full(self.table.shapes["nodes"][body], plan, names + (body,), other_than)
        if kind == "bool":
            return other_than is not True
        if kind in LEAVES:
            return copy.deepcopy(LEAVES[kind])
        if kind == "unit":
            return {}
        if kind == "int":
            low, high = body.get("min", -9), body.get("max", 99)
            return next(n for n in (3, 1, 2, low, low + 1) if low <= n <= high and n != other_than)
        if kind == "float":
            limits = {"min": -9.0, "max": 99.0} if body == "any" else body
            return next(
                n for n in (0.5, 2.5) if limits["min"] <= n <= limits["max"] and n != other_than
            )
        if kind == "string":
            return "abc"
        if kind == "entry":
            return self.table.entry(body)
        if kind == "entry_set":
            return [self.table.entry(body)]
        if kind == "word":
            return next(word for word in body if word != other_than)
        if kind == "text":
            return json.dumps({"text": "x"}) if self.table.protocol == 769 else {"text": "x"}
        if kind in ("nbt", "typed_nbt"):
            registry = "block_entity_type" if body == "block_entity_type" else "entity_type"
            named = {"block_entity_type": "minecraft:chest"}.get(registry, "minecraft:pig")
            return {"id": named, "a": 1}
        if kind == "bounds":
            return {"min": 1, "max": 2}
        if kind in ("optional", "saved_nbt"):
            return full(body, plan)
        if kind in ("list", "set"):
            return [full(body["item"], rest)]
        if kind == "repeat":
            return [full(body["item"], rest) for _ in range(body["count"])]
        if kind == "multimap":
            return [full(body["item"], rest)]
        if kind == "record":
            return self.record(body, step, rest, names)
        if kind == "map":
            key, inner = self.table.kind(body["key"])
            example = MAPS.get(inner if key == "entry" else key)
            if step is None and example and self.table.kind(body["value"])[0] in ("string", "choice"):
                return dict(example)
            name = "axis" if key == "string" else full(body["key"])
            return {name: full(body["value"], rest)}
        if kind == "keyed_map":
            if step is None:
                if body["value"] == "own":
                    return {"minecraft:repair_cost": 3}
                step = "minecraft:damage"
            return {step: full(self.table.shapes["predicates"][step], rest)}
        if kind == "entry_or_inline":
            if step == "inline":
                return full(body["inline"], rest)
            return self.table.entry(body["registry"])
        if kind == "choice":
            return self.choice(body, step, rest, names)
        if kind == "stack":
            return {"id": "minecraft:stone", "count": 2, "components": {"minecraft:repair_cost": 3}}
        if kind == "wire_stack":
            return full("stack")
        if kind == "slots":
            return [{"slot": 1, "item": full("stack")}]
        raise ValueError(kind)

    def record(self, fields, step, rest, names):
        value = {}
        for field in fields:
            shape, name = field["shape"], field["name"]
            inner = shape["optional"] if optional(shape) else shape
            default = field.get("default")
            recurses = isinstance(inner, dict) and names.count(inner.get("use")) > 1
            if name != step and recurses and (default is not None or optional(shape)):
                continue
            value[name] = self.full(shape, rest if name == step else (), names, default)
        return value

    def choice(self, body, step, rest, names):
        tag = body["tag"]
        if tag == "bool":
            order = body.get("saved", {}).get("order", [1, 0])
            index = order[0] if step is None else int(step)
            return self.full(body["cases"][index], rest, names)
        words = tag["word"] if "word" in tag else self.table.registries["minecraft:" + tag["entry"]]
        index = 0 if step is None else words.index(step)
        value = self.full(body["cases"][index], rest, names)
        return {tag["key"]: words[index], **value}


class Place:
    """One record in a value: where its shape stands in the file and where its value stands."""

    def __init__(self, component, plan, key, shape, owner, inner):
        self.component = component
        self.plan = plan
        self.key = key
        self.shape = shape
        self.owner = owner
        self.inner = inner


def places(table, component):
    """Each place of a component that holds a map with fixed keys."""

    def walk(shape, plan, key, names, owner, inner):
        kind, body = table.kind(shape)
        at = lambda name, shape: Place(component, plan, key, (name, shape), owner, inner)
        if kind == "use":
            if body not in names:
                shape = table.shapes["nodes"][body]
                yield from walk(shape, plan, key, names + (body,), ("nodes", body), ())
        elif kind == "record":
            yield at("record", body)
            for field in body:
                name = field["name"]
                step = inner + (name,)
                yield from walk(field["shape"], plan + (name,), key + (name,), names, owner, step)
        elif kind in ("optional", "saved_nbt"):
            yield from walk(body, plan, key, names, owner, inner)
        elif kind in ("list", "set", "repeat", "multimap"):
            yield from walk(body["item"], plan + ("[]",), key + (0,), names, owner, inner + ("[]",))
        elif kind == "map":
            step = plan + ("{}",)
            yield from walk(body["value"], step, key + (None,), names, owner, inner + ("{}",))
        elif kind == "keyed_map" and body["value"] == "predicate":
            for name, shape in table.shapes["predicates"].items():
                if name not in names:
                    yield from walk(
                        shape, plan + (name,), key + (name,), names + (name,), ("predicates", name), ()
                    )
        elif kind == "entry_or_inline" and body["inline"] and body.get("saved") != "wire_only":
            yield from walk(body["inline"], plan + ("inline",), key, names, owner, inner + ("inline",))
        elif kind == "choice":
            tag = body["tag"]
            if tag == "bool":
                steps = [str(index) for index in range(len(body["cases"]))]
            else:
                steps = tag.get("word") or table.registries["minecraft:" + tag["entry"]]
            for step, case in zip(steps, body["cases"]):
                if tag != "bool":
                    place = Place(component, plan + (step,), key, ("tag", tag["key"]), owner, inner + (step,))
                    yield place
                yield from walk(case, plan + (step,), key, names, owner, inner + (step,))
        elif kind in ("stack", "wire_stack"):
            yield at("stack", None)
        elif kind == "slots":
            yield Place(component, plan, key + (0,), ("slots", None), owner, inner)
        elif kind == "typed_nbt":
            yield at("typed_nbt", None)
        elif kind == "bounds":
            yield at("bounds", None)

    yield from walk(table.shapes["types"][component], (), (), (), ("types", component), ())
