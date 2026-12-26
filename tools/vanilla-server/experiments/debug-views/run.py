#!/usr/bin/env python3
"""usage: MINECRAFT_EULA=true python3 -I run.py [OUT]"""
import importlib.util
import json
import os
import shutil
import struct
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
spec = importlib.util.spec_from_file_location("harness", HERE.parent / "harness.py")
harness = importlib.util.module_from_spec(spec)
spec.loader.exec_module(harness)
spec = importlib.util.spec_from_file_location("bot", HERE.parent / "translation-776/bot.py")
bot = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bot)
PORT = int(os.environ.get("VANILLA_PORT", "25572"))
REPORTS = ROOT / "assets/mcrs/reports"
REGISTRIES = json.loads((REPORTS / "registries.json").read_text())
SUBSCRIPTIONS = {
    name.removeprefix("minecraft:"): entry["protocol_id"]
    for name, entry in REGISTRIES["minecraft:debug_subscription"]["entries"].items()
}
GOALS = SUBSCRIPTIONS["goal_selectors"]
PATHS = SUBSCRIPTIONS["entity_paths"]
PROTOCOL = json.loads((ROOT / "assets/minecraft/version.json").read_text())["protocol_version"]
PACKETS = json.loads((ROOT / f"assets/mcrs/protocol_translation/{PROTOCOL}/packets.json").read_text())
NAME = "Viewer"
WALKER = "minecraft:wandering_trader"
WALKER_ID = REGISTRIES["minecraft:entity_type"]["entries"][WALKER]["protocol_id"]
SETS = ("nodes", "open", "closed", "targets")


class Reader:
    def __init__(self, data):
        self.data = data
        self.at = 0

    def take(self, count):
        self.at += count
        return self.data[self.at - count : self.at]

    def fields(self, form):
        return struct.unpack(f">{form}", self.take(struct.calcsize(f">{form}")))

    def varint(self):
        value, self.at = bot.read_varint(self.data, self.at)
        return value

    def string(self):
        value, self.at = bot.read_string(self.data, self.at)
        return value

    def list(self, read):
        return [read() for _ in range(self.varint())]

    def block(self):
        packed = self.fields("Q")[0]
        parts = (packed >> 38, 26), (packed & 0xFFF, 12), (packed >> 12 & 0x3FFFFFF, 26)
        return [value - (1 << bits) if value >> (bits - 1) else value for value, bits in parts]

    def node(self):
        x, y, z, walked, malus, closed = self.fields("iiiff?")
        kind = self.varint()
        return {
            "at": [x, y, z],
            "walked": walked,
            "malus": malus,
            "closed": closed,
            "type": kind,
            "cost": self.fields("f")[0],
        }

    def path(self):
        reached, following = self.fields("?i")
        value = {"reached": reached, "next": following, "target": self.block()}
        for name in SETS:
            value[name] = self.list(self.node)
        value["distance"] = self.fields("f")[0]
        value["countdown"] = self.varint()
        return value

    def goal(self):
        priority, running = self.varint(), self.fields("?")[0]
        return {"priority": priority, "running": running, "name_length": len(self.string())}


class Client(bot.Bot):
    def __init__(self):
        language, view_distance, chat, colors = bot.string("en_us"), b"\x08", bot.varint(0), b"\x01"
        skin, hand, filtering, listing, particles = b"\x7f", bot.varint(1), b"\x00", b"\x01", bot.varint(0)
        options = language + view_distance + chat + colors + skin + hand + filtering + listing + particles
        super().__init__(PORT, PROTOCOL, PACKETS, os.devnull, NAME, client_information=options)
        self.events = []
        self.walker = None
        self.closed = False

    def login(self):
        self.hello()
        self.pump(30, lambda: self.state == bot.PLAY)
        if self.state != bot.PLAY:
            raise SystemExit("the client did not join")

    def pump(self, seconds, until=lambda: False):
        end = time.monotonic() + seconds
        while not self.closed and time.monotonic() < end:
            try:
                for received in self.receive():
                    self.handle(received, True)
                    if until():
                        return
            except (EOFError, ConnectionError):
                self.closed = True

    def handle(self, received, known_packs):
        if self.state == bot.PLAY:
            self.observe(*self.name_of(received))
        super().handle(received, known_packs)

    def observe(self, name, body):
        reader = Reader(body)
        if name == "respawn":
            self.events.append({"packet": "respawn"})
            self.send("player_loaded")
        elif name == "add_entity":
            entity = reader.varint()
            reader.take(16)
            if reader.varint() == WALKER_ID:
                self.walker = entity
                self.events.append({"packet": "add_entity"})
        elif name == "remove_entities":
            if self.walker in reader.list(reader.varint):
                self.events.append({"packet": "remove_entities"})
        elif name == "disconnect":
            decode = b"Failed to decode packet" in body
            self.events.append({"packet": "disconnect", "decode_error": decode})
        elif name == "debug/entity_value":
            entity, kind = reader.varint(), reader.varint()
            value = None
            if reader.fields("?")[0]:
                value = reader.path() if kind == PATHS else reader.list(reader.goal)
            assert reader.at == len(reader.data), "the value has more bytes"
            if entity == self.walker:
                name = "path" if kind == PATHS else "goals"
                event = {"packet": name, "value": value}
                self.events.append({**event, "body": body.hex()} if kind == PATHS else event)

    def request(self, *kinds):
        body = bot.varint(len(kinds)) + b"".join(map(bot.varint, kinds))
        self.send("debug_subscription_request", body)

    def take(self):
        events, self.events = self.events, []
        return events


def write_world(work):
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    (work / "eula.txt").write_text("eula=true\n")
    (work / "server.properties").write_text(
        f"""online-mode=false
white-list=false
network-compression-threshold=-1
server-ip=127.0.0.1
server-port={PORT}
level-seed=42
level-type=minecraft\\:flat
generate-structures=false
difficulty=peaceful
gamemode=creative
view-distance=6
pause-when-empty-seconds=-1
"""
    )


def shorten(event):
    value = event.get("value")
    if event["packet"] == "path":
        counts = {name: len(value[name]) for name in SETS} if value else {}
        return {"packet": "path", "value": value and {**value, **counts}}
    if event["packet"] == "goals":
        running = [index for index, goal in enumerate(value) if goal["running"]]
        return {"packet": "goals", "count": len(value), "running": running}
    return event


def summon(target="", attributes=""):
    return f'summon {WALKER} 4.5 -60 4.5 {{Tags:["a"],Silent:1b{target}{attributes}}}'


def scenario(server, client):
    steps = {}

    def step(name, seconds=2, until=lambda: False):
        client.pump(seconds, until)
        steps[name] = client.take()

    def walk(target):
        server.run(f"data merge entity @e[tag=a,limit=1] {{wander_target:[I;{target}]}}")

    server.run("forceload add 0 0", "setworldspawn 0 -60 0", f"tp {NAME} 0.5 -60 0.5", summon())
    client.pump(3)
    client.take()
    client.request(GOALS, PATHS)
    step("request without operator status")
    server.run(f"op {NAME}")
    step("operator status")
    walk("12,-60,4")
    step("walk", 12, lambda: any(e["packet"] == "path" and e["value"] is None for e in client.events))
    walk("4,-60,6")
    client.pump(1)
    server.run("tick freeze")
    client.pump(1)
    client.take()
    client.request(GOALS)
    step("request without paths")
    client.request(PATHS, GOALS)
    step("request with paths")
    server.run(f"deop {NAME}")
    step("loss of operator status")
    server.run(f"op {NAME}")
    step("operator status again")
    server.run("tick unfreeze", f"execute in the_nether run tp {NAME} 0.5 200 0.5")
    step("other dimension", 3)
    server.run(f"execute in overworld run tp {NAME} 0.5 -60 0.5")
    step("back", 3)
    server.run(f"kill {NAME}")
    client.pump(1)
    client.take()
    client.send("client_command", bot.varint(0))
    client.pump(1)
    server.run(f"tp {NAME} 40.5 -60 0.5", f"tp {NAME} 0.5 -60 0.5")
    step("respawn", 3)
    server.run("kill @e[tag=a]")
    step("removal")
    scale = ',attributes:[{id:"minecraft:scale",base:2d}]'
    server.run(summon(",wander_target:[I;4,-60,12]", scale))
    step("spawn with the width 1.2")
    client.request()
    step("empty request")
    return steps


def refused(body):
    client = Client()
    client.login()
    client.pump(2)
    client.take()
    client.send("debug_subscription_request", body)
    client.pump(2, lambda: any(event["packet"] == "disconnect" for event in client.events))
    client.sock.close()
    return client.take()


def main():
    jar = harness.server_jar(PORT)
    work = jar.parent / "debug-views"
    write_world(work)
    server = harness.Server(jar, work)
    try:
        server.wait(r"Done \(", 300)
        client = Client()
        client.login()
        steps = scenario(server, client)
        client.sock.close()
        server.wait(rf"{NAME} left the game", 30)
        server.run(f"deop {NAME}", "kill @e[tag=a]")
        refusals = {
            "unknown id": refused(bot.varint(1) + bot.varint(len(SUBSCRIPTIONS))),
            "33 ids": refused(bot.varint(33) + bot.varint(GOALS) * 33),
            "32 equal ids": refused(bot.varint(32) + bot.varint(GOALS) * 32),
        }
    finally:
        server.stop()
    (work / "full.json").write_text(json.dumps(steps))
    events = [event for step in steps.values() for event in step]
    paths = [event for event in events if event["packet"] == "path" and event["value"]]
    recording = {
        "path": min(paths, key=lambda event: len(event["body"])),
        "goals": next(event for event in events if event["packet"] == "goals"),
        "refused": refusals,
        "steps": {name: list(map(shorten, step)) for name, step in steps.items()},
    }
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE / "recording.json"
    rows = (f"  {json.dumps(name)}: {json.dumps(entry)}" for name, entry in recording.items())
    out.write_text("{\n" + ",\n".join(rows) + "\n}\n")
    for name, step in recording["steps"].items():
        print(name, len(step), json.dumps(step[:2]), "...", json.dumps(step[-1:]))
    print(json.dumps(refusals))


if __name__ == "__main__":
    main()
