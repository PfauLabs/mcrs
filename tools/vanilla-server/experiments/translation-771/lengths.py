"""Compares the packets of the captures of two releases, packet name by packet name.

usage: python3 -I lengths.py PROTOCOL_A PACKETS_JSON_A PROTOCOL_B PACKETS_JSON_B --a CAP... --b CAP...

The captures of each release are the output of bot.py (`session.cap`). The script lists the packet
names that only one release has. For each other packet name, it compares the set of body lengths
over all captures of one release with the set of the other release. A line `LENGTHS` names a
packet whose sets differ. A random value, a count or a time can also make the sets differ, so
the reader checks each such packet.
"""
import collections
import sys

sys.path.insert(0, "../translation-776")
import decode


def collect(protocol, packets_json, caps):
    lengths = collections.defaultdict(set)
    for cap in caps:
        for _, state, direction, name, body in decode.packets(protocol, packets_json, cap):
            lengths[(state, direction, name)].add(len(body))
    return lengths


def main():
    args = sys.argv[1:]
    split = args.index("--a")
    middle = args.index("--b")
    first = collect(int(args[0]), args[1], args[split + 1 : middle])
    second = collect(int(args[2]), args[3], args[middle + 1 :])
    for key in sorted(set(first) | set(second)):
        if key not in first:
            print("ONLY B", key)
        elif key not in second:
            print("ONLY A", key)
        elif first[key] != second[key]:
            print("LENGTHS", key, sorted(first[key]), sorted(second[key]))


main()
