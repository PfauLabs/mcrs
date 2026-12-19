import importlib.util
import json
import sys


def load(path):
    spec = importlib.util.spec_from_file_location("decode", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def nodes(decode, body, argument_types):
    count, pos = decode.varint(body, 0)
    result = []
    for _ in range(count):
        flags = body[pos]
        pos += 1
        children = []
        n, pos = decode.varint(body, pos)
        for _ in range(n):
            child, pos = decode.varint(body, pos)
            children.append(child)
        if flags & 8:
            _, pos = decode.varint(body, pos)
        kind = flags & 3
        name, pid = "", None
        if kind in (1, 2):
            name, pos = decode.string(body, pos)
        if kind == 2:
            pid, pos = decode.varint(body, pos)
            pos = decode.parser_properties(argument_types[pid], body, pos)
        if flags & 0x10:
            _, pos = decode.string(body, pos)
        result.append((kind, name, pid, children))
    root, _ = decode.varint(body, pos)
    return result, root


def main():
    decode = load(sys.argv[1])
    protocol, packets_json, cap, wanted = int(sys.argv[2]), sys.argv[3], sys.argv[4], int(sys.argv[5])
    registries = json.load(open(packets_json.replace("packets.json", "registries.json")))
    argument_types = decode.argument_types(registries)
    for _, _, _, name, body in decode.packets(protocol, packets_json, cap):
        if name != "commands":
            continue
        tree, root = nodes(decode, body, argument_types)
        paths = {root: ""}
        queue = [root]
        while queue:
            index = queue.pop(0)
            for child in tree[index][3]:
                if child not in paths:
                    paths[child] = (paths[index] + " " + tree[child][1]).strip()
                    queue.append(child)
        for index, (kind, node, pid, _) in enumerate(tree):
            if kind != 2 or pid != wanted:
                continue
            parents = [p for p, entry in enumerate(tree) if index in entry[3]]
            for parent in parents:
                siblings = [tree[c][1] for c in tree[parent][3] if c != index]
                print("%s | %s | siblings: %s" % (paths.get(index, "?"), argument_types[pid], " ".join(siblings)))
        print("--")


if __name__ == "__main__":
    main()
