import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from game import Game, give, item
from make_pack import SIDES, SLOTS

FRONT = '0.5 -60 2.5'
SIDE = '1.4 -60 2.5'
VICTIM = '@e[tag=victim,limit=1]'
NOTE = re.compile(r'(?:\[Not Secure\] )?\[(.+?)\] ((?:attacker|damaging_entity|victim) .+)')
NUMBERS = re.compile(r'(-?[0-9.]+(?:E-?[0-9]+)?)f')

game = Game(sys.argv[1:6])
alice = game.join('Alice')
bob = game.join('Bob')


def hold(enchantments, kind='stick', slot='weapon.mainhand', who='Alice', components='attribute_modifiers=[]'):
    game.run('item replace entity %s %s with %s' % (who, slot, give(kind, enchantments, components)))
    game.pump(0.8)


def attribute(name, value, who='Alice'):
    game.run('attribute %s minecraft:%s base set %s' % (who, name, value))
    game.pump(0.2)


def notes(act):
    game.run()
    start = len(game.lines())
    act()
    game.pump(0.3)
    game.run()
    found = (NOTE.fullmatch(line) for line in game.lines()[start:])
    return ['%s: %s' % found.groups() for found in found if found]


def strike(eid):
    return notes(lambda: alice.attack(eid))


def lost(eid, tag='victim'):
    before = game.health(tag)
    alice.attack(eid)
    game.pump(0.3)
    return round(before - game.health(tag), 4)


def note(victim, attacker='Alice', direct=None):
    direct = direct or attacker
    return ['%s: victim to %s' % pair for pair in zip((attacker, direct, victim), SIDES)]


def weapon(victim, attacker='Alice'):
    return ['%s: attacker to %s' % pair for pair in zip((attacker, attacker, victim), SIDES)]


def heal():
    game.run('effect give Alice minecraft:instant_health 1 10 true')
    game.pump(1.2)


HEAD = {'head': item('stick', {'note': 1})}

game.run('difficulty normal', 'gamerule spawn_mobs false', 'gamerule natural_health_regeneration false',
         'gamerule advance_time false', 'time set midnight', 'gamerule immediate_respawn true',
         'effect clear Alice', 'gamemode survival Alice', 'gamemode spectator Bob', 'tp Bob 4.5 -60 -4.5', 'tp Alice 0.5 -60 0.5 0 0')
game.pump(1)
attribute('attack_damage', 6)
attribute('max_health', 1000)
heal()

hold({'note': 1})
for slot in ('weapon.offhand', 'armor.head'):
    hold({'note': 1}, slot=slot)
eid = game.summon('cow', 'victim', FRONT, HEAD)
game.check('full hit, all the roles', strike(eid), note('Cow') + weapon('Cow'))
game.clear()
for slot in ('weapon.offhand', 'armor.head'):
    game.run('item replace entity Alice %s with air' % slot)

for name, enchantment, want in [('all the slots', 'slot', ['Cow: victim ' + slot for slot in SLOTS]),
                                ('no slot that matches', 'slot_head', [])]:
    worn = {slot: item('stick', {'slot_' + slot if enchantment == 'slot' else enchantment: 1})
            for slot in SLOTS if enchantment == 'slot' or slot != 'head'}
    eid = game.summon('cow', 'victim', FRONT, worn)
    hold({'slot_mainhand': 1, 'slot_offhand': 1})
    game.check('slot order, ' + name, strike(eid), want + ['Cow: attacker mainhand'])
    game.clear()
hold({'note_tag': 1})
for kind, want in (('cow', ['Cow: attacker to victim']), ('pig', [])):
    eid = game.summon(kind, 'victim', FRONT)
    game.check('the condition reads the victim, ' + kind, strike(eid), want)
    game.clear()

hold({'note': 1})
game.run('tick freeze')
eid = game.summon('cow', 'victim', FRONT, HEAD)
for name, damage, want in [('full', 6, note('Cow') + weapon('Cow')), ('rejected in the cooldown', 6, []),
                           ('partial', 9, note('Cow') + weapon('Cow'))]:
    attribute('attack_damage', damage)
    game.pump(0.6)
    game.check('hit, ' + name, strike(eid), want)
game.run('tick unfreeze')
game.clear()
attribute('attack_damage', 6)

eid = game.summon('cow', 'victim', FRONT, HEAD | {'feet': item('stick', {'immune': 1})})
game.check('hit on an immune victim', strike(eid), [])
game.clear()
for name, setup in [('resistance', 'effect give %s minecraft:resistance infinite 4 true'),
                    ('absorption', 'attribute %s minecraft:max_absorption base set 40')]:
    eid = game.summon('cow', 'victim', FRONT, HEAD)
    game.run(setup % VICTIM, 'data merge entity %s {AbsorptionAmount:40f}' % VICTIM)
    before = game.health('victim')
    game.check('hit without a loss of health, ' + name,
               (strike(eid), before - game.health('victim')), (note('Cow') + weapon('Cow'), 0.0))
    game.clear()

for name, chance, want in [('the victim keeps its stack', 0.0, note('Cow')), ('the victim drops its stack', 2.0, [])]:
    eid = game.summon('cow', 'victim', FRONT, HEAD, 'drop_chances:{head:%sf}' % chance, health=1.0)
    game.check('hit that kills, ' + name, strike(eid), want + weapon('Cow'))
    game.clear()

eid = game.summon('cow', 'victim', FRONT, HEAD)
game.check('command damage by a player',
           notes(lambda: game.run('damage %s 5 minecraft:player_attack by Alice' % VICTIM)), [])
game.clear()

eid = game.summon('oak_boat', 'victim', FRONT)
game.check('hit on an entity that is not living', strike(eid), weapon('Oak Boat'))
game.clear()

hold({'note': 1}, 'wooden_sword')
eid = game.summon('cow', 'victim', FRONT, HEAD)
game.summon('pig', 'side', SIDE, HEAD)
game.check('sweep', strike(eid), note('Pig') + weapon('Pig') + note('Cow') + weapon('Cow'))
game.clear()

for name, source in [('Arrow', 'arrow'), ('Small Fireball', 'small_fireball')]:
    game.summon('cow', 'victim', FRONT, HEAD)
    got = notes(lambda: (game.run('execute at %s run summon minecraft:%s ~ ~3 ~ {Motion:[0.0,-1.0,0.0]}'
                              % (VICTIM, source)), game.pump(1)))
    game.check('hit without an owner, ' + name, got, note('Cow', name))
    game.clear()

game.run('gamemode creative Alice', 'tp Alice 0.5 -60 -6.5')
game.summon('iron_golem', 'victim', FRONT, HEAD)
got = notes(lambda: (game.summon('zombie', 'attacker', '0.5 -60 4.5', ai=True, extra='IsBaby:0b',
                                 equipment={'mainhand': item('stick', {'note': 1})}), game.pump(2)))
game.check('attack of a mob', got[:6], note('Iron Golem', 'Zombie') + weapon('Iron Golem', 'Zombie'))
game.clear()
game.run('gamemode survival Alice', 'tp Alice 0.5 -60 0.5 0 0')
game.pump(1)

game.run('gamemode survival Bob', 'tp Bob 0.5 -60 2.5 180 0')
attribute('knockback_resistance', 1, 'Bob')
game.pump(4)
target = next(eid for eid, entry in alice.entities.items() if entry[0] == 'minecraft:player')
hold({'note': 1})
hold({'note': 1}, slot='armor.head', who='Bob')
for name, factor, want in [('partially', 0.5, note('Bob') + weapon('Bob')), ('fully', 1.0, [])]:
    hold({}, 'shield', 'weapon.offhand', 'Bob', 'blocks_attacks={block_delay_seconds:0.0,'
         'damage_reductions:[{base:0.0,factor:%s}]}' % factor)
    bob.use(1)
    game.pump(0.3)
    before = game.value('Bob', 'Health')
    game.check('hit that a shield stops %s' % name, (strike(target), before - game.value('Bob', 'Health')),
               (want, 6.0 * (1 - factor)))
game.run('item replace entity Bob weapon.offhand with air')
for keep in ('true', 'false'):
    game.run('gamerule keep_inventory ' + keep)
    hold({'note': 1}, slot='armor.head', who='Bob')
    game.run('effect give Bob minecraft:instant_health 1 10 true', 'tp Bob 0.5 -60 2.5 180 0')
    game.pump(4)
    attribute('attack_damage', 100)
    game.pump(0.5)
    target = next(eid for eid, entry in alice.entities.items() if entry[0] == 'minecraft:player')
    game.check('hit that kills a player, keep inventory ' + keep, strike(target),
               (note('Bob') if keep == 'true' else []) + weapon('Bob'))
    attribute('attack_damage', 6)
    bob.respawn()
    game.pump(2)
game.run('gamemode spectator Bob', 'tp Bob 4.5 -60 -4.5')

heal()
hold({}, slot='weapon.mainhand')


def answered(kind='cow', equipment=None, before=(), tag='victim'):
    eid = game.summon(kind, tag, FRONT, equipment)
    health = game.value('Alice', 'Health')
    game.run(*before)
    alice.attack(eid)
    game.pump(0.3)
    return round(health - game.value('Alice', 'Health'), 4)


def damage_of(slot='head', target=VICTIM):
    reply = game.run('data get entity %s equipment.%s' % (target, slot))[-1]
    found = re.search(r'"minecraft:damage": (\d+)', reply)
    return int(found.group(1)) if found else 0 if 'components' in reply else 'no stack'


def sword(enchantments, damage=0, most=5000):
    return {'head': item('iron_sword', enchantments,
                         '"minecraft:max_damage":%d,"minecraft:damage":%d' % (most, damage))}


for name, enchantments, before, loss in [
        ('answer 3', {'answer_three': 1}, (), 3.0),
        ('answer 3 after a hit of 10', {'answer_three': 1}, ('damage Alice 10 minecraft:generic',), 10.0),
        ('answer 12 after a hit of 10', {'answer_twelve': 1}, ('damage Alice 10 minecraft:generic',), 12.0),
        ('answer 3 before a hit of 2', {'answer_three': 1}, (), 3.0)]:
    got = answered(equipment=sword(enchantments), before=before)
    if name.endswith('hit of 2'):
        game.run('damage Alice 2 minecraft:generic')
    game.check(name + ', loss of the attacker and wear', (got, damage_of()), (loss, 2))
    game.clear()
    game.pump(0.6)
game.check('answer 12 on the feet and answer 3 on the head',
           answered(equipment=sword({'answer_three': 1}) | {'feet': item('stick', {'answer_twelve': 1})}), 12.0)
game.clear()
game.pump(0.6)
for name, enchantment, loss in [('attacker and direct attacker of the answer are the victim', 'immune_cow', 0.0),
                                ('the same immunity for a player', 'immune_player', 3.0)]:
    hold({enchantment: 1}, slot='armor.head')
    game.check(name, answered(equipment=sword({'answer_three': 1})), loss)
    game.clear()
    game.pump(0.6)
game.run('difficulty hard')
hold({}, slot='armor.head')
game.check('answer 3 of a cow on hard', answered(equipment=sword({'answer_three': 1})), 4.5)
game.clear()
game.run('difficulty normal')
game.pump(0.6)

hold({'answer_three': 1, 'note': 1}, 'iron_sword', 'armor.head')
eid = game.summon('cow', 'victim', FRONT, sword({'answer_three': 1, 'note': 1}))
health, before = game.value('Alice', 'Health'), game.health('victim')
got = strike(eid)
game.check('answer against answer', (sorted(got), health - game.value('Alice', 'Health'),
                                     before - game.health('victim'), damage_of(), damage_of(target='Alice')),
           (sorted(note('Cow')), 3.0, 6.0, 2, 0))
game.clear()
hold({}, slot='armor.head')

for name, enchantments, damage, most, want in [
        ('part of 2.9', {'wear_part': 1}, 0, 5000, 2), ('part of -2.9', {'wear_minus': 1}, 10, 5000, 8)]:
    eid = game.summon('cow', 'victim', FRONT, sword(enchantments, damage, most))
    strike(eid)
    game.check('wear, ' + name, damage_of(), want)
    game.clear()
for slot, status in (('mainhand', 47), ('offhand', 48), ('head', 49), ('chest', 50),
                     ('legs', 51), ('feet', 52), ('body', 65), ('saddle', 68)):
    eid = game.summon('cow', 'victim', FRONT, {slot: sword({'answer_three': 1}, 1, 3)['head']})
    alice.take()
    strike(eid)
    events = [e['status'] for e in alice.take() if e.get('status', 0) > 46 and e['entity'] == eid]
    game.check('wear, break in %s, stack and entity event' % slot, (damage_of(slot), events), ('no stack', [status]))
    game.clear()
eid = game.summon('cow', 'victim', FRONT, sword({'wear_big': 1, 'minecraft:unbreaking': 3}))
strike(eid)
got = damage_of()
game.check('wear 1000 with unbreaking 3 is near 250', 180 < got < 320, True)
game.clear()
for mode, want in (('survival', 2), ('creative', 0)):
    game.run('gamemode %s Alice' % mode)
    hold({'wear_weapon': 1}, components='attribute_modifiers=[],max_stack_size=1,max_damage=100,damage=0')
    eid = game.summon('cow', 'victim', FRONT)
    strike(eid)
    reply = game.run('data get entity Alice SelectedItem')[-1]
    found = re.search(r'"minecraft:damage": (\d+)', reply)
    game.check('wear of the weapon in %s' % mode, int(found.group(1)) if found else 0, want)
    game.clear()
game.run('gamemode survival Alice')


def effect():
    reply = game.run('data get entity %s active_effects[0]' % VICTIM)[-1]
    found = {key: re.search(r'\b%s: (-?\d+)' % key, reply) for key in ('duration', 'amplifier')}
    return [int(value.group(1)) & 255 if value else 0 for value in found.values()]


game.run('tick freeze')
for name, want in [('effect_down', [30, 2]), ('effect_half', [31, 3]), ('effect_minus', [100, 0]),
                   ('effect_big', [100, 255])]:
    hold({name: 1})
    alice.attack(game.summon('cow', 'victim', FRONT))
    game.pump(0.3)
    game.check(name, effect(), want)
    game.clear()
for name, kind, want in (('minecraft:bane_of_arthropods', 'spider', [30, 3]),
                         ('minecraft:bane_of_arthropods', 'cow', None), ('effect_none', 'cow', None)):
    hold({name: 1})
    alice.attack(game.summon(kind, 'victim', FRONT))
    game.pump(0.3)
    if want is None:
        reply = game.run('data get entity %s active_effects' % VICTIM)[-1]
        game.check('%s on a %s gives no effect' % (name, kind), 'Found no elements' in reply, True)
    else:
        game.check('%s on a %s' % (name, kind), effect(), want)
    game.clear()

game.run('data merge storage example:log {health:[],effect:[]}')
hold({'hundred_hits': 1})
eid = game.summon('cow', 'victim', FRONT)
alice.attack(eid)
game.pump(0.3)
values = [994.0] + [float(v) for v in NUMBERS.findall(game.run('data get storage example:log health')[-1])]
losses = [a - b for a, b in zip(values, values[1:])]
game.check('one hundred answers from 2 to 10: number, range, fractions, mean near 6',
           (len(losses), all(1.999 < v < 10.001 for v in losses), any(v % 1 for v in losses),
            abs(sum(losses) / len(losses) - 6) < 1), (100, True, True, True))
game.clear()
hold({'hundred_effects': 1})
alice.attack(game.summon('cow', 'victim', FRONT))
game.pump(0.3)
reply = game.run('data get storage example:log effect')[-1]
ticks = [int(v) for v in re.findall(r'duration: (\d+)', reply)]
steps = [int(v) for v in re.findall(r'amplifier: (\d+)', reply)]
slow = reply.count('minecraft:slowness')
game.check('one hundred effects: number, range of the ticks, amplifiers, choice near one half',
           (len(ticks), all(20 <= v <= 60 for v in ticks), sorted(set(steps)), 30 < slow < 70),
           (100, True, [1, 2, 3, 4], True))
game.clear()

for name, enchantments, loss in [('without', {}, 6.0), ('with', {'second_hit': 1}, 26.0)]:
    hold(enchantments)
    eid = game.summon('cow', 'victim', FRONT)
    alice.take()
    got = lost(eid)
    game.check('damage particles %s a second hit of 20' % name,
               (got, [e['particles'] for e in alice.take() if 'particles' in e]), (loss, [int(loss / 2)]))
    game.clear()
game.finish()
