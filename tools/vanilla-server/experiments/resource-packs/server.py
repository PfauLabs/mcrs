"""Records the resource pack packets of one vanilla server, and how it reads the answers.

usage: python3 -I server.py PORT PROTOCOL PACKETS_JSON OUT_DIRECTORY

The server requires a pack. The first client declines it. Each other client takes it and sends one
more answer in PLAY: a correct one, and one with a byte too many as the control. The script adds one line for each
client to OUT_DIRECTORY/server.jsonl.
"""
import importlib.util
import json
import pathlib
import struct
import sys
import time

here = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bot", here / "../translation-776/bot.py")
bot = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bot)

SUCCESSFULLY_LOADED, DECLINED, ACCEPTED, DOWNLOADED = 0, 1, 3, 4
OTHER_PACK = bytes(15) + b"\x01"
REFUSED = b"multiplayer.requiredTexturePrompt.disconnect"


class PackBot(bot.Bot):
    def __init__(self, *args, results):
        super().__init__(*args)
        self.results = results
        self.noted = []

    def handle(self, packet, known_packs):
        name, body = self.name_of(packet)
        if self.state == bot.CONFIGURATION and name == "resource_pack_push":
            self.noted.append(f"push {body.hex()}")
            for result in self.results:
                self.send("resource_pack", body[:16] + bot.varint(result))
                self.noted.append(f"answer {result}")
            return
        state = "play" if self.state == bot.PLAY else "configuration"
        if name == "finish_configuration":
            self.noted.append(f"{state} {name}")
        if name == "disconnect":
            reason = REFUSED.decode() if REFUSED in body else "a packet that does not decode" if b"DecoderException" in body else "another reason"
            self.noted.append(f"{state} disconnect: {reason}")
        super().handle(packet, known_packs)


def main():
    port, protocol, packets, out = sys.argv[1:]
    packets = json.load(open(packets))
    out = pathlib.Path(out)
    takes = (ACCEPTED, DOWNLOADED, SUCCESSFULLY_LOADED)
    clients = (
        ("Decline", (DECLINED,), None),
        ("Take", takes, b""),
        ("Control", takes, b"\x00"),
    )
    with open(out / "server.jsonl", "a") as record:
        for name, results, tail in clients:
            client = PackBot(int(port), int(protocol), packets, out / f"{protocol}-{name}.cap", name, results=results)
            actions = [] if tail is None else [(2.0, "resource_pack", [(OTHER_PACK + bot.varint(result) + tail).hex()]) for result in range(8)]
            ended, unsent = client.run(12, actions, False)
            line = {"protocol": int(protocol), "client": name, "events": client.noted, "play_answers": len(actions) - len(unsent), "closed_by_server": ended}
            record.write(json.dumps(line) + "\n")
            time.sleep(1)


main()
