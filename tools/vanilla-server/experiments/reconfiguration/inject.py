import importlib.util
import json
import pathlib
import struct
import sys

path = pathlib.Path(__file__).resolve().parent / "../display-packets/inject-reconfigure.py"
spec = importlib.util.spec_from_file_location("reconfigure", path)
reconfigure = importlib.util.module_from_spec(spec)
spec.loader.exec_module(reconfigure)
bot = reconfigure.inject.bot

START_DESTROY = 0


def protocol():
    return pathlib.Path(sys.argv[3]).resolve().parent.name


def end_destroy():
    return (2, 3) if int(protocol()) >= 777 else (1, 2)


def kept_tags(path):
    return json.loads((pathlib.Path(__file__).resolve().parent / path).read_text())[protocol()]


def edited(body, options):
    stay = kept_tags(options["kept"]) if "kept" in options else None
    count, at = bot.read_varint(body, 0)
    records = []
    for _ in range(count):
        registry, at = bot.read_string(body, at)
        tags, at = bot.read_varint(body, at)
        kept = []
        for _ in range(tags):
            start = at
            tag, at = bot.read_string(body, at)
            members, at = bot.read_varint(body, at)
            for _ in range(members):
                _, at = bot.read_varint(body, at)
            if tag == options.get("first_entry"):
                kept.append(bot.string(tag) + bot.varint(1) + bot.varint(0))
            elif tag != options.get("without") and (stay is None or tag in stay.get(registry, [])):
                kept.append(body[start:at])
        if registry == options.get("only", registry) and (stay is None or kept):
            records.append(bot.string(registry) + bot.varint(len(kept)) + b"".join(kept))
    return bot.varint(len(records)) + b"".join(records)


class Proxy(reconfigure.Proxy):
    def __init__(self, *args):
        super().__init__(*args)
        self.frames, frames = {}, self.frames
        self.first = dict(frames.pop("join", []))
        self.phases = {}
        for marker, packets in frames.items():
            names = [name for name, _ in packets]
            at = names.index("start_configuration") + 1 if "start_configuration" in names else len(names)
            self.frames[marker], self.phases[marker] = packets[:at], packets[at:]
        self.configuration = []
        self.phase = []
        self.scene = None
        self.reset(None)

    def reset(self, scene):
        if self.scene is not None:
            result = {"scene": self.scene, "joined": self.joined, "use_item_on": self.uses, "highest_y": self.top}
            if self.dig is not None:
                result["dig_ticks"] = self.dig
            print(json.dumps(result), flush=True)
        self.scene, self.joined, self.uses, self.top = scene, False, 0, None
        self.digging, self.dig = None, None

    def pump(self, direction, source, sink):
        super().pump(direction, source, sink)
        if direction == "serverbound":
            self.reset(None)

    def inject(self, marker, state="play"):
        if state == "play":
            self.frames[marker] = [(name, body.hex()) for name, value in self.frames[marker]
                                   for body in self.bodies(name, value)]
            self.phase = self.phases[marker]
        super().inject(marker, state)

    def send_client(self, frame):
        if self.state["clientbound"] == "configuration":
            packet, at = bot.read_varint(frame, 0)
            name = self.table["configuration/clientbound"][packet][len("minecraft:"):]
            if name == "update_enabled_features":
                self.log("drop update_enabled_features of the join %s" % frame[at:].hex())
                return
            self.configuration.append((name, frame[at:]))
            if name in self.first:
                body, = self.bodies(name, self.first[name])
                self.log("send %s of the join, %d bytes in place of %d" % (name, len(body), len(frame) - at))
                frame = frame[:at] + body
        super().send_client(frame)

    def raw(self, frame):
        if frame == bot.varint(self.id("configuration", "finish_configuration")):
            for name, value in self.phase:
                for body in self.bodies(name, value):
                    super().raw(bot.varint(self.id("configuration", name)) + body)
                    self.log("send %s, %d bytes" % (name, len(body)))
        super().raw(frame)

    def bodies(self, name, value):
        if not value.startswith("@join"):
            return [bytes.fromhex(value)]
        options = dict(option.split("=") for option in value.split(",")[1:])
        joined = [body for recorded, body in self.configuration if recorded == name]
        return [edited(body, options) for body in joined] if options else joined


class Sink(reconfigure.Sink):
    def sendall(self, data):
        proxy = self.proxy
        _, at = bot.read_varint(data, 0)
        if proxy.state["serverbound"] == "play" and not proxy.configuring:
            name, body = proxy.name("serverbound", data[at:])
            body += at
            if name == "chat":
                proxy.reset(bot.read_string(data, body)[0])
            elif name == "use_item_on":
                proxy.uses += 1
            elif name == "client_tick_end" and proxy.digging is not None:
                proxy.digging += 1
            elif name == "player_action":
                action = bot.read_varint(data, body)[0]
                abort, stop = end_destroy()
                if action == stop:
                    proxy.dig = proxy.digging
                if action in (START_DESTROY, abort, stop):
                    proxy.digging = 0 if action == START_DESTROY else None
            elif name in ("move_player_pos", "move_player_pos_rot"):
                proxy.joined = True
                y = struct.unpack_from(">d", data, body + 8)[0]
                proxy.top = y if proxy.top is None else max(proxy.top, y)
        super().sendall(data)


reconfigure.Proxy = Proxy
reconfigure.Sink = Sink

if __name__ == "__main__":
    reconfigure.main()
