"""Compares the entity data of two captures by entity type.

usage: python3 -I entities.py CAP_769 CAP_770

For each entity type that both captures spawn, or that one of them spawns, it prints each index of
set_entity_data whose serializer or value differs, and each slot of set_equipment that differs.
"""
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("wire", os.path.join(HERE, "wire.py"))
wire = importlib.util.module_from_spec(spec)
spec.loader.exec_module(wire)


def facts(protocol, cap):
    wire.load(protocol)
    types, out = {}, {}
    table = os.path.join(wire.ROOT, str(protocol), "packets.json")
    for _, state, direction, name, body in wire.decode.packets(protocol, table, cap):
        if state != "play" or not direction or name not in ("add_entity", "add_experience_orb", "set_entity_data", "set_equipment"):
            continue
        value = wire.read(protocol, name, body)
        if name == "add_entity":
            types[value[0]] = wire.REGISTRIES[protocol]["minecraft:entity_type"][value[2]][10:]
            out.setdefault(types[value[0]], {})
        elif name == "add_experience_orb":
            print(protocol, name, value)
        elif name == "set_entity_data":
            for index, kind, data in value[1]:
                out.setdefault(types.get(value[0], "?"), {})["%02d" % index] = [wire.SERIALIZERS[protocol][kind], kind, data]
        else:
            for slot, item in value[1]:
                out.setdefault(types.get(value[0], "?"), {})["slot %d" % slot] = item
    return out


old, new = facts(769, sys.argv[1]), facts(770, sys.argv[2])
for kind in sorted(set(old) | set(new)):
    a, b = old.get(kind), new.get(kind)
    if a is None or b is None:
        print(kind, "only in", 770 if a is None else 769, json.dumps(b if a is None else a))
        continue
    for index in sorted(set(a) | set(b)):
        if a.get(index) != b.get(index):
            print("%-20s %-8s 769 %-60s 770 %s" % (kind, index, json.dumps(a.get(index)), json.dumps(b.get(index))))
