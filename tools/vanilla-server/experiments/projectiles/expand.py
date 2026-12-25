"""Prints the console commands of a template for run.sh of ../translation-776.

usage: python3 -I expand.py flight.commands > flight.txt

READ <tag> <n>       steps n ticks and reads the position, the velocity and the rotation after each
BOUNCE <n>           shoots n arrows at a pig that takes no damage
TYPE <name>{<nbt>}   shoots an arrow at one entity of a type
"""
import sys


def read(tag, fields):
    print("tick step 1")
    print("WAIT 0.35")
    for field in fields:
        print(f"data get entity @e[tag={tag},limit=1] {field}")


for line in open(sys.argv[1]):
    word, _, rest = line.rstrip("\n").partition(" ")
    if word == "READ":
        tag, ticks = rest.split()
        for _ in range(int(ticks)):
            read(tag, ("Pos", "Motion", "Rotation"))
    elif word == "BOUNCE":
        for shot in range(int(rest)):
            print(f"say CASE bounce {shot}")
            print('summon pig 5.5 100 0.5 {NoAI:1b,NoGravity:1b,Invulnerable:1b,Tags:["p"]}')
            print('summon arrow 2.5 100.5 0.5 {Motion:[3.0d,0.0d,0.0d],NoGravity:1b,Tags:["a"]}')
            read("a", ("Pos", "Motion", "Rotation"))
            read("a", ("Pos", "Motion", "Rotation"))
            print("kill @e[type=pig]")
            print("kill @e[type=arrow]")
    elif word == "TYPE":
        name, _, nbt = rest.partition("{")
        tags = 'NoGravity:1b,Tags:["p"]' + ("," + nbt[:-1] if nbt else "")
        print(f"say CASE type {name}")
        print(f"summon {name} 5.5 100 0.5 {{{tags}}}")
        print('summon arrow 2.5 100.3 0.5 {Motion:[6.0d,0.0d,0.0d],NoGravity:1b,Tags:["a"]}')
        read("a", ("Pos", "Motion"))
        print("kill @e[type=arrow]")
        print("kill @e[tag=p]")
    else:
        print(line.rstrip("\n"))
