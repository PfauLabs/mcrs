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


def string(b, i):
    n, i = varint(b, i)
    return b[i:i + n].decode('utf-8'), i + n


def nbt_payload(t, b, i):
    if t == 1:
        return struct.unpack('>b', b[i:i + 1])[0], i + 1
    if t == 2:
        return struct.unpack('>h', b[i:i + 2])[0], i + 2
    if t == 3:
        return struct.unpack('>i', b[i:i + 4])[0], i + 4
    if t == 4:
        return struct.unpack('>q', b[i:i + 8])[0], i + 8
    if t == 5:
        return struct.unpack('>f', b[i:i + 4])[0], i + 4
    if t == 6:
        return struct.unpack('>d', b[i:i + 8])[0], i + 8
    if t == 7:
        n = struct.unpack('>i', b[i:i + 4])[0]
        i += 4
        return list(b[i:i + n]), i + n
    if t == 8:
        n = struct.unpack('>H', b[i:i + 2])[0]
        i += 2
        return b[i:i + n].decode('utf-8', 'replace'), i + n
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
            i += 2
            k = b[i:i + n].decode('utf-8')
            i += n
            out[k], i = nbt_payload(et, b, i)
    if t == 11:
        n = struct.unpack('>i', b[i:i + 4])[0]
        i += 4
        return list(struct.unpack('>%di' % n, b[i:i + 4 * n])), i + 4 * n
    if t == 12:
        n = struct.unpack('>i', b[i:i + 4])[0]
        i += 4
        return list(struct.unpack('>%dq' % n, b[i:i + 8 * n])), i + 8 * n
    raise ValueError(t)


def nbt(b, i):
    t = b[i]
    return nbt_payload(t, b, i + 1)


def uuid(b, i):
    return b[i:i + 16].hex(), i + 16


def chat_type(b, i, types):
    h, i = varint(b, i)
    if h == 0:
        return {'inline': True}, i
    name = types[h - 1] if h - 1 < len(types) else None
    return {'holder': h, 'name': name}, i


def bound_tail(b, i, types):
    ct, i = chat_type(b, i, types)
    sender, i = nbt(b, i)
    target = None
    if b[i]:
        target, i = nbt(b, i + 1)
    else:
        i += 1
    return {'chat_type': ct, 'sender_name': sender, 'target_name': target}, i


def player_chat(p, j, types):
    out = {}
    out['global_index'], j = varint(p, j)
    out['sender'], j = uuid(p, j)
    out['index'], j = varint(p, j)
    has_sig = p[j]
    j += 1
    out['signature'] = has_sig == 1
    if has_sig:
        j += 256
    out['content'], j = string(p, j)
    out['timestamp_present'] = struct.unpack('>q', p[j:j + 8])[0] > 0
    j += 8
    out['salt'] = struct.unpack('>q', p[j:j + 8])[0]
    j += 8
    n, j = varint(p, j)
    out['last_seen'] = n
    for _ in range(n):
        v, j = varint(p, j)
        if v == 0:
            j += 256
    if p[j]:
        out['unsigned_content'], j = nbt(p, j + 1)
    else:
        out['unsigned_content'] = None
        j += 1
    out['filter_type'], j = varint(p, j)
    if out['filter_type'] == 2:
        n, j = varint(p, j)
        j += n
    tail, j = bound_tail(p, j, types)
    out.update(tail)
    out['rest'] = len(p) - j
    return out


def main():
    ids = json.load(open(sys.argv[2]))
    play_in = {v['protocol_id']: k for k, v in ids['play']['clientbound'].items()}
    play_out = {v['protocol_id']: k for k, v in ids['play']['serverbound'].items()}
    conf = {v['protocol_id']: k for k, v in ids['configuration']['clientbound'].items()}
    data = open(sys.argv[1], 'rb').read()
    if data[:8] != b'MCRSCAP\x01':
        sys.exit('not a capture')
    i = 8
    types = []
    while i < len(data):
        micros, direction, state, _proto, n = struct.unpack('>QBBII', data[i:i + 18])
        i += 18
        p = data[i:i + n]
        if len(p) != n:
            sys.exit('truncated record at byte %d' % (i - 18))
        i += n
        pid, j = varint(p, 0)
        if direction == 1 and state == 3 and conf.get(pid) == 'minecraft:registry_data':
            reg, j = string(p, j)
            if reg == 'minecraft:chat_type':
                c, j = varint(p, j)
                for _ in range(c):
                    k, j = string(p, j)
                    has = p[j]
                    j += 1
                    if has:
                        _, j = nbt(p, j)
                    types.append(k)
                print(json.dumps({'chat_type_registry': types}))
            continue
        if state != 4:
            continue
        row = {'t_ms': micros // 1000}
        if direction == 0:
            name = play_out.get(pid)
            if name == 'minecraft:chat_command':
                row['packet'] = 'chat_command'
                row['command'], j = string(p, j)
            elif name == 'minecraft:chat_command_signed':
                row['packet'] = 'chat_command_signed'
                row['command'], j = string(p, j)
                j += 16
                row['argument_signatures'], j = varint(p, j)
                row['tail'] = p[j:].hex()
            else:
                continue
        else:
            name = play_in.get(pid)
            if name == 'minecraft:disguised_chat':
                row['packet'] = 'disguised_chat'
                row['message'], j = nbt(p, j)
                tail, j = bound_tail(p, j, types)
                row.update(tail)
                row['rest'] = len(p) - j
            elif name == 'minecraft:player_chat':
                row['packet'] = 'player_chat'
                row.update(player_chat(p, j, types))
            elif name == 'minecraft:system_chat':
                row['packet'] = 'system_chat'
                row['content'], j = nbt(p, j)
                row['overlay'] = p[j]
            else:
                continue
        print(json.dumps(row, ensure_ascii=False))


main()
