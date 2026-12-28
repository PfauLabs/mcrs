#!/usr/bin/env python3
"""usage: MINECRAFT_EULA=true python3 -I run.py [OUT]"""
import importlib.util
import json
import os
import re
import shutil
import struct
import sys
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]


def load(name):
    spec = importlib.util.spec_from_file_location(name, HERE.parent / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


harness = load("harness")
bot = load("bot")
PORT = int(os.environ.get("VANILLA_PORT", "25573"))
PROTOCOL = 778
FLOOR = -60
MOB_FLAGS = 15
BYTE, INT, FLOAT, BOOLEAN = 0, 1, 3, 8
BIG_HEALTH = 'NoAI:1b,Health:1000f,attributes:[{id:"max_health",base:1000d}]'


def rounded(values):
    return [round(value, 4) for value in values]


def mob_flags(body, pos):
    while body[pos] != 0xFF:
        index = body[pos]
        serializer, pos = bot.read_varint(body, pos + 1)
        if index == MOB_FLAGS:
            return body[pos]
        if serializer == INT:
            pos = bot.read_varint(body, pos)[1]
        elif serializer in (BYTE, BOOLEAN):
            pos += 1
        elif serializer == FLOAT:
            pos += 4
        else:
            return None
    return None


class Watcher(bot.Bot):
    def __init__(self, name):
        packets = json.loads((ROOT / f"assets/mcrs/protocol_translation/{PROTOCOL}/packets.json").read_text())
        options = (
            bot.string("en_us") + bytes([10]) + bot.varint(0) + b"\x01\x7f" + bot.varint(1) + b"\x00\x01" + bot.varint(0)
        )
        super().__init__(PORT, PROTOCOL, packets, os.devnull, name, client_information=options)
        self.stop = threading.Event()
        self.ids = {}
        self.flags = {}
        self.thread = threading.Thread(target=self.run, args=(1e9, [], True), daemon=True)
        self.thread.start()

    def receive(self):
        if self.stop.is_set():
            raise EOFError
        yield from super().receive()

    def handle(self, packet, known_packs):
        if self.state == bot.PLAY:
            name, body = self.name_of(packet)
            if name == "add_entity":
                entity, pos = bot.read_varint(body, 0)
                self.ids[bytes(body[pos:pos + 16])] = entity
            elif name == "set_entity_data":
                entity, pos = bot.read_varint(body, 0)
                value = mob_flags(body, pos)
                if value is not None:
                    self.flags.setdefault(entity, []).append(value)
        super().handle(packet, known_packs)

    def entity_of(self, world, tag):
        key = world.uuid(tag)
        for _ in range(100):
            if key in self.ids:
                return self.ids[key]
            world.step(1)
            time.sleep(0.1)
        raise SystemExit(f"{len(self.ids)} entities seen, not {tag}, the client is alive: {self.thread.is_alive()}")

    def close(self):
        self.stop.set()
        self.thread.join(10)


class World:
    def __init__(self, server):
        self.server = server

    def do(self, command, answer):
        return self.server.ask(command, answer, 240)

    def time(self):
        return int(self.do("time query gametime", r"time is (\d+)").group(1))

    def step(self, ticks):
        end = self.time() + ticks
        if ticks > 2:
            self.do(f"tick sprint {ticks - 1}t", r"Sprint completed")
        else:
            self.do(f"tick step {ticks}", r"Stepping")
        now = self.time()
        while now < end:
            now = self.time()
        if now != end:
            raise SystemExit(f"a step of {ticks} ticks ended at {now}, not at {end}")

    def summon(self, kind, tag, x, z, y=FLOOR, data=""):
        extra = f",{data}" if data else ""
        self.do(
            f'summon {kind} {x} {y} {z} {{Tags:["{tag}"],PersistenceRequired:1b,Silent:1b{extra}}}',
            r"Summoned new",
        )

    def one(self, tag):
        return f"@e[tag={tag},limit=1]"

    def kill(self, *tags):
        for tag in tags:
            self.do(f"kill @e[tag={tag}]", r"Killed|No entity")

    def get(self, tag, path):
        found = self.do(
            f"data get entity {self.one(tag)} {path}",
            r"has the following entity data: (.*)|Found no elements|No entity was found",
        )
        return found.group(1)

    def number(self, tag, path):
        value = self.get(tag, path)
        return None if value is None else float(value.rstrip("bsLfd"))

    def vector(self, tag, path):
        return [float(v.strip().rstrip("fd")) for v in self.get(tag, path).strip("[]").split(",")]

    def pos(self, tag):
        return self.vector(tag, "Pos")

    def motion(self, tag):
        return self.vector(tag, "Motion")

    def uuid(self, tag):
        parts = re.findall(r"-?\d+", self.get(tag, "UUID").split(";")[1])
        return struct.pack(">4i", *map(int, parts))

    def ai(self, tag, on):
        self.do(
            f"data merge entity {self.one(tag)} {{NoAI:{0 if on else 1}b}}",
            r"Modified entity data|Nothing changed",
        )

    def hit(self, tag, by=None, kind="mob_attack"):
        source = f" by {self.one(by)}" if by else ""
        self.do(f"damage {self.one(tag)} 1 minecraft:{kind}{source}", r"Applied")

    def box(self, low, high, block, mode=""):
        self.do(
            f"fill {' '.join(map(str, low))} {' '.join(map(str, high))} {block} {mode}".strip(),
            r"Successfully filled|No blocks were filled",
        )

    def block(self, at, state):
        self.do(f"setblock {' '.join(map(str, at))} {state}", r"Changed the block|Could not set")


def flat_distance(a, b):
    return ((a[0] - b[0]) ** 2 + (a[2] - b[2]) ** 2) ** 0.5


def track(world, tags, ticks):
    rows = {tag: [world.pos(tag)] for tag in tags}
    for _ in range(ticks):
        world.step(1)
        for tag in tags:
            rows[tag].append(world.pos(tag))
    return {tag: rounded(flat_distance(a, b) for a, b in zip(path, path[1:])) for tag, path in rows.items()}


def return_each(world, due, ticks):
    paths = {tag: [] for tag in due}
    for tick in sorted({start + offset for start in due.values() for offset in range(ticks + 1)}):
        if tick > world.time():
            world.step(tick - world.time())
        if world.time() != tick:
            raise SystemExit(f"tick {tick} is in the past, the time is {world.time()}")
        for tag, start in due.items():
            if start == tick:
                world.ai(tag, True)
            if start <= tick <= start + ticks:
                paths[tag].append(world.pos(tag))
    return {tag: rounded(flat_distance(a, b) for a, b in zip(path, path[1:])) for tag, path in paths.items()}


def entity_data(world, watcher):
    world.box((46, FLOOR, -2), (52, FLOOR + 2, 2), "barrier", "hollow")
    world.box((47, FLOOR, -1), (51, FLOOR + 2, 1), "air")
    world.summon("villager", "bait", 50.5, 0.5, data=BIG_HEALTH)
    world.summon("zombie", "biter", 48.5, 0.5, data="LeftHanded:1b")
    world.summon("pig", "plain", 44.5, 6.5)
    biter, plain = watcher.entity_of(world, "biter"), watcher.entity_of(world, "plain")
    ticks = 0
    while watcher.flags.get(biter, [None])[-1] != 6 and ticks < 200:
        world.step(1)
        time.sleep(0.1)
        ticks += 1

    def after(tag, entity, on):
        start = len(watcher.flags.get(entity, []))
        world.ai(tag, on)
        world.step(5)
        time.sleep(0.5)
        return watcher.flags.get(entity, [])[start:]

    result = {"zombie_before": watcher.flags[biter][-1]}
    result["zombie_ai_off"] = after("biter", biter, False)
    start = len(watcher.flags[biter])
    world.step(100)
    time.sleep(0.5)
    result["zombie_100_ticks_off"] = watcher.flags[biter][start:]
    late = Watcher("Late")
    for _ in range(40):
        world.step(1)
        time.sleep(0.1)
    world.do(f"tp Late 20.5 {FLOOR} 0.5", r"Teleported")
    server_biter, server_plain = late.entity_of(world, "biter"), late.entity_of(world, "plain")
    world.step(5)
    time.sleep(1)
    result["zombie_late_viewer"] = late.flags.get(server_biter, [])
    result["pig_late_viewer"] = late.flags.get(server_plain, [])
    late.close()
    result["zombie_ai_on"] = after("biter", biter, True)[:1]
    result["pig_write_same_value"] = after("plain", plain, True)
    result["pig_ai_off"] = after("plain", plain, False)
    result["pig_ai_on"] = after("plain", plain, True)
    world.kill("biter", "bait", "plain")
    return result


def anger(world):
    mobs = {
        "wolf": (14.5, 0.5),
        "zombified_piglin": (0.5, 14.5),
        "polar_bear": (-13.5, 0.5),
        "iron_golem": (0.5, -13.5),
        "enderman": (10.5, 10.5),
        "bee": (-9.5, 10.5),
    }
    for kind, (x, z) in mobs.items():
        world.summon(kind, f"angry_{kind}", x, z)
    world.step(5)
    for kind in mobs:
        world.do(f"damage {world.one(f'angry_{kind}')} 1 minecraft:player_attack by Watcher", r"Applied")
    world.step(10)
    for kind in mobs:
        world.ai(f"angry_{kind}", False)

    def read():
        rows = {}
        for kind in mobs:
            angry = world.get(f"angry_{kind}", "angry_at") is not None
            end = world.get(f"angry_{kind}", "anger_end_time")
            end = None if end is None else int(end.rstrip("L"))
            rows[kind] = {"angry_at": angry, "end": end, "now": world.time()}
        return rows

    result = {"at_loss": read()}
    world.step(1000)
    result["after_1000_ticks_off"] = read()
    for kind in mobs:
        world.ai(f"angry_{kind}", True)
    world.step(3)
    result["3_ticks_after_return"] = read()
    world.kill(*(f"angry_{kind}" for kind in mobs))
    return result


def alerts(world):
    for pair, z in (("a", 0.5), ("b", 40.5)):
        world.summon("cow", f"{pair}_cow", 150.5, z, data=BIG_HEALTH)
        world.summon("wolf", f"{pair}_one", 144.5, z, data="NoAI:1b")
        world.summon("wolf", f"{pair}_two", 144.5, z + 3)
    world.step(5)

    def angry(tag):
        return world.get(tag, "angry_at") is not None

    world.hit("a_one", by="a_cow")
    world.step(10)
    result = {"hit_frozen_wolf_other_angry": angry("a_two"), "hit_frozen_wolf_self_angry": angry("a_one")}
    world.ai("a_one", True)
    world.step(10)
    result["10_ticks_after_return_other_angry"] = angry("a_two")
    start = world.pos("b_one")
    world.hit("b_two", by="b_cow")
    world.step(20)
    result["hit_other_frozen_wolf_angry"] = angry("b_one")
    result["frozen_wolf_moved"] = round(flat_distance(start, world.pos("b_one")), 4)
    world.kill(*(f"{pair}_{part}" for pair in "ab" for part in ("one", "two", "cow")))
    return result


def stored_target(world):
    arenas = {"frozen": 0.5, "control": 48.5}
    for name, z in arenas.items():
        world.summon("cow", f"{name}_prey", 100.5, z, data=BIG_HEALTH)
        world.summon("zombie", f"{name}_zombie", 96.5, z)
    world.step(5)
    for name in arenas:
        world.hit(f"{name}_zombie", by=f"{name}_prey")

    def health(name):
        return world.number(f"{name}_prey", "Health")

    world.step(100)
    result = {name: {"prey_lost_health_before": 1000 - health(name)} for name in arenas}
    world.ai("frozen_zombie", False)
    for name, z in arenas.items():
        world.do(f"tp {world.one(f'{name}_prey')} 100.5 40 {z}", r"Teleported")
    world.step(100)
    at_return = {}
    for name, z in arenas.items():
        world.do(f"tp {world.one(f'{name}_zombie')} 96.5 {FLOOR} {z}", r"Teleported")
        world.do(f"tp {world.one(f'{name}_prey')} 100.5 {FLOOR} {z}", r"Teleported")
        at_return[name] = health(name)
    world.ai("frozen_zombie", True)
    world.step(200)
    for name in arenas:
        result[name]["prey_lost_health_after_return"] = at_return[name] - health(name)
    world.kill(*(f"{name}_{part}" for name in arenas for part in ("zombie", "prey")))
    return result


def physics(world):
    z = -47.5
    result = {}
    world.box((-1, FLOOR, -49), (10, FLOOR + 1, -47), "stone")
    world.box((0, FLOOR, -48), (9, FLOOR + 1, -48), "air")
    world.block((0, FLOOR, -48), "water")
    world.box((19, FLOOR, -49), (21, FLOOR + 3, -47), "stone")
    world.block((20, FLOOR - 1, -48), "soul_sand")
    for y in range(4):
        world.block((20, FLOOR + y, -48), "water")
    pools = [60 + 4 * index for index in range(9)]
    for x in pools:
        world.box((x - 1, FLOOR, -49), (x + 1, FLOOR + 3, -47), "stone")
        world.box((x, FLOOR + 3, -48), (x, FLOOR + 3, -48), "air")
        world.box((x, FLOOR, -48), (x, FLOOR + 2, -48), "water")
    floats = [f"float{index}" for index in range(8)]
    for tag, x in zip(floats, pools):
        world.summon("pig", tag, x + 0.5, z, y=FLOOR + 1)
    world.summon("pig", "still", pools[8] + 0.5, z, y=FLOOR + 1, data="NoAI:1b")
    world.step(100)

    at_loss, lost = {}, {}
    for tag in floats:
        world.step(3)
        world.ai(tag, False)
        at_loss[tag] = (world.motion(tag)[1], world.pos(tag))
        lost[tag] = world.time()
    still = world.pos("still")
    world.step(20)
    result["floating"] = {
        tag: {
            "vy_at_loss": round(vy, 4),
            "ticks_off": world.time() - lost[tag],
            "vy_after": round(world.motion(tag)[1], 4),
            "moved": world.pos(tag) != pos,
        }
        for tag, (vy, pos) in at_loss.items()
    }
    result["no_ai_from_spawn_in_water"] = {
        "motion": world.motion("still"),
        "moved": world.pos("still") != still,
    }

    world.summon("pig", "current", 3.5, z, data="NoAI:1b")
    world.summon("pig", "bubble", 20.5, z, y=FLOOR + 1, data="NoAI:1b")
    world.summon("pig", "push_a", 30.5, z, data="NoAI:1b,OnGround:1b")
    world.summon("pig", "push_b", 30.8, z, data="NoAI:1b,OnGround:1b")
    tags = ["current", "bubble", "push_a", "push_b"]
    rows = {tag: [] for tag in tags}
    elapsed = 0
    for at in (0, 10, 20, 40):
        if at > elapsed:
            world.step(at - elapsed)
            elapsed = at
        for tag in tags:
            rows[tag].append({"tick": at, "motion": rounded(world.motion(tag)), "pos": rounded(world.pos(tag))})
    result["impulses"] = rows
    moving = {tag: (world.pos(tag), world.motion(tag)) for tag in ("current", "push_a")}
    for tag in moving:
        world.ai(tag, True)
    world.step(1)
    result["first_tick_after_return"] = {
        tag: {
            "kept_motion": rounded(motion),
            "displacement": rounded(b - a for a, b in zip(pos, world.pos(tag))),
        }
        for tag, (pos, motion) in moving.items()
    }

    def state(tag):
        return {
            "y": round(world.pos(tag)[1], 4),
            "motion": rounded(world.motion(tag)),
            "on_ground": world.number(tag, "OnGround"),
            "fall_distance": round(world.number(tag, "fall_distance"), 4),
            "health": world.number(tag, "Health"),
        }

    world.summon("pig", "faller", 40.5, z, y=FLOOR + 10)
    world.summon("pig", "air_hit", 46.5, z, y=FLOOR + 10)
    world.step(12)
    world.ai("faller", False)
    world.ai("air_hit", False)
    result["fall"] = {"at_loss": state("faller")}
    world.step(100)
    result["fall"]["after_100_ticks_off"] = state("faller")

    world.summon("armor_stand", "air_by", 45.5, z, y=state("air_hit")["y"], data="NoGravity:1b")
    world.summon("pig", "ground_hit", 52.5, z, data="NoAI:1b,OnGround:1b")
    world.summon("armor_stand", "ground_by", 51.5, z)
    hits = {}
    for tag, by in (("air_hit", "air_by"), ("ground_hit", "ground_by")):
        before_hit = state(tag)
        world.hit(tag, by=by)
        hits[tag] = {"before": before_hit, "after": state(tag)}
    result["knockback"] = hits

    world.ai("faller", True)
    world.step(1)
    result["fall"]["1_tick_after_return"] = state("faller")
    world.step(60)
    result["fall"]["landed"] = state("faller")
    world.kill(*floats, "still", *tags, "faller", "air_hit", "air_by", "ground_hit", "ground_by")
    return result


def resume(world):
    groups = {"short": 60.5, "long": 80.5, "control": 100.5}
    tags = {name: [f"{name}{index}" for index in range(8)] for name in groups}
    for name, z in groups.items():
        for index, tag in enumerate(tags[name]):
            world.summon("pig", tag, 0.5 + 14 * index, z)
    world.step(60)
    every = [tag for group in tags.values() for tag in group]
    for tag in every:
        world.hit(tag, kind="lava")
    world.step(5)
    speed_before = track(world, every, 1)
    frozen = tags["short"] + tags["long"]
    for tag in frozen:
        world.ai(tag, False)
    lost = world.time()
    at_loss = {tag: world.pos(tag) for tag in frozen}
    control_at_loss = {tag: world.pos(tag) for tag in tags["control"]}
    world.step(50)
    result = {
        "speed_before_loss": {name: [speed_before[t][0] for t in tags[name]] for name in groups},
        "moved_in_50_ticks_off": sum(world.pos(tag) != at_loss[tag] for tag in frozen),
        "control_distance_in_those_50_ticks": rounded(
            flat_distance(control_at_loss[t], world.pos(t)) for t in tags["control"]
        ),
    }
    for tag in tags["short"]:
        world.ai(tag, True)
    result["ticks_off_short"] = world.time() - lost
    steps = track(world, tags["control"] + tags["short"], 8)
    result["control_speed_after_those_50_ticks"] = {tag: steps[tag] for tag in tags["control"]}
    result["speed_after_return_50"] = {tag: steps[tag] for tag in tags["short"]}
    world.step(lost + 600 - world.time())
    result["moved_in_600_ticks_off"] = sum(world.pos(tag) != at_loss[tag] for tag in tags["long"])
    for tag in tags["long"]:
        world.ai(tag, True)
    result["ticks_off_long"] = world.time() - lost
    result["speed_after_return_600"] = track(world, tags["long"], 8)
    world.kill(*every)
    return result


def corridor(world):
    groups = {"off_50": 50, "off_600": 600}
    tags = {name: [f"{name}_{index}" for index in range(8)] for name in groups}
    for row, tag in enumerate(tag for group in tags.values() for tag in group):
        z = 34 + 5 * row
        world.box((0, FLOOR, z - 2), (30, FLOOR + 1, z - 2), "stone")
        world.box((0, FLOOR, z + 2), (30, FLOOR + 1, z + 2), "stone")
        world.box((0, FLOOR - 1, z - 1), (30, FLOOR - 1, z - 1), "magma_block")
        world.box((0, FLOOR - 1, z + 1), (30, FLOOR - 1, z + 1), "magma_block")
        world.summon(
            "wandering_trader", tag, 2.5, z + 0.5,
            data=f"OnGround:1b,wander_target:[I;26,{FLOOR},{z}]",
        )
    world.step(20)
    at_loss, due = {}, {}
    for index in range(8):
        world.step(1)
        for name, group in tags.items():
            tag = group[index]
            world.ai(tag, False)
            due[tag] = world.time() + groups[name]
            at_loss[tag] = {"x": round(world.pos(tag)[0], 4), "motion_x": round(world.motion(tag)[0], 4)}
    steps = return_each(world, due, 4)
    result = {
        name: [
            {**at_loss[tag], "ticks_off": groups[name], "first_ticks_after_return": steps[tag]}
            for tag in tags[name]
        ]
        for name in groups
    }
    world.kill(*(tag for group in tags.values() for tag in group))
    return result


def born_without_ai(world):
    result = {}
    near = [f"near{index}" for index in range(8)]
    for index, tag in enumerate(near):
        world.summon("pig", tag, -20.5 + 6 * index, 20.5, data="NoAI:1b")
    far = {"far_born": [f"far_born{index}" for index in range(16)], "far_normal": [f"far_normal{index}" for index in range(16)]}
    for row, (name, group) in enumerate(far.items()):
        for index, tag in enumerate(group):
            data = "NoAI:1b" if name == "far_born" else ""
            world.summon("pig", tag, 0.5 + 10 * index, 120.5 + 12 * row, data=data)
    traders = {name: [f"{name}{index}" for index in range(8)] for name in ("trader_no_field", "trader_on_ground")}
    for row, (name, group) in enumerate(traders.items()):
        for index, tag in enumerate(group):
            x, z = 0.5 + 20 * index, 150.5 + 10 * row
            field = ",OnGround:1b" if name == "trader_on_ground" else ""
            world.summon(
                "wandering_trader", tag, x, z,
                data=f"NoAI:1b,wander_target:[I;{int(x) + 12},{FLOOR},{int(z)}]{field}",
            )
    world.step(200)
    pigs = near + far["far_born"] + far["far_normal"]
    walkers = [tag for group in traders.values() for tag in group]
    result["on_ground_before_ai"] = {
        "near_pigs": [world.number(t, "OnGround") for t in near],
        **{name: [world.number(t, "OnGround") for t in group] for name, group in traders.items()},
    }
    start = {tag: world.pos(tag) for tag in pigs}
    for tag in near + far["far_born"] + walkers:
        world.ai(tag, True)
    steps = track(world, walkers, 10)
    result["first_walking_tick"] = {
        name: [next((i + 1 for i, d in enumerate(steps[t]) if d > 0), None) for t in group]
        for name, group in traders.items()
    }
    world.step(290)
    result["far_pigs_that_moved_in_300_ticks"] = {
        name: sum(flat_distance(start[t], world.pos(t)) > 0.5 for t in group) for name, group in far.items()
    }
    moved = {tag: flat_distance(start[tag], world.pos(tag)) > 0.5 for tag in near}
    for _ in range(21):
        world.step(100)
        for tag in near:
            moved[tag] = moved[tag] or flat_distance(start[tag], world.pos(tag)) > 0.5
    result["near_pigs_that_moved_in_2400_ticks"] = sum(moved.values())
    result["near_pig_on_ground_after"] = [world.number(t, "OnGround") for t in near]
    world.kill(*pigs, *walkers)
    return result


def write_properties(work):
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
difficulty=normal
gamemode=survival
view-distance=10
simulation-distance=10
spawn-protection=0
pause-when-empty-seconds=-1
enforce-secure-profile=false
enable-rcon=false
enable-query=false
"""
    )


def run(world, watcher, only):
    cases = {
        "entity_data": lambda: entity_data(world, watcher),
        "anger": lambda: anger(world),
        "alerts": lambda: alerts(world),
        "stored_target": lambda: stored_target(world),
        "physics": lambda: physics(world),
        "resume": lambda: resume(world),
        "corridor": lambda: corridor(world),
        "born_without_ai": lambda: born_without_ai(world),
    }
    recording = {}
    for name, case in cases.items():
        if only and name not in only:
            continue
        start = world.time()
        recording[name] = case()
        print(name, world.time() - start, "ticks", json.dumps(recording[name]), flush=True)
    return recording


def main():
    jar = harness.server_jar(PORT)
    work = jar.parent / "mob-without-ai"
    write_properties(work)
    server = harness.Server(jar, work)
    try:
        server.wait(r"Done \(", 300)
        world = World(server)
        world.do("forceload add -48 -64 175 175", r"force load|forced loaded")
        for rule in ("spawn_mobs", "advance_time", "advance_weather", "mob_griefing", "spawn_wandering_traders"):
            world.do(f"gamerule {rule} false", r"Gamerule|game rule|set to")
        world.do("time set midnight", r"time")
        watcher = Watcher("Watcher")
        server.wait(r"Watcher joined the game", 60)
        world.do(f"tp Watcher 0.5 {FLOOR} 0.5", r"Teleported")
        world.do("effect give Watcher resistance infinite 4", r"Applied")
        time.sleep(3)
        world.do("tick freeze", r"frozen")
        only = [name for name in os.environ.get("CASES", "").split(",") if name]
        recording = run(world, watcher, only)
        watcher.close()
    finally:
        server.stop()
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE / "recording.json"
    rows = (f"  {json.dumps(name)}: {json.dumps(entry)}" for name, entry in recording.items())
    out.write_text("{\n" + ",\n".join(rows) + "\n}\n")


if __name__ == "__main__":
    main()
