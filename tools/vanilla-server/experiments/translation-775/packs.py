import importlib.util
import os
import socket
import sys
import threading
import json

here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("inject", os.path.join(here, "..", "translation-776", "inject.py"))
inj = importlib.util.module_from_spec(spec)
spec.loader.exec_module(inj)
bot = inj.bot
VERSION = sys.argv[5]


def read_string(data, at):
    length, at = bot.read_varint(data, at)
    return data[at:at + length].decode(), at + length


class Proxy(inj.Proxy):
    def name(self, direction, packet):
        result = super().name(direction, packet)
        if self.state[direction] == "configuration" and result[0] == "select_known_packs":
            self.log("%s select_known_packs %s" % (direction, packet[result[1]:].hex()))
        if direction == "clientbound" and self.state[direction] == "configuration" and result[0] == "registry_data":
            reg, at = read_string(packet, result[1])
            count, at = bot.read_varint(packet, at)
            bodies = 0
            for _ in range(count):
                _, at = read_string(packet, at)
                if packet[at]:
                    bodies += 1
                    break
                at += 1
            self.log("registry_data %s entries %d body %s" % (reg, count, "yes" if bodies else "no"))
        return result

    def send_client(self, frame):
        if self.state["clientbound"] == "configuration":
            pid, at = bot.read_varint(frame, 0)
            if self.table["configuration/clientbound"][pid] == "minecraft:select_known_packs":
                count, pos = bot.read_varint(frame, at)
                body = bot.varint(count)
                for _ in range(count):
                    namespace, pos = read_string(frame, pos)
                    name, pos = read_string(frame, pos)
                    _, pos = read_string(frame, pos)
                    body += bot.string(namespace) + bot.string(name) + bot.string(VERSION)
                frame = frame[:at] + body
                self.log("offer version %s" % VERSION)
        super().send_client(frame)


listen_port, server_port, packets, frames_file = sys.argv[1:5]
listener = socket.socket()
listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
listener.bind(("127.0.0.1", int(listen_port)))
listener.listen(1)
print("connect the client to 127.0.0.1:%s" % listen_port, flush=True)
client, _ = listener.accept()
server = socket.create_connection(("127.0.0.1", int(server_port)))
proxy = Proxy(client, server, json.load(open(packets)), {})
threads = [
    threading.Thread(target=proxy.pump, args=("serverbound", client, server)),
    threading.Thread(target=proxy.pump, args=("clientbound", server, client)),
]
for thread in threads:
    thread.start()
for thread in threads:
    thread.join()
