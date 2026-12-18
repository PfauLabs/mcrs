import glob
import json
import os
import sys

mode, item_dir, path = sys.argv[1:4]


def top_keys(text):
    keys, depth, quote, i, start = [], 0, None, 0, None
    while i < len(text):
        ch = text[i]
        if quote:
            if ch == '\\':
                i += 1
            elif ch == quote:
                quote = None
        elif ch in '"\'':
            quote = ch
            if depth == 1 and start is None:
                start = i
        elif ch in '{[':
            depth += 1
            if depth == 1:
                start = i + 1
        elif ch in '}]':
            depth -= 1
        elif ch == ',' and depth == 1:
            start = i + 1
        elif ch == ':' and depth == 1 and start is not None:
            keys.append(text[start:i].strip().strip('"'))
            start = None
        i += 1
    return keys


def top_id(text):
    depth, quote = 0, None
    for i, ch in enumerate(text):
        if quote:
            quote = None if ch == quote else quote
        elif ch == '"':
            quote = ch
        elif ch in '{[':
            depth += 1
        elif ch in '}]':
            depth -= 1
        elif depth == 1 and text.startswith('id: "', i) and text[i - 1] in ' {':
            return text[i + 5:text.index('"', i + 5)]


def value_of(text, key):
    i = text.find(key)
    if i < 0:
        return None
    i = text.index('{', i)
    depth = 0
    for j in range(i, len(text)):
        depth += text[j] == '{'
        depth -= text[j] == '}'
        if depth == 0:
            return text[i:j + 1]


if mode == 'block_entities':
    seen = {}
    for line in open(path):
        r = json.loads(line)
        data = [c for c in r['console'] if 'has the following block data' in c]
        inv = [c for c in r['console'] if 'Picker has the following entity data: [' in c]
        be = top_id(data[-1][data[-1].index('{'):]) if data else None
        stack = value_of(inv[-1], 'components: {') if inv else None
        comps = tuple(sorted(top_keys(stack))) if stack else ()
        bed = value_of(stack, '"minecraft:block_entity_data"') if stack else None
        row = (comps, tuple(sorted(top_keys(bed))) if bed else ())
        seen.setdefault((be, row), []).append(r['block'])
    for (be, (comps, keys)), blocks in sorted(seen.items(), key=lambda kv: str(kv[0])):
        print(json.dumps({'block_entity': be, 'components': comps, 'block_entity_data': keys,
                          'blocks': len(blocks), 'first': blocks[0]}))
    sys.exit()
by_block = {}
by_entity = {}
for f in glob.glob(os.path.join(item_dir, '*.json')):
    item = json.load(open(f))['minecraft:item']
    name = 'minecraft:' + os.path.basename(f)[:-5]
    if 'block_placer' in item:
        by_block[item['block_placer']] = name
    data = item.get('components', {}).get('minecraft:entity_data')
    if data is not None:
        by_entity[data['id']] = name

same = differ = skipped = 0
for line in open(path):
    r = json.loads(line)
    key = r['block'] if mode == 'blocks' else r['entity']
    placed = any('Test passed' in c for c in r['console']) if mode == 'blocks' else r['target'] is not None
    if not placed:
        skipped += 1
        print(json.dumps({'subject': key, 'skipped': True}))
        continue
    got = [e['stack']['item'] for e in r['events'] if 'container_set_slot' in e and e['stack']]
    got = got[0] if got else None
    if mode == 'blocks':
        base = by_block.get(key)
        if base is None and 'wall_' in key:
            base = by_block.get(key.replace('wall_', '', 1))
    else:
        base = by_entity.get(key)
    if got == base:
        same += 1
    else:
        differ += 1
        print(json.dumps({'subject': key, 'picked': got, 'base_rule': base}))
print(json.dumps({'same': same, 'differ': differ, 'skipped': skipped}))
