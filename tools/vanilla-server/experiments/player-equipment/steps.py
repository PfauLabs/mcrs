"""Drives the experiment PLD-E10 and writes what each client receives in each step.

usage: python3 -I steps.py PORT PACKETS_JSON CONSOLE_FIFO OUT_DIRECTORY

The server runs at 4 ticks per second, so the packets of one tick arrive together and a pause of 60 ms
or more separates two ticks. OUT_DIRECTORY/steps.jsonl gets one line for each step and each
client: the step, the client, the network id of each player, and one list for each tick with a
packet. The list has the packets that `describe` knows, in the order of their arrival.
"""
import importlib.util
import json
import pathlib
import struct
import sys
import threading
import time

here = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bot", here / "../translation-776/bot.py")
bot = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bot)

PROTOCOL = 778
TICK_GAP = 0.06
SWAP_HANDS = 8
RESPAWN = 0
MOVES = (
    "move_entity_pos",
    "move_entity_pos_rot",
    "move_entity_rot",
    "entity_position_sync",
    "teleport_entity",
)
SLOTS = {
    "weapon.mainhand": ("stone", "dirt"),
    "weapon.offhand": ("stone", "dirt"),
    "armor.feet": ("iron_boots", "golden_boots"),
    "armor.legs": ("iron_leggings", "golden_leggings"),
    "armor.chest": ("iron_chestplate", "golden_chestplate"),
    "armor.head": ("iron_helmet", "golden_helmet"),
    "armor.body": ("iron_horse_armor", "golden_horse_armor"),
    "saddle": ("saddle", "saddle"),
}


def entries(body, pos):
    found = []
    while True:
        slot = body[pos]
        count, pos = bot.read_varint(body, pos + 1)
        item = None
        if count:
            item, pos = bot.read_varint(body, pos)
            added, pos = bot.read_varint(body, pos)
            removed, pos = bot.read_varint(body, pos)
            if added or removed:
                raise ValueError("a stack of this experiment has no component change")
        found.append({"slot_byte": slot, "count": count, "item": item})
        if not slot & 0x80:
            if pos != len(body):
                raise ValueError("bytes after the last entry")
            return found


def describe(name, body):
    if name == "set_equipment":
        entity, pos = bot.read_varint(body, 0)
        return {"packet": name, "entity": entity, "entries": entries(body, pos)}
    if name == "entity_event":
        return {"packet": name, "entity": struct.unpack_from(">i", body)[0], "event": body[4]}
    if name == "remove_entities":
        count, pos = bot.read_varint(body, 0)
        ids = []
        for _ in range(count):
            entity, pos = bot.read_varint(body, pos)
            ids.append(entity)
        return {"packet": name, "entities": ids}
    if name == "add_entity" or name in MOVES or name in ("set_entity_data", "update_attributes"):
        return {"packet": name, "entity": bot.read_varint(body, 0)[0]}
    if name == "set_player_inventory":
        return {"packet": name, "slot": bot.read_varint(body, 0)[0]}
    if name == "bundle_delimiter":
        return {"packet": name}
    return None


class Client(threading.Thread):
    def __init__(self, port, packets, out, name):
        super().__init__(daemon=True)
        self.bot = bot.Bot(port, PROTOCOL, packets, out / f"{name}.cap", name)
        self.name = name
        self.outbox = []
        self.seen = []
        self.lock = threading.Lock()
        self.joined = threading.Event()
        self.leaving = threading.Event()
        self.start()
        if not self.joined.wait(60):
            raise RuntimeError(f"{name} does not join")

    def run(self):
        client = self.bot
        address = bot.string("localhost") + struct.pack(">H", 25565)
        client.send("intention", bot.varint(PROTOCOL) + address + bot.varint(2))
        client.state = bot.LOGIN
        client.send("hello", bot.string(self.name) + bytes(16))
        try:
            while not self.leaving.is_set():
                for packet in client.receive():
                    now = time.monotonic()
                    client.record(1, packet)
                    if client.state == bot.PLAY:
                        noted = describe(*client.name_of(packet))
                        if noted:
                            with self.lock:
                                self.seen.append((now, noted))
                    client.handle(packet, False)
                if client.loaded:
                    self.joined.set()
                with self.lock:
                    outbox, self.outbox = self.outbox, []
                for name, body in outbox:
                    client.send(name, body)
        except (EOFError, ConnectionError):
            pass
        client.out.close()
        client.sock.close()

    def queue(self, packets):
        with self.lock:
            self.outbox += packets

    def take(self):
        with self.lock:
            seen, self.seen = self.seen, []
        ticks, last = [], None
        for at, noted in seen:
            if last is None or at - last > TICK_GAP:
                ticks.append([])
            ticks[-1].append(noted)
            last = at
        return ticks


class Experiment:
    def __init__(self, port, packets, console, out):
        self.port = port
        self.packets = packets
        self.console = console
        self.out = out
        self.record = open(out / "steps.jsonl", "w")
        self.clients = []

    def run(self, *commands):
        self.console.write("".join(command + "\n" for command in commands))
        self.console.flush()

    def join(self, name):
        client = Client(self.port, self.packets, self.out, name)
        self.clients.append(client)
        return client

    def leave(self, client):
        client.leaving.set()
        self.clients.remove(client)

    def forget(self):
        for client in self.clients:
            client.take()

    def write(self, name, wait):
        time.sleep(wait)
        ids = {client.name: client.bot.entity for client in self.clients}
        for client in self.clients:
            line = {"step": name, "client": client.name, "ids": ids, "ticks": client.take()}
            self.record.write(json.dumps(line) + "\n")
        self.record.flush()

    def step(self, name, *commands, sends=(), sender=None, wait=2.5):
        self.forget()
        if commands:
            self.run(*commands)
        if sender:
            sender.queue(list(sends))
        self.write(name, wait)


def put(slot, item):
    return f"item replace entity Bot {slot} with {item}"


def hands(e, bot_client):
    swap = ("player_action", bot.varint(SWAP_HANDS) + bytes(8) + b"\x00" + bot.varint(0))
    both = (put("weapon.mainhand", "stone"), put("weapon.offhand", "dirt"))
    e.step("two stacks for the hands", *both)
    e.step("an exchange of the hands", sends=[swap], sender=bot_client)
    e.step("a second exchange of the hands", sends=[swap], sender=bot_client)
    e.step("an empty off hand", put("weapon.offhand", "air"))
    e.step("an exchange with an empty off hand", sends=[swap], sender=bot_client)
    e.step("two stacks for the hands again", *both)
    e.step(
        "an exchange of the hands by two commands, and a new head",
        put("weapon.mainhand", "dirt"),
        put("weapon.offhand", "stone"),
        put("armor.head", "golden_helmet"),
    )


def changes(e, bot_client):
    for slot, (item, _) in SLOTS.items():
        e.step(f"one slot: {slot}", put(slot, item))
    e.step("the hotbar slot 1, not selected", put("hotbar.1", "dirt"))
    select = ("set_carried_item", struct.pack(">h", 1))
    e.step("the selection of the hotbar slot 1", sends=[select], sender=bot_client)
    e.step("two slots of one tick, the head first", put("armor.head", "golden_helmet"), put("armor.feet", "golden_boots"))
    iron, gold = (put("armor.chest", item) for item in SLOTS["armor.chest"])
    e.step("one slot two times in one tick", put("armor.chest", "air"), gold)
    e.step("one slot and back in one tick", iron, gold)
    e.step("an emptied slot", put("armor.legs", "air"))
    e.step("all slots of one tick, the last one first", *[put(slot, item) for slot, (item, _) in reversed(SLOTS.items())])
    e.step("a stack for the hotbar slot 0", put("hotbar.0", "sand"))
    for x, slot in ((4.5, 0), (5.0, 1), (5.5, 0)):
        select = ("set_carried_item", struct.pack(">h", slot))
        move = ("move_player_pos", struct.pack(">ddd", x, -60.0, 4.0) + b"\x01")
        e.step(f"a move to {x} and the hotbar slot {slot} in one tick", sends=[select, move, ("client_tick_end", b"")], sender=bot_client)


def viewers(e, bot_client):
    late = e.join("Late")
    e.run("tp Late 0 -60 2 0 0")
    e.write("a later viewer", 3)
    e.leave(late)
    time.sleep(1)
    e.step("the leave of the player", "kick Bot")
    e.leave(bot_client)
    e.forget()
    bot_client = e.join("Bot")
    e.write("a new join of the player with its equipment", 3)
    return bot_client


def deaths(e, bot_client):
    respawn = ("client_command", bot.varint(RESPAWN))
    e.step("a death with keep_inventory", "gamerule keep_inventory true", "kill Bot", wait=8)
    e.step("the respawn with keep_inventory", sends=[respawn], sender=bot_client, wait=4)
    bot_client.queue([("player_loaded", b"")])
    e.run("tp Bot 4 -60 4 0 0")
    time.sleep(1)
    e.step("a death that drops the inventory", "gamerule keep_inventory false", "kill Bot", wait=8)
    e.step("the respawn without items", sends=[respawn], sender=bot_client, wait=4)


def main():
    port, packets, console, out = sys.argv[1:]
    e = Experiment(int(port), json.load(open(packets)), open(console, "w"), pathlib.Path(out))
    e.run(
        "tick rate 4",
        "gamerule spawn_mobs false",
        "gamerule random_tick_speed 0",
        "gamerule keep_inventory false",
    )
    e.join("Obs")
    e.run("tp Obs 0 -60 0 0 0")
    time.sleep(1)
    e.forget()
    bot_client = e.join("Bot")
    e.run("tp Bot 4 -60 4 0 0")
    e.write("the join of a player that wears nothing", 3)
    changes(e, bot_client)
    hands(e, bot_client)
    bot_client = viewers(e, bot_client)
    deaths(e, bot_client)
    gear = "equipment:{mainhand:{id:stone},head:{id:iron_helmet},saddle:{id:saddle}}"
    e.step("a cow with equipment", "summon cow 2 -60 4 {NoAI:1b," + gear + "}", wait=3)
    e.step("a cow without equipment", "summon cow 3 -60 4 {NoAI:1b}", wait=3)
    e.record.close()


main()
