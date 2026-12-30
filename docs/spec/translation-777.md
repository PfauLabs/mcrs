# Translation between 26.4 and 26.3: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states what a 26.3 client sees when it plays on a server of 26.4. The server
translates each packet between the two versions. The 26.3 client has protocol version 777, and
the 26.4 server has protocol version 778.

The login is in `login.md`. The biome containers of both versions are in `section-biomes.md`.
This document states the translation of the CONFIGURATION and PLAY states and of the chunk
data. It states only what the 26.3 client, a player or a user of the library can see.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **clientbound**, **serverbound**: as `login.md`, section 0.1, defines
  them.
- **Source version**: 26.4. The server makes each packet in the form of this version.
- **Target version**: 26.3. The client reads and writes each packet in the form of this version.
- **Translated session**: a session of a client of the target version with a server of the
  source version.
- **Down hop**: the change of a clientbound packet from the source form to the target form.
- **Up hop**: the change of a serverbound packet from the target form to the source form.
- **Key**: the identifier of a registry entry, for example `minecraft:snowball`.
- **Join by key**: a map of ids between the two versions. It maps the id of an entry to the id
  of the entry with the same key.
- **Version report**: the report that the data generator of the server jar of one version
  writes. It has the registries, the block states and the packet ids.
- **Source-only key**: a key that the version report of 26.4 has and the version report of 26.3
  does not have, in the same registry.
- **Substitute**: the key of the target version that the down hop uses for a source-only key
  (section 3).
- **Override list**: the tables of section 3. They give the substitute of each source-only key
  that the general rules do not map.
- **Counter**: a number of a translated session that a user of the library can read. Each counter
  has a name, for example `dropped`. TR777-GEN-004 states each counter.
- **Counted degradation**: a change of a hop that adds 1 to the counter `dropped` or to the counter
  `degraded` (TR777-GEN-004). A change that adds 1 to `pruned` is not a counted degradation.
- **Body**: the data of a registry entry in the registry data packet, as `registry.md` states it.
- **Packed angle**: as `entity-tracking.md`, TRK-WIRE-004, defines it.
- **Hashed seed**: as `section-biomes.md`, section 0.1, defines it.
- **Claim**, **never-matching claim**, **unsafe type** and **false match**: as
  `translation-claims.md`, section 0.1, defines them.
- **Resource argument**: an argument node of the command tree whose type names a registry in its
  properties. The types are `minecraft:resource`, `minecraft:resource_or_tag` and
  `minecraft:resource_selector`. Up to 26.3, the types `minecraft:resource_key` and
  `minecraft:resource_or_tag_key` also name a registry.
- **Registry of a version**: a registry that the version report of that version lists. The
  registry report gives the static registries. The data pack report gives the data registries.
- **Held registry**: as `argument-resource.md`, section 0.1, defines it. For a client of the
  target version, a held registry is one of these:
  - a static registry of the version report of the target version;
  - a synchronized registry of the target version. These are the registries for which the down hop
    sends a registry data packet (TR777-CFG-002).

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". A rule with the label `design` states a translation choice.
The reference has no translation, so such a rule is never a deviation.

### 0.3 Artefacts cited

- The version report of 26.3 and the version report of 26.4. They are not in the repository. Each
  generated table of this document comes from them.
- `assets/mcrs/reports/`: the reports of the pinned version, 26.4.

The experiments below run the tools of `README.md`, section "Experiments". The inputs are in
`tools/vanilla-server/experiments/translation-777/`. Its README gives the commands. A rule cites
an experiment by its name.

- **Client injection:** run `run.sh` of `translation-776/` for 26.3 with `commands-client.txt`,
  `CLIENT_INPUT=client-input.txt` and `INJECT=inject-777.txt`. The client plays behind the frame
  tee. The client sends the commands `entities`, `air`, `stone`, `knock`, `alive`, `bad` and
  `after`. The injector answers each command with the frames of that name:
  1. `entities`: each entity packet of TR777-ENT-004 for the id 1000000, which has no spawn;
  2. `air`: a 26.3 explosion near the player with radius 0, no knockback and the empty particle;
  3. `stone`: the same explosion with the particle `minecraft:block` of `minecraft:stone`;
  4. `knock`: the explosion of TR777-PLAY-006 with the knockback (2, 0.5, 0);
  5. `bad`: a `set_entity_data` with one more byte.

  The client reports each new particle in two windows of ticks: one after `air` and one after
  `stone`. Read the moves of the player in the serverbound frames after `knock`.
- **Component encode:** run the golden `item_plain` of `tools/vanilla-oracle/older-release/` for
  26.3, and the golden of the pinned oracle for 26.4. Give both the rows of
  `tools/item-component-samples/cases.json`, `older-release/cases-776.json` and
  `older-release/cases-entity-data.json`. A row that 26.3 rejects goes to `errors` of the 26.4
  input. A row of a kind of 26.2 only is left out. Compare the JSON, the NBT, the hash and the wire
  bytes of each row, by kind and input. Run the same goldens on `cases-tooltip.json` of
  `translation-777/`.
- **Block facts:** write the two inputs with `facts.py`. Line `n` of the second input is the
  substitute state of line `n` of the first input, by TR777-SUB-001 and TR777-SUB-002. Run the
  golden `block_facts` of `older-release/` for 26.3 on the second input. Run the same golden in the
  pinned oracle for 26.4 on the first input, as the README states. Compare the outputs line by
  line.
- **Icicle shapes:** run the same golden in the pinned oracle for 26.4 on each state of
  `minecraft:icicle`. Read the collision boxes and the outlines.
- **Shape search:** write each state of the 26.3 blocks with `states.py`. Run the golden
  `block_facts` of `older-release/` for 26.3 on it. Find each state whose collision boxes and
  outline are equal to the box of an icicle thickness.
- **Offset:** run the golden `block_facts` of `older-release/` for 26.3 on `offset-26.3.txt`.
  Compare each box with the `base` box of the icicle.
- **Saved sounds:** run `tools/vanilla-oracle/no-registry/run.sh` for each of the ten releases of
  `item-stack.md`, experiment E47. Use the program
  `tools/vanilla-oracle/absent-fields/AbsentFields.java`. Give it these values in the saved form:
  1. a `minecraft:consumable` with no `sound`, with `minecraft:entity.generic.eat`, with
     `minecraft:intentionally_empty`, and with `{sound_id: "minecraft:intentionally_empty"}`;
  2. a `minecraft:equippable` with no sound, with each default sound of TR777-SB-005, and with the
     two default sounds. Also one with `minecraft:intentionally_empty` in the two fields, and one
     with the compound of the direct form in `equip_sound`;
  3. each of these values in the exact `components` of a `minecraft:lock`, and each
     `minecraft:consumable` in a stack of a `minecraft:container`;
  4. a `minecraft:lock` whose exact `components` have a `minecraft:bees` with one occupant. The
     occupant has no `entity_data`, or it has `entity_data` = `{}`.

  Compare the values that each release reads, and the NBT that it writes. Then run the default
  program of `run.sh` for 26.4 on the `minecraft:break_sound` `minecraft:intentionally_empty`, alone
  and in a lock.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TR777-GEN` | the general rules of the translation |
| `TR777-CFG` | the CONFIGURATION state: registries, known packs, tags |
| `TR777-SUB` | the substitutes of source-only keys and the changed values |
| `TR777-CHK` | the chunk data |
| `TR777-PLAY` | the PLAY packets, clientbound |
| `TR777-ENT` | entity types and entity data |
| `TR777-CMD` | the command tree |
| `TR777-SB` | the serverbound packets |

### 0.5 Scope

In scope: each packet of the CONFIGURATION and PLAY states in both directions in a translated
session.

Out of scope: the handshake and LOGIN (`login.md`), the frame format (`compression.md`), and a
server of 26.3 with a client of 26.4. The one exception in LOGIN is the text of `login_disconnect`,
which maps by TR777-SUB-011.

---

## 1. General rules

### TR777-GEN-001: Packet ids

- **Observer:** the 26.3 client.
- **Behavior:** the down hop and the up hop find each packet by its name in the packet table of
  the version report. A packet with the same name in both tables keeps its body, except where a
  rule of this document changes it.
- **Behavior:** the table of each version comes from its version report.
- **Changes of the tables:**
  - CONFIGURATION, clientbound: 26.4 adds `minecraft:commands` (TR777-CMD-004).
  - PLAY, clientbound: 26.4 adds `minecraft:add_entity_motion` at `0x02`. Each later id is one
    more than in 26.3 (TR777-PLAY-006).
  - PLAY, serverbound, and CONFIGURATION, serverbound: the tables are equal.

Provenance: `source_suggested` (the two version reports). Kind: wire. Confidence: medium.

### TR777-GEN-002: Ids of registry entries

- **Observer:** the 26.3 client.
- **Behavior:** each field that carries the numeric id of an entry of a static registry maps the
  id by a join by key. This applies in each packet, in each item stack, in each entity data value
  and in each particle.
- **Behavior:** a source-only key maps to its substitute (section 3). A source-only key with no
  substitute follows the rule of its registry in section 3.
- **Behavior:** the entries of a synchronized registry keep their ids (TR777-CFG-003). Thus a field
  with the id of such an entry does not change.
- **Set of registries:** the rule applies to a static registry when its ids differ between the
  two version reports and a packet carries its numeric id. These registries are
  `minecraft:block` (block states), `minecraft:item`, `minecraft:entity_type`,
  `minecraft:data_component_type`, `minecraft:sound_event`, `minecraft:particle_type`,
  `minecraft:menu`, `minecraft:mob_effect`, `minecraft:potion`, `minecraft:fluid`,
  `minecraft:command_argument_type` and `minecraft:point_of_interest_type`.
- **Tags:** the numeric ids of `minecraft:point_of_interest_type` are only in the update tags
  packet. TR777-CFG-005 maps them.
- **Registries with no numeric id in a packet:** the ids of these registries also differ, but no
  packet carries them. A body names their entries by key.
  - `minecraft:environment_attribute`, `minecraft:context_key_set` (TR777-CMD-002 removes its
    only numeric use) and `minecraft:chunk_status`;
  - `minecraft:block_predicate_type`, `minecraft:worldgen/density_function_type` and
    `minecraft:worldgen/feature_type`.
- **Postcondition:** the down hop never sends an id that the target version does not have.

Provenance: `source_suggested` for the set, `design` for the map. Reason: the version reports give
each id, and an owner decision makes the tables from them. Kind: wire. Confidence: medium.

### TR777-GEN-003: A rule for each packet

- **Observer:** a user of the library.
- **Behavior:** each clientbound packet of 26.4 has one of four rules for the target version. The
  rules are the same body, a changed body, an emulation and a drop. A drop adds 1 to `dropped`
  (TR777-GEN-004).
- **Behavior:** each serverbound packet of 26.3 has the same body or a changed body.
- **Behavior:** the server never removes a packet without a count. TR777-GEN-004 states which
  removal of a value or of an entry adds to a counter.
- **Behavior:** a plugin sees no protocol version. It sends the same packets to each client.
- **Untranslatable value:** the down hop can meet a value of the server that it cannot map. Then
  the server closes the session as an internal close (`login.md`, LOGIN-OTH-005).
- **Wire of the client:** a serverbound packet that does not decode in the 26.3 form is an error of
  the client, not of the hop. The server closes the session as a protocol close. The text is that of
  each decode error of a serverbound packet (`nbt-quota.md`, NBQ-REF-002). An internal close is
  never the result of a serverbound packet.
- **Complete tables:** in each registry of the set of TR777-GEN-002, each source-only key has a
  substitute or a rule of section 3. A new version report with a source-only key that has
  neither is an error before the translation starts.

Provenance: `design`. Reason: an owner decision makes the plugins independent of the version. The
client controls each byte of a serverbound packet, so a bad serverbound packet is a protocol
error, as for a client of 26.4. Kind: semantic. Confidence: high.

### TR777-GEN-004: Counters of a translated session

- **Observer:** a user of the library.
- **Scope:** this rule applies to each hop of each translated session, from protocol 772 to
  protocol 777. Each hop document cites it.
- **Counters:** the server keeps one set of counters for each translated session. Each counter
  starts at 0. The user can read each counter during the session and at its end. In a chain, each
  hop adds to the same set.

| Counter | The counter adds 1 for each |
|---------|-----------------------------|
| `translated` | clientbound packet that the hops of the session change: the packet gets another id or another body, becomes other packets, or is not sent |
| `emulated` | packet that a hop replaces with one or more packets of another type, to give the client the same result |
| `dropped` | packet that a hop does not deliver, clientbound or serverbound |
| `degraded` | value or entry that a down hop removes or replaces inside a packet that it delivers, when the client then gets a value with another meaning |
| `pruned` | entry that a hop removes because the version on the other side of the hop has no such key, when no player loses it in play |
| `entity_cap_reached` | spawn of an entity whose type the server does not keep, because the limit of kept ids is full (TR777-ENT-003) |
| `resynced` | never-matching claim that an up hop makes (`translation-claims.md`, TRC-CLM-004) |

- **Loss of the client:** `dropped` and `degraded` count what the client of the session loses.
  `pruned` counts a difference between the schemas of two versions, not a loss.
- **Classification:** for each change of a packet, the hop applies the first step that matches.
  1. **Packet not delivered:** the hop does not deliver the packet. The change adds 1 to
     `dropped`. The values that the hop removed from that packet add nothing more. A clientbound
     packet with no packet of the same name in the target version, and no rule of the hop, is
     such a packet. A serverbound packet that the up hop removes because the server of the target
     version makes the same result itself is not such a packet. It adds to no counter.
     TR777-GEN-005 names each such case.
  2. **Claim:** the up hop makes a never-matching claim. The change adds 1 to `resynced` only.
  3. **Serverbound value:** the up hop removes a value, an entry or a known pack from a
     serverbound packet that it delivers. The change adds 1 to `pruned`. A change of a serverbound
     packet never adds to `degraded`, because the client keeps its own value.
  4. **Configuration data:** the down hop removes configuration data because the target version
     has no such key. The change adds 1 to `pruned`. Configuration data is a synchronized
     registry, the tags of a registry, an entry of a tag, and an attribute of an attribute map in a
     body. The update tags packet is configuration data also in PLAY.
  5. **Substitute:** the down hop maps a key to its substitute of section 3 of a hop document. The
     change adds to no loss counter. A value that only the source-only key has goes with the key.
     An example is the colour of a cushion (`translation-776.md`, TR776-ENT-002).
  6. **Loss:** the down hop removes or replaces a value or an entry inside a packet that it
     delivers, and the client then gets a value with another meaning. The change adds 1 to
     `degraded`.
  7. **Same meaning:** each other change keeps the meaning for the client. It adds to no loss
     counter.
- **Same meaning:** a removal is a loss, except in these cases, where it keeps the meaning:
  1. **Implied value:** the removed value is equal to the value that the target version uses when the
     field is absent. Examples are a `durability_damage` of 0 and a "directional particles" Boolean
     `true` (`translation-776.md`, TR776-SUB-009).
  2. **Removed type with no effect:** the removed entry is a removed type of a patch, a key with the
     prefix `!`. The item of the stack has no default of that type in the source version, or it has a
     default that is equal to no value. An example of such a default is an empty
     `minecraft:tooltip_display`. `item_defaults.json` of the source version gives the defaults.
  3. **Field of the server:** the removed value is a field of a value that stays. Only the server uses
     the field. The client of the source version does not show it, and it predicts nothing from it.
     Examples are `can_be_sheared` and `shearing_sound` (`translation-770.md`, TR770-ITEM-003).
  4. **Name that never occurs:** the removed entry is only a name in a set. The set answers one
     question: is this object in the set? The client of the target version never has an object with
     this name. An example is a source-only type in `hidden_components` of
     `minecraft:tooltip_display`. The set stays, also when it is then empty.
- **Removed type with a default:** in each other case, a removed type is a loss. The target version
  does not know the type, but its client can have the behaviour of the default built in. An example
  is `!minecraft:break_sound` for protocol 769. The client of 1.21.4 plays the break sound of each
  item. Thus only the default in the source version decides, and not the types of the target version.
- **Entry with a value:** the removal of an entry that carries a value is never case 4. Examples are a
  modifier of `minecraft:attribute_modifiers` and an entry of `minecraft:debug_stick_state`.
- **Name with a substitute:** a set entry with a substitute maps by step 5, and the hop does not
  remove it. An example is `minecraft:happy_ghast` in `allowed_entities` (`translation-770.md`,
  TR770-ITEM-003).
- **Entries of a test:** the removal of an entry of a test never keeps the meaning, also when the
  entry has no value. The test then is true for more stacks. `translation-775.md`, TR775-SUB-009,
  item "Entries of a test", lists these entries. Thus a removed type keeps the meaning only in a
  patch.
- **One count for each loss:** a value that the hop removes with its holder adds nothing more. The
  holder counts one time. Examples are an attribute entry with its modifiers, a component
  `minecraft:block_entity_data` with its compound, and a packet with its values (step 1).
- **Unit:** each removed value, removed entry and replaced value adds 1, unless TR777-GEN-005
  gives another unit.
- **NBT form:** a value in NBT gets the class and the condition of the same value in the network
  form (`translation-nbt.md`, TRN-NBT-003). A key with the prefix `!` in a compound `components`
  follows item "Same meaning". The item of the stack gives the defaults. A component with no valid
  value counts by TRN-NBT-004.
- **Text in a stack:** a text in a component of an item stack in the network form is a place of a
  text (`translation-775.md`, TR775-SUB-016, table "Components"). A hover component that a hop
  removes from such a text counts by the hover rule of that hop, at each depth.
- **Chain:** each hop counts only its own changes. A hop does not count a change of a hop above it
  again. A packet that a hop above did not deliver does not come to the next hop.
- **Complete list:** TR777-GEN-005 lists each case of the hops of `translation-775.md`,
  `translation-776.md` and this document that adds to `dropped`, `degraded` or `pruned`. Step 1
  also applies to a packet with no packet of the same name. Each other change of these hops adds to
  none of the three counters.
- **Scope of item "Same meaning":** the item applies to each hop, also to those of
  `translation-769.md`, `translation-770.md` and `translation-771.md`.
- **Older hops:** in `translation-772.md`, `translation-773.md` and `translation-774.md`, each
  counted degradation adds 1 to `dropped` when the hop does not deliver the packet. In each other
  case, it adds 1 to `degraded`. A registry, the tags of a registry, a tag entry or a known pack
  that such a hop removes adds 1 to `pruned`.

Provenance: `design`. Reason: an owner decision separates the counters. A user reads a loss of the
client in `dropped` and `degraded`, and a difference of the schemas in `pruned`. The tags of one
version give many entries that an older version does not have, and the client loses none of them
in play. A removed value that the target version already implies is no loss, so its count does
not help the user. Kind: semantic. Confidence: high.

### TR777-GEN-005: Counted cases of the hops 775 to 777

- **Observer:** a user of the library.
- **Behavior:** each row is a case of a hop document, with the counter and the unit of
  TR777-GEN-004. The column "Hop" gives the number of the hop document. A rule cited without a
  document is in the hop document of its prefix.

| Hop | Rule | Case | Counter | Unit and condition |
|-----|------|------|---------|--------------------|
| 775 | TR775-CFG-002 | the registry data of `minecraft:sulfur_cube_archetype` | `pruned` | each registry |
| 775 | TR775-CFG-006 | the tags of `minecraft:sulfur_cube_archetype` | `pruned` | each registry |
| 775 | TR775-CFG-006 | a tag entry with a source-only key | `pruned` | each entry |
| 775 | TR775-SUB-007, TR775-PLAY-004 | an entry of `update_attributes` for a source-only attribute | `degraded` | each entry, with its modifiers |
| 775 | TR775-SUB-007 | `update_attributes` with no entry that stays | `dropped` | each packet; its entries add nothing |
| 775 | TR775-SUB-009, TR775-CFG-007 | a modifier of a source-only attribute in `minecraft:attribute_modifiers` | `degraded` | each modifier |
| 775 | TR775-SUB-009, TR775-CFG-007, TR775-SUB-015, TR775-PLAY-008 | a value of `minecraft:sulfur_cube_content`: in a patch, an exact component list, a compound `components` or a hover | `degraded` | each value |
| 775 | TR775-SUB-009, TR775-CFG-007, TR775-SUB-015 | the removed type `!minecraft:sulfur_cube_content` | none | no 26.2 item has a default of this type |
| 775 | TR775-SUB-009, TR775-CFG-007 | an entry of a test of `minecraft:sulfur_cube_content` | `degraded` | each entry, also with no value |
| 775 | TR775-SUB-012 | a display `minecraft:only_with_component` of `minecraft:sulfur_cube_content` | `degraded` | each display |
| 775 | TR775-CFG-007, TR775-SUB-009 | a component `minecraft:block_entity_data` of the type `minecraft:potent_sulfur` | `degraded` | each component |
| 775 | TR775-CFG-007, TR775-CHK-002 | a block entity of the type `minecraft:potent_sulfur` in the chunk data or in NBT | `degraded` | each block entity |
| 775 | TR775-PLAY-005 | `block_entity_data` of the type `minecraft:potent_sulfur`, and `block_event` for `minecraft:potent_sulfur` | `dropped` | each packet |
| 775 | TR775-PLAY-007 | `debug/block_value`, `debug/chunk_value`, `debug/entity_value` and `debug/event` | `dropped` | each packet |
| 775 | TR775-ENT-002 | `set_entity_data` with no index that stays, and `set_entity_data` for an id with no kept type with an index of 16 or more | `dropped` | each packet |
| 775 | TR775-ENT-003 | the entity event 70 for an id with no kept type | `dropped` | each packet |
| 775 | TR775-SB-001 | `spectate_entity` with an id below 0 or equal to 2147483647 | `dropped` | each packet |
| 775 | TR775-SB-002 | a component `minecraft:block_entity_data` of the type `minecraft:bed` in a stack from the client | `pruned` | each component |
| 775 | TR775-SB-006 | a pack in the answer of the client to `select_known_packs` | `pruned` | each pack |
| 776 | TR776-CFG-002 | the registry data of `minecraft:block_transformer`, `minecraft:worldgen/block_state_provider` and `minecraft:decorated_pot_pattern` | `pruned` | each registry |
| 776 | TR776-CFG-004, item 4 | an environment attribute of 26.3 only in an attribute map | `pruned` | each attribute |
| 776 | TR776-CFG-005 | the tags of a registry that 26.2 does not have | `pruned` | each registry |
| 776 | TR776-CFG-005 | a tag entry with a source-only key, and a pattern entry with no key in the static registry of 26.2 | `pruned` | each entry |
| 776 | TR776-SUB-009 item 1, TR776-CFG-006, TR776-SUB-013, TR776-PLAY-013 | a value of a type of TR776-SUB-009 item 1: in a patch, an exact component list, a compound `components` or a hover | `degraded` | each value |
| 776 | TR776-SUB-009 item 1, TR776-CFG-006, TR776-SUB-013 | a removed type, with the prefix `!`, of a type of TR776-SUB-009 item 1 | `degraded` | each key, when the item has a default of the type in 26.3 |
| 776 | TR776-SUB-009 item 3 | a side of `minecraft:pot_decorations` | `degraded` | each side with a count other than 1 or with a patch that is not empty |
| 776 | TR776-SUB-009 item 5, TR776-CFG-004 item 2 | a direct instrument | `degraded` | each `durability_damage` other than 0 that the hop removes, and each use duration of 0 |
| 776 | TR776-SUB-009 item 6 | the Boolean "directional particles" of `minecraft:teleport_randomly` | `degraded` | each value `false` |
| 776 | TR776-SUB-009 item 8, TR776-CFG-004 item 10 | a `minecraft:potion_contents` predicate of a block predicate or of an item predicate, also in an enchantment body | `degraded` | each predicate that loses `effects` or that the hop removes |
| 776 | TR776-SUB-010 | a display `minecraft:only_with_component` of a type of TR776-SUB-009 item 1 | `degraded` | each display |
| 776 | TR776-PLAY-006 | the particles over the limit of an emulation | `degraded` | each 26.3 packet with such particles |
| 776 | TR776-PLAY-003 | `entity_position_sync` with a stepped path and no step | `dropped` | each packet |
| 776 | TR776-PLAY-007 | `animate` with an action of 26.3 that has no 26.2 action | `dropped` | each packet |
| 776 | TR776-PLAY-008 | the level events 1053, 1054 and 2014 to 2020 | `dropped` | each packet |
| 776 | TR776-PLAY-009 | `add_transient_block`, and `post_effects` in CONFIGURATION and in PLAY | `dropped` | each packet |
| 776 | TR776-PLAY-012 | `debug/block_value`, `debug/chunk_value`, `debug/entity_value` and `debug/event` | `dropped` | each packet |
| 776 | TR776-ENT-002 | `set_entity_data` with no value after the removal of the serializer 43 | `dropped` | each packet |
| 776 | TR776-SB-001 | a `swing` of the main hand after a use or a drop, and a `swing` of the off hand | none | the 26.3 server swings the arm itself |
| 776 | TR776-SB-002 | an `accept_teleportation` that repeats the id whose answer is due | `dropped` | each repeated packet |
| 776 | TR776-SB-002 | a held `accept_teleportation` that another accept replaces | `dropped` | each replaced packet |
| 776 | TR776-SB-002 | a `move_player_pos_rot` that answers an `accept_teleportation` | none | the server makes the same result from the accept |
| 776 | TR776-SB-005 | `minecraft:map_color` in a stack from the client | `pruned` | each value and each removed type |
| 775 to 777 | `translation-nbt.md`, TRN-NBT-004 | a value in NBT with no valid form, in a stack from the client | `pruned` | each removed holder; its values add nothing |
| 777 | TR777-CFG-002 | the registry data of `minecraft:block_sound_set` and `minecraft:dispense_behavior` | `pruned` | each registry |
| 777 | TR777-CFG-004 item 3 | an environment attribute of 26.4 only in an attribute map | `pruned` | each attribute |
| 777 | TR777-CFG-005 | the tags of a registry that 26.3 does not have | `pruned` | each registry |
| 777 | TR777-CFG-005 | a tag entry with a source-only key | `pruned` | each entry |
| 777 | TR777-SUB-006 | the Float of a `minecraft:bubble_column_up` or a `minecraft:current_down` particle on the wire | `degraded` | each particle |
| 777 | TR777-SUB-009, TR777-CFG-006, TR777-SUB-011 | a value of `minecraft:dispense_behavior`: in a patch, a compound `components` or a hover | `degraded` | each value |
| 777 | TR777-SUB-009, TR777-CFG-006, TR777-SUB-011 | the removed type `!minecraft:dispense_behavior` | `degraded` | each key; each 26.4 item has a default of this type |
| 777 | TR777-SUB-009 item 2 | `split_lines` of `minecraft:tooltip_display` | `degraded` | each value `false` |
| 777 | TR777-SUB-010 | a display `minecraft:only_with_component` of a source-only type | `degraded` | each display |
| 777 | TR777-SUB-008 | `open_screen` for `minecraft:jukebox`, and each later packet for the container of that screen | `dropped` | each packet |
| 777 | TR777-PLAY-006 | `add_entity_motion` for an entity other than the player of the session | `dropped` | each packet |
| 777 | TR777-PLAY-007 | the map of `transfer` | `degraded` | each packet with a map that is not empty |
| 777 | TR777-PLAY-010 | an entry of `award_stats` with a source-only value | `degraded` | each entry |
| 777 | TR777-PLAY-011 | `debug/block_value`, `debug/chunk_value`, `debug/entity_value` and `debug/event` | `dropped` | each packet |
| 777 | TR777-ENT-002 | `set_entity_data` with only index 19 | `dropped` | each packet |
| 777 | TR777-ENT-002 | index 19 in a `set_entity_data` that the hop sends | `degraded` | each value `true` |
| 777 | TR777-ENT-003 | `set_entity_data` for an id with no kept type, with an index of 19 or more | `dropped` | each packet |
| 777 | TR777-CMD-004 | `commands` in CONFIGURATION | `dropped` | each packet |
| 775 to 777 | `translation-nbt.md`, TRN-NBT-005 | an entry of `minecraft:debug_stick_state` whose block or property the lower version does not have | `degraded` | each entry |
| 775 to 777 | `translation-nbt.md`, TRN-NBT-004 | a component, a hover, a dialog element or a lock with no valid value in NBT | `degraded` | each removed holder; its values add nothing |

- **No drop:** these packets have a changed body and are never dropped: `add_transient_block`
  (TR777-PLAY-011), `chunks_biomes` (TR777-CHK-002) and `level_particles` of 26.3 for the hop 776
  (TR776-SUB-006).
- **Other counters:** these cases add to the other counters of TR777-GEN-004.

| Hop | Rule | Case | Counter |
|-----|------|------|---------|
| 772 to 777 | `translation-claims.md`, TRC-CLM-004 | a never-matching claim that the up hop makes | `resynced` |
| 775, 777 | TR777-ENT-003, TR775-ENT-002 | a spawn over the limit of kept ids | `entity_cap_reached` |
| 777 | TR777-PLAY-006 | `add_entity_motion` for the player of the session, sent as an explosion | `emulated` |

Provenance: `design`. Reason: each row applies the steps of TR777-GEN-004 to the rule that it
cites. Kind: semantic. Confidence: medium.

---

## 2. Configuration

### TR777-CFG-001: Known packs

- **Observer:** the 26.3 client.
- **Core pack:** the core pack of the game has the namespace `minecraft` and the id `core`. Its version
  is the name of the game version, `26.3` or `26.4`. Thus the 26.3 client never has the core pack of 26.4.
- **Offer:** the down hop replaces the core pack of the newer version in `select_known_packs` with
  the core pack of the older version. When the older protocol has more than one release, the offer has
  one core pack for each release, from the oldest to the newest. Each other pack does not change.
- **Answer of the client:** a client answers with each offered pack that it has, with the same
  namespace, id and version. Thus a vanilla client answers with the core pack of its own release.
- **Answer to the server:** the up hop replaces the core pack of a release of the older protocol with
  the core pack of the newer version. When the newer protocol has more than one release, it writes one
  core pack for each release. It removes a core pack with another version, and a second core pack.
- **Bodies:** an entry has no body when these three conditions are true:
  1. The answer that the server gets is equal to its offer, pack by pack.
  2. The entry of the server comes from the core pack, and no other pack overrides it.
  3. The core pack of the client version has an entry with the same key in the same registry.
- **Other bodies:** each other entry has its body, in the form of the client version. Examples are a
  new key of 26.4 (TR777-CFG-002) and an entry of a data pack.
- **Value of an entry without a body:** the client reads the entry from its own core pack. The value
  is that of the client version, also when 26.4 has another value for the same key.
- **Order and tags:** the presence of a body does not change the order of the entries, their ids or
  the tags.
- **Translation:** the down hop reads the body of each entry of the server, also of an entry that it
  sends without a body. The chunk rules need the body of each dimension type (TR777-CHK-004).
- **Server without all bodies:** the steps above need a sender that has the body of each entry. A proxy
  translates the packets of another server and does not have them. For such a user, the down hop does
  not change the offer, and the up hop writes the answer as an empty list. Each entry then has a body.
- **Limit:** an answer with more than 64 packs does not decode (TR777-GEN-003).
- **Count:** when the answer to the server has fewer packs than the answer of the client, each missing
  pack adds 1 to `pruned` (TR777-GEN-004).

Provenance: `source_suggested` for the pack version and the answer of the client, `design` for the
rest. Reason: a client that loads its own vanilla entries shows what a vanilla server of its version
shows. The bodies of about 400 entries are most of the configuration data. The `min_y` and the
`height` of each vanilla dimension type are equal in all versions from 1.21.4 to 26.4, so the chunks
of the server decode. Each tag that a vanilla entry of a client version names is in the tags that the
hops write (TR773-CFG-008 adds the one that is not in 1.21.11). Kind: wire. Confidence: medium.

### TR777-CFG-002: Synchronized registries

- **Observer:** the 26.3 client.
- **Behavior:** the server sends the registry data packets in the order of the target version.
  26.3 has the sound variant before the variant for the cow and for the chicken. 26.4 has the
  variant first.
- **Behavior:** the registries `minecraft:block_sound_set` and `minecraft:dispense_behavior` have
  no form in 26.3. The server sends no registry data packet for them. Each such registry adds 1 to
  `pruned` (TR777-GEN-004).
- **Behavior:** each other synchronized registry of 26.4 has a registry data packet with the same
  entries in the same order. A new key of 26.4 stays in its registry with its body. These keys are
  `minecraft:ice_caves` (biome), `minecraft:cold` (sulfur cube archetype), `minecraft:flurry`
  (jukebox song) and `minecraft:honeycomb` (block transformer).

Provenance: `source_suggested` for the order and the set, `design` for the new keys. Reason: the
same entries keep the ids of each synchronized registry, so an id in a play packet does not
change. Kind: wire. Confidence: medium.

### TR777-CFG-003: What the 26.3 client accepts in a synchronized registry

- **Observer:** the 26.3 client.
- **Behavior:** the 26.3 client builds each synchronized registry from the entries that the server
  sends. It accepts a key that its own pack does not have.
- **Behavior:** the client decodes each body by the form of 26.3. A body that does not decode
  stops the configuration with an error, and the client leaves the server.
- **Behavior:** the client ignores a field of a body that the form of 26.3 does not have.
- **Behavior:** a reference by key to an entry of a static registry must name a key of 26.3. Such a
  reference is, for example, a sound event, an item, a block or a particle type. A key that 26.3
  does not have is an error of the decode.
- **Behavior:** some registries must have one entry or more.
  - These are the variant registries of the wolf, the pig, the frog, the cat, the cow, the
    chicken, the zombie nautilus and the painting.
  - These are also the sound variant registries of the wolf, the pig, the cat, the cow and the
    chicken.
- **Index:** the id of an entry is its position in the registry data packet, from 0.
- **Experiment, a new key:**
  1. Write a data pack with `tools/vanilla-server/experiments/synced-new-key/make_pack.py`. The
     pack adds the biome `minecraft:ice_caves` with the fields of 26.4 that the server sends, and
     a biome tag with this biome. Each tick, a function of the pack fills the biome around each
     player. Then it says a chat line when the biome at the player is `minecraft:ice_caves`.
  2. Put the pack in the world of a vanilla 26.3 server, and start the server with
     `tools/vanilla-server`.
  3. Join with the vanilla 26.3 client of `tools/vanilla-client`. Stay for 100 ticks, then leave.

  Result: the server loads the pack with no error. The client finishes the configuration and
  shows the chat line while it plays. The client logs no error of a registry and no decode error.

Provenance: `source_suggested_black_box_confirmed` for a new key, `source_suggested` for the rest.
Kind: client agreement. Confidence: medium.

### TR777-CFG-004: Changes of a body

- **Observer:** the 26.3 client.
- **Behavior:** the down hop changes each body by these rules. It applies them in each
  synchronized registry.
  1. **Absent sound:** 26.4 makes some sound fields optional. 26.3 requires them. When the field is
     absent, the down hop writes `minecraft:intentionally_empty`. In 26.3, this sound event plays
     nothing. The fields are the sounds of each sound variant and the sounds of the sulfur cube
     archetype. The sound of a block transformer stays absent, because 26.3 has a default of no
     sound for it.
  2. **Source-only sound:** a sound key of TR777-SUB-005 maps to its substitute. Another
     source-only sound key becomes the direct form of a sound event: a compound with the String
     `sound_id` and no range. The 26.3 client then plays nothing, unless a resource pack has that
     sound. The value of `sound_id` in a direct form of the body stays.
  3. **Source-only environment attribute:** the down hop removes each attribute that 26.3 does not
     have from each attribute map of a body. In 26.4, this is `minecraft:visual/has_sky_occluder`.
     In 26.3, an unknown attribute key is an error of the decode. Each removed attribute adds 1 to
     `pruned` (TR777-GEN-004).
  4. **Fluid state predicate:** 26.4 has one fluid for water and the property `source`. 26.3 has the
     still fluid and the flowing fluid. A fluid predicate with `source` = `true` keeps the still
     fluid only, and loses the property. With `source` = `false`, it keeps the flowing fluid only,
     and loses the property.
  5. **Source-only key of a static registry:** each other reference by key maps by section 3. The
     down hop finds such a reference by its value, as TR777-CFG-006 states.
- **Behavior:** the down hop keeps each other field. It keeps a field that only 26.4 has, because
  the 26.3 client ignores it (TR777-CFG-003). An example is `location_based_effects` of the sulfur
  cube archetype.
- **Not on the network:** the 26.4 server does not send a body field that is not syncable. An
  example is the natural mob spawns of a biome. The down hop does not add such a field.

Provenance: `source_suggested` for the forms, `design` for the changes. Reason: each change is the
nearest 26.3 form with the same meaning for the client. Kind: wire. Confidence: medium.

### TR777-CFG-005: Tags

- **Observer:** the 26.3 client.
- **Behavior:** the update tags packet of the down hop has no registry that 26.3 does not have. The
  26.3 client stops with an error on a tag of an unknown static registry. These registries are
  `minecraft:block_sound_set`, `minecraft:dispense_behavior`,
  `minecraft:command_suggestion_type`, `minecraft:dispense_behavior_type` and
  `minecraft:rule_test_type`.
- **Unknown registry:** the down hop keeps a registry that neither version names. It sends the
  tags of that registry with no change, and it adds to no counter.
- **Behavior:** each tag of each other registry keeps its name. Each entry maps by a join by key.
  The down hop removes an entry with a source-only key. It does not put the substitute in the
  tag. Then each 26.3 block keeps the tags that 26.4 gives to the same block.
- **Fluid:** each 26.4 water entry gives `minecraft:water` and `minecraft:flowing_water`. Each 26.4
  lava entry gives `minecraft:lava` and `minecraft:flowing_lava`.
- **Tags that only 26.3 has:** the down hop adds two entity type tags.
  - `minecraft:freeze_immune_entity_types` has the entries of `minecraft:immune_to_freezing`.
  - `minecraft:ignores_poison_and_regen` has each entry that is in both
    `minecraft:immune_to_poison` and `minecraft:immune_to_regeneration`.
- **Order:** the entries of a tag keep their order. A repeated id stays once, at its first place.
- **Tags in a body:** a body can name a tag, for example `#minecraft:sulfur_cube_archetype/cold`.
  The update tags packet must have each such tag.
- **Both states:** the rule applies to the update tags packet in CONFIGURATION and in PLAY.
- **Count:** the tags of each removed registry add 1 to `pruned`. Each removed entry adds 1 to
  `pruned` (TR777-GEN-004).

Provenance: `source_suggested` for the client error and the renamed tags, `design` for the
contents. Reason: the 26.3 client predicts with the tags of its blocks, so a substitute must not
change them. Kind: wire. Confidence: medium.

### TR777-CFG-006: References by key in NBT

- **Observer:** the 26.3 client.
- **Scope:** each body of TR777-CFG-004 and each NBT value of TR777-CHK-003. These values name an
  entry by a String key, not by a numeric id. The down hop does not know the field of each String,
  so it finds a reference by its value.
- **Shapes first:** an item stack, an item predicate, a text and a dialog in such a value map by
  their shape, by `translation-nbt.md`, TRN-NBT-001. The values of TRN-NBT-002 never change. This rule
  applies to each other String, and it does not look in these shapes.
- **Mapped set:** the source-only keys of `minecraft:block`, `minecraft:item`,
  `minecraft:entity_type`, `minecraft:sound_event`, `minecraft:particle_type`,
  `minecraft:mob_effect` and `minecraft:potion`.
- **Behavior:** a String value that is a key of the mapped set maps to its substitute (section 3).
  This applies to a String in a compound and to a String element of a list.
- **Key with no namespace:** `translation-nbt.md`, TRN-NBT-007, gives the places where such a String
  is a reference. The map by value finds only a full key.
- **Same substitute:** a key can be in more than one registry of the mapped set. Each block key is
  also an item key, and both map to the same key (TR777-SUB-003). `minecraft:ice_ball` is an item
  and an entity type, and both map to `minecraft:snowball`.
- **One conflict:** `minecraft:freezing` is a particle type, a status effect and a potion.
  - As the value of a field `type`, it is a particle type. It maps to `minecraft:snowflake`.
  - Each other `minecraft:freezing` maps to `minecraft:slowness`. The status effect and the potion
    have this same substitute (TR777-SUB-007).
- **Not mapped:** the down hop never maps by value a key of a registry out of the mapped set. Some
  such keys are keys of 26.3 in another registry, with a meaning there. Examples:
  `minecraft:jukebox` is a source-only menu and a 26.3 block. `minecraft:all_of`,
  `minecraft:any_of` and `minecraft:not` are source-only rule test types and 26.3 block predicate types.
- **Sound with no substitute:** TR777-CFG-004, item 2, gives the direct form. In a list, the down
  hop then writes each element of that list in the direct form. The direct form of a 26.3 key plays
  the sound of that key.
- **Key of a compound:** in a compound `components`, the key `minecraft:dispense_behavior` or
  `!minecraft:dispense_behavior` is a source-only data component type. The down hop removes it with
  its value. An attribute key follows TR777-CFG-004, item 3.
- **Count of a compound key:** each removed key adds 1 to `degraded`, with the condition of
  TR777-GEN-004, item "Same meaning". The item of the stack gives the defaults.
- **Block state:** a compound with a String `Name` and an optional compound `Properties` is a block
  state. `Name` maps by TR777-SUB-002. The down hop removes each property that the 26.3 block does
  not have. A property that only 26.3 has stays absent, and the client takes its default.
- **Postcondition:** no reference by key to a key of the mapped set reaches the 26.3 client. The
  value of `sound_id` in a direct form is not a reference by key, and it can keep a 26.4 key. A
  String in a value of `translation-nbt.md`, TRN-NBT-002, is also not a reference by key. It can be
  equal to a key of the mapped set, and it reaches the client with no change.

Provenance: `source_suggested` for the sets (the two version reports) and for the forms of a sound
and a block state, `design` for the map. Reason: a 26.3 client stops on a key that 26.3 does not
have, and a map by value of a valid 26.3 key changes the meaning of a body. Kind: wire. Confidence:
medium.

---

## 3. Substitutes and changed values

### TR777-SUB-001: Block states

- **Observer:** the 26.3 client and a player.
- **Behavior:** a 26.4 block state of a block with a key of 26.3 maps to the 26.3 state of the same
  block. Each property with the same name keeps its value.
- **Behavior:** a property that only 26.4 has is dropped. In 26.4, this is `playlist_mode` of
  `minecraft:jukebox`.
- **Behavior:** a property that only 26.3 has takes its 26.3 default value.
- **Behavior:** a kept property can have a 26.4 value that the same property of the 26.3 block
  does not have. That property then takes its 26.3 default value, as a property that only 26.3
  has. The other properties keep their values. In 26.4, no kept property of a block of 26.3 or of
  a substitute of TR777-SUB-002 has such a value.
- **Serverbound:** no serverbound packet of 26.3 carries a block state id. Thus the up hop never
  maps a state, and `playlist_mode` needs no value from the client.
- **Behavior:** a block with a source-only key maps to the substitute block of TR777-SUB-002. The
  state then maps by the same property rules.
- **Required of a substitute block:** the same collision shape, the same friction, the same answer
  to "is air" and the same fluid. The 26.3 client predicts the movement of the player with these
  values. TR777-SUB-002 names the one substitute that does not meet this requirement, and its
  result for a player.
- **Preferred, in this order:**
  1. The same mineable tags and the same flag "needs the correct tool for drops". The 26.3 client
     predicts the break time with them.
  2. A destroy time of the substitute that is at least 0.7 times the destroy time of the 26.4
     block. Then the client never finishes a dig before 0.7 of the server progress, and the
     server breaks the block at once (`block-breaking.md`, BRK-SRV-008).
  3. The nearest destroy time.
  4. The nearest look.
- **Missed preference:** when the client finishes a dig before 0.7 of the server progress, the
  server makes a delayed break (`block-breaking.md`, BRK-SRV-009). The block can show again on the
  client until the server breaks it.

Provenance: `design`. Reason: the client predicts collisions, friction and break time, so a
different value gives the player a setback or a block that comes back. A value that the 26.3
client does not have gives no state id, and the default gives a valid state of the same block.
Kind: semantic. Confidence: medium.

### TR777-SUB-002: Override list of blocks

- **Observer:** the 26.3 client and a player.
- **Behavior:** each 26.4 block in the first column maps to the 26.3 block in the second column.
  The destroy time is the hardness of the block in the block definitions of each version.

| 26.4 block | Substitute in 26.3 | Destroy time, 26.4 to 26.3 | Properties |
|------------|--------------------|----------------------------|------------|
| `minecraft:brittle_ice` | `minecraft:ice` | 0.5 to 0.5 | `age` is dropped |
| `minecraft:ice_crystal` | `minecraft:amethyst_cluster` | 1.5 to 1.5 | all stay |
| `minecraft:icicle` | `minecraft:pointed_dripstone` | 0.5 to 1.5 | `attached` is dropped |
| `minecraft:snow_bricks` | `minecraft:clay` | 0.6 to 0.6 | none |
| `minecraft:snow_brick_slab` | `minecraft:polished_diorite_slab` | 0.6 to 1.5 | all stay |
| `minecraft:snow_brick_stairs` | `minecraft:quartz_stairs` | 0.6 to 0.8 | all stay |
| `minecraft:snow_brick_wall` | `minecraft:sandstone_wall` | 0.6 to 0.8 | all stay |
| `minecraft:packed_ice_bricks` | `minecraft:calcite` | 0.5 to 0.75 | none |
| `minecraft:chiseled_packed_ice` | `minecraft:calcite` | 0.5 to 0.75 | none |
| `minecraft:packed_ice_brick_slab` | `minecraft:polished_diorite_slab` | 0.5 to 1.5 | all stay |
| `minecraft:packed_ice_brick_stairs` | `minecraft:quartz_stairs` | 0.5 to 0.8 | all stay |
| `minecraft:packed_ice_brick_wall` | `minecraft:sandstone_wall` | 0.5 to 0.8 | all stay |
| `minecraft:calcite_pillar` | `minecraft:quartz_pillar` | 0.75 to 0.8 | all stay |
| `minecraft:calcite_slab` | `minecraft:polished_diorite_slab` | 0.75 to 1.5 | all stay |
| `minecraft:calcite_stairs` | `minecraft:quartz_stairs` | 0.75 to 0.8 | all stay |
| `minecraft:calcite_wall` | `minecraft:sandstone_wall` | 0.75 to 0.8 | all stay |
| `minecraft:polished_calcite` | `minecraft:calcite` | 0.75 to 0.75 | none |
| `minecraft:polished_calcite_slab` | `minecraft:polished_diorite_slab` | 0.75 to 1.5 | all stay |
| `minecraft:polished_calcite_stairs` | `minecraft:quartz_stairs` | 0.75 to 0.8 | all stay |
| `minecraft:polished_calcite_wall` | `minecraft:sandstone_wall` | 0.75 to 0.8 | all stay |
| `minecraft:polished_calcite_bricks` | `minecraft:quartz_bricks` | 0.75 to 0.8 | none |
| `minecraft:polished_calcite_brick_slab` | `minecraft:polished_diorite_slab` | 0.75 to 1.5 | all stay |
| `minecraft:polished_calcite_brick_stairs` | `minecraft:quartz_stairs` | 0.75 to 0.8 | all stay |
| `minecraft:polished_calcite_brick_wall` | `minecraft:sandstone_wall` | 0.75 to 0.8 | all stay |
| `minecraft:chiseled_soulshale` | `minecraft:chiseled_nether_bricks` | 2.0 to 2.0 | none |

- **Kept values:** each value of a kept property is also a value of that property in the
  substitute.
- **Missed requirement:** no 26.3 block state has the collision shape and the outline of each
  state of `minecraft:icicle`. Each icicle box has no offset (experiment "icicle shapes").
  `minecraft:pointed_dripstone` and `minecraft:sulfur_spike` have boxes of the same size for each
  `thickness` and `vertical_direction`. The 26.3 client moves each box of these two blocks by a
  horizontal offset. The offset comes from the position of the block, and each block of one
  column has the same offset. On each horizontal axis, the offset is from 0.27 to 2 pixels, and it
  is never 0. Each moved box stays in the cube of its block, because the widest box goes from 2 to
  14 pixels.
- **Choice:** `minecraft:pointed_dripstone` stays the substitute. `minecraft:sulfur_spike` has the
  same boxes and the same destroy time, and its look is not nearer.
- **Rejected candidates:**
  - `minecraft:chorus_plant` with `up` and `down` true and the other four sides false has the box
    of the thickness `middle`. No 26.3 block state has the box of the other four thicknesses.
    A chorus plant has no `waterlogged`.
  - A larger shape that contains the icicle box, such as a full block, is not nearer. It is up to
    5 pixels larger on each horizontal side, and it closes gaps that are open on the server. The
    box of the dripstone has the same size and moves by at most 2 pixels.
- **Accepted degradation:** the server checks the movement of each player with the icicle box,
  which has no offset (`movement-checks.md`). It does not change a check for a 26.3 client.
- **Result for a player:** the 26.3 client shows the outline of an icicle with the moved box, and
  predicts the collision with it. The difference to the icicle box is 0.017 to 0.125 blocks on
  each horizontal axis. This is more than the default `offset_threshold` of 0.001 blocks
  (MVC-PRED-009). Thus a setback can occur in these motions:
  1. The player walks or jumps against the side of an icicle, and the moved box is nearer to the
     player than the icicle box. The client stops before the position that the server predicts.
     In predicted mode, this is a violation of the offset check. An offset of 0.1 blocks or more,
     the default `instant_setback_offset`, gives a setback at once. A smaller offset adds to the
     buffer, and the buffer can reach its limit while the player pushes against the icicle
     (MVC-RSP-004). In coarse mode, no setback occurs.
  2. The player walks or jumps against the side of an icicle, and the moved box is farther from
     the player than the icicle box. The player enters the icicle box. The collision check
     (MVC-CHK-005) then gives a setback at once, in predicted mode and in coarse mode.
  3. The player lands near the edge of the top of an icicle, or hits the bottom of a tip with the
     head near its edge. The client and the server can disagree on the collision. The responses
     of items 1 and 2 apply.
- **Missed preferences:** these rows do not meet each preference of TR777-SUB-001.
  - `minecraft:icicle` needs no tool, and `minecraft:pointed_dripstone` breaks three times slower.
    No 26.3 block has the shape of the icicle and its destroy time.
  - The snow brick slab, stairs and wall are mineable with a shovel. No 26.3 slab, stairs or wall
    is. A dig with a pickaxe can thus be a delayed break. A dig with a shovel is slower on the
    client.
  - `minecraft:snow_bricks` needs the correct tool for drops, and `minecraft:clay` does not. A dig
    with the hand can thus be a delayed break.
  - `minecraft:chiseled_soulshale` needs no tool for drops, and its substitute does. The dig of
    the client is thus slower with the hand, and never a delayed break.
  - `minecraft:ice` has no age, so the 26.3 player does not see the cracks of brittle ice.
  - No 26.3 slab has a destroy time below 1.5. `minecraft:polished_diorite_slab` has 1.5, a white
    look, the pickaxe and the flag "needs the correct tool for drops". The five 26.4 slabs also
    need the correct tool. Their destroy times are 0.5 to 0.75.
  - The calcite and packed ice slabs are mineable with a pickaxe, as the substitute. With the hand
    or a pickaxe, a dig on the 26.3 client takes 2 to 3 times longer than on the server, and it is
    never a delayed break. The same applies to the snow brick slab with the hand. The snow brick
    slab with a pickaxe or a shovel follows the bullet of the snow brick blocks above.
- **Light:** the client computes the light of a block that changes. `minecraft:ice_crystal` gives
  light 4. `minecraft:amethyst_cluster` gives light 5. The 26.3 client thus shows a little more
  light near such a block after a change.

- **Experiment, block facts:** for each state of each row, the 26.4 state and its substitute have
  the destroy times and the flags "needs the correct tool for drops" of the table and of "Missed
  preferences". They have the same friction, speed factor and jump factor. Their collision boxes
  are the same, except each state of `minecraft:icicle`. There, the boxes have the same size, and
  the box of the dripstone is 2 pixels lower in `x` and in `z` at the position `(0, 0, 0)`. Each
  substitute state is a valid 26.3 state, so each kept value is a value of the substitute.
- **Experiment, icicle shapes:** in 26.4, each icicle state has one box, and its outline is the
  same box. The box goes from `5` to `11` pixels in `x` and `z` for the thicknesses `tip_merge`
  and `tip`, from `4` to `12` for `frustum`, from `3` to `13` for `middle` and from `2` to `14` for
  `base`. In `y`, it goes from `0` to `16`, except for `tip`: from `0` to `11` with the tip up,
  and from `5` to `16` with the tip down. `attached` and `waterlogged` do not change the box.
- **Experiment, shape search:** no 26.3 block state has, at `(0, 0, 0)`, the collision box and the
  outline of an icicle thickness, except `minecraft:chorus_plant` for `middle`. For each value of
  `thickness`, `vertical_direction` and `waterlogged`, the dripstone and the sulfur spike have the
  icicle box 2 pixels lower in `x` and in `z`, as collision box and as outline. The post of a
  wall has the outline of `frustum`, but its collision box is 24 pixels high.
- **Experiment, offset:** at 17 positions, the dripstone with the thickness `base` has the `base`
  box of the icicle moved in `x` and in `z`. The moves on each axis are 2, about 1.867, 1.333, 0.8
  and 0.267 pixels, in both directions. Two positions in one column have the same move. The
  collision box and the outline are the same box.

Provenance: `source_suggested_black_box_confirmed` (block facts, icicle shapes, shape search,
offset) for the destroy times, the flags, the collision shapes, the outlines, the offset and the
kept values, `source_suggested` for the tags, `design` for the choices and the accepted
degradation. The setbacks follow from the rules of `movement-checks.md`. Reason: each substitute
other than the icicle meets the requirements of TR777-SUB-001, and each substitute meets the most
preferences that a 26.3 block allows. The dripstone is the nearest shape that a 26.3 block has.
The server checks each client with the same model of the world. Kind: semantic. Confidence:
medium.

### TR777-SUB-003: Items

- **Observer:** the 26.3 client and a player.
- **Behavior:** an item with a key of 26.3 keeps its key.
- **Block items:** the item of a block of TR777-SUB-002 maps to the item of the substitute block.
- **Other items:**

| 26.4 item | Substitute in 26.3 |
|-----------|--------------------|
| `minecraft:frostbite_spawn_egg` | `minecraft:zombie_spawn_egg` |
| `minecraft:ice_ball` | `minecraft:snowball` |
| `minecraft:music_disc_flurry` | `minecraft:music_disc_13` |

- **Components:** the client takes the default components from the substitute item. The patch of
  the stack maps by TR777-SUB-009. Thus the name, the model and the tooltip of a substitute item
  are those of the substitute.
- **Cooldown group:** the group of `cooldown` and of a stack maps by `translation-nbt.md`,
  TRN-NBT-006.

Provenance: `design`. Reason: the 26.3 client has no model and no name for a new item. Kind:
semantic. Confidence: medium.

### TR777-SUB-004: Entity types

| 26.4 entity type | Substitute in 26.3 |
|------------------|--------------------|
| `minecraft:frostbite` | `minecraft:zombie` |
| `minecraft:ice_ball` | `minecraft:snowball` |

- **Behavior:** each other entity type keeps its key. The entity data of a substitute follows
  TR777-ENT-002.

Provenance: `design`. Reason: each substitute has the entity data layout of the 26.4 type in 26.3,
after TR777-ENT-002. Kind: semantic. Confidence: medium.

### TR777-SUB-005: Sound events

- **Observer:** a player.
- **Behavior:** a sound event key of 26.3 keeps its key. 26.4 removed
  `minecraft:intentionally_empty`. The 26.4 server thus never sends it.
- **Override list:** a source-only sound key in the first column maps to the key of the second
  column. `<e>` is the last part of the key, and it is the same in both columns.

| 26.4 sound | Substitute in 26.3 | Values of `<e>` |
|------------|--------------------|-----------------|
| `block.ice.<e>`, `block.packed_ice.<e>`, `block.blue_ice.<e>`, `block.frosted_ice.<e>`, `block.brittle_ice.<e>` | `block.glass.<e>` | `break`, `fall`, `hit`, `place`, `step` |
| `block.brittle_ice.crack` | `block.glass.break` | |
| `block.ice_crystal.<e>` | `block.amethyst_cluster.<e>` | `break`, `fall`, `hit`, `place`, `step` |
| `block.icicle.<e>` | `block.pointed_dripstone.<e>` | `break`, `fall`, `hit`, `place`, `step`, `land` |
| `block.chiseled_soulshale.<e>` | `block.nether_bricks.<e>` | `break`, `fall`, `hit`, `place`, `step` |
| `entity.frostbite.<e>` | `entity.zombie.<e>` | `ambient`, `death`, `hurt`, `step` |
| `entity.frostbite.throw`, `entity.ice_ball.throw` | `entity.snowball.throw` | |
| `entity.frostbite.converted_to_zombie`, `entity.drowned.converted_to_zombie` | `entity.husk.converted_to_zombie` | |
| `entity.zombie.converted_to_frostbite` | `entity.zombie.converted_to_drowned` | |
| `entity.parrot.imitate.frostbite` | `entity.parrot.imitate.zombie` | |
| `entity.chicken_picky.step` | `entity.chicken.step` | |

- **Namespace:** each key of the table is in the namespace `minecraft`.
- **Ice blocks:** in 26.3, the ice blocks use the sounds of glass. Thus the first row gives the
  sounds that a 26.3 player knows.
- **Other source-only sounds:** a sound packet carries the direct form of the sound event, with the
  26.4 key. The 26.3 client then plays nothing, unless a resource pack has that sound. Examples:
  `block.ice.ambient`, `entity.ice_ball.break`, `music_disc.flurry`.

Provenance: `source_suggested` for the glass sounds of 26.3, `design` for the table. Reason: the
substitute is the sound of the substitute block or entity. Kind: semantic. Confidence: medium.

### TR777-SUB-006: Particles

- **Observer:** a player.
- **Behavior:** a particle type of 26.3 keeps its key. The options of the particle map each block
  state, item stack and other id by section 3.
- **Changed options:** `minecraft:bubble_column_up` and `minecraft:current_down` have one Float
  option in 26.4: a chance and a radius. They have no option in 26.3. The down hop removes the
  Float. Each removed Float adds 1 to `degraded` (TR777-GEN-004, step 6).
  - On the wire, the option is 4 bytes, one big-endian Float, directly after the particle type id.
    The particle has no other option byte. The down hop removes these 4 bytes.
  - In NBT, the options are the fields `pop_chance` (optional, from 0 to 1) and `radius`
    (not negative). The 26.3 particle has no field, and the 26.3 client ignores a field. The down
    hop keeps them.
- **Source-only type:** `minecraft:freezing` maps to `minecraft:snowflake`. Both have no option.
- **Other options:** the option of each other particle type has the same form in both versions.

Provenance: `source_suggested` for the options, `design` for the substitute. Reason: the snowflake
particle is the 26.3 particle nearest to the look of freezing. Kind: wire. Confidence: medium.

### TR777-SUB-007: Status effects and potions

- **Observer:** a player.
- **Behavior:** the status effect `minecraft:freezing` maps to `minecraft:slowness`. Both are
  harmful effects. The client shows the icon and the name of slowness.
- **Behavior:** the potion `minecraft:freezing` maps to `minecraft:slowness`. The potion
  `minecraft:long_freezing` maps to `minecraft:long_slowness`.
- **Behavior:** the ids of the other effects and potions do not change.

Provenance: `design`. Reason: the client shows a status effect only as an icon, a name and a
time. Kind: semantic. Confidence: low.

### TR777-SUB-008: Menus

- **Observer:** a player.
- **Behavior:** the menu `minecraft:jukebox` has no form in 26.3. The down hop does not send an
  `open_screen` packet for it, or a later packet for the container of that screen. Each such packet
  adds 1 to `dropped` (TR777-GEN-004).
- **End:** at the change to CONFIGURATION, the down hop forgets each window of a jukebox.
- **Result:** the 26.3 player does not see the screen of a jukebox. Each other menu keeps its key.

Provenance: `design`. Reason: no menu of 26.3 has the slots of the jukebox menu. Kind: semantic.
Confidence: medium.

### TR777-SUB-009: Item components

- **Observer:** the 26.3 client.
- **Behavior:** the down hop changes the patch of each item stack.
  1. It removes `minecraft:dispense_behavior`. 26.3 has no such component.
  2. `minecraft:tooltip_display` loses its first Boolean, `split_lines`.
  3. `minecraft:consumable`: an absent sound becomes `minecraft:intentionally_empty`. A present
     sound maps by TR777-SUB-005.
  4. `minecraft:equippable`: an absent equip sound or shearing sound becomes
     `minecraft:intentionally_empty`. A present sound maps by TR777-SUB-005.
  5. Each id of a static registry in a component maps by section 3. Examples: the block of a block
     predicate, the entity type of entity data, the potion of potion contents, the status effect of
     a custom effect. The block keys of `minecraft:debug_stick_state` map by `translation-nbt.md`,
     TRN-NBT-005.
  6. A sound in a component, also in a list of sounds, maps by TR777-SUB-005. A source-only sound
     with no substitute is sent in the direct form, with its 26.4 key.
  7. The NBT of entity data and of block entity data in a component maps by TR777-CFG-006. The
     NBT of custom data stays (`translation-nbt.md`, TRN-NBT-002).
- **Removed entries:** the patch also has a list of removed component types. The down hop maps
  each type by a join by key, and removes `minecraft:dispense_behavior` from this list.
- **Count:** these changes add 1 to `degraded` (TR777-GEN-004), at each depth:
  - each value of `minecraft:dispense_behavior` that the down hop removes;
  - each removed type `minecraft:dispense_behavior`, because each 26.4 item has a default of this
    type (TR777-GEN-004, item "Same meaning");
  - each `split_lines` of `minecraft:tooltip_display` with the value `false`. The value `true` is
    the default of 26.4, and the up hop writes it for each 26.3 stack (TR777-SB-002).

  Items 3 to 7 add to no loss counter. An absent sound and `minecraft:intentionally_empty` have the
  same meaning. TR777-SB-005 states the inverse of items 3 and 4 in NBT.
- **Behavior:** the ids of the components map by a join by key.
- **Behavior:** the other components have the same form in both versions.

- **Experiment, component encode:** the wire bytes of the sampled values differ between 26.3 and
  26.4 only in registry ids and in items 2 to 4. A `minecraft:tooltip_display` with
  `hide_tooltip` = `false` and one hidden component is `00 01 0b` in 26.3, and `01 00 01 0b` in
  26.4. In 26.4, a `minecraft:consumable` with no sound
  key has no sound. In 26.3, the same JSON gives the sound `minecraft:entity.generic.eat`.

Provenance: `source_suggested_black_box_confirmed` (component encode) for the forms of the sampled
values, `source_suggested` for the other forms, `design` for the empty sound. Reason: in 26.4, an
absent sound plays nothing, and `minecraft:intentionally_empty` plays nothing in 26.3. Kind: wire.
Confidence: medium.

### TR777-SUB-010: Slot displays

- **Observer:** a player, in the recipe book, the stonecutter and the ghost recipe.
- **Packets:** `recipe_book_add`, `place_ghost_recipe` and `update_recipes` carry slot displays,
  recipe displays and item sets. Their layouts and the ids of the display types are the same in
  both versions. The down hop sends each of these packets with the changes of this rule.
- **Item set:** a VarInt `n` first. When `n` is 0, a tag key follows. The tag key stays, because
  each tag keeps its name (TR777-CFG-005). When `n` is more than 0, `n - 1` item ids follow. Each
  id maps by TR777-SUB-003. An ingredient of a recipe is an item set.
- **Recipe display:** a VarInt id of `minecraft:recipe_display`, then the fields of that type.

| Recipe display | Fields, in order |
|----------------|------------------|
| `minecraft:crafting_shapeless` | a list of slot displays, the result, the station |
| `minecraft:crafting_shaped` | the width as a VarInt, the height as a VarInt, a list of slot displays, the result, the station |
| `minecraft:furnace` | the ingredient, the fuel, the result, the station, the time as a VarInt, the experience as a Float |
| `minecraft:stonecutter` | the input, the result, the station |
| `minecraft:smithing` | the template, the base, the addition, the result, the station |

- **Slot display:** a VarInt id of `minecraft:slot_display`, then the fields of that type. Each
  field that the recipe table does not name as a VarInt or a Float is a slot display.

| Slot display | Fields, in order | Change of the down hop |
|--------------|------------------|------------------------|
| `minecraft:empty`, `minecraft:any_fuel` | none | none |
| `minecraft:with_any_potion` | a slot display | none |
| `minecraft:only_with_component` | a slot display, a data component type id | see below |
| `minecraft:item` | an item id | the id maps by TR777-SUB-003 |
| `minecraft:item_stack` | an item id, a VarInt count, a component patch | the id maps by TR777-SUB-003; the patch, with its removed types, maps by TR777-SUB-009 |
| `minecraft:tag` | an item set | as "Item set" |
| `minecraft:dyed` | two slot displays | none |
| `minecraft:smithing_trim` | two slot displays, a trim pattern | none; the pattern is an entry of a synchronized registry or its body |
| `minecraft:with_remainder` | two slot displays | none |
| `minecraft:composite` | a list of slot displays | none |

- **Display with a component:** the type id maps by a join by key. When the type is source-only,
  the down hop writes its slot display in place of this display. This adds 1 to `degraded`.
  In 26.4, `minecraft:dispense_behavior` is the only source-only type.
- **Nested displays:** each nested display maps by the same rule, at each depth.
- **`place_ghost_recipe`:** a VarInt container id and one recipe display.

Provenance: `source_suggested` for the layouts, `design` for the map. Reason: the inner slot
display is the nearest display that a 26.3 client can show. Kind: wire. Confidence: medium.

### TR777-SUB-011: Hover of a text

- **Observer:** the 26.3 client and a player.
- **Form:** the forms of a hover are those of `translation-775.md`, TR775-SUB-015. They are the
  same in 26.4 and in 26.3.
- **26.3 client:** it closes the session with a protocol error on these values of a hover:
  - a source-only key in `id` of `show_item` or `show_entity`;
  - a component type in `components` that 26.3 does not have.
- **Behavior:** the down hop maps each hover by its field. It never maps a String of a text by its
  value.
  1. `id` of `show_item` maps by TR777-SUB-003.
  2. `components` of `show_item` maps by `translation-nbt.md`, TRN-NBT-001, with the changes of
     TR777-SUB-009. Thus the key `minecraft:dispense_behavior` is removed with its value. This
     type has no network form, but a hover item has the NBT form, which can hold it.
  3. `id` of `show_entity` maps by TR777-SUB-004.
- **No substitute:** each source-only key of `minecraft:item` and `minecraft:entity_type` has a
  substitute (TR777-GEN-003, complete tables). Thus a source-only key never removes a hover. A
  component or a hover with no valid value goes away by `translation-nbt.md`, TRN-NBT-004.
- **Count:** each key that the down hop removes from `components` of `show_item` adds 1 to
  `degraded`, with the condition of TR777-GEN-004, item "Same meaning". The defaults are those of
  `assets/mcrs/protocol_translation/778/item_defaults.json`. Each 26.4 item has a default value of
  `minecraft:dispense_behavior`. Thus each removal of `minecraft:dispense_behavior` and of
  `!minecraft:dispense_behavior` adds 1.
- **Text in a stack:** the rule and its count apply also to each text in a component of an item
  stack in the network form, at each depth (TR775-SUB-016, table "Components").
- **Other fields, depth, styles, chat and place:** as TR775-SUB-015. The places are those of
  `translation-775.md`, TR775-SUB-016. The texts of `minecraft:sign_text_front` and
  `minecraft:sign_text_back` are such places in this hop. A text in an NBT value of TR777-CFG-006
  maps by this rule also.
- **Result for a player:** the tooltip of the hover shows the substitute. The 26.3 client shows
  the key of the name of a new item or entity, for example `item.minecraft.ice_ball`.
- **Experiment, hover:** run `run.sh` of `tools/vanilla-server/experiments/translation-776/` for
  26.4 with `commands-hover-778.txt` of `translation-775/`. The console gives the bot an ice ball
  and summons a frostbite, which kills the bot. Decode the NBT of each `system_chat`. Result:
  - `show_item` has `id` `minecraft:ice_ball` and no `count`;
  - `show_entity` has `id` `minecraft:frostbite`, `uuid` and `name`.
- **Experiment, hover injection:** as the experiment of `translation-775.md` with the same name,
  for the 26.3 client. The 26.3 client stays in the session after a hover with
  `minecraft:snowball` or `minecraft:zombie`. It closes the session on a hover with
  `minecraft:ice_ball`, `minecraft:frostbite` or a component `minecraft:dispense_behavior`.
- **Experiment, carrier injection and login reason:** as the experiments of `translation-775.md`
  with the same names, for the 26.3 client, with the source-only key `minecraft:ice_ball`. The
  26.3 client closes the session in each place of TR775-SUB-016, item "Experiment, carrier
  injection", also in `minecraft:sign_text_front` and `minecraft:sign_text_back`. In
  `login_disconnect`, it shows a decode error in place of the reason.

Provenance: `black_box_confirmed` (hover, hover injection, carrier injection, login reason) for
the forms, the places and the close of the 26.3 client, `design` for the map by field and the
count. Reason: a map by value changes the text that a player reads. The field of a hover gives its
registry. The reason of TR775-SUB-015 applies to the count. Kind: wire. Confidence: high.

---

## 4. Chunk data

### TR777-CHK-001: Block states of a section

- **Observer:** the 26.3 client.
- **Behavior:** the block state container has the same layout in both versions. Each palette entry
  and each global id maps by TR777-SUB-001.
- **Behavior:** two palette entries can map to the same 26.3 state. The palette keeps both entries.
  The 26.3 client accepts such a palette.
- **Global ids:** 26.3 has 35723 block states, and 26.4 has 37840. Both need 16 bits for a global
  id. Thus `b` does not change.
- **Counts:** the substitutes keep "is air" and the fluid (TR777-SUB-001). Thus the count of blocks
  that are not air and the count of fluid blocks do not change.
- **Other parts:** the heightmaps and the light data do not change. The block entities follow
  TR777-CHK-003.

Provenance: `source_suggested` for the layout and the counts, `design` for the map. Kind: wire.
Confidence: medium.

### TR777-CHK-002: Biomes of a section

- **Observer:** the 26.3 client and a player, through the biome colours, the fog and the music.
- **Input:** the biome container of a section of 26.4, with one stored biome for each block
  (`section-biomes.md`, BIO-SEC-001). The hashed seed of TR777-PLAY-002, when the server knows
  it.
- **Output:** the 26.3 biome container of the section, with one cell for each quart
  (`section-biomes.md`, BIO-SEC-009).
- **Witness:** for each cell `(i, j, k)` with each value from 0 to 3, the down hop finds a witness
  block.
  1. Let `Q` be the quart of the cell, in world quart coordinates.
  2. Examine the 64 blocks of the cell in index order: `y`, then `z`, then `x`.
  3. For each block, compute the corner that the zoom of BIO-SEC-004 selects, with the hashed seed.
     Use the addition order of step 6 of BIO-SEC-004.
  4. The witness is the first block whose selected corner is `Q`.
  5. When no block is a witness, the witness is the block at `(4i + 2, 4j + 2, 4k + 2)` of the
     section. This also applies when the server does not know the hashed seed.
- **Value:** the cell takes the stored biome of its witness. Its id does not change
  (TR777-CFG-002).
- **Both packets:** the rule applies to `level_chunk_with_light` and to `chunks_biomes`. The down
  hop changes the body of each `chunks_biomes` and never drops it. It adds 1 to `translated`
  (TR777-GEN-004).
- **Layout of `chunks_biomes`:** the packet is the same in both versions. It is a VarInt count of
  chunks. For each chunk, it has the chunk position as one Long and a byte array of at most
  2097152 bytes. The array has the biome container of each section of the chunk, from the lowest
  section up, with no byte between them.
- **Chunk position:** the low 32 bits of the Long hold the chunk `x`, and the high 32 bits hold
  the chunk `z`. Each is a 32-bit two's complement value. Thus the Long is
  `(x & 0xFFFFFFFF) | ((z & 0xFFFFFFFF) << 32)`. The down hop copies the Long with no change. All
  versions from 26.1 to 26.4 have this form.
- **Sections of `chunks_biomes`:** the down hop reads the containers one after the other. The
  count of sections and the `y` of the lowest section come from TR777-CHK-004. It maps each
  container by this rule. The 26.3 array is the mapped containers in the same order. The array
  length changes, and the hop writes the new length.
- **Inputs of a section in `chunks_biomes`:** the chunk `x` and `z` come from the Long of the
  chunk. The section `y` is the `y` of the lowest section plus the index of the container in the
  array. Thus the witness uses the same world quart coordinates as for `level_chunk_with_light`.
- **Bad array:** an array with fewer containers than the count of sections, with bytes after the
  last container, or with a container that does not decode by BIO-SEC-001 is an untranslatable
  value (TR777-GEN-003).
- **Written form:** the down hop can write each `b` that BIO-SEC-009 allows for the mapped
  container.
- **Result:** the 26.3 client zooms the cells with the same hashed seed (BIO-SEC-010). For a
  section that the generation made, the client then shows the stored biomes of 26.4. A section
  with stored biomes that a command changed keeps one biome for each cell.
- **Cell with no witness:** such a cell can exist. Whether a cell has a witness depends only on
  the hashed seed and the position of the cell, by BIO-SEC-004. A block of a cell next to it can
  then select the quart `Q`, and the 26.3 client can show another biome for that block.

Provenance: `source_suggested` for the layout of `chunks_biomes`, `design` for the witness.
Reason: the zoom of the 26.3 client needs one value for each quart. The witness gives the value of
the quart that generated the block. Kind: semantic. Confidence: medium.

### TR777-CHK-003: Block entities

- **Observer:** the 26.3 client and a player.
- **Behavior:** the ids of `minecraft:block_entity_type` are the same in both versions. Thus the
  type of each block entity of a chunk and of `block_entity_data` does not change.
- **Behavior:** the NBT of each block entity of a chunk and of `block_entity_data` maps by
  TR777-CFG-006. Its item stacks and its texts map by `translation-nbt.md`, TRN-NBT-001. Examples
  are an item of a decorated pot, and the entity type and the items of the spawn data of a spawner.
- **Client data:** the down hop does not remove a field that is not client data
  (`block-entity-sync.md`, BES-NET-003). The server must send only client data. Example: a 26.3
  client logs an error for each trial spawner whose NBT has a configuration by key, because no
  synchronized registry has such configurations. The client data of a trial spawner has no such
  field.

Provenance: `source_suggested` for the ids and the client error, `design` for the map. Reason: the
26.3 client decodes an item or an entity type of a block entity by its key, and it has no
source-only key. Kind: wire. Confidence: medium.

### TR777-CHK-004: Height of a dimension

- **Observer:** the 26.3 client.
- **Behavior:** the down hop takes the minimum `y` and the height of each dimension type from its
  body in the registry data (TR777-CFG-001). The count of sections of a chunk is the height divided
  by 16. The lowest section has the `y` of the minimum `y` divided by 16.
- **Behavior:** the dimension type of the session is the dimension type of the last `login` or
  `respawn`. TR777-CHK-001 and TR777-CHK-002 use its values.
- **Missing body:** TR777-CFG-001 makes each body present. A dimension type with no body in the
  registry data is an untranslatable value (TR777-GEN-003).

Provenance: `source_suggested` for the fields, `design` for the source of the values. Reason: the
chunk packets do not carry the count of sections. Kind: wire. Confidence: medium.

---

## 5. PLAY, clientbound

### TR777-PLAY-001: Packets with the same body

- **Observer:** the 26.3 client.
- **Behavior:** each PLAY packet that no rule of this document names keeps its body. Its ids of
  static registries map by TR777-GEN-002.
- **Behavior:** the text components, the entity events and the chunk batch packets have the same
  form in both versions. The keys of a hover in a text map by TR777-SUB-011.
- **World border:** the time of a border change is a VarLong in ticks in both versions. The hop
  does not change it. Only the hop of `translation-773.md`, TR773-PLAY-003, changes the unit.
- **Player inventory and cursor:** `set_player_inventory` is a VarInt slot and an optional item
  stack. `set_cursor_item` is an optional item stack. Both packets have this form in 26.4 and in
  26.3. The down hop keeps the slot. It maps the stack by TR777-SUB-003 and TR777-SUB-009, as each
  other stack. An empty stack stays empty.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### TR777-PLAY-002: Spawn info

- **Observer:** the 26.3 client.
- **Behavior:** the packets `login` and `respawn` carry the spawn info. In 26.3, the spawn info has
  two more fields:
  - a Long, the hashed seed, after the dimension key;
  - a Boolean, the debug flag, after the previous game type.
- **Behavior:** the server has one world seed. The down hop writes its hashed seed in each spawn
  info, for each dimension. It writes `false` for the debug flag.
- **Behavior:** the other fields of the spawn info do not change.

Provenance: `source_suggested` for the layout, `design` for the values. Reason: an owner decision
gives one hashed seed for each server, and the 26.3 client zooms the biomes with it. Kind: wire.
Confidence: medium.

### TR777-PLAY-003: Position sync and head rotation

- **Observer:** the 26.3 client and a player.
- **Behavior:** in 26.4, `entity_position_sync` has a Float head yaw after the pitch. The down hop
  removes it.
- **Behavior:** the 26.4 server sends no `rotate_head` when the head yaw of the sync has not changed.
  Thus the down hop sends `rotate_head` after each `entity_position_sync`. Its head yaw is the
  packed angle of the removed Float.
- **Stepped path:** the stepped path of `entity_position_sync` has a Boolean after the list of
  steps in 26.4. The down hop removes it.

Provenance: `source_suggested` for the layout, `design` for the added packet. Reason: the 26.3
client turns the head only from `rotate_head`. Kind: wire. Confidence: medium.

### TR777-PLAY-004: Relative moves with steps

- **Observer:** the 26.3 client.
- **Behavior:** in `move_entity_pos` and `move_entity_pos_rot`, a step count greater than 0 has a
  Boolean before the steps in 26.4. The down hop removes it.
- **Behavior:** with a step count of 0 or less, the packet does not change.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### TR777-PLAY-005: Explosion

- **Observer:** a player.
- **26.3 layout:** center, radius, block count, optional knockback of the player, particle, sound,
  block particles, and a Boolean "play the sound".
- **26.4 layout:** center, radius, block count, optional particle, optional sound, block particles.
- **Behavior:** the down hop writes the 26.3 layout. The center, the radius, the block count and
  the block particles do not change, except their ids. The knockback is absent.
- **Knockback field:** a Boolean `false` for "absent". When present, it is three big-endian
  Doubles: x, y and z, in blocks per tick.
- **Particle:** a present particle maps by TR777-SUB-006. An absent particle becomes the empty
  particle: `minecraft:block` with the state id of `minecraft:air`.
- **Empty particle:** the 26.3 client makes no particle of `minecraft:block` for air. Thus the
  empty particle shows nothing.
- **Experiment, client injection:** the 26.3 client takes the 26.3 layout with the knockback
  absent and present, the Boolean `false` and an empty list of block particles. After
  the frame `air`, the client makes no particle. After the frame `stone`, it makes one block
  particle at the center.
- **Sound:** a present sound maps by TR777-SUB-005, and the Boolean is `true`. An absent sound
  becomes `minecraft:intentionally_empty`, and the Boolean is `false`.

Provenance: `source_suggested_black_box_confirmed` (client injection) for the 26.3 layout and the
empty particle, `source_suggested` for the 26.4 layout, `design` for the absent values. Reason: the 26.3 client always adds one particle at the center, and the empty particle
shows nothing at each distance. Kind: wire. Confidence: medium.

### TR777-PLAY-006: Knockback of an explosion

- **Observer:** a player.
- **Source behavior:** the 26.4 server sends the knockback of an explosion as `add_entity_motion`.
  It sends it only to the player that controls the entity. The entity is that player or its
  vehicle. The 26.4 client adds the vector to the velocity of the entity.
- **Behavior:** an `add_entity_motion` with the entity id of the player of the session becomes one
  26.3 explosion packet:
  - the center is 10 000 000 blocks above the world origin, `(0, 10000000, 0)`;
  - the radius is 0, and the block count is 0;
  - the knockback is the vector of `add_entity_motion`;
  - the particle is the empty particle of TR777-PLAY-005, the sound is
    `minecraft:intentionally_empty`, and the Boolean is `false`;
  - the list of block particles is empty.
- **Vector:** `add_entity_motion` has a VarInt entity id and the vector in the low-precision form
  (`movement-checks.md`, MVC-PKT-022). The down hop decodes the vector in blocks per tick. It
  writes each part as a Double of the knockback field (TR777-PLAY-005), with no other change.
- **26.3 client:** it adds the knockback to the velocity of the local player when each part is
  finite. It plays no sound, because the Boolean is `false`. It shows no particle, because the
  particle is empty and the list of block particles is empty. With a block count of 0 and a radius
  of 0, it changes no block.
- **Experiment, client injection:** after the frame `knock`, the next move of the 26.3 client
  goes from `(0.5, 101.0, 0.5)` to `(2.5, 101.422, 0.5)`. The player continues to slide in `x`.
  The same particle shows nothing after the frame `air` (TR777-PLAY-005).
- **Count:** each such explosion packet adds 1 to `emulated` (TR777-GEN-004).
- **Other entity ids:** the down hop does not send an `add_entity_motion` for another entity. Each
  such packet adds 1 to `dropped`. A 26.3
  server also sends no knockback for a vehicle that a player controls.

Provenance: `source_suggested_black_box_confirmed` (client injection) for the move and the
particle, `source_suggested` for the sound, `design` for the emulation. Reason: the
26.3 explosion packet is the only 26.3 packet that adds a vector to the velocity of the player.
Kind: semantic. Confidence: medium.

### TR777-PLAY-007: Transfer

- **Observer:** the 26.3 client.
- **Behavior:** in 26.4, `transfer` has a map from String to String after the port. The down hop
  removes the map. The host and the port do not change.
- **Count:** a packet with a map that is not empty adds 1 to `degraded` (TR777-GEN-004).
- **Result:** the next server does not get the values of the map from a 26.3 client.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### TR777-PLAY-008: Level events

- **Observer:** a player.
- **Behavior:** the data of the level events 2001, 2014 and 3008 is a block state id. It maps by
  TR777-SUB-001.
- **Behavior:** 26.4 adds four level events. The down hop maps them to 26.3 events with the same
  position and data:

| 26.4 event | Meaning | 26.3 event |
|------------|---------|------------|
| 1055 | an icicle lands | 1045, a pointed dripstone lands |
| 1056 | a zombie becomes a frostbite | 1040, a zombie becomes a drowned |
| 1057 | a frostbite becomes a zombie | 1041, a husk becomes a zombie |
| 1058 | a drowned becomes a zombie | 1041, a husk becomes a zombie |

- **Behavior:** each other level event does not change.

Provenance: `source_suggested` for the events, `design` for the map. Reason: each 26.3 event plays
the substitute sound of TR777-SUB-005. Kind: semantic. Confidence: medium.

### TR777-PLAY-009: Status effect packets

- **Observer:** a player.
- **Behavior:** the status effect of `update_mob_effect` and `remove_mob_effect` maps by
  TR777-SUB-007.

Provenance: `design`. Reason: these packets carry the numeric id of a status effect, and 26.3 has
no `minecraft:freezing`. Kind: wire. Confidence: medium.

### TR777-PLAY-010: Statistics

- **Observer:** a player, on the statistics screen.
- **Layout:** `award_stats` is the same in both versions. It is a VarInt count of entries. Each
  entry has a VarInt id of a stat type, a VarInt id of a value in the registry of that stat type,
  and a VarInt amount.
- **Stat types:** the ids of `minecraft:stat_type` and of `minecraft:custom_stat` are the same in
  both versions. The registry of a stat type is `minecraft:block` for blocks that the player
  mined, `minecraft:item` for items, `minecraft:entity_type` for entities, and
  `minecraft:custom_stat` for the other statistics.
- **Behavior:** the value id of each entry maps by a join by key in the registry of its stat type.
- **Source-only key:** the down hop removes an entry with a source-only value. Each removed entry
  adds 1 to `degraded`. The down hop writes the new count of entries.

Provenance: `source_suggested` for the layout and the ids, `design` for the removal. Reason: a
substitute gives a second entry for the key of the substitute, and the 26.3 client keeps only one
amount for each key. Then the screen shows a wrong amount for the substitute. Kind: wire.
Confidence: medium.

### TR777-PLAY-011: Transient block and debug values

- **Observer:** the 26.3 client and a user of the library.
- **Transient block:** `add_transient_block` has the same layout in both versions: a block
  position as one Long, and a VarInt block state id. The down hop maps the state by
  TR777-SUB-001 and keeps the position. It never drops this packet.
- **Debug values:** `debug/block_value`, `debug/chunk_value`, `debug/entity_value` and
  `debug/event` are in both tables. The down hop does not send them. Each adds 1 to `dropped`
  (TR777-GEN-004).
- **Reason for the drop:** the reason of `translation-776.md`, TR776-PLAY-012, applies. The values
  of a subscription carry ids of blocks, entities and other registries that this hop would have
  to map.
- **Debug samples:** `debug_sample` and `debug_subscription_request` keep their bodies. The
  registry `minecraft:debug_subscription` has the same 16 entries in the same order in both
  versions.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/777/packets.json`,
`assets/mcrs/protocol_translation/778/packets.json`, `registries.json`) for the packets and the
registry, `source_suggested` for the layout of `add_transient_block`, `design` for the drop and
the map. Kind: semantic. Confidence: medium.

---

## 6. Entities

### TR777-ENT-001: Spawn of an entity

- **Observer:** the 26.3 client.
- **Behavior:** the entity type of `add_entity` maps by TR777-SUB-004.
- **Falling block:** for a `minecraft:falling_block`, the data field of `add_entity` is a block
  state id. It maps by TR777-SUB-001.
- **Behavior:** the other fields do not change.

Provenance: `source_suggested` for the data field, `design` for the map. Reason: the 26.3 client
shows the falling block from the state id, and it has no state of a source-only block. Kind: wire.
Confidence: medium.

### TR777-ENT-002: Entity data of the zombie family

- **Observer:** the 26.3 client.
- **Behavior:** the serializers of entity data are the same in both versions.
- **Behavior:** 26.4 adds index 19 to the zombie, a Boolean "converts to a frostbite". Each index
  after it is one more than in 26.3.
- **Types:** `minecraft:zombie`, `minecraft:husk`, `minecraft:drowned`,
  `minecraft:zombified_piglin`, `minecraft:zombie_villager` and `minecraft:frostbite`.
- **Behavior:** for an entity of these types, the down hop removes index 19. Each index above 19
  becomes one less.
- **Count:** the down hop does not send a `set_entity_data` packet with only index 19. Such a
  packet adds 1 to `dropped`. In each other packet, a removed index 19 with the value `true` adds 1
  to `degraded`. The value `false` keeps the meaning: a 26.3 zombie never converts to a frostbite
  (TR777-GEN-004).
- **Values:** in each entity data value, each block state, item stack, particle and other id maps
  by section 3. An example is the item of a `minecraft:ice_ball`, at index 8.

Provenance: `source_suggested` for the layout, `design` for the map. Kind: wire. Confidence:
medium.

### TR777-ENT-003: Entity type of an entity id

- **Observer:** the 26.3 client and a user of the library.
- **Behavior:** TR777-ENT-002 needs the entity type of the id of `set_entity_data`. The server
  keeps the type of each id from `add_entity` until `remove_entities` for each session.
- **Player of the session:** `login` has the entity id of the player of the session, with no
  `add_entity`. The server keeps the type `minecraft:player` for this id from `login`. A
  `respawn` does not change the id, so the type stays. This id is not in the limit, and
  `remove_entities` does not remove it.
- **Limit:** the server keeps at most 4096 ids for each session. A user can configure this value.
  Over the limit, the spawn goes to the client, and the server keeps no type for its id.
- **Count:** each spawn over the limit adds 1 to `entity_cap_reached`.
- **Behavior:** the down hop does not send a `set_entity_data` for an id with no kept type. Such a
  packet adds 1 to `dropped`. The session
  stays open.
- **Exception:** a `set_entity_data` for an id with no kept type, with each index below 19, goes
  to the client. Its values map by TR777-ENT-002. TR777-ENT-002 changes no index below 19, so the
  packet is correct for each type. This exception is a rule of this hop only. A hop of another
  specification that cites this rule for its kept types does not get it.
- **End of the level:** the client drops its entities at a `respawn` to another level. The server
  can omit their `remove_entities` (`dimension-change.md`, DIM-CHG-007). Thus the hop forgets each
  kept type except that of the player at that `respawn` and at each `login`. A `respawn` in the
  same level keeps the types. At the change to CONFIGURATION, the hop forgets each kept type.
- **Behavior:** the server never removes a kept type for another reason. A type that the server
  removed too early gives wrong entity data.

Provenance: `design`. Reason: an owner decision sets the limit. Kind: semantic. Confidence: medium.

### TR777-ENT-004: Packets for an id that the client does not have

- **Observer:** the 26.3 client.
- **Behavior:** the 26.3 client ignores an entity packet for an entity id that it does not have.
  This applies to the moves, the rotation, the entity data, the velocity, the equipment, the
  passengers and the removal.
- **Result:** the down hop does not need to remove the packets of an entity whose spawn it did not
  send.
- **Experiment, client injection:** the 26.3 client takes `move_entity_pos`,
  `move_entity_pos_rot`, `move_entity_rot`, `rotate_head`, `set_entity_data`, `set_entity_motion`,
  `set_equipment`, `set_passengers`, `entity_position_sync`, `teleport_entity`,
  `update_mob_effect`, `remove_mob_effect`, `hurt_animation`, `animate`, `entity_event`,
  `update_attributes` and `remove_entities` for an id with no spawn. It stays in the session. The
  same `set_entity_data` with one more byte closes the session.

Provenance: `source_suggested_black_box_confirmed` (client injection). Kind: client agreement.
Confidence: high.

---

## 7. Command tree

### TR777-CMD-001: Argument types

- **Observer:** the 26.3 client.
- **Behavior:** an argument type of 26.4 with a key of 26.3 maps by a join by key.
- **Other types:**

| 26.4 type | 26.3 type and its properties |
|-----------|------------------------------|
| `minecraft:bool` | `brigadier:bool` |
| `minecraft:float`, `minecraft:double`, `minecraft:integer`, `minecraft:long` | `brigadier:float`, `brigadier:double`, `brigadier:integer`, `brigadier:long`. The flags, the minimum and the maximum do not change. |
| `minecraft:word` | `brigadier:string`, kind 0 |
| `minecraft:quoted_string` | `brigadier:string`, kind 1 |
| `minecraft:greedy_string` | `brigadier:string`, kind 2 |
| `minecraft:pattern` | `brigadier:string`, kind 0. The pattern and its error text are removed. |

- **Kind:** the kind of `brigadier:string` is one VarInt.

Provenance: `source_suggested` for the ids (the two version reports) and the properties, `design`
for `minecraft:pattern`. Kind: wire. Confidence: medium.

### TR777-CMD-002: Changed properties

- **Observer:** the 26.3 client.
- **Behavior:** the down hop changes these properties.
  - `minecraft:loot_table`, `minecraft:loot_predicate`, `minecraft:loot_modifier`,
    `minecraft:context_float_provider`, `minecraft:context_int_provider` and
    `minecraft:slot_source` have one VarInt in 26.4. It is an id of a context key set. 26.3 has no
    property. The down hop removes the VarInt.
  - `minecraft:time` has a flags byte, an optional Int minimum and an optional Int maximum in 26.4.
    26.3 has one Int minimum. The down hop writes the minimum, or 0 when it is absent.
  - `minecraft:vec2` and `minecraft:vec3` have one Boolean in 26.4. 26.3 has no property. The down
    hop removes the Boolean.
  - A resource argument changes as TR777-CMD-005 states.
- **Behavior:** the properties of each other type do not change.

Provenance: `source_suggested` for the layouts. TR777-CMD-005 gives the provenance of the
resource argument. Kind: wire. Confidence: medium.

### TR777-CMD-003: Suggestions

- **Observer:** the 26.3 client and a player.
- **Behavior:** 26.4 names the suggestions of a node by a VarInt id of
  `minecraft:command_suggestion_type`. 26.3 names them by an identifier.
- **Map:** the id of `minecraft:ask_server`, `minecraft:available_sounds`,
  `minecraft:summonable_entities` or `minecraft:post_effects` becomes that identifier.
  `minecraft:literal` and its list of strings become `minecraft:ask_server`.
- **Result:** for `minecraft:literal`, the 26.3 client asks the server for the suggestions. The
  server must answer with the strings of the list that match the typed text.
- **Who answers:** the up hop sends `command_suggestion` to the server with no change, and the down
  hop sends `command_suggestions` back with no change. The server answers as for a client of 26.4:
  the argument takes the suggestions from its own source (`command-parser.md`, CMD-SUG-004), with
  the filter of CMD-SUG-008. For a literal list, the source is that list. The hop makes no
  suggestion.

Provenance: `source_suggested` for the forms, `design` for the map. Reason: an identifier that the
26.3 client does not know also gives `minecraft:ask_server`, so the client never sees the list.
Kind: wire. Confidence: medium.

### TR777-CMD-004: When the client gets the tree

- **Observer:** the 26.3 client.
- **Behavior:** 26.3 has no `commands` packet in CONFIGURATION. The down hop does not send that
  packet. It adds 1 to `dropped` (TR777-GEN-004).
- **Behavior:** the server must send the tree in PLAY after `login`, and again after each change.
  The 26.3 client gets the tree only from these packets.
- **Behavior:** the 26.3 client sends each command line, also when its own parse fails. Thus a
  degraded argument type does not stop a command.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### TR777-CMD-005: Registry of a resource argument

- **Observer:** the 26.3 client and a player.
- **Client agreement:** the 26.3 client needs a held registry for each `minecraft:resource`,
  `minecraft:resource_or_tag` and `minecraft:resource_selector` argument of the tree. When the
  client does not hold the registry, it closes the session at the `commands` packet.
- **Client agreement:** the 26.3 client needs no held registry for `minecraft:resource_key` and
  `minecraft:resource_or_tag_key`. These types keep the registry name in their properties.
- **Behavior:** the down hop changes each resource argument by its registry name. It applies the
  first case that matches.
  1. **Held:** the 26.3 client holds the registry. The argument does not change.
  2. **In 26.3, not held:** the registry is a registry of 26.3. The registry name does not change.
     The type changes by this table.

     | Type | 26.3 type |
     |------|-----------|
     | `minecraft:resource` | `minecraft:resource_key` |
     | `minecraft:resource_or_tag` | `minecraft:resource_or_tag_key` |
     | `minecraft:resource_selector` | `minecraft:resource_location`, with no properties. 26.3 has no selector type that needs no held registry. |
     | `minecraft:resource_key`, `minecraft:resource_or_tag_key` | no change |

  3. **Absent:** the registry is not a registry of 26.3. The argument becomes
     `minecraft:resource_location` with no properties.
- **Types of 26.3:** a hop to an older target applies the same cases. There, the source can send
  `minecraft:resource_key` and `minecraft:resource_or_tag_key`. Such an argument changes only in
  case 3.
- **Data:** the down hop derives each case from data. The inputs are the static registries of the
  26.3 version report, the synchronized registries of TR777-CFG-002, and the data registries of
  the 26.3 version report. No list of names in this rule adds to these inputs.
- **Table of nodes:** in the 26.4 tree, case 2 applies to these arguments. The 26.3 tree has the
  type of case 2 at each of these nodes, with the same registry.

| Nodes | 26.4 type | Registry | 26.3 type |
|-------|-----------|----------|-----------|
| `advancement grant` and `advancement revoke`, each with `from`, `only`, `through` and `until` | `minecraft:resource` | `minecraft:advancement` | `minecraft:resource_key` |
| `recipe give` and `recipe take` | `minecraft:resource` | `minecraft:recipe` | `minecraft:resource_key` |
| `place jigsaw` | `minecraft:resource` | `minecraft:worldgen/template_pool` | `minecraft:resource_key` |
| `place structure` | `minecraft:resource` | `minecraft:worldgen/structure` | `minecraft:resource_key` |
| `locate structure` | `minecraft:resource_or_tag` | `minecraft:worldgen/structure` | `minecraft:resource_or_tag_key` |

- **Vanilla tree:** each other resource argument of the 26.4 tree has a held registry, so case 1
  applies. A selector in case 2, and case 3, apply only to a command of a plugin or a data pack.
- **Result:** at each node of the table of nodes, the 26.3 client gets the type that a vanilla
  26.3 server sends. The command line, the up hop and the reply of the server do not change. A suggestion
  request of the client goes to the server as TR777-CMD-003 states.
- **Counters:** the server parses each command line in the 26.4 form, so no case changes the
  result of a command. Thus no case adds to a loss counter (TR777-GEN-004, step 7).
- **Experiment, client injection:**
  1. Start a vanilla server of one release with `tools/vanilla-server`, and join with the vanilla
     client of the same release (`tools/vanilla-client`). The releases are 26.3, 26.2 and 26.1.2.
  2. Put an injector between the client and the server. At each command of the client, the
     injector sends one `commands` packet with one argument node.
  3. Send the arguments in this order: `minecraft:resource_or_tag` with `minecraft:worldgen/biome`,
     `minecraft:resource_or_tag_key` with `minecraft:worldgen/structure`, and
     `minecraft:resource_key` with `minecraft:advancement`.
  4. Then send one of these: `minecraft:resource_or_tag`, `minecraft:resource` or
     `minecraft:resource_selector`, each with `minecraft:worldgen/structure`.

  Result: the 26.3 client stays in the session for the first three packets. At the fourth packet,
  it closes the session with an error that names the registry `minecraft:worldgen/structure`. The
  26.2 client and the 26.1.2 client give the same result. Their fourth packet was only
  `minecraft:resource_or_tag`.
- **Experiment, tree capture:** make a bot an operator on a vanilla 26.3 server, and capture the
  `commands` packet. Then read the same nodes in `commands.json` of the 26.4 version report. The
  types and the registries agree with the table of nodes.

Provenance: `black_box_confirmed` (client injection, tree capture) for the client agreement and
the vanilla tree, `design` for the cases. Reason: case 2 gives the 26.3 client the form that a
vanilla 26.3 server sends for the same argument. A selector has no such form, and
`minecraft:resource_location` reads each identifier. In case 3, the 26.3 client cannot suggest
entries of a registry that it does not have. Kind: wire. Confidence: high.

---

## 8. Serverbound

### TR777-SB-001: Player action

- **Observer:** a player.
- **Behavior:** 26.4 adds the action "cancel use item" at 7. The up hop maps the 26.3 action 7,
  swap with the offhand, to 8. It maps the 26.3 action 8, stab, to 9. The actions 0 to 6 do not
  change.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### TR777-SB-002: Item stacks from the client

- **Observer:** a player in creative mode.
- **Behavior:** the up hop maps each item, each component and each id of an item stack by a join by
  key. Each key of 26.3 in `minecraft:item` and in `minecraft:data_component_type` is also a key
  of 26.4.
- **Components:**
  - `minecraft:tooltip_display` gets `split_lines` = `true` as its first Boolean;
  - in `minecraft:consumable` and `minecraft:equippable`, `minecraft:intentionally_empty` becomes
    an absent sound. The network form of 26.3 always has each sound, so the up hop adds no default
    sound to it. A direct form stays, also with the key `minecraft:intentionally_empty`.
- **NBT in a stack:** a component in NBT changes by TR777-SB-005.
- **Sound of 26.3 only:** `minecraft:intentionally_empty` has no key in 26.4. A stack can name it
  in other sound fields, for example a break sound, the sounds of a weapon or of blocks attacks,
  a sound consume effect, or the body of a direct instrument or jukebox song. In each such field,
  the up hop writes the direct form of a sound event with the key `minecraft:intentionally_empty`
  and no range. The 26.4 server then plays nothing for it.
- **Particle of 26.3 only:** no serverbound field carries a particle type. Thus
  `minecraft:item_snowball` never reaches the up hop.
- **Substitutes:** a substitute stays the 26.3 item. For example, a snowball that substitutes an
  ice ball comes back as a snowball.
- **Error:** a stack that does not decode in the 26.3 form closes the session as a protocol close.
  The text is that of each decode error of a serverbound packet (`nbt-quota.md`, NBQ-REF-002).
  This also applies to a stack over a limit of the 26.3 form or of the NBT budget. The close is
  never an internal close (TR777-GEN-003).

Provenance: `source_suggested` for the forms, `design` for the error. Reason: an owner decision
closes the session on wire that does not decode. Kind: wire. Confidence: medium.

### TR777-SB-003: Hashed stacks of a container click

- **Observer:** a player.
- **Behavior:** the up hop changes each claim as `translation-claims.md`, TRC-CLM-002 to
  TRC-CLM-004, states. It maps the item id and each component type id by a join by key, from 26.3
  to 26.4. It keeps each hash and the count. A substitute stays the 26.3 item (TR777-SB-002).
- **Behavior:** the server compares the claim with its own stack as for a client of 26.4
  (TRC-CLM-001).
- **Unsafe values:** a `minecraft:consumable` with no sound, and a `minecraft:equippable` with no
  equip sound or no shearing sound. In 26.3, the same persistent form means the default sound.
  TR777-SUB-009 writes `minecraft:intentionally_empty` for the absent sound of 26.4.
- **Unsafe value inside another value:** `translation-claims.md`, TRC-CLM-009, adds the types that
  can hold such a value. In 26.3 and in 26.4, `minecraft:pot_decorations` has the same form with
  four stacks, so it is one of them.
- **Safe types:** `minecraft:tooltip_display` keeps its hash. The down hop only removes a Boolean.
  The value `true` has no field and has the 26.3 meaning, and 26.3 never writes the value `false`.
  A type of 26.4 only, for example `minecraft:dispense_behavior`, follows TRC-CLM-005.
- **Substitute values:** a value with a substitute, for example potion contents with
  `minecraft:slowness` for `minecraft:freezing`, keeps its hash. No 26.3 value has the form of a
  source-only key, so the hash differs from that of the server stack. This is TRC-CLM-005, not a
  false match.
- **Hash form:** the hash of a value and the form of a hashed stack are the same in both versions.
  Of the top-level value forms of the component types, only these differ:
  `minecraft:dispense_behavior` (26.4 only), `minecraft:tooltip_display`, `minecraft:consumable`
  and `minecraft:equippable`. The new field of `minecraft:tooltip_display` is absent from the
  persistent form when it has its default, `true`.
- **Inner forms:** apart from these four types, the persistent forms of the values inside a
  component are the same in both versions. Examples are a status effect, a consume effect, a tool
  rule, a trim and potion contents. Thus these are the only unsafe values. No other absent field
  has another meaning in 26.4.
- **Experiment, component encode:** of 165 rows, 161 have the same JSON, NBT and hash in 26.3 and
  26.4. The other rows are three rows of `minecraft:dispense_behavior`, which 26.3 does not have,
  and one row with the same NBT and hash and another order of the keys in the JSON. The five rows
  that 26.3 rejects, 26.4 rejects with the same error. The wire bytes differ only in registry ids
  and in the changes of TR777-SUB-009 for `minecraft:tooltip_display`, `minecraft:consumable` and
  `minecraft:equippable`.
- **Wire of the claim:** a claim that does not decode in the 26.3 form is a protocol close, as
  TR777-SB-002 states. A claim over the limits of `item-stack.md`, STK-HSH-001, does not decode.
  Such a claim is not a case of TRC-CLM-003, and it never becomes a never-matching claim.
- **No size limit of the hop:** the up hop changes only ids of a claim, so a claim that decodes
  always has a translation. TRC-CLM-003, case 3, applies only to an id that has no key in 26.4.

Provenance: `source_suggested_black_box_confirmed` (component encode) for the hash form and the
persistent forms of the sampled values, `black_box_confirmed` (saved sounds,
`docs/spec/fixtures/item-component-absent-fields.json`) for the absent sounds and for the other
absent fields, `source_suggested` for the other values, `design` for the rest. Reason: an owner
decision makes an untranslatable claim a never-matching claim, and a kept hash with an unsafe type
can give a false match. Kind: semantic. Confidence: medium.

### TR777-SB-004: Custom payload of the mod list

- **Observer:** a player.
- **Behavior:** a 26.4 client can send the custom payload `minecraft:mod_list`. A 26.3 client never
  sends it. The server must not need it for a 26.3 client.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### TR777-SB-005: Components in NBT in a stack from the client

- **Observer:** a player in creative mode, and a player who opens a container with a lock.
- **Meaning of an absent sound:** in the saved form of 26.3, an absent sound of these fields is the
  default sound of the table. In the saved form of 26.4, it is no sound. 26.3 does not write a sound
  that is equal to its default. 26.4 writes it.

| Component | Field | Default sound of 26.3 |
|-----------|-------|-----------------------|
| `minecraft:consumable` | `sound` | `minecraft:entity.generic.eat` |
| `minecraft:equippable` | `equip_sound` | `minecraft:item.armor.equip_generic` |
| `minecraft:equippable` | `shearing_sound` | `minecraft:item.shears.snip` |

- **Behavior:** the up hop changes each of these fields in each component compound:
  1. When the field is absent, the hop writes it with the default sound of the table, as a String.
  2. When the field is the String `minecraft:intentionally_empty`, the hop removes the field. The
     hop reads the String as a resource location. Thus `intentionally_empty` is the same key.
  3. Each other value stays. This includes the compound of the direct form, also when its `sound_id`
     is `minecraft:intentionally_empty`.
- **Other sound fields:** in each other sound field of a component, the String
  `minecraft:intentionally_empty` becomes the compound
  `{sound_id: "minecraft:intentionally_empty"}`. This is the direct form of TR777-SB-002, item
  "Sound of 26.3 only". 26.4 rejects a component with the String. An example is
  `minecraft:break_sound`.
- **Places:** the rule applies to each component compound in a stack from the client, at each depth:
  1. the exact components of a predicate, for example of `minecraft:lock`, of a block predicate and
     of a partial predicate `minecraft:container`;
  2. the item of a hover, in each text of the stack. The text is in the network form of a component
     or in NBT;
  3. each stack, lock and text in the NBT of `minecraft:block_entity_data`, `minecraft:entity_data`
     and `minecraft:bees`. The down hop changes this NBT (TR777-SUB-009, item 7), and the 26.3
     client sends it back with no change;
  4. each nested stack in a component of places 1 to 3.
- **Removed type:** a key with the prefix `!` has no sound field. It does not change.
- **Same result as the network form:** a sound in the network form gives the same 26.4 value by
  TR777-SB-002. Thus a component and the exact component of a lock that are equal in 26.3 stay
  equal in 26.4.
- **Round trip:** an absent sound and a default sound of the server come back with no change. This
  is also true for each older client. TR770-SB-003 states the one exception, which is the
  shearing sound for a client of 769 or 770.
- **Count:** the changes add to no counter (TR777-GEN-004, step 7). No value loses its meaning.
- **Older clients:** an absent sound has the same meaning from 769 to 777. For
  `shearing_sound`, this is from 771 to 777. Thus only this hop writes a default sound, and each
  lower hop keeps the field absent.

- **Experiment, saved sounds:** in each release from 1.21.4 to 26.3, a value with the default sound
  is equal to the value with no sound, and the release writes no sound for it. This is the same in a
  lock and in a nested stack. These releases write `minecraft:intentionally_empty` as a String, and
  they keep the compound of the direct form. In 26.4, the two values are different, and the
  default sound is written. 26.4 rejects the String `minecraft:intentionally_empty` in a component,
  in a lock and in a nested stack, also as a `minecraft:break_sound`. It accepts the compound of the
  direct form.

Provenance: `black_box_confirmed` (saved sounds,
`docs/spec/fixtures/item-component-absent-fields.json` for each meaning, and `registries.json` and
`item_defaults.json` of `assets/mcrs/protocol_translation/777/` and
`assets/mcrs/protocol_translation/778/` for the keys) for the forms and the default sounds,
`design` for the map. Reason: the 26.4 server must hold the value that the 26.3 client has. Kind:
wire. Confidence: high.

---

## 9. Degradations

Each row is a result that a 26.3 player sees, and the rule that states it.

| Result | Rule |
|--------|------|
| a new block looks like its substitute | TR777-SUB-002 |
| the outline of an icicle is up to 2 pixels away from the icicle box, and a player can get a setback when it walks against an icicle, lands on its top or hits its tip with the head | TR777-SUB-002 |
| some substitute blocks break slower, or a block shows again after a dig until the server breaks it | TR777-SUB-001, TR777-SUB-002 |
| a new item has the name, the model and the tooltip of its substitute | TR777-SUB-003 |
| a frostbite looks like a zombie, and an ice ball like a snowball | TR777-SUB-004 |
| a text shows the key of the name of a new item or entity, and its hover shows the substitute | TR777-SUB-011 |
| some new sounds do not play | TR777-SUB-005 |
| a freezing effect shows as slowness | TR777-SUB-007 |
| the jukebox screen does not open | TR777-SUB-008 |
| a biome that a command changed keeps one biome for each quart | TR777-CHK-002 |
| the knockback of an explosion does not move a vehicle | TR777-PLAY-006 |
| a transfer loses its map of values | TR777-PLAY-007 |
| a statistic of a new block, item or entity does not show | TR777-PLAY-010 |
| a recipe display that needs a new component type shows its inner display | TR777-SUB-010 |
| a pattern argument accepts each word in the client | TR777-CMD-001 |
| a selector argument of a plugin shows `*` and `?` as an error in the client, and has no suggestions, when the client does not hold its registry | TR777-CMD-005 |

---

## 10. Intentional deviations

None.

## 11. Unresolved

- **TQ-09: Rules from the reference.** These rules carry `source_suggested` for a part of their
  provenance: TR777-GEN-001, TR777-GEN-002, TR777-CFG-001 to TR777-CFG-006, TR777-SUB-002,
  TR777-SUB-005, TR777-SUB-006, TR777-SUB-009, TR777-SUB-010, TR777-CHK-001 to TR777-CHK-004,
  TR777-PLAY-001 to TR777-PLAY-008, TR777-PLAY-010, TR777-PLAY-011, TR777-ENT-001,
  TR777-ENT-002, TR777-CMD-001 to TR777-CMD-004 and TR777-SB-001 to TR777-SB-004. Each part needs a capture of a 26.3 client or of
  a 26.4 server, or an injection into a 26.3 client. A part changes its label when its experiment
  agrees.
