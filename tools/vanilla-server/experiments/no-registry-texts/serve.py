import argparse
import importlib.util
import json
import os
import socket
import struct
import time
import uuid

here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("bot", os.path.join(here, "..", "bot.py"))
bot = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bot)


def tag_of(value):
    if isinstance(value, bool):
        return 1
    if isinstance(value, int):
        return 3
    if isinstance(value, float):
        return 6
    if isinstance(value, str):
        return 8
    return 9 if isinstance(value, list) else 10


def text(value):
    raw = value.encode()
    return struct.pack(">H", len(raw)) + raw


def payload(value):
    tag = tag_of(value)
    if tag == 1:
        return bytes([value])
    if tag == 3:
        return struct.pack(">i", value)
    if tag == 6:
        return struct.pack(">d", value)
    if tag == 8:
        return text(value)
    if tag == 9:
        element = tag_of(value[0]) if value else 0
        return bytes([element]) + struct.pack(">i", len(value)) + b"".join(map(payload, value))
    return b"".join(bytes([tag_of(v)]) + text(k) + payload(v) for k, v in value.items()) + b"\0"


def nbt(value):
    return bytes([tag_of(value)]) + payload(value)


class Peer:
    def __init__(self, sock, packets):
        self.stream = sock.makefile("rb")
        self.sock = sock
        self.packets = packets

    def read(self):
        length = shift = 0
        while True:
            byte = self.stream.read(1)
            if not byte:
                return None
            length |= (byte[0] & 0x7F) << shift
            shift += 7
            if not byte[0] & 0x80:
                break
        return bot.read_varint(self.stream.read(length), 0)[0]

    def send(self, state, name, body):
        packet = bot.varint(self.packets[state + "/clientbound"].index("minecraft:" + name)) + body
        self.sock.sendall(bot.varint(len(packet)) + packet)


def finished(protocol, name):
    session = uuid.uuid4().bytes if protocol >= 776 else b""
    options = b"\0" if protocol >= 778 else b""
    return uuid.uuid4().bytes + bot.string(name) + b"\0" + session + options


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("port", type=int)
    parser.add_argument("protocol", type=int)
    parser.add_argument("packets")
    parser.add_argument("case")
    parser.add_argument("seconds", type=float)
    args = parser.parse_args()
    with open(os.path.join(here, "cases.json")) as file:
        case = json.load(file)[args.case]
    with open(args.packets) as file:
        packets = json.load(file)
    listener = socket.create_server(("127.0.0.1", args.port))
    sock, _ = listener.accept()
    peer = Peer(sock, packets)
    peer.read()
    peer.read()
    if case["state"] == "login":
        peer.send("login", case["packet"], bot.string(json.dumps(case["value"])))
    else:
        peer.send("login", "login_finished", finished(args.protocol, "Recorder"))
        acknowledged = packets["login/serverbound"].index("minecraft:login_acknowledged")
        while peer.read() != acknowledged:
            pass
        peer.send("configuration", case["packet"], nbt(case["value"]))
    start = time.monotonic()
    sock.settimeout(args.seconds)
    try:
        while peer.read() is not None and time.monotonic() - start < args.seconds:
            pass
    except (TimeoutError, OSError):
        pass
    ended = time.monotonic() - start < args.seconds
    print(args.case, "closed by the client" if ended else "open", flush=True)


main()
