# Translation between 1.21.5 and 1.21.4: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states what a 1.21.4 client sees when it plays through the hop between 1.21.5 and
1.21.4. The hop translates each packet between the two versions. The 1.21.4 client has protocol
version 769. Only the release 1.21.4 has this protocol version. The 1.21.5 form has protocol
version 770.

This document has the same layout as `translation-771.md`. It uses the terms and the rules of
`translation-777.md`, `translation-775.md` and `translation-772.md` by reference. It states only
what the 1.21.4 client, a player or a user of the library can see.

## 0. Conventions

### 0.1 Terms

- The terms of `translation-777.md`, section 0.1, apply, with these changes.
- **Source version**: 1.21.5. Each packet comes to the down hop in the 1.21.5 form. It comes from
  a server of 1.21.5, or it is the output of the hop above.
- **Target version**: 1.21.4. The client reads and writes each packet in the form of this version.
- **Translated session**: a session of a client of the target version through this hop.
- **Down hop**: the change of a clientbound packet from the 1.21.5 form to the 1.21.4 form.
- **Up hop**: the change of a serverbound packet from the 1.21.4 form to the 1.21.5 form.
- **Compat table**: the files of `assets/mcrs/protocol_translation/770/` and
  `assets/mcrs/protocol_translation/769/`.
- **Source-only key**: a registry key that 1.21.5 has and 1.21.4 does not have.
- **Holder**: a VarInt `n`. When `n` is more than 0, the value is the entry with the id `n − 1`.
  When `n` is 0, the **direct form** of the value follows. The direct form of a sound is a String
  key, and then an optional Float range.
- **Id set**: a VarInt `n`. When `n` is 0, a String tag key follows. When `n` is more than 0,
  `n − 1` VarInt ids follow.
- **Optional**: a Boolean, and then the value when the Boolean is true.
- **List**: a VarInt count, and then the elements.
- **Text**: the network NBT form of a text (`text-component.md`).
- **JSON text**: an NBT String with the JSON form of a text. 1.21.4 saves a text in this form.
- **Saved form**: the NBT form of a component value or of an item stack.
- **Patch**: the added components and the removed components of an item stack.
- **Removal entry**: an entry of a patch that removes a default component. In the saved form, it is
  a key with the prefix `!`.
- **Claim**, **never-matching claim** and **false match**: as `translation-claims.md`, section 0.1,
  defines them.
- **Saddle mob**: a pig, a strider, a horse, a donkey, a mule, a skeleton horse, a zombie horse or
  a camel. The **horse family** is the set of the last six.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". A rule with the label `design` states a translation choice.
The reference has no translation, so such a rule is never a deviation.

A rule with the label `black_box_confirmed` cites a file of `assets/mcrs/protocol_translation/` or
an experiment of section 0.3. A rule with the label `documentation` takes a fact from the public
protocol documentation. No rule of this document takes a behaviour from the reference code.

### 0.3 Artefacts cited

- `assets/mcrs/protocol_translation/769/`: the version report of 1.21.4.
- `assets/mcrs/protocol_translation/770/`: the version report of 1.21.5.
- In each folder, `packets.json` gives the packet tables, `registries.json` the static registries,
  `data_registries.json` the registries of the data pack, `blocks.json` the block states and
  `item_defaults.json` the default components of each item in the saved form.
- **Version tables:** compare the files of the two folders by script.

The experiments below run each release with the tools of `README.md`, section "Experiments". The
scripts are in `tools/vanilla-server/experiments/translation-769/`. Its `README.md` gives the files
and the environment of each run. A rule cites an experiment by its name.

- **Base capture:** a bot joins a server of each release and stays. `wire.py` reads each packet of
  the capture with the layouts of this document. It fails on a byte that it does not expect.
- **Packet sweeps:** four more runs of each release make packets of teams, chat, recipes,
  advancements, menus, vehicles, titles, borders and maps. `wire.py` reads each capture.
- **Summon sweep:** the console summons one entity of each type. `entities.py` compares the spawn
  and the entity data of the two releases by type.
- **Summon values:** the console summons the entities of section 6 with values that are not the
  default: saddles, variants, boosts, blocks in minecarts, eggs and orbs.
- **Variants run:** the console summons a cat, a frog and a wolf of each variant. The data shows
  which variant has no value in `set_entity_data`.
- **Component sweep:** the console gives one item for each component type of each release, with a
  value and with `show_in_tooltip` or `tooltip_display`. `wire.py` reads each stack to its end.
- **Value capture:** the console sends texts with each event, places block entities with texts and
  stacks, and rides entities. `wire.py` prints the NBT.
- **Click run:** a bot sends container clicks and creative stacks to each server. The console
  prints the inventory after each phase.
- **Nested stack:** a bot in creative mode sends a chest with a sword to the 1.21.5 server. The
  sword has a component with and without a length. The console prints the inventory.
- **Client injection, page** and **client injection, type:** a 1.21.4 client joins a 1.21.4 server
  through an injector. The injector sends one packet and one `ping` for each marker. The client
  passes a case when it answers the ping.
- **Partial predicates:** the console puts a stone with a lock in a chest. It does this for each
  partial predicate type and for the forms of the two versions. It reads the lock and tests an item
  with the same value.
  The script is `tools/vanilla-server/experiments/partial-predicates/run.py`.
- **SNBT test:** a creative player sends a chest with a lock. The lock tests free NBT, as a String and
  as a Compound. The script is `tools/vanilla-server/experiments/creative-invalid-nbt/run.py`.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TR769-GEN` | the general rules of the hop |
| `TR769-LOG` | the LOGIN state |
| `TR769-CFG` | the CONFIGURATION state: registries, known packs, tags |
| `TR769-SUB` | the substitutes of source-only keys |
| `TR769-CHK` | the chunk data |
| `TR769-PLAY` | the PLAY packets, clientbound |
| `TR769-ENT` | entity types, entity data and equipment |
| `TR769-TXT` | texts |
| `TR769-ITEM` | item stacks and components |
| `TR769-NBT` | block entities and entities in NBT |
| `TR769-CMD` | the command tree |
| `TR769-SB` | the serverbound packets |

### 0.5 Scope

In scope: the packets of the LOGIN state and each packet of the CONFIGURATION and PLAY states in
both directions in a translated session.

Out of scope: the handshake, the version check and the rest of LOGIN (`login.md`), STATUS, and the
frame format (`compression.md`). The hops above 1.21.5 and a server of 1.21.4 with a client of
1.21.5 are also out of scope.

---

## 1. General rules

### TR769-GEN-001: Packet ids

- **Observer:** the 1.21.4 client.
- **Behavior:** the down hop and the up hop find each packet by its name. TR777-GEN-001 states
  this, with 1.21.5 and 1.21.4 in place of 26.4 and 26.3.
- **PLAY, clientbound:** each table has 131 packets. `add_experience_orb` is only in 1.21.4, with
  the id 0x02. `test_instance_block_status` is only in 1.21.5.
- **PLAY, serverbound:** 1.21.4 has 62 packets and 1.21.5 has 64. `set_test_block` and
  `test_instance_block_action` are only in 1.21.5. The client never sends them.
- **Other states:** the tables of HANDSHAKE, STATUS, LOGIN and CONFIGURATION are equal.

Provenance: `black_box_confirmed` (version tables). Kind: wire. Confidence: high.

### TR769-GEN-002: Ids of registry entries

- **Observer:** the 1.21.4 client and the 1.21.5 server.
- **Behavior:** each field with the numeric id of an entry of a static registry maps the id by a
  join by key (TR777-GEN-002). A source-only key maps by section 3. A block state maps by its block
  key and its properties (TR769-SUB-001).
- **Behavior:** the entries of a synchronized registry that both versions have keep their ids
  (TR769-CFG-002).
- **Set of registries:** these static registries differ and have an id in a packet. In the last
  column, `none` means that each key of 1.21.4 keeps its id.

| Registry | Count, 1.21.4 to 1.21.5 | Only in 1.21.4 | First id that differs |
|----------|--------------------------|----------------|-----------------------|
| `minecraft:block` | 1095 to 1104 | none | 133 |
| `minecraft:block_entity_type` | 45 to 47 | none | none |
| `minecraft:item` | 1385 to 1396 | none | 204 |
| `minecraft:entity_type` | 149 to 150 | `minecraft:potion` | 99 |
| `minecraft:particle_type` | 112 to 114 | none | 35 |
| `minecraft:sound_event` | 1651 to 1702 | `minecraft:entity.wolf.howl` | 227 |
| `minecraft:command_argument_type` | 54 to 55 | none | 47 |
| `minecraft:data_component_type` | 67 to 96 | `minecraft:hide_additional_tooltip`, `minecraft:hide_tooltip` | 15 |

- **Block states:** 1.21.4 has 27866 block states and 1.21.5 has 27914.
- **Order of sounds:** the common keys of `minecraft:sound_event` do not have the same order. Thus
  a shift is not sufficient, and the join by key is necessary.
- **Variants:** `minecraft:cat_variant` and `minecraft:frog_variant` are static in 1.21.4 and
  synchronized in 1.21.5 (TR769-ENT-004).
- **Other registries:** `minecraft:data_component_predicate_type` is only in 1.21.5. Its 14 keys
  are those of `minecraft:item_sub_predicate_type` of 1.21.4, in the same order. No packet of
  1.21.4 has an id of either registry. Each other registry with an id in a packet is equal.
- **Postcondition:** the down hop never sends an id that 1.21.4 does not have. The up hop never
  sends an id that 1.21.5 does not have.

Provenance: `black_box_confirmed` (version tables) for the sets and the order, `design` for the
map. Kind: wire. Confidence: high.

### TR769-GEN-003: Input of the hop and a rule for each packet

- **Observer:** a user of the library.
- **Behavior:** each packet of the source version has a rule, as TR777-GEN-003 states, with 1.21.5
  and 1.21.4 in place of 26.4 and 26.3. An untranslatable value closes the session as an internal
  close (`login.md`, LOGIN-OTH-005).
- **Untranslatable value:** a value that has not the layout of its version, an id outside its
  registry, or an enum number that this document does not name.
- **Counters:** the counters are those of TR777-GEN-004, with its classification steps. The table
  below gives each counted case of this hop.

| Case | Counter | Rule |
|------|---------|------|
| `add_entity` of an experience orb | `emulated` | TR769-PLAY-007 |
| `set_equipment` that has only a saddle, for a saddle mob | `emulated` | TR769-ENT-006 |
| `set_equipment` that has only a saddle, for another mob | `dropped` | TR769-ENT-006 |
| `test_instance_block_status` | `dropped` | TR769-PLAY-006 |
| `set_entity_data` of an id with no kept type and an index of 8 or more | `dropped` | TR769-ENT-001 |
| `block_entity_data` of a source-only block entity type | `dropped` | TR769-SUB-002 |
| each source-only block entity in a chunk | `degraded` | TR769-SUB-002 |
| `update_advancements` with the Boolean `false` | `degraded` | TR769-PLAY-004 |
| each sound with no substitute in `sound`, `sound_entity` or `explode`, when the direct form replaces its id | `degraded` | TR769-SUB-005 |
| each variant or sound variant value that the hop removes from entity data | `degraded` | TR769-ENT-003 |
| each cat or frog variant with no 1.21.4 key | `degraded` | TR769-ENT-004 |
| a saddle on another mob, in a packet with more entries | `degraded` | TR769-ENT-006 |
| a saddle on another mob in the entity of a spawner | `degraded` | TR769-NBT-002 |
| each `minecraft:smithing_trim` outside a smithing recipe | `degraded` | TR769-PLAY-005 |
| each new value of an orb after its spawn | `degraded` | TR769-PLAY-007 |
| each added value of a source-only component type | `degraded` | TR769-ITEM-005 |
| each hidden type with no form in 1.21.4 | `degraded` | TR769-ITEM-004, TR769-ITEM-008 |
| each component test of a block predicate, and each slot group of a saddle | `degraded` | TR769-ITEM-003, TR769-ITEM-006, TR769-ITEM-008 |
| each removed type of a source-only component type, when the item has a default of the type in 1.21.5 | `degraded` | TR769-ITEM-001, TR769-ITEM-006 |
| each entry of a debug stick state for a source-only block | `degraded` | `translation-nbt.md`, TRN-NBT-005 |
| a component that the hop removes because 1.21.4 has no form for its value, in the network form and in NBT, or a hover with no valid value | `degraded` | TR769-ITEM-003; `translation-nbt.md`, TRN-NBT-004 |
| each `lock` of a block entity that the hop removes | `degraded` | TR769-NBT-001 |
| each click event or hover event with an unknown action | `degraded` | TR769-TXT-001 |
| each removed synchronized registry, and its tags | `pruned` | TR769-CFG-002, TR769-CFG-004 |
| each tag entry with a source-only key | `pruned` | TR769-CFG-004 |
| each known pack in the answer of the client | `pruned` | TR769-SB-003 |
| each component or text event that the up hop removes | `pruned` | TR769-SB-001, TR769-TXT-001 |
| each String that is not a JSON text, in a creative stack | `pruned` | TR769-TXT-002 |
| each value in NBT with no valid 1.21.5 form, in a creative stack | `pruned` | `translation-nbt.md`, TRN-NBT-004 |
| each never-matching claim | `resynced` | TR769-SB-002 |

- **Kept ids:** a spawn over the limit adds 1 to `entity_cap_reached` (TR769-ENT-001).
- **Substitutes:** a substitute of section 3 adds to no counter of loss (TR777-GEN-004, step 5).

Provenance: `design`. Reason: each hop sees only the forms of its two versions, so a chain of hops
is a chain of independent maps. Kind: semantic. Confidence: medium.

### TR769-GEN-004: Limits of the output

- **Observer:** the 1.21.4 client and a user of the library.
- **Count of packets:** one 1.21.5 packet gives at most two 1.21.4 packets. Only `set_equipment`
  gives two (TR769-ENT-006). The hop holds at most one packet (TR769-PLAY-007).
- **Size of a packet:** each 1.21.4 packet obeys the frame limits of `compression.md`, FRAME-003.
  A packet that does not fit is an untranslatable value (TR769-GEN-003).
- **Depth:** each hop reads a nested value to a depth of at most 512. This applies to NBT
  (`nbt-quota.md`), to a nested slot display and to a nested item stack. A deeper value is an
  untranslatable value.
- **Depth of a JSON text:** the limit is 128. A JSON text with 128 or more nested objects and
  arrays does not parse. In a packet whose text is JSON, it is an untranslatable value. In a
  creative stack, it is a String that is not a JSON text (TR769-TXT-002).
- **Up hop:** one 1.21.4 packet gives at most one 1.21.5 packet.

Provenance: `design`. Reason: a bound on each hop keeps the cost of a chain known for each input
packet. Kind: semantic. Confidence: medium.

### TR769-GEN-005: Signed chat

- **Observer:** the 1.21.4 client, the 1.21.5 server and a player.
- **Behavior:** as TR775-GEN-005. The hop sends each signed packet on with the same bytes in each
  signed part. It never drops a signed packet.
- **Changes outside the signature:** the global index (TR769-PLAY-003), the checksum
  (TR769-SB-004), and the texts of the unsigned content and of the chat type (TR769-TXT-001).

Provenance: `design`. Reason: the reason of TR775-GEN-005 applies. Kind: semantic.
Confidence: medium.

### TR769-GEN-006: Copies and facts

- **Observer:** a user of the library.
- **Copies:** TR772-GEN-004 defines the queue copy, the writer copy and the reader copy. Each rule
  of this document reads a value only in the copy that gets it, with the exceptions below.
- **Fact, keys of a registry:** the queue copy keeps the ordered list of the keys of
  `minecraft:cat_variant`, `minecraft:frog_variant` and `minecraft:instrument` of the last
  `registry_data`. The writer copy gets each list as a fact. The down hop needs the first two in
  TR769-ENT-004, and the third in TR769-ITEM-003. The up hop needs none of them.
- **Writer copy:** it keeps the entity types (TR769-ENT-001) and one held orb (TR769-PLAY-007). It
  keeps the flags and the saddle of each saddle mob (TR769-ENT-006). It keeps the block offset of
  each minecart (TR769-ENT-005).
- **Reader copy:** it keeps one container id for the cursor (TR769-SB-002).

Provenance: `design`. Reason: the hop removes the two variant registries from the output, so no
later copy can read them there. Kind: semantic. Confidence: medium.

---

## A. LOGIN

### TR769-LOG-001: Login packets

- **Observer:** the 1.21.4 client.
- **Behavior:** the LOGIN packets have the same names, ids and layouts in both versions. The hop
  changes only `login_disconnect`.
- **Reason text:** `login_disconnect` has a text in JSON in a String, in both versions. The down
  hop changes the names of the events in it (TR769-TXT-001). It removes no hover there. It writes
  each Boolean as `true` or `false`, also in a component of a hover (TR769-TXT-002, step 3).

Provenance: `black_box_confirmed` (base capture, version tables) for `login_finished` and the
table, `documentation` for the other layouts, `design` for the text. Kind: wire.
Confidence: medium.

---

## 2. Configuration

### TR769-CFG-001: Known packs

- **Observer:** the 1.21.4 client.
- **Behavior:** as TR777-CFG-001, with 1.21.5 and 1.21.4 in place of 26.4 and 26.3. TR769-SB-003
  states the answer.

Provenance: `design`. Reason: TR777-CFG-001 gives it. Kind: wire. Confidence: high.

### TR769-CFG-002: Synchronized registries

- **Observer:** the 1.21.4 client.
- **Behavior:** the down hop sends these 12 registries, and each entry keeps its place and its id:
  `minecraft:worldgen/biome`, `minecraft:chat_type`, `minecraft:trim_pattern`,
  `minecraft:trim_material`, `minecraft:wolf_variant`, `minecraft:painting_variant`,
  `minecraft:dimension_type`, `minecraft:damage_type`, `minecraft:banner_pattern`,
  `minecraft:enchantment`, `minecraft:jukebox_song` and `minecraft:instrument`.
- **Behavior:** the down hop does not send these 8 registries: `minecraft:wolf_sound_variant`,
  `minecraft:pig_variant`, `minecraft:frog_variant`, `minecraft:cat_variant`,
  `minecraft:cow_variant`, `minecraft:chicken_variant`, `minecraft:test_environment` and
  `minecraft:test_instance`. Each removed registry adds 1 to `pruned`.
- **Other registry:** the down hop sends a registry that neither version names, with no change.
- **Experiment, base capture:** in the vanilla data packs, the 12 common registries have the same
  keys in the same order in both releases.

Provenance: `black_box_confirmed` (base capture) for the sets and the order, `design` for the
removal. Reason: the 1.21.4 client has no form for these registries. Kind: wire. Confidence: high.

### TR769-CFG-003: Changes of a body

- **Observer:** the 1.21.4 client.
- **Behavior:** the down hop makes these changes. Each other field of each body stays as it is.

| Registry | Change |
|----------|--------|
| `minecraft:worldgen/biome` | remove `dry_foliage_color` from `effects` |
| `minecraft:wolf_variant` | make a new body: `wild_texture`, `tame_texture` and `angry_texture` are the Strings `wild`, `tame` and `angry` of the compound `assets`. `biomes` is an empty list. |
| `minecraft:trim_material` | add the String `ingredient`, by the table below |
| `minecraft:trim_pattern` | add the String `template_item`: `minecraft:<path>_armor_trim_smithing_template`, where `<path>` is the path of the entry key |

- **Ingredient:** the ingredient comes from the path of the key of the material.

| Material | Ingredient | Material | Ingredient |
|----------|------------|----------|------------|
| `amethyst` | `minecraft:amethyst_shard` | `lapis` | `minecraft:lapis_lazuli` |
| `copper` | `minecraft:copper_ingot` | `netherite` | `minecraft:netherite_ingot` |
| `diamond` | `minecraft:diamond` | `quartz` | `minecraft:quartz` |
| `emerald` | `minecraft:emerald` | `redstone` | `minecraft:redstone` |
| `gold` | `minecraft:gold_ingot` | `resin` | `minecraft:resin_brick` |
| `iron` | `minecraft:iron_ingot` | | |

- **Other key:** a material that the table does not name has the ingredient `minecraft:iron_ingot`.
  A pattern with no such template item has `minecraft:coast_armor_trim_smithing_template`.
- **Texts:** each text in a body maps by TR769-TXT-001. These are the descriptions of an
  enchantment, a trim, a song and an instrument, and the title and the author of a painting. The
  `style` of the two decorations of a chat type maps by the same rule.
- **References:** a reference by key to a source-only key maps by TR769-CFG-005.
- **Counter:** these changes add to no counter. Only the source-only plants use
  `dry_foliage_color`. The server uses the two item fields, not the client.
- **Experiment, base capture:** with these changes, each body of the vanilla registries of 1.21.5
  is equal to the 1.21.4 body, except for the value of `biomes`.
- **Experiment, client injection, page:** the 1.21.4 client joins with a wolf variant that has an
  empty list in `biomes`.

Provenance: `black_box_confirmed` (base capture, client injection) for the bodies, `design` for
the other keys. Reason: the client needs the fields to decode the entry, and no player sees them.
Kind: wire. Confidence: high.

### TR769-CFG-004: Tags

- **Observer:** the 1.21.4 client.
- **Behavior:** as TR777-CFG-005, items "Unknown registry", "Order" and "Both states", with 1.21.5
  and 1.21.4 in place of 26.4 and 26.3. Each tag keeps its name. Each entry of a static registry
  maps by a join by key. The down hop removes an entry with a source-only key, and does not put its
  substitute in the tag.
- **Removed registries:** the tags of each registry that TR769-CFG-002 removes go with it, and add
  1 to `pruned` for each registry. The same applies to each static registry that only 1.21.5 has.
- **Source-only tags:** the down hop sends each tag that only 1.21.5 has, for example
  `minecraft:eggs`. A slot display or an id set can name it.
- **Added tag:** the down hop adds the block tag `minecraft:dead_bush_may_place_on`. Its entries
  are those of `minecraft:dry_vegetation_may_place_on`. When the update tags packet already has the
  tag or has no source tag, the hop adds nothing.
- **Other tags of 1.21.4 only:** `minecraft:default_spawns` and `minecraft:full_moon_spawns` of
  `minecraft:cat_variant` have no use on the client. The down hop does not make them.

Provenance: `black_box_confirmed` (base capture) for the tag sets, `design` for the contents.
Reason: the client predicts the place of a dead bush with the added tag. Without it, the block
appears late. Kind: wire. Confidence: medium.

### TR769-CFG-005: References by key in NBT

- **Observer:** the 1.21.4 client.
- **Scope:** each body of TR769-CFG-003, each NBT value of section 9, and each component in the
  saved form. These values name an entry by a String key.
- **Key with no namespace:** `translation-nbt.md`, TRN-NBT-007, gives the places where such a String
  is a reference. In each other place, it stays, because a String such as `bush` can be a text.
- **Behavior:** a String that is a source-only key of an item, a block, an entity type or a sound
  maps to its substitute. The hop finds a reference by its value, as TR777-CFG-006 states.
- **Sound:** a source-only sound with no substitute becomes the compound `{sound_id: <key>}`.
- **Block state:** a compound with the String `Name` and an optional compound `Properties` maps as
  one block state, by TR769-SUB-001.
- **Up hop:** each String stays as it is, because each such key of 1.21.4 is a key of 1.21.5. The
  exception is the entity type `minecraft:potion`, which becomes `minecraft:splash_potion`.
- **Shapes first:** as TR777-CFG-006, item "Shapes first". The values of `translation-nbt.md`,
  TRN-NBT-002, never change.

Provenance: `design`. Reason: the 1.21.4 client closes the session on a key that it does not have
in a body. Kind: wire. Confidence: medium.

---

## 3. Substitutes

### TR769-SUB-001: Block states

- **Observer:** the 1.21.4 client and a player.
- **Scope:** each block state id and each block id in a clientbound packet:
  - the palettes of a section (TR769-CHK-001);
  - `block_update`, `section_blocks_update`, and the block id of `block_event`;
  - the data of the `level_event` numbers 2001 and 3008;
  - the data of `add_entity` for a falling block;
  - the block state values of entity data;
  - the options of a particle with a block state;
  - each id set of blocks.
- **Behavior:** a source-only block maps to this substitute. Properties that the substitute does
  not have go away.

| 1.21.5 block | 1.21.4 block state |
|--------------|--------------------|
| `minecraft:bush` | `minecraft:fern` |
| `minecraft:firefly_bush` | `minecraft:spruce_sapling`, `stage=0` |
| `minecraft:short_dry_grass`, `minecraft:tall_dry_grass` | `minecraft:short_grass` |
| `minecraft:wildflowers` | `minecraft:pink_petals`, with the same `facing` and `flower_amount` |
| `minecraft:leaf_litter` | `minecraft:dead_bush` |
| `minecraft:cactus_flower` | `minecraft:pink_tulip` |
| `minecraft:test_block`, `minecraft:test_instance_block` | `minecraft:bedrock` |

- **Creaking heart:** the block `minecraft:creaking_heart` is in both versions. 1.21.5 has the
  property `creaking_heart_state`, and 1.21.4 has the Boolean `active` in its place. `awake` maps
  to `active=true`. `dormant` and `uprooted` map to `active=false`. `axis` and `natural` stay.
- **Other blocks:** each other block has the same properties with the same values in both versions.
- **Result for a player:** each substitute of a plant has no collision, so the player moves
  through it as in 1.21.5.

Provenance: `black_box_confirmed` (version tables) for the keys and the properties, `design` for
the substitutes. Reason: each substitute has the collision and the kind of look of the source
block. Kind: semantic. Confidence: high.

### TR769-SUB-002: Block entity types

- **Observer:** the 1.21.4 client.
- **Behavior:** the types `minecraft:test_block` and `minecraft:test_instance_block` have no
  substitute. The down hop removes such an entry from the block entities of a chunk, and adds 1 to
  `degraded`. It does not send a `block_entity_data` with such a type, and adds 1 to `dropped`.

Provenance: `black_box_confirmed` (version tables) for the keys, `design` for the removal. Reason:
the substitute block has no block entity. Kind: wire. Confidence: high.

### TR769-SUB-003: Items

- **Observer:** the 1.21.4 client and a player.
- **Behavior:** a source-only item maps to this substitute. The count and the patch stay, with the
  changes of section 8.

| 1.21.5 item | 1.21.4 item |
|-------------|-------------|
| `minecraft:bush` | `minecraft:fern` |
| `minecraft:firefly_bush` | `minecraft:spruce_sapling` |
| `minecraft:short_dry_grass`, `minecraft:tall_dry_grass` | `minecraft:short_grass` |
| `minecraft:wildflowers` | `minecraft:pink_petals` |
| `minecraft:leaf_litter` | `minecraft:dead_bush` |
| `minecraft:cactus_flower` | `minecraft:pink_tulip` |
| `minecraft:test_block`, `minecraft:test_instance_block` | `minecraft:bedrock` |
| `minecraft:blue_egg`, `minecraft:brown_egg` | `minecraft:egg` |

- **Places:** each item stack (TR769-ITEM-001), each id set of items, each slot display, the
  property sets of `update_recipes`, and each cooldown group.
- **Cooldown group:** the group of `cooldown` and of a stack maps by `translation-nbt.md`,
  TRN-NBT-006.
- **Repeated id:** when two ids of one id set or one list map to the same id, the hop keeps the
  first one only.
- **Up hop:** the up hop never makes a source-only item. The item of a creative stack stays the
  substitute.
- **Name:** the client shows the name and the model of the substitute. The hop adds no component.

Provenance: `black_box_confirmed` (version tables) for the keys, `design` for the substitutes.
Reason: an added name would stay on the stack when a creative player sends it back. Kind: semantic.
Confidence: high.

### TR769-SUB-004: Entity types

- **Observer:** the 1.21.4 client and a player.
- **Behavior:** `minecraft:splash_potion` and `minecraft:lingering_potion` map to
  `minecraft:potion`. This applies to `add_entity`, `award_stats`, each id set of entity types, a
  hover `show_entity`, and an entity in NBT.
- **Up hop:** in an id set of entity types, `minecraft:potion` maps to `minecraft:splash_potion`.
- **Look:** the item stack at the index 8 of the entity data makes the look of the potion. It has
  the same index and form in both versions, so the client draws the correct potion.
- **Experience orb:** the type exists in both versions. TR769-PLAY-007 changes its spawn.

Provenance: `black_box_confirmed` (version tables, summon sweep). Kind: wire. Confidence: high.

### TR769-SUB-005: Sound events

- **Observer:** the 1.21.4 client and a player.
- **Behavior:** a source-only sound maps to this substitute. `<e>` stays the same.

| 1.21.5 sound | 1.21.4 sound |
|--------------|--------------|
| `minecraft:entity.wolf_<v>.<e>`, `<v>` is `angry`, `big`, `cute`, `grumpy`, `puglin` or `sad` | `minecraft:entity.wolf.<e>` |
| `minecraft:block.iron.<e>` | `minecraft:block.metal.<e>` |
| `minecraft:block.leaf_litter.<e>`, `minecraft:block.cactus_flower.<e>` | `minecraft:block.grass.<e>` |
| `minecraft:block.deadbush.idle`, `minecraft:block.firefly_bush.idle`, `minecraft:block.sand.idle`, `minecraft:block.sand.wind` | the direct form with the same key and no range |

- **Places:** the holder of `sound` and `sound_entity`, the sound of `explode`, and each sound in a
  component.
- **Direct form:** the client plays no sound for a key that its resource pack does not have. A
  server resource pack can give the sound.
- **Stop sound:** `stop_sound` has an optional String key. A key of the first three rows maps to
  its substitute. Each other key stays.
- **Experiment, version tables:** each target of the first three rows is a sound of 1.21.4.

Provenance: `black_box_confirmed` (version tables) for the keys, `design` for the substitutes.
Reason: in 1.21.5, these are new sounds of blocks and mobs that had the target sound in 1.21.4.
Kind: semantic. Confidence: high.

### TR769-SUB-006: Particles

- **Observer:** the 1.21.4 client and a player.
- **Behavior:** `minecraft:tinted_leaves` maps to `minecraft:pale_oak_leaves`. The hop reads and
  removes its option, an Int colour. The option goes with the key, so it adds to no counter.
  `minecraft:firefly` maps to `minecraft:end_rod`. Neither substitute has options.
- **Places:** `level_particles`, `explode`, and the particle values of entity data.
- **Other options:** each other particle has the same options in both versions. A block state in
  them maps by TR769-SUB-001, and an item stack by section 8.

Provenance: `black_box_confirmed` (version tables) for the keys, `documentation` for the option of
`minecraft:tinted_leaves`, `design` for the substitutes. Reason: each substitute is a slow particle
with a near look. Kind: semantic. Confidence: medium.

### TR769-SUB-007: Statistics

- **Observer:** a player, through the statistics screen.
- **Behavior:** in `award_stats`, each block, item and entity type maps by this section. When two
  entries of one statistic type then have the same id, the hop sends one entry with the sum of the
  values. The sum stops at the largest VarInt value. This is the rule of TR771-SUB-005.

Provenance: `design`. Reason: the client keeps only the last of two entries with one id. Kind:
semantic. Confidence: medium.

---

## 4. Chunk data

### TR769-CHK-001: Paletted containers

- **Observer:** the 1.21.4 client.
- **Scope:** `level_chunk_with_light` and `chunks_biomes`.
- **Section:** a section of `level_chunk_with_light` has the same three parts in both versions: a
  Short count, the container of the block states and the container of the biomes. The count is the
  number of blocks that are not air. A section of `chunks_biomes` is one container of the biomes.
- **Container:** a container has a Byte `b` of bits for each entry, a palette and the data. The
  palette and the packing of the data are equal in both versions.

| Part | 1.21.5 | 1.21.4 |
|------|--------|--------|
| bits, palette | equal | equal |
| VarInt count of longs | absent | present, 0 when `b` is 0 |
| longs | the count comes from `b` and the number of entries | the count comes from the field |

- **Count of longs:** the count is 0 when `b` is 0. In each other case it is
  `ceil(N / floor(64 / b))`, where `N` is 4096 for block states and 64 for biomes.
- **Behavior:** the down hop writes the count before the longs. It maps each entry of a palette of
  block states by TR769-SUB-001. It keeps each entry of a palette of biomes.
- **Repeated entry:** two entries of a palette can map to one id. The hop keeps both, and it does
  not change the data.
- **Direct entries:** a container of block states with `b` of 9 or more has no palette, and each
  entry is a block state id. The hop maps each entry in the longs. Both versions use 15 bits.
- **Count of blocks:** the Short stays. No substitute is air, and no source block of a substitute
  is air.
- **Rest of the data:** the section data has a VarInt size. The hop reads the number of sections
  from the height of the dimension. It removes the bytes after the last section, and writes the new
  size.
- **Experiment, base capture:** `wire.py` reads each section of both releases with these forms, in
  each of the three vanilla dimensions. In 1.21.5, zero bytes can follow the last section.

Provenance: `black_box_confirmed` (base capture, packet sweeps). Kind: wire. Confidence: high.

### TR769-CHK-002: Heightmaps

- **Observer:** the 1.21.4 client.
- **Form:** 1.21.5 has a list of a VarInt type and a list of Longs. 1.21.4 has one network NBT
  compound. Each key is the name of a type, and each value is a Long Array.
- **Behavior:** the down hop writes the type 1 as `WORLD_SURFACE` and the type 4 as
  `MOTION_BLOCKING`. It removes each other type, and adds to no counter. The Longs stay as they
  are.
- **Experiment, base capture:** the 1.21.5 server sends the types 1, 4 and 5. The 1.21.4 server
  sends only the two keys above. The Longs of the same chunk are equal.

Provenance: `black_box_confirmed` (base capture) for the forms, `documentation` for the names of
the types. Kind: wire. Confidence: high.

### TR769-CHK-003: Block entities and light

- **Observer:** the 1.21.4 client.
- **Behavior:** the list of block entities has the same layout: a Byte place, a Short height, a
  VarInt type and one NBT. The type maps by TR769-GEN-002, and the NBT by TR769-NBT-001.
- **Light:** the light data of `level_chunk_with_light` and `light_update` is equal.

Provenance: `black_box_confirmed` (base capture, packet sweeps). Kind: wire. Confidence: high.

---

## 5. PLAY, clientbound

### TR769-PLAY-001: Packets with the same body

- **Observer:** the 1.21.4 client.
- **Behavior:** these 82 packets keep each byte of their body:

  `animate`, `block_changed_ack`, `block_destruction`, `bundle_delimiter`, `change_difficulty`,
  `chunk_batch_finished`, `chunk_batch_start`, `clear_titles`, `container_close`,
  `container_set_data`, `cookie_request`, `custom_chat_completions`, `custom_payload`,
  `custom_report_details`, `damage_event`, `debug_sample`, `delete_chat`, `entity_event`,
  `entity_position_sync`, `forget_level_chunk`, `game_event`, `horse_screen_open`,
  `hurt_animation`, `initialize_border`, `keep_alive`, `light_update`, `login`,
  `move_entity_pos`, `move_entity_pos_rot`, `move_entity_rot`, `move_minecart_along_track`,
  `move_vehicle`, `open_book`, `open_sign_editor`, `ping`, `player_abilities`,
  `player_combat_end`, `player_combat_enter`, `player_info_remove`, `player_look_at`,
  `player_position`, `player_rotation`, `pong_response`, `projectile_power`,
  `recipe_book_remove`, `recipe_book_settings`, `remove_entities`, `remove_mob_effect`,
  `reset_score`, `resource_pack_pop`, `respawn`, `rotate_head`, `select_advancements_tab`,
  `set_border_center`, `set_border_lerp_size`, `set_border_size`, `set_border_warning_delay`,
  `set_border_warning_distance`, `set_camera`, `set_chunk_cache_center`,
  `set_chunk_cache_radius`, `set_default_spawn_position`, `set_display_objective`,
  `set_entity_link`, `set_entity_motion`, `set_experience`, `set_health`, `set_held_slot`,
  `set_passengers`, `set_simulation_distance`, `set_time`, `set_titles_animation`,
  `start_configuration`, `store_cookie`, `tag_query`, `take_item_entity`, `teleport_entity`,
  `ticking_state`, `ticking_step`, `transfer`, `update_attributes`, `update_mob_effect`

- **Behavior:** these packets have the same layout, and only the values in them map.

| Packets | Rule of the values |
|---------|--------------------|
| `block_update`, `section_blocks_update`, `block_event`, `level_event` | TR769-SUB-001 |
| `add_entity` | TR769-SUB-001, TR769-SUB-004, TR769-PLAY-007 |
| `award_stats` | TR769-SUB-007 |
| `block_entity_data` | TR769-SUB-002, TR769-NBT-001 |
| `sound`, `sound_entity`, `stop_sound` | TR769-SUB-005 |
| `level_particles`, `explode` | TR769-SUB-005, TR769-SUB-006 |
| `cooldown` | TR769-SUB-003; `translation-nbt.md`, TRN-NBT-006 |
| `container_set_content`, `container_set_slot`, `set_cursor_item`, `set_player_inventory`, `merchant_offers` | section 8 |
| `boss_event`, `command_suggestions`, `disconnect`, `disguised_chat`, `map_item_data`, `open_screen`, `player_combat_kill`, `player_info_update`, `resource_pack_push`, `server_data`, `server_links`, `set_action_bar_text`, `set_objective`, `set_score`, `set_subtitle_text`, `set_title_text`, `system_chat`, `tab_list` | TR769-TXT-001 |
| `commands` | TR769-CMD-001 |
| `update_tags` | TR769-CFG-004 |

- **Changed layout:** `level_chunk_with_light`, `chunks_biomes`, `set_player_team`, `player_chat`,
  `update_advancements`, `update_recipes`, `recipe_book_add`, `place_ghost_recipe`,
  `set_equipment`, `set_entity_data`, and the two packets of TR769-GEN-001. Sections 4 to 6 give
  their rules.
- **CONFIGURATION:** `registry_data`, `update_tags`, `disconnect`, `resource_pack_push` and
  `server_links` map as the rows above and section 2 state. Each other packet keeps each byte.
- **Tag query:** `tag_query` has the NBT of the server as it is. The client makes a command from
  it, and the 1.21.5 server reads that command.
- **Experiment, base capture and packet sweeps:** `wire.py` reads each packet of both releases to
  its last byte with one layout. Section 14 lists the packets that no run makes.

Provenance: `black_box_confirmed` (base capture, packet sweeps) for the packets that a run makes,
`documentation` for the packets of section 14. Kind: wire. Confidence: high.

### TR769-PLAY-002: Teams

- **Observer:** the 1.21.4 client.
- **Layout:** `set_player_team` has a String name and a Byte method. The methods 0 (add) and 2
  (change) then have, in this order: display name, Byte flags, name tag visibility, collision rule,
  VarInt colour, prefix and suffix. The methods 0, 3 and 4 then have the list of members.
- **Change:** the visibility and the rule are each a VarInt in 1.21.5 and a String in 1.21.4.

| VarInt | Name tag visibility | Collision rule |
|--------|---------------------|----------------|
| 0 | `always` | `always` |
| 1 | `never` | `never` |
| 2 | `hideForOtherTeams` | `pushOtherTeams` |
| 3 | `hideForOwnTeam` | `pushOwnTeam` |

- **Texts:** the display name, the prefix and the suffix map by TR769-TXT-001.

Provenance: `black_box_confirmed` (packet sweeps) for the layout and for two numbers of each
column, `documentation` for the other numbers. Kind: wire. Confidence: high.

### TR769-PLAY-003: Player chat

- **Observer:** the 1.21.4 client.
- **Behavior:** in 1.21.5, `player_chat` starts with a VarInt global index. The down hop removes
  it. The rest of the packet has the same layout. The hop adds to no counter, because 1.21.4 has no
  check of this index.

Provenance: `black_box_confirmed` (packet sweeps). Kind: wire. Confidence: high.

### TR769-PLAY-004: Advancements

- **Observer:** the 1.21.4 client and a player.
- **Behavior:** in 1.21.5, `update_advancements` ends with a Boolean. The down hop removes it. The
  rest of the packet has the same layout. The icon of a display maps by section 8, and its title
  and description by TR769-TXT-001.
- **Result:** when the Boolean is `false`, the 1.21.5 client shows no message for a new
  advancement. The 1.21.4 client shows the message. The hop adds 1 to `degraded`.

Provenance: `black_box_confirmed` (base capture) for the layout, `documentation` for the meaning.
Kind: wire. Confidence: medium.

### TR769-PLAY-005: Slot displays and recipes

- **Observer:** the 1.21.4 client and a player.
- **Scope:** `update_recipes`, `recipe_book_add` and `place_ghost_recipe`.
- **Types:** the types of slot displays and recipe displays have the same ids in both versions.
  Only the display `minecraft:smithing_trim` has another layout.

| Version | Fields of `minecraft:smithing_trim` |
|---------|-------------------------------------|
| 1.21.5 | slot display of the base, slot display of the material, holder of the trim pattern |
| 1.21.4 | slot display of the base, slot display of the material, slot display of the pattern |

- **Recipe of a smithing table:** a recipe display of the type `minecraft:smithing` has the slot
  displays template, base, addition, result and station, in this order. When its result is or
  contains a `minecraft:smithing_trim`, the down hop writes the template display as the slot
  display of the pattern. The template display maps first.
- **Other place:** in each other place, the slot display of the pattern is `minecraft:empty`, which
  has no fields. The hop adds 1 to `degraded`.
- **Direct pattern:** the hop reads the direct form of the holder (TR769-ITEM-003) and removes it.
- **Items:** each item id, item stack and id set of these packets maps by TR769-SUB-003 and
  section 8.
- **Experiment, base capture:** in 1.21.4, the pattern of each vanilla smithing recipe is equal to
  the template of the same recipe.

Provenance: `black_box_confirmed` (base capture) for the layouts, `design` for the map. Reason: the
template of a trim recipe gives its pattern, so the hop needs no registry. Kind: wire.
Confidence: high.

### TR769-PLAY-006: Status of a test

- **Observer:** the 1.21.4 client.
- **Behavior:** the down hop does not send `test_instance_block_status`. It adds 1 to `dropped`.
  The client has no screen for a test.

Provenance: `black_box_confirmed` (version tables) for the table, `design` for the drop. Kind:
wire. Confidence: high.

### TR769-PLAY-007: Experience orbs

- **Observer:** the 1.21.4 client and a player.
- **1.21.5:** an orb comes as `add_entity` with the type `minecraft:experience_orb`. Its experience
  value is the index 8 of its entity data, with the serializer VarInt.
- **1.21.4:** an orb comes as `add_experience_orb`: VarInt entity id, Double x, y and z, and a
  Short value. Its entity data has no index 8. `add_entity` never has this type.
- **Behavior:** the writer copy holds the `add_entity` of an orb until its next input packet of one
  of these types: `add_entity`, `remove_entities`, `set_entity_data`, `set_entity_motion`,
  `set_equipment` or `bundle_delimiter`. A `respawn`, a `login` and the end of the session discard
  the orb.
  1. When the next packet is `set_entity_data` of the same id with the index 8, the value of the
     orb is that value. The hop limits it to the range 1 to 32767.
  2. In each other case, the value is 1.
  3. The hop sends `add_experience_orb` with the id and the place of the `add_entity`.
  4. Then it sends the `set_entity_data` without the index 8. It does not send that packet when no
     value stays.
- **Velocity:** a `set_entity_motion` follows from the server, and it stays. The hop does not use
  the velocity of the `add_entity`.
- **Later value:** the hop removes the index 8 of each later `set_entity_data` of an orb, and adds
  1 to `degraded`. The orb keeps its size.
- **Counter:** each orb adds 1 to `emulated`.
- **Experiment, summon values:** the 1.21.5 server sends `add_entity`, `set_entity_data` with the
  index 8, and `set_entity_motion` for one orb, with no other packet between them. The values 1, 7,
  37 and 32767 are equal to the Short of 1.21.4.
- **Experiment, client injection, type:** the 1.21.4 client accepts `add_experience_orb` with this
  layout.

Provenance: `black_box_confirmed` (summon values, client injection) for the forms, `design` for the
hold. Reason: the value controls the size of the orb, and it comes only in the next packet. Kind:
wire. Confidence: high.

---

## 6. Entities

### TR769-ENT-001: Entity type of an entity id

- **Observer:** the 1.21.4 client and a user of the library.
- **Behavior:** as TR772-ENT-006, items "Copy", "Player of the session", "New spawn", "End of the
  level" and "Limit". The kept type is the 1.21.5 type. The other values of the writer copy for an
  id (TR769-GEN-006) go away with its type.
- **No kept type:** for `set_entity_data` of an id with no kept type, two cases apply.
  - Each index is below 8: the hop sends the packet. No rule changes such an index by the type.
  - The packet has an index of 8 or more: the hop does not send it, and adds 1 to `dropped`.
- **Orb over the limit:** the hop holds and changes an orb also when it keeps no type for it.

Provenance: `design`. Reason: an owner decision sets the limit. The first index that this hop
changes is 8. Kind: semantic. Confidence: medium.

### TR769-ENT-002: Serializers of entity data

- **Observer:** the 1.21.4 client.
- **Layout:** each value of `set_entity_data` is a Byte index, a VarInt serializer and the value.
  The Byte 0xFF ends the list. This is equal in both versions.
- **Serializers 0 to 22:** these have the same ids and the same layouts. In order, they are: byte,
  VarInt, VarLong, float, String, text, optional text, item stack, Boolean, rotations, position,
  optional position, direction, optional UUID, block state, optional block state, compound,
  particle, particles, villager data, optional VarInt, pose and cat variant.
- **Other serializers:** the ids differ.

| Serializer | 1.21.5 | 1.21.4 |
|------------|--------|--------|
| cow variant | 23 | none |
| wolf variant | 24, VarInt id | 23, holder |
| wolf sound variant | 25 | none |
| frog variant | 26 | 24 |
| pig variant | 27 | none |
| chicken variant | 28 | none |
| optional global position | 29 | 25 |
| painting variant | 30 | 26 |
| sniffer state | 31 | 27 |
| armadillo state | 32 | 28 |
| vector of 3 floats | 33 | 29 |
| quaternion | 34 | 30 |

- **Values:** item stacks map by section 8, texts by TR769-TXT-001, block states by TR769-SUB-001,
  and particles by TR769-SUB-006.
- **Empty list:** the hop sends a `set_entity_data` also when no value stays.

Provenance: `black_box_confirmed` (summon sweep, summon values) for the serializers that a run
makes, `documentation` for the rest. Kind: wire. Confidence: high.

### TR769-ENT-003: Changed indices of entity data

- **Observer:** the 1.21.4 client and a player.
- **Behavior:** the down hop changes the values of these entity types. Each index that the table
  does not name stays.

| Entity type | 1.21.5 | 1.21.4 |
|-------------|--------|--------|
| `minecraft:pig` | 17: boost time, VarInt | 18: the same value. 17 is the saddle (TR769-ENT-006). |
| `minecraft:pig` | 18: pig variant | removed |
| `minecraft:cow` | 17: cow variant | removed |
| `minecraft:chicken` | 17: chicken variant | removed |
| `minecraft:mooshroom` | 17: VarInt, 0 or 1 | 17: String, `red` or `brown` |
| `minecraft:cat` | 19: cat variant | 19: by TR769-ENT-004 |
| `minecraft:frog` | 17: frog variant | 17: by TR769-ENT-004 |
| `minecraft:wolf` | 22: wolf variant, VarInt `n` | 22: holder, VarInt `n + 1` |
| `minecraft:wolf` | 23: wolf sound variant | removed |
| `minecraft:dolphin` | 17: Boolean, has a fish | 18: the same value |
| `minecraft:dolphin` | 18: VarInt, moisture | 19: the same value |
| `minecraft:turtle` | 17: Boolean, has an egg | 18: the same value |
| `minecraft:turtle` | 18: Boolean, lays an egg | 19: the same value |
| `minecraft:experience_orb` | 8: VarInt, value | removed (TR769-PLAY-007) |
| each minecart | 11 and more | by TR769-ENT-005 |

- **Unused indices:** 1.21.4 has a treasure position at 17 of a dolphin. A turtle has a home
  position at 17, a travel position at 20, and the Booleans 21 and 22. The hop never sends them.
  The client then uses its default values, and it shows no difference.
- **Counter:** each removed variant value adds 1 to `degraded`. The animal has the look of 1.21.4.
- **Experiment, summon sweep:** each other entity type of both versions has the same indices, the
  same serializers and the same values.

Provenance: `black_box_confirmed` (summon sweep, summon values). Kind: wire. Confidence: high.

### TR769-ENT-004: Variants of cats and frogs

- **Observer:** a player.
- **Difference:** the value is a VarInt id in both versions. In 1.21.5, it is an id of the registry
  that the server sent in this session. In 1.21.4, it is an id of the static registry.
- **Behavior:** the writer copy finds the key of the id in the key list of TR769-GEN-006. It then
  writes the 1.21.4 id of that key.
- **Vanilla order:** the 1.21.5 server sends the cats as `all_black`, `black`, `british_shorthair`,
  `calico`, `jellie`, `persian`, `ragdoll`, `red`, `siamese`, `tabby`, `white`. It sends the frogs
  as `cold`, `temperate`, `warm`. `registries.json` of 1.21.4 gives the other order.
- **Unknown key:** a key that 1.21.4 does not have becomes `minecraft:black` for a cat and
  `minecraft:temperate` for a frog. The hop adds 1 to `degraded`.
- **No value:** when the packet has no variant, the hop adds none.
- **Experiment, variants run:** both servers send no value for a black cat, a temperate frog and a
  pale wolf. These are the default variants of both versions.

Provenance: `black_box_confirmed` (variants run, base capture, version tables) for the ids and the
defaults, `design` for the unknown key. Kind: wire. Confidence: high.

### TR769-ENT-005: Block in a minecart

- **Observer:** the 1.21.4 client and a player.
- **Scope:** the types `minecraft:minecart`, `minecraft:chest_minecart`,
  `minecraft:furnace_minecart`, `minecraft:tnt_minecart`, `minecraft:hopper_minecart`,
  `minecraft:command_block_minecart` and `minecraft:spawner_minecart`.

| Value | 1.21.5 | 1.21.4 |
|-------|--------|--------|
| block | 11: optional block state, VarInt, 0 is absent | 11: VarInt block state (serializer 1) |
| offset | 12: VarInt | 12: VarInt |
| own block is on | none | 13: Boolean |
| values of a furnace or a command block minecart | from 13 | from 14 |

- **Block present:** the down hop writes the mapped block state at 11, the offset at 12 and `true`
  at
  13. The offset is the value 12 of the packet, else the last offset that the writer copy keeps,
      else the default offset of the type.
- **Block absent:** the down hop writes `false` at 13, and no value at 11.
- **Default offset:** 8 for a chest minecart, 1 for a hopper minecart, and 6 for each other
  minecart.
- **Only the offset:** when the packet has 12 and not 11, the hop keeps the offset and writes 12.
- **Later indices:** each index of 13 or more becomes 1 more.

Provenance: `black_box_confirmed` (summon values) for the forms, `documentation` for the default
offsets, `design` for the offset at 12. Reason: with 13 on, the 1.21.4 client uses its value 12,
and that value is not the default of the type. Kind: wire. Confidence: medium.

### TR769-ENT-006: Equipment and saddles

- **Observer:** a player.
- **1.21.5:** `set_equipment` has the slot 7, the saddle. The entity data has no saddle.
- **1.21.4:** `set_equipment` has only the slots 0 to 6. The entity data has the saddle:

| Entity type | Value in 1.21.4 |
|-------------|-----------------|
| `minecraft:pig` | 17: Boolean |
| `minecraft:strider` | 19: Boolean |
| the horse family | 17: Byte of flags, bit 0x04 |

- **Layout:** in both versions, an entry is a Byte slot and an item stack. The bit 0x80 of the slot
  tells that one more entry follows.
- **Behavior:** the down hop removes the entry of the slot 7, and corrects the bit 0x80.
  1. For a saddle mob, it sends a `set_entity_data` after the packet, with the saddle of this mob.
     The saddle is on when the stack is not empty.
  2. For the horse family, the value is the last flags of the mob, with the bit 0x04 set or clear.
     The last flags are 0 before the first value.
  3. For each other mob, or for an id with no kept type, it sends nothing for the saddle.
- **No entry stays:** the hop does not send the `set_equipment`. The case adds 1 to `emulated` for
  a saddle mob, and 1 to `dropped` for another mob.
- **Losses in the stack of the slot 7:** they add to no counter, because the stack goes away.
- **Flags from the server:** for the horse family, the writer copy keeps each Byte at the index 17.
  It sends the Byte with the bit 0x04 of the last saddle of the mob.
- **Other entries:** the item stacks map by section 8.
- **Experiment, summon values:** each saddle mob with a saddle has the slot 7 in 1.21.5 and the
  value of the table in 1.21.4. In 1.21.5, the bit 0x04 is not set.

Provenance: `black_box_confirmed` (summon values) for the forms, `design` for the change. Reason: a
player sees and uses the saddle only by this value. Kind: wire. Confidence: high.

---

## 7. Texts

### TR769-TXT-001: Events of a text

- **Observer:** the 1.21.4 client and a player.
- **Scope:** each text and each style of a packet, at each depth. TR775-SUB-016 lists the places.
  1.21.5 has no dialog, no sign text component and no display of an attribute modifier. An NBT
  value with a JSON text follows TR769-TXT-002.
- **Forms:** the names and the fields of the two events differ. Each other field of a text and of a
  style is equal.

| 1.21.5 | 1.21.4 |
|--------|--------|
| `click_event: {action, …}` | `clickEvent: {action, value}` |
| `open_url` with the String `url` | `value` is the same String |
| `run_command`, `suggest_command` with the String `command` | `value` is the String |
| `change_page` with the Int `page` | `value` is a String with the decimal number |
| `copy_to_clipboard` with the String `value` | `value` is the same String |
| `hover_event: {action, …}` | `hoverEvent: {action, contents}` |
| `show_text` with the text `value` | `contents` is the text |
| `show_item` with `id`, `count` and `components` | `contents` is a compound with the same three fields |
| `show_entity` with the type `id`, the `uuid` and the text `name` | `contents` is a compound with `type`, `id` (the UUID) and `name` |

- **Command:** when the command of a `run_command` does not start with `/`, the down hop adds `/`
  before it. 1.21.4 needs it.
- **UUID:** the UUID keeps its form, an Int Array or a String.
- **Optional fields:** an absent `count`, `components` or `name` stays absent.
- **Item:** the `id` maps by TR769-SUB-003, and `components` by TR769-ITEM-006.
- **Entity:** the type maps by TR769-SUB-004.
- **Unknown action:** the down hop removes an event with another action, and adds 1 to `degraded`.
- **Up hop:** the up hop applies the inverse map to each text in a creative stack. A `change_page`
  with a String that is not a positive number has the page 1. An unknown action goes away, and adds
  1 to `pruned`.
- **Up hop, values that 1.21.5 refuses:** an `open_url` goes away when its String is not a URI
  with the scheme `http` or `https`. The case of the scheme has no effect. A `run_command` or a
  `suggest_command` goes away when its String has a character that a chat message cannot have.
  Each removed event adds 1 to `pruned`.
- **Experiment, value capture:** each server sends each event with the names of the table.
- **Experiment, client injection, page:** the 1.21.4 client shows a text with `change_page` and a
  String. It closes the session on the same text with an Int.
- **Experiment, client injection, type:** the client ignores the 1.21.5 names of the two events. It
  closes the session on a `show_item` with a component type that it does not have.

Provenance: `black_box_confirmed` (value capture, client injection) for the forms, `documentation`
for the `/` of a command and the schemes of a URL. Kind: wire. Confidence: high.

### TR769-TXT-002: Texts in a String

- **Observer:** the 1.21.4 client.
- **Difference:** in the places below, 1.21.5 has a text in NBT and 1.21.4 has a JSON text:
  - the texts of a block entity (TR769-NBT-001) and of an entity in NBT (TR769-NBT-002);
  - the texts of a component in the saved form (TR769-ITEM-006).
- **Behavior:** the down hop maps the text by TR769-TXT-001, removes each `hoverEvent` in it, and
  writes it as JSON:
  1. An NBT String becomes a JSON string.
  2. A compound becomes an object, and a list becomes an array.
  3. A Byte becomes `true` or `false`. A text in NBT has a Byte only for a Boolean.
  4. Each other number becomes a JSON number. An Int Array becomes an array of numbers.
  5. A compound that has only the empty key is the value of that key.
- **Hover:** no client shows the hover of these texts, so the removal adds to no counter.
- **Up hop:** the up hop reads the JSON, removes each `hoverEvent`, and applies the inverse map.
  `true` and `false` become the Bytes 1 and 0. A field with the value `null` is absent. A String that is not a JSON text becomes a text with
  the String as its content, and adds 1 to `pruned`.
- **Experiment, value capture:** the 1.21.4 server sends a JSON text at each of these places. The
  1.21.5 server sends the text as NBT.

Provenance: `black_box_confirmed` (value capture) for the forms, `design` for the hover. Reason: a
hover in a String would need one more form of an item stack. Kind: wire. Confidence: high.

---

## 8. Item stacks

### TR769-ITEM-001: Form of an item stack

- **Observer:** the 1.21.4 client.
- **Layout:** a stack is a VarInt count. A count of 0 is the empty stack. In each other case, these
  follow: VarInt item, VarInt number of added components, VarInt number of removed components, the
  added components and the removed types. An added component is a VarInt type and the value. This
  is equal in both versions for each clientbound packet.
- **Packets with a stack:** `container_set_content`, `container_set_slot`, `set_cursor_item`,
  `set_player_inventory`, `set_equipment` and `merchant_offers`.
- **Other places:** an item stack value of entity data, the icon of an advancement, the slot
  display `minecraft:item_stack`, the item particle, and a component with a stack.
- **Cost of a merchant:** a cost is a VarInt item, a VarInt count, and a list of exact components:
  a VarInt type and the value. The rules of this section apply to the list as to added components.
- **Behavior:** the down hop maps the item (TR769-SUB-003), then the tooltip (TR769-ITEM-004), then
  each component (TR769-ITEM-002, TR769-ITEM-003, TR769-ITEM-005). The type ids map by a join by
  key.
- **Removal entry:** a removal entry of a type that 1.21.4 does not have goes away. It adds 1 to
  `degraded` when the item has a default of that type in 1.21.5 (`translation-777.md`, TR777-GEN-004,
  item "Same meaning"). `item_defaults.json` of 1.21.5 gives the defaults.
  - A removal entry of `break_sound` always adds 1, because each item of 1.21.5 has this default.
  - A removal entry of `blocks_attacks` adds 1 on a shield, and nothing on a stone.
  - A removal entry of `tooltip_display` adds nothing, because the default is empty.

Provenance: `black_box_confirmed` (component sweep, `item_defaults.json`) for the form and the
defaults, `design` for the count. Reason: the client of 1.21.4 has the behaviour of some defaults
built in. It plays a break sound and blocks with a shield, also when the server removed the type.
Kind: wire. Confidence: high.

### TR769-ITEM-002: Components with the same form

- **Observer:** the 1.21.4 client.
- **Behavior:** these 53 component types of 1.21.4 have the same network form as in 1.21.5:
  `custom_data`, `max_stack_size`, `max_damage`, `damage`, `custom_name`, `item_name`,
  `item_model`, `lore`, `rarity`, `custom_model_data`, `repair_cost`, `creative_slot_lock`,
  `enchantment_glint_override`, `intangible_projectile`, `food`, `consumable`, `use_remainder`,
  `use_cooldown`, `damage_resistant`, `enchantable`, `repairable`, `glider`, `tooltip_style`,
  `death_protection`, `map_color`, `map_id`, `map_decorations`, `map_post_processing`,
  `charged_projectiles`, `bundle_contents`, `potion_contents`, `suspicious_stew_effects`,
  `writable_book_content`, `written_book_content`, `debug_stick_state`, `entity_data`,
  `bucket_entity_data`, `block_entity_data`, `ominous_bottle_amplifier`, `recipes`,
  `lodestone_tracker`, `firework_explosion`, `fireworks`, `profile`, `note_block_sound`,
  `banner_patterns`, `base_color`, `pot_decorations`, `container`, `block_state`, `bees`, `lock`
  and `container_loot`.
- **Values that map:** in these types, a value in the component maps. Each other type keeps each
  byte.

| Type | Value |
|------|-------|
| `custom_name`, `item_name`, `lore`, `written_book_content` | each text, by TR769-TXT-001 |
| `use_remainder`, `charged_projectiles`, `bundle_contents`, `container` | each stack, by this section |
| `consumable`, `death_protection` | the holder of each sound, by TR769-SUB-005 |
| `repairable`, `pot_decorations` | each item id, by TR769-SUB-003 |
| `use_cooldown` | the group, by `translation-nbt.md`, TRN-NBT-006 |
| `debug_stick_state` | by `translation-nbt.md`, TRN-NBT-005. The one rename of this hop: for `minecraft:creaking_heart`, the property `creaking_heart_state` becomes `active`. |
| `block_state` | the entry `creaking_heart_state` becomes `active`: `awake` gives `true`, and each other value gives `false` |
| `lock` | an item predicate in NBT, by TR769-ITEM-008 |

- **NBT of an entity or a block:** the components `entity_data`, `bucket_entity_data`,
  `block_entity_data`, `bees`, `container_loot` and `custom_data` stay as they are, in both
  directions. The client only sends them back to the 1.21.5 server.
- **Up hop:** the inverse maps apply. `active` becomes `creaking_heart_state`: `true` gives
  `awake`, and `false` gives `uprooted`.
- **Experiment, component sweep:** `wire.py` reads each of these types with one layout in both
  releases, except `creative_slot_lock` and `map_post_processing`.

Provenance: `black_box_confirmed` (component sweep), `documentation` for `creative_slot_lock` (no
value) and `map_post_processing` (VarInt), `design` for the NBT that stays. Reason: a change of the
NBT would lose data when a creative player sends the stack back. Kind: wire. Confidence: high.

### TR769-ITEM-003: Components with a changed form

- **Observer:** the 1.21.4 client.
- **Behavior:** these 12 types are in both versions, with these network forms. `show` is a Boolean
  at the end of the value. TR769-ITEM-004 gives its value.

| Type | 1.21.5 | 1.21.4 |
|------|--------|--------|
| `unbreakable` | no value | `show` |
| `enchantments`, `stored_enchantments` | list of (VarInt enchantment, VarInt level) | the same list, `show` |
| `can_place_on`, `can_break` | list of block predicates | list of block predicates, `show` |
| `attribute_modifiers` | list of (VarInt attribute, String id, Double amount, VarInt operation, VarInt slot group) | the same list, `show` |
| `dyed_color` | Int colour | Int colour, `show` |
| `trim` | holder of the material, holder of the pattern | the same two holders, `show` |
| `jukebox_playable` | Boolean `h`, then a holder of the song when `h` is true, else a String key | the same, `show` |
| `tool` | list of (id set of blocks, optional Float speed, optional Boolean drops), Float default speed, VarInt damage for each block, Boolean `c` | the same fields without `c` |
| `equippable` | VarInt slot, sound holder, optional String asset, optional String overlay, optional id set of entity types, Boolean dispensable, Boolean swappable, Boolean damage on hurt, Boolean `e` | the same fields without `e` |
| `instrument` | Boolean `h`, then a holder of the instrument when `h` is true, else a String key | a holder of the instrument |

- **Block predicate:** the fields are an optional id set of blocks, an optional list of properties
  and an optional NBT compound. A property is a String name and a Boolean. When the Boolean is
  true, a String value follows. When it is false, an optional String minimum and an optional String
  maximum follow. 1.21.5 then has two lists that 1.21.4 does not have:
  - the exact components, a list of (VarInt type, value);
  - the component tests, a list of (VarInt test type, NBT).
- **Change of a predicate:** the down hop removes each entry of the two lists, and adds 1 to
  `degraded` for each. The property `creaking_heart_state` with an exact value becomes `active`, as
  in TR769-ITEM-002.
- **Slot group:** the slot group 10, the saddle, is only in 1.21.5. It becomes 9, the body, and
  adds 1 to `degraded`.
- **Direct trim material:** 1.21.5 has a String asset, a list of (String armor asset, String
  suffix) and the text of the description. 1.21.4 has a VarInt item, the ingredient, after the
  asset. The ingredient comes from the path of the asset, by the table of TR769-CFG-003.
- **Direct trim pattern:** 1.21.5 has a String asset, the text of the description and a Boolean
  decal. 1.21.4 has a VarInt item, the template, after the asset. The template comes from the path
  of the asset, by TR769-CFG-003.
- **Tool:** the hop removes `c`, the Boolean "can break blocks in creative mode". It adds to no
  counter, because 1.21.4 decides this by the item.
- **Equippable:** the hop removes `e`, the Boolean "equip on interaction". It adds to no counter,
  because the server does the interaction. The slot 7, the saddle, has no form in 1.21.4. The hop
  removes the component, and adds 1 to `degraded`.
- **Instrument:** the hop removes `h`. It finds a String key in the key list of TR769-GEN-006, and
  writes the holder with the id. When the list does not have the key, it removes the component and
  adds 1 to `degraded`. The direct form is equal: a sound holder, Float duration, Float range and a
  text.
- **Values:** sounds, items, entity types and texts in these values map by sections 3 and 7.
- **Up hop:** the up hop applies the inverse forms. It writes `c` as `true`, `e` as `false` and `h`
  as `true`. It writes the two lists of a predicate as empty, and removes the ingredient and the
  template.
- **Experiment, component sweep:** `wire.py` reads each type to the last byte of the stack with
  these forms.

Provenance: `black_box_confirmed` (component sweep) for the forms, `documentation` for the direct
forms of a trim and an instrument, `design` for the values that the hop fills. Kind: wire.
Confidence: high.

### TR769-ITEM-004: Tooltip of a stack

- **Observer:** a player.
- **1.21.5:** `tooltip_display` has a Boolean "hide the tooltip" and a list of VarInt component
  types. The tooltip does not show the lines of these hidden types.
- **1.21.4:** `hide_tooltip` hides the tooltip. `hide_additional_tooltip` hides the lines of the
  types of set A. Both have no value. The Boolean `show` of TR769-ITEM-003 hides one flagged type.
- **Flagged types:** `unbreakable`, `enchantments`, `stored_enchantments`, `can_place_on`,
  `can_break`, `attribute_modifiers`, `dyed_color`, `trim` and `jukebox_playable`.
- **Set A:** `banner_patterns`, `bees`, `block_entity_data`, `block_state`, `bundle_contents`,
  `charged_projectiles`, `container`, `container_loot`, `firework_explosion`, `fireworks`,
  `instrument`, `map_id`, `painting/variant`, `pot_decorations`, `potion_contents`,
  `tropical_fish/pattern` and `written_book_content`.
- **Down hop:** for a stack with an added `tooltip_display`, the hop removes that component, and
  makes these changes:
  1. When the Boolean is true, it adds `hide_tooltip`.
  2. When the hidden list has a type of set A, it adds `hide_additional_tooltip` one time.
  3. For each flagged type in the list, it writes `show` as `false`.
  4. A flagged type in the list can be absent from the patch, as a value and as a removal entry.
     When the 1.21.4 item then has a default value that is not empty, the hop adds this value with
     `show` as `false`. `item_defaults.json` of 1.21.4 gives the value.
  5. Each other type in the list that 1.21.4 has adds 1 to `degraded`. Its line stays.
- **Not hidden:** in each other case, `show` is `true`.
- **Example:** a 1.21.5 sword that hides `attribute_modifiers` gets the default modifiers of the
  1.21.4 sword, with `show` as `false`.
- **Up hop:** the up hop removes the two types and each `show`. It adds one `tooltip_display` when
  one of these is true:
  - The stack has `hide_tooltip`. Then the Boolean is `true`.
  - The stack has `hide_additional_tooltip`. Then the list has each type of set A.
  - A flagged type has `show` as `false`. Then the list has this type.
- **Up hop, removal entry:** a removal entry of one of the two types goes away. No item has such a
  default, so it adds to no counter.
- **Experiment, component sweep:** each server sends these forms for each type of the lists.

Provenance: `black_box_confirmed` (component sweep, version tables) for the forms and the defaults,
`documentation` for set A, `design` for the map. Reason: servers often hide the modifiers of a
tool, and a player sees at once when the hop loses this. Kind: semantic. Confidence: medium.

### TR769-ITEM-005: Component types of 1.21.5 only

- **Observer:** the 1.21.4 client and a player.
- **Behavior:** 1.21.4 has no form for these 31 types. The down hop reads the value with the form
  below and removes the component. An added value adds 1 to `degraded`. A removal entry counts by
  TR769-ITEM-001. `tooltip_display` follows TR769-ITEM-004, and adds nothing here.

| Type | Network form in 1.21.5 |
|------|------------------------|
| `tooltip_display` | Boolean, list of VarInt types |
| `weapon` | VarInt damage for each attack, Float seconds |
| `blocks_attacks` | Float delay, Float cooldown scale, list of (Float angle, optional id set of damage types, Float base, Float factor), Float threshold, Float base, Float factor, optional String tag, optional sound holder, optional sound holder |
| `potion_duration_scale` | Float |
| `provides_trim_material` | Boolean `h`, then a holder of the material when `h` is true, else a String key |
| `provides_banner_patterns` | String tag |
| `break_sound` | sound holder |
| `chicken/variant` | Boolean `h`, then a VarInt id when `h` is true, else a String key |
| `painting/variant` | holder of the painting variant |
| `villager/variant`, `wolf/variant`, `wolf/sound_variant`, `wolf/collar`, `fox/variant`, `salmon/size`, `parrot/variant`, `tropical_fish/pattern`, `tropical_fish/base_color`, `tropical_fish/pattern_color`, `mooshroom/variant`, `rabbit/variant`, `pig/variant`, `cow/variant`, `frog/variant`, `horse/variant`, `llama/variant`, `axolotl/variant`, `cat/variant`, `cat/collar`, `sheep/color`, `shulker/color` | VarInt |

- **Up hop:** a stack of 1.21.4 has none of these types. The up hop adds only `tooltip_display`.
- **Result for a player:** the item keeps its look. The client does not predict a block with a
  sword or the time that a weapon disables a shield.

Provenance: `black_box_confirmed` (component sweep, version tables) for the forms and the keys,
`design` for the removal. Kind: wire. Confidence: high.

### TR769-ITEM-006: Components in the saved form

- **Observer:** the 1.21.4 client and a player.
- **Scope:** each compound `components` in NBT. It is in a hover `show_item`, in an item stack of
  section 9 and in the item predicate `lock`. A stack in such a component also has it. The rules of
  `translation-nbt.md`, section 1, apply.
- **Entry:** a key is a component type. A key with the prefix `!` is a removal entry. A type of
  TR769-ITEM-005 goes away. An added value adds 1 to `degraded`. A removal entry counts by
  TR769-ITEM-001, item "Removal entry".
- **Forms:** these types have another saved form. `s` is the Byte field `show_in_tooltip`.

| Type | 1.21.5 | 1.21.4 |
|------|--------|--------|
| `unbreakable` | `{}` | `{s}` |
| `enchantments`, `stored_enchantments` | `{<key>: <level>, …}` | `{levels: {<key>: <level>, …}, s}` |
| `attribute_modifiers` | list of modifiers | `{modifiers: <list>, s}` |
| `can_place_on`, `can_break` | one predicate, or a list of predicates | `{predicates: <list>, s}` |
| `dyed_color` | Int | `{rgb: <Int>, s}` |
| `trim` | `{material, pattern}` | `{material, pattern, s}` |
| `jukebox_playable` | String key, or a compound | `{song: <the same value>, s}` |
| `custom_name`, `item_name` | text | JSON text |
| `lore` | list of texts | list of JSON texts |
| `written_book_content` | the `raw` and `filtered` values of each page are texts | they are JSON texts |

- **Show:** the down hop writes `s` only when it is false. The default of 1.21.4 is true.
- **Tooltip:** `tooltip_display` is a compound with `hide_tooltip` and the list `hidden_components`
  of type keys. It maps as TR769-ITEM-004 states. `hide_tooltip` and `hide_additional_tooltip` are
  each an empty compound.
- **Predicate:** a predicate has `blocks`, `state` and `nbt` in both versions. The down hop removes
  its `components` and `predicates`. It adds 1 to `degraded` for each entry of them. `nbt` is free NBT
  (TR769-ITEM-008).
- **Trim:** a direct material gets `ingredient`, and a direct pattern gets `template_item`, by
  TR769-CFG-003.
- **Other fields:** `tool` loses `can_destroy_blocks_in_creative`, and `equippable` loses
  `equip_on_interact`. An `equippable` also loses `shearing_sound`, also in the compound of `lock`.
  The removal of `shearing_sound` adds to no counter (TR777-GEN-004, item "Same meaning", case 3).
  An `equippable` with the slot `saddle` goes away. A slot `saddle` of a modifier becomes `body`.
  `instrument` has the same form in both versions.
- **Nested stack:** a stack in `container`, `bundle_contents`, `charged_projectiles` or
  `use_remainder` maps by this rule.
- **Up hop:** the up hop applies the inverse map. Only the compound of `lock` and the hovers of the
  texts of a creative stack need it. An absent `s` is true. The up hop adds no `shearing_sound`, and
  TR770-SB-003, item "Shearing sound", states the result.
- **Undecodable component:** the client closes the session on a component that it cannot decode.
  The hop removes a component whose value has not one of the 1.21.5 forms, by `translation-nbt.md`,
  TRN-NBT-004.
- **Experiment, value capture:** each server sends the saved forms of the table in a hover.

Provenance: `black_box_confirmed` (value capture, client injection) for the forms and the close,
`design` for the removal. Kind: wire. Confidence: medium.

### TR769-ITEM-007: Default components that differ

- **Observer:** a player.
- **Behavior:** as TR772-ITEM-002. The down hop does not compare a patch with the defaults. It adds
  no entry for a default that differs. TR769-ITEM-004, step 4, is the one exception.
- **Different defaults:** apart from the forms of TR769-ITEM-006, the items of both versions differ
  only by these values:
  - each item of 1.21.5 has `tooltip_display` and `break_sound`;
  - a goat horn of 1.21.5 has the instrument `minecraft:ponder_goat_horn`;
  - a bee nest and a beehive of 1.21.5 have the block state `honey_level` 0;
  - a saddle of 1.21.5 is equippable;
  - a horse armor of 1.21.5 allows the entity tag `minecraft:can_wear_horse_armor`;
  - each sword of 1.21.5 breaks the blocks of `minecraft:sword_instantly_mines` at once;
  - other defaults of 1.21.5 have a type of TR769-ITEM-005 or the Boolean `c` of a tool.
- **Result for a player:** the tooltip of a goat horn with no patch has no instrument, and the
  client does not start its use. The client does not predict that a right click puts a saddle on.

Provenance: `black_box_confirmed` (version tables) for the values, `design` for the patch. Reason:
an added entry stays in the stack that a creative player sends back. Kind: semantic. Confidence:
high.

### TR769-ITEM-008: Item predicate in NBT

- **Observer:** the 1.21.4 client, the 1.21.5 server, and a player who opens a container with a lock.
- **Scope:** each item predicate in NBT, at each depth. These values are item predicates:
  1. the value of `minecraft:lock`, and the `lock` of a block entity;
  2. each element of `contains` and each `test` of `count` in the `items` of a partial predicate
     `minecraft:container` or `minecraft:bundle_contents`.
- **Fields:** an item predicate has the optional fields `items`, `count`, `components` and
  `predicates` in both versions. `items` maps by TR769-SUB-003, and `components` by TR769-ITEM-006.
- **Types:** `predicates` is a compound. Each key is a partial predicate type of the table. Both
  versions have the same 14 types. They reject each other key, also a key of a component type.
- **Notation:** each field of the table is optional.
  - **Bounds**: a number, or a compound with `min` and `max`.
  - **Key set**: a key, a list of keys, or a String with `#` and a tag name. A list with one key has
    the form of the key when the release writes it.
  - **Collection of T**: a compound with `contains`, a list of T; `count`, a list of
    `{test: T, count: bounds}`; and `size`, bounds.

| Type | Value in 1.21.4 | 1.21.5 |
|------|-----------------|--------|
| `minecraft:damage` | `durability` and `damage`, each bounds | equal |
| `minecraft:enchantments` | list of `{enchantments, levels}`: a key set of `minecraft:enchantment`, and bounds | equal |
| `minecraft:stored_enchantments` | as `minecraft:enchantments` | equal |
| `minecraft:potion_contents` | the key set of `minecraft:potion` itself, with no field name | equal |
| `minecraft:custom_data` | free NBT | see "Free NBT" |
| `minecraft:container` | `items`: collection of item predicates | equal, and each item predicate maps by this rule |
| `minecraft:bundle_contents` | `items`: collection of item predicates | as `minecraft:container` |
| `minecraft:firework_explosion` | `shape`, a String; `has_twinkle` and `has_trail`, each a Boolean | equal |
| `minecraft:fireworks` | `explosions`: collection of values of `minecraft:firework_explosion`; `flight_duration`, bounds | equal |
| `minecraft:writable_book_content` | `pages`: collection of Strings | equal |
| `minecraft:written_book_content` | `pages`: collection of texts; `author` and `title`, each a String; `generation`, bounds; `resolved`, a Boolean | equal, except the two events of a text |
| `minecraft:attribute_modifiers` | `modifiers`: collection of `{attribute, id, amount, operation, slot}`: a key set of `minecraft:attribute`, a key, bounds, a String and a String | equal, and `slot` can also be `saddle` |
| `minecraft:trim` | `material` and `pattern`: key sets of `minecraft:trim_material` and `minecraft:trim_pattern` | equal |
| `minecraft:jukebox_playable` | `song`: key set of `minecraft:jukebox_song` | equal |

- **Page test:** a text of a page test is a text in NBT in both versions, never a JSON text. A String
  is the words of the text, also when it has quotation marks. The two events have the names of each
  version (TR769-TXT-001). A server ignores the names of the other version. The test then refuses the
  page with the event and accepts the page without it.
- **Page test, map:** the down hop maps the text by TR769-TXT-001 and keeps it as NBT. It keeps each
  hover, and TR769-ITEM-006 maps the components of the hover. The up hop applies the inverse.
- **Slot:** the down hop changes the `slot` with the value `saddle` to `body`, and adds 1 to
  `degraded`. The up hop does not change a slot.
- **Free NBT:** two values have this form in NBT: a partial predicate `minecraft:custom_data`, and the
  `nbt` of a block predicate. Both versions read a String of SNBT and a Compound, and write a String.
  The two grammars differ:
  - 1.21.5 writes a line break as `\n`, a tab as `\t` and another control character as `\x` with two
    digits. It writes a list with more than one kind of element as `[1,"b"]`. 1.21.4 rejects both.
  - 1.21.4 writes the character itself. It writes keys such as `1a`, `-a` and `true` with no quotation
    marks. 1.21.5 reads both.
- **Free NBT, map:** in both directions, the hop reads the String by `snbt.md` and writes the value as
  a Compound. A Compound does not change. The NBT form of a list with more than one kind of element
  is that of `text-component.md`, TXT-NBT-002. This is the form that the same value has in a
  component `minecraft:custom_data`. The hop does not change the value (`translation-nbt.md`,
  TRN-NBT-002). A String that gives no Compound is not valid.
- **Not valid:** in both directions, a value that is not valid goes away by `translation-nbt.md`,
  TRN-NBT-004. For a value of `predicates`, the hop removes the key of `predicates`.
- **Up hop:** each field gets the inverse map. A value that only 1.21.4 has does not occur in
  `predicates`, apart from the names of the events.
- **Lost values:** a lock can go to the client and come back in a creative stack. It then accepts the
  same items as the lock of the server, except for these values:

| Value of 1.21.5 | Value that comes back | The lock then accepts | Counter of the down hop |
|-----------------|-----------------------|-----------------------|-------------------------|
| an exact component of a type of TR769-ITEM-005, other than `tooltip_display` | none | more items | `degraded` |
| an exact `equippable` with the slot `saddle` | none | more items | `degraded` |
| `components` and `predicates` of a block predicate | none | other items | `degraded` |
| the slot `saddle`, in an exact component and in a slot test | `body` | other items | `degraded` |
| a type in `hidden_components` with no form in 1.21.4 | none | other items | `degraded` |
| one or more types of set A in `hidden_components` | each type of set A | other items | none |
| a hover of a text of an exact component | none | other items | none |
| `can_destroy_blocks_in_creative`, `equip_on_interact` and `shearing_sound` | the default value | other items | none |
| a key with a substitute, and a sound that gets the direct form | the substitute, or the direct form | other items | none |
| the property `creaking_heart_state` with the value `dormant` | the value `uprooted` | other items | none |
| an entry of a debug stick state for a source-only block | none | other items | `degraded` |
| a `run_command` with no `/` at its start | the command with `/` | other items | none |

- **Tooltip of a test:** TR769-ITEM-004 applies to an exact `tooltip_display`. A test has no item, so
  step 4 of that rule adds no default value. A flagged type in the list with no value in the same
  `components` has no form in 1.21.4, and it adds 1 to `degraded`.
- **Result for a player:** a lock on the server changes only when a creative player moves the stack.
  A container with a lock that the client gets keeps its lock on the server.
- **Experiment, partial predicates:** each release writes the forms of this rule. A lock, an element
  of `contains`, a `test` of `count` and a nested lock have the same forms.
- **Experiment, SNBT test:** the 1.21.4 server closes the session on a lock with `{a:"x\ny"}` or
  `{a:[1,"b"]}` as a String. Each server accepts the same two values as a Compound.

Provenance: `black_box_confirmed` (partial predicates, SNBT test, version tables) for the types, the
forms and the results of each server. `design` for the maps. Reason: with one form for each type, a
lock stays equal in each place, and a Compound has no grammar that can differ. Kind: wire.
Confidence: high.

---

## 9. NBT of blocks and entities

### TR769-NBT-001: Block entities

- **Observer:** the 1.21.4 client and a player.
- **Scope:** the NBT of `block_entity_data` and of each block entity of a chunk.
- **Texts:** these values are texts in 1.21.5 and JSON texts in 1.21.4. They map by TR769-TXT-002.
  - `messages` and `filtered_messages` of `front_text` and `back_text` of a sign, each a list of
    four values;
  - `CustomName` of each block entity;
  - `custom_name` of a skull;
  - `LastOutput` of a command block.
- **Stacks:** a compound is an item stack when its String `id` is an item key, and it has a numeric
  `count` or a compound `components`. The `count` is optional (`item-stack.md`, STK-SAV-001). Its `id` maps by TR769-SUB-003, and its `components` by TR769-ITEM-006. Such stacks are
  the `item` of a decorated pot and of a brushable block, and the `Items` of a campfire. The
  `display_item` in `shared_data` of a vault is one more.
- **Components:** a compound `components` of the block entity maps by TR769-ITEM-006.
- **Lock:** the compound `lock` maps by TR769-ITEM-008. The down hop removes a `lock` that has no
  1.21.4 form (`translation-nbt.md`, TRN-NBT-004).
- **Entities:** the compound `entity` of `SpawnData` of a spawner, and of `spawn_data` of a trial
  spawner, maps by TR769-NBT-002. The same applies to the `entity` of each `data` of a list of
  potential spawns.
- **Other values:** each other value stays. The client ignores `strict` of a structure block.
- **References:** the keys in each value map by TR769-CFG-005.
- **Experiment, value capture:** each server sends the values of this rule in these forms.

Provenance: `black_box_confirmed` (value capture), `documentation` for `LastOutput`, `design` for
the removal of a `lock`. Kind: wire.
Confidence: high.

### TR769-NBT-002: Entity of a spawner

- **Observer:** a player, who sees the entity in the spawner.
- **Behavior:** the down hop changes the compound of the entity, and each compound of its list
  `Passengers`, in these ways:
  1. The `id` maps by TR769-SUB-004.
  2. `CustomName`, and `text` of a text display, map by TR769-TXT-002.
  3. The compound `equipment` goes away. Its values go to the places of the table below.
  4. Each item stack maps by TR769-NBT-001.

| Key in `equipment` | Place in 1.21.4 |
|--------------------|-----------------|
| `mainhand`, `offhand` | `HandItems`, a list of two stacks in this order |
| `feet`, `legs`, `chest`, `head` | `ArmorItems`, a list of four stacks in this order |
| `body` | `body_armor_item` |
| `saddle` of a pig or a strider | `Saddle`, the Byte 1 |
| `saddle` of the horse family | `SaddleItem`, the stack |

- **Empty place:** an absent stack of a list is an empty compound. A list with no stack is absent.
- **Saddle of another mob:** it has no place in 1.21.4. It goes away, and adds 1 to `degraded`.
- **Other values:** each other value stays, and it adds to no counter.
- **Experiment, value capture:** a spawner with a saddled pig has `equipment` in 1.21.5 and
  `Saddle` in 1.21.4.

Provenance: `black_box_confirmed` (value capture) for the saddle of a pig and the potion type,
`documentation` for the other places. Kind: wire. Confidence: medium.

---

## 10. Commands

### TR769-CMD-001: Argument types and registries

- **Observer:** the 1.21.4 client and a player.
- **Behavior:** the id of each argument type maps by a join by key. The properties of each type of
  both versions have the same form.
- **Selector:** 1.21.4 has no type `minecraft:resource_selector`. The hop reads its property, a
  String registry key. It writes `minecraft:resource_location`, which has no properties.
- **Registry of an argument:** the cases of TR777-CMD-005 apply to `minecraft:resource`,
  `minecraft:resource_or_tag`, `minecraft:resource_key` and `minecraft:resource_or_tag_key`. The
  inputs are the registries of 1.21.4 and TR769-CFG-002.
- **Vanilla tree:** each node of the 1.21.4 tree is in the 1.21.5 tree with the same type. The
  1.21.5 tree adds the command `test` and the literal `strict` of `clone`. Only `test` has a
  selector.
- **Counter:** no change of this rule adds to a counter, because the server parses the command.
- **Syntax:** the player must type a command in the 1.21.5 syntax, for example `click_event` in a
  text. The client can show such an argument as an error. It sends the command as typed.
- **Suggestions:** the text of a tooltip in `command_suggestions` maps by TR769-TXT-001.

Provenance: `black_box_confirmed` (base capture, version tables) for the types and the tree,
`documentation` for the syntax, `design` for the cases. Kind: wire. Confidence: high.

---

## 11. Serverbound

### TR769-SB-001: Item stacks from the client

- **Observer:** the 1.21.5 server and a player in creative mode.
- **Packet:** `set_creative_mode_slot` has a Short slot and a stack in both versions.
- **Length:** in 1.21.5, each added component of this packet is a VarInt type, a VarInt length in
  bytes and the value. In 1.21.4, there is no length. The up hop reads each value by its form, maps
  it, and writes the length of the new value. A stack in a component has no length.
- **Behavior:** the item and the types map by a join by key. Each component maps by the item "Up
  hop" of TR769-ITEM-002 to TR769-ITEM-004, TR769-ITEM-006 and TR769-ITEM-008.
- **Potion entity:** the up hop does not change the entity type in `entity_data`.
- **Substitute:** the up hop keeps a substitute. The server then holds the substitute, and not the
  source-only item.
- **Lost values:** the client never got the values that the down hop removed. The server thus loses
  them when a creative player moves the stack. The shearing sound of an `equippable` becomes
  `minecraft:item.shears.snip`, in the network form and in NBT (TR770-SB-003).
- **Value with no 1.21.5 form:** a value in NBT that is not valid goes away by `translation-nbt.md`,
  TRN-NBT-004, and the session stays.
- **Counter:** each component that the up hop removes, and that TR769-ITEM-004 does not name, adds
  1 to `pruned`.
- **Experiment, click run:** the 1.21.5 server accepts a stack with the length. It closes the
  session on a stack without it. The 1.21.4 server accepts only the form without the length.
- **Experiment, nested stack:** the 1.21.5 server reads a sword with the damage 4 in a chest, when
  the component of the sword has no length. With a length of 1 before the value, it reads the damage
  1.

Provenance: `black_box_confirmed` (click run, nested stack) for the forms, `design` for the map.
Kind: wire. Confidence: high.

### TR769-SB-002: Claims of a container click

- **Observer:** the 1.21.5 server and a player.
- **1.21.4:** `container_click` has, in this order: VarInt container, VarInt state id, Short slot,
  Byte button, VarInt mode, a list of (Short slot, item stack), and the item stack of the cursor.
  The stacks are full stacks in the form of TR769-ITEM-001.
- **1.21.5:** the packet has the same fields, with a claim for each stack. A claim is a Boolean.
  When it is true, these follow: VarInt item, VarInt count, a list of (VarInt type, Int hash) and a
  list of VarInt removed types.
- **Behavior:** the up hop keeps each other field. It changes each stack by the first case that
  matches.

| Stack of the client | Claim |
|---------------------|-------|
| the cursor, when the cursor is not certain | a never-matching claim |
| an empty stack | the empty claim, the Boolean `false` |
| a stack with an empty patch | the item by a join by key, the count, and two empty lists |
| each other stack | a never-matching claim (TRC-CLM-004) |

- **No hash:** the hop never makes a hash. Thus it has no unsafe type. A claim with two empty lists
  matches only a server stack with the same item, the same count and an empty patch. The client
  then has the correct stack, so no false match occurs.
- **Cursor that is not certain:** the reader copy keeps at most one container id. When the hop makes
  a never-matching claim for the cursor, it keeps the container id of the click. The cursor is not
  certain in a click with the kept container id. A click with another container id does not change
  the kept id, unless its cursor also gets a never-matching claim. The hop forgets the id at each
  `container_close` of the client and at the change to CONFIGURATION. An empty cursor that is not certain gives a claim with
  the item `minecraft:stone` and the count 0.
- **Reason of the kept id:** `set_cursor_item` does not change the state id. A second click can go
  out before the answer to the first. Its answer must again have the true cursor, so that the
  client does not keep an old stack.
- **Another menu:** the client gets each answer of the old menu before the `open_screen` of the new
  menu. The server ignores a click with the id of a menu that is not open
  (`inventory-transactions.md`, ITX-JAV-001). Thus no late answer changes the cursor of the new
  menu.
- **Cost:** each click with a stack that has a patch gives one `container_set_slot` for each such
  slot that changed. It gives one `set_cursor_item` for the cursor. After the first such cursor,
  each click in the same menu gives one more `set_cursor_item`, until the player closes the menu.
- **What the player sees:** the answer has the stack that the client predicted, so nothing changes
  on the screen. When the player clicks again before the answer to a slot, the state id is old. The
  server then sends the full content one time (TRC-CLM-001).
- **Drag:** a drag has a start, one click for each slot and an end. With a never-matching claim for
  the cursor, each phase gives one `set_cursor_item` with the same stack. The result of the drag is
  correct.
- **Counter:** each never-matching claim adds 1 to `resynced`.
- **Experiment, click run:** a bot sends each case to the 1.21.5 server.
  - An exact claim with empty lists gets no answer.
  - A never-matching cursor claim gets one `set_cursor_item`, also when the server cursor is empty.
  - A never-matching slot claim gets one `container_set_slot` with the next state id.
  - A drag with never-matching cursor claims gives the correct stacks in the inventory.
  - An old state id gets one `container_set_content`.

Provenance: `black_box_confirmed` (click run) for the forms and the answers, `design` for the
claims. Reason: the hash needs the saved form of each component in 1.21.5. An error in one form
would give a false match that no packet corrects. Kind: semantic. Confidence: high.

### TR769-SB-003: Answer of known packs

- **Observer:** the 1.21.5 server, the 1.21.4 client and a user of the library.
- **Behavior:** as TR771-SB-003, with 770 and 769 in place of 772 and 771. The core pack of `1.21.4`
  becomes the core pack of `1.21.5`.

Provenance: `design`. Reason: TR777-CFG-001 gives the change of the version. Kind: wire. Confidence:
medium.

### TR769-SB-004: Chat from the client

- **Observer:** the 1.21.5 server.
- **Behavior:** in 1.21.5, `chat` and `chat_command_signed` end with one Byte, a checksum of the
  last seen messages. The up hop adds the Byte 0. Each other byte stays.
- **Zero:** the 1.21.5 server does not check a checksum of 0.
- **Experiment, packet sweeps:** the 1.21.5 server accepts `chat` with the Byte 0. The 1.21.4
  server closes the session on the added Byte.

Provenance: `black_box_confirmed` (packet sweeps) for the layout, `documentation` for the meaning
of
0. Kind: wire. Confidence: high.

### TR769-SB-005: Packets with the same body

- **Observer:** the 1.21.5 server.
- **Behavior:** these 58 packets keep each byte of their body:

  `accept_teleportation`, `block_entity_tag_query`, `bundle_item_selected`, `change_difficulty`,
  `chat_ack`, `chat_command`, `chat_session_update`, `chunk_batch_received`, `client_command`,
  `client_information`, `client_tick_end`, `command_suggestion`, `configuration_acknowledged`,
  `container_button_click`, `container_close`, `container_slot_state_changed`,
  `cookie_response`, `custom_payload`, `debug_sample_subscription`, `edit_book`,
  `entity_tag_query`, `interact`, `jigsaw_generate`, `keep_alive`, `lock_difficulty`,
  `move_player_pos`, `move_player_pos_rot`, `move_player_rot`, `move_player_status_only`,
  `move_vehicle`, `paddle_boat`, `pick_item_from_block`, `pick_item_from_entity`,
  `ping_request`, `place_recipe`, `player_abilities`, `player_action`, `player_command`,
  `player_input`, `player_loaded`, `pong`, `recipe_book_change_settings`,
  `recipe_book_seen_recipe`, `rename_item`, `resource_pack`, `seen_advancements`,
  `select_trade`, `set_beacon`, `set_carried_item`, `set_command_block`, `set_command_minecart`,
  `set_jigsaw_block`, `set_structure_block`, `sign_update`, `swing`, `teleport_to_entity`,
  `use_item`, `use_item_on`

- **Behavior:** each packet of CONFIGURATION, except `select_known_packs`, keeps each byte.
- **Structure block:** 1.21.5 has one more bit 0x08, `strict`, in the flags of
  `set_structure_block`. The 1.21.4 client never sets it.
- **Test packets:** the hop has no rule for `set_test_block` and `test_instance_block_action`. The
  1.21.4 client has no such packet.
- **Command line:** the String of `chat_command` stays (TR769-CMD-001).

Provenance: `black_box_confirmed` (packet sweeps, version tables) for the packets that the bot
sends, `documentation` for the others. Kind: wire. Confidence: medium.

---

## 12. Degradations

Each row is a result that a 1.21.4 player sees, and the rule that states it.

| Result | Rule |
|--------|------|
| the new plants, eggs and test blocks look like the substitutes, with their names | TR769-SUB-001, TR769-SUB-003 |
| a creative player who moves such an item puts the substitute on the server | TR769-SB-001 |
| a dormant creaking heart looks like an uprooted one | TR769-SUB-001 |
| a test block has no content | TR769-SUB-002, TR769-PLAY-006 |
| each wolf has the sounds of 1.21.4 | TR769-SUB-005 |
| the ambient sounds of sand, dead bushes and firefly bushes are silent | TR769-SUB-005 |
| tinted leaves have the colour of pale oak leaves, and fireflies look like end rod particles | TR769-SUB-006 |
| a statistic of a substitute includes the source-only entries | TR769-SUB-007 |
| pigs, cows and chickens have only the look of 1.21.4 | TR769-ENT-003 |
| a cat or a frog of an unknown variant is black or temperate | TR769-ENT-004 |
| an orb that merges keeps its size | TR769-PLAY-007 |
| a saddle on another mob is not visible | TR769-ENT-006 |
| a message for an advancement appears that 1.21.5 hides | TR769-PLAY-004 |
| a line of a tooltip that 1.21.5 hides can stay, and one hidden type of set A hides all of them | TR769-ITEM-004 |
| the client does not show or predict the new components | TR769-ITEM-005 |
| the tooltip of a painting has no variant | TR769-ITEM-005 |
| an adventure mode tooltip shows blocks without the component tests | TR769-ITEM-003 |
| a goat horn with no patch shows no instrument | TR769-ITEM-007 |
| a creative player who moves a stack removes its new components on the server | TR769-SB-001 |
| a creative player who moves an item with a lock can change the items that the lock accepts | TR769-ITEM-008 |
| a click on a stack with a patch makes the server send the slot or the cursor again | TR769-SB-002 |
| the client can show a correct 1.21.5 command as an error | TR769-CMD-001 |

---

## 13. Intentional deviations

None.

## 14. Unresolved

No item stops an implementation. Each has a rule that applies until an experiment shows a
difference.

- **Packets that no run makes.** The layouts of these PLAY packets come from the public
  documentation (TR769-PLAY-001): `block_destruction`, `cookie_request`,
  `custom_chat_completions`, `custom_payload`, `custom_report_details`, `delete_chat`,
  `disconnect`, `move_vehicle`, `resource_pack_pop`, `resource_pack_push`, `server_links`,
  `set_chunk_cache_radius`, `set_player_inventory`, `set_simulation_distance`,
  `start_configuration`, `store_cookie`, `tab_list` and `teleport_entity`.
- **Numbers of events.** No run compares the numbers of `level_event`, `entity_event` and
  `game_event`. The hop keeps each number.
- **Set A.** No run looks at the tooltip of the 1.21.4 client for each type of set A
  (TR769-ITEM-004).
- **Look of the substitutes.** No run shows a translated chunk to a 1.21.4 client.
