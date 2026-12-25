"""Writes a server list with one server, and the choice of the player for its resource packs.

usage: python3 -I servers_dat.py FILE ADDRESS 0|1
"""
import struct
import sys


def named(tag, name, payload):
    return bytes([tag]) + struct.pack(">H", len(name)) + name.encode() + payload


def text(value):
    return struct.pack(">H", len(value)) + value.encode()


path, address, accepts = sys.argv[1:]
server = named(8, "ip", text(address)) + named(8, "name", text("probe"))
server += named(1, "acceptTextures", bytes([int(accepts)])) + b"\0"
root = named(9, "servers", b"\x0a" + struct.pack(">i", 1) + server) + b"\0"
with open(path, "wb") as out:
    out.write(b"\x0a\0\0" + root)
