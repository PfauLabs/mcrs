import json
import struct
import sys


def varint(b, i):
    v = s = 0
    while True:
        x = b[i]
        i += 1
        v |= (x & 0x7F) << s
        s += 7
        if not x & 0x80:
            return v, i


ids = json.load(open(sys.argv[2]))
names = {v['protocol_id']: k for k, v in ids['play']['serverbound'].items()}
data = open(sys.argv[1], 'rb').read()
if data[:8] != b'MCRSCAP\x01':
    sys.exit('not a capture')
i = 8
while i < len(data):
    micros, direction, state, _proto, n = struct.unpack('>QBBII', data[i:i + 18])
    i += 18
    p = data[i:i + n]
    if len(p) != n:
        sys.exit('truncated record at byte %d' % (i - 18))
    i += n
    if direction != 0 or state != 4:
        continue
    pid, j = varint(p, 0)
    name = names.get(pid, '')
    if 'chat' in name:
        print(json.dumps({'t_ms': micros // 1000, 'packet': name, 'tail': p[-6:].hex()}))
