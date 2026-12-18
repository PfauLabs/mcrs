import importlib.util, json, os, socket, sys, threading
here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("inject", os.path.join(here, "..", "translation-776", "inject.py"))
inj = importlib.util.module_from_spec(spec); spec.loader.exec_module(inj)
bot = inj.bot
REPLACE = {}
if len(sys.argv) > 5:
    for line in open(sys.argv[5]):
        reg, key, hexa = line.split()
        entries = REPLACE.setdefault(reg, [])
        if key != "-":
            entries.append((key, bytes.fromhex(hexa)))
LOGGED = ("container_set_slot", "container_set_content", "set_cursor_item", "set_player_inventory")

class Proxy(inj.Proxy):
    def name(self, direction, packet):
        result = super().name(direction, packet)
        if direction == "serverbound" and result[0] == "container_click":
            self.log("click %s" % packet[result[1]:].hex())
        if direction == "clientbound" and result[0] in LOGGED:
            self.log("cb %s %s" % (result[0], packet[result[1]:].hex()[:200]))
        return result

    def send_client(self, frame):
        if self.state["clientbound"] == "configuration":
            pid, at = bot.read_varint(frame, 0)
            if self.table["configuration/clientbound"][pid] == "minecraft:registry_data":
                length, pos = bot.read_varint(frame, at)
                reg = frame[pos:pos + length].decode()
                if reg in REPLACE:
                    body = bot.string(reg) + bot.varint(len(REPLACE[reg]))
                    for key, nbt in REPLACE[reg]:
                        body += bot.string(key) + b"\x01" + nbt
                    frame = frame[:at] + body
                    self.log("replace %s %d entries" % (reg, len(REPLACE[reg])))
        super().send_client(frame)

listen_port, server_port, packets, frames_file = sys.argv[1:5]
frames = {}
for line in open(frames_file):
    words = line.split()
    if len(words) >= 2:
        frames.setdefault(words[0], []).append((words[1], "".join(words[2:])))
listener = socket.socket(); listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
listener.bind(("127.0.0.1", int(listen_port))); listener.listen(1)
print("connect the client to 127.0.0.1:%s" % listen_port, flush=True)
client, _ = listener.accept()
server = socket.create_connection(("127.0.0.1", int(server_port)))
proxy = Proxy(client, server, json.load(open(packets)), frames)
threads = [threading.Thread(target=proxy.pump, args=("serverbound", client, server)),
           threading.Thread(target=proxy.pump, args=("clientbound", server, client))]
for t in threads: t.start()
for t in threads: t.join()
