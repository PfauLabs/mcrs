#!/usr/bin/env python3
"""usage: MINECRAFT_EULA=true python3 -I run.py [OUT]"""
import importlib.util
import json
import re
import sys
from itertools import product
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("placing", HERE.parent / "two-part-placing/run.py")
placing = importlib.util.module_from_spec(spec)
spec.loader.exec_module(placing)

TURNS = {"look": (0, 0, 1), "back": (0, 0, -1), "left": (-1, 0, 0), "right": (1, 0, 0)}
FACES = TURNS | {"up": (0, 1, 0), "down": (0, -1, 0)}
COPPER = [f"{wax}{age}copper_chest" for wax in ("", "waxed_") for age in ("", "exposed_", "weathered_", "oxidized_")]
BLOCKS = ["air", "stone", "short_grass", "chest", "trapped_chest", "ender_chest", *COPPER]
TYPES = ("single", "left", "right")
REGISTRIES = json.loads((placing.harness.ROOT / "assets/mcrs/reports/registries.json").read_text())
MENUS = {entry["protocol_id"]: name for name, entry in REGISTRIES["minecraft:menu"]["entries"].items()}
SNEAK = {True: bytes([32]), False: bytes([0])}


def direction(look, turn):
    vector = placing.turn(look, TURNS[turn])
    return next(name for name, (_, _, forward) in placing.LOOKS.items() if forward == vector)


def world(look, state):
    return re.sub(r"\$(\w+)", lambda m: direction(look, m.group(1)), state)


def at(look, key):
    return placing.text(placing.cell(look, key))


def tests(server, conditions):
    start = len(server.lines)
    server.run(*(f"execute if {condition}" for condition in conditions))
    server.ask("scoreboard players add placer ready 1", r"\[ready\]")
    found = [line for line in server.lines[start:] if re.search(r"Test (passed|failed)", line)]
    if len(found) != len(conditions):
        raise SystemExit(f"{len(found)} answers to {len(conditions)} conditions: {conditions[0]}")
    return ["passed" in line for line in found]


def read(server, look, key):
    cell = at(look, key)
    block = BLOCKS[tests(server, [f"block {cell} {b}" for b in BLOCKS]).index(True)]
    if "chest" not in block:
        return block
    words = [f"facing=${turn}" for turn in TURNS]
    words += [f"type={kind}" for kind in TYPES if block != "ender_chest"]
    words.append("waterlogged=true")
    answers = tests(server, [f"block {cell} {block}[{world(look, word)}]" for word in words])
    return f"{block}[{','.join(word for word, answer in zip(words, answers) if answer)}]"


def click(server, placer, look, step, sequence):
    server.run(f"item replace entity placer weapon.mainhand with {step['item']}")
    server.ask("scoreboard players add placer ready 1", r"\[ready\]")
    target, face = [int(n) for n in step["click"].split()], FACES[step["face"]]
    cursor = [0.5 + n / 2 for n in placing.turn(look, face)]
    placer.send("player_input", SNEAK[step.get("sneak", False)])
    return placer.click(
        placing.LOOKS[look][0],
        placing.cell(look, step["click"]),
        placing.FACES.index(placing.turn(look, face)),
        cursor,
        sequence,
    )


def run_case(server, placer, case, look, sequence):
    x, y, z = placing.TARGET
    server.run(
        f"fill {x - 2} {y} {z - 2} {x + 2} {y + 2} {z + 2} air strict",
        f"fill {x - 2} {y - 1} {z - 2} {x + 2} {y - 1} {z + 2} stone strict",
        "kill @e[type=!player]",
    )
    for key, state in case["blocks"].items():
        server.run(f"setblock {at(look, key)} {world(look, state)} strict")
    if "item" in case:
        click(server, placer, look, case, sequence)
    for key, state in case.get("set", []):
        server.run(f"setblock {at(look, key)} {world(look, state)}")
    entry = {key: read(server, look, key) for key in case["read"]}
    if "open" in case:
        step = {"item": "stick", "click": case["open"], "face": "up"}
        screens = [body for name, body in click(server, placer, look, step, sequence) if name == "open_screen"]
        entry["menu"] = [MENUS[body[1]] for body in screens]
    if "items" in case:
        entry["items"] = tests(server, [f"items block {at(look, key)} container.* *" for key in case["items"]])
    return entry


def looks(server, placer, case, sequence):
    entries = {look: run_case(server, placer, case, look, sequence) for look in placing.LOOKS}
    first = next(iter(entries.values()))
    return first if all(entry == first for entry in entries.values()) else entries


def copper(item, neighbour):
    return {
        "item": item,
        "blocks": {"-1 0 0": f"{neighbour}[facing=$back]"},
        "click": "0 -1 0",
        "face": "up",
        "read": ["-1 0 0", "0 0 0"],
    }


def main():
    jar = placing.harness.server_jar(placing.PORT)
    cases = json.loads((HERE / "cases.json").read_text())
    recording, table, sequence = {}, {}, 0
    with placing.frozen_world(jar, "chest-pairs-") as (server, placer):
        for case in cases:
            sequence += 1
            recording[case["name"]] = looks(server, placer, case, sequence)
        for item, neighbour in product(COPPER, COPPER):
            sequence += 1
            entry = run_case(server, placer, copper(item, neighbour), "south", sequence)
            old, new = entry.values()
            if (old.partition("[")[2], new.partition("[")[2]) != ("facing=$back,type=right]", "facing=$back,type=left]"):
                raise SystemExit(f"{item} next to {neighbour}: {entry}")
            table.setdefault(item, {})[neighbour] = [new.partition("[")[0], old.partition("[")[0]]
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE / "recording.json"
    rows = [f"  {json.dumps(name)}: {json.dumps(entry)}" for name, entry in recording.items()]
    rows += [f"  {json.dumps('place ' + item + ' next to')}: {json.dumps(row)}" for item, row in table.items()]
    out.write_text("{\n" + ",\n".join(rows) + "\n}\n")


if __name__ == "__main__":
    main()
