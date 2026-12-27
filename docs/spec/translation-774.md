# Translation between 26.1 and 1.21.11: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states what a 1.21.11 client sees when it plays through the hop between 26.1 and
1.21.11. The hop translates each packet between the two versions. The 1.21.11 client has protocol
version 774. The 26.1 form has protocol version 775. The releases 26.1, 26.1.1 and 26.1.2 have this
protocol version.

This document has the same layout as `translation-777.md`. It uses the terms and the rules of that
document by reference. It states only what the 1.21.11 client, a player or a user of the library
can see.

## 0. Conventions

### 0.1 Terms

- The terms of `translation-777.md`, section 0.1, apply, with these changes.
- **Source version**: 26.1. Each packet comes to the down hop in the 26.1 form. It comes from a
  server of 26.1, or it is the output of the down hop of `translation-775.md`.
- **Target version**: 1.21.11. The client reads and writes each packet in the form of this
  version.
- **Translated session**: a session of a client of the target version through this hop.
- **Up hop**: the change of a serverbound packet from the 1.21.11 form to the 26.1 form. The output
  goes to a server of 26.1, or to the up hop of `translation-775.md`.
- **Compat table**: the files of `assets/mcrs/protocol_translation/775/` and `assets/mcrs/protocol_translation/774/`. They hold
  the packet tables, the registries, the block states and the default components of the items of
  each version.
- **Built-in data pack**: the data pack in the server jar of one version. This document cites a
  file of it by its path in the jar, for example `data/minecraft/dimension_type/overworld.json`.
- **Item stack**: the 1.21.11 wire form of a stack. It is a VarInt count. When the count is greater
  than 0, the item id (VarInt) and the patch follow. A count of 0 is the empty stack.
- **Item stack template**: the 26.1 wire form of a stack that is never empty. It is the item id
  (VarInt), the count (VarInt, 1 or more) and the patch. In its persistent form, a count of 1 is
  absent.
- **Entry reference**: the wire form of a reference to an entry of a registry. It is a VarInt. A
  value of 1 or more is the id of the entry plus 1. A value of 0 is followed by the body of an
  entry that has no key.
- **Entry set**: the wire form of a set of entries of a registry. It is a VarInt. A value of 0 is
  followed by the key of a tag. A value `n + 1` is followed by `n` ids.
- **Patch**: the added components and the removed component types of a stack, relative to the
  default components of its item.
- **Hashed stack**: a stack of a container click in the hashed form. It has an item id, a count,
  and a hash for each added component and each removed component type.
- **Claim**, **never-matching claim**, **unsafe type** and **false match**: as
  `translation-claims.md`, section 0.1, defines them.
- **World clock**: an entry of the synchronized registry `minecraft:world_clock` of 26.1. It has a
  count of ticks that advances at a rate.
- **Clock state**: the value of one world clock in a `set_time` packet of 26.1. It is a VarLong of
  total ticks, a Float partial tick and a Float rate.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`, section
"Semantics, not accidents". A rule with the label `design` states a translation choice, with its
reason. The reference has no translation, so such a rule is never a deviation.

A rule with the label `black_box_confirmed` cites a file of `assets/mcrs/protocol_translation/`, a
file of a built-in data pack or a client jar, or an experiment of section 0.3. A fact from the
reference that an experiment confirms has the label `source_suggested_black_box_confirmed`. A fact
with the label `source_suggested` states in its rule why no experiment decides it. Section 11 lists
each question that no experiment answers yet.

### 0.3 Artefacts cited

- `assets/mcrs/protocol_translation/775/packets.json` and `assets/mcrs/protocol_translation/774/packets.json`: the packet
  tables.
- `assets/mcrs/protocol_translation/775/registries.json` and `assets/mcrs/protocol_translation/774/registries.json`: the static
  registries, each as a list of keys in id order.
- `assets/mcrs/protocol_translation/775/blocks.json` and `assets/mcrs/protocol_translation/774/blocks.json`: the blocks, their
  properties and the count of block states.
- `assets/mcrs/protocol_translation/775/item_defaults.json` and `assets/mcrs/protocol_translation/774/item_defaults.json`: the
  default components of each item.
- The built-in data pack of each version. It is not in the repository.
- The client jar of each version and its asset index. They are not in the repository.
- The version report of 26.1.2 and the version report of 1.21.11. They are not in the repository.

No translation of this hop exists, so each experiment below runs 1.21.11 and 26.1.2 side by side
with the same input, or it changes frames between a client and a server of one release. A server
runs with the tools of `README.md`, section "Experiments", in offline mode on a flat world. A bot of
`tools/vanilla-server/experiments/bot.py` joins with the protocol of its release,
and the frame tee of `tools/mcrs_minecraft_client_recorder` records a vanilla client. The decoder
`decode.py` of `experiments/translation-776/` reads each capture with the packet table of its release. The runner
`run.sh` of the same folder accepts the release 1.21.11. The inputs of each experiment are in
`tools/vanilla-server/experiments/translation-774/`, and its `README.md` gives the command of each
experiment. A rule cites an experiment by its name.

- **Server capture:** run a server of each release with the same console lines and a bot that joins
  and stays. The console sets a note block on a copper block and a golden dandelion, summons
  animals, runs the time commands for each world clock, pauses a clock, changes its rate and
  changes the game rule of the time. It gives items with components, grants advancements and gives
  each recipe. Compare the known packs, the registry data, the tags, the command tree, the chunk
  sections, the advancements and the recipe book of the two captures.
- **Trim forms:** run `run.sh` for 1.21.11, 26.1.2, 26.2 and 26.3 with `commands-trim-forms.txt`.
  The console gives the bot one stack for each value below, and reads the inventory with
  `data get` after each `give`. Compare the stacks of `container_set_slot` of the four captures.
  1. `minecraft:provides_trim_material` with a direct material in the asset name form, with a
     direct material in the palette form, and with the key `minecraft:iron`;
  2. `minecraft:trim` with a direct material in each of the two forms;
  3. `minecraft:instrument` with a direct instrument with no `durability_damage`, with the value
     0 and with the value 1, and with the key `minecraft:ponder_goat_horn`.
- **Component forms:** run `run.sh` for 1.21.11 and 26.1.2 with `commands-component-forms.txt`. The
  console gives the bot one stack for each of these values, and then reads the inventory with
  `data get`. The values are `minecraft:provides_banner_patterns` and `minecraft:damage_resistant`
  with a tag, and `minecraft:chicken/variant` and `minecraft:zombie_nautilus/variant` with a key.
  Compare the stacks of the two captures and the two answers of `data get`.
- **Component sweep:** run a server of 1.21.11 and of 26.1.2 with a bot in creative mode. The input
  files and the commands are in `tools/vanilla-server/experiments/damage-type-forms/`. The steps are
  these:
  1. For each data component type of 1.21.11 with a persistent form, set a slot to a stone with a
     value of that type. Use `item replace` and then `data get`.
  2. Give each reference to a registry entry by its key. Where the type permits it, also give a
     direct value, a list and a tag. Give `minecraft:can_break` each partial predicate type.
  3. Put `minecraft:damage_type` in a stack of `minecraft:bundle_contents`,
     `minecraft:charged_projectiles`, `minecraft:container` and `minecraft:use_remainder`. Put it
     also in the exact components of `minecraft:can_break`.
  4. Copy the default value of `minecraft:damage_type` from a wooden spear to a stone. Use a loot
     table with the function `minecraft:copy_components` and the source `tool`. Do the same for
     each other type of TR774-SUB-006, rule 2, that is a default of an item.
  5. Send `set_creative_mode_slot` for each type of TR774-SUB-006, rule 2: in 1.21.11, one stack
     with a key for each type, and one stack of `minecraft:damage_type` with an id. In 26.1.2, send
     only the stack with an id. Send also a stack with `minecraft:creative_slot_lock` and a stack
     with `minecraft:map_post_processing`, which have no persistent form.
  6. Read the inventory with `data get`. Change the count of each stack with `item modify`.
  7. Summon a villager with a trade. One cost has `minecraft:damage_type`, and the other cost has
     `minecraft:jukebox_playable` and `minecraft:damage_resistant`. The bot uses the villager.

  Compare the stacks of `container_set_slot`, the bodies of `merchant_offers` and the answers of
  `data get` of the two captures.
- **Body compare:** apply TR774-CFG-002 and TR774-CFG-004 to each 26.1.2 body of the server
  capture. Compare the result with the 1.21.11 body of the same entry.
- **Body acceptance:** put a proxy between a 1.21.11 client and a 1.21.11 server. The proxy
  replaces the registry data of each registry with the result of the body compare. In PLAY, it
  sends `system_chat` packets with an NBT component with `plain`, an object component with
  `fallback`, a hover item with no count and a plain text, and then one packet with one extra byte.
  Do three more runs: with the 26.1.2 dimension types, with an empty registry of each kind of
  TR774-CFG-003, and with an empty registry of jukebox songs.
- **Client capture:** run the vanilla client of each release behind the frame tee with the same
  console lines and input. The client uses an armor stand, a villager, a boat, a horse and a baby
  cow. In 26.1.2, it uses a golden dandelion on the cow. It gets 16 items with components, clicks
  each item twice, and goes to the nether and back.
- **Interaction:** run a bot on a server of each release. The 26.1.2 bot sends these packets:
  - `interact` with the location of a 1.21.11 "interact at", and `interact` with the location
    `(0, 0, 0)`;
  - two `interact` packets on a cow with two buckets;
  - `attack`, `spectate_entity` in spectator mode and `client_command` with the action 2.

  The 1.21.11 bot sends the same uses as pairs of "interact at" and "interact". It sends "attack"
  in survival and in spectator mode, and `client_command` with the action 2.
- **Summon sweep:** run `commands-summon-values-774.txt` of `translation-774/` on a server of each
  release, with the age lock and the final villager data set in each line. Map the 26.1.2 entity
  data by TR774-ENT-001 and TR774-ENT-002. Compare the result with the 1.21.11 entity data of the
  same entity type. Then summon a pig, a cat, a chicken and a cow with a sound variant on a 26.1.2
  server.
- **Events:** run a server of each release with a bot near the origin. The console sends the
  particles `minecraft:item` and `minecraft:block`, and in 26.1.2 the two particles of the golden
  dandelion. It breaks a block, summons a falling block and plays a sound.
- **Disk warning:** a proxy sends `low_disk_space_warning` with no body to a 26.1.2 client, and
  then the same packet with one byte.
- **Block facts:** run the golden `block_facts` of `tools/vanilla-oracle/older-release/` for
  26.1.2 on the two golden dandelion blocks and on their substitutes.
- **Default patch:** put a proxy between a 1.21.11 client and a 1.21.11 server. The player is in
  survival mode. The proxy sets two slots to the same item, with `minecraft:max_stack_size` 64 (the
  default) and 16. In one run, the client clicks the first slot. In a second run, it clicks the
  other slot. Compare the claims of the two clicks.
- **Text fields:** do the same with a vanilla client and a server of each release. The proxy sets
  one slot to an item with a `minecraft:custom_name` of an NBT component with `plain`, and one slot
  to an item with an object component with `fallback`. The client clicks each slot. Then do the
  same without `plain` and without `fallback`. Compare the hashes of the four claims of each
  release.
- **Block updates:** run a bot on a server of each release. The console fills three blocks in one
  section with a golden dandelion in 26.1.2 and with a dandelion in 1.21.11. Then it breaks one of
  them with drops. Compare `section_blocks_update`, `level_event` and `block_update` after the map
  of TR774-SUB-001. Then run the vanilla client of each release on the same console lines. The
  client holds a brush and uses it on suspicious sand until the brush is complete. Compare the
  level event 3008.
- **Client jars:** read the textures and `en_us.json` of each client jar.
- **Reports:** make the version report of 26.1.2 and of 1.21.11 with the data generator of each
  server jar. Compare the registries of the two data pack reports. Read each resource argument of
  the two command reports.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TR774-GEN` | the general rules of the hop |
| `TR774-CFG` | the CONFIGURATION state: registries, known packs, tags |
| `TR774-SUB` | the substitutes of source-only keys and the changed values |
| `TR774-CHK` | the chunk data |
| `TR774-PLAY` | the PLAY packets, clientbound |
| `TR774-ENT` | entity data |
| `TR774-CMD` | the command tree |
| `TR774-SB` | the serverbound packets |

### 0.5 Scope

In scope: each packet of the CONFIGURATION and PLAY states in both directions in a translated
session.

Out of scope: the handshake and LOGIN (`login.md`), the frame format (`compression.md`), the hops
above 26.1, and a server of 1.21.11 with a client of 26.1. The packet tables and the layouts of
LOGIN are equal in 26.1 and 1.21.11 (`login.md`, LOGIN-VER-004), so this hop changes no LOGIN
packet.

---

## 1. General rules

### TR774-GEN-001: Packet ids

- **Observer:** the 1.21.11 client.
- **Behavior:** the down hop and the up hop find each packet by its name, as TR777-GEN-001 states,
  with 26.1 and 1.21.11 in place of 26.4 and 26.3.
- **Changes of the tables:**
  - PLAY, clientbound: 26.1 adds `minecraft:game_rule_values` at `0x27` (TR774-PLAY-004) and
    `minecraft:low_disk_space_warning` at `0x32` (TR774-PLAY-005). Each id from `0x27` moves.
  - PLAY, serverbound: 26.1 adds `minecraft:attack` at `0x01`, `minecraft:set_game_rule` at `0x39`
    and `minecraft:spectate_entity` at `0x3e`. Each id from `0x01` moves.
  - HANDSHAKE, STATUS, LOGIN and CONFIGURATION: the tables are equal.
- **Serverbound packets of 26.1 only:** the up hop makes `attack` and `spectate_entity` from
  `interact` (TR774-SB-001, TR774-SB-002). It never sends `set_game_rule`.
- **Input of the up hop:** the up hop reads each serverbound packet by its id in the 1.21.11 table.
  That table has no `set_game_rule`, so no input of the up hop is a `set_game_rule` packet. The up
  hop needs no rule for it.
- **Unknown id:** a serverbound frame with an id that the 1.21.11 table does not have is an error of
  the client. The server closes the session as a protocol close (TR777-GEN-003, item "Wire of the
  client"). It is never an internal close.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/775/packets.json`,
`assets/mcrs/protocol_translation/774/packets.json`), `design` for the unknown id. Reason: the
client controls each byte of a serverbound frame. Kind: wire. Confidence: medium.

### TR774-GEN-002: Ids of registry entries

- **Observer:** the 1.21.11 client.
- **Behavior:** each field with the numeric id of an entry of a static registry maps the id by a
  join by key, as TR777-GEN-002 states. A source-only key maps by section 3.
- **Behavior:** the entries of a synchronized registry keep their ids (TR774-CFG-002).
- **Set of registries:** the registries in this table differ between the translation tables, and a
  packet carries their numeric ids.

| Registry | Count, 1.21.11 to 26.1 | Source-only keys |
|----------|------------------------|------------------|
| `minecraft:block` (blocks and block states) | 1166 to 1168 | 2 (TR774-SUB-002) |
| `minecraft:item` | 1505 to 1506 | `minecraft:golden_dandelion` (TR774-SUB-003) |
| `minecraft:data_component_type` | 104 to 110 | 6 (TR774-SUB-006) |
| `minecraft:sound_event` | 1838 to 1902 | 64 (TR774-SUB-004) |
| `minecraft:particle_type` | 115 to 117 | 2 (TR774-SUB-005) |
| `minecraft:slot_display` | 8 to 11 | 3 (TR774-SUB-008) |
| `minecraft:data_component_predicate_type` | 14 to 15 | `minecraft:villager/variant` (TR774-SUB-009) |

- **Order of the sound events:** 26.1 also moves some keys that both versions have. Examples are
  `entity.cat.hiss`, `entity.chicken.egg`, `entity.cow.milk` and `entity.pig.ambient`. The join by
  key maps them.
- **Data component types:** each type from `minecraft:stored_enchantments` has a different id in
  the two versions. The common types keep their order.
- **Equal registries:** each other static registry has the same keys in the same order. Examples
  are `minecraft:entity_type`, `minecraft:menu`, `minecraft:mob_effect`, `minecraft:potion`,
  `minecraft:fluid`, `minecraft:block_entity_type`, `minecraft:attribute`, `minecraft:game_event`
  and `minecraft:command_argument_type`.
- **Registries with no numeric id in a packet:** the keys of these registries also differ.
  `minecraft:environment_attribute` (TR774-CFG-004), `minecraft:test_environment_definition_type`
  (TR774-CFG-004), `minecraft:attribute_type`, `minecraft:block_type`,
  `minecraft:enchantment_effect_component_type`, `minecraft:int_provider_type`,
  `minecraft:loot_condition_type`, `minecraft:loot_function_type`,
  `minecraft:loot_number_provider_type`, `minecraft:memory_module_type`,
  `minecraft:recipe_serializer`, `minecraft:worldgen/block_state_provider_type` and
  `minecraft:worldgen/feature`. No vanilla body of a synchronized registry names a source-only key
  of them.
- **Postcondition:** the down hop never sends an id that 1.21.11 does not have.

Provenance: `black_box_confirmed` for the key sets and the counts
(`assets/mcrs/protocol_translation/775/registries.json`, `assets/mcrs/protocol_translation/774/registries.json`),
`source_suggested_black_box_confirmed` (server capture, client capture, events) for the fields with
a numeric id, `design` for the map. Reason: the translation tables give each id. Kind: wire.
Confidence: medium.

### TR774-GEN-003: Input of the hop and a rule for each packet

- **Observer:** a user of the library.
- **Behavior:** each packet of the source version has a rule, as TR777-GEN-003 states, with 26.1
  and 1.21.11 in place of 26.4 and 26.3. An untranslatable value closes the session as an internal
  close (`login.md`, LOGIN-OTH-005).
- **Results of the hops above:** an emulation or a counted degradation of a hop above this hop is a
  packet in the 26.1 form, or no packet. This hop translates such a packet as each other packet.
- **Claims:** a never-matching claim from a lower hop stays a never-matching claim
  (`translation-claims.md`, TRC-CLM-003). This hop counts only its own changes, by the counters of
  `translation-777.md`, TR777-GEN-004.
- **Counters:** a counted degradation of this document adds 1 to `dropped` when the hop does not
  deliver the packet. In each other case, it adds 1 to `degraded` (TR777-GEN-004, item "Older
  hops"). Each other change follows the steps of TR777-GEN-004.
- **Complete tables:** in each registry of TR774-GEN-002, each source-only key has a substitute or a
  rule of section 3.
- **Removed serverbound packet:** TR774-SB-001 removes the second packet of a pair of "interact
  at" and "interact". The 1.21.11 client sends such a pair for many uses on an entity in normal
  play. The 26.1 server gives both steps of the use from one `interact`. Thus the removal adds to
  no counter (TR777-GEN-004, step 1). This is the only exception to the rule that each serverbound
  packet keeps or changes its body.
- **State of the hop:** for each session, the hop keeps these values:
  - the keys of the world clocks (TR774-PLAY-002);
  - the clock states and the last day time that it wrote (TR774-PLAY-003);
  - the game mode of the player (TR774-SB-002);
  - the last "interact at" (TR774-SB-001);
  - the entity types of the ids (TR774-ENT-003).

Provenance: `design`. Reason: each hop sees only the forms of its two versions, so a chain of hops
is a chain of independent maps. Kind: semantic. Confidence: medium.

---

## 2. Configuration

### TR774-CFG-001: Known packs

- **Observer:** the 1.21.11 client.
- **Behavior:** as `translation-777.md`, TR777-CFG-001, with 26.1 and 1.21.11 in place of 26.4 and 26.3.
  The version of the core pack of the game is the name of the game version, for example `26.1.2` and
  `1.21.11`.

Provenance: `source_suggested_black_box_confirmed` (server capture, client capture) for the pack
version, `design` for the rest. Kind: wire. Confidence: medium.

### TR774-CFG-002: Synchronized registries

- **Observer:** the 1.21.11 client.
- **Behavior:** 26.1 has 28 synchronized registries. These five registries have no form in 1.21.11:
  - `minecraft:pig_sound_variant`, `minecraft:cat_sound_variant`, `minecraft:cow_sound_variant` and
    `minecraft:chicken_sound_variant`;
  - `minecraft:world_clock`.
- **Behavior:** the down hop sends no registry data packet for these five registries. Before it
  removes the packet of `minecraft:world_clock`, it keeps the keys of that packet
  (TR774-PLAY-002).
- **Behavior:** the other 23 registries have the same order in both versions. Each has a registry
  data packet with the same entries in the same order.

Provenance: `source_suggested_black_box_confirmed` (server capture). Reason: the same entries keep
the ids of each synchronized registry, so an id in a play packet does not change. Kind: wire.
Confidence: medium.

### TR774-CFG-003: What the 1.21.11 client accepts in a synchronized registry

- **Observer:** the 1.21.11 client.
- **Behavior:** as TR777-CFG-003, with 1.21.11 in place of 26.3.
- **Behavior:** these registries must have one entry or more in 1.21.11:
  - the variant registries of the wolf, the pig, the frog, the cat, the cow, the chicken, the zombie
    nautilus and the painting;
  - the sound variant registry of the wolf.
- **Result:** with an empty registry of this list, the 1.21.11 client stops the session with an
  error of the registry. Another registry, for example `minecraft:jukebox_song`, can be empty.

Provenance: `source_suggested_black_box_confirmed` (body acceptance). Kind: client agreement.
Confidence: medium.

### TR774-CFG-004: Changes of a body

- **Observer:** the 1.21.11 client and a player.
- **Behavior:** the down hop changes each body by these rules.
  1. **Wolf sound variant:** a 26.1 body has the compounds `adult_sounds` and `baby_sounds`. Each
     compound has seven sound fields. The 1.21.11 body has six sound fields at the top level. The
     down hop writes the fields of `adult_sounds` at the top level, with the same names. It removes
     `baby_sounds` and `step_sound`.
  2. **Asset id of a variant:** the down hop rewrites an asset id that matches a row of this
     table. `<v>` and `<c>` are the same in both columns. Each other asset id stays.
     - `<v>` is one of `all_black`, `black`, `british_shorthair`, `calico`, `jellie`, `persian`,
       `ragdoll`, `red`, `siamese`, `tabby` and `white`.
     - `<c>` is one of `cold`, `temperate` and `warm`.

     | 26.1 asset id | 1.21.11 asset id |
     |---------------|------------------|
     | `minecraft:entity/cat/cat_<v>` | `minecraft:entity/cat/<v>` |
     | `minecraft:entity/pig/pig_<c>` | `minecraft:entity/pig/<c>_pig` |
     | `minecraft:entity/cow/cow_<c>` | `minecraft:entity/cow/<c>_cow` |
     | `minecraft:entity/chicken/chicken_<c>` | `minecraft:entity/chicken/<c>_chicken` |
     | `minecraft:entity/frog/frog_<c>` | `minecraft:entity/frog/<c>_frog` |

     The rows apply in the variant registries of the same animal only.
  3. **Source-only environment attribute:** the down hop removes each attribute of
     `minecraft:visual/block_light_tint`, `minecraft:visual/night_vision_color` and
     `minecraft:visual/ambient_light_color` from each attribute map of a body. In 1.21.11, an
     unknown attribute key is an error of the decode. In the built-in data pack of 26.1, only the
     four dimension types have such an attribute.
  4. **Test environment:** a definition with the type `minecraft:clock_time` or
     `minecraft:timeline_attributes` becomes the type `minecraft:all_of` with no definitions. The
     built-in data pack of 26.1 has no such definition.
  5. **Source-only key of a static registry:** each other reference by key maps by section 3.
- **Behavior:** the down hop keeps each other field. The 1.21.11 client ignores a field that only
  26.1 has (TR774-CFG-003). These fields are:
  - `baby_asset_id` and `baby_assets` of each variant;
  - `default_clock` and `has_ender_dragon_fight` of a dimension type;
  - `clock` and `time_markers` of a timeline;
  - the `food` term of a player predicate in the enchantment `minecraft:lunge`.
- **Lunge:** the 1.21.11 client accepts the player predicate with the food term. The 26.1 server
  tests this predicate and sends the result of the effect, so the hop changes nothing.
- **Values:** the value of a field that both versions have stays. For example, the sky light colour
  of the end differs between the built-in data packs. The 1.21.11 client gets the colour of the
  26.1 server.
- **Textures:** each asset id that the 1.21.11 client reads after the change names a texture of the
  1.21.11 client jar. A baby asset id names no such texture, but the 1.21.11 client does not read
  it.
- **Equal bodies:** the bodies of these registries have the same form in both versions:
  - the biomes, the damage types, the chat types and the dialogs;
  - the trim patterns, the trim materials and the banner patterns;
  - the jukebox songs, the instruments and the paintings.

Provenance: `black_box_confirmed` for the vanilla bodies (`data/minecraft/wolf_sound_variant/`,
`data/minecraft/cat_variant/`, `data/minecraft/pig_variant/`, `data/minecraft/cow_variant/`,
`data/minecraft/chicken_variant/`, `data/minecraft/frog_variant/`,
`data/minecraft/dimension_type/`, `data/minecraft/test_environment/default.json` and
`data/minecraft/timeline/` of each built-in data pack; body compare; client jars),
`source_suggested_black_box_confirmed` (body acceptance) for the forms, `design` for the changes.
Reason: the 1.21.11 client takes each texture of a variant from its asset id, and its resource pack
has the textures at the 1.21.11 paths. Kind: wire. Confidence: medium.

### TR774-CFG-005: Tags

- **Observer:** the 1.21.11 client.
- **Behavior:** the update tags packet of the down hop has no registry that 1.21.11 does not have.
  These registries are the five registries of TR774-CFG-002.
- **Unknown registry:** the down hop keeps a registry that neither version names. It sends the
  tags of that registry with no change, and it adds to no counter.
- **Behavior:** each tag of each other registry keeps its name. Each entry maps by a join by key.
  The down hop removes an entry with a source-only key, as TR777-CFG-005 states.
- **Tags that only 1.21.11 has:** the down hop adds these tags. Each tag has the entries of the
  26.1 tag in the second column, after the map of its entries.

| 1.21.11 tag | 26.1 tag |
|-------------|----------|
| block `minecraft:bamboo_plantable_on` | block `minecraft:supports_bamboo` |
| block `minecraft:big_dripleaf_placeable` | block `minecraft:supports_big_dripleaf` |
| block `minecraft:dry_vegetation_may_place_on` | block `minecraft:supports_dry_vegetation` |
| block `minecraft:mushroom_grow_block` | block `minecraft:overrides_mushroom_light_requirement` |
| block `minecraft:small_dripleaf_placeable` | block `minecraft:supports_small_dripleaf` |
| block `minecraft:snow_layer_can_survive_on` | block `minecraft:support_override_snow_layer` |
| block `minecraft:snow_layer_cannot_survive_on` | block `minecraft:cannot_support_snow_layer` |
| item `minecraft:dyeable` | item `minecraft:cauldron_can_remove_dye` |

- **Behavior:** each 26.1 tag stays, also when 1.21.11 has no tag with its name. The 1.21.11 client
  ignores a tag name that it does not use.
- **Potions:** 26.1 sends tags of `minecraft:potion`. 1.21.11 has this static registry, so the tags
  stay.
- **Order and states:** as TR777-CFG-005.

Provenance: `black_box_confirmed` for the tag contents (`data/minecraft/tags/` of each built-in data
pack), `design` for the added tags. Reason: the 1.21.11 client predicts the placement and the
survival of a block with the tags of 1.21.11. Kind: wire. Confidence: medium.

---

## 3. Substitutes and changed values

### TR774-SUB-001: Block states

- **Observer:** the 1.21.11 client and a player.
- **Behavior:** as TR777-SUB-001, with 26.1 and 1.21.11 in place of 26.4 and 26.3. The
  requirements and the preferences of a substitute block are the same.
- **Source-only property values:** the property `instrument` of `minecraft:note_block` has four
  values that 1.21.11 does not have: `trumpet`, `trumpet_exposed`, `trumpet_oxidized` and
  `trumpet_weathered`. Each maps to `harp`. A block of copper below a note block gives `harp` in
  1.21.11.
- **Count:** 26.1 has 29873 block states, and 1.21.11 has 29671. The 202 source-only states are the
  two blocks of TR774-SUB-002 and 200 states of `minecraft:note_block`.

Provenance: `black_box_confirmed` for the states (`assets/mcrs/protocol_translation/775/blocks.json`,
`assets/mcrs/protocol_translation/774/blocks.json`), `design` for the map. Reason: `harp` is the value of the
same block arrangement in 1.21.11. Kind: semantic. Confidence: medium.

### TR774-SUB-002: Override list of blocks

| 26.1 block | Substitute in 1.21.11 | Destroy time, 26.1 to 1.21.11 | Properties |
|------------|-----------------------|-------------------------------|------------|
| `minecraft:golden_dandelion` | `minecraft:dandelion` | 0 to 0 | none |
| `minecraft:potted_golden_dandelion` | `minecraft:potted_dandelion` | 0 to 0 | none |

- **Preferences:** each row meets each requirement and each preference of TR777-SUB-001. Each 26.1
  block has the hardness, the tool requirement, the friction, the speed factor, the jump factor and
  the collision of its substitute. Like its substitute, it gives no light: a chunk with the two
  blocks has no block light.
- **Sound:** each 26.1 block also has the sound type of its substitute. The client plays the sound
  of a block from its own block data, so no packet shows the sound type. No tool of `README.md`,
  section "Experiments", reports it, and no experiment decides this part.

Provenance: `source_suggested_black_box_confirmed` (block facts, server capture) for the block
properties and the light, `source_suggested` for the sound, `design` for the choice. Reason: each
substitute has the shape, the tags and the look nearest to the 26.1 block. Kind: semantic.
Confidence: medium.

### TR774-SUB-003: Items

- **Observer:** the 1.21.11 client and a player.
- **Behavior:** an item with a key of 1.21.11 keeps its key.
- **Block items:** `minecraft:golden_dandelion` maps to `minecraft:dandelion`, the item of the
  substitute block.
- **Components:** as TR777-SUB-003. The default components of the two items have the same types.
- **Cooldown group:** the group of `cooldown` and of a stack maps by `translation-nbt.md`,
  TRN-NBT-006.

Provenance: `black_box_confirmed` for the defaults (`assets/mcrs/protocol_translation/775/item_defaults.json`,
`assets/mcrs/protocol_translation/774/item_defaults.json`), `design` for the map. Kind: semantic. Confidence:
medium.

### TR774-SUB-004: Sound events

- **Observer:** a player.
- **Behavior:** a sound event key of 1.21.11 keeps its key.
- **Override list:** a source-only sound key in the first column maps to the key of the second
  column. `<e>` is the last part of the key, and it is the same in both columns.

| 26.1 sound | Substitute in 1.21.11 | Values of `<e>` |
|------------|-----------------------|-----------------|
| `entity.baby_cat.<e>`, `entity.cat_royal.<e>` | `entity.cat.<e>` | `ambient`, `stray_ambient`, `death`, `eat`, `hiss`, `beg_for_food`, `hurt`, `purr`, `purreow` |
| `entity.baby_chicken.<e>` | `entity.chicken.<e>` | `ambient`, `death`, `hurt`, `step` |
| `entity.chicken_picky.<e>` | `entity.chicken.<e>` | `ambient`, `hurt`, `death` |
| `entity.cow_moody.<e>` | `entity.cow.<e>` | `ambient`, `hurt`, `death`, `step` |
| `entity.baby_horse.<e>` | `entity.horse.<e>` | `ambient`, `angry`, `breathe`, `death`, `eat`, `hurt`, `land`, `step` |
| `entity.baby_pig.<e>` | `entity.pig.<e>` | `step`, `ambient`, `hurt`, `death` |
| `entity.pig_mini.<e>`, `entity.pig_big.<e>` | `entity.pig.<e>` | `ambient`, `hurt`, `death` |
| `entity.pig.eat`, `entity.baby_pig.eat`, `entity.pig_mini.eat`, `entity.pig_big.eat` | `entity.generic.eat` | |
| `entity.baby_wolf.<e>` | `entity.wolf.<e>` | `ambient`, `death`, `growl`, `hurt`, `pant`, `step`, `whine` |
| `block.note_block.trumpet`, `block.note_block.trumpet_exposed`, `block.note_block.trumpet_oxidized`, `block.note_block.trumpet_weathered` | `block.note_block.harp` | |
| `item.golden_dandelion.use`, `item.golden_dandelion.unuse` | `item.bone_meal.use` | |

- **Namespace:** each key of the table is in the namespace `minecraft`.
- **Completeness:** the table has a row for each of the 64 source-only sound keys. Thus a sound
  packet of the down hop never carries the direct form for a vanilla sound.
- **Note block:** the substitute is the sound of the substitute value of TR774-SUB-001.

Provenance: `black_box_confirmed` for the key sets (`assets/mcrs/protocol_translation/775/registries.json`,
`assets/mcrs/protocol_translation/774/registries.json`), `design` for the table. Reason: each substitute is the
sound of the adult or the common form of the same animal, or of the substitute block. Kind:
semantic. Confidence: medium.

### TR774-SUB-005: Particles

- **Observer:** a player.
- **Behavior:** a particle type of 1.21.11 keeps its key. The options of the particle map each block
  state and each other id by section 3.
- **Item particle:** the option of `minecraft:item` is an item stack template in 26.1 and an item
  stack in 1.21.11. It changes by TR774-SUB-007.
- **Source-only types:**
  - `minecraft:pause_mob_growth` maps to `minecraft:happy_villager`;
  - `minecraft:reset_mob_growth` maps to `minecraft:smoke`.
- **Source-only options:** the two source-only types have no options.
- **Source of the source-only types:** the 26.1 server sends them only for a particle command. When
  a player uses a golden dandelion on a baby animal, the 26.1 server sends a sound and the entity
  data, and no particle packet. The 26.1 client then makes the particles itself. A 1.21.11 player
  thus sees no particle for that use, and sees the substitutes only for a particle command.
- **Other options:** the block state of a block particle and the item of an item particle map by
  section 3. The rest of each option has the same form in both versions.

Provenance: `black_box_confirmed` for the key sets, `source_suggested_black_box_confirmed` (events,
client capture) for the options and the source, `design` for the substitutes. Reason: each
substitute is the vanilla particle of 1.21.11 that is nearest in colour and in motion. Kind: wire.
Confidence: medium.

### TR774-SUB-006: Item components

- **Observer:** the 1.21.11 client.
- **Behavior:** the down hop changes the patch of each item stack and of each item stack template.
  1. **Source-only types:** it removes `minecraft:additional_trade_cost`, `minecraft:dye`,
     `minecraft:pig/sound_variant`, `minecraft:cow/sound_variant`,
     `minecraft:chicken/sound_variant` and `minecraft:cat/sound_variant`. It removes them from the
     added components and from the removed component types. Each removed added component adds 1 to
     `degraded`. A removed component type adds 1 only when the item has a default of that type in
     26.1 (TR777-GEN-004, item "Same meaning"). Of the six types, only `minecraft:dye` is such a
     default, of the 16 dyes.
  2. **Entry reference or key:** in 1.21.11, `minecraft:jukebox_playable`, `minecraft:instrument`
     and `minecraft:provides_trim_material` start with a Boolean. With `true`, an entry reference
     follows. With `false`, a key follows. 26.1 has the entry reference only.
     `minecraft:damage_type`, `minecraft:chicken/variant` and `minecraft:zombie_nautilus/variant`
     have the same difference, but the id of the entry replaces the entry reference. It is the id
     itself, not the id plus 1, and no direct value can follow. The down hop writes `true` before
     the entry reference or the id. No other component type has this Boolean.
  3. **Tag key or entry set:** `minecraft:damage_resistant` has an entry set of damage types in
     26.1. `minecraft:provides_banner_patterns` has an entry set of banner patterns in 26.1. Each of
     the two has a tag key in 1.21.11. The `bypassed_by` field of `minecraft:blocks_attacks` is
     an optional entry set in 26.1, and an optional tag key in 1.21.11. An entry set with a tag
     becomes the key of that tag. An entry set with a list of entries has no 1.21.11 form. The down
     hop then removes the component, and the removal is a counted degradation.
  4. **Nested stacks:** `minecraft:bundle_contents`, `minecraft:charged_projectiles`,
     `minecraft:container` and `minecraft:use_remainder` hold item stack templates in 26.1. They
     change by TR774-SUB-007.
  5. **Item predicates:** each data component predicate changes by TR774-SUB-009.
  6. **Ids:** the ids of the component types map by a join by key. Each id of a static registry in a
     component maps by section 3.
- **Behavior:** each component that no rule above names has the same wire form in both versions.
  These types have a reference to a synchronized registry and no Boolean in either version:
  - `minecraft:pig/variant`, `minecraft:cow/variant`, `minecraft:frog/variant`,
    `minecraft:cat/variant`, `minecraft:wolf/variant`, `minecraft:wolf/sound_variant` and
    `minecraft:painting/variant` have the id of the entry;
  - `minecraft:enchantments` and `minecraft:stored_enchantments` have the id of each enchantment;
  - the material and the pattern of `minecraft:trim`, and each pattern of
    `minecraft:banner_patterns`, are an entry reference;
  - the damage types of a damage reduction of `minecraft:blocks_attacks` are an optional entry set;
  - the partial predicates `minecraft:enchantments`, `minecraft:stored_enchantments`,
    `minecraft:trim` and `minecraft:jukebox_playable` are NBT and have the key of each entry.
- **Depth:** rules 1 to 6 apply to a component at each depth. Such a place is a nested stack or an
  exact component list (TR775-SUB-009, item "Exact component list"). A cost of `merchant_offers`
  and a block predicate of `minecraft:can_break` or `minecraft:can_place_on` carry such a list. Each
  entry of the list maps as an added value of a patch. When rule 1 or rule 3 removes an entry, the
  down hop writes the new count, and the removal adds 1 to `degraded`.
- **Block entity data of an item:** the Compound of `minecraft:block_entity_data` stays as it is.
  - The 1.21.11 client reads one name of it. The tooltip of `minecraft:spawner` and of
    `minecraft:trial_spawner` reads the entity type in `SpawnData.entity.id`.
  - This hop has no source-only entity type, so the tooltip shows the correct entity.
  - The client does not check the other values. A map of them has no result that a player sees.
  - With no change, the up hop gives the same Compound back when a creative player moves the item.
- **Direct values:** in `minecraft:instrument` and in `minecraft:provides_trim_material`, a
  direct value follows an entry reference of 0. The direct value has the same
  form in both versions. The trim material of `minecraft:trim` has the same form.
  - A direct trim material is a String asset name, a map of overrides and a text description.
    The map goes from the key of an equipment asset to a String. In NBT, these are the keys
    `asset_name`, `override_armor_assets` and `description`. Neither version has the key `palette_id`.
  - A direct instrument is a sound event, a Float use duration, a Float range and a text
    description. Neither version has a field `durability_damage`, and the loader of each version
    drops that key.
- **Experiment, trim forms:** in 1.21.11, `minecraft:provides_trim_material` with a direct
  material is the Boolean `true` and the entry reference 0. The String `m`, the map with one entry
  and the description follow. In 26.1.2, it is the same value with no Boolean. The material with
  the key `minecraft:iron` is the Boolean `true` and the id of the entry plus 1. Each loader rejects a
  material with `palette_id` and no `asset_name`. In both releases, the direct instrument with
  `durability_damage` 1 gives the same bytes as the instrument with no such key. Its
  value ends with the two Floats and the description.
- **Experiment, component forms:** the value of `minecraft:chicken/variant` with the key
  `minecraft:cold` is the bytes `01 00` in 1.21.11 and the byte `00` in 26.1.2. The value of
  `minecraft:zombie_nautilus/variant` with the key `minecraft:warm` is `01 01` in 1.21.11 and `01`
  in 26.1.2. In 1.21.11, `minecraft:provides_banner_patterns` and `minecraft:damage_resistant` are
  the key of the tag with no `#`. In 26.1.2, the byte `00` comes before the same key. The
  persistent forms of the four components are equal in the two releases.
- **Experiment, component sweep:** in both releases, `minecraft:lava` has the id 24 and
  `minecraft:fall` has the id 10 in the registry of damage types.
  - The value of `minecraft:damage_type` with `minecraft:lava` is `01 18` in 1.21.11 and `18` in
    26.1.2. With `minecraft:fall`, it is `01 0a` and `0a`. The answer of `data get` is equal in the
    two releases.
  - The same bytes are in each nested stack, in the exact components of `minecraft:can_break` and
    in the cost of `merchant_offers`.
  - The default value of a wooden spear on a stone is the byte `00` and the String
    `minecraft:spear` in 1.21.11. In 26.1.2, it is the id of `minecraft:spear`. The copied values of
    `minecraft:jukebox_playable`, `minecraft:instrument`, `minecraft:provides_trim_material` and
    `minecraft:chicken/variant` have the same key form.
  - The 1.21.11 server accepts `minecraft:damage_type` from the client as `01 18` and as `00` with
    the String `minecraft:lava`. It accepts the key form of the other five types also. It sends
    each value back in the form that it received.
  - Each other type differs only by the rules 3 and 4, by the ids of static registries and by
    the order of the entries of `minecraft:enchantments`. The order has no meaning.
- **Defaults:** the default components of three types differ between the two versions.
  - `minecraft:dye` is a default of the 16 dyes in 26.1 only. The rule 1 removes it.
  - `minecraft:use_remainder` has equal default values. Only the persistent form differs.
  - `minecraft:kinetic_weapon` of six spears has a different dismount speed. For each spear, the
    minimum speed of 1.21.11 is lower by 2 to 3. The 26.1 server tests the dismount condition.
    The 26.1 client uses only the duration of the component, and the duration is equal in both
    versions. The down hop thus makes no change that a player sees.
- **Patch:** the down hop keeps the patch as it is. It adds no default value of 26.1 to the patch.

Provenance: `black_box_confirmed` for the key sets and the defaults
(`assets/mcrs/protocol_translation/775/item_defaults.json`, `assets/mcrs/protocol_translation/774/item_defaults.json`),
`source_suggested_black_box_confirmed` (server capture, client capture) for the forms of rules 2
to 4, `black_box_confirmed` (component forms) for the forms of `minecraft:chicken/variant`,
`minecraft:zombie_nautilus/variant` and `minecraft:provides_banner_patterns`,
`black_box_confirmed` (component sweep) for both forms of each type of rule 2, for the forms in an
exact component list and for the equal forms of the other types,
`source_suggested` for the reader of `minecraft:block_entity_data`, because no run shows the
tooltip,
`black_box_confirmed` (trim forms) for the direct values, `source_suggested` for the use of
the dismount condition, `design` for the changes. Reason: a
patch that the down hop does not change keeps the patch entries equal on both sides
(TR774-SB-004). No packet carries the result of the condition, so no capture shows which side
tests it. Kind: wire. Confidence: medium.

### TR774-SUB-007: Item stack templates

- **Observer:** the 1.21.11 client.
- **Behavior:** the down hop changes each item stack template to an item stack with the same item,
  count and patch. It writes the count before the item.
- **Uses:** the template is in these values of 26.1:
  - the option of the particle `minecraft:item`;
  - the icon of the display of an advancement;
  - the slot display `minecraft:item_stack` (TR774-SUB-008);
  - the components `minecraft:bundle_contents`, `minecraft:charged_projectiles` and
    `minecraft:use_remainder`;
  - each slot of `minecraft:container`.
- **Container:** each slot of `minecraft:container` is a Boolean and, with `true`, a template in
  26.1. In 1.21.11, each slot is an item stack, and the empty stack is an empty slot. The down hop
  writes the empty stack for `false`.
- **Persistent form:** in the persistent form of 1.21.11, a stack always has its count. A decode of
  1.21.11 gives the count 1 when it is absent. Thus a template in a body or a text component
  decodes in 1.21.11 with no change.
- **Count:** the down hop reads each template and each stack with the readers of `item-stack.md`,
  STK-CNT-003 and STK-CNT-009. A count of 1 to 99 stays. A template or a stack that is not empty
  with a count out of 1 to 99 is an untranslatable value (TR774-GEN-003). The down hop never
  limits such a count to 99, and it never divides the stack.

Provenance: `source_suggested_black_box_confirmed` (server capture, client capture, events) for the
forms, `design` for the count. Reason: a server never sends
a count larger than 99 (STK-CNT-005), so such a count is an error of the server, and a changed
count gives the client a stack that the server does not have. Kind: wire. Confidence: medium.

### TR774-SUB-008: Slot displays

- **Observer:** a player, through the recipe book.
- **Behavior:** each slot display keeps its type when 1.21.11 has it. Its inner values change by
  section 3.
- **Source-only types:**
  - `minecraft:with_any_potion` with an inner display of the type `minecraft:item` or
    `minecraft:item_stack` becomes `minecraft:composite`. The composite has one
    `minecraft:item_stack` for each potion, in the id order of `minecraft:potion`. Each stack has
    the item of the inner display and `minecraft:potion_contents` with that potion.
  - `minecraft:with_any_potion` with another inner display becomes that inner display.
  - `minecraft:only_with_component` becomes its inner display.
  - `minecraft:dyed` becomes its target display.
- **Recipe packets:** the rule applies in `recipe_book_add`, `place_ghost_recipe` and each other
  packet with a recipe display.

Provenance: `black_box_confirmed` for the key sets, `source_suggested_black_box_confirmed` (server
capture) for the forms, `design` for the changes. Reason: the 1.21.11 client shows a composite
display as a cycle of its entries, and each inner display is a value that it can show. Kind: wire.
Confidence: medium.

### TR774-SUB-009: Data component predicates

- **Observer:** the 1.21.11 client and a player in adventure mode.
- **Behavior:** a partial predicate of the type `minecraft:villager/variant` has no form in 1.21.11.
  The down hop removes it from each list of partial predicates.
- **Ids:** `minecraft:villager/variant` is the last type of 26.1. The other types keep their ids.
- **Result:** in 1.21.11, the predicate matches each value of the villager variant. The client can
  then predict a break or a placement that the server refuses. The server then corrects the block.

Provenance: `black_box_confirmed` for the ids, `design` for the removal. Reason: no 1.21.11 predicate
tests a villager variant. Kind: wire. Confidence: medium.

### TR774-SUB-010: Text components

- **Observer:** the 1.21.11 client and a player.
- **Behavior:** the text components have the same wire form in both versions. The down hop changes
  only the hover of a text, by the items "Hover" and "Count".
- **Fields of 26.1 only:** `plain` of an NBT component and `fallback` of an object component are in
  26.1 only. The 1.21.11 client ignores them. They do not change.
- **Hover item count:** the item of `show_item` is in the persistent form. The 26.1 server omits a
  count of 1. The 1.21.11 client reads an absent count as 1 (TR774-SUB-007).
- **Hover:** the forms of a hover are those of `translation-775.md`, TR775-SUB-015. They are the
  same in 26.1 and in 1.21.11. The down hop maps each hover by its field. It never maps a String of
  a text by its value.
  1. `id` of `show_item` maps by TR774-SUB-003. Thus `minecraft:golden_dandelion` becomes
     `minecraft:dandelion`.
  2. `components` of `show_item` is a patch in the persistent form. It changes by TR774-SUB-006,
     rules 1, 3 and 5, as the patch of an item stack. Each key of a static registry in it maps by
     section 3, at each depth. An example is the item of a stack in `minecraft:container`
     (`translation-nbt.md`, TRN-NBT-001).
  3. Rules 2 and 4 of TR774-SUB-006 change only the network form. The persistent forms are equal
     (TR774-SB-004, item "Equal hashes"), so these rules do not apply in a hover.
  4. `id` of `show_entity` does not change. `minecraft:entity_type` has the same keys in both
     versions (TR774-GEN-002).
- **No removal for a key:** each source-only key of `minecraft:item` has a substitute, so a
  source-only key never removes a hover. A component or a hover with no valid value goes away by
  `translation-nbt.md`, TRN-NBT-004.
- **Count:** the substitute of `id` adds to no counter (TR777-GEN-004, step 5). A change of
  `components` adds to the same counter as the same change of a patch by TR774-SUB-006. An example
  is the count of rule 1 of TR774-SUB-006.
- **Where:** the rule applies to each text and each style of the places of `translation-775.md`,
  TR775-SUB-016. The items "Depth", "Dialog in a click event", "Style", "Chat", "Chat type" and
  "Signed parts" of TR775-SUB-015 apply also. In a body, the rule applies to each text, for
  example in a body of a dialog. It applies also to each text in the NBT of a block entity.
- **Text in a stack:** the rule applies also to each text in a component of an item stack in the
  network form, at each depth.
- **Result for a player:** the tooltip of the hover shows the substitute. The 1.21.11 client has no
  translation for the name of a golden dandelion, so it shows the key
  `item.minecraft.golden_dandelion`.

Provenance: `source_suggested_black_box_confirmed` (body acceptance, client capture) for the forms,
`black_box_confirmed` (client jars) for the translation key, `design` for the map by field and the
count. Reason: the 1.21.11 client does not have a source-only key (TR774-GEN-002, postcondition),
and the field of a hover gives its registry. A map by value changes the text that a player reads.
Kind: wire. Confidence: medium.

---

## 4. Chunk data

### TR774-CHK-001: Sections

- **Observer:** the 1.21.11 client.
- **26.1 section:** these parts, in this order:
  1. a Short count of blocks that are not air;
  2. a Short count of fluid blocks;
  3. the block state container and the biome container.
- **1.21.11 section:** a Short count of blocks that are not air, the block state container and the
  biome container.
- **Behavior:** the down hop removes the Short count of fluid blocks from each section. It writes
  the length of the section data again, as a VarInt, before the sections.
- **Block states:** the block state container has the same layout in both versions. Each palette
  entry and each global id maps by TR774-SUB-001. Both versions need 15 bits for a global id.
- **Counts:** the substitutes keep "is air", so the count of blocks that are not air does not
  change.
- **Biomes:** the biome container has the same layout in both versions. The ids of the biomes do not
  change (TR774-CFG-002). This applies to `level_chunk_with_light` and to `chunks_biomes`.
- **Other parts:** the heightmaps and the light data do not change.
- **Block entities:** the NBT of each block entity changes by item "References by key". This
  applies to the block entities of `level_chunk_with_light` and to the NBT of the packet
  `block_entity_data`. The item component `minecraft:block_entity_data` stays (TR774-SUB-006).
  The type of a block entity does not change, because `minecraft:block_entity_type` has the same
  keys in both versions.
- **References by key:** the NBT of a block entity names an entry by a String key, not by a numeric
  id. The down hop finds such a reference by its value, as `translation-775.md`, TR775-CFG-007,
  states for its hop. TR777-CFG-006, item "Shapes first", applies. The values of
  `translation-nbt.md`, TRN-NBT-002, never change.
  1. **Mapped set:** the source-only keys of `minecraft:block`, `minecraft:item`,
     `minecraft:sound_event` and `minecraft:particle_type`. No key of the mapped set is a key of
     1.21.11 in another registry.
  2. **Behavior:** a String value that is a key of the mapped set maps to its substitute (section
     3). This applies to a String in a compound and to a String element of a list. For example,
     the item `minecraft:golden_dandelion` of a decorated pot becomes `minecraft:dandelion`.
  3. **Same substitute:** `minecraft:golden_dandelion` is a block and an item. Both map to
     `minecraft:dandelion`.
  4. **Block state:** a compound with a String `Name` and an optional compound `Properties` is a
     block state. `Name` maps by TR774-SUB-002. The value of the property `instrument` of
     `minecraft:note_block` maps by TR774-SUB-001.
  5. **Key of a compound:** in a compound `components` of an item stack, the down hop removes each
     key of TR774-SUB-006, rule 1, also with the prefix `!`, with its value. The rules 3 and 5 of
     TR774-SUB-006 apply to such a compound as to a patch.
  6. **Text:** a text in the NBT, with its hover, maps by TR774-SUB-010, not by this item.
  7. **Not mapped:** the down hop never maps by value a key of a registry out of the mapped set.
- **Count:** a substitute adds to no counter (TR777-GEN-004, step 5). A removal of item 5 adds to
  the same counter as the same removal of a patch by TR774-SUB-006.
- **Postcondition:** no reference by key to a key of the mapped set reaches the 1.21.11 client in
  the NBT of a block entity.
- **Beds:** the input of this hop has a bed entry for each block with a bed state
  (`translation-775.md`, TR775-CHK-002). Each entry keeps its place, and its type maps by a join
  by key. This hop adds no bed entry.

Provenance: `black_box_confirmed` for the state counts (`assets/mcrs/protocol_translation/775/blocks.json`,
`assets/mcrs/protocol_translation/774/blocks.json`), `source_suggested_black_box_confirmed` (server
capture) for the layouts and the place of the new Short, `source_suggested` for its meaning,
`design` for the map. `black_box_confirmed` for the mapped set and its keys
(`assets/mcrs/protocol_translation/775/registries.json`, `assets/mcrs/protocol_translation/774/registries.json`),
`source_suggested` for the item of a decorated pot in the NBT that the client gets, `design` for the
map by value. Reason: the down hop removes the second Short for each value, so its meaning does
not change the result. The down hop does not know the field of each String in the NBT of a block
entity, and no key of the mapped set has a meaning in 1.21.11. Kind: wire. Confidence: medium.

### TR774-CHK-002: Block updates

- **Observer:** the 1.21.11 client.
- **Behavior:** each block state id of `block_update` and `section_blocks_update` maps by
  TR774-SUB-001. The data of the level events 2001 and 3008 and of the entity
  `minecraft:falling_block` in `add_entity` also maps by TR774-SUB-001. No other level event has
  a block state id as its data.
- **Behavior:** the level events and the entity events have the same ids in both versions.

Provenance: `source_suggested_black_box_confirmed` (events, block updates) for each packet and
each event of the rule, `source_suggested` for the statement that no other level event has a block
state as its data. Reason: an experiment shows the data of an event that it makes, and it cannot
show that an event is absent. Kind: wire. Confidence: medium.

---

## 5. PLAY, clientbound

### TR774-PLAY-001: Packets with the same body

- **Observer:** the 1.21.11 client.
- **Behavior:** each PLAY packet that no rule of this document names keeps its body. Its ids of
  static registries map by TR774-GEN-002.
- **Equal layouts:** examples are `login`, `respawn`, `game_event`, `sound`, `level_particles`,
  `merchant_offers`, `add_entity`, `set_entity_motion`, `initialize_border` and `commands`.
- **World border:** the time of a border change is a VarLong in ticks in both versions. The down
  hop does not change it. The next hop changes it into milliseconds (`translation-773.md`,
  TR773-PLAY-003). The warning time is in ticks in both versions. The next hop changes it into
  seconds (TR773-PLAY-005).

Provenance: `source_suggested_black_box_confirmed` (server capture, client capture, events,
interaction) for the packets of the list, `source_suggested` for the other packets. Reason: a twin capture holds only the
packets that its session sends, and the rule covers each packet that no other rule names. Kind:
wire. Confidence: medium.

### TR774-PLAY-002: Keys of the world clocks

- **Observer:** a user of the library.
- **Behavior:** in CONFIGURATION, the down hop keeps the keys of the registry data packet of
  `minecraft:world_clock`, in their order. The position of a key is the id of its world clock.
- **Clock of the session:** the clock of the session is `minecraft:overworld`. When the registry has
  no such key, it is the world clock with the id 0. The clock is the same in each dimension.
- **Built-in values:** in the built-in data pack of 26.1, each vanilla timeline uses
  `minecraft:overworld`. The timelines of each dimension type are in the tags `in_overworld`,
  `in_nether` and `in_end`. Each of these tags has only timelines on `minecraft:overworld`.
- **Default clock:** the field `default_clock` of a dimension type does not change the clock of the
  session. In 26.1, the end has the default clock `minecraft:the_end`, but its timelines use
  `minecraft:overworld`.

Provenance: `black_box_confirmed` for the built-in values (`data/minecraft/world_clock/`,
`data/minecraft/dimension_type/`, `data/minecraft/timeline/` and `data/minecraft/tags/timeline/` of
the 26.1 built-in data pack), `design` for the choice. Reason: the 1.21.11 client samples each
timeline on one day time, and each vanilla timeline of 26.1 uses the clock of the overworld. Kind:
semantic. Confidence: medium.

### TR774-PLAY-003: Time

- **Observer:** a player, through the sky, the moon and the light.
- **1.21.11 layout:** a Long game time, a Long day time and a Boolean. With `true`, the client adds 1
  to the day time at each tick.
- **26.1 layout:** a Long game time, then a map from a world clock to a clock state. The map has a
  VarInt count, and each world clock is a VarInt id.
- **26.1 server:** it sends each clock state at the join, and at each respawn that changes the
  dimension. It sends each clock state again when the game rule of the time changes. It sends one
  clock state when that clock changes. Every 20 ticks, it sends the game time with an empty map.
  The rate is 0 when the clock is paused.
- **State of the hop:** for each world clock, the down hop keeps the last clock state and the game
  time of its packet.
- **Behavior:** for each `set_time`, the down hop first keeps each clock state of the packet. Then
  it writes one 1.21.11 `set_time`:
  1. The game time does not change.
  2. Let `s` be the kept state of the clock of the session, with the total `n`, the partial tick `p`
     and the rate `r`. Let `g0` be the game time of its packet, and `g` the game time of this
     packet.
  3. The day time is `floor(n + p + r × (g − g0))`.
  4. The Boolean is `true` when `r` is greater than 0, and `false` otherwise.
- **No kept state:** when the hop has no state for the clock of the session, the day time is the last
  value that the down hop wrote. Before the first value, it is 0. The Boolean is `false`.
- **Empty map:** a packet with an empty map gives the day time of step 3. Thus the client clock never
  goes back to an old value.

Provenance: `source_suggested_black_box_confirmed` (server capture, client capture) for the layouts
and the server, `design` for the map. Reason: the
1.21.11 client derives the sky and the timelines from one day time that advances by 1 at each tick.
Kind: semantic. Confidence: medium.

### TR774-PLAY-004: Game rule values

- **Observer:** a user of the library.
- **Behavior:** the 26.1 server sends `game_rule_values` only after a `client_command` with the
  action 2. The 1.21.11 client never sends that action. A `game_rule_values` packet is a counted
  degradation.
- **Result:** a 1.21.11 server disconnects a client that sends `client_command` with the action 2.

Provenance: `source_suggested_black_box_confirmed` (interaction). Kind: semantic. Confidence:
medium.

### TR774-PLAY-005: Low disk space warning

- **Observer:** an operator of the server.
- **Packet:** the 26.1 server sends `low_disk_space_warning` to a player with the permission level of
  an administrator. The packet has no fields.
- **Behavior:** the down hop sends one `system_chat` packet in its place, with the overlay flag
  `false`. Its content is a text component with the empty literal text and three children:
  1. the translatable text `chunk.toast.lowDiskSpace`;
  2. the literal text ` ` (one space);
  3. the translatable text `chunk.toast.lowDiskSpace.description`.
- **Result:** the 1.21.11 player sees the two lines of the warning toast of 26.1 as one line of chat,
  in the language of the client.

Provenance: `source_suggested_black_box_confirmed` (disk warning) for the empty body,
`source_suggested` for the receivers, `design` for the emulation. Reason: the client jar of each
version has both translation keys (client jars). A chat line keeps the warning visible, and the
1.21.11 client has no toast that a server can show. The server sends the packet only when its disk
is almost full, so no experiment of `README.md` gives the receivers. Kind: semantic. Confidence:
medium.

---

## 6. Entities

### TR774-ENT-001: Entity data serializers

- **Observer:** the 1.21.11 client.
- **Behavior:** the serializers 0 to 21 have the same id in both versions. 26.1 adds four
  serializers: 22 (cat sound variant), 24 (cow sound variant), 29 (pig sound variant) and 31
  (chicken sound variant).
- **Map of the other ids:**

| 26.1 id | 1.21.11 id | Value |
|---------|------------|-------|
| 23 | 22 | cow variant |
| 25 | 23 | wolf variant |
| 26 | 24 | wolf sound variant |
| 27 | 25 | frog variant |
| 28 | 26 | pig variant |
| 30 | 27 | chicken variant |
| 32 to 42 | 28 to 38 | each id minus 4 |

- **Behavior:** each serializer has the same value form in both versions. The item stack, the
  particle and the block state of a value map by section 3.
- **Behavior:** a value with a serializer of 26.1 only is removed by TR774-ENT-002.

Provenance: `source_suggested_black_box_confirmed` (summon sweep). Kind: wire. Confidence: medium.

### TR774-ENT-002: Entity data indices

- **Observer:** the 1.21.11 client.
- **Age lock:** 26.1 adds index 17 to each ageable mob, a Boolean "the age is locked". Each later
  index is one more than in 1.21.11. The ageable types are the same 39 types in both versions.
  They are `minecraft:armadillo`, `axolotl`, `bee`, `camel`, `camel_husk`, `cat`, `chicken`, `cow`,
  `dolphin`, `donkey`, `fox`, `frog`, `glow_squid`, `goat`, `happy_ghast`, `hoglin`, `horse`,
  `llama`, `mooshroom`, `mule`, `nautilus`, `ocelot`, `panda`, `parrot`, `pig`, `polar_bear`,
  `rabbit`, `sheep`, `skeleton_horse`, `sniffer`, `squid`, `strider`, `trader_llama`, `turtle`,
  `villager`, `wandering_trader`, `wolf`, `zombie_horse` and `zombie_nautilus`.
- **Behavior:** for an entity of these types, the down hop removes index 17. Each index above 17
  becomes one less.
- **Other indices of 26.1 only:** the down hop also removes these indices. The numbers are those of
  26.1, before the change of the age lock.

| Entity type | 26.1 index | Value |
|-------------|------------|-------|
| `minecraft:tadpole` | 17 | the age is locked |
| `minecraft:cat` | 24 | sound variant |
| `minecraft:chicken` | 19 | sound variant |
| `minecraft:cow` | 19 | sound variant |
| `minecraft:pig` | 20 | sound variant |
| `minecraft:villager` | 20 | the villager data is final |
| `minecraft:zombie_villager` | 21 | the villager data is final |

- **Behavior:** each of these indices is the last index of its type. No other index moves.
- **Empty packet:** after the removal, a `set_entity_data` packet can have no index. The down hop
  does not send such a packet. Each such packet adds 1 to `dropped`, and its removed indices add
  nothing more (TR777-GEN-004, step 1). The 1.21.11 client loses the values of the packet, for
  example the particles of an age lock.
- **Baby:** index 16 is "baby" in both versions. The 1.21.11 client shows a baby with the texture
  of the adult variant (TR774-CFG-004).

Provenance: `source_suggested_black_box_confirmed` (summon sweep). Kind: wire. Confidence: medium.

### TR774-ENT-003: Entity type of an entity id

- **Observer:** the 1.21.11 client and a user of the library.
- **Behavior:** as TR777-ENT-003. TR774-ENT-002 needs the entity type of the id of
  `set_entity_data`.
- **Unknown ids:** as TR777-ENT-004, with 1.21.11 in place of 26.3.

Provenance: `design`. Kind: semantic. Confidence: medium.

---

## 7. Command tree

### TR774-CMD-001: Argument types

- **Observer:** the 1.21.11 client.
- **Behavior:** the argument types have the same keys and ids in both versions. Their properties
  have the same form.
- **Resource argument:** the down hop changes each resource argument by `translation-777.md`,
  TR777-CMD-005, with 1.21.11 in place of 26.3. The three cases apply, in their order:
  1. **Held:** the 1.21.11 client holds the registry. The argument does not change.
  2. **In 1.21.11, not held:** the type changes by the table of case 2 of TR777-CMD-005.
  3. **Absent:** the registry is not a registry of 1.21.11. The argument becomes
     `minecraft:resource_location` with no properties.
- **Data:** the held registries of the 1.21.11 client are the static registries of
  `assets/mcrs/protocol_translation/774/registries.json` and the 23 synchronized registries of
  TR774-CFG-002. The registries of 1.21.11 are the registries of its version report.
- **Absent registries:** 26.1 has seven registries that 1.21.11 does not have. They are the five
  registries of TR774-CFG-002, `minecraft:trade_set` and `minecraft:villager_trade`.
- **Vanilla tree:** in the 26.1 tree, case 3 applies only to the argument of `time of`. Its registry
  is `minecraft:world_clock`. Each other resource argument of the 26.1 tree is in case 1, or it has
  the type `minecraft:resource_key` or `minecraft:resource_or_tag_key` with a registry of 1.21.11.
  Such an argument does not change. Thus each node that both trees have gets the type that a
  1.21.11 server sends.
- **Plugin commands:** case 2, and case 3 for another registry, apply only to a command of a plugin
  or a data pack.
- **Counters:** no case adds to a loss counter, as TR777-CMD-005 states.

Provenance: `black_box_confirmed` for the ids (`assets/mcrs/protocol_translation/775/registries.json`,
`assets/mcrs/protocol_translation/774/registries.json`), `black_box_confirmed` (reports) for the
absent registries and the vanilla tree, `source_suggested_black_box_confirmed` (server capture) for
the properties, `design` for the cases. Reason: as TR777-CMD-005. A static registry, for example
`minecraft:mob_effect`, is a held registry, so case 1 applies to it. Kind: wire. Confidence: medium.

---

## 8. Serverbound

### TR774-SB-001: Interaction with an entity

- **Observer:** a player.
- **1.21.11 layout of `interact`:** a VarInt entity id, a VarInt action, the fields of the action
  and a Boolean "secondary action". The action 0 is "interact", with a VarInt hand. The action 1 is
  "attack", with no fields. The action 2 is "interact at", with three Floats and a VarInt hand.
- **26.1 layout of `interact`:** a VarInt entity id, a VarInt hand, a location and a Boolean
  "secondary action". The location has the low-precision vector format of `movement-checks.md`,
  MVC-PKT-022.
- **26.1 layout of `attack`:** a VarInt entity id.
- **1.21.11 client:** for one use on an entity, it first sends "interact at" with the location
  relative to the entity. When that use does not succeed on the client, it then sends "interact"
  for the same entity and hand, with no other packet between them. For example, a use on an armor
  stand sends only "interact at". A use on a villager, a boat, a horse or a cow sends both packets.
  With an empty main hand, a use on a cow sends the pair for the main hand and then the pair for
  the off hand.
- **26.1 server:** one `interact` gives both steps of the use. The location of a 26.1 client is
  the location of "interact at" of a 1.21.11 client.
- **Result:** one translated `interact` gives one result: one item on an armor stand, one trade
  screen of a villager, one bucket of milk from a cow.
- **Behavior:**
  - "interact at" becomes `interact` with the same entity id, hand and Boolean. The location is the
    three Floats.
  - The up hop removes "interact" right after "interact at" with the same entity id and hand.
    "Right after" means that no other serverbound PLAY packet comes between the two packets. The
    removal adds to no counter (TR774-GEN-003).
  - Another "interact" becomes `interact` with the location `(0, 0, 0)`.
  - "attack" becomes `attack` or `spectate_entity` by TR774-SB-002. Its Boolean is dropped.

Provenance: `source_suggested_black_box_confirmed` (client capture, interaction) for the layouts,
the client and the result, `design` for the map. Reason: two 26.1 packets for one use give the use
twice: two `interact` packets on a cow with two buckets give two buckets of milk. Kind: semantic. Confidence: medium.

### TR774-SB-002: Attack in spectator mode

- **Observer:** a player in spectator mode.
- **Game mode:** the up hop keeps the game mode of the player. It reads it from `login`, from each
  `respawn` and from each `game_event` with the event 3.
- **Behavior:** in spectator mode, "attack" becomes `spectate_entity` with the same entity id. In
  each other game mode, it becomes `attack`.
- **Result:** a 1.21.11 spectator that attacks an entity takes the view of that entity, as on a
  server of 1.21.11. The 26.1 server answers `spectate_entity` with `set_camera`, and a 1.21.11
  server answers "attack" of a spectator with `set_camera`.

Provenance: `black_box_confirmed` for the packets (`assets/mcrs/protocol_translation/774/packets.json`,
`assets/mcrs/protocol_translation/775/packets.json`), `source_suggested_black_box_confirmed`
(interaction, client capture) for the results, `source_suggested` for the "attack" of the 1.21.11
client in spectator mode, `design` for the choice. Reason: 1.21.11 has one packet for both actions,
and 26.1 has one packet for each. The input of the vanilla client tool holds a key and makes no
click, so no experiment of `README.md` makes the client attack. Kind: semantic. Confidence: medium.

### TR774-SB-003: Item stacks from the client

- **Observer:** a player in creative mode.
- **Behavior:** as TR777-SB-002, with 1.21.11 and 26.1 in place of 26.3 and 26.4. Each key of
  1.21.11 in these registries is also a key of 26.1.
- **Components:** the up hop reverses each form change of TR774-SUB-006 and TR774-SUB-007.
  - A nested item stack becomes an item stack template. An empty stack in `minecraft:container`
    becomes `false`.
  - In `minecraft:jukebox_playable`, `minecraft:instrument` and `minecraft:provides_trim_material`,
    an entry reference stays. A key becomes the entry reference of the entry with that key. The
    up hop finds the id by the keys of the synchronized registry of the session.
  - In `minecraft:damage_type`, `minecraft:chicken/variant` and `minecraft:zombie_nautilus/variant`,
    an id stays. A key becomes the id of the entry with that key, not that id plus 1. The up hop
    drops the Boolean of each of the six types.
  - The same changes apply at each depth of TR774-SUB-006, item "Depth".
  - A tag key of `minecraft:damage_resistant`, of `minecraft:provides_banner_patterns` or of
    `bypassed_by` becomes an entry set with that tag.
- **Error:** each of these values is an error of the decode, as TR777-SB-002 states:
  - a key that the synchronized registry does not have;
  - a nested stack with a count of 0 outside a container;
  - a stack or a nested stack with a count larger than 99. The 1.21.11 client can hold such a
    stack, but 26.1 has no template and no saved form for it (STK-CNT-009).
- **Substitutes:** a substitute stays the 1.21.11 item.

Provenance: `source_suggested_black_box_confirmed` (client capture) for the clientbound forms of
the components, `black_box_confirmed` (component sweep) for the key form of the six types and the id
form of `minecraft:damage_type` in a serverbound stack, `source_suggested` for the use of the other
forms in a serverbound stack, `design` for the reverse and the error. Reason: the input of the
vanilla client tool sets no slot in creative mode, so no capture holds a serverbound stack of the
1.21.11 client. Kind: wire. Confidence: medium.

### TR774-SB-004: Hashed stacks of a container click

- **Observer:** a player.
- **Behavior:** the up hop changes each claim as `translation-claims.md`, TRC-CLM-002 to
  TRC-CLM-004, states. It maps the item id of each claim by a join by key, from 1.21.11 to 26.1. It
  maps the id of each added and each removed component type in the same way. It keeps each hash
  and each count.
- **Equal hashes:** each other component type has the same persistent form in both versions. Thus
  the hash of a value is the same. This includes the entry reference or key of TR774-SUB-006
  rule 2, and the tag of rule 3. A key and a reference to the entry with that key have the same
  persistent form. A tag key and an entry set with that tag also have the same persistent form.
  Thus the hashes of `minecraft:damage_type`, `minecraft:chicken/variant`,
  `minecraft:zombie_nautilus/variant` and `minecraft:provides_banner_patterns` do not change with
  the wire form.
- **Hashes that differ:** the 1.21.11 hash of a component differs from the 26.1 hash in these cases:
  1. a nested stack with a count of 1 in `minecraft:bundle_contents`,
     `minecraft:charged_projectiles`, `minecraft:container` or `minecraft:use_remainder`;
  2. a text component with a hover item of count 1, an NBT component with `plain`, or an object
     component with `fallback` (TR774-SUB-010);
  3. a component that names a source-only key at some depth (section 3);
  4. a component that the down hop changed with a loss: a predicate of TR774-SUB-009.
- **No unsafe type:** in case 1 and case 2, 26.1 never writes the count 1 in the persistent form.
  Thus no 26.1 value has the 1.21.11 form with the count 1 (TRC-HOP-001). In each case, the kept
  hash differs from the hash of the server, with the result of TRC-CLM-005.
- **Patch membership:** the client and the server have the same patch entries, because the down
  hop keeps the patch (TR774-SUB-006). These cases differ:
  - a component of TR774-SUB-006, rule 1 or rule 3, that the down hop removed. The claim has no hash
    for it;
  - a patch that sets `minecraft:kinetic_weapon` of a spear to the 1.21.11 default. The 1.21.11
    client keeps no patch entry for a value equal to its default. The claim has no hash for it.
  - a source-only item. The claim names the substitute.
  In each such case, the server finds a difference and sends the slot again.
- **Never-matching claim:** the up hop sends it only when it cannot map an id of the claim
  (TRC-CLM-003).

Provenance: `black_box_confirmed` for the item defaults (`assets/mcrs/protocol_translation/775/item_defaults.json`,
`assets/mcrs/protocol_translation/774/item_defaults.json`), `source_suggested_black_box_confirmed`
(client capture, default patch, text fields) for the equal hashes of rule 2 and rule 3,
`black_box_confirmed` (component forms) for the equal persistent forms of the two variants and of
the banner patterns, `black_box_confirmed` (component sweep) for the equal persistent forms of
`minecraft:damage_type`, `source_suggested_black_box_confirmed` (client capture, default patch, text
fields) for case 1, for case 2 and for the patch entry equal to a default, `design` for cases 3 and 4 and for the claim.
Reason: a hash that differs by the form of a count never matches a stack of the server. In
cases 3 and 4, the client holds the value of a substitute, so its hash differs by the design of the
substitute. Kind: semantic. Confidence: medium.

### TR774-SB-005: Client command

- **Observer:** a user of the library.
- **Behavior:** 26.1 adds the action 2 to `client_command`. The actions 0 and 1 do not change, so
  the packet keeps its body.

Provenance: `source_suggested_black_box_confirmed` (interaction). Kind: wire. Confidence: medium.

---

## 9. Degradations

Each row is a result that a 1.21.11 player sees, and the rule that states it.

| Result | Rule |
|--------|------|
| a golden dandelion looks like a dandelion, also in the tooltip of a hover | TR774-SUB-002, TR774-SUB-003, TR774-SUB-010 |
| a note block on a copper block plays the harp | TR774-SUB-001, TR774-SUB-004 |
| the sounds of baby animals and of the new sound variants are those of the adult | TR774-SUB-004 |
| a golden dandelion on a baby animal shows no particles, and a particle command of a source-only type shows another particle | TR774-SUB-005 |
| a baby animal has the texture of the adult | TR774-CFG-004, TR774-ENT-002 |
| the light colours of a dimension type of 26.1 do not apply | TR774-CFG-004 |
| a damage resistance with a list of damage types does not show | TR774-SUB-006 |
| a list of banner patterns that an item provides has no effect in the loom | TR774-SUB-006 |
| a recipe with a new slot display shows a simpler display | TR774-SUB-008 |
| a predicate of a villager variant matches each variant | TR774-SUB-009 |
| a clock with a rate other than 0 or 1 drifts between two syncs, and a timeline of a data pack on another clock follows the clock of the overworld | TR774-PLAY-002, TR774-PLAY-003 |
| the low disk space warning is a line of chat, not a toast | TR774-PLAY-005 |
| a click on a stack with a nested stack, a new key or a removed component makes the server send the slot again | TR774-SB-004 |

---

## 10. Intentional deviations

None.

## 11. Unresolved

None.
