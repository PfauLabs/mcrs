import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from game import Game, give, item

FRONT = '0.5 -60 2.5'
SIDE = '1.4 -60 2.5'
VICTIM = '@e[tag=victim,limit=1]'

game = Game(sys.argv[1:6])
alice = game.join('Alice')
bob = game.join('Bob')


def hold(kind, enchantments):
    game.run('item replace entity Alice weapon.mainhand with '
             + give(kind, enchantments, 'attribute_modifiers=[]'))
    game.pump(1.2)


def actions(bot=alice):
    return [e['animate'] for e in bot.take() if e.get('animate') in (1, 2)]


def strike(eid, tags=('victim',)):
    before = [game.health(tag) for tag in tags]
    alice.take()
    alice.attack(eid)
    game.pump(0.15)
    return [round(b - game.health(tag), 4) for b, tag in zip(before, tags)], actions()


def attribute(name, value):
    game.run('attribute Alice minecraft:%s base set %s' % (name, value))
    game.pump(0.3)


game.run('difficulty normal', 'gamerule spawn_mobs false', 'gamerule natural_health_regeneration false',
         'gamerule advance_time false', 'time set midnight', 'gamemode survival Alice',
         'effect give Alice minecraft:resistance infinite 4 true', 'gamemode spectator Bob', 'tp Bob 4.5 -60 -4.5',
         'scoreboard objectives add clock dummy', 'tp Alice 0.5 -60 0.5 0 0')
game.pump(1)
attribute('attack_damage', 6)

for name, enchantments, amount, shown in [
        ('no enchantment', {}, 6.0, []), ('plus_three', {'plus_three': 1}, 9.0, [2]),
        ('double', {'double': 1}, 12.0, [2]), ('minus_four', {'minus_four': 1}, 2.0, []),
        ('player as attacker and direct attacker', {'plus_ten_player': 1}, 16.0, [2])]:
    hold('stick', enchantments)
    eid = game.summon('cow', 'victim', FRONT)
    game.check('full hit, ' + name, strike(eid), ([amount], shown))
    game.clear()

for name, enchantments, bonus in [('plus_three', {'plus_three': 1}, 3.0), ('double', {'double': 1}, 6.0)]:
    for wait in (0.4, 0.9, 1.4):
        attribute('attack_speed', 0.5)
        hold('stick', dict(enchantments, clock=1))
        first = game.summon('pig', 'first', SIDE)
        eid = game.summon('cow', 'victim', FRONT)
        before = game.health('victim')
        alice.attack(first)
        game.pump(wait)
        start = game.score('#clock')
        alice.take()
        alice.attack(eid)
        game.pump(0.15)
        ticks = game.score('#clock') - start
        s = min((ticks + 0.5) / 40, 1.0)
        game.check('weak hit, %s, %d ticks of 40' % (name, ticks),
                   (round(before - game.health('victim'), 4), actions()),
                   (6 * (0.2 + s * s * 0.8) + s * bonus, [2]))
        game.clear()
attribute('attack_speed', 4)

for name, enchantments, amount, shown in [
        ('no enchantment', {}, 9.0, [1]), ('plus_three', {'plus_three': 1}, 12.0, [1, 2])]:
    hold('stick', enchantments)
    eid = game.summon('cow', 'victim', FRONT)
    before = game.health('victim')
    alice.take()
    bob.take()
    for y in (-59.6, -59.2, -59.5):
        alice.move(y, False)
    alice.attack(eid)
    game.pump(0.15)
    game.check('critical hit, ' + name, (round(before - game.health('victim'), 4), actions()), (amount, shown))
    game.check('critical hit, %s, actions that another player receives' % name, actions(bob), shown)
    alice.move(-60.0, True)
    game.clear()

for ratio in (0.0, 0.5):
    attribute('sweeping_damage_ratio', ratio)
    sweep = 1 + ratio * 6
    for name, kinds, want in [
            (None, ('cow', 'pig'), [6.0, sweep]),
            ('plus_three', ('cow', 'pig'), [9.0, sweep + 3]),
            ('double', ('cow', 'pig'), [12.0, 2 * sweep]),
            ('minus_four', ('cow', 'pig'), [2.0, max(sweep - 4, 0.0)]),
            ('double_zombie', ('zombie', 'pig'), [12.0, sweep]),
            ('double_zombie', ('cow', 'zombie'), [6.0, 2 * sweep])]:
        hold('wooden_sword', {name: 1} if name else {})
        eid = game.summon(kinds[0], 'victim', FRONT)
        game.summon(kinds[1], 'side', SIDE)
        game.run(*('attribute @e[tag=%s,limit=1] minecraft:armor base set 0' % tag for tag in ('victim', 'side')))
        game.check('sweep, ratio %s, %s, %s beside %s' % (ratio, name, kinds[1], kinds[0]),
                   strike(eid, ('victim', 'side')), (want, [2] if want[0] > 6 else []))
        game.clear()
attribute('sweeping_damage_ratio', 0)

for base, name, amount, shown, accepted in [
        (0, None, 0.0, [], False), (0, 'plus_three', 3.0, [2], True), (2, 'minus_four', 0.0, [], True)]:
    attribute('attack_damage', base)
    hold('stick', {name: 1} if name else {})
    eid = game.summon('cow', 'victim', FRONT)
    got = strike(eid)
    hurt = game.value(VICTIM, 'HurtTime') > 0
    game.check('attack damage %s, %s' % (base, name), (got, hurt), (([amount], shown), accepted))
    game.clear()

game.run('gamemode survival Bob', 'tp Bob ' + FRONT)
game.pump(4)
target = next(eid for eid, entry in alice.entities.items() if entry[0] == 'minecraft:player')
for base, name, accepted in [(4, 'minus_four', False), (4, 'plus_three', True)]:
    attribute('attack_damage', base)
    hold('stick', {name: 1})
    alice.attack(target)
    game.pump(0.15)
    game.check('attack damage %s on a player, %s' % (base, name), game.value('Bob', 'HurtTime') > 0, accepted)
game.run('gamemode spectator Bob', 'tp Bob 4.5 -60 -4.5')
attribute('attack_damage', 6)

hold('stick', {'plus_three': 1})
eid = game.summon('cow', 'victim', FRONT, {'head': item('stick', {'immune': 1})})
game.check('attack on an immune target', (strike(eid), game.value(VICTIM, 'HurtTime')), (([0.0], []), 0.0))
game.clear()

game.run('gamemode creative Alice', 'tp Alice 0.5 -60 -6.5')
for name, amount in [(None, 3.0), ('double', 6.0)]:
    game.summon('iron_golem', 'victim', FRONT)
    game.summon('zombie', 'attacker', '0.5 -60 4.5', ai=True, extra='IsBaby:0b',
                equipment={'mainhand': item('stick', {name: 1} if name else {})})
    before, losses = 1000.0, []
    for _ in range(300):
        now = game.health('victim')
        if now != before:
            losses.append(round(before - now, 4))
            before = now
        if len(losses) == 2:
            break
        game.pump(0.05)
    game.check('zombie attack, %s' % name, losses, [amount, amount])
    game.clear()

game.run('tick freeze')


def damaged(equipment, lines, kind='cow', extra='', setup=()):
    game.summon(kind, 'victim', FRONT, equipment, extra)
    game.run(*(line.replace('@v', VICTIM) for line in setup))
    out = []
    for line in lines:
        before = game.health('victim')
        reply = game.run('damage %s %s' % (VICTIM, line))[-1]
        out.append(round(before - game.health('victim'), 4) if 'invulnerable' not in reply else 'rejected')
    return out


def worn(name, level=1, slot='head'):
    return {slot: item('stick', {name: level})}


GENERIC = '100 minecraft:generic'
for level in (1, 10, 19, 20, 21, 100, 255):
    game.check('protection %d' % level, damaged(worn('protect', level), [GENERIC]), [100 * (1 - min(level, 20) / 25)])
    game.clear()
for name, equipment, want in [
        ('one half', worn('protect_half'), 98.0),
        ('negative', worn('protect_minus'), 100.0),
        ('sum over two slots', worn('protect', 6) | worn('protect', 6, 'feet'), 52.0),
        ('limit of the sum', worn('protect', 15) | worn('protect', 15, 'feet'), 20.0),
        ('negative in the sum', worn('protect', 10) | worn('protect_minus', 1, 'feet'), 80.0),
        ('both hands and saddle',
         worn('protect', 2, 'mainhand') | worn('protect', 2, 'offhand') | worn('protect', 2, 'saddle'), 76.0),
        ('slot that does not match', worn('protect_feet'), 100.0),
        ('slot that matches', worn('protect_feet', slot='feet'), 60.0)]:
    game.check('protection, ' + name, damaged(equipment, [GENERIC]), [want])
    game.clear()
for kind, want in [('starve', 100.0), ('sonic_boom', 100.0), ('out_of_world', 60.0), ('generic_kill', 60.0),
                   ('magic', 60.0), ('on_fire', 60.0)]:
    game.check('protection 10 against ' + kind, damaged(worn('protect', 10), ['100 minecraft:' + kind]), [want])
    game.clear()
for kind, want in [('generic', 36.0), ('starve', 100.0), ('sonic_boom', 60.0), ('out_of_world', 60.0)]:
    game.check('protection 10 and resistance 2 against ' + kind,
               damaged(worn('protect', 10), ['100 minecraft:' + kind],
                       setup=['effect give @v minecraft:resistance infinite 1 true']), [want])
    game.clear()
game.check('protection 10 after armor 10',
           damaged(worn('protect', 10), ['10 minecraft:mob_attack'], kind='zombie',
                   setup=['attribute @v minecraft:armor base set 10']), [4.8])
game.clear()
game.check('protection 10 before absorption',
           damaged(worn('protect', 10), [GENERIC], setup=['attribute @v minecraft:max_absorption base set 40',
                                                          'data merge entity @v {AbsorptionAmount:40f}']), [20.0])
game.clear()
game.check('protection 10 in a partial hit',
           damaged(worn('protect', 10), [GENERIC, '150 minecraft:generic']), [60.0, 30.0])
game.clear()
for name, extra, want in [('does not burn', '', 100.0), ('burns', 'Fire:2000s', 60.0)]:
    game.check('protection, the victim %s' % name, damaged(worn('protect_burning'), [GENERIC], extra=extra), [want])
    game.clear()

for name, equipment, lines, want in [
        ('type of the condition', worn('immune_fire'), ['100 minecraft:on_fire', GENERIC], ['rejected', 100.0]),
        ('last amount stays', worn('immune_fire'),
         ['50 minecraft:generic', '200 minecraft:on_fire', '80 minecraft:generic'], [50.0, 'rejected', 30.0]),
        ('slot that does not match', worn('immune_feet'), [GENERIC], [100.0]),
        ('slot that matches', worn('immune_feet', slot='feet'), [GENERIC], ['rejected']),
        ('types that bypass other steps', worn('immune'),
         ['100 minecraft:' + k for k in ('out_of_world', 'generic_kill', 'starve', 'sonic_boom')], ['rejected'] * 4),
        ('frost walker on the feet', worn('minecraft:frost_walker', slot='feet'),
         ['100 minecraft:hot_floor', '100 minecraft:campfire', '100 minecraft:in_fire'],
         ['rejected', 'rejected', 100.0]),
        ('frost walker in the hand', worn('minecraft:frost_walker', slot='mainhand'),
         ['100 minecraft:hot_floor'], [100.0])]:
    game.check('immunity, ' + name, damaged(equipment, lines), want)
    game.clear()
got = damaged({'chest': '{id:"minecraft:iron_chestplate",count:1}'} | worn('immune'), ['100 minecraft:mob_attack'],
              kind='zombie')
chest = game.run('data get entity %s equipment.chest' % VICTIM)[-1]
game.check('immunity, no armor wear and no hurt time',
           (got, 'damage' in chest.split('entity data')[1], game.value(VICTIM, 'HurtTime')), (['rejected'], False, 0.0))
game.run('kill ' + VICTIM)
game.check('immunity, health after the command kill', game.health('victim'), 1000.0)
game.clear()
game.finish()
