"""Asks each release of the game what an absent field of an item component means."""

import argparse
import copy
import json
import os
import re
import subprocess
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor

from shapes import ROOT, Table, Values, optional, places

HERE = os.path.dirname(os.path.abspath(__file__))
RUN = os.path.join(HERE, "..", "no-registry", "run.sh")
FIXTURE = os.path.join(ROOT, "docs", "spec", "fixtures", "item-component-absent-fields.json")
PROTOCOLS = range(769, 779)
JOBS = 3
ABSENT = object()
FIXED = {
    "stack": {"id": [], "count": [1], "components": [{}]},
    "slots": {"slot": [], "item": []},
    "typed_nbt": {"id": []},
    "bounds": {"min": [], "max": []},
}
SOUNDS = {
    "types/minecraft:consumable/sound": "minecraft:entity.generic.eat",
    "types/minecraft:equippable/equip_sound": "minecraft:item.armor.equip_generic",
    "types/minecraft:equippable/shearing_sound": "minecraft:item.shears.snip",
}
EMPTY_MAPS = (
    "types/minecraft:bees/[]/entity_data",
    "types/minecraft:trim/material/inline/override_armor_assets",
    "types/minecraft:provides_trim_material/inline/override_armor_assets",
    "types/minecraft:provides_trim_material/1/inline/override_armor_assets",
)
CANDIDATES = {**SOUNDS, **{address: {} for address in EMPTY_MAPS}}
OTHER_FORM = (
    "types/minecraft:can_break/predicates",
    "types/minecraft:can_place_on/predicates",
    "types/minecraft:profile/1/id",
    "types/minecraft:profile/1/name",
)


def address(place, name):
    return "/".join((*place.owner, *place.inner, name))


def target(value, key):
    for step in key:
        value = next(iter(value.values())) if step is None else value[step]
    return value


def with_field(full, key, name, field):
    value = copy.deepcopy(full)
    holder = target(value, key)
    if field is ABSENT:
        holder.pop(name)
    else:
        holder[name] = copy.deepcopy(field)
    return value


def with_holder(full, key, holder):
    if not key:
        return holder
    value = copy.deepcopy(full)
    outer = target(value, key[:-1])
    outer[next(iter(outer)) if key[-1] is None else key[-1]] = holder
    return value


class Group:
    """The values of one place: the full value, then the values of each question."""

    def __init__(self, place, full):
        self.place = place
        self.values = [full]
        self.questions = []

    def ask(self, kind, name, field, values):
        self.questions.append((kind, name, field, len(self.values), len(values)))
        self.values += values


def groups(table):
    values = Values(table)
    for component, shape in table.shapes["types"].items():
        if isinstance(shape, dict) and shape.get("saved") == "none":
            continue
        for place in places(table, component):
            full = values.full(shape, place.plan)
            group = Group(place, full)
            holder = target(full, place.key)
            kind, body = place.shape
            names = {body: []} if kind == "tag" else FIXED.get(kind, {})
            for name, wanted in names.items():
                asked = [with_field(full, place.key, name, value) for value in (*wanted, ABSENT)]
                group.ask("fixed", name, wanted, asked)
            for field in body if kind == "record" else ():
                name, default = field["name"], field.get("default")
                wanted = [CANDIDATES[address(place, name)]] if address(place, name) in CANDIDATES else []
                if isinstance(default, dict) and "field" in default:
                    wanted = [holder[default["field"]]]
                elif default is not None:
                    wanted = [default]
                asked = [with_field(full, place.key, name, value) for value in (*wanted, ABSENT)]
                group.ask("field", name, {**field, "wanted": wanted}, asked)
                if isinstance(holder[name], dict):
                    asked = [{name: {}}, {}]
                    group.ask("empty", name, field, [with_holder(full, place.key, one) for one in asked])
                if place.inner[-1:] == ("1",):
                    continue
                forms = [("value", holder[name])]
                if isinstance(holder[name], list):
                    forms.append(("item", holder[name][0]))
                for form, bare in forms:
                    asked = [{name: [bare] if form == "item" else bare}, bare]
                    group.ask(form, name, field, [with_holder(full, place.key, one) for one in asked])
            yield group


def ask(release, work, asked):
    cases = os.path.join(work, f"cases-{release}.json")
    out = os.path.join(work, f"out-{release}.jsonl")
    with open(cases, "w") as handle:
        json.dump(asked, handle)
    subprocess.run([RUN, release, cases, out, os.path.join(HERE, "AbsentFields.java")], check=True)
    with open(out) as handle:
        return [json.loads(line) for line in handle]


def equal(rows, left, right):
    root = lambda index: rows[index].get("same", index)
    text = lambda row: re.sub(r"@[0-9a-f]+", "", row["text"])
    form = lambda row: (row.get("nbt"), row.get("wire"))
    if "text" not in rows[left] or "text" not in rows[right]:
        return False
    held = root(left) == root(right) or text(rows[left]) == text(rows[right])
    return held and form(rows[left]) == form(rows[right])


def meaning(place, name, field, held, matches):
    """The meaning of the absent field, as the keys of a row of the fixture."""
    if not held:
        return {"absent": "required"}
    if address(place, name) in OTHER_FORM:
        return {"absent": "other_form"}
    if matches:
        default = field.get("default", field["wanted"][0])
        return {"absent": "default", "default": default}
    if optional(field["shape"]) and "default" not in field:
        return {"absent": "none"}
    raise SystemExit(f"no known value for the absent field {address(place, name)}")


def stated(field):
    """The meaning of the absent field in the shape table."""
    if "default" in field:
        return {"absent": "default", "default": field["default"]}
    return {"absent": "none" if optional(field["shape"]) else "required"}


def measure(protocol, work):
    table = Table(protocol)
    asked = list(groups(table))
    cases = [{"type": group.place.component, "values": group.values} for group in asked]
    fields, kinds, bare, held = {}, {}, {}, {}
    for group, answer in zip(asked, ask(table.release, work, cases)):
        place, rows = group.place, answer["rows"]
        if "text" not in rows[0]:
            raise SystemExit(f"{table.release} refuses {json.dumps(group.values[0])}: {rows[0]}")
        for kind, name, field, first, count in group.questions:
            last = first + count - 1
            same = count > 1 and equal(rows, first, last)
            if kind == "field":
                found = meaning(place, name, field, "text" in rows[last], same)
                known = fields.setdefault(address(place, name), (place, name, field, found))
                if known[3] != found:
                    raise SystemExit(f"two meanings of {address(place, name)} in {table.release}")
                if found["absent"] == "none":
                    held[address(place, name)] = changed(rows[0]["text"], rows[last]["text"])
            elif kind == "fixed":
                shape = place.shape[0]
                found = {"absent": "required" if "text" not in rows[last] else "none"}
                if same:
                    found = {"absent": "default", "default": field[0]}
                if kinds.setdefault((shape, name if shape != "tag" else "tag"), found) != found:
                    raise SystemExit(f"two meanings of {name} of {shape} in {table.release}")
            elif kind == "empty":
                if same and fields[address(place, name)][3] == {"absent": "required"}:
                    fields[address(place, name)][3].update(absent="empty_bare")
            else:
                known = bare.get((address(place, name), kind), (place, name, kind))
                bare[address(place, name), kind] = known if same else None
    bare = {address: found for (address, _), found in bare.items() if found}
    return {"fields": fields, "kinds": kinds, "bare": bare, "held": held, "table": table}


def changed(full, absent):
    at = next((n for n, (a, b) in enumerate(zip(full, absent)) if a != b), len(absent))
    start = max(absent.rfind(mark, 0, at) for mark in ",[{(") + 1
    return absent[start : start + 60]


def ranges(protocols):
    first = last = None
    for protocol in sorted(protocols):
        if first is not None and protocol != last + 1:
            yield [first, last]
            first = None
        first = protocol if first is None else first
        last = protocol
    yield [first, last]


def rows(measured, section, describe):
    found = defaultdict(list)
    for protocol, results in measured.items():
        for key, value in results[section].items():
            found[json.dumps(describe(key, value))].append(protocol)
    for text, protocols in found.items():
        for span in ranges(protocols):
            row = json.loads(text)
            meaning = {key: row.pop(key) for key in ("absent", "default", "bare", "item") if key in row}
            yield {**row, "protocols": span, **meaning}


def place_of(place):
    return {"in": place.owner[0], "name": place.owner[1]}


def fixture(measured):
    field = lambda _, f: {**place_of(f[0]), "path": [*f[0].inner, f[1]], **f[3]}
    kind = lambda key, found: {"kind": key[0], "field": key[1], **found}
    item = lambda b: {"item": True} if b[2] == "item" else {}
    bare = lambda _, b: {**place_of(b[0]), "path": list(b[0].inner), "bare": b[1], **item(b)}
    order = lambda row: (row["in"], row["name"], row["path"], row["protocols"])
    return {
        "kinds": sorted(rows(measured, "kinds", kind), key=lambda row: (row["kind"], row["field"])),
        "bare": sorted(rows(measured, "bare", bare), key=order),
        "fields": sorted(rows(measured, "fields", field), key=order),
    }


def write(sections):
    parts = []
    for name, lines in sections.items():
        body = ",\n".join("    " + json.dumps(line) for line in lines)
        parts.append(f'  "{name}": [\n{body}\n  ]')
    with open(FIXTURE, "w") as handle:
        handle.write("{\n" + ",\n".join(parts) + "\n}\n")


def differences(results):
    for key, (place, name, field, found) in results["fields"].items():
        table = stated(field)
        if found == {"absent": "empty_bare"} and bare_of(results["table"], place) == name:
            continue
        if table != found:
            yield f"{key}: the table says {json.dumps(table)}, the game says {json.dumps(found)}"
    for key, (place, name, _) in results["bare"].items():
        if bare_of(results["table"], place) != name:
            yield f"{key}: the table does not say that the value can be the bare field"


def bare_of(table, place):
    shape = table.shapes[place.owner[0]][place.owner[1]]
    for step in place.inner:
        kind, body = table.kind(shape)
        while kind in ("optional", "saved_nbt"):
            shape = body
            kind, body = table.kind(shape)
        if kind == "record":
            shape = table.field(body, step)["shape"]
        elif kind == "choice":
            tag = body["tag"]
            words = [] if tag == "bool" else tag.get("word") or table.registries["minecraft:" + tag["entry"]]
            shape = body["cases"][int(step) if tag == "bool" else words.index(step)]
        else:
            shape = body.get("item") or body.get("value") or body.get("inline")
    while isinstance(shape, dict) and ("optional" in shape or "saved_nbt" in shape):
        shape = shape.get("optional") or shape["saved_nbt"]
    return shape.get("bare")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("work")
    work = parser.parse_args().work
    os.makedirs(work, exist_ok=True)
    with ThreadPoolExecutor(JOBS) as pool:
        found = pool.map(lambda protocol: measure(protocol, work), PROTOCOLS)
        measured = dict(zip(PROTOCOLS, found))
    write(fixture(measured))
    for protocol, results in measured.items():
        lines = list(differences(results))
        print(f"{protocol}: {len(results['fields'])} fields, {len(lines)} differences", *lines, sep="\n  ")
    with open(os.path.join(work, "held.txt"), "w") as handle:
        for protocol, results in measured.items():
            for key, text in results["held"].items():
                handle.write(f"{protocol} {key} {text}\n")


if __name__ == "__main__":
    main()
