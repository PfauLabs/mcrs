"""Prints the console lines of the experiment for ../translation-776/run.sh.

usage: python3 -I commands.py >COMMANDS
"""
PEACEFUL = "mooshroom polar_bear villager iron_golem polar_bear frog polar_bear polar_bear".split()
HOSTILE = "zombie husk drowned skeleton stray spider cave_spider creeper".split()
LAND_MOBS = HOSTILE + ["mooshroom", "polar_bear", "villager", "iron_golem"]
PLACES = ("2.5 104 0.5", "0.5 95 0.5", "-1.5 104 0.5", "0.5 95 0.5")
ROUNDS = 70

print("""gamerule advance_time false
gamerule advance_weather false
gamerule spawn_mobs false
gamerule mob_griefing false
time set midnight
forceload add -16 -16 15 15
fill -6 94 -6 6 107 6 minecraft:stone
fill -5 100 -5 5 107 5 minecraft:air
fill -1 95 -1 1 99 1 minecraft:air
JOIN
tp Bot 0.5 95 0.5
WAIT 2""")
for kind in LAND_MOBS:
    print(f"summon minecraft:{kind} 3.5 100 3.5 {{}}\nWAIT 1\nkill @e[type=!player]\nWAIT 0.3")
print("tick rate 100")
for kinds in (PEACEFUL, HOSTILE):
    for number in range(2):
        for at, kind in enumerate(kinds):
            x, z = (at % 4) * 2.5 - 3.5, (3.5 if at < 4 else -3.5) - number
            print(f"summon minecraft:{kind} {x} 100 {z} {{PersistenceRequired:1b}}")
    for _ in range(ROUNDS):
        for place in PLACES:
            print(f"tp Bot {place}\nWAIT 0.25")
    print("kill @e[type=!player]\nWAIT 1")
