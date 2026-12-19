"""Prints the mean colour of the poplar leaf particles of a client jar, for TR776-SUB-006.

usage: python3 -I colours.py CLIENT_JAR

For each colour of poplar leaves, the script reads the textures textures/particle/<colour>_poplar_<n>.png
and prints the mean of the opaque pixels. It also prints that mean scaled so that its largest
channel is 255, and the mean of the grey textures leaf_<n>.png of minecraft:tinted_leaves.
"""
import struct
import sys
import zipfile
import zlib

PREFIX = "assets/minecraft/textures/particle/"


def paeth(a, b, c):
    pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
    return a if pa <= pb and pa <= pc else (b if pb <= pc else c)


def pixels(data):
    pos, chunks, palette, alpha = 8, b"", [], b""
    while pos < len(data):
        length, kind = struct.unpack_from(">I4s", data, pos)
        body = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, depth, colour = struct.unpack_from(">IIBB", body)
        elif kind == b"PLTE":
            palette = [body[i : i + 3] for i in range(0, len(body), 3)]
        elif kind == b"tRNS":
            alpha = body
        elif kind == b"IDAT":
            chunks += body
    if depth != 8:
        raise ValueError("bit depth %d" % depth)
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[colour]
    raw, stride, previous, at = zlib.decompress(chunks), width * channels, bytearray(width * channels), 0
    for _ in range(height):
        kind, line = raw[at], bytearray(raw[at + 1 : at + 1 + stride])
        at += 1 + stride
        for i in range(stride):
            a = line[i - channels] if i >= channels else 0
            b = previous[i]
            c = previous[i - channels] if i >= channels else 0
            line[i] = (line[i] + (0, a, b, (a + b) // 2, paeth(a, b, c))[kind]) & 255
        previous = line
        for x in range(width):
            p = line[x * channels : (x + 1) * channels]
            if colour == 6:
                yield tuple(p)
            elif colour == 2:
                yield (*p, 255)
            elif colour == 4:
                yield (p[0], p[0], p[0], p[1])
            elif colour == 0:
                yield (p[0], p[0], p[0], 255)
            else:
                yield (*palette[p[0]], alpha[p[0]] if p[0] < len(alpha) else 255)


def mean(jar, stem):
    opaque = []
    for name in sorted(jar.namelist()):
        base = name[len(PREFIX) :]
        if name.startswith(PREFIX) and base.startswith(stem + "_") and base.endswith(".png"):
            opaque += [p for p in pixels(jar.read(name)) if p[3] > 0]
    return tuple(sum(p[i] for p in opaque) // len(opaque) for i in range(3)) if opaque else None


def main():
    jar = zipfile.ZipFile(sys.argv[1])
    for stem in ("red_poplar", "orange_poplar", "yellow_poplar", "leaf"):
        colour = mean(jar, stem)
        if colour is None:
            print(stem, "none")
            continue
        scaled = tuple(round(c * 255 / max(colour)) for c in colour)
        print(stem, "mean #%02X%02X%02X" % colour, "scaled #%02X%02X%02X" % scaled)


if __name__ == "__main__":
    main()
