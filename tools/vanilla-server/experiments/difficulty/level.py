import gzip
import struct
import sys

SIZES = {1: 1, 2: 2, 3: 4, 4: 8, 5: 4, 6: 8}


def read(b, i, t):
    if t in SIZES:
        return int.from_bytes(b[i:i + SIZES[t]], "big", signed=True) if t < 5 else None, i + SIZES[t]
    if t == 7:
        return None, i + 4 + struct.unpack(">i", b[i:i + 4])[0]
    if t == 8:
        n = struct.unpack(">H", b[i:i + 2])[0]
        return b[i + 2:i + 2 + n].decode(), i + 2 + n
    if t == 9:
        kind, n = b[i], struct.unpack(">i", b[i + 1:i + 5])[0]
        i += 5
        for _ in range(n):
            _, i = read(b, i, kind)
        return None, i
    if t == 10:
        tags = {}
        while b[i] != 0:
            kind = b[i]
            n = struct.unpack(">H", b[i + 1:i + 3])[0]
            name = b[i + 3:i + 3 + n].decode()
            tags[name], i = read(b, i + 3 + n, kind)
        return tags, i + 1
    if t in (11, 12):
        return None, i + 4 + (4 if t == 11 else 8) * struct.unpack(">i", b[i:i + 4])[0]
    raise ValueError(f"tag type {t}")


path = sys.argv[1]
body = gzip.decompress(open(path, "rb").read())
if sys.argv[2:] == ["allow_commands"]:
    tag = b"\x01\x00\x0dallowCommands"
    at = body.index(tag) + len(tag)
    body = body[:at] + b"\x01" + body[at + 1:]
    open(path, "wb").write(gzip.compress(body))
root, _ = read(body, 3 + struct.unpack(">H", body[1:3])[0], 10)
data = root["Data"]
print("allowCommands", data["allowCommands"], "difficulty_settings", data["difficulty_settings"])
