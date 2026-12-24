"""Drives the experiments RPO-E3 to RPO-E7 with a vanilla client and writes its answers.

usage: python3 -I client.py LISTEN_PORT SERVER_PORT PACKETS_JSON FILE_PORT OUT_DIRECTORY

The script stands between one vanilla client and one vanilla server. After the join, it sends its own
resource_pack_push and resource_pack_pop to the client in PLAY and keeps the answers of the client
from the server. The answers in CONFIGURATION go to the server. It serves the packs on 127.0.0.1:FILE_PORT.
OUT_DIRECTORY/client.jsonl gets one line for each step: the packets that the client got and its answers, in order, with the milliseconds
after the start of the step.
"""
import hashlib
import http.server
import importlib.util
import io
import json
import pathlib
import socket
import struct
import sys
import threading
import time
import uuid
import zipfile

here = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("inject", here / "../translation-776/inject.py")
inject = importlib.util.module_from_spec(spec)
spec.loader.exec_module(inject)
bot = inject.bot

RESULTS = (
    "successfully_loaded",
    "declined",
    "failed_download",
    "accepted",
    "downloaded",
    "invalid_url",
    "failed_reload",
    "discarded",
)
FORMAT = json.load(open(here / "../../../../assets/minecraft/version.json"))["pack_version"]
FORMAT = [FORMAT["resource_major"], FORMAT["resource_minor"]]


def pack(text):
    data = io.BytesIO()
    with zipfile.ZipFile(data, "w") as files:
        meta = {"pack": {"description": text, "min_format": FORMAT, "max_format": FORMAT}}
        files.writestr("pack.mcmeta", json.dumps(meta))
        files.writestr("assets/probe/lang/en_us.json", json.dumps({"probe": text}))
    return data.getvalue()


FILES = {name: pack(name) for name in ("a", "b", "slow", "again", "hash")}
FILES["broken"] = b"this is not a zip file"


class Files(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = FILES.get(self.path.strip("/"))
        if body is None:
            self.send_error(404)
            return
        if self.path == "/slow":
            time.sleep(3)
        self.send_response(200)
        self.send_header("Content-Type", "application/zip")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def push(pack_id, url, digest=""):
    body = uuid.UUID(int=pack_id).bytes + bot.string(url) + bot.string(digest) + b"\x00\x00"
    return "resource_pack_push", body, f"push {pack_id}"


def pop(pack_id=None):
    if pack_id is None:
        return "resource_pack_pop", b"\x00", "pop"
    return "resource_pack_pop", b"\x01" + uuid.UUID(int=pack_id).bytes, f"pop {pack_id}"


class Proxy(inject.Proxy):
    def __init__(self, client, server, table):
        super().__init__(client, server, table, {})
        self.noted = []
        self.closed = threading.Event()
        self.in_play = threading.Event()
        self.guard = threading.Lock()

    def note(self, text):
        with self.guard:
            self.noted.append((time.monotonic(), text))

    def answer(self, state, body):
        pack_id = uuid.UUID(bytes=body[:16])
        result, end = bot.read_varint(body, 16)
        if end != len(body):
            self.note(f"{len(body) - end} bytes after the answer")
        name = pack_id.int if pack_id.int < 100 else "server"
        self.note(f"{state} answer {name} {RESULTS[result]}")

    def pump(self, direction, source, sink):
        stream = source.makefile("rb")
        while True:
            try:
                packet = inject.read_frame(stream)
            except OSError:
                packet = None
            if packet is None:
                self.note(f"{direction} closed")
                self.closed.set()
                break
            state = self.state[direction]
            name, at = self.name(direction, packet)
            if direction == "serverbound" and state == "handshake":
                self.state[direction] = "login"
            self.state[direction] = inject.NEXT.get((direction, state, name), self.state[direction])
            if direction == "clientbound" and name == "resource_pack_push":
                self.note(f"{state} push of the server {packet[at:].hex()}")
            if direction == "clientbound" and name == "finish_configuration":
                self.note("finish_configuration of the server")
            if direction == "serverbound" and name == "resource_pack":
                self.answer(state, packet[at:])
                if state == "play":
                    continue
            if direction == "serverbound" and state == "play" and name == "player_loaded":
                self.in_play.set()
            try:
                if direction == "clientbound":
                    self.send_client(packet)
                else:
                    sink.sendall(bot.varint(len(packet)) + packet)
            except OSError:
                break
        for sock in (self.client, self.server):
            try:
                sock.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

    def play(self, name, body):
        packet = bot.varint(self.table["play/clientbound"].index("minecraft:" + name)) + body
        self.send_client(packet)


class Experiment:
    def __init__(self, proxy, out):
        self.proxy = proxy
        self.record = open(out / "client.jsonl", "w")
        self.start = proxy.start

    def write(self, name):
        with self.proxy.guard:
            noted, self.proxy.noted = self.proxy.noted, []
        events = [[round((at - self.start) * 1000), text] for at, text in noted]
        self.record.write(json.dumps({"step": name, "events": events}) + "\n")
        self.record.flush()

    def step(self, name, *packets, wait=8):
        if self.proxy.closed.is_set():
            return
        self.start = time.monotonic()
        for packet, body, text in packets:
            self.proxy.note(text)
            self.proxy.play(packet, body)
        time.sleep(wait)
        self.write(name)


def main():
    listen, server_port, packets, file_port, out = sys.argv[1:]
    files = http.server.ThreadingHTTPServer(("127.0.0.1", int(file_port)), Files)
    threading.Thread(target=files.serve_forever, daemon=True).start()
    listener = socket.socket()
    listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    listener.bind(("127.0.0.1", int(listen)))
    listener.listen(1)
    print("ready", flush=True)
    listener.settimeout(180)
    client, _ = listener.accept()
    client.settimeout(None)
    server = socket.create_connection(("127.0.0.1", int(server_port)))
    proxy = Proxy(client, server, json.load(open(packets)))
    for direction, source, sink in (("serverbound", client, server), ("clientbound", server, client)):
        threading.Thread(target=proxy.pump, args=(direction, source, sink), daemon=True).start()
    e = Experiment(proxy, pathlib.Path(out))
    if not proxy.in_play.wait(120):
        e.write("the join, without an entry")
        return
    time.sleep(5)
    e.write("the join")

    def url(name):
        return f"http://127.0.0.1:{file_port}/{name}"

    e.step("one pack", push(1, url("a")))
    e.step("a pop of the pack in use", pop(1))
    e.step("a second pop of the same pack", pop(1))
    e.step("two packs, the first one is slow", push(1, url("slow")), push(2, url("b")), wait=12)
    e.step("a new push of a pack in use, with the same file", push(2, url("b")))
    e.step("a pop with no id", pop())
    e.step("one id two times, the first file is slow", push(3, url("slow")), push(3, url("again")), wait=12)
    e.step("a pop during the download", push(4, url("slow")), pop(4), wait=8)
    e.step("a file that does not exist", push(5, url("nothing")))
    e.step("a URL that is not valid", push(6, "not a url"))
    e.step("a hash of another file", push(7, url("a"), "0" * 40))
    e.step("a file that is not a pack", push(8, url("broken")))
    e.step("a pop with no id after the failures", pop())
    digest = hashlib.sha1(FILES["hash"]).hexdigest()
    e.step("a hash of 40 characters", push(9, url("hash"), digest))
    e.step("a hash of 41 characters", push(10, url("hash"), digest + "0"))


main()
