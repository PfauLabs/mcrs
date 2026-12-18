OTHERS = ['Target']

P = (2, -60, 0)
RESET = ['clear Picker', 'kill @e[type=!player]', 'kill @e[type=item]', 'tp Picker 0.5 -60 0.5 0 0',
         'setblock 2 -60 0 minecraft:air', 'setblock 10 -59 0 minecraft:air']
READ = ['data get entity Picker SelectedItemSlot', 'data get entity Picker Inventory']
SWORD = 'minecraft:diamond_sword[minecraft:enchantments={"minecraft:sharpness":1}]'
BOOK = 'minecraft:enchanted_book[minecraft:stored_enchantments={"minecraft:sharpness":1}]'


def fill_hotbar(item, skip=()):
    return ['item replace entity Picker hotbar.%d with %s' % (i, item) for i in range(9) if i not in skip]


def fill_main(item, skip=()):
    return ['item replace entity Picker inventory.%d with %s' % (i, item) for i in range(27) if i not in skip]


def case(id, mode, setup, pick, select=None, read=READ, settle=1.0, note=None):
    c = {'id': id, 'setup': RESET + ['gamemode %s Picker' % mode] + setup, 'pick': pick, 'read': read,
         'settle': settle}
    if select is not None:
        c['select'] = select
    if note is not None:
        c['note'] = note
    return c


STONE_AT_P = ['setblock 2 -60 0 minecraft:stone']

def vcase(id, block):
    return case(id, 'creative', ['setblock 2 -60 0 ' + block], ('block', P, True), select=0,
                read=READ + ['data get block 2 -60 0'])

STONE_PICK = ('block', P, False)

CASES = [
    case('s-hotbar-match', 'survival', STONE_AT_P + ['item replace entity Picker hotbar.4 with minecraft:stone 5'],
         STONE_PICK, select=0),
    case('s-main-match', 'survival', STONE_AT_P + ['item replace entity Picker hotbar.2 with minecraft:dirt',
                                                   'item replace entity Picker hotbar.3 with minecraft:dirt',
                                                   'item replace entity Picker inventory.11 with minecraft:stone 37'],
         STONE_PICK, select=2),
    case('s-main-match-wrap', 'survival', STONE_AT_P + fill_hotbar('minecraft:dirt', skip=(0,))
         + ['item replace entity Picker inventory.0 with minecraft:stone'], STONE_PICK, select=7),
    case('s-main-match-skip-enchanted', 'survival', STONE_AT_P + fill_hotbar('minecraft:dirt', skip=(3, 4))
         + ['item replace entity Picker hotbar.3 with ' + SWORD, 'item replace entity Picker hotbar.4 with ' + SWORD,
            'item replace entity Picker inventory.6 with minecraft:stone'], STONE_PICK, select=3),
    case('s-main-match-all-enchanted', 'survival', STONE_AT_P + fill_hotbar(SWORD)
         + ['item replace entity Picker inventory.21 with minecraft:stone'], STONE_PICK, select=6),
    case('s-main-match-book', 'survival', STONE_AT_P + fill_hotbar(SWORD, skip=(5,))
         + ['item replace entity Picker hotbar.5 with ' + BOOK,
            'item replace entity Picker inventory.21 with minecraft:stone'], STONE_PICK, select=2),
    case('s-offhand-only', 'survival', STONE_AT_P + ['item replace entity Picker weapon.offhand with minecraft:stone'],
         STONE_PICK, select=1),
    case('s-armour-only', 'survival', ['setblock 2 -60 0 minecraft:carved_pumpkin',
                                       'item replace entity Picker armor.head with minecraft:carved_pumpkin'],
         STONE_PICK, select=1),
    case('s-other-components', 'survival', STONE_AT_P
         + ['item replace entity Picker inventory.2 with minecraft:stone[minecraft:custom_name="named"]'],
         STONE_PICK, select=0),
    case('s-no-match', 'survival', STONE_AT_P + ['item replace entity Picker hotbar.0 with minecraft:dirt'],
         STONE_PICK, select=0),
    case('s-no-item', 'survival', ['setblock 2 -60 0 minecraft:end_portal',
                                   'item replace entity Picker inventory.0 with minecraft:stone'],
         STONE_PICK, select=0),
    case('s-air', 'survival', ['item replace entity Picker inventory.0 with minecraft:stone'], STONE_PICK, select=0),
    case('s-include-data', 'survival', ['setblock 2 -60 0 minecraft:chest{CustomName:"box",Items:[{Slot:0b,id:"minecraft:dirt",count:3}]}',
                                        'item replace entity Picker inventory.9 with minecraft:chest'],
         ('block', P, True), select=0),
    case('s-wheat', 'survival', ['setblock 2 -60 0 minecraft:wheat[age=7]',
                                 'item replace entity Picker inventory.9 with minecraft:wheat_seeds 4'],
         STONE_PICK, select=0),
    case('a-main-match', 'adventure', STONE_AT_P + ['item replace entity Picker inventory.11 with minecraft:stone 37'],
         STONE_PICK, select=2),
    case('sp-main-match', 'spectator', STONE_AT_P + ['item replace entity Picker inventory.11 with minecraft:stone 37'],
         STONE_PICK, select=2),
    case('sp-no-match', 'spectator', STONE_AT_P, STONE_PICK, select=2),
    case('sp-entity', 'spectator', ['summon minecraft:armor_stand 3.5 -60 0.5 {NoGravity:1b}',
                                    'item replace entity Picker inventory.11 with minecraft:armor_stand'],
         ('entity', 'minecraft:armor_stand', False), select=2),

    case('c-empty', 'creative', STONE_AT_P, STONE_PICK, select=0),
    case('c-next-empty', 'creative', STONE_AT_P + ['item replace entity Picker hotbar.2 with minecraft:dirt 7'],
         STONE_PICK, select=2),
    case('c-hotbar-full', 'creative', STONE_AT_P + fill_hotbar('minecraft:dirt 7')
         + ['item replace entity Picker inventory.0 with minecraft:oak_log'], STONE_PICK, select=4),
    case('c-hotbar-full-enchanted', 'creative', STONE_AT_P + fill_hotbar('minecraft:dirt 7', skip=(4,))
         + ['item replace entity Picker hotbar.4 with ' + SWORD], STONE_PICK, select=4),
    case('c-all-full', 'creative', STONE_AT_P + fill_hotbar('minecraft:dirt 7') + fill_main('minecraft:oak_log'),
         STONE_PICK, select=4),
    case('c-main-match', 'creative', STONE_AT_P + ['item replace entity Picker inventory.11 with minecraft:stone 37'],
         STONE_PICK, select=2),
    case('c-other-components', 'creative', STONE_AT_P
         + ['item replace entity Picker inventory.2 with minecraft:stone[minecraft:custom_name="named"]'],
         STONE_PICK, select=0),
    case('c-max-one', 'creative', ['setblock 2 -60 0 minecraft:white_bed[part=foot]'], STONE_PICK, select=0),
    case('c-no-item', 'creative', ['setblock 2 -60 0 minecraft:end_portal'], STONE_PICK, select=0),

    case('r-block-survival-in', 'survival', ['setblock 10 -59 0 minecraft:stone', 'tp Picker 4.51 -60 0.5 0 0',
                                             'item replace entity Picker inventory.11 with minecraft:stone'],
         ('block', (10, -59, 0), False), select=0, note='Range. The block cube spans the eye height, so the nearest distance is 10 - x.'),
    case('r-block-survival-out', 'survival', ['setblock 10 -59 0 minecraft:stone', 'tp Picker 4.49 -60 0.5 0 0',
                                              'item replace entity Picker inventory.11 with minecraft:stone'],
         ('block', (10, -59, 0), False), select=0, note='Range. The block cube spans the eye height, so the nearest distance is 10 - x.'),
    case('r-block-creative-in', 'creative', ['setblock 10 -59 0 minecraft:stone', 'tp Picker 4.01 -60 0.5 0 0'],
         ('block', (10, -59, 0), False), select=0, note='Range. The block cube spans the eye height, so the nearest distance is 10 - x.'),
    case('r-block-creative-out', 'creative', ['setblock 10 -59 0 minecraft:stone', 'tp Picker 3.99 -60 0.5 0 0'],
         ('block', (10, -59, 0), False), select=0, note='Range. The block cube spans the eye height, so the nearest distance is 10 - x.'),
    case('r-entity-survival-in', 'survival', ['summon minecraft:armor_stand 10.0 -60 0.5 {NoGravity:1b}',
                                              'tp Picker 3.76 -60 0.5 0 0',
                                              'item replace entity Picker inventory.11 with minecraft:armor_stand'],
         ('entity', 'minecraft:armor_stand', False), select=0, note='The box of the armor stand spans x 9.75 to 10.25 and the eye height.'),
    case('r-entity-survival-out', 'survival', ['summon minecraft:armor_stand 10.0 -60 0.5 {NoGravity:1b}',
                                               'tp Picker 3.74 -60 0.5 0 0',
                                               'item replace entity Picker inventory.11 with minecraft:armor_stand'],
         ('entity', 'minecraft:armor_stand', False), select=0, note='The box of the armor stand spans x 9.75 to 10.25 and the eye height.'),
    case('r-entity-creative-in', 'creative', ['summon minecraft:armor_stand 10.0 -60 0.5 {NoGravity:1b}',
                                              'tp Picker 1.76 -60 0.5 0 0'],
         ('entity', 'minecraft:armor_stand', False), select=0, note='The box of the armor stand spans x 9.75 to 10.25 and the eye height.'),
    case('r-entity-creative-out', 'creative', ['summon minecraft:armor_stand 10.0 -60 0.5 {NoGravity:1b}',
                                               'tp Picker 1.74 -60 0.5 0 0'],
         ('entity', 'minecraft:armor_stand', False), select=0, note='The box of the armor stand spans x 9.75 to 10.25 and the eye height.'),

    case('d-chest', 'creative', ['setblock 2 -60 0 minecraft:chest{CustomName:"box",lock:{items:"minecraft:stick"},'
                                 'Items:[{Slot:0b,id:"minecraft:dirt",count:3}],components:{"minecraft:lore":["kept"]}}'],
         ('block', P, True), select=0,
         read=READ + ['data get block 2 -60 0']),
    case('d-chest-no-flag', 'creative', ['setblock 2 -60 0 minecraft:chest{CustomName:"box",'
                                         'Items:[{Slot:0b,id:"minecraft:dirt",count:3}]}'],
         ('block', P, False), select=0),
    case('d-chest-loot', 'creative', ['setblock 2 -60 0 minecraft:chest{LootTable:"minecraft:chests/simple_dungeon",LootTableSeed:5L}'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-furnace', 'creative', ['setblock 2 -60 0 minecraft:furnace{Items:[{Slot:0b,id:"minecraft:iron_ore",count:2}],cooking_time_spent:5s}'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-sign', 'creative', ['setblock 2 -60 0 minecraft:oak_sign{is_waxed:1b,front_text:{messages:["a","b","c","d"]},'
                                'back_text:{messages:["e","","",""]}}'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-beehive', 'creative', ['setblock 2 -60 0 minecraft:beehive[honey_level=3]'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-beehive-no-flag', 'creative', ['setblock 2 -60 0 minecraft:beehive[honey_level=3]'],
         ('block', P, False), select=0),
    case('d-command-block', 'creative', ['setblock 2 -60 0 minecraft:command_block{Command:"say hi",CustomName:"cb",auto:1b}'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-spawner', 'creative', ['setblock 2 -60 0 minecraft:spawner{SpawnData:{entity:{id:"minecraft:pig"}}}'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-ender-chest', 'creative', ['setblock 2 -60 0 minecraft:ender_chest'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-skull', 'creative', ['setblock 2 -60 0 minecraft:player_head{profile:{name:"Target"},custom_name:"head"}'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-banner-no-flag', 'creative', ['setblock 2 -60 0 minecraft:white_wall_banner{CustomName:"flag",'
                                          'patterns:[{pattern:"minecraft:stripe_top",color:"red"}]}'],
         ('block', P, False), select=0),
    case('d-banner', 'creative', ['setblock 2 -60 0 minecraft:white_banner{CustomName:"flag",'
                                  'patterns:[{pattern:"minecraft:stripe_top",color:"red"}]}'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-pot-no-flag', 'creative', ['setblock 2 -60 0 minecraft:decorated_pot{sherds:{front:"minecraft:angler_pottery_sherd"},item:{id:"minecraft:dirt",count:2}}'],
         ('block', P, False), select=0),
    case('d-pot', 'creative', ['setblock 2 -60 0 minecraft:decorated_pot{sherds:{front:"minecraft:angler_pottery_sherd"},item:{id:"minecraft:dirt",count:2}}'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-chest-two-names', 'creative', ['setblock 2 -60 0 minecraft:chest{CustomName:"a",'
                                           'components:{"minecraft:custom_name":"b"}}'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-copper-chest-empty', 'creative', ['setblock 2 -60 0 minecraft:copper_chest',
                                              'item replace entity Picker inventory.0 with minecraft:copper_chest'],
         ('block', P, True), select=0),
    case('d-chest-deop', 'creative', ['setblock 2 -60 0 minecraft:chest{CustomName:"box"}', 'deop Picker'],
         ('block', P, True), select=0, read=['op Picker'] + READ),
    case('d-statue-named', 'creative', ['setblock 2 -60 0 minecraft:copper_golem_statue[copper_golem_pose=sitting]{CustomName:"st"}'],
         ('block', P, False), select=0),
    case('d-skull-no-flag', 'creative', ['setblock 2 -60 0 minecraft:player_head{profile:{name:"Target"},custom_name:"head"}'],
         ('block', P, False), select=0),
    case('d-test-block', 'creative', ['setblock 2 -60 0 minecraft:test_block[mode=fail]'], ('block', P, False), select=0),
    case('b-kelp-plant', 'creative', ['setblock 2 -59 0 minecraft:kelp', 'setblock 2 -60 0 minecraft:kelp_plant'],
         ('block', P, False), select=0,
         read=['execute if block 2 -60 0 minecraft:kelp_plant', 'setblock 2 -59 0 minecraft:air'] + READ, note='Plant bodies that turn into their head without the right neighbours.'),
    case('b-weeping-vines-plant', 'creative', ['setblock 2 -58 0 minecraft:stone',
                                               'setblock 2 -59 0 minecraft:weeping_vines_plant strict',
                                               'setblock 2 -60 0 minecraft:weeping_vines'],
         ('block', (2, -59, 0), False), select=0,
         read=['execute if block 2 -59 0 minecraft:weeping_vines_plant', 'fill 2 -58 0 2 -59 0 minecraft:air'] + READ, note='Plant bodies that turn into their head without the right neighbours.'),
    case('b-twisting-vines-plant', 'creative', ['setblock 2 -59 0 minecraft:twisting_vines',
                                                'setblock 2 -60 0 minecraft:twisting_vines_plant'],
         ('block', P, False), select=0,
         read=['execute if block 2 -60 0 minecraft:twisting_vines_plant', 'setblock 2 -59 0 minecraft:air'] + READ, note='Plant bodies that turn into their head without the right neighbours.'),
    case('b-cave-vines-plant', 'creative', ['setblock 2 -58 0 minecraft:stone', 'setblock 2 -60 0 minecraft:cave_vines',
                                            'setblock 2 -59 0 minecraft:cave_vines_plant'],
         ('block', (2, -59, 0), False), select=0,
         read=['execute if block 2 -59 0 minecraft:cave_vines_plant', 'fill 2 -58 0 2 -59 0 minecraft:air'] + READ, note='Plant bodies that turn into their head without the right neighbours.'),
    case('b-soul-fire', 'creative', ['setblock 2 -61 0 minecraft:soul_soil', 'setblock 2 -60 0 minecraft:soul_fire'],
         ('block', P, False), select=0,
         read=['execute if block 2 -60 0 minecraft:soul_fire', 'setblock 2 -60 0 minecraft:air',
               'setblock 2 -61 0 minecraft:grass_block'] + READ, note='Plant bodies that turn into their head without the right neighbours.'),
    case('d-statue-components', 'creative',
         ['setblock 2 -60 0 minecraft:copper_golem_statue[copper_golem_pose=sitting]',
          'data merge block 2 -60 0 {CustomName:"st",custom_name:"st",components:{"minecraft:lore":["x"]}}'],
         ('block', P, False), select=0, read=['data get block 2 -60 0'] + READ, note='A statue keeps no custom name and no stored component in its pick item without the flag.'),
    case('s-pot-plain', 'survival', ['setblock 2 -60 0 minecraft:decorated_pot{sherds:{back:"minecraft:brick",'
                                     'left:"minecraft:brick",right:"minecraft:brick",front:"minecraft:brick"}}',
                                     'item replace entity Picker inventory.0 with minecraft:decorated_pot'],
         ('block', P, False), select=0, note='A pot or a statue placed from a plain item gives a stack that matches the plain item.'),
    case('s-statue-plain', 'survival', ['setblock 2 -60 0 minecraft:copper_golem_statue',
                                        'item replace entity Picker inventory.0 with minecraft:copper_golem_statue'],
         ('block', P, False), select=0, note='A pot or a statue placed from a plain item gives a stack that matches the plain item.'),
    case('s-light-plain', 'survival', ['setblock 2 -60 0 minecraft:light',
                                       'item replace entity Picker inventory.0 with minecraft:light'],
         ('block', P, False), select=0, note='A pot or a statue placed from a plain item gives a stack that matches the plain item.'),
    case('d-stone', 'creative', STONE_AT_P, ('block', P, True), select=0),
    case('d-campfire', 'creative', ['setblock 2 -60 0 minecraft:campfire[lit=false]{Items:[{Slot:0b,id:"minecraft:beef",count:1}]}'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-beacon', 'creative', ['setblock 2 -60 0 minecraft:beacon{CustomName:"b",lock:{items:"minecraft:stick"}}'],
         ('block', P, True), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-copper-statue', 'creative', ['setblock 2 -60 0 minecraft:copper_golem_statue[copper_golem_pose=running]'],
         ('block', P, False), select=0, read=READ + ['data get block 2 -60 0']),
    case('d-chest-match', 'creative', ['setblock 2 -60 0 minecraft:chest{Items:[{Slot:0b,id:"minecraft:dirt",count:3}]}',
                                       'item replace entity Picker inventory.9 with minecraft:chest'],
         ('block', P, True), select=0),
    case('d-light', 'creative', ['setblock 2 -60 0 minecraft:light[level=7]'], ('block', P, False), select=0),
    case('d-piston-head', 'creative', ['setblock 2 -60 0 minecraft:piston_head[type=sticky]'], ('block', P, False), select=0),

    vcase('v-items', 'minecraft:chest{Items:[{Slot:3b,id:"minecraft:dirt",count:2,components:{"minecraft:custom_name":"d"}},'
          '{Slot:0b,id:"minecraft:stone"},{Slot:1b,id:"minecraft:apple",count:1}]}'),
    vcase('v-items-invalid', 'minecraft:chest{Items:[{Slot:0b,id:"minecraft:nope"},{Slot:30b,id:"minecraft:stone"},'
          '{Slot:2b,id:"minecraft:dirt",count:0},{Slot:5b,id:"minecraft:dirt",count:100},{id:"minecraft:apple"},'
          '{Slot:4b,id:"minecraft:bread"},{Slot:4b,id:"minecraft:cookie"}]}'),
    vcase('v-loot-no-seed', 'minecraft:chest{LootTable:"minecraft:chests/simple_dungeon",'
          'Items:[{Slot:0b,id:"minecraft:dirt"}]}'),
    vcase('v-loot-seed', 'minecraft:barrel{LootTable:"minecraft:chests/simple_dungeon",LootTableSeed:-1L}'),
    vcase('v-loot-copper', 'minecraft:copper_chest{LootTable:"minecraft:chests/simple_dungeon"}'),
    vcase('v-lock-empty', 'minecraft:chest{lock:{},CustomName:"n"}'),
    vcase('v-lock-invalid', 'minecraft:chest{lock:"x",CustomName:"n"}'),
    vcase('v-beacon-lock-empty', 'minecraft:beacon{lock:{}}'),
    vcase('v-sign', 'minecraft:oak_sign{is_waxed:0b,front_text:{messages:["a",{text:"b",color:"blue"},"c","d"],'
          'color:"red",has_glowing_text:1b}}'),
    vcase('v-sign-filtered', 'minecraft:oak_hanging_sign{is_waxed:1b,back_text:{messages:["a","b","c","d"],'
          'filtered_messages:["x","b","c","d"]}}'),
    vcase('v-skull', 'minecraft:player_head{profile:{name:"Target"},note_block_sound:"minecraft:block.note_block.bell",'
          'custom_name:"h"}'),
    vcase('v-skull-string', 'minecraft:player_head{profile:"Target"}'),
    vcase('v-skull-zombie', 'minecraft:zombie_wall_head{note_block_sound:"minecraft:block.note_block.bell"}'),
    vcase('v-bees', 'minecraft:beehive[honey_level=5]{bees:[{entity_data:{id:"minecraft:bee",CustomName:"b"},'
          'ticks_in_hive:5,min_ticks_in_hive:1000000}],flower_pos:[I;1,2,3]}'),
    vcase('v-bees-invalid', 'minecraft:bee_nest{bees:[{entity_data:{id:"minecraft:bee"},ticks_in_hive:5,'
          'min_ticks_in_hive:1000000},{ticks_in_hive:"x"}]}'),
    vcase('v-bees-empty', 'minecraft:beehive'),
    vcase('v-pot', 'minecraft:decorated_pot{sherds:{front:"minecraft:angler_pottery_sherd",back:"minecraft:brick"},'
          'item:{id:"minecraft:dirt",count:1}}'),
    vcase('v-pot-loot', 'minecraft:decorated_pot{LootTable:"minecraft:chests/simple_dungeon",LootTableSeed:3L,'
          'item:{id:"minecraft:dirt",count:4}}'),
    vcase('v-statue', 'minecraft:copper_golem_statue{CustomName:"x",components:{"minecraft:custom_name":"st",'
          '"minecraft:lore":["l"]}}'),
    vcase('v-banner', 'minecraft:red_banner{patterns:[{pattern:"minecraft:stripe_top",color:"blue"},'
          '{pattern:"minecraft:creeper",color:"white"}],CustomName:"f"}'),
    vcase('v-banner-empty', 'minecraft:red_banner'),
    vcase('v-bookshelf', 'minecraft:chiseled_bookshelf{Items:[{Slot:5b,id:"minecraft:book"}],last_interacted_slot:5}'),
    vcase('v-shelf', 'minecraft:oak_shelf{Items:[{Slot:2b,id:"minecraft:apple",count:3}]}'),
    vcase('v-crafter', 'minecraft:crafter{Items:[{Slot:8b,id:"minecraft:stick"}],disabled_slots:[I;1],triggered:1b}'),
    vcase('v-brewing', 'minecraft:brewing_stand{Items:[{Slot:3b,id:"minecraft:nether_wart"}],Fuel:7b,CustomName:"bs"}'),
    vcase('v-enchanting', 'minecraft:enchanting_table{CustomName:{text:"e",italic:false}}'),
    vcase('v-command-block', 'minecraft:chain_command_block{CustomName:"cb",powered:1b,conditionMet:1b,'
          'Command:"say x",TrackOutput:0b}'),
    vcase('v-items-unknown', 'minecraft:chest{Items:[{Slot:1b,id:"minecraft:nope"},{Slot:2b,id:"minecraft:apple"}]}'),
    vcase('v-sign-invalid', 'minecraft:oak_sign{is_waxed:1b,front_text:{messages:["a"]},'
          'back_text:{messages:["e","f","g","h"]}}'),
    vcase('v-skull-invalid', 'minecraft:player_head{profile:{name:"not a valid player name"},'
          'note_block_sound:"Not An Id",custom_name:"h"}'),
    vcase('v-banner-invalid', 'minecraft:red_banner{patterns:[{pattern:"minecraft:stripe_top",color:"blue"},'
          '{pattern:"minecraft:nope",color:"white"}],CustomName:"f"}'),
    vcase('v-pot-invalid', 'minecraft:decorated_pot{sherds:{front:"minecraft:nope",back:"minecraft:brick"},'
          'item:{id:"minecraft:dirt"}}'),
    vcase('v-pot-plain', 'minecraft:decorated_pot'),
    case('v-pot-plain-no-flag', 'creative', ['setblock 2 -60 0 minecraft:decorated_pot'], ('block', P, False),
         select=0, read=READ + ['data get block 2 -60 0']),
    vcase('v-shulker', 'minecraft:blue_shulker_box{Items:[{Slot:26b,id:"minecraft:dirt"}],CustomName:"s"}'),

    case('e-pig', 'creative', ['summon minecraft:pig 3.5 -60 0.5 {NoAI:1b}'], ('entity', 'minecraft:pig', True), select=0),
    case('e-pig-survival', 'survival', ['summon minecraft:pig 3.5 -60 0.5 {NoAI:1b}',
                                        'item replace entity Picker inventory.11 with minecraft:pig_spawn_egg 3'],
         ('entity', 'minecraft:pig', False), select=0),
    case('e-named-pig', 'creative', ['summon minecraft:pig 3.5 -60 0.5 {NoAI:1b,CustomName:"p"}'],
         ('entity', 'minecraft:pig', True), select=0),
    case('e-frame-item', 'creative', ['setblock 4 -59 0 minecraft:stone',
                                      'summon minecraft:item_frame 3 -59 0.5 {Facing:4b,Item:{id:"minecraft:diamond",count:1,components:{"minecraft:custom_name":"gem"}}}'],
         ('entity', 'minecraft:item_frame', False), select=0),
    case('e-frame-empty', 'creative', ['setblock 4 -59 0 minecraft:stone',
                                       'summon minecraft:glow_item_frame 3 -59 0.5 {Facing:4b,CustomName:"frame"}'],
         ('entity', 'minecraft:glow_item_frame', False), select=0),
    case('e-player', 'creative', ['tp Target 3.5 -60 0.5'], ('entity', 'Target', False), select=0),
    case('e-player-data', 'creative', ['tp Target 3.5 -60 0.5'], ('entity', 'Target', True), select=0,
         read=READ + ['execute as Picker run fetchprofile entity Target']),
    case('e-player-data-survival', 'survival', ['tp Target 3.5 -60 0.5'], ('entity', 'Target', True), select=0),
    case('e-player-data-deop', 'creative', ['tp Target 3.5 -60 0.5', 'deop Picker'], ('entity', 'Target', True),
         select=0, read=['op Picker']),
    case('e-mannequin-data', 'creative', ['summon minecraft:mannequin 3.5 -60 0.5 {profile:{name:"Target"}}'],
         ('entity', 'minecraft:mannequin', True), select=0),
    case('e-cushion-red', 'creative', ['summon minecraft:cushion 3.5 -60 0.5 {color:"red"}'],
         ('entity', 'minecraft:cushion', False), select=0),
    case('e-frame-unnamed', 'creative', ['setblock 4 -59 0 minecraft:stone',
                                         'summon minecraft:item_frame 3 -59 0.5 {Facing:4b}'],
         ('entity', 'minecraft:item_frame', True), select=0),
    case('e-item', 'creative', ['summon minecraft:item 3.5 -60 0.5 {Item:{id:"minecraft:stone",count:1},PickupDelay:32767s}'],
         ('entity', 'minecraft:item', False), select=0),
] + [
    case('e-dragon-part-%d' % n, 'creative', ['summon minecraft:ender_dragon 3.5 -60 0.5 {DragonPhase:10,Invulnerable:1b}'],
         ('entity', 'ender_dragon+%d' % n, False), select=0, settle=2.0, note='A dragon without NoAI places its parts. The parts follow the dragon entity id in order.')
    for n in range(0, 9)
]
