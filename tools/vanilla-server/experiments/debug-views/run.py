#!/usr/bin/env python3
"""usage: MINECRAFT_EULA=true python3 -I run.py [OUT]"""
import json
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
PORT = int(os.environ.get("VANILLA_PORT", "25572"))
REPORTS = ROOT / "assets/mcrs/reports"
PACKETS = json.loads((REPORTS / "packets.json").read_text())
REGISTRIES = json.loads((REPORTS / "registries.json").read_text())
SUBSCRIPTIONS = {
    name.removeprefix("minecraft:"): entry["protocol_id"]
    for name, entry in REGISTRIES["minecraft:debug_subscription"]["entries"].items()
}
GOALS = SUBSCRIPTIONS["goal_selectors"]
PATHS = SUBSCRIPTIONS["entity_paths"]
PROTOCOL = json.loads((ROOT / "assets/minecraft/version.json").read_text())["protocol_version"]
NAME = "Viewer"
WALKER = "minecraft:wandering_trader"
WALKER_ID = REGISTRIES["minecraft:entity_type"]["entries"][WALKER]["protocol_id"]
SETS = ("nodes", "open", "closed", "targets")


def packet(state, side, name):
    return PACKETS[state][side][f"minecraft:{name}"]["protocol_id"]


def varint(value):
    out = bytearray()
    while value > 0x7F:
        out.append(value & 0x7F | 0x80)
        value >>= 7
    out.append(value)
    return bytes(out)


def string(text):
    data = text.encode()
    return varint(len(data)) + data


class Reader:
    def __init__(self, data):
        self.data = data
        self.at = 0

    def take(self, count):
        if self.at + count > len(self.data):
            raise IndexError
        self.at += count
        return self.data[self.at - count : self.at]

    def fields(self, form):
        return struct.unpack(f">{form}", self.take(struct.calcsize(f">{form}")))

    def varint(self):
        value = shift = 0
        while True:
            byte = self.take(1)[0]
            value |= (byte & 0x7F) << shift
            shift += 7
            if byte < 0x80:
                return value

    def string(self):
        return self.take(self.varint()).decode()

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


class Client:
    def __init__(self):
        self.socket = socket.create_connection(("127.0.0.1", PORT))
        self.buffer = b""
        self.events = []
        self.walker = None
        self.closed = False

    def send(self, state, name, body=b""):
        frame = varint(packet(state, "serverbound", name)) + body
        self.socket.sendall(varint(len(frame)) + frame)

    def receive(self, seconds):
        self.socket.settimeout(max(seconds, 0.001))
        while True:
            try:
                head = Reader(self.buffer)
                reader = Reader(head.take(head.varint()))
                self.buffer = self.buffer[head.at :]
                return reader.varint(), reader
            except IndexError:
                pass
            try:
                data = self.socket.recv(65536)
            except TimeoutError:
                return None
            except ConnectionResetError:
                data = b""
            if not data:
                self.closed = True
                return None
            self.buffer += data

    def login(self):
        address = string("127.0.0.1") + struct.pack(">H", PORT)
        self.send("handshake", "intention", varint(PROTOCOL) + address + varint(2))
        self.send("login", "hello", string(NAME) + bytes(16))
        state = "login"
        while state != "play":
            number, reader = self.receive(30)
            name = next(
                key.removeprefix("minecraft:")
                for key, entry in PACKETS[state]["clientbound"].items()
                if entry["protocol_id"] == number
            )
            body = reader.data[reader.at :]
            if name == "login_finished":
                self.send("login", "login_acknowledged")
                options = string("en_us") + b"\x08" + varint(0) + b"\x01\x7f" + varint(1)
                state = "configuration"
                self.send(state, "client_information", options + b"\x00\x01" + varint(0))
            elif name in ("keep_alive", "ping"):
                self.send(state, "pong" if name == "ping" else name, body)
            elif name == "select_known_packs":
                self.send(state, name, body)
            elif name == "finish_configuration":
                self.send(state, name)
                state = "play"

    def pump(self, seconds, until=None):
        end = time.monotonic() + seconds
        while not self.closed and time.monotonic() < end:
            received = self.receive(end - time.monotonic())
            if received:
                self.handle(*received)
            if until and any(map(until, self.events)):
                return

    def handle(self, number, reader):
        def named(name):
            return packet("play", "clientbound", name) == number

        body = reader.data[reader.at :]
        if named("keep_alive"):
            self.send("play", "keep_alive", body)
        elif named("ping"):
            self.send("play", "pong", body)
        elif named("chunk_batch_finished"):
            self.send("play", "chunk_batch_received", struct.pack(">f", 20.0))
        elif named("login"):
            self.send("play", "player_loaded")
        elif named("respawn"):
            self.events.append({"packet": "respawn"})
            self.send("play", "player_loaded")
        elif named("player_position"):
            teleport = varint(reader.varint())
            self.send("play", "accept_teleportation", teleport + reader.take(24) + body[-12:-4])
        elif named("add_entity"):
            entity = reader.varint()
            reader.take(16)
            if reader.varint() == WALKER_ID:
                self.walker = entity
                self.events.append({"packet": "add_entity"})
        elif named("remove_entities"):
            if self.walker in reader.list(reader.varint):
                self.events.append({"packet": "remove_entities"})
        elif named("disconnect"):
            decode = b"Failed to decode packet" in body
            self.events.append({"packet": "disconnect", "decode_error": decode})
        elif named("debug/entity_value"):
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
        body = varint(len(kinds)) + b"".join(map(varint, kinds))
        self.send("play", "debug_subscription_request", body)

    def take(self):
        events, self.events = self.events, []
        return events


class Server:
    def __init__(self, jar, work):
        self.lines = []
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

    def wait(self, pattern, seconds):
        def found():
            return any(re.search(pattern, line) for line in self.lines)

        with self.news:
            if not self.news.wait_for(found, seconds):
                raise SystemExit("\n".join(self.lines[-20:]) + f"\nno {pattern!r}")

    def run(self, *commands):
        self.process.stdin.write("".join(f"{command}\n" for command in commands))
        self.process.stdin.flush()

    def stop(self):
        self.run("stop")
        try:
            self.process.wait(30)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()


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

    def step(name, seconds=2, until=None):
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
    step("walk", 12, lambda event: event["packet"] == "path" and event["value"] is None)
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
    client.send("play", "client_command", varint(0))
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
    client.send("play", "debug_subscription_request", body)
    client.pump(2, lambda event: event["packet"] == "disconnect")
    client.socket.close()
    return client.take()


def main():
    if os.environ.get("MINECRAFT_EULA") != "true":
        raise SystemExit("read https://aka.ms/MinecraftEULA and set MINECRAFT_EULA=true")
    with socket.socket() as probe:
        if probe.connect_ex(("127.0.0.1", PORT)) == 0:
            raise SystemExit(f"port {PORT} is in use, set VANILLA_PORT")
    fetch = [str(ROOT / "tools/vanilla-server/run.sh"), "fetch"]
    jar = Path(subprocess.run(fetch, check=True, stdout=subprocess.PIPE, text=True).stdout.strip())
    work = jar.parent / "debug-views"
    write_world(work)
    server = Server(jar, work)
    try:
        server.wait(r"Done \(", 300)
        client = Client()
        client.login()
        steps = scenario(server, client)
        client.socket.close()
        server.wait(rf"{NAME} left the game", 30)
        server.run(f"deop {NAME}", "kill @e[tag=a]")
        refusals = {
            "unknown id": refused(varint(1) + varint(len(SUBSCRIPTIONS))),
            "33 ids": refused(varint(33) + varint(GOALS) * 33),
            "32 equal ids": refused(varint(32) + varint(GOALS) * 32),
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
