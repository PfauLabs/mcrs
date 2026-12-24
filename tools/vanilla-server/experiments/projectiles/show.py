"""Prints each case of a server log with the entity data after each stepped tick.

usage: python3 -I show.py OUT_DIR/server/server.log
"""
import re
import sys

row = []


def flush():
    if row:
        print(" | ".join(row))
    row.clear()


for line in open(sys.argv[1]):
    message = re.search(r"\]: (?:System chat: )?(.*)$", line)
    if not message:
        continue
    text = message.group(1)
    if "CASE" in text:
        flush()
        print("\n" + text.split("CASE", 1)[1].strip())
    elif "Stepping" in text:
        flush()
        row.append("  " + text.split("Stepping ")[1])
    elif "entity data: " in text:
        row.append(text.split("entity data: ")[1])
    elif "No entity was found" in text:
        row.append("gone")
flush()
