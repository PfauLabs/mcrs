import json
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OWN = bytes.fromhex("d21a6667579c3cc5a9d906317322108e")
ADD, MODE, LISTED, PING, NAME, ORDER, HAT = 1, 4, 8, 16, 32, 64, 128
MIN, MAX = -(2**31), 2**31 - 1
COLORS = ["black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray", "dark_gray",
          "blue", "green", "aqua", "red", "light_purple", "yellow", "white"]
USED = 90


def varint(value):
    value &= 0xFFFFFFFF
    out = b""
    while value > 0x7F:
        out += bytes([value & 0x7F | 0x80])
        value >>= 7
    return out + bytes([value])


def string(value):
    data = value.encode()
    return varint(len(data)) + data


def payload(value):
    if isinstance(value, bool):
        return 1, bytes([value])
    if isinstance(value, str):
        data = value.encode()
        return 8, struct.pack(">H", len(data)) + data
    if isinstance(value, list):
        items = [payload(item)[1] for item in value]
        return 9, b"\x0a" + struct.pack(">i", len(items)) + b"".join(items)
    out = b""
    for key, item in value.items():
        kind, data = payload(item)
        out += bytes([kind]) + struct.pack(">H", len(key)) + key.encode() + data
    return 10, out + b"\x00"


def text(value):
    kind, data = payload(value)
    return bytes([kind]) + data


def signed_skin():
    with open(os.path.join(HERE, "inject-unlisted.txt")) as lines:
        body = next(line.split()[2] for line in lines if line.startswith("fresh-full"))
    return bytes.fromhex(body)[22:-7]


def skin_with_hat(signed=True):
    with open(os.path.join(HERE, "skin-with-hat.json")) as file:
        skin = json.load(file)
    signature = b"\x01" + string(skin["signature"]) if signed else b"\x00"
    return b"\x01" + string("textures") + string(skin["value"]) + signature


SKINS = {None: b"\x00", True: signed_skin(), "hat": skin_with_hat(),
         "unsigned": skin_with_hat(signed=False)}


def uuid(index):
    return index if isinstance(index, bytes) else bytes.fromhex("f00d%028x" % (index + 1))


def update(mask, *entries):
    out = bytes([mask]) + varint(len(entries))
    for entry in entries:
        out += uuid(entry["id"])
        if mask & ADD:
            out += string(entry["profile"]) + SKINS[entry.get("skin")]
        if mask & MODE:
            out += varint(entry.get("mode", 0))
        if mask & LISTED:
            out += bytes([entry.get("listed", True)])
        if mask & PING:
            out += varint(entry.get("ping", 0))
        if mask & NAME:
            shown = entry.get("shown")
            out += b"\x00" if shown is None else b"\x01" + text(shown)
        if mask & ORDER:
            out += varint(entry.get("order", 0))
        if mask & HAT:
            out += bytes([entry.get("hat", True)])
    return "player_info_update", out


def full(*entries):
    return update(ADD | MODE | LISTED | PING | NAME | ORDER | HAT, *entries)


def named(*entries):
    return full(*[dict(entry, id=i) for i, entry in enumerate(entries)])


def rows(count):
    return [dict(id=i, profile="p%02d" % i, shown="Row %d" % (i + 1), order=1000 - i) for i in range(count)]


def remove(*indices):
    return "player_info_remove", varint(len(indices)) + b"".join(uuid(index) for index in indices)


def tab(header, footer):
    return "tab_list", text(header) + text(footer)


def team(name, members, prefix="", suffix="", color=None):
    out = string(name) + b"\x00" + text(name) + text(prefix) + text(suffix) + b"\x00\x00"
    out += b"\x00" if color is None else b"\x01" + varint(COLORS.index(color))
    return "set_player_team", out + b"\x00" + varint(len(members)) + b"".join(string(member) for member in members)


def number_format(value):
    if value is None:
        return b"\x00"
    if value == "blank":
        return b"\x01\x00"
    kind, data = value
    return b"\x01" + (b"\x01" if kind == "styled" else b"\x02") + text(data)


def objective(name, hearts=False, number=None):
    return "set_objective", string(name) + b"\x00" + text(name) + bytes([hearts]) + number_format(number)


def show(name):
    return "set_display_objective", b"\x00" + string(name)


def score(owner, name, value, number=None):
    return "set_score", string(owner) + string(name) + varint(value) + b"\x00" + number_format(number)


def entity(index, identity, x, z):
    place = struct.pack(">ddd", x, -60, z)
    return "add_entity", varint(index) + uuid(identity) + varint(161) + place + bytes([0, 0, 128, 128, 0])


def sections():
    out = []
    for section, players in enumerate((5, 12, 19)):
        base = 3000 - section * 1000
        out.append(dict(profile="", shown={"text": "Section %d" % (section + 1), "bold": True, "color": "gold"},
                        order=base + 999))
        for i in range(players):
            out.append(dict(profile="Player%d_%02d" % (section, players - i), order=base + 500, ping=60 * i, skin=True))
        for i in range(19 - players):
            out.append(dict(profile="", shown="", order=base + 100 - i, ping=-1))
    return named(*out)


LONG = "A long display name of forty characters."
PINGS = (MIN, -1, 0, 149, 150, 299, 300, 599, 600, 999, 1000, MAX)
HEALTH = (0, 1, 2, 19, 20, 21, 25, 40, 60, 100, 200)
SCENES = {
    "count-0": [],
    **{"count-%d" % count: [full(*rows(count))] for count in (1, 20, 21, 40, 41, 60, 61, 80, 85)},
    "wide-81": [full(*rows(80), dict(id=80, profile="p80", shown=LONG, order=-1))],
    "order-list": [named(
        dict(profile="a", shown="order 0", order=0), dict(profile="b", shown="order -5", order=-5),
        dict(profile="c", shown="order 5", order=5), dict(profile="d", shown="order MAX", order=MAX),
        dict(profile="e", shown="order MIN", order=MIN), dict(profile="f", shown="order MIN+1", order=MIN + 1),
        dict(profile="g", shown="order 5 spectator", order=5, mode=3), dict(profile="h", shown="order 4", order=4))],
    "order-team": [
        team("B", ["tB1", "tB2"], prefix="[B] "), team("a", ["ta1"], prefix="[a] "), team("C", ["tc"], prefix="[C] "),
        named(dict(profile="zz"), dict(profile="ta1"), dict(profile="tB2"), dict(profile="tB1", shown="A shown name"),
              dict(profile="TC"), dict(profile="tc"), dict(profile="sa", mode=3), dict(profile="aa", mode=1),
              dict(profile="ab", mode=2))],
    "order-name": [named(
        dict(profile="bob"), dict(profile="Alice"), dict(profile="alan", shown="zzz of alan"), dict(profile="_x"),
        dict(profile="10"), dict(profile="9"), dict(profile="Zed"), dict(profile="ab"), dict(profile="a"),
        dict(profile="", shown="(empty)"), dict(profile=" ", shown="(space)"),
        dict(profile="\u00e9", shown="(e acute)"), dict(profile="~", shown="(tilde)"))],
    "order-equal": [full(*[dict(id=i, profile="same", shown="Equal %d" % (i + 1)) for i in range(8)])],
    "order-equal-more": [full(*[dict(id=i, profile="same", shown="Equal %d" % (i + 1)) for i in range(8, 30)])],
    "order-equal-fewer": [remove(*range(8, 30))],
    "ping": [named(*[dict(profile="n", shown=str(ping), ping=ping, order=-i) for i, ping in enumerate(PINGS)])],
    "look": [
        team("deco", ["dA", "dB", "dC"], prefix="<", suffix=">", color="green"),
        named(dict(profile="skin", order=20, skin=True), dict(profile="skin_no_hat", order=19, skin=True, hat=False),
              dict(profile="no_skin", order=18), dict(profile="no_skin", order=17), dict(profile="dA", order=15),
              dict(profile="dB", order=14, shown="shown dB"), dict(profile="dC", order=13, mode=3),
              dict(profile="spect", order=12, mode=3),
              dict(profile="x1", order=11, shown={"text": "red", "color": "red"}),
              dict(profile="x2", order=10, shown={"text": "red spectator", "color": "red"}, mode=3),
              dict(profile="x3", order=9, shown=""), dict(profile="", order=8),
              dict(profile="x5", order=7, shown="line\nbreak"), dict(profile="x6", order=6, shown="   padded   "),
              dict(profile="x7 mode 9", order=5, mode=9))],
    "hat": [named(dict(profile="hat on", skin="hat"), dict(profile="hat off", skin="hat", hat=False),
                  dict(profile="no signature", skin="unsigned", order=-1))],
    "defaults": [update(ADD | LISTED, dict(id=1, profile="Defaults"))],
    "upside-down": [full(dict(id=1, profile="Dinnerbone", skin=True), dict(id=2, profile="Grumm", skin=True)),
                    entity(9001, 1, 40, 40)],
    "empty-3": [full(*[dict(id=i, profile="", shown="") for i in range(3)])],
    "empty-21": [full(*[dict(id=i, profile="", shown="") for i in range(21)])],
    "long-1": [full(dict(id=1, profile="a", shown=LONG * 4), dict(id=2, profile="b"))],
    "long-4": [full(*rows(61)), update(NAME, dict(id=0, shown=LONG))],
    "tab-lines": [full(*rows(3)), tab("Header\nsecond line\n", "one\n\nthree")],
    "tab-break": [tab("\n", " ")],
    "tab-wrap": [tab(" ".join("word%02d" % i for i in range(40)), {"text": "gold footer", "color": "gold"})],
    "tab-long-word": [tab("W" * 200, "")],
    "tab-footer": [tab("", "only a footer")],
    "tab-styled-empty": [tab({"text": "", "color": "red"}, {"text": "", "extra": [{"text": ""}]})],
    "tab-zero": [remove(*range(USED)), tab("header with no row", "footer")],
    "score": [
        objective("points"), show("points"),
        named(dict(profile="s1", order=20), dict(profile="s2", order=19), dict(profile="s3", order=18),
              dict(profile="s2", order=17, shown="same as s2"), dict(profile="s5", order=16, mode=3),
              dict(profile="s6", order=15), dict(profile="s7", order=14), dict(profile="s8", order=13)),
        score("s1", "points", 7), score("s2", "points", -1234), score("s5", "points", 55),
        score("s6", "points", 5, "blank"), score("s7", "points", 5, ("fixed", {"text": "fix", "color": "aqua"})),
        score("s8", "points", 5, ("styled", {"color": "green"}))],
    "score-none": [show("points"), full(*rows(3))],
    "score-narrow": [objective("dots"), show("dots"), full(*rows(2)), score("p00", "dots", 5, ("fixed", "."))],
    "score-blank": [objective("blank", number="blank"), show("blank"), full(*rows(2)), score("p00", "blank", 5)],
    "hearts": [
        objective("health", hearts=True), show("health"),
        named(*[dict(profile="h%d" % value, order=1000 - value) for value in HEALTH],
              dict(profile="hnone", order=2), dict(profile="hspec", order=1, mode=3)),
        *[score("h%d" % value, "health", value) for value in HEALTH], score("hspec", "health", 20)],
    "hearts-change": [score("h20", "health", 6), score("h2", "health", 13), score("h40", "health", 6)],
    "sections": [sections(), tab("Server name", "play.example.org")],
    "update-start": [full(*rows(4))],
    "update-order": [update(ORDER, dict(id=3, order=2000))],
    "update-name": [update(NAME, dict(id=1, shown="A longer new name"))],
    "update-name-none": [update(NAME, dict(id=1))],
    "update-ping": [update(PING, dict(id=0, ping=2000))],
    "update-unlisted": [update(LISTED, dict(id=2, listed=False))],
    "update-listed": [update(LISTED, dict(id=2))],
    "update-mode": [update(MODE, dict(id=3, mode=3))],
    "update-add-again": [update(ADD | PING | NAME, dict(id=0, profile="other", skin=True, ping=700))],
    "update-hat": [full(dict(id=5, profile="hat", skin=True)), update(HAT, dict(id=5, hat=False))],
    "update-remove": [remove(0, 1)],
    "made": [named(
        dict(profile="MadeRow", shown="Shown name", order=9, skin=True), dict(profile="", shown="Heading", order=10),
        dict(profile="!blank", shown="", order=8), dict(profile="MadeHidden", listed=False),
        dict(profile="MadeSpectator", mode=3, order=7), dict(profile="Two words", order=6)),
        tab("Made header", "Made footer")],
    "made-entity": [entity(9002, 0, 2, 3)],
    "made-real": [update(ADD | MODE | LISTED | PING, dict(id=0, profile="RealName", ping=20)),
                  ("remove_entities", varint(1) + varint(9002)), entity(9003, 0, 2, 3)],
    "made-remove": [remove(0, 5)],
    "reconfigure": [("start_configuration", b"")],
    "name-16": [full(dict(id=1, profile="Sixteen letters!"))],
    "name-17": [full(dict(id=2, profile="Seventeen letters"))],
    "transfer": [("transfer", string("localhost") + varint(25895) + b"\x00")],
}
KEEP = ("order-equal-", "hearts-", "tab-", "update-", "made-", "reconfigure", "transfer")
OTHER_RUNS = ("made", "name-", "reconfigure", "transfer")
FRESH = ("tab-lines", "update-start")


def main():
    frames_file, input_file = sys.argv[1:3]
    step = int(sys.argv[3]) if len(sys.argv) > 3 else 100
    chosen = sys.argv[4].split(",") if len(sys.argv) > 4 else [name for name in SCENES if not name.startswith(OTHER_RUNS)]
    with open(frames_file, "w") as frames, open(input_file, "w") as script:
        script.write("auto 200\n")
        for index, name in enumerate(chosen):
            packets = SCENES[name]
            if name in FRESH or not name.startswith(KEEP):
                own = update(LISTED, dict(id=OWN, listed=False))
                packets = [remove(*range(USED)), tab("", ""), show(""), own, *packets]
            for packet, body in packets:
                frames.write("%s %s %s\n" % (name, packet, body.hex()))
            script.write("chat %d %s\n" % (20 + index * step, name))


if __name__ == "__main__":
    main()
