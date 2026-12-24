import base64
import json
import os
import socket
import struct
import sys
import time

PROTOCOL = 778


def varint(v):
    v &= 0xFFFFFFFF
    out = bytearray()
    while True:
        b = v & 0x7F
        v >>= 7
        if v:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def read_varint(b, i):
    v = s = 0
    while True:
        x = b[i]
        i += 1
        v |= (x & 0x7F) << s
        s += 7
        if not x & 0x80:
            if v & 0x80000000:
                v -= 1 << 32
            return v, i


def string(s):
    e = s.encode('utf-8')
    return varint(len(e)) + e


def read_string(b, i):
    n, i = read_varint(b, i)
    return b[i:i + n].decode('utf-8'), i + n


def nbt_payload(t, b, i):
    sizes = {1: '>b', 2: '>h', 3: '>i', 4: '>q', 5: '>f', 6: '>d'}
    if t in sizes:
        n = struct.calcsize(sizes[t])
        return struct.unpack(sizes[t], b[i:i + n])[0], i + n
    if t == 7:
        n = struct.unpack('>i', b[i:i + 4])[0]
        return list(b[i + 4:i + 4 + n]), i + 4 + n
    if t == 8:
        n = struct.unpack('>H', b[i:i + 2])[0]
        return b[i + 2:i + 2 + n].decode('utf-8', 'replace'), i + 2 + n
    if t == 9:
        et = b[i]
        n = struct.unpack('>i', b[i + 1:i + 5])[0]
        i += 5
        out = []
        for _ in range(n):
            v, i = nbt_payload(et, b, i)
            out.append(v)
        return out, i
    if t == 10:
        out = {}
        while True:
            et = b[i]
            i += 1
            if et == 0:
                return out, i
            n = struct.unpack('>H', b[i:i + 2])[0]
            k = b[i + 2:i + 2 + n].decode('utf-8')
            out[k], i = nbt_payload(et, b, i + 2 + n)
    if t == 11:
        n = struct.unpack('>i', b[i:i + 4])[0]
        return list(struct.unpack('>%di' % n, b[i + 4:i + 4 + 4 * n])), i + 4 + 4 * n
    if t == 12:
        n = struct.unpack('>i', b[i:i + 4])[0]
        return list(struct.unpack('>%dq' % n, b[i + 4:i + 4 + 8 * n])), i + 4 + 8 * n
    raise ValueError(t)


def nbt(b, i):
    return nbt_payload(b[i], b, i + 1)


class Closed(Exception):
    pass


class Conn:
    def __init__(self, host, port, name):
        self.s = socket.create_connection((host, port))
        self.buf = b''
        self.name = name
        self.events = []

    def send(self, pid, body=b''):
        p = varint(pid) + body
        self.s.sendall(varint(len(p)) + p)

    def recv(self, timeout):
        self.s.settimeout(timeout)
        while True:
            if self.buf:
                try:
                    n, i = read_varint(self.buf, 0)
                except IndexError:
                    n = None
                if n is not None and len(self.buf) >= i + n:
                    p = self.buf[i:i + n]
                    self.buf = self.buf[i + n:]
                    pid, j = read_varint(p, 0)
                    return pid, p[j:]
            try:
                d = self.s.recv(65536)
            except socket.timeout:
                return None
            if not d:
                raise Closed()
            self.buf += d

    def login(self):
        host, port = self.s.getpeername()[:2]
        self.send(0, varint(PROTOCOL) + string(host) + struct.pack('>H', port) + varint(2))
        self.send(0, string(self.name) + bytes(16))
        state = 'login'
        while True:
            r = self.recv(30)
            if r is None:
                raise RuntimeError('login timeout')
            pid, body = r
            if state == 'login':
                if pid == 0:
                    raise RuntimeError('login refused: ' + read_string(body, 0)[0])
                if pid == 2:
                    self.send(3)
                    self.send(0, string('en_us') + bytes([2]) + varint(0) + b'\x01' + bytes([0x7F])
                              + varint(1) + b'\x00' + b'\x01' + varint(0))
                    state = 'configuration'
                elif pid == 4:
                    tx, _ = read_varint(body, 0)
                    self.send(2, varint(tx) + b'\x00')
                elif pid == 5:
                    key, _ = read_string(body, 0)
                    self.send(4, string(key) + b'\x00')
                else:
                    raise RuntimeError('unexpected login packet %d' % pid)
            elif state == 'configuration':
                if pid == 2:
                    raise RuntimeError('configuration refused')
                if pid == 3:
                    self.send(3)
                    state = 'play'
                elif pid == 4:
                    self.send(4, body)
                elif pid == 5:
                    self.send(5, body)
                elif pid == 15:
                    self.send(7, body)
                elif pid == 20:
                    self.send(9)
            else:
                if pid == 51:
                    self.send(44)
                    return
                self.handle(pid, body)

    def handle(self, pid, body):
        if pid == 46:
            self.send(28, body)
        elif pid == 63:
            self.send(45, body)
        elif pid == 12:
            self.send(11, struct.pack('>f', 20.0))
        elif pid == 125:
            content, j = nbt(body, 0)
            self.events.append({'system_chat': content, 'overlay': body[j]})
        elif pid == 67:
            gi, j = read_varint(body, 0)
            j += 16
            _, j = read_varint(body, j)
            signed = body[j] == 1
            j += 1 + (256 if signed else 0)
            content, j = read_string(body, j)
            self.events.append({'player_chat': content, 'global_index': gi, 'signature': signed})
        elif pid == 34:
            content, _ = nbt(body, 0)
            self.events.append({'disguised_chat': content})
        elif pid == 33:
            reason, _ = nbt(body, 0)
            self.events.append({'disconnect': reason})
        elif pid == 19:
            container, j = read_varint(body, 0)
            state_id, j = read_varint(body, j)
            count, j = read_varint(body, j)
            self.events.append({'container_set_content': container, 'state_id': state_id, 'slots': count})
        elif pid == 85:
            self.events.append({'respawn': True})

    def pump(self, seconds):
        end = time.time() + seconds
        while True:
            left = end - time.time()
            if left <= 0:
                return True
            try:
                r = self.recv(left)
            except (Closed, ConnectionResetError):
                return False
            if r is not None:
                self.handle(*r)

    def take(self):
        e, self.events = self.events, []
        return e


def signed_command(command, timestamp=None, salt=None, entries=(), offset=0, ack=b'\x00\x00\x00',
                   checksum=1):
    if timestamp is None:
        timestamp = int(time.time() * 1000)
    if salt is None:
        salt = struct.unpack('>q', os.urandom(8))[0]
    body = string(command) + struct.pack('>qq', timestamp, salt) + varint(len(entries))
    for name, signature in entries:
        body += string(name) + signature
    return body + varint(offset) + ack + struct.pack('>b', checksum)


JUNK = bytes(256)
HOUR = 3600 * 1000
SELF_MADE_KEY = bytes.fromhex(
    '30819f300d06092a864886f70d010101050003818d0030818902818100c056346da54fe3a2cc088647dd8d8abea2a8ef9049ff2617476a251778336fcf8f049e52dd2e27fd172af8faf84d1c71309b73dcefad190d9a0a4ff85923ccc73397bfa221b8a47c9671dcd8c3ed31274fe09de92a21340ef8f6e3486822c813330fd54ccb8ee247aea7da6702424c8cf0951a39bf08d000f3452d7e0ff5548f0203010001')


def chat(message, signature=None):
    body = string(message) + struct.pack('>qq', int(time.time() * 1000), struct.unpack('>q', os.urandom(8))[0])
    body += b'\x00' if signature is None else b'\x01' + signature
    return body + varint(0) + b'\x00\x00\x00' + struct.pack('>b', 1)


def client_information(chat_mode):
    return (string('en_us') + bytes([2]) + varint(chat_mode) + b'\x01' + bytes([0x7F])
            + varint(1) + b'\x00' + b'\x01' + varint(0))


def session_update(expires_at, public_key, key_signature):
    return (os.urandom(16) + struct.pack('>q', expires_at) + varint(len(public_key)) + public_key
            + varint(len(key_signature)) + key_signature)


CASES = [
    ('valid', 8, lambda: signed_command('say c-valid')),
    ('checksum-zero', 8, lambda: signed_command('say c-checksum-zero', checksum=0)),
    ('timestamp-back', 8, lambda: signed_command('say c-timestamp-back', timestamp=int(time.time() * 1000) - HOUR)),
    ('timestamp-zero', 8, lambda: signed_command('say c-timestamp-zero', timestamp=0, salt=0)),
    ('entry-matched', 8, lambda: signed_command('say c-entry-matched', entries=[('message', JUNK)])),
    ('entry-twice', 8, lambda: signed_command('say c-entry-twice', entries=[('message', JUNK), ('message', JUNK)])),
    ('entry-unknown', 8, lambda: signed_command('say c-entry-unknown', entries=[('nope', JUNK)])),
    ('no-message-argument', 8, lambda: signed_command('list')),
    ('no-message-argument-entry', 8, lambda: signed_command('list', entries=[('message', JUNK)])),
    ('after-root-redirect', 8, lambda: signed_command('execute as @s run say c-after-root-redirect')),
    ('after-root-redirect-entry', 8, lambda: signed_command('execute as @s run say c-after-root-redirect-entry', entries=[('message', JUNK)])),
    ('unsigned-packet', 7, lambda: string('say c-unsigned-packet')),
    ('offset-one', 8, lambda: signed_command('say c-offset-one', offset=1)),
    ('offset-negative', 8, lambda: signed_command('say c-offset-negative', offset=-1)),
    ('ack-bit-0', 8, lambda: signed_command('say c-ack-bit-0', ack=b'\x01\x00\x00')),
    ('ack-bit-19', 8, lambda: signed_command('say c-ack-bit-19', ack=b'\x00\x00\x08')),
    ('ack-bit-20', 8, lambda: signed_command('say c-ack-bit-20', ack=b'\x00\x00\x10')),
    ('checksum-two', 8, lambda: signed_command('say c-checksum-two', checksum=2)),
    ('checksum-two-list', 8, lambda: signed_command('list', checksum=2)),
    ('illegal-character', 8, lambda: signed_command('say a§b')),
    ('illegal-character-checksum-two', 8, lambda: signed_command('say a§b', checksum=2)),
    ('unsigned-packet-illegal-character', 7, lambda: string('say a§b')),
    ('ack-offset-zero', 6, lambda: varint(0)),
    ('ack-offset-one', 6, lambda: varint(1)),
    ('chat', 9, lambda: chat('c-chat')),
    ('chat-signature-junk', 9, lambda: chat('c-chat-signature-junk', JUNK)),
    ('visibility-hidden', 14, lambda: client_information(2)),
    ('chat-hidden', 9, lambda: chat('c-chat-hidden')),
    ('command-hidden', 8, lambda: signed_command('say c-command-hidden')),
    ('visibility-full', 14, lambda: client_information(0)),
    ('session-self-made-key', 10, lambda: session_update(int(time.time() * 1000) + 24 * HOUR, SELF_MADE_KEY, bytes(512))),
    ('valid-last', 8, lambda: signed_command('say c-valid-last')),
]

RESPAWN = [
    ('keep-inventory', 'gamerule keep_inventory true'),
    ('give', 'give @s minecraft:stone 5'),
    ('say-before-kill', 'say r-before-kill'),
    ('kill', 'kill @s'),
    ('respawn', None),
    ('say-after-respawn', 'say r-after-respawn'),
    ('nether', 'execute in minecraft:the_nether run tp @s 0 100 0'),
    ('say-in-nether', 'say r-in-nether'),
    ('overworld', 'execute in minecraft:overworld run tp @s 0 100 0'),
]


def connect(host, port, name):
    c = Conn(host, port, name)
    c.login()
    c.pump(3)
    c.take()
    return c


def main():
    host, port, name, mode = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4]
    c = connect(host, port, name)
    if mode == 'checks':
        for case, pid, factory in CASES:
            c.send(pid, factory())
            alive = c.pump(3)
            print(json.dumps({'case': case, 'connected': alive, 'events': c.take()}, ensure_ascii=False), flush=True)
            if not alive:
                c = connect(host, port, name)
    elif mode == 'sessions':
        for case in map(json.loads, open(sys.argv[5])):
            c.send(10, session_update(case['expires_at'], base64.b64decode(case['public_key']),
                                      base64.b64decode(case['key_signature'])))
            alive = c.pump(1)
            print(json.dumps({**case, 'connected': alive, 'events': c.take()}, ensure_ascii=False), flush=True)
            c.s.close()
            c = connect(host, port, name)
    else:
        for step, command in RESPAWN:
            if command is None:
                c.send(12, varint(0))
            elif command.startswith('say '):
                c.send(8, signed_command(command))
            else:
                c.send(7, string(command))
            alive = c.pump(3)
            print(json.dumps({'step': step, 'connected': alive, 'events': c.take()}, ensure_ascii=False), flush=True)


main()
