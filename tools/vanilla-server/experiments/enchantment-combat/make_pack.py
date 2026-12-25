import json
import os
import sys
import zipfile

DAMAGE = 'minecraft:damage'
PROTECTION = 'minecraft:damage_protection'
IMMUNITY = 'minecraft:damage_immunity'
POST_ATTACK = 'minecraft:post_attack'


def add(value):
    return {'type': 'minecraft:add', 'value': value}


def when(effect, requirements=None):
    out = {'effect': effect}
    if requirements is not None:
        out['requirements'] = requirements
    return out


def entity(who, predicate):
    return {'type': 'minecraft:entity_properties', 'entity': who, 'predicate': predicate}


def tag(name):
    return {'type': 'minecraft:damage_source_properties',
            'predicate': {'tags': [{'id': '#' + name, 'expected': True}]}}


def function(name):
    return {'type': 'minecraft:run_function', 'function': 'example:' + name}


def after(enchanted, affected, *effects, requirements=None):
    effect = effects[0] if len(effects) == 1 else {'type': 'minecraft:all_of', 'effects': list(effects)}
    return dict(when(effect, requirements), enchanted=enchanted, affected=affected)


def hurt(low, high, kind='minecraft:thorns'):
    return {'type': 'minecraft:damage_entity', 'damage_type': kind, 'min_damage': low, 'max_damage': high}


def wear(amount):
    return {'type': 'minecraft:change_item_damage', 'amount': amount}


def apply(effects, duration, amplifier):
    return {'type': 'minecraft:apply_mob_effect', 'to_apply': effects,
            'min_duration': duration[0], 'max_duration': duration[1],
            'min_amplifier': amplifier[0], 'max_amplifier': amplifier[1]}


SIDES = ('attacker', 'damaging_entity', 'victim')
SLOTS = ('mainhand', 'offhand', 'feet', 'legs', 'chest', 'head', 'body', 'saddle')
FREE = 'example:free'
LEVEL = {'type': 'minecraft:linear', 'base': 1.0, 'per_level_above_first': 1.0}
BURNING = entity('this', {'minecraft:flags': {'is_on_fire': True}})
DOUBLE = {'type': 'minecraft:multiply', 'factor': 2.0}

ENCHANTMENTS = {
    'plus_three': {DAMAGE: [when(add(3.0))]},
    'minus_four': {DAMAGE: [when(add(-4.0))]},
    'double': {DAMAGE: [when(DOUBLE)]},
    'double_zombie': {DAMAGE: [when(DOUBLE, entity('this', {'minecraft:entity_type': 'minecraft:zombie'}))]},
    'plus_ten_player': {DAMAGE: [when(add(10.0), {'type': 'minecraft:all_of', 'terms': [
        entity(who, {'minecraft:entity_type': 'minecraft:player'}) for who in ('attacker', 'direct_attacker')]})]},
    'clock': {POST_ATTACK: [after('attacker', 'attacker', function('clock'))]},
    'protect': {PROTECTION: [when(add(LEVEL))]},
    'protect_half': {PROTECTION: [when(add(0.5))]},
    'protect_minus': {PROTECTION: [when(add(-5.0))]},
    'protect_burning': {PROTECTION: [when(add(10.0), BURNING)]},
    'protect_feet': ({PROTECTION: [when(add(10.0))]}, ['feet']),
    'immune': {IMMUNITY: [when({})]},
    'immune_fire': {IMMUNITY: [when({}, tag('minecraft:is_fire'))]},
    'immune_feet': ({IMMUNITY: [when({})]}, ['feet']),
    'immune_cow': {IMMUNITY: [when({}, {'type': 'minecraft:all_of', 'terms': [
        entity(who, {'minecraft:entity_type': 'minecraft:cow'}) for who in ('attacker', 'direct_attacker')]})]},
    'immune_player': {IMMUNITY: [when({}, {'type': 'minecraft:all_of', 'terms': [tag('example:answer'), *(
        entity(who, {'minecraft:entity_type': 'minecraft:player'}) for who in ('attacker', 'direct_attacker'))]})]},
    'note': {POST_ATTACK: [after(a, b, function('note_%s_%s' % (a, b))) for a in SIDES for b in SIDES]},
    'note_tag': {POST_ATTACK: [after(a, 'victim', function('note_%s_victim' % a), requirements=entity(
        'this', {'minecraft:entity_type': 'minecraft:cow'})) for a in SIDES]},
    'answer_three': {POST_ATTACK: [after('victim', 'attacker', hurt(3.0, 3.0), wear(2.0))]},
    'answer_twelve': {POST_ATTACK: [after('victim', 'attacker', hurt(12.0, 12.0), wear(2.0))]},
    'second_hit': {POST_ATTACK: [after('attacker', 'victim', hurt(20.0, 20.0, FREE))]},
    'hundred_hits': {POST_ATTACK: [after(
        'attacker', 'victim', *[hurt(2.0, 10.0, FREE), function('health')] * 100)]},
    'hundred_effects': {POST_ATTACK: [after(
        'attacker', 'victim',
        *[apply(['minecraft:slowness', 'minecraft:weakness'], (1.0, 3.0), (0.0, 4.0)), function('effect')] * 100)]},
    'wear_big': {POST_ATTACK: [after('victim', 'attacker', wear(1000.0))]},
    'wear_part': {POST_ATTACK: [after('victim', 'attacker', wear(2.9))]},
    'wear_minus': {POST_ATTACK: [after('victim', 'attacker', wear(-2.9))]},
    'wear_weapon': {POST_ATTACK: [after('attacker', 'attacker', wear(2.0))]},
    'effect_none': {POST_ATTACK: [after('attacker', 'victim', apply([], (5.0, 5.0), (1.0, 1.0)))]},
    'effect_down': {POST_ATTACK: [after('attacker', 'victim', apply('minecraft:slowness', (1.52, 1.52), (2.4, 2.4)))]},
    'effect_half': {POST_ATTACK: [after('attacker', 'victim', apply('minecraft:slowness', (1.525, 1.525), (2.5, 2.5)))]},
    'effect_minus': {POST_ATTACK: [after('attacker', 'victim', apply('minecraft:slowness', (5.0, 5.0), (-2.0, -2.0)))]},
    'effect_big': {POST_ATTACK: [after('attacker', 'victim', apply('minecraft:slowness', (5.0, 5.0), (300.0, 300.0)))]},
}
ENCHANTMENTS |= {'slot_' + slot: ({POST_ATTACK: [
    after(a, 'victim', function('slot_%s_%s' % (a, slot))) for a in SIDES]}, [slot]) for slot in SLOTS}

FUNCTIONS = {
    'clock': ['execute store result score #clock clock run time query gametime'],
    'health': ['data modify storage example:log health append from entity @s Health'],
    'effect': ['data modify storage example:log effect append from entity @s active_effects[0]', 'effect clear @s'],
}
FUNCTIONS |= {'note_%s_%s' % (a, b): ['say %s to %s' % (a, b)] for a in SIDES for b in SIDES}
FUNCTIONS |= {'slot_%s_%s' % (a, slot): ['say %s %s' % (a, slot)] for a in SIDES for slot in SLOTS}


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as f:
        f.write(text)


def main():
    jar, out = sys.argv[1:3]
    with zipfile.ZipFile(jar) as z:
        version = json.loads(z.read('version.json'))['pack_version']
    data = [version['data_major'], version['data_minor']]
    write(out + '/pack.mcmeta', json.dumps(
        {'pack': {'description': 'enchantment combat', 'min_format': data, 'max_format': data}}))
    for name, value in ENCHANTMENTS.items():
        effects, slots = value if isinstance(value, tuple) else (value, ['any'])
        write('%s/data/example/enchantment/%s.json' % (out, name), json.dumps({
            'description': name, 'supported_items': '#minecraft:enchantable/durability', 'weight': 1,
            'max_level': 255, 'min_cost': {'base': 1, 'per_level_above_first': 0},
            'max_cost': {'base': 1, 'per_level_above_first': 0},
            'anvil_cost': 1, 'slots': slots, 'effects': effects}, indent=1))
    write(out + '/data/example/damage_type/free.json', json.dumps(
        {'message_id': 'thorns', 'scaling': 'never', 'exhaustion': 0.0}))
    for path, value in [('minecraft/tags/damage_type/bypasses_cooldown', FREE),
                        ('example/tags/damage_type/answer', 'minecraft:thorns')]:
        write('%s/data/%s.json' % (out, path), json.dumps({'values': [value]}))
    for name, lines in FUNCTIONS.items():
        write('%s/data/example/function/%s.mcfunction' % (out, name), '\n'.join(lines) + '\n')


if __name__ == '__main__':
    main()
