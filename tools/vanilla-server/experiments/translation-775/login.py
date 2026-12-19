import json
import socket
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


def read_frame(stream):
    length = shift = 0
    while True:
        byte = stream.read(1)
        if not byte:
            return None
        length |= (byte[0] & 0x7F) << shift
        shift += 7
        if not byte[0] & 0x80:
            break
    return stream.read(length)


def main():
    port, key = int(sys.argv[1]), sys.argv[2]
    reason = json.dumps({"text": "h", "hover_event": {"action": "show_item", "id": key}}).encode()
    listener = socket.socket()
    listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    listener.bind(("127.0.0.1", port))
    listener.listen(1)
    print("listening", flush=True)
    client, _ = listener.accept()
    stream = client.makefile("rb")
    read_frame(stream)
    read_frame(stream)
    body = varint(0) + varint(len(reason)) + reason
    client.sendall(varint(len(body)) + body)
    print("sent", reason.decode(), flush=True)
    stream.read()


if __name__ == "__main__":
    main()
