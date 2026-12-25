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
    'clock': {POST_ATTACK: [dict(when(function('clock')), enchanted='attacker', affected='attacker')]},
    'protect': {PROTECTION: [when(add(LEVEL))]},
    'protect_half': {PROTECTION: [when(add(0.5))]},
    'protect_minus': {PROTECTION: [when(add(-5.0))]},
    'protect_burning': {PROTECTION: [when(add(10.0), BURNING)]},
    'protect_feet': ({PROTECTION: [when(add(10.0))]}, ['feet']),
    'immune': {IMMUNITY: [when({})]},
    'immune_fire': {IMMUNITY: [when({}, tag('minecraft:is_fire'))]},
    'immune_feet': ({IMMUNITY: [when({})]}, ['feet']),
}

FUNCTIONS = {
    'clock': ['execute store result score #clock clock run time query gametime'],
}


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
    for name, lines in FUNCTIONS.items():
        write('%s/data/example/function/%s.mcfunction' % (out, name), '\n'.join(lines) + '\n')


main()
