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


def stack(b, i):
    count, i = varint(b, i)
    if count <= 0:
        return None
    item, i = varint(b, i)
    return {'item_id': item, 'count': count}


def main():
    ids = json.load(open(sys.argv[2]))
    play_in = {v['protocol_id']: k for k, v in ids['play']['clientbound'].items()}
    play_out = {v['protocol_id']: k for k, v in ids['play']['serverbound'].items()}
    data = open(sys.argv[1], 'rb').read()
    if data[:8] != b'MCRSCAP\x01':
        sys.exit('not a capture')
    i = 8
    while i < len(data):
        micros, direction, state, _proto, n = struct.unpack('>QBBII', data[i:i + 18])
        i += 18
        p = data[i:i + n]
        i += n
        if state != 4:
            continue
        pid, j = varint(p, 0)
        row = {'t_ms': micros // 1000}
        name = (play_out if direction == 0 else play_in).get(pid)
        if name == 'minecraft:pick_item_from_block':
            v = struct.unpack('>q', p[j:j + 8])[0]
            row.update(packet='pick_item_from_block', x=v >> 38, y=((v & 0xFFF) ^ 0x800) - 0x800,
                       z=(((v >> 12) & 0x3FFFFFF) ^ 0x2000000) - 0x2000000, include_data=p[j + 8] == 1)
        elif name == 'minecraft:pick_item_from_entity':
            eid, j = varint(p, j)
            row.update(packet='pick_item_from_entity', id=eid, include_data=p[j] == 1)
        elif name == 'minecraft:set_carried_item':
            row.update(packet='set_carried_item', slot=struct.unpack('>h', p[j:j + 2])[0])
        elif name == 'minecraft:chat_command':
            n2, j = varint(p, j)
            row.update(packet='chat_command', command=p[j:j + n2].decode('utf-8'))
        elif name == 'minecraft:set_held_slot':
            row.update(packet='set_held_slot', slot=varint(p, j)[0])
        elif name == 'minecraft:container_set_slot':
            container, j = varint(p, j)
            state_id, j = varint(p, j)
            slot = struct.unpack('>h', p[j:j + 2])[0]
            row.update(packet='container_set_slot', container=container, slot=slot, stack=stack(p, j + 2))
        elif name == 'minecraft:set_player_inventory':
            slot, j = varint(p, j)
            row.update(packet='set_player_inventory', slot=slot, stack=stack(p, j))
        else:
            continue
        row['direction'] = 'serverbound' if direction == 0 else 'clientbound'
        print(json.dumps(row))


main()
