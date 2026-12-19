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


ATTRIBUTE, CROSSBOW, ARROW, CHARGED = 26, 1370, 923, 49

for arg in sys.argv[1:]:
    marker, kind, count = arg.split(",")
    count = int(count)
    if kind == "attr":
        entry = varint(ATTRIBUTE) + bytes.fromhex("3fb99999a0000000") + b"\x00"
        print(marker, "update_attributes", "{self}" + (varint(count) + entry * count).hex())
    else:
        stack = varint(ARROW) + b"\x01\x00\x00"
        value = varint(count) + stack * count
        head = b"\x01" + varint(CROSSBOW) + b"\x01\x00" + varint(CHARGED)
        item = head + value
        if kind == "slot":
            print(marker, "set_creative_mode_slot", (b"\x00\x24" + head + varint(len(value)) + value).hex())
        else:
            print(marker, "container_set_slot", (b"\x00\x00\x00\x24" + item).hex())
