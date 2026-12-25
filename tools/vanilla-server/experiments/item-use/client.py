"""Prints the input file of the vanilla client for client.commands.

usage: python3 -I client.py > client.input
"""
STONE, CHEST, PIG, AIR = (0, 0), (-90, 30), (90, 45), (180, -60)
NONE, SNOWBALL = "air", "snowball 16"
COOLDOWN = 'snowball[use_cooldown={seconds:60.0f,cooldown_group:"x:y"}] 16'
CASES = [
    ("pig, stick and stone", PIG, "stick", "stone", 1),
    ("pig, nothing and snowball", PIG, NONE, SNOWBALL, 1),
    ("pig, snowball and stone", PIG, SNOWBALL, "stone", 1),
    ("pig, stick and nothing", PIG, "stick", NONE, 1),
    ("stone, stick and stone", STONE, "stick", "stone", 1),
    ("stone, nothing and snowball", STONE, NONE, SNOWBALL, 1),
    ("stone, snowball and stone", STONE, SNOWBALL, "stone", 1),
    ("stone, stick and nothing", STONE, "stick", NONE, 1),
    ("stone, dirt and snowball", STONE, "dirt", SNOWBALL, 1),
    ("chest, snowball and stone", CHEST, SNOWBALL, "stone", 1),
    ("air, stick and stone", AIR, "stick", "stone", 1),
    ("air, nothing and snowball", AIR, NONE, SNOWBALL, 1),
    ("air, snowball and snowball", AIR, SNOWBALL, SNOWBALL, 1),
    ("air, nothing and nothing", AIR, NONE, NONE, 1),
    ("stone, stick and nothing, key down for 20 ticks", STONE, "stick", NONE, 20),
    ("air, snowball and nothing, key down for 20 ticks", AIR, SNOWBALL, NONE, 20),
    ("air, bow and nothing, key down for 20 ticks", AIR, "bow", NONE, 20),
    ("stone, bow and nothing, key down for 20 ticks", STONE, "bow", NONE, 20),
    ("air, snowball on cooldown, key down for 20 ticks", AIR, COOLDOWN, NONE, 20),
    ("chest, snowball on cooldown", CHEST, COOLDOWN, NONE, 1),
]

print("auto 140\n0 none 0 0\nchat 10 /item replace entity @s inventory.0 with minecraft:arrow 20")
tick = 60
for name, (yaw, pitch), main, off, ticks in CASES:
    print(f"chat {tick - 1} /fill -1 -59 1 1 -57 1 minecraft:air")
    print(f"chat {tick} /item replace entity @s weapon.mainhand with minecraft:{main}")
    print(f"chat {tick + 2} /item replace entity @s weapon.offhand with minecraft:{off}")
    print(f"chat {tick + 4} /tp @s 0.5 -60 0.5 {yaw} {pitch}")
    print(f"chat {tick + 6} CASE {name}")
    print(f"{tick + 22} use {yaw} {pitch}\n{tick + 22 + ticks} none")
    tick += ticks + 38
    if name.startswith("chest"):
        print(f"{tick} close")
        tick += 8
print(f"{tick + 10} leave")
