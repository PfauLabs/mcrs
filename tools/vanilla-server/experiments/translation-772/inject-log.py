import importlib.util
import json
import os
import socket
import sys
import threading

spec = importlib.util.spec_from_file_location("inject", os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "translation-776", "inject.py"))
inject = importlib.util.module_from_spec(spec)
spec.loader.exec_module(inject)

QUIET = {
    "keep_alive", "move_player_pos", "move_player_pos_rot", "move_player_rot", "move_player_status_only",
    "client_tick_end", "player_input", "chunk_batch_received", "player_loaded", "accept_teleportation",
}
HELD = {"cookie_response", "pong", "resource_pack", "configuration_acknowledged"}


class Proxy(inject.Proxy):
    held = False
    frozen = False

    def inject(self, marker, state="play"):
        super().inject(marker, state)
        if any(name == "start_configuration" for name, _ in self.frames.get(marker, [])):
            self.frozen = True
            self.log("hold each later clientbound packet")

    def send_client(self, frame):
        if not self.frozen:
            super().send_client(frame)

    def name(self, direction, packet):
        name, at = super().name(direction, packet)
        if direction == "serverbound" and self.state[direction] == "play":
            self.held = name in HELD
            if name not in QUIET:
                self.log("sb %s %s%s" % (name, packet[at:].hex(), " held" if self.held else ""))
        return name, at


class Sink:
    def __init__(self, proxy, sock):
        self.proxy, self.sock = proxy, sock

    def sendall(self, data):
        if self.proxy.held:
            self.proxy.held = False
            return
        self.sock.sendall(data)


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
