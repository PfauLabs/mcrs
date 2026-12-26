"""A scripted offline client for a vanilla server of protocol 776 or 777.

The client joins, answers the packets that keep a session open, sends the packets of an action
file and writes every packet of both directions to a file in the capture format of
tools/mcrs_minecraft_client_recorder/README.md.

usage: python3 -I bot.py PORT PROTOCOL PACKETS_JSON OUT_CAP NAME SECONDS [ACTIONS] [--known-packs]
           [--confirm=move|accept|none|unknown|twice] [--no-loaded]

PACKETS_JSON is assets/mcrs/protocol_translation/<protocol>/packets.json. Each line of ACTIONS is
"<seconds after the login packet> <play packet name> <body as hex>". A word "@<n>" of the body
stands for the VarInt id of the last entity of the entity type id <n> that the client saw in
add_entity. With --known-packs the client
says that it knows each pack that the server offers. Without it, the client knows no pack, and the
server sends the full body of each registry entry.

The bot prints the fields of each player_position, and the body of each set_passengers and disconnect of
the play state as hex.

The exit code is 1 when the session ends before SECONDS or before the bot sent each action, and 2 for
an argument that the bot does not know.

--confirm gives the answer to each player_position. "move" is the default and the answer of the
vanilla client: the accept, and for protocol 776 or older then move_player_pos_rot. "accept" sends
the accept alone, "none" sends nothing, "unknown" sends an accept with an id that the server never
sent, and "twice" sends the accept two times. With --no-loaded the client sends no player_loaded.

The bot keeps its position and its rotation from player_position, from player_rotation and from the
moves that it sends. It does not know its position after it mounts an entity, and it does not know its
rotation after player_look_at. An absolute value makes a value known again. The bot gives no answer to a
player_position when a value of the result is not known.
"""
import argparse
import json
import socket
import struct
import sys
import time
import uuid
import zlib

HANDSHAKE, LOGIN, CONFIGURATION, PLAY = 0, 2, 3, 4
X, YAW, PITCH, END = 0, 3, 4, 5
UNKNOWN = None
MOVES = {
    "move_player_pos": (">ddd", X),
    "move_player_pos_rot": (">dddff", X),
    "move_player_rot": (">ff", YAW),
}
CONFIRMATIONS = {
    "move": lambda tid: [tid],
    "accept": lambda tid: [tid],
    "none": lambda tid: [],
    "unknown": lambda tid: [tid + 1000],
    "twice": lambda tid: [tid, tid],
}


def varint(value):
    value &= 0xFFFFFFFF
    out = bytearray()
    while True:
        byte = value & 0x7F
        value >>= 7
        if value:
            out.append(byte | 0x80)
        else:
            out.append(byte)
            return bytes(out)


def read_varint(data, pos):
    result = shift = 0
    while True:
        byte = data[pos]
        pos += 1
        result |= (byte & 0x7F) << shift
        shift += 7
        if not byte & 0x80:
            if result & 0x80000000:
                result -= 1 << 32
            return result, pos


def read_string(data, pos):
    length, pos = read_varint(data, pos)
    return data[pos:pos + length].decode(), pos + length


def string(text):
    raw = text.encode()
    return varint(len(raw)) + raw


class Bot:
    def __init__(self, port, protocol, packets, out, name, accept_code_of_conduct=True, confirm="move", send_loaded=True, client_information=None):
        self.protocol = protocol
        self.packets = packets
        self.name = name
        self.accept_code_of_conduct = accept_code_of_conduct
        self.confirm = confirm
        self.send_loaded = send_loaded
        self.client_information = client_information
        self.pose = [UNKNOWN] * END
        self.entity = None
        self.sock = socket.create_connection(("127.0.0.1", port))
        self.sock.settimeout(0.05)
        self.buffer = b""
        self.threshold = -1
        self.state = HANDSHAKE
        self.start = time.monotonic()
        self.out = open(out, "wb")
        self.out.write(b"MCRSCAP\x01")
        self.play_start = None
        self.loaded = False
        self.entities = {}

    def record(self, direction, packet):
        micros = int((time.monotonic() - self.start) * 1e6)
        proto = 0 if self.state == HANDSHAKE and direction == 0 else self.protocol
        self.out.write(struct.pack(">QBBII", micros, direction, self.state, proto, len(packet)) + packet)

    def packet_id(self, direction, name):
        state = {LOGIN: "login", CONFIGURATION: "configuration", PLAY: "play", HANDSHAKE: "handshake"}[self.state]
        return self.packets[state + "/" + direction].index("minecraft:" + name)

    def send(self, name, body=b""):
        packet = varint(self.packet_id("serverbound", name)) + body
        self.record(0, packet)
        if self.threshold >= 0:
            if len(packet) >= self.threshold:
                packet = varint(len(packet)) + zlib.compress(packet)
            else:
                packet = varint(0) + packet
        self.sock.sendall(varint(len(packet)) + packet)

        if self.state == PLAY and name in MOVES:
            layout, start = MOVES[name]
            self.place(start, struct.unpack_from(layout, body))

    def place(self, start, values, relative=0):
        for axis, value in enumerate(values, start):
            if relative >> axis & 1:
                value = UNKNOWN if self.pose[axis] is UNKNOWN else self.pose[axis] + value
            if axis == PITCH and value is not UNKNOWN:
                value = max(-90.0, min(90.0, value))
            self.pose[axis] = value

    def receive(self):
        try:
            chunk = self.sock.recv(1 << 20)
        except socket.timeout:
            chunk = None
        if chunk == b"":
            raise EOFError
        if chunk:
            self.buffer += chunk
        while True:
            try:
                length, pos = read_varint(self.buffer, 0)
            except IndexError:
                break
            if len(self.buffer) < pos + length:
                break
            frame = self.buffer[pos : pos + length]
            self.buffer = self.buffer[pos + length :]
            if self.threshold >= 0:
                size, p = read_varint(frame, 0)
                frame = zlib.decompress(frame[p:]) if size else frame[p:]
            yield frame

    def name_of(self, packet):
        pid, pos = read_varint(packet, 0)
        state = {LOGIN: "login", CONFIGURATION: "configuration", PLAY: "play"}[self.state]
        return self.packets[state + "/clientbound"][pid][len("minecraft:") :], packet[pos:]

    def handle(self, packet, known_packs):
        name, body = self.name_of(packet)
        if self.state == LOGIN:
            if name == "login_compression":
                self.threshold = read_varint(body, 0)[0]
            elif name == "custom_query":
                tx = read_varint(body, 0)[0]
                self.send("custom_query_answer", varint(tx) + b"\x00")
            elif name == "login_finished":
                self.send("login_acknowledged")
                self.state = CONFIGURATION
                if self.client_information is not None:
                    self.send("client_information", self.client_information)
            elif name == "login_disconnect":
                raise EOFError
        elif self.state == CONFIGURATION:
            if name == "select_known_packs":
                self.send("select_known_packs", body if known_packs else varint(0))
            elif name == "keep_alive":
                self.send("keep_alive", body)
            elif name == "ping":
                self.send("pong", body)
            elif name == "resource_pack_push":
                self.send("resource_pack", body[:16] + varint(1))
            elif name == "code_of_conduct":
                if self.accept_code_of_conduct:
                    self.send("accept_code_of_conduct")
            elif name == "finish_configuration":
                self.send("finish_configuration")
                self.state = PLAY
            elif name == "disconnect":
                raise EOFError
        else:
            if name == "login":
                self.play_start = time.monotonic()
                self.entity = struct.unpack_from(">i", body)[0]
            elif name == "add_entity":
                entity, pos = read_varint(body, 0)
                self.entities[read_varint(body, pos + 16)[0]] = entity
            elif name == "keep_alive":
                self.send("keep_alive", body)
            elif name == "ping":
                self.send("pong", body)
            elif name == "player_position":
                tid, pos = read_varint(body, 0)
                x, y, z, _, _, _, yaw, pitch, flags = struct.unpack_from(">ddddddffi", body, pos)
                print(f"player_position id={tid} position={x} {y} {z} yaw={yaw} pitch={pitch} flags={flags:#x}")
                self.place(X, (x, y, z, yaw, pitch), flags)
                if UNKNOWN not in self.pose:
                    self.answer(tid, struct.pack(">dddff", *self.pose))
                if not self.loaded:
                    self.loaded = True
                    if self.send_loaded:
                        self.send("player_loaded")
            elif name == "player_rotation":
                if self.protocol >= 773:
                    yaw, yaw_relative, pitch, pitch_relative = struct.unpack(">f?f?", body)
                    self.place(YAW, (yaw, pitch), yaw_relative << YAW | pitch_relative << PITCH)
                else:
                    self.place(YAW, struct.unpack(">ff", body))
            elif name == "player_look_at":
                self.place(YAW, (UNKNOWN, UNKNOWN))
            elif name == "set_passengers":
                print(f"set_passengers {body.hex()}")
                _, pos = read_varint(body, 0)
                count, pos = read_varint(body, pos)
                for _ in range(count):
                    passenger, pos = read_varint(body, pos)
                    if passenger == self.entity:
                        self.place(X, (UNKNOWN,) * YAW)
            elif name == "chunk_batch_finished":
                self.send("chunk_batch_received", struct.pack(">f", 20.0))
            elif name == "disconnect":
                print(f"disconnect {body.hex()}")
                raise EOFError

    def answer(self, teleport, placement):
        for accepted in CONFIRMATIONS[self.confirm](teleport):
            self.send("accept_teleportation", varint(accepted) + (placement if self.protocol >= 777 else b""))
        if self.confirm == "move" and self.protocol < 777:
            self.send("move_player_pos_rot", placement + b"\x00")

    def hello(self):
        self.send("intention", varint(self.protocol) + string("localhost") + struct.pack(">H", 25565) + varint(2))
        self.state = LOGIN
        offline = uuid.uuid3(uuid.NAMESPACE_DNS, "OfflinePlayer:" + self.name).bytes
        self.send("hello", string(self.name) + offline)

    def run(self, seconds, actions, known_packs):
        self.hello()
        pending = list(actions)
        ended = False
        try:
            while True:
                for packet in self.receive():
                    self.record(1, packet)
                    self.handle(packet, known_packs)
                if self.play_start is not None:
                    elapsed = time.monotonic() - self.play_start
                    while pending and pending[0][0] <= elapsed and self.loaded:
                        _, name, words = pending[0]
                        self.send(name, b"".join(
                            varint(self.entities.get(int(w[1:]), 0)) if w.startswith("@") else bytes.fromhex(w)
                            for w in words))
                        pending.pop(0)
                    if elapsed > seconds:
                        break
                if self.play_start is None and time.monotonic() - self.start > seconds:
                    break
        except (EOFError, ConnectionError):
            ended = True
        self.out.close()
        self.sock.close()
        return ended, pending


def main():
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("port", type=int)
    parser.add_argument("protocol", type=int)
    for name in ("packets", "out", "name"):
        parser.add_argument(name)
    parser.add_argument("seconds", type=float)
    parser.add_argument("actions", nargs="?")
    parser.add_argument("--confirm", choices=CONFIRMATIONS, default="move")
    for flag in ("--known-packs", "--no-accept", "--no-loaded"):
        parser.add_argument(flag, action="store_true")
    args = parser.parse_intermixed_args()
    actions = []
    if args.actions:
        for line in open(args.actions):
            line = line.split("#", 1)[0].split()
            if line:
                actions.append((float(line[0]), line[1], line[2:]))
        actions.sort(key=lambda a: a[0])
    bot = Bot(args.port, args.protocol, json.load(open(args.packets)), args.out, args.name,
              not args.no_accept, args.confirm, not args.no_loaded)
    ended, unsent = bot.run(args.seconds, actions, args.known_packs)
    problems = []
    if ended:
        problems.append(f"the session ended before {args.seconds} seconds")
    if unsent:
        problems.append("the bot did not send these actions:")
        problems += [f"{at} {name}" for at, name, _ in unsent]
    if problems:
        sys.exit("\n".join(problems))


if __name__ == "__main__":
    main()
