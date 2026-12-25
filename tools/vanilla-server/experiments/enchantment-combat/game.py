import importlib.util
import json
import os
import re
import struct
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
NUMBER = re.compile(r'has the following entity data: (-?[0-9.]+(?:E-?[0-9]+)?)[bsfdL]?$')


def load_client():
    path = os.path.join(HERE, '..', 'pick-block', 'client.py')
    module = importlib.util.module_from_spec(importlib.util.spec_from_file_location('client', path))
    with open(path) as f:
        source = f.read()
    exec(compile(source.rstrip().removesuffix('main()'), path, 'exec'), module.__dict__)
    return module


client = load_client()


class Bot(client.Conn):
    def handle(self, pid, body):
        if pid == 3:
            eid, j = client.read_varint(body, 0)
            self.events.append({'animate': body[j], 'entity': eid})
        elif pid == 35:
            self.events.append({'status': body[4], 'entity': struct.unpack('>i', body[:4])[0]})
        elif pid == 49:
            _, j = client.read_varint(body, 0)
            self.events.append({'particles': client.read_varint(body, j + 50)[0]})
        else:
            super().handle(pid, body)

    def attack(self, eid):
        self.send(1, client.varint(eid))

    def move(self, y, ground):
        x, _, z = self.pose[:3]
        self.pose[1] = y
        self.send(30, struct.pack('>ddd', x, y, z) + bytes([1 if ground else 0]))
        self.send(13)

    def use(self, hand):
        self.send(67, client.varint(hand) + client.varint(1) + struct.pack('>ff', *self.pose[3:]))

    def respawn(self):
        self.send(12, client.varint(0))


class Game:
    def __init__(self, argv):
        self.host, port, fifo, self.log, registries = argv
        self.port = int(port)
        self.fifo = open(fifo, 'w')
        self.registries = client.Registries(registries)
        self.bots = {}
        self.marks = 0
        self.failed = False

    def join(self, name):
        bot = Bot(self.host, self.port, name, self.registries)
        bot.login()
        self.bots[name] = bot
        self.pump(2)
        return bot

    def pump(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            for bot in self.bots.values():
                bot.pump(0.005)

    def lines(self):
        with open(self.log, 'rb') as f:
            text = f.read().decode('utf-8', 'replace')
        return [line.split(']: ', 1)[-1] for line in text.splitlines()]

    def run(self, *commands):
        self.marks += 1
        start, stop = ('[Server] probe %s %d.%d.' % (edge, os.getpid(), self.marks) for edge in ('start', 'stop'))
        for command in ('say ' + start[9:], *commands, 'say ' + stop[9:]):
            self.fifo.write(command + '\n')
        self.fifo.flush()
        for _ in range(2000):
            self.pump(0.01)
            lines = [line.removeprefix('[Not Secure] ') for line in self.lines()]
            if stop in lines:
                return lines[lines.index(start) + 1:lines.index(stop)]
        raise RuntimeError('no reply to %s' % (commands,))

    def value(self, target, path):
        line = self.run('data get entity %s %s' % (target, path))[-1]
        found = NUMBER.search(line)
        if not found:
            raise RuntimeError(line)
        return float(found.group(1))

    def health(self, tag):
        return self.value('@e[tag=%s,limit=1]' % tag, 'Health')

    def score(self, name):
        line = self.run('scoreboard players get %s clock' % name)[-1]
        return int(re.search(r'has (-?[0-9]+) ', line).group(1))

    def summon(self, kind, tag, where, equipment=None, extra='', health=1000.0, ai=False):
        worn = ','.join('%s:%s' % pair for pair in (equipment or {}).items())
        nbt = ('{%sPersistenceRequired:1b,Silent:1b,Tags:["%s"],Health:%sf,'
               'attributes:[{id:"minecraft:max_health",base:%s},{id:"minecraft:knockback_resistance",base:1}],'
               'equipment:{%s}%s}'
               % ('' if ai else 'NoAI:1b,', tag, health, health, worn, extra and ',' + extra))
        bot = next(iter(self.bots.values()))
        before = set(bot.entities)
        reply = self.run('summon minecraft:%s %s %s' % (kind, where, nbt))
        for _ in range(200):
            for eid in set(bot.entities) - before:
                if bot.entities[eid][0] == 'minecraft:' + kind:
                    return eid
            self.pump(0.02)
        raise RuntimeError(reply)

    def clear(self):
        self.run(*('item replace entity @e[type=!player] armor.%s with air' % slot for slot in ('head', 'feet')),
                 'kill @e[type=!player]')
        self.pump(0.2)

    def check(self, case, got, want):
        same = near(got, want)
        self.failed |= not same
        print(json.dumps({'case': case, 'got': got, 'want': want, 'same': same}), flush=True)

    def finish(self):
        self.run('tick unfreeze')
        sys.exit(1 if self.failed else 0)


def near(got, want):
    if isinstance(want, float) and isinstance(got, (int, float)):
        return abs(got - want) < 5e-4
    if isinstance(want, (list, tuple)) and isinstance(got, (list, tuple)):
        return len(got) == len(want) and all(near(a, b) for a, b in zip(got, want))
    return got == want


def levels(enchantments):
    return ','.join('"%s":%d' % (name if ':' in name else 'example:' + name, level)
                    for name, level in enchantments.items())


def item(kind, enchantments, components=''):
    return '{id:"minecraft:%s",count:1,components:{"minecraft:enchantments":{%s}%s}}' % (
        kind, levels(enchantments), components and ',' + components)


def give(kind, enchantments, components=''):
    return 'minecraft:%s[enchantments={%s}%s]' % (kind, levels(enchantments), components and ',' + components)
