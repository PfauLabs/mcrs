"""Writes the commands and the actions of the bot runs for ../translation-776/run.sh.

usage: python3 -I cases.py refusals|lasting|open COMMANDS ACTIONS

The last printed line is the time in seconds that the bot must stay.
"""
import struct
import sys

STEP = 1.5
START = 9.0
SETUP = """difficulty peaceful
gamerule spawn_mobs false
gamerule advance_time false
gamerule advance_weather false
setblock 2 -60 0 minecraft:chest
setblock -2 -60 0 minecraft:stone
summon pig 0.5 -60 3.5 {NoAI:1b,equipment:{saddle:{id:"minecraft:saddle"}}}
JOIN
gamemode survival Bot
tp Bot 40.5 -60 0.5 0 0
WAIT 1
tp Bot 0.5 -60 0.5 0 0
WAIT 1
tp Obs 0.5 -60 -4.5 0 0"""
CHEST = (2, -60, 0)
STONE = (-2, -60, 0)
PIG = 103
CANCEL, RELEASE, SWAP = 7, 6, 8


def varint(value):
    value &= 0xFFFFFFFF
    out = bytearray()
    while value > 0x7F:
        out.append(value & 0x7F | 0x80)
        value >>= 7
    out.append(value)
    return bytes(out)


def position(x, y, z):
    return struct.pack(">Q", (x & 0x3FFFFFF) << 38 | (z & 0x3FFFFFF) << 12 | y & 0xFFF)


def use(sequence, hand=0):
    return "use_item", (varint(hand) + varint(sequence) + struct.pack(">ff", 0, 0)).hex()


def use_on(block, sequence):
    cursor = struct.pack(">fff", 0.5, 1.0, 0.5)
    return "use_item_on", (varint(0) + position(*block) + varint(1) + cursor + b"\0\0" + varint(sequence)).hex()


def interact(kind):
    return "interact", f"@{kind} 000000"


def action(number):
    return "player_action", (varint(number) + position(0, 0, 0) + varint(0) + varint(0)).hex()


def slot(number):
    return "set_carried_item", struct.pack(">H", number).hex()


CLOSE = ("container_close", "01")


def hand(item, which="mainhand"):
    return f"item replace entity Bot weapon.{which} with minecraft:{item}"


HOME = "tp Bot 0.5 -60 0.5 0 0"
COOLDOWN = 'snowball[minecraft:use_cooldown={seconds:60.0f,cooldown_group:"x:y"}] 16'
CASES = {
    "refusals": [
        ("use_item with an empty hand", ["clear Bot"], [use(20)]),
        ("the sequences 5 and 6 in one tick", [hand("stick")], [use(5), use_on(STONE, 6)]),
        ("the sequences 9 and 7 in one tick", [], [use(9), use(7)]),
        ("a chest with a snowball", [hand("snowball 16")], [use_on(CHEST, 30)]),
        ("close", [], [CLOSE]),
        ("a saddled pig with a snowball", [], [interact(PIG)]),
        ("leave the pig", ["ride Bot dismount", HOME], []),
        ("start the cooldown of the snowball", [hand(COOLDOWN)], [use(31)]),
        ("use_item on cooldown", [], [use(32)]),
        ("a chest on cooldown", [], [use_on(CHEST, 33)]),
        ("close", [], [CLOSE]),
        ("a saddled pig on cooldown", [], [interact(PIG)]),
        ("a chest in spectator mode", [hand("snowball 16"), "gamemode spectator Bot"], [use_on(CHEST, 40)]),
        ("close", [], [CLOSE]),
        ("a saddled pig in spectator mode", [], [interact(PIG)]),
        ("use_item in spectator mode", [], [use(41)]),
        ("a negative sequence", ["gamemode survival Bot"], [use(-1)]),
    ],
    "lasting": [
        ("bow in the hand", [hand("bow"), "item replace entity Bot inventory.0 with minecraft:arrow 20"], [slot(0)]),
        ("draw", [], [use(50)]),
        ("cancel_use_item", [], [action(CANCEL)]),
        ("release_use_item after the cancel", [], [action(RELEASE)]),
        ("draw", [], [use(51)]),
        ("release_use_item", [], [action(RELEASE)]),
        ("draw", [], [use(52)]),
        ("another slot", [], [slot(3)]),
        ("release_use_item with another slot", [], [action(RELEASE)]),
        ("slot back", [], [slot(0)]),
        ("draw", [], [use(53)]),
        ("swap_item_with_offhand", [], [action(SWAP)]),
        ("release_use_item after the swap", [], [action(RELEASE)]),
        ("draw with the off hand", [], [use(54, 1)]),
        ("release_use_item", [], [action(RELEASE)]),
        ("bow back in the main hand", [hand("air", "offhand"), hand("bow")], []),
        ("draw", [], [use(55)]),
        ("spectator mode during the draw", ["gamemode spectator Bot"], []),
        ("release_use_item in spectator mode", [], [action(RELEASE)]),
        ("survival mode", ["gamemode survival Bot", HOME], []),
        ("draw", [], [use(56)]),
        ("another stack in the slot", [hand("stick")], []),
        ("release_use_item after the new stack", [], [action(RELEASE)]),
        ("use_item_on on stone and use_item with a bow", [hand("bow")], [use_on(STONE, 60), use(61)]),
        ("release_use_item", [], [action(RELEASE)]),
    ],
    "open": [
        ("use_item with a snowball", [hand("snowball 16")], [use(5)]),
        ("a chest", [], [use_on(CHEST, 6)]),
        ("a saddled pig", ["clear Bot"], [interact(PIG)]),
    ],
}


def main():
    which, commands, actions = sys.argv[1:4]
    lines = [SETUP, f"WAIT {START - 4.5:.2f}"]
    sent = []
    for index, (name, setup, packets) in enumerate(CASES[which]):
        at = START + index * STEP + 0.8
        lines += [f"say CASE {name}", *setup, f"WAIT {STEP - 0.112 * (1 + len(setup)):.3f}"]
        packets = [*packets, ("client_tick_end", "")]
        sent += [f"{at + k / 1000:.3f} {name} {body}".rstrip() for k, (name, body) in enumerate(packets)]
    with open(commands, "w") as out:
        out.write("\n".join(lines) + "\n")
    with open(actions, "w") as out:
        out.write("\n".join(sent) + "\n")
    print(int(START + len(CASES[which]) * STEP + 5))


main()
