import hashlib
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


def packed_pos(x, y, z):
    return struct.pack('>q', ((x & 0x3FFFFFF) << 38) | ((z & 0x3FFFFFF) << 12) | (y & 0xFFF))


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


class Registries:
    def __init__(self, path):
        d = json.load(open(path))
        self.items = {v['protocol_id']: k for k, v in d['minecraft:item']['entries'].items()}
        self.entity_types = {v['protocol_id']: k for k, v in d['minecraft:entity_type']['entries'].items()}
        self.blocks = sorted(d['minecraft:block']['entries'], key=lambda k: d['minecraft:block']['entries'][k]['protocol_id'])
        self.entity_names = sorted(d['minecraft:entity_type']['entries'])


def stack(b, i, reg):
    count, i = read_varint(b, i)
    if count <= 0:
        return None, i
    item, i = read_varint(b, i)
    added, i = read_varint(b, i)
    removed, i = read_varint(b, i)
    return {'item': reg.items.get(item, item), 'count': count, 'added': added, 'removed': removed}, i


class Closed(Exception):
    pass


class Conn:
    def __init__(self, host, port, name, reg):
        self.s = socket.create_connection((host, port))
        self.buf = b''
        self.name = name
        self.reg = reg
        self.events = []
        self.entities = {}
        self.pose = [0.0, 0.0, 0.0, 0.0, 0.0]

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
        reg = self.reg
        if pid == 46:
            self.send(28, body)
        elif pid == 63:
            self.send(45, body)
        elif pid == 12:
            self.send(11, struct.pack('>f', 20.0))
        elif pid == 74:
            tp, j = read_varint(body, 0)
            x, y, z = struct.unpack('>ddd', body[j:j + 24])
            yaw, pitch = struct.unpack('>ff', body[j + 48:j + 56])
            flags = struct.unpack('>i', body[j + 56:j + 60])[0]
            old = self.pose
            new = [x, y, z, yaw, pitch]
            for k in range(5):
                if flags & (1 << k):
                    new[k] += old[k]
            self.pose = new
            self.send(0, varint(tp) + struct.pack('>dddff', *new))
        elif pid == 1:
            eid, j = read_varint(body, 0)
            uid = body[j:j + 16]
            j += 16
            etype, j = read_varint(body, j)
            x, y, z = struct.unpack('>ddd', body[j:j + 24])
            self.entities[eid] = (reg.entity_types.get(etype, etype), x, y, z, uid)
        elif pid == 79:
            n, j = read_varint(body, 0)
            for _ in range(n):
                eid, j = read_varint(body, j)
                self.entities.pop(eid, None)
        elif pid == 108:
            slot, _ = read_varint(body, 0)
            self.events.append({'set_held_slot': slot})
        elif pid == 21:
            container, j = read_varint(body, 0)
            state_id, j = read_varint(body, j)
            slot = struct.unpack('>h', body[j:j + 2])[0]
            st, _ = stack(body, j + 2, reg)
            self.events.append({'container_set_slot': slot, 'container': container, 'state_id': state_id,
                                'stack': st})
        elif pid == 111:
            slot, j = read_varint(body, 0)
            st, _ = stack(body, j, reg)
            self.events.append({'set_player_inventory': slot, 'stack': st})
        elif pid == 99:
            st, _ = stack(body, 0, reg)
            self.events.append({'set_cursor_item': st})
        elif pid == 19:
            container, j = read_varint(body, 0)
            state_id, j = read_varint(body, j)
            self.events.append({'container_set_content': container, 'state_id': state_id})
        elif pid == 125:
            content, j = nbt(body, 0)
            self.events.append({'system_chat': content, 'overlay': body[j]})
        elif pid == 33:
            reason, _ = nbt(body, 0)
            self.events.append({'disconnect': reason})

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

    def select(self, slot):
        self.send(54, struct.pack('>h', slot))

    def pick_block(self, pos, include):
        self.send(36, packed_pos(*pos) + bytes([1 if include else 0]))

    def pick_entity(self, eid, include):
        self.send(37, varint(eid) + bytes([1 if include else 0]))

    def newest(self, etype):
        ids = [eid for eid, e in self.entities.items() if e[0] == etype]
        return max(ids) if ids else None


class Console:
    def __init__(self, fifo, log):
        self.fifo = open(fifo, 'w')
        self.log = log

    def mark(self):
        return os.path.getsize(self.log)

    def since(self, mark):
        with open(self.log, 'rb') as f:
            f.seek(mark)
            text = f.read().decode('utf-8', 'replace')
        out = []
        for line in text.splitlines():
            i = line.find(']: ')
            out.append(line[i + 3:] if i >= 0 else line)
        return out

    def run(self, lines):
        for line in lines:
            self.fifo.write(line + '\n')
        self.fifo.flush()


def connect(host, port, name, reg):
    c = Conn(host, port, name, reg)
    c.login()
    c.pump(3)
    c.take()
    return c


def run_case(c, con, case, others):
    c.pump(0.2)
    c.take()
    con.run(case.get('setup', []))
    c.pump(case.get('settle', 1.0))
    if 'select' in case:
        c.select(case['select'])
        c.pump(0.3)
    c.take()
    pick = case['pick']
    if pick[0] == 'block':
        c.pick_block(pick[1], pick[2])
        target = None
    else:
        who = others.get(pick[1])
        eid = who if who is not None else c.newest(pick[1])
        if pick[1].startswith('ender_dragon+'):
            dragon = c.newest('minecraft:ender_dragon')
            eid = None if dragon is None else dragon + int(pick[1].split('+')[1])
        target = eid
        if eid is not None:
            c.pick_entity(eid, pick[2])
    c.pump(0.6)
    events = c.take()
    mark = con.mark()
    con.run(case.get('read', ['data get entity Picker SelectedItemSlot', 'data get entity Picker Inventory']))
    c.pump(0.6)
    return {'case': case['id'], 'target': target, 'events': events, 'read_events': c.take(),
            'console': con.since(mark)}


def sweep_blocks(c, con, reg):
    con.run(['gamemode creative Picker', 'difficulty easy', 'tick freeze', 'tp Picker 0.5 -60 0.5 0 0'])
    c.pump(2)
    pos = (2, -60, 0)
    for block in reg.blocks:
        c.take()
        mark = con.mark()
        con.run(['setblock 2 -60 0 minecraft:air', 'setblock 2 -60 0 %s' % block,
                 'execute if block 2 -60 0 %s' % block, 'clear Picker', 'item replace entity Picker weapon.offhand with minecraft:air'])
        c.pump(0.35)
        c.take()
        c.pick_block(pos, False)
        c.pump(0.3)
        events = c.take()
        print(json.dumps({'block': block, 'events': events, 'console': con.since(mark)}), flush=True)


BE_DATA = ('{CustomName:"n",lock:{items:"minecraft:stick"},Items:[{Slot:0b,id:"minecraft:dirt",count:1}],'
           'item:{id:"minecraft:dirt",count:1},RecordItem:{id:"minecraft:music_disc_cat",count:1},'
           'Book:{id:"minecraft:written_book",count:1,components:{"minecraft:written_book_content":{title:"t",author:"a"}}},'
           'bees:[{entity_data:{id:"minecraft:bee"},min_ticks_in_hive:0,ticks_in_hive:0}],'
           'front_text:{messages:["a","","",""]},is_waxed:1b,patterns:[{pattern:"minecraft:stripe_top",color:"red"}],'
           'sherds:{front:"minecraft:angler_pottery_sherd"},profile:{name:"Target"},note_block_sound:"minecraft:block.note_block.bell",'
           'Command:"say x",primary_effect:"minecraft:speed"}')
BE_LOOT = '{LootTable:"minecraft:chests/simple_dungeon",LootTableSeed:5L}'


def sweep_block_entities(c, con, reg, payload):
    con.run(['gamemode creative Picker', 'difficulty easy', 'tick freeze', 'tp Picker 0.5 -60 0.5 0 0'])
    c.pump(2)
    pos = (2, -60, 0)
    for block in reg.blocks:
        c.take()
        mark = con.mark()
        con.run(['setblock 2 -60 0 minecraft:air', 'setblock 2 -60 0 %s' % block, 'data get block 2 -60 0'])
        c.pump(0.3)
        if not any('has the following block data' in line for line in con.since(mark)):
            continue
        mark = con.mark()
        con.run(['data merge block 2 -60 0 ' + payload, 'data get block 2 -60 0', 'clear Picker'])
        c.pump(0.35)
        c.take()
        c.pick_block(pos, True)
        c.pump(0.3)
        events = c.take()
        con.run(['data get entity Picker Inventory'])
        c.pump(0.3)
        print(json.dumps({'block': block, 'events': events, 'console': con.since(mark)}), flush=True)


def sweep_entities(c, con, reg):
    con.run(['gamemode creative Picker', 'difficulty easy', 'tick freeze', 'tp Picker 0.5 -60 0.5 0 0', 'kill @e[type=!player]'])
    c.pump(2)
    for name in reg.entity_names:
        if name == 'minecraft:player':
            continue
        c.take()
        mark = con.mark()
        con.run(['kill @e[type=!player]', 'clear Picker',
                 'summon %s 3.5 -60 0.5 {NoAI:1b,NoGravity:1b,Silent:1b,Invulnerable:1b}' % name])
        c.pump(0.6)
        c.take()
        eid = c.newest(name)
        if eid is not None:
            c.pick_entity(eid, False)
        c.pump(0.3)
        events = c.take()
        print(json.dumps({'entity': name, 'target': eid, 'events': events, 'console': con.since(mark)}), flush=True)


def main():
    host, port, fifo, log, registries, mode = sys.argv[1:7]
    reg = Registries(registries)
    con = Console(fifo, log)
    c = connect(host, int(port), 'Picker', reg)
    if mode == 'blocks':
        sweep_blocks(c, con, reg)
    elif mode == 'block_entities':
        sweep_block_entities(c, con, reg, BE_DATA)
    elif mode == 'block_entities_loot':
        sweep_block_entities(c, con, reg, BE_LOOT)
    elif mode == 'entities':
        sweep_entities(c, con, reg)
    else:
        sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
        import cases
        others = {name: connect(host, int(port), name, reg) for name in cases.OTHERS}
        c.pump(2)
        ids = {}
        for name in cases.OTHERS:
            uid = hashlib.md5(('OfflinePlayer:' + name).encode()).digest()
            uid = bytes([uid[0], uid[1], uid[2], uid[3], uid[4], uid[5], (uid[6] & 0x0F) | 0x30, uid[7],
                         (uid[8] & 0x3F) | 0x80]) + uid[9:]
            ids[name] = next((eid for eid, e in c.entities.items() if e[4] == uid), None)
        only = os.environ.get('PICK_BLOCK_CASES', '').split()
        for case in cases.CASES:
            if only and not any(case['id'].startswith(o) for o in only):
                continue
            for o in others.values():
                o.pump(0.01)
                o.take()
            print(json.dumps(run_case(c, con, case, ids), ensure_ascii=False), flush=True)

main()
