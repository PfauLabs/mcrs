import importlib.util
import json
import os
import socket
import struct
import sys
import threading
import time

spec = importlib.util.spec_from_file_location("bot", os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "bot.py"))
bot = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bot)

NEXT = {
    ("serverbound", "login", "login_acknowledged"): "configuration",
    ("serverbound", "configuration", "finish_configuration"): "play",
    ("serverbound", "play", "configuration_acknowledged"): "configuration",
    ("clientbound", "login", "login_finished"): "configuration",
    ("clientbound", "configuration", "finish_configuration"): "play",
    ("clientbound", "play", "start_configuration"): "configuration",
}


def read_frame(stream):
    length = shift = 0
    while True:
        byte = stream.read(1)
        if not byte:
            return None
        length |= (byte[0] & 0x7F) << shift
        shift += 7
        if not byte[0] & 0x80:
            break
    data = stream.read(length)
    return data if len(data) == length else None


class Proxy:
    def __init__(self, client, server, table, frames):
        self.client, self.server, self.table, self.frames = client, server, table, frames
        self.lock = threading.Lock()
        self.start = time.monotonic()
        self.state = {"serverbound": "handshake", "clientbound": "login"}
        self.own_id = None

    def log(self, text):
        print("%8.3f %s" % (time.monotonic() - self.start, text), flush=True)

    def name(self, direction, packet):
        pid, at = bot.read_varint(packet, 0)
        names = self.table.get("%s/%s" % (self.state[direction], direction), [])
        return (names[pid][len("minecraft:"):] if pid < len(names) else "?%d" % pid), at

    def send_client(self, frame):
        with self.lock:
            self.client.sendall(bot.varint(len(frame)) + frame)

    def inject(self, marker, state="play"):
        ids = {name: i for i, name in enumerate(self.table["%s/clientbound" % state])}
        own = bot.varint(self.own_id or 0).hex()
        for name, body in self.frames.get(marker, []):
            frame = bot.varint(ids["minecraft:" + name]) + bytes.fromhex(body.replace("{self}", own))
            self.send_client(frame)
            self.log("inject %s %s %s" % (marker, name, frame.hex()))

    def pump(self, direction, source, sink):
        stream = source.makefile("rb")
        while True:
            packet = read_frame(stream)
            if packet is None:
                self.log("closed %s" % direction)
                break
            state = self.state[direction]
            name, at = self.name(direction, packet)
            if direction == "serverbound" and state == "handshake":
                _, pos = bot.read_varint(packet, at)
                length, pos = bot.read_varint(packet, pos)
                intent, _ = bot.read_varint(packet, pos + length + 2)
                self.state[direction] = "login" if intent == 2 else "status"
            elif direction == "clientbound" and state == "login" and name == "login_compression":
                self.log("compression is on; set COMPRESSION=-1")
            elif direction == "clientbound" and state == "play" and name == "login":
                self.own_id = struct.unpack_from(">i", packet, at)[0]
                self.log("own entity id %d" % self.own_id)
            elif direction == "clientbound" and state == "play" and name == "disconnect":
                self.log("server disconnect %s" % packet[at:].hex())
            if direction == "clientbound" and (state, name) in (("login", "login_finished"), ("configuration", "finish_configuration")):
                self.inject("@" + state, state)
            self.state[direction] = NEXT.get((direction, state, name), self.state[direction])
            if direction == "clientbound":
                self.send_client(packet)
            else:
                sink.sendall(bot.varint(len(packet)) + packet)
            if direction == "serverbound" and state == "play" and name in ("chat", "chat_command"):
                length, pos = bot.read_varint(packet, at)
                marker = packet[pos:pos + length].decode()
                self.log("marker %s" % marker)
                if marker in self.frames:
                    self.inject(marker)
        for sock in (self.client, self.server):
            try:
                sock.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass


def main():
    listen_port, server_port, packets, frames_file = sys.argv[1:5]
    frames = {}
    for line in open(frames_file):
        words = line.split()
        if len(words) >= 2:
            frames.setdefault(words[0], []).append((words[1], "".join(words[2:])))
    listener = socket.socket()
    listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    listener.bind(("127.0.0.1", int(listen_port)))
    listener.listen(1)
    print("connect the client to 127.0.0.1:%s" % listen_port, flush=True)
    client, _ = listener.accept()
    server = socket.create_connection(("127.0.0.1", int(server_port)))
    proxy = Proxy(client, server, json.load(open(packets)), frames)
    threads = [
        threading.Thread(target=proxy.pump, args=("serverbound", client, server)),
        threading.Thread(target=proxy.pump, args=("clientbound", server, client)),
    ]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()


if __name__ == "__main__":
    main()
