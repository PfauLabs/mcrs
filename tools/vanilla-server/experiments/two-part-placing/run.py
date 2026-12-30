#!/usr/bin/env python3
"""usage: MINECRAFT_EULA=true python3 -I run.py [OUT]"""
import contextlib
import importlib.util
import json
import os
import re
import struct
import sys
import tempfile
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent


def load(name):
    spec = importlib.util.spec_from_file_location(name, HERE.parent / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


harness, bot = load("harness"), load("bot")
PORT = int(os.environ.get("VANILLA_PORT", "25573"))
VERSION = json.loads((harness.ROOT / "assets/minecraft/version.json").read_text())
PROTOCOL = VERSION["protocol_version"]
PACKETS = harness.ROOT / f"assets/mcrs/protocol_translation/{PROTOCOL}/packets.json"
TARGET = (0, -60, 0)
LOOKS = {
    "south": (0, (-1, 0, 0), (0, 0, 1)),
    "west": (90, (0, 0, -1), (-1, 0, 0)),
    "north": (180, (1, 0, 0), (0, 0, -1)),
    "east": (-90, (0, 0, 1), (1, 0, 0)),
}
FACES = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)]
SIDES = {"up": (0, 1, 0), "left": (-1, 0, 0), "right": (1, 0, 0), "back": (0, 0, -1)}
DOOR = {
    f"0 {y} 0": [f"oak_door[half={half},hinge={hinge},facing=$look]" for hinge in ("left", "right")]
    for y, half in enumerate(("lower", "upper"))
}


class Placer(bot.Bot):
    def __init__(self, out):
        super().__init__(PORT, PROTOCOL, json.loads(PACKETS.read_text()), out, "placer")
        self.news = threading.Condition()
        self.seen = []

    def handle(self, packet, known_packs):
        state = self.state
        super().handle(packet, known_packs)
        if state == bot.PLAY and self.state == bot.PLAY:
            with self.news:
                self.seen.append(self.name_of(packet))
                self.news.notify_all()

    def listen(self):
        self.hello()
        try:
            while True:
                for packet in self.receive():
                    self.handle(packet, False)
        except (EOFError, OSError):
            pass

    def click(self, yaw, at, face, cursor, sequence):
        with self.news:
            self.seen.clear()
        self.send("move_player_rot", struct.pack(">ffB", yaw, 0.0, 1))
        x, y, z = at
        pos = (x & 0x3FFFFFF) << 38 | (z & 0x3FFFFFF) << 12 | y & 0xFFF
        body = bot.varint(0) + struct.pack(">Q", pos) + bot.varint(face)
        body += struct.pack(">fff??", *cursor, False, False) + bot.varint(sequence)
        self.send("use_item_on", body)
        with self.news:
            if not self.news.wait_for(lambda: any(n == "block_changed_ack" for n, _ in self.seen), 10):
                raise SystemExit("no acknowledgement")
            return list(self.seen)


def turn(look, vector):
    _, right, forward = LOOKS[look]
    r, up, f = vector
    x, y, z = (r * a + f * b for a, b in zip(right, forward))
    return x, y + up, z


def cell(look, key):
    offset = turn(look, [int(n) for n in key.split()])
    return tuple(a + b for a, b in zip(TARGET, offset))


def text(at):
    return " ".join(str(n) for n in at)


def test(server, condition):
    return "passed" in server.ask(f"execute if {condition}", r"(Test passed|Test failed)").group(1)


def level_events(look, seen, cells):
    names = {cell(look, key): key for key in cells}
    found = []
    for name, body in seen:
        if name == "level_event":
            kind, pos = struct.unpack_from(">iq", body)
            y, z = pos & 0xFFF, pos >> 12 & 0x3FFFFFF
            at = (pos >> 38, (y ^ 0x800) - 0x800, (z ^ 0x2000000) - 0x2000000)
            found.append([kind, names.get(at, text(at))])
    return found


def run_case(server, placer, case, look, sequence):
    x, y, z = TARGET
    lines = [
        f"fill {x - 2} {y} {z - 2} {x + 2} {y + 2} {z + 2} air strict",
        f"fill {x - 2} {y - 1} {z - 2} {x + 2} {y - 1} {z + 2} stone strict",
        "kill @e[type=!player]",
        f"gamemode {case.get('mode', 'creative')} placer",
        f"item replace entity placer weapon.mainhand with {case['item']}",
    ]
    for key, state in case["blocks"].items():
        lines.append(f"setblock {text(cell(look, key))} {state.replace('$look', look)} strict")
    server.run(*lines)
    server.ask("scoreboard players set placer ready 1", r"Set \[ready\]")
    click = [a + b for a, b in zip(TARGET, turn(look, case.get("click", (0, -1, 0))))]
    r, up, f = case["cursor"]
    dx, _, dz = turn(look, (r - 0.5, 0, f - 0.5))
    face = FACES.index(turn(look, SIDES[case.get("face", "up")]))
    seen = placer.click(LOOKS[look][0], click, face, (0.5 + dx, up, 0.5 + dz), sequence)
    cells = case.get("cells", DOOR)
    entry = {}
    for key, states in cells.items():
        states = [state.replace("$look", look) for state in states]
        at = text(cell(look, key))
        found = (state for state in states if test(server, f"block {at} {state}"))
        entry[key] = next(found, "another block")
    if "mode" in case:
        held = f"items entity placer weapon.mainhand {case['item']}"
        entry["level_events"] = level_events(look, seen, cells)
        entry["item_dropped"] = test(server, "entity @e[type=item]")
        entry["item_used"] = not test(server, held)
    return entry


def hinge(entry):
    hinges = {side for side in ("left", "right") for state in entry.values() if f"hinge={side}" in state}
    both = all("oak_door" in state for state in entry.values())
    return hinges.pop() if both and len(hinges) == 1 else entry


@contextlib.contextmanager
def frozen_world(jar, prefix):
    with tempfile.TemporaryDirectory(prefix=prefix) as work:
        work = Path(work)
        (work / "eula.txt").write_text("eula=true\n")
        (work / "server.properties").write_text(
            f"""online-mode=false
white-list=false
server-ip=127.0.0.1
server-port={PORT}
level-type=minecraft\\:flat
generate-structures=false
network-compression-threshold=-1
spawn-protection=0
gamemode=creative
view-distance=3
simulation-distance=3
pause-when-empty-seconds=-1
"""
        )
        server = harness.Server(jar, work, "1G")
        try:
            server.wait(r"Done \(", 300)
            server.ask("gamerule spawn_mobs false", r"spawn_mobs")
            server.ask("scoreboard objectives add ready dummy", r"objective")
            placer = Placer(os.devnull)
            threading.Thread(target=placer.listen, daemon=True).start()
            server.wait(r"placer joined the game", 60)
            server.ask("tp placer 3.5 -60 3.5 0 0", r"Teleported")
            server.ask("tick freeze", r"frozen")
            time.sleep(5)
            yield server, placer
        finally:
            server.stop()


def run(jar, cases):
    recording, sequence = {}, 0
    with frozen_world(jar, "two-part-placing-") as (server, placer):
        for case in cases:
            looks = {}
            for look in case.get("looks", LOOKS):
                sequence += 1
                entry = run_case(server, placer, case, look, sequence)
                looks[look] = entry if "cells" in case else hinge(entry)
            recording[case["name"]] = looks
    return recording


def main():
    jar = harness.server_jar(PORT)
    recording = run(jar, json.loads((HERE / "cases.json").read_text()))
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE / "recording.json"
    rows = (f"  {json.dumps(name)}: {json.dumps(looks)}" for name, looks in recording.items())
    out.write_text("{\n" + ",\n".join(rows) + "\n}\n")


if __name__ == "__main__":
    main()
