#!/usr/bin/env python3
"""usage: MINECRAFT_EULA=true python3 -I run.py [OUT]"""
import json
import math
import os
import re
import shutil
import socket
import subprocess
import sys
import threading
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
PORT = int(os.environ.get("VANILLA_PORT", "25571"))
TICKS = 200
SPACING = 32
ROW = 8
MARGIN = 8
STOP = 5
NEAR = 2.5
WALKER = "minecraft:wandering_trader"


def place(index, arena):
    row, column = divmod(index, ROW)
    return (MARGIN + column * SPACING, arena.get("base_y", -40), MARGIN + row * SPACING)


def moved(at, by):
    return " ".join(str(a + b) for a, b in zip(at, by))


def fill(origin, entry):
    low, high, state = entry
    return f"fill {moved(origin, low)} {moved(origin, high)} {state}"


def functions(spec):
    setup = ["scoreboard players set #now paths 0"]
    tick = ["scoreboard players add #now paths 1"]
    for index, arena in enumerate(spec["arenas"]):
        origin = place(index, arena)
        tag = f"walker{index}"
        for entry in spec["templates"].get(arena["template"], []) + arena["fills"]:
            setup.append(fill(origin, entry))
        x, y, z = (a + b for a, b in zip(origin, arena["start"]))
        attributes = ",".join(
            f'{{id:"{name}",base:{value}d}}'
            for name, value in arena.get("attributes", {}).items()
        )
        target = ",".join(str(a + b) for a, b in zip(origin, arena["target"]))
        setup.append(
            f"summon {WALKER} {x}.5 {y} {z}.5 "
            f'{{Tags:["{tag}"],wander_target:[I;{target}],Silent:1b,'
            f"attributes:[{attributes}]}}"
        )
        walker = f"@e[type={WALKER},tag={tag},limit=1]"
        tick.append(
            f"execute if entity {walker} run data modify storage paths:log {tag} "
            f"append from entity {walker} Pos"
        )
        for number, event in enumerate(arena.get("events", [])):
            name = f"{tag}_{number}"
            box = f"x={origin[0] + event['when_x']},y={origin[1]},z={origin[2]},dx=20,dy=3,dz=0"
            due = f"execute if score {name} paths matches 0 run"
            tick += [
                f"execute if score {name} paths matches 0.. "
                f"run scoreboard players remove {name} paths 1",
                f"execute unless score {name} paths matches -5.. "
                f"if entity @e[type={WALKER},tag={tag},{box}] "
                f"run scoreboard players set {name} paths {event['after']}",
                f"{due} {fill(origin, event['fill'])}",
                f"execute if score {name} paths matches 0 store result storage paths:log "
                f"{name} int 1 run scoreboard players get #now paths",
            ]
    return setup, tick


def write_world(work, spec):
    shutil.rmtree(work, ignore_errors=True)
    pack = work / "world/datapacks/paths"
    (pack / "data/paths/function").mkdir(parents=True)
    (pack / "data/minecraft/tags/function").mkdir(parents=True)
    meta = {"description": "Arenas for mob paths", "min_format": 129, "max_format": 129}
    (pack / "pack.mcmeta").write_text(json.dumps({"pack": meta}))
    setup, tick = functions(spec)
    (pack / "data/paths/function/setup.mcfunction").write_text("\n".join(setup) + "\n")
    (pack / "data/paths/function/tick.mcfunction").write_text("\n".join(tick) + "\n")
    tag = pack / "data/minecraft/tags/function/tick.json"
    tag.write_text(json.dumps({"values": ["paths:tick"]}))
    (work / "eula.txt").write_text("eula=true\n")
    (work / "server.properties").write_text(
        f"""online-mode=false
server-ip=127.0.0.1
server-port={PORT}
level-seed=42
level-type=minecraft\\:flat
generate-structures=false
spawn-monsters=false
spawn-animals=false
difficulty=normal
pause-when-empty-seconds=-1
enable-rcon=false
enable-query=false
"""
    )


class Server:
    def __init__(self, jar, work):
        self.lines = []
        self.ended = False
        self.news = threading.Condition()
        self.process = subprocess.Popen(
            ["java", "-Xmx2G", "-jar", str(jar), "nogui"],
            cwd=work,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.process.stdout:
            with self.news:
                self.lines.append(line.rstrip("\n"))
                self.news.notify_all()
        with self.news:
            self.ended = True
            self.news.notify_all()

    def ask(self, command, pattern, seconds=60):
        with self.news:
            start = len(self.lines)
            if command:
                self.process.stdin.write(command + "\n")
                self.process.stdin.flush()

            def answer():
                return next(filter(None, (re.search(pattern, x) for x in self.lines[start:])), None)

            self.news.wait_for(lambda: self.ended or answer(), seconds)
            found = answer()
            if not found:
                raise SystemExit("\n".join(self.lines[-20:]) + f"\nno {pattern!r} after {command!r}")
            return found

    def stop(self):
        if self.process.poll() is None:
            self.process.stdin.write("stop\n")
            self.process.stdin.flush()
            try:
                self.process.wait(30)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()

    def storage(self, key):
        answer = self.ask(
            f"data get storage paths:log {key}",
            r"has the following contents: (.*)|(Found no elements)",
        )
        return answer.group(1)


def first_walk(points, target):
    for index in range(1, len(points) - STOP):
        rests = points[index] != points[0] and all(
            point == points[index] for point in points[index : index + STOP]
        )
        if rests or math.dist(points[index], target) < NEAR:
            return points[: index + 1]
    return points


def record(server, index, arena):
    origin = place(index, arena)
    text = server.storage(f"walker{index}") or ""
    numbers = [float(n) for n in re.findall(r"(-?\d+(?:\.\d+)?(?:E-?\d+)?)d", text)]
    points = [
        [value - base for value, base in zip(numbers[i : i + 3], origin)]
        for i in range(0, len(numbers), 3)
    ]
    cells = []
    for point in first_walk(points, [a + b for a, b in zip(arena["target"], (0.5, 0, 0.5))]):
        cell = [math.floor(value) for value in point]
        if not cells or cells[-1] != cell:
            cells.append(cell)
    columns = {(cell[0], cell[2]) for cell in cells}
    entry = {
        "passes": [name for name, at in arena["marks"].items() if tuple(at) in columns],
        "cells": cells,
    }
    if "events" in arena:
        ticks = [server.storage(f"walker{index}_{n}") for n in range(len(arena["events"]))]
        entry["events"] = [tick and int(tick) for tick in ticks]
        entry["x"] = [round(point[0], 4) for point in points]
    return entry


def run(spec, work, jar):
    server = Server(jar, work)
    try:
        server.ask(None, r"Done \(", 300)
        end = (len(spec["arenas"]) // ROW + 1) * SPACING - 1
        for x in range(0, ROW * SPACING, 128):
            server.ask(f"forceload add {x} 0 {x + 127} {end}", r"force load|forced loaded|No chunks")
        for command, answer in [
            ("scoreboard objectives add paths dummy", r"objective"),
            ("time set day", r"time"),
            ("tick sprint 200t", r"Sprint completed"),
            ("tick freeze", r"frozen"),
            ("function paths:setup", r"paths:setup"),
            (f"tick sprint {TICKS}t", r"Sprint completed"),
        ]:
            server.ask(command, answer, 240)
        return {
            arena["name"]: record(server, index, arena)
            for index, arena in enumerate(spec["arenas"])
        }
    finally:
        server.stop()


def main():
    if os.environ.get("MINECRAFT_EULA") != "true":
        raise SystemExit("read https://aka.ms/MinecraftEULA and set MINECRAFT_EULA=true")
    with socket.socket() as probe:
        if probe.connect_ex(("127.0.0.1", PORT)) == 0:
            raise SystemExit(f"port {PORT} is in use, set VANILLA_PORT")
    spec = json.loads((HERE / "arenas.json").read_text())
    fetch = [str(ROOT / "tools/vanilla-server/run.sh"), "fetch"]
    jar = Path(subprocess.run(fetch, check=True, stdout=subprocess.PIPE, text=True).stdout.strip())
    work = jar.parent / "mob-paths"
    write_world(work, spec)
    recording = run(spec, work, jar)
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE / "recording.json"
    rows = (f"  {json.dumps(name)}: {json.dumps(entry)}" for name, entry in recording.items())
    out.write_text("{\n" + ",\n".join(rows) + "\n}\n")
    for name, entry in recording.items():
        print(name, entry["passes"], entry["cells"][-1:], entry.get("events", ""))


if __name__ == "__main__":
    main()
