import importlib.util
import sys


def load(path):
    spec = importlib.util.spec_from_file_location("decode", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main():
    decode_path, protocol, packets_json, cap, marker = sys.argv[1:6]
    decode = load(decode_path)
    needle = marker.encode()
    counts = {}
    for _, state, direction, name, body in decode.packets(int(protocol), packets_json, cap):
        if direction and needle in body:
            key = "%s %s" % (state, name)
            counts[key] = counts.get(key, 0) + 1
    for key in sorted(counts):
        print(key, counts[key])


if __name__ == "__main__":
    main()
