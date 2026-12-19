import json
import struct
import sys


def varint(value):
    out = b""
    while True:
        byte = value & 0x7F
        value >>= 7
        if value:
            out += bytes([byte | 0x80])
        else:
            return out + bytes([byte])


def utf(value):
    data = value.encode()
    return varint(len(data)) + data


def nbt_string(value):
    data = value.encode()
    return struct.pack(">H", len(data)) + data


def tag(kind, name, payload):
    return bytes([kind]) + nbt_string(name) + payload


def compound(entries):
    return b"".join(entries) + b"\x00"


def hover(key):
    return tag(10, "hover_event", compound([tag(8, "action", nbt_string("show_item")), tag(8, "id", nbt_string(key))]))


def text(key):
    return b"\x0a" + compound([tag(8, "text", nbt_string("h")), hover(key)])


def style(key):
    return b"\x0a" + compound([hover(key)])


def plain():
    return b"\x0a" + compound([tag(8, "text", nbt_string("p"))])


def present(value):
    return b"\x01" + value


def json_text(key):
    return utf(json.dumps({"text": "h", "hover_event": {"action": "show_item", "id": key}}))


class Ids:
    def __init__(self, path, protocol):
        self.registries = json.load(open(path))
        self.protocol = protocol

    def id(self, registry, key):
        return varint(self.registries["minecraft:" + registry].index("minecraft:" + key))

    def stack(self, item, component, value):
        return b"\x01" + self.id("item", item) + b"\x01\x00" + self.id("data_component_type", component) + value

    def slot(self, item, component, value):
        return b"\x00\x00" + struct.pack(">h", 36) + self.stack(item, component, value)


def painting(key):
    return b"\x00\x01\x01" + utf("minecraft:kebab") + present(text(key)) + b"\x00"


def advancement(ids, key):
    display = text(key) + text(key) + ids.id("item", "stone") + b"\x01\x00\x00" + b"\x00" + struct.pack(">i", 0)
    position = struct.pack(">ff", 0.0, 0.0)
    if ids.protocol < 777:
        display += position
    holder = utf("spectq:a") + b"\x00" + present(display) + b"\x00" + b"\x00"
    if ids.protocol >= 777:
        holder += position
    return b"\x00" + varint(1) + holder + b"\x00\x00\x00"


def trim_material(ids, key):
    if ids.protocol >= 777:
        assets = utf("minecraft:iron")
    else:
        assets = utf("iron") + b"\x00"
    return b"\x00" + assets + text(key)


def sign(key):
    return text(key) + plain() + plain() + plain() + b"\x00" + b"\x00" + b"\x00"


def dialog(key):
    return b"\x0a" + compound([tag(8, "type", nbt_string("minecraft:notice")), tag(10, "title", text(key)[1:])])


def carriers(ids, key):
    uuid = bytes(range(1, 17))
    pack = uuid + utf("http://127.0.0.1:1/p.zip") + utf("") + b"\x00" + present(text(key))
    link = varint(1) + b"\x00" + text(key) + utf("https://example.com")
    chat = (
        b"\x00" + uuid + b"\x00" + b"\x00" + utf("m") + struct.pack(">qq", 0, 0) + b"\x00"
        + present(text(key)) + b"\x00" + b"\x01" + plain() + b"\x00"
    )
    chat_decoration = utf("chat.type.text") + varint(2) + b"\x00\x02"
    narration = utf("chat.type.text.narrate") + varint(2) + b"\x00\x02"
    chat_type = b"\x00" + chat_decoration + style(key) + narration + b"\x0a\x00"
    narration_type = b"\x00" + chat_decoration + b"\x0a\x00" + narration + style(key)
    table = {
        "login_disconnect": ("login", [("login_disconnect", json_text(key))]),
        "configuration_disconnect": ("configuration", [("disconnect", text(key))]),
        "configuration_dialog": ("configuration", [("show_dialog", dialog(key))]),
        "configuration_resource_pack_push": ("configuration", [("resource_pack_push", pack)]),
        "configuration_server_links": ("configuration", [("server_links", link)]),
        "resource_pack_push": ("play", [("resource_pack_push", pack)]),
        "server_links": ("play", [("server_links", link)]),
        "tab_list": ("play", [("tab_list", text(key) + plain())]),
        "server_data": ("play", [("server_data", text(key) + b"\x00")]),
        "player_info_update": ("play", [("player_info_update", b"\x20" + varint(1) + uuid + present(text(key)))]),
        "open_screen": ("play", [("open_screen", b"\x01" + ids.id("menu", "generic_9x1") + text(key)), ("container_close", b"\x01")]),
        "player_chat": ("play", [("player_chat", chat)]),
        "chat_type": ("play", [("disguised_chat", plain() + chat_type + plain() + b"\x00")]),
        "chat_type_narration": (
            "play",
            [("disguised_chat", plain() + narration_type + plain() + b"\x00")],
        ),
        "command_suggestions": ("play", [("command_suggestions", b"\x01\x00\x01" + varint(1) + utf("s") + present(text(key)))]),
        "test_instance_block_status": ("play", [("test_instance_block_status", text(key) + b"\x00")]),
        "map_item_data": ("play", [("map_item_data", varint(7) + b"\x00\x00\x01" + varint(1) + ids.id("map_decoration_type", "player") + b"\x00\x00\x00" + present(text(key)) + b"\x00")]),
        "update_advancements": ("play", [("update_advancements", advancement(ids, key))]),
        "painting_entity": ("play", [("set_entity_data", varint(999999) + b"\x08" + varint(34) + painting(key) + b"\xff")]),
        "trim_material": ("play", [("container_set_slot", ids.slot("iron_ingot", "provides_trim_material", trim_material(ids, key)))]),
        "jukebox_song": ("play", [("container_set_slot", ids.slot("music_disc_cat", "jukebox_playable", b"\x00\x01" + text(key) + struct.pack(">f", 1.0) + b"\x01"))]),
        "painting_item": ("play", [("container_set_slot", ids.slot("painting", "painting/variant", painting(key)))]),
    }
    if ids.protocol >= 777:
        table["sign_front"] = ("play", [("container_set_slot", ids.slot("oak_sign", "sign_text_front", sign(key)))])
        table["sign_back"] = ("play", [("container_set_slot", ids.slot("oak_sign", "sign_text_back", sign(key)))])
    return table


def main():
    registries, protocol, marker, key, *names = sys.argv[1:]
    table = carriers(Ids(registries, int(protocol)), key)
    for name in names:
        state, frames = table[name]
        for packet, body in frames:
            print("@" + state if state != "play" else marker, packet, body.hex())


if __name__ == "__main__":
    main()
