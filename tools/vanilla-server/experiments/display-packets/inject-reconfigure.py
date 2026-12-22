import importlib.util
import json
import os
import socket
import sys
import threading
import time

spec = importlib.util.spec_from_file_location("inject", os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "translation-776", "inject.py"))
inject = importlib.util.module_from_spec(spec)
spec.loader.exec_module(inject)


class Proxy(inject.Proxy):
    join = None
    marked = False
    configuring = False
    started = False
    replayed = False

    def id(self, state, name):
        return self.table["%s/clientbound" % state].index("minecraft:" + name)

    def inject(self, marker, state="play"):
        self.marked = self.marked or state == "play"
        super().inject(marker, state)
        if state == "play":
            if any(name == "start_configuration" for name, _ in self.frames.get(marker, [])):
                self.configuring = True

    def send_client(self, frame):
        if self.state["clientbound"] == "play" and not self.marked:
            packet = inject.bot.read_varint(frame, 0)[0]
            if packet == self.id("play", "login"):
                self.join = []
            if self.join is not None and packet != self.id("play", "keep_alive"):
                self.join.append(frame)
        chat = self.replayed and inject.bot.read_varint(frame, 0)[0] == self.id("play", "player_chat")
        if not self.configuring and not chat:
            super().send_client(frame)

    def raw(self, frame):
        super().send_client(frame)


class Sink:
    def __init__(self, proxy, sock):
        self.proxy, self.sock = proxy, sock

    def sendall(self, data):
        proxy = self.proxy
        _, at = inject.bot.read_varint(data, 0)
        packet = inject.bot.read_varint(data, at)[0]
        if not proxy.configuring:
            answer = proxy.replayed and packet == proxy.table["play/serverbound"].index("minecraft:accept_teleportation")
            if not answer:
                self.sock.sendall(data)
            return
        if proxy.state["serverbound"] == "configuration":
            if not proxy.started:
                proxy.started = True
                proxy.log("the client starts the configuration")
                proxy.raw(inject.bot.varint(proxy.id("configuration", "finish_configuration")))
        elif proxy.started:
            proxy.log("the client ends the configuration (packet %d); replay %d frames of the join" % (packet, len(proxy.join)))
            time.sleep(1)
            for frame in proxy.join:
                proxy.raw(frame)
            proxy.replayed = True
            proxy.started = proxy.configuring = False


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
        threading.Thread(target=proxy.pump, args=("serverbound", client, Sink(proxy, server))),
        threading.Thread(target=proxy.pump, args=("clientbound", server, client)),
    ]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()


if __name__ == "__main__":
    main()
