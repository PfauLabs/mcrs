# Translation between 1.21.11 and 1.21.10: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states one hop of the translation chain. The source version is 1.21.11, with
protocol version 774. The target version is 1.21.10, with protocol version 773. Protocol 773 is
also the protocol of 1.21.9.

The login is in `login.md`. The model of a hop is in `translation-777.md`. This document states
the translation of the CONFIGURATION and PLAY states and of the chunk data for this hop. It
states only what a client of 773, a player or a user of the library can see.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **clientbound**, **serverbound**: as `login.md`, section 0.1, defines
  them.
- **Source version**: 1.21.11, protocol 774. The hop gets each clientbound packet in the form of
  this version.
- **Target version**: 1.21.10, protocol 773. The hop writes each clientbound packet in the form of
  this version, and reads each serverbound packet in this form.
- **Down hop**: the change of a clientbound packet from the source form to the target form.
- **Up hop**: the change of a serverbound packet from the target form to the source form.
- **Key**: the identifier of a registry entry, for example `minecraft:snowball`.
- **Join by key**: a map of ids between the two versions. It maps the id of an entry to the id
  of the entry with the same key.
- **Source-only key**: a key that a registry of the source version has, and the same registry of
  the target version does not have.
- **Substitute**: the key of the target version that the down hop uses for a source-only key
  (section 3).
- **Counter** and **counted degradation**: as `translation-777.md`, section 0.1, defines them.
  TR777-GEN-004 of that document gives the counter of each counted degradation of this document.
- **Body**: the data of a registry entry in the registry data packet, as `registry.md` states it.
- **Claim**, **never-matching claim**, **unsafe type** and **false match**: as
  `translation-claims.md`, section 0.1, defines them.
- **Held registry**, **resource argument** and **registry of a version**: as `translation-777.md`,
  section 0.1, defines them, with 773 in place of 26.3.
- **Queue copy**, **writer copy** and **reader copy**: the three copies of the transform of a
  session (TR773-GEN-005). Each copy has its own state.
- **Packet of the writer copy**: a clientbound packet that the writer copy handles, and the queue
  copy does not handle (TR773-GEN-005).
- **Game time of the hop**: the game time of the last `set_time` that the writer copy handled
  (TR773-GEN-005).
- **Dimension type of a biome**: the dimension type that TR773-CFG-005 selects for a biome.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". A fact that comes from an artefact of section 0.3 has the
label `black_box_confirmed`. A rule with the label `design` states a translation choice. The
reference has no translation, so such a rule is never a deviation.

The reference has no code of 773 or 774. A fact with the label `source_suggested` comes from the
reference code of a later version, and no experiment of section 0.3 observes it. Its reason
states why.

### 0.3 Artefacts cited

- `assets/mcrs/protocol_translation/774/` and `assets/mcrs/protocol_translation/773/`: the version reports of each version.
  - `registries.json`: the entries of each static registry, in id order.
  - `packets.json`: the packet names of each state and direction, in id order.
  - `blocks.json`: the blocks, their first state, their default state and their properties.
  - `item_defaults.json`: the default components of each item.
  - `schema.json`: the protocol, the release, the world version and the hashes of the reports.
  - `data_registries.json`: the names of the data registries of the version. TR773-CMD-001 reads
    it.

The experiments below run 1.21.10 and 1.21.11 with the tools of `README.md`, section
"Experiments". They use the scripts of `tools/vanilla-server/experiments/translation-776/`. The
runner `run.sh` accepts the release 1.21.10 for protocol 773 and 1.21.11 for protocol 774. For the
report `chunks`, `decode.py` reads a section header of 2 bytes, the count of blocks only, for each
protocol up to 774. The inputs of each experiment are in
`tools/vanilla-server/experiments/translation-773/`, and its `README.md` gives the command of each
experiment. A rule cites an experiment by its name.

- **Server capture:** run `run.sh` for each release with the bot and no known pack. The console
  summons a wolf and a bee, and a zombie makes them angry. It summons a block display with a
  translation and a rotation. It also summons a camel husk, a parched, a nautilus and a zombie
  nautilus. It sets the warning time of
  the world border to 20 and to `20s`, and it moves the border in 10 and in `10s`. It gives stacks
  with `minecraft:consumable` and with `minecraft:can_place_on` and `minecraft:can_break`. The bot
  says that its main arm is the left arm. Decode each capture with the reports `list`, `packs`,
  `registry-nbt`, `tags`, `chunks` and `entities`, and with `tagnames.py`. The report `list` gives
  the order of the packets and the interval of `set_time`.
- **Actions:** run `run.sh` for each release with the bot. The bot holds an iron spear and attacks
  an iron golem 2.7 blocks away with `interact`, three times. On 1.21.11, it also sends the action 7
  of `player_action` after each attack, and then once more with an iron sword. The bot sneaks and
  uses a camel. The console gives a stack with a check of any value of a component in
  `minecraft:can_break`. In a second run on 1.21.11, the golem is 1.1 blocks from the bot, and the
  bot attacks twice.
- **Layouts:** run `run.sh` for 1.21.11. Summon a zombie nautilus of the variant `warm`, a baby
  nautilus with an owner and a tame baby camel husk. Run it for 1.21.10 with a tame baby camel and a
  baby squid. Compare the entity data of each type.
- **Kinetic hit:** run `run.sh` for 1.21.11. Two husks with iron spears attack the bot in survival
  mode.
- **Stab form:** run `run.sh` for 1.21.10. The bot sends the action 7 of `player_action`.
- **Command tree:** run `run.sh` for each release. The console gives the bot the operator level.
  Decode the second `commands` packet with the report `commands`.
- **Body comparison:** apply TR773-CFG-004 and TR773-CFG-005 to the 1.21.11 bodies of the server
  capture. Compare the result with the 1.21.10 bodies of the server capture. Compare the bodies of
  each other synchronized registry in the same way. Compare the dimension types of the built-in
  data pack of 1.21.11 with their bodies.
- **Client decode:** run `run.sh` for 1.21.10 with the vanilla client of 1.21.10 behind the frame
  tee. A data pack gives the eight enchantments whose bodies differ between the versions, in the
  1.21.11 form after TR773-CFG-006. These are `minecraft:lunge` and the seven enchantments whose
  item tags change. It also gives the item tags of these bodies and puts `minecraft:lunge` in two
  enchantment tags. The console gives two stacks with `minecraft:lunge` and sends a text with three
  sprite objects: one of `minecraft:items`, one of `minecraft:celestials` and one of
  `minecraft:blocks`. The client selects the core pack of 1.21.10. Thus the server sends a full
  body only for the eight entries of the data pack. The body comparison shows that the other
  bodies are equal in both versions. The client decodes the bodies and the stacks, shows the text
  and stays connected.
- **Client injection:** run `run.sh` for 1.21.10 with the vanilla client and the injector of
  `tools/vanilla-server/experiments/translation-776/`. The injector sends `entity_event` with the
  event 2 for the entity of the player.
- **Client jars:** read the atlas definitions and the environment textures of the client jars of
  1.21.10 and 1.21.11.
- **Body forms:** run `forms.sh` for 1.21.8, 1.21.10 and 1.21.11. Its data pack has one biome and
  one dimension type for each key of the body. Each such entry omits that key, or renames it. The
  pack also has the smallest valid forms, and for 1.21.8 and 1.21.10 two enchantments with no
  effect map and with an empty list of effects. Read which entries the loader rejects and the
  missing key of each error. Then run `run.sh` with the bot and the valid entries of `forms.py`, and decode the
  bodies of these entries with the report `registries`. Also read the biomes and the dimension
  types of the built-in data packs of the server jars.
- **Client forms:** run `run.sh` for 1.21.10 with the valid entries of `forms.py`, the vanilla
  client and an injector with no frames. The client gets the bodies of these entries, joins and
  leaves at the end of its input with no registry error.
- **Item patch:** run `run.sh` for 1.21.10 with the vanilla client of 1.21.10 in creative mode.
  Put `inject-log.py` of `translation-772/` between the client and the server. The inputs are
  `commands-item-creative.txt`, `client-input-item.txt` and `inject-item.txt` of
  `tools/vanilla-server/experiments/translation-772/`. When the client sends the chat text `slot`,
  the injector sends `container_set_slot` for the container 0 and the slot 36. The stack is 1
  stone. Its patch adds `minecraft:max_stack_size` with the value 64, and removes
  `minecraft:custom_name`. The client opens its inventory. Read the stack in the
  `set_creative_mode_slot` of the client.
- **Lock capture:** run `run.sh` for 1.21.11 with `commands-lock-774.txt`, and for 1.21.10 with
  `commands-lock-773.txt`. The console gives three stones:
  1. a stone with a `minecraft:lock` that holds one item;
  2. a stone with a lock that holds an item, exact components and partial predicates. On 1.21.11,
     the exact components have `minecraft:use_effects`, and the partial predicates have the key
     `minecraft:custom_name`;
  3. a stone with `minecraft:debug_stick_state`, `minecraft:recipes`, `minecraft:container_loot`,
     `minecraft:intangible_projectile` and `minecraft:map_decorations`. The recipe key and the loot table key are `mcrs:none`.

  The item of the first lock is `minecraft:nautilus_spawn_egg` on 1.21.11 and
  `minecraft:squid_spawn_egg` on 1.21.10. Compare the stacks of `container_set_slot`.
- **Lock injection:** run `run.sh` for 1.21.10 with the vanilla client of 1.21.10, `inject-log.py`
  of `translation-772/` and `inject-lock.txt`, as the team injection of `translation-772.md`
  states. At each marker, the injector sends one packet and then a `ping`:
  1. `container_set_slot` with a stone with `minecraft:recipes` `["mcrs:none"]`;
  2. the same with `minecraft:container_loot` `{loot_table: "mcrs:none"}`;
  3. the same with a lock `{items: "minecraft:squid_spawn_egg"}`;
  4. `system_chat` with a `show_entity` hover with `uuid` as a String in the hyphenated form;
  5. `container_set_slot` with a stone with a lock `{items: "minecraft:nautilus_spawn_egg"}`.

  Do one more run with `inject-lock-type.txt`. It sends a stone with a lock whose `components`
  has the key `minecraft:use_effects`, between two pings.
- **Value forms:** run the lock injection with `inject-forms.txt`. It sends the packets of the
  value forms experiment of `translation-772.md`, with `minecraft:squid_spawn_egg` in place of
  `minecraft:iron_nugget`.
- **Lock tag:** run the lock injection with `inject-lock-tag.txt`. It sends the packets of the lock
  tag experiment of `translation-772.md`.

No experiment of this document observes what a player sees on the screen.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TR773-GEN` | the general rules of the hop |
| `TR773-CFG` | the CONFIGURATION state: known packs, registries, bodies, tags |
| `TR773-SUB` | the substitutes of source-only keys |
| `TR773-CHK` | the chunk data |
| `TR773-PLAY` | the PLAY packets, clientbound |
| `TR773-ENT` | entity types and entity data |
| `TR773-TXT` | text components |
| `TR773-ITEM` | item stacks and their components |
| `TR773-CMD` | the command tree |
| `TR773-SB` | the serverbound packets |
| `TR773-EMU` | an emulation: the hop sends a packet that the source did not send |

An emulation rule is in the section of its subject.

### 0.5 Scope

In scope: each packet of the CONFIGURATION and PLAY states in both directions of this hop.

Out of scope: the handshake and LOGIN (`login.md`), the frame format (`compression.md`), the other
hops, and a server of 773 with a client of 774.

---

## 1. General rules

### TR773-GEN-001: Chain of hops

- **Observer:** a user of the library.
- **Behavior:** the native server has protocol 778. A session of protocol N applies each down hop
  from 778 to N in order. Each hop takes the output of the hop above it.
- **Behavior:** the session applies each up hop from N to 778 in the reverse order.
- **Behavior:** this document states one hop, from 774 to 773. The hop above it is the hop from
  775 to 774. The hop below it is in `translation-772.md`.
- **Behavior:** a plugin sees no protocol version. It sends the same packets to each client.

Provenance: `design`. Reason: an owner decision makes the plugins independent of the version.
Kind: semantic. Confidence: high.

### TR773-GEN-002: Packet ids

- **Observer:** the client of 773.
- **Behavior:** the hop finds each packet by its name in the packet table of its version. A
  packet with the same name in both tables keeps its body, except where a rule of this document
  changes it.
- **Changes of the tables:** in PLAY, clientbound, the source name `minecraft:mount_screen_open`
  has the target name `minecraft:horse_screen_open`, at the same id (TR773-PLAY-002). Each other
  table of each state is equal in both versions.

Provenance: `black_box_confirmed` (`packets.json` of both versions). Kind: wire. Confidence: high.

### TR773-GEN-003: Ids of registry entries

- **Observer:** the client of 773.
- **Behavior:** each field that carries the numeric id of an entry of a static registry maps the
  id by a join by key. This applies in each packet, item stack, entity data value and particle.
- **Behavior:** a source-only key maps by section 3.
- **Registries with changed ids:**

| Registry | Entries, 774 to 773 | Source-only keys | Shifted ids |
|----------|---------------------|------------------|-------------|
| `minecraft:item` | 1505 to 1488 | 17 | 356 |
| `minecraft:entity_type` | 157 to 153 | 4 | 133 |
| `minecraft:sound_event` | 1838 to 1771 | 67 | 1692 |
| `minecraft:data_component_type` | 104 to 96 | 8 | 91 |
| `minecraft:custom_stat` | 77 to 76 | 1 | 54 |
| `minecraft:mob_effect` | 40 to 39 | 1 | 0 |

- **Equal registries:** `minecraft:block` and its states, `minecraft:particle_type`,
  `minecraft:menu`, `minecraft:potion`, `minecraft:fluid`, `minecraft:block_entity_type` and
  `minecraft:command_argument_type` are equal in both versions.
- **Registries with no form in 773:** `minecraft:attribute_type`,
  `minecraft:environment_attribute`, `minecraft:game_rule`, `minecraft:permission_check_type`,
  `minecraft:permission_type` and `minecraft:slot_source_type`. No packet carries a numeric id of
  these registries. Section 2 removes their keys from the bodies.
- **Postcondition:** the down hop never sends an id that the target version does not have.

Provenance: `black_box_confirmed` (`registries.json` of both versions) for the tables, `design`
for the map. Kind: wire. Confidence: high.

### TR773-GEN-004: A rule for each packet

- **Observer:** a user of the library.
- **Behavior:** each clientbound packet of 774 has one of four rules for 773. The rules are the
  same body, a changed body, an emulation and a counted degradation.
- **Behavior:** each serverbound packet of 773 has the same body or a changed body.
- **Behavior:** the hop never drops a packet with no count. A counted degradation is the minimum.
- **Counters:** each change of the hop follows the steps of `translation-777.md`, TR777-GEN-004.
  A counted degradation of this document adds 1 to `dropped` when the hop does not deliver the
  packet. In each other case, it adds 1 to `degraded` (TR777-GEN-004, item "Older hops"). Each rule
  that removes or adds a packet, a value or an entry names its counter in an item "Count".
- **Untranslatable value:** a rule can meet a value that it cannot map. Then the server closes the
  session as an internal close (`login.md`, LOGIN-OTH-005).
- **Malformed wire:** a serverbound packet that does not decode in the form of 773 closes the
  session as a protocol close. The text is that of each decode error of a serverbound packet
  (`nbt-quota.md`, NBQ-REF-002).
- **Complete tables:** each source-only key of the registries of TR773-GEN-003 has a substitute or
  a rule of section 3. A new version report with a source-only key that has neither is an error
  before the translation starts.

Provenance: `design`. Reason: an owner decision forbids a silent drop. Kind: semantic. Confidence:
high.

### TR773-GEN-005: Copies, clock and state of the hop

- **Observer:** a user of the library.
- **Copies:** the transform of a session runs in three copies. Each copy keeps its own state of the
  session. No copy reads the state of another copy.

| Copy | Input | Order of the input |
|------|-------|--------------------|
| queue copy | each clientbound packet of the server that is not a packet of the writer copy | the order in which the server appends the packets to the connection |
| writer copy | each packet of the writer copy | the order of the wire |
| reader copy | each serverbound packet of the client | the order of the client |

- **Facts:** a rule reads a value only in the copy that writes it. Section "Facts between the
  copies of a transform" of `docs/rfd/0059-versions-and-protocol-compatibility.md` gives the only
  exceptions: a fact from the queue copy to the writer copy, and a fact from the queue copy to the
  reader copy. No value goes from the reader copy to another copy. No value goes from the writer
  copy to the reader copy. No rule of this document uses a fact.
- **Packets of the writer copy:** the rules of this document need these clientbound packets of
  PLAY in the writer copy: `add_entity`, `remove_entities`, `set_entity_data`,
  `open_screen`, `mount_screen_open`, `container_close`, `container_set_content`,
  `container_set_data`, `container_set_slot` and `set_time`. A hop above can add a packet for its
  own rules. When one hop of the route handles a
  packet in its writer copy, each hop of the route handles that packet in its writer copy.
- **Other records:** the writer copy also gets each packet that is not a packet of the writer
  copy, in the form of the client of the session and in the order of the wire. It does not change
  such a packet. A rule of
  this hop reads only two facts from these packets: the entity id of the player in `login`, and the
  change to CONFIGURATION at `start_configuration`. No hop of the route changes these two facts.
- **Input:** the hop does not read the data pack or the levels of the server.
- **Data:** the hop also uses the version reports of section 0.3 and the tables of this document.
  Examples are the defaults of an attribute and the values of the vanilla dimension types
  (TR773-CFG-004).
- **Held packets:** in CONFIGURATION, the queue copy can hold a clientbound packet until a later
  clientbound packet arrives. Only TR773-CFG-005 holds packets.
- **Writes:** the queue copy and the writer copy write a clientbound packet only while they handle a
  clientbound packet. The reader copy writes only serverbound packets. A packet that the hop adds
  goes to the client before the packet that the hop handles.
- **Clock:** the game time of the hop is the only clock of the hop. Only the writer copy keeps it.
  It changes only at a `set_time` and at the change to CONFIGURATION.
- **Start:** before the first `set_time` of the session, the game time of the hop is 0. At each
  change to CONFIGURATION, the game time of the hop becomes 0 again. The 774 server sends
  `set_time` after `login` and before the first entity of the session.
- **Other server:** a proxy can connect the client to another server at a change to
  CONFIGURATION. The game time of that server can be less than the game time of the hop.
- **Accuracy:** the game time of the hop is never more than the game time of the server. The
  difference is the count of server ticks after the last `set_time`, or the game time of the
  server before the first `set_time` after a change to CONFIGURATION. A vanilla server of 774 sends
  `set_time` every 20 ticks. A server can send it less often, and no rule of this document needs an
  interval.
- **State:** for each session, each copy keeps these values:

| Copy | Value | Rule |
|------|-------|------|
| queue copy | the held registry data packets and the dimension type of each biome | TR773-CFG-005 |
| queue copy | the two added biome tags | TR773-CFG-008 |
| writer copy | the entity types of the ids | TR773-ENT-005 |
| writer copy | the game time of the hop | this rule |
| writer copy | the end times of the anger | TR773-EMU-001 |
| writer copy | the container id of a mount screen that the hop did not send | TR773-PLAY-002 |
| reader copy | no value | none |

Provenance: `design` for the copies, the clock and the state. Reason: each hop sees only the forms
of its two versions, and the serverbound packets reach only the reader copy. The entity packets and
`set_time` reach only the writer copy, so the clock and the state of the entities are in that copy.
`black_box_confirmed` (server capture) for the interval of `set_time` and its place before the first
entity. The reset at the change to CONFIGURATION keeps the clock below the game time of each
server. Kind: semantic. Confidence: medium.

---

## 2. Configuration

### TR773-CFG-001: Known packs

- **Observer:** the client of 773.
- **Behavior:** as `translation-777.md`, TR777-CFG-001, with 774 and 773 in place of 778 and 777. The
  version of the core pack of the game is the name of the game version. Protocol 773 has the releases
  `1.21.9` and `1.21.10`, so the offer has two core packs.

Provenance: `black_box_confirmed` (server capture, client decode) for the pack version, `design`
for the rest. Kind: wire. Confidence: high.

### TR773-CFG-002: Synchronized registries

- **Observer:** the client of 773.
- **Behavior:** the server sends the registry data packets in this order: biome, chat type, trim
  pattern, trim material, wolf variant, wolf sound variant, pig variant, frog variant, cat
  variant, cow variant, chicken variant, painting variant, dimension type, damage type, banner
  pattern, enchantment, jukebox song, instrument, test environment, test instance, dialog.
- **Behavior:** `minecraft:zombie_nautilus_variant` and `minecraft:timeline` have no form in 773.
  The server sends no registry data packet for them.
- **Witness:** the vanilla server of 774 sends both registries. It sends
  `minecraft:zombie_nautilus_variant` with 2 entries after `minecraft:chicken_variant`, and
  `minecraft:timeline` with 4 entries as the last registry. The update tags packet of 774 has 4
  tags of `minecraft:timeline`. TR773-CFG-008 removes them.
- **References to removed registries:** the field `timelines` of a dimension type names a tag of
  `minecraft:timeline`, and TR773-CFG-004 removes that field. The entity data of a zombie nautilus
  names a variant, and TR773-ENT-004 removes that value.
- **Held packets:** the hop holds the registry data packets by TR773-CFG-005. It writes them in the
  order in which it gets them. Thus the client gets the order of this rule.
- **Count:** each registry that the hop removes adds 1 to `pruned` (TR777-GEN-004, step 4).
- **Source-only entries:** the vanilla registries of 774 have two entries that 773 does not
  have. `minecraft:spear` is entry 37 of 50 of the damage types. `minecraft:lunge` is entry 21 of
  43 of the enchantments.
- **Behavior:** the down hop keeps each entry of each other registry, in the same order. It keeps a
  source-only entry at its place. The client of 773 accepts it (TR773-CFG-003). Thus each id in a
  packet, for example the damage type of `damage_event`, needs no map.
- **Other entries:** each other entry has the same key and the same place in both versions.

Provenance: `black_box_confirmed` (server capture) for the order, the entries and the witness.
Kind: wire. Confidence: high.

### TR773-CFG-003: What the client of 773 accepts in a body

- **Observer:** the client of 773.
- **Behavior:** the client decodes each body by the form of 773. A body that does not decode stops
  the configuration with an error, and the client leaves the server.
- **Behavior:** the client ignores a field of a body that the form of 773 does not have.
- **Behavior:** a reference by key to an entry of a static registry must name a key of 773. A key
  that 773 does not have is an error of the decode.
- **Behavior:** the client accepts a key of a synchronized registry that its own pack does not
  have. It accepts a stack whose enchantment is such a key.
- **Behavior:** a reference to a tag that 773 does not have decodes. An example is
  `#minecraft:enchantable/melee_weapon` in the body of an enchantment.

Provenance: `black_box_confirmed` (client decode) for the extra key `minecraft:lunge`, its stacks
and the tags of 774. `source_suggested` for the decode errors and for the field that 773 does not
have. Reason: an experiment for these needs a proxy that changes a body, and no tool of `README.md`
does this. Kind: client agreement. Confidence: medium.

### TR773-CFG-004: Body of a dimension type

- **Observer:** the client of 773 and a player, through the sky, the fog, the clouds and the
  predictions of the client.
- **Source form:** 774 states the climate of a dimension type as environment attributes. The
  fields are `has_fixed_time`, `skybox`, `cardinal_light`, `attributes` and `timelines`, and the
  fields that 773 also has.
- **Absent source fields:** 774 can omit `has_fixed_time`, `skybox`, `cardinal_light`,
  `attributes` and `timelines`. The down hop reads an absent field as its default:

| 774 field | Value when absent |
|-----------|-------------------|
| `has_fixed_time` | `false` |
| `skybox` | `overworld` |
| `cardinal_light` | `default`, which is not `nether` |
| `attributes` | an empty map |
| `timelines` | no timeline |

- **Witness:** the vanilla 774 body of `minecraft:overworld` has no `has_fixed_time`, `skybox` and
  `cardinal_light`. Its 773 body has `natural` `true`, a `cloud_height` and no `fixed_time`.
- **Kept fields:** `has_skylight`, `has_ceiling`, `coordinate_scale`, `min_y`, `height`,
  `logical_height`, `infiniburn`, `ambient_light`, `monster_spawn_light_level` and
  `monster_spawn_block_light_limit` do not change.
- **Synchronized attributes:** the body of 774 has only the attributes that the server
  synchronizes. `minecraft:gameplay/bed_rule`, `minecraft:gameplay/respawn_anchor_works` and
  `minecraft:gameplay/can_start_raid` are not in the body of a 774 server. The hop does not see
  their values.
- **Value of an attribute:** the value is the value of TR773-CFG-009 for the dimension type. The
  table "Defaults" gives the default of each attribute that this rule reads.
- **Defaults:**

| Attribute | Default in 774 |
|-----------|----------------|
| `minecraft:gameplay/water_evaporates` | `false` |
| `minecraft:gameplay/bed_rule` | a rule with `explodes` `false` |
| `minecraft:gameplay/respawn_anchor_works` | `false` |
| `minecraft:gameplay/piglins_zombify` | `true` |
| `minecraft:gameplay/can_start_raid` | `true` |
| `minecraft:visual/cloud_height` | 192.33 |

- **Form of the bed rule:** the value of `minecraft:gameplay/bed_rule` is a compound with these
  fields. The down hop reads an entry by TR773-CFG-009, and it uses only `explodes`. Thus an entry
  with no `can_sleep` is an untranslatable value.

| Field | Value | When absent |
|-------|-------|-------------|
| `can_sleep` | `always`, `when_dark` or `never` | required |
| `can_set_spawn` | `always`, `when_dark` or `never` | required |
| `explodes` | a Boolean | `false` |
| `error_message` | a text component | no message |

- **Fields of the absent attributes:** `bed_works`, `respawn_anchor_works` and `has_raids` come from
  the three attributes that are not in the body. For each of these fields, the down hop applies the
  first step that gives a value:
  1. The attribute map has an entry for the attribute of the field. The field gets its value by the
     table "Written fields", from the value of TR773-CFG-009.
  2. The key of the dimension type is in the table "Vanilla dimension types". The field gets the
     value of that table.
  3. The field gets its value by the table "Written fields", from the default of the attribute.
- **Vanilla dimension types:** these are the values of the vanilla bodies of 773.

| Key | `bed_works` | `respawn_anchor_works` | `has_raids` |
|-----|-------------|------------------------|-------------|
| `minecraft:overworld` | `true` | `false` | `true` |
| `minecraft:overworld_caves` | `true` | `false` | `true` |
| `minecraft:the_nether` | `false` | `true` | `false` |
| `minecraft:the_end` | `false` | `false` | `true` |

- **Wrong value:** a data pack can set one of the three attributes in a dimension type. The client
  of 773 then gets the value of step 2 or of step 3, not the value of the server. Examples are a
  dimension type of a data pack where respawn anchors work, and a data pack that changes the bed
  rule of `minecraft:the_nether`.
- **Written fields:**

| 773 field | Value |
|-----------|-------|
| `fixed_time` | absent when `has_fixed_time` is `false`; otherwise 18000 when `effects` is `minecraft:the_nether`, and 6000 for each other value |
| `ultrawarm` | `minecraft:gameplay/water_evaporates` |
| `natural` | `true` when `skybox` is `overworld` |
| `bed_works` | `false` when `explodes` of the bed rule is `true`, `true` otherwise |
| `respawn_anchor_works` | `minecraft:gameplay/respawn_anchor_works` |
| `piglin_safe` | the inverse of `minecraft:gameplay/piglins_zombify` |
| `has_raids` | `minecraft:gameplay/can_start_raid` |
| `effects` | `minecraft:the_end` when `skybox` is `end`; `minecraft:the_nether` when `skybox` is `none` and `cardinal_light` is `nether`; `minecraft:overworld` otherwise |
| `cloud_height` | the floor of `minecraft:visual/cloud_height` when `skybox` is `overworld`; absent otherwise |

- **Removed fields:** the down hop removes `has_fixed_time`, `skybox`, `cardinal_light`,
  `attributes` and `timelines`.
- **Written form:** the 773 body has the 10 kept fields and the fields of the table "Written
  fields". The client of 773 requires each of them, except `fixed_time`, `cloud_height` and
  `effects`. 774 also requires each kept field. Thus the down hop writes each required field for
  each body that it gets.
- **Count:** some attributes of the removed map go to no field of this rule and to no field of
  TR773-CFG-005. Each such attribute adds 1 to `pruned` (TR777-GEN-004, step 4). Each other change of
  this rule adds to no counter.
- **Timelines:** the down hop ignores each timeline. The client of 773 computes the time of day by
  its own rules.
- **Fixed time:** a fixed-time dimension of 774 gets its time from its timelines. The vanilla
  nether and end have only the timeline `minecraft:villager_schedule`. The values 18000 and 6000 are
  those of the vanilla bodies of 773.
- **Result:** for the vanilla dimension types of 774, the down hop writes the vanilla bodies of
  773.

Provenance: `black_box_confirmed` (server capture, body comparison) for the forms, the attributes
in the body, the table "Vanilla dimension types" and the result. `black_box_confirmed` (body
forms) for the absent source fields, the form of the bed rule and the written form. The built-in
data pack of 1.21.11 omits `explodes` in the bed rule of `minecraft:overworld`, and the bed rule
of the nether and of the end has `explodes` `true`. `source_suggested` for the
defaults of the three gameplay attributes that are not in the body. Reason: no packet of a 774
server carries them, so no experiment of section 0.3 observes them. `design` for the values and the
steps. Reason: each 773 field gets the attribute that controls the same behaviour. The floor of the
cloud height 192.33 of 774 gives the 192 of 773. Without step 2, the vanilla nether gets `true`,
`false` and `true`, and the vanilla end gets `bed_works` `true`. Kind: wire. Confidence: medium.

### TR773-CFG-005: Body of a biome

- **Observer:** a player, through the colours, the fog, the particles, the sounds and the music.
- **Source form:** in 774, the effects of a biome keep only the water colour, the foliage colour,
  the dry foliage colour, the grass colour and the grass colour modifier. The other values are
  environment attributes of the biome.
- **Written form:** the 773 body has the fields `has_precipitation`, `temperature`, `downfall`,
  `temperature_modifier` and `effects`. The down hop copies the first four fields with no change.
  Both versions require `has_precipitation`, `temperature`, `downfall` and `effects`.
  `temperature_modifier` is optional in both versions. The down hop writes `effects` for each body
  by the table "Written effects".
- **Value of an attribute:** the value is the value of TR773-CFG-009 for the biome, with the
  dimension type of the biome.
- **Dimension type of a biome:** the down hop selects it by the biome tags of the update tags packet
  of CONFIGURATION. It applies the first step that matches:
  1. The biome is in `#minecraft:is_overworld`: the dimension type `minecraft:overworld`.
  2. The biome is in `#minecraft:is_nether`: the dimension type `minecraft:the_nether`.
  3. The biome is in `#minecraft:is_end`: the dimension type `minecraft:the_end`.
  4. Otherwise: the dimension type `minecraft:overworld`.
- **No such dimension type:** the registry data of the session can have no dimension type with
  the selected key. Then the biome has no entry of a dimension type.
- **Held packets:** the 774 server sends the registry data packets, then the update tags packet,
  then `finish_configuration`. The biome registry comes first. The queue copy holds each registry
  data packet of CONFIGURATION. At the update tags packet, it writes the held packets in their
  order, and then the update tags packet. The update tags packet of CONFIGURATION and of PLAY is
  not a packet of the writer copy (TR773-GEN-005).
- **No tags:** when `finish_configuration` comes before an update tags packet, the down hop writes
  the held packets before `finish_configuration`. Then no biome is in a tag, and step 4 applies.
- **Vanilla data:** in the vanilla data of 774, the three tags hold the biomes that the overworld,
  the nether and the end generate. `minecraft:the_void` is in none of them.
- **Wrong cases:** the 773 body has one value for each biome. The value is not that of the server
  in these cases:
  - a biome of a level whose dimension type is not the dimension type of the biome. An example is
    a level of a data pack with its own dimension type;
  - a biome that two levels with different dimension types generate.
- **Colours:** 774 can write a colour as a string `#rrggbb`, as an Int, or as a list of three
  floats. 773 requires an Int `0xRRGGBB`. The down hop computes each colour in the float channels
  of `environment-attributes.md`, ENVA-TYPE-002 and ENVA-MOD-006. It writes each byte by
  ENVA-TYPE-003: `floor(clamp(c, 0, 1) · 255)`, in float arithmetic. It drops the alpha part.
- **Same bytes:** a string or an Int that no modifier changes keeps its red, green and blue bytes.
  An example is `#9e814d`, which becomes the Int 10387789. Each of the 256 bytes keeps its value
  through the steps of the item "Colours" in float arithmetic.
- **Witness of the floor:** the server of 774 loads the list `[0.5, 0.25, 1.0]` as a colour. It
  writes `#7f3fff` in the body. Thus 127.5 becomes 127, and 63.75 becomes 63.
- **Written effects:** the 773 effects have the keys of this table. The column "773" tells
  whether the client of 773 requires the key.

| 773 effect | 773 | Value |
|------------|-----|-------|
| `fog_color` | required | `minecraft:visual/fog_color` |
| `sky_color` | required | `minecraft:visual/sky_color` |
| `water_fog_color` | required | `minecraft:visual/water_fog_color` |
| `water_color` | required | `water_color` of the effects of 774; 774 also requires it |
| `foliage_color`, `dry_foliage_color`, `grass_color`, `grass_color_modifier` | optional | the same field of the effects of 774; absent when 774 has none |
| `particle` | optional | the compound of the item "Particle"; absent when `minecraft:visual/ambient_particles` is empty |
| `ambient_sound` | optional | the `loop` of `minecraft:audio/ambient_sounds`; absent when it has no `loop` |
| `mood_sound` | optional | the `mood` of `minecraft:audio/ambient_sounds`, with the same four fields; absent when it has no `mood` |
| `additions_sound` | optional | the first entry of the `additions` of `minecraft:audio/ambient_sounds`, with the same two fields; absent when it has no entry |
| `music` | optional | the list of the item "Music" |
| `music_volume` | optional | `minecraft:audio/music_volume`, a Float |

- **Each required key:** the four required colours get a value in each case. A colour attribute
  with no entry gets its default from the table "Defaults". Thus a body of 774 with no attribute
  map gives a body that the client of 773 decodes.
- **Particle:** an entry of `minecraft:visual/ambient_particles` has the fields `particle` and
  `probability`. The 773 `particle` has the fields `options` and `probability`, and the client of
  773 requires both. The down hop writes the `particle` of the first entry as `options`, and the
  `probability` of that entry as `probability`. The particle keeps its `type` and its options.
- **Mood and additions:** a mood has the fields `sound`, `tick_delay`, `block_search_extent` and
  `offset`. An addition has the fields `sound` and `tick_chance`. Both versions require each of
  these fields. The `additions` of 774 is one compound or a list of compounds.
- **Music:** the client of 773 requires a list, never one compound. Each entry of the list is a
  compound with the fields `data` and `weight`, and the client requires both. `data` has the fields
  `sound`, `min_delay`, `max_delay` and `replace_current_music`, and the client of 773 requires
  each of them. The down hop writes the list by these steps:
  1. The value of `minecraft:audio/background_music` has no `default` entry. The list is empty.
  2. Otherwise the list has one entry with the `weight` 1. Its `data` has the `sound`, the
     `min_delay` and the `max_delay` of the `default` entry.
  3. `replace_current_music` of `data` is the Boolean of the `default` entry. When the `default`
     entry has no such field, it is `false`.
- **Music of 774:** a music of 774 has the same four fields. 774 requires `sound`, `min_delay` and
  `max_delay`. `replace_current_music` is optional in 774, and its default is `false`. The
  vanilla server of 774 omits the field when it is `false`.
- **Empty list:** the down hop always writes `music`. The client of 773 selects the music by its
  own rules only when `music` is absent (item "Differences from the vanilla bodies of 773"). A
  774 value with no `default` entry gives no music, so the down hop writes an empty list. The
  vanilla 773 body of `minecraft:pale_garden` also has an empty list.

- **Defaults:** when no entry gives a value, the value is the default of the attribute in 774.

| Attribute | Default in 774 |
|-----------|----------------|
| `minecraft:visual/fog_color` | black |
| `minecraft:visual/sky_color` | black |
| `minecraft:visual/water_fog_color` | `#050533` |
| `minecraft:visual/water_fog_end_distance` | 96 |
| `minecraft:visual/ambient_particles` | an empty list |
| `minecraft:audio/ambient_sounds` | no loop, no mood and no additions |
| `minecraft:audio/background_music` | no entry |
| `minecraft:audio/music_volume` | 1.0 |

- **Music of a situation:** 774 can give a biome a `creative` music and an `underwater` music. 773
  has no field for them. The client of 773 selects the creative music and the underwater music by
  its own rules (TR773-CFG-008).
- **End sky:** the client of 773 multiplies the fog colour by 0.15 in a dimension with the effects
  `minecraft:the_end`. 774 sends the fog colour after this product. For a biome whose dimension
  type has the end skybox, the down hop changes the fog colour by these steps:
  1. It computes the byte `b` of each part by the item "Colours".
  2. It writes the integer that is nearest to `b / 0.15`, with a maximum of 255. The value
     `b / 0.15` is never halfway between two integers, so the result is the same in float and in
     double arithmetic.
- **Example of the end sky:** the 774 fog colour `#181318` of `minecraft:the_end` gives `#a07fa0`.
- **Removed field:** the down hop removes `attributes`.
- **Count:** each attribute of the removed map that this rule and TR773-CFG-008 do not read adds 1
  to `pruned` (TR777-GEN-004, step 4). Each other change of this rule adds to no counter.
- **Count of the music:** the value `false` for an absent `replace_current_music` is the default
  of 774. It keeps the meaning and adds to no counter (TR777-GEN-004, step 7).
- **Sounds:** each sound maps by TR773-SUB-004.
- **Differences from the vanilla bodies of 773:**
  - The end biomes get `#a07fa0` as the fog colour, and 773 has `#a080a0`. After the product of
    the client, both colours are equal within 1 part in 255.
  - The nether biomes get a black sky colour, and 773 has `#6eb1ff`. A dimension with the effects
    `minecraft:the_nether` shows no sky.
  - In 773, 28 biomes with the dimension type `minecraft:overworld` and each biome of the end have
    no music. One of the 28 is `minecraft:the_void`. The client then selects the music by its own
    rules. The down hop gives these biomes `minecraft:music.game` and `minecraft:music.end`.
  - The music of the end has `replace_current_music` `true` in the body of the dimension type
    `minecraft:the_end` of 774. The other vanilla music of 774 has no such field, so the down hop
    writes `false` for it, as 773 has.

Provenance: `black_box_confirmed` (body comparison) for the forms, the defaults and the
differences. `black_box_confirmed` (body forms) for the written form, for the keys that each
version requires, for the form of the particle and of the music, and for the floor of a float
colour. The data pack loader of each release is the observer of a required key, as in
`translation-772.md`, TR772-CFG-002. `black_box_confirmed` (client forms) for the smallest 773
body: the client of 1.21.10 decodes it. `design` for the clamp of a float colour, as
ENVA-TYPE-003 states. The server of 774 does not clamp: it writes the list `[1.5, -0.5, 0.5]` as
`#7e807f`. A vanilla server of 774 always writes a string, so only a value after a modifier or a
body of another server reaches the clamp. `black_box_confirmed` (server capture) for the order of
the CONFIGURATION packets and for the biomes of the three tags. `design` for the values and for the selection by tags. Reason:
the client of 773 shows the climate only from the biome. So each value comes from the attribute that
a client of 774 reads at a position in that biome. The configuration packets do not tell which
level generates a biome, and the three tags are the nearest data that they carry. Kind: wire.
Confidence: medium.

### TR773-CFG-006: Body of an enchantment

- **Observer:** the client of 773.
- **Behavior:** the down hop removes each part of a body whose type has no form in 773. A part is
  an entry of the effect map, or one effect of a list of effects.
- **Source-only types:**

| Registry | Source-only keys |
|----------|------------------|
| `minecraft:enchantment_effect_component_type` | `minecraft:post_piercing_attack` |
| `minecraft:enchantment_entity_effect_type` | `minecraft:apply_impulse`, `minecraft:apply_exhaustion` |
| `minecraft:enchantment_location_based_effect_type` | `minecraft:apply_impulse`, `minecraft:apply_exhaustion` |
| `minecraft:enchantment_level_based_value_type` | `minecraft:exponent` |
| `minecraft:enchantment_value_effect_type` | `minecraft:exponential` |

- **Nested types:** a level-based value or an effect inside another effect removes the smallest
  part that contains it, from the list of the effect map.
- **Behavior:** each other part keeps its form. A sound or a particle in it maps by section 3.
- **Vanilla bodies:** eight vanilla bodies of 774 differ from those of 773.
  - `minecraft:lunge` is a source-only entry (TR773-CFG-002). Its effect map has only
    `minecraft:post_piercing_attack`, so the down hop writes it with no effects.
  - `minecraft:sharpness`, `minecraft:smite`, `minecraft:bane_of_arthropods`,
    `minecraft:fire_aspect`, `minecraft:knockback`, `minecraft:looting` and
    `minecraft:sweeping_edge` name the item tags `#minecraft:enchantable/melee_weapon` and
    `#minecraft:enchantable/sweeping` of 774. 773 names `#minecraft:enchantable/sword`. The down
    hop keeps the names of 774, and the update tags packet carries these tags (TR773-CFG-008).
- **Result:** the client of 773 decodes each vanilla body of 774 after the removal.
- **Empty parts:** the effect map is optional in 773, and a list of effects can be empty. Thus a
  body is valid after the removal of each part of its effect map. The down hop keeps an empty list
  and an empty effect map.
- **Count:** each removed part adds 1 to `degraded` (TR777-GEN-004, step 6). A part inside a
  removed part adds nothing more.

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `black_box_confirmed` (body
comparison, client decode) for the vanilla bodies and the result, `black_box_confirmed` (body
forms) for the empty parts, `design` for the removal.
Reason: an unknown type stops the decode of the client (TR773-CFG-003), and the client uses an
effect of an enchantment only for its own predictions. Kind: wire. Confidence: high.

### TR773-CFG-007: Other bodies

- **Observer:** the client of 773.
- **Behavior:** the bodies of the other synchronized registries have the same form in both
  versions.
- **Source-only sound:** a sound key of TR773-SUB-004 maps to its substitute. Another source-only
  sound key becomes the direct form of a sound event: a compound with the key and no range. The
  client then plays nothing, unless a resource pack has that sound.
- **Other source-only keys:** each other reference by key maps by section 3.
- **Count:** as TR773-SUB-004 states for a sound.
- **Vanilla bodies:** the vanilla bodies of each registry of this rule are equal in both versions.
  The source-only damage type `minecraft:spear` is the only body with no 773 counterpart.

Provenance: `black_box_confirmed` (body comparison) for the forms, `design` for the map. Kind:
wire. Confidence: high.

### TR773-CFG-008: Tags

- **Observer:** the client of 773.
- **Behavior:** the update tags packet of the down hop has no registry that 773 does not have.
  These are the registries of TR773-CFG-002 with no form in 773 and the static registries of
  TR773-GEN-003 with no form in 773.
- **Unknown registry:** the down hop keeps a registry that neither version names. It sends the
  tags of that registry with no change, and it adds to no counter.
- **Behavior:** each tag of each other registry keeps its name. Each entry maps by a join by key.
  The down hop removes an entry when the client of 773 does not know its key. Such an entry is
  an entry of a static registry that has a substitute, for example a block or an item that only
  774 has. It does not
  put the substitute in the tag.
- **Kept entries:** a source-only entry of a synchronized registry stays in the session
  (TR773-CFG-002). Thus it stays in each tag that holds it, with its id. `minecraft:lunge` stays in
  the enchantment tags, and `minecraft:spear` stays in the damage type tags.
- **Order:** the entries of a tag keep their order.
- **Both states:** the rule applies to the update tags packet in CONFIGURATION and in PLAY.
- **Names of 774:** the down hop keeps a tag name that 773 does not have, for example the item tag
  `minecraft:enchantable/melee_weapon`. The bodies of 774 name these tags (TR773-CFG-006).
- **Added tags:** 774 has no biome tags `minecraft:has_closer_water_fog` and
  `minecraft:plays_underwater_music`. Attributes control these behaviours in 774. The down hop adds
  both tags to the biome tags. It computes each value by TR773-CFG-005, with the dimension type of
  the biome.
  - `minecraft:has_closer_water_fog`: each biome whose `minecraft:visual/water_fog_end_distance` is
    less than the default of the attribute, 96.
  - `minecraft:plays_underwater_music`: each biome whose `minecraft:audio/background_music` has an
    `underwater` entry.
  - The entries are in the order of the biome ids.
- **Added item tag:** 774 has no item tag `minecraft:enchantable/sword`, and seven fields of the
  enchantments of 1.21.10 name it. The down hop adds it with the entries of
  `minecraft:enchantable/sweeping`. Both tags hold `#minecraft:swords` in the data packs of their
  versions. A client that reads its own enchantments (TR773-CFG-001) thus finds the tag.
- **Added tags in PLAY:** the registry data packets come only in CONFIGURATION. The queue copy keeps
  the two added tags of the last CONFIGURATION, and it adds them to each update tags packet of PLAY.
  A change of `#minecraft:is_overworld`, `#minecraft:is_nether` or `#minecraft:is_end` in PLAY
  changes no dimension type of a biome.
- **Count:** each removed registry adds 1 to `pruned`, and each removed entry adds 1 to `pruned`
  (TR777-GEN-004, step 4). The added tags add to no counter.
- **Result for the vanilla data:** the first tag has `minecraft:swamp` and
  `minecraft:mangrove_swamp`, as in 773. The second tag has the 9 biomes of 774 with underwater
  music. The tag of 773 also has `minecraft:frozen_ocean` and `minecraft:deep_frozen_ocean`, and 774
  gives these two biomes no underwater music.
- **Other tags of 773 only:** the biome tags `minecraft:increased_fire_burnout`,
  `minecraft:snow_golem_melts` and `minecraft:without_patrol_spawns` control only the server. The
  down hop adds none of these tags.

Provenance: `black_box_confirmed` (server capture, body comparison) for the tags of each version
and for the attributes. `black_box_confirmed` (client decode) for the kept entries: the client of
773 accepts `minecraft:lunge` in two enchantment tags and stays connected. `design` for the
entries and the added tags. Reason: the client of 773
predicts with the tags of its own entries, so a substitute must not change them. The names of the
two added tags state a behaviour of the client: the water fog and the music. Kind: wire.
Confidence: medium.

### TR773-CFG-009: Value of an attribute in a body

- **Observer:** the client of 773 and a player, through the fields of TR773-CFG-004 and
  TR773-CFG-005 and the tags of TR773-CFG-008. A user of the library, through the counters and
  the internal close.
- **Inputs:** an attribute that TR773-CFG-004, TR773-CFG-005 or TR773-CFG-008 reads, and a body. The
  body is a dimension type, or a biome with the dimension type of TR773-CFG-005.
- **Read of an entry:** the down hop reads each entry of these attributes by the network form of
  `environment-attributes.md`, ENVA-MAP-002, "Behavior on read". ENVA-MOD-001 gives the modifiers
  and the arguments that are valid.
- **Value:** the down hop computes the value by these steps:
  1. The value is the default of the attribute (ENVA-TYPE-006). The tables "Defaults" of
     TR773-CFG-004 and TR773-CFG-005 give these defaults.
  2. When the dimension type has an entry for the attribute, the down hop applies that entry.
  3. For a biome only: when the biome has an entry for the attribute, the down hop applies that
     entry.
  4. The down hop sanitizes the value (ENVA-TYPE-004, item 3).
  5. TR773-CFG-004 and TR773-CFG-005 write the value in the fields of 773.
- **Modifiers:** each step applies an entry by ENVA-MOD-002 to ENVA-MOD-008. The float modifiers
  keep the sign of a zero (ENVA-MOD-003). A colour argument of `alpha_blend` on an `rgb_color` is
  an `argb_color` in each form of ENVA-TYPE-002.
- **Sanitize:** step 4 changes only `minecraft:audio/music_volume`, to `[0, 1]`, and
  `minecraft:visual/water_fog_end_distance`, to `[0, +∞]`. The other attributes of this rule have
  no range. A change of step 4 adds to no counter.
- **Colour channels:** a colour channel outside `[0, 1]` after step 3 is not an error. The write of
  TR773-CFG-005, item "Colours", clamps it, as ENVA-TYPE-003 states. This clamp adds to no counter.
- **Zero:** a Float zero in the 773 body is +0, as ENVA-MAP-002, write item 2, states.
- **Entry that does not read:** an entry of an attribute of this rule can fail the read of
  ENVA-MAP-002. Such an entry is an untranslatable value (TR773-GEN-004). The down hop does not
  clamp it and does not skip it. Examples:
  - an `alpha` of a float `alpha_blend`, or a `factor` of `blend_to_gray`, outside `[0, 1]`;
  - an `override` value of `minecraft:audio/music_volume` outside `[0, 1]`;
  - a modifier that ENVA-MOD-001 does not allow for the type;
  - a `default` music of `minecraft:audio/background_music` with no `sound`.
- **Other attributes:** the down hop does not read an entry of another attribute. It removes it
  and counts it by TR773-CFG-004 and TR773-CFG-005. An attribute id that the hop does not know is
  such an attribute.
- **Equality:** when each entry of the bodies reads by ENVA-MAP-002, the value after step 4 is
  equal to the value of ENVA-LAYER-001 with these inputs:
  - the attribute maps of the 774 bodies of the session, that is the view of a client of 774;
  - no layer 3, 4 or 5 of ENVA-LAYER-001;
  - for a biome, the biome layer of ENVA-LAYER-003, item 2, in a level of the dimension type of
    the biome;
  - for a dimension type, the dimension value of ENVA-LAYER-002.
- **Equality with the server:** this value is also the value of the server for the same inputs.
  A condition applies: each colour in the files of the server is a hex string or an integer. A
  colour in the list
  form can be off the grid of 1/255. The server writes such a colour in the body as a hex string
  (ENVA-MAP-002, write item 4), so the down hop reads a near colour. In each comparison of this
  item, −0 is equal to +0.

Provenance: `design` for the steps, the policy of an entry that does not read, and the equality.
Reason: the client of 773 shows the value that a client of 774 computes from the same bodies with no
timeline and no weather. A client of 774 stops at an entry that does not read (ENVA-MAP-002). Thus
a clamp or a skip gives the client of 773 a value that no client of 774 shows.
`black_box_confirmed` (load experiment of `environment-attributes.md`) for the entries that the
server of 774 refuses in a file. `source_suggested` for the refusal of the same entries in the
network form. Reason: a vanilla server never writes them, and no tool of `README.md` changes a body
on the way to a client. Kind: wire. Confidence: medium.

---

## 3. Substitutes

### TR773-SUB-001: Blocks

- **Observer:** the client of 773.
- **No change:** both versions have the same blocks, the same properties and 29671 block states in
  the same order. Thus each block state id keeps its value.

Provenance: `black_box_confirmed` (`blocks.json` of both versions). Kind: wire. Confidence: high.

### TR773-SUB-002: Entity types

- **Observer:** the client of 773 and a player.
- **Generating rule:** a source-only entity type maps to a 773 type in this order of preference:
  1. the type that the source type extends in its behaviour, with the same size;
  2. a type with the nearest size and the nearest look.
- **Override list:**

| 774 entity type | Substitute in 773 | Reason |
|-----------------|-------------------|--------|
| `minecraft:camel_husk` | `minecraft:camel` | the same size and the same entity data |
| `minecraft:parched` | `minecraft:skeleton` | a skeleton of the same size |
| `minecraft:nautilus` | `minecraft:squid` | a water animal of a near size |
| `minecraft:zombie_nautilus` | `minecraft:squid` | a water animal of a near size |

- **Behavior:** each other entity type keeps its key. The entity data of a substitute follows
  TR773-ENT-004.
- **Count:** a substitute adds to no counter (TR777-GEN-004, step 5). This applies to each
  substitute of section 3.

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `design` for the substitutes.
Kind: semantic. Confidence: low.

### TR773-SUB-003: Items

- **Observer:** the client of 773 and a player.
- **Generating rule:**
  1. The spawn egg of a source-only entity type maps to the spawn egg of the substitute of that
     type.
  2. Each other source-only item maps by the override list.
- **Override list:**

| 774 item | Substitute in 773 |
|----------|-------------------|
| each `minecraft:<tier>_spear` (wooden, stone, copper, iron, golden, diamond, netherite) | `minecraft:trident` |
| `minecraft:netherite_horse_armor` | `minecraft:diamond_horse_armor` |
| `minecraft:<m>_nautilus_armor` for copper, iron, golden and diamond | `minecraft:<m>_horse_armor` |
| `minecraft:netherite_nautilus_armor` | `minecraft:diamond_horse_armor` |

- **Components:** the client takes the default components from the substitute item. The patch of
  the stack maps by section 8.
- **Cooldown group:** the group of `cooldown` and of a stack maps by `translation-nbt.md`,
  TRN-NBT-006.
- **Spear:** the client of 773 starts a use when the player holds the use key with a trident. It
  sends `player_action` with the action "release use item" when the player releases the key. A
  spear of 774 also charges while the player holds the use key.

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `design` for the substitutes.
Reason: the client has no model and no name for a new item. A trident starts and ends a use as a
spear does. Kind: semantic. Confidence: low.

### TR773-SUB-004: Sound events

- **Observer:** a player.
- **Generating rule:** a source-only sound key maps by the first step that gives a key of 773.
  1. A key `entity.<t>.<e>`, with a source-only entity type `<t>`, becomes `entity.<s>.<e>`. `<s>`
     is the substitute of `<t>`.
  2. A key `entity.parrot.imitate.<t>` becomes `entity.parrot.imitate.<s>` in the same way.
  3. The key maps by the override list.
  4. Otherwise, the sound packet carries the direct form of the sound event with the 774 key. The
     client then plays nothing, unless a resource pack has that sound.
- **Override list:**

| 774 sound | Substitute in 773 |
|-----------|-------------------|
| `item.spear.hit`, `item.spear_wood.hit` | `item.trident.hit` |
| `item.spear.attack`, `item.spear_wood.attack` | `item.trident.hit` |
| `item.armor.equip_nautilus` | `item.armor.equip_generic` |
| `entity.zombie_horse.angry` | `entity.horse.angry` |
| `entity.zombie_horse.eat` | `entity.horse.eat` |

- **Namespace:** each key of this rule is in the namespace `minecraft`.
- **Count:** steps 1 to 3 add to no counter (TR777-GEN-004, step 5). Each sound of step 4 adds 1
  to `degraded`, because the client of 773 plays no sound for it (TR777-GEN-004, step 6).
- **Examples of step 1:** `entity.camel_husk.dash` becomes `entity.camel.dash`.
  `entity.nautilus.hurt` becomes `entity.squid.hurt`. `entity.nautilus.dash` has no 773 key after
  step 1, and step 4 applies.

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `design` for the map. Reason:
the substitute is the sound of the substitute entity or item. Kind: semantic. Confidence: low.

### TR773-SUB-005: Status effects

- **Observer:** a player.
- **Behavior:** the status effect `minecraft:breath_of_the_nautilus` maps to
  `minecraft:water_breathing`. Both are beneficial effects. The client shows the icon and the name
  of water breathing.
- **Behavior:** the rule applies in `update_mob_effect`, in `remove_mob_effect` and in each item
  component with a status effect.
- **Behavior:** the ids of the other effects do not change.
- **Count:** the substitute adds to no counter (TR777-GEN-004, step 5).

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `design` for the substitute.
Reason: both effects let the entity stay under water. Kind: semantic. Confidence: low.

### TR773-SUB-006: Custom statistics

- **Observer:** a player, through the statistics screen.
- **Behavior:** in `award_stats`, the down hop removes an entry with the custom statistic
  `minecraft:nautilus_one_cm`. The other entries of the packet stay.
- **Behavior:** the down hop removes an entry of the types mined, crafted, used, broken, picked up,
  dropped, killed or killed by when its block, item or entity type is source-only.
- **Count:** each removed entry adds 1 to `degraded` (TR777-GEN-004, step 6), as
  `translation-777.md`, TR777-PLAY-010, states for its hop. The down hop writes the new count of
  entries.
- **Reason of the counted degradation:** a substitute is not used for a statistic. Otherwise one
  statistic of 773 gets two entries in one packet, and the client shows only the last value.
- **Behavior:** the ids of the other statistics map by TR773-GEN-003.

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `design` for the drops. Reason:
no statistic of 773 counts the same distance, and a substitute does not count the same thing. Kind: wire. Confidence: medium.

---

## 4. Chunk data

### TR773-CHK-001: Sections, block entities and biomes

- **Observer:** the client of 773.
- **No change:** the block states, the block entity types and the biome ids are equal in both
  versions (TR773-SUB-001, TR773-CFG-002). The layout of the chunk data and of the light data is
  the same. Thus `level_chunk_with_light`, `chunks_biomes` and `light_update` keep their bodies.
- **Block entity data:** each text, item stack and id in the data of a block entity maps by
  sections 3, 7 and 8. The item component `minecraft:block_entity_data` holds the same data, and
  it maps by TR773-ITEM-006.
- **Beds:** the input of this hop has a bed entry for each block with a bed state
  (`translation-775.md`, TR775-CHK-002). Each entry keeps its place, and its type maps by a join
  by key. This hop adds no bed entry.

Provenance: `black_box_confirmed` (`blocks.json`, `registries.json`) for the ids,
`black_box_confirmed` (server capture) for the layout of `level_chunk_with_light` with its light
data in a flat world. `source_suggested` for `chunks_biomes` and `light_update`. Reason: the server
capture has no such packet. Kind: wire. Confidence: medium.

---

## 5. PLAY, clientbound

### TR773-PLAY-001: Packets with the same body

- **Observer:** the client of 773.
- **Behavior:** each PLAY packet that no rule of this document names keeps its body. Its ids of
  static registries map by TR773-GEN-003. Its texts map by section 7. Its item stacks map by
  section 8.
- **Witness:** in the server capture and in the actions, each packet name of both versions decodes
  by the same layout. 14 clientbound packet names have equal bodies in both versions, for example
  `commands`, `player_info_update` and `game_event`.

Provenance: `black_box_confirmed` (server capture, actions) for the packets of the experiments,
`source_suggested` for each other packet. Reason: the experiments do not make each packet. Kind:
wire. Confidence: medium.

### TR773-PLAY-002: Screen of a mount

- **Observer:** a player.
- **Behavior:** `mount_screen_open` of 774 and `horse_screen_open` of 773 have the same body: the
  container id, the column count and the entity id.
- **Witness:** when a player uses a camel while it sneaks, the server of 773 sends
  `horse_screen_open` and the server of 774 sends `mount_screen_open`. Both bodies are the
  container 1, 0 columns and the id of the camel.
- **Behavior:** the client of 773 opens the screen only for an entity of the horse family. This
  family includes `minecraft:camel`, the substitute of `minecraft:camel_husk`.
- **Copy:** the writer copy keeps the container id. `mount_screen_open`, the packets of the entity
  types and the later packets of this rule are packets of the writer copy (TR773-GEN-005).
- **Behavior:** the hop finds the type of the entity id by TR773-ENT-005. When the 773 type of the
  entity is not of the horse family, the down hop does not send the packet. It keeps the container
  id.
- **Later packets:** the down hop does not send a later packet for the kept container id. A later
  packet is `container_set_content`, `container_set_slot`, `container_set_data` or
  `container_close` with that container id.
- **End:** the hop forgets the kept container id at `container_close` with that id, at
  `open_screen` or `mount_screen_open`, and at the change to CONFIGURATION.
- **No kept type:** when the hop keeps no type for the entity id, the packet goes to the client.
- **Count:** each packet that the down hop does not send adds 1 to `dropped` (TR777-GEN-004,
  step 1), as `translation-777.md`, TR777-SUB-008, states for its hop.
- **Result:** the player of 773 does not see the screen of a nautilus or of a zombie nautilus.

Provenance: `black_box_confirmed` (actions) for the bodies, `source_suggested` for the client
behaviour, `design` for the removal and for the copy. Reason: no menu of 773 has the slots of the
screen of a nautilus. The entity types and the container packets are in the writer copy, so the kept
container id is also in that copy. The client behaviour shows only on the screen. Kind: semantic.
Confidence: medium.

### TR773-PLAY-003: Time of a world border change

- **Observer:** a player.
- **Behavior:** `initialize_border` and `set_border_lerp_size` carry the time of a change of the
  border size, a VarLong. 774 states it in ticks. 773 states it in milliseconds.
- **Behavior:** the down hop multiplies the time by 50.
- **Count:** the product keeps the meaning and adds to no counter (TR777-GEN-004, step 7).
- **Witness:** the command `worldborder set 100 10` on 773 sends 10000 milliseconds. On 774, the
  same command sends 10 ticks, and `worldborder set 200 10s` sends 200 ticks.
- **Once on the path:** only this hop changes the unit. The hops above it keep ticks
  (`translation-774.md`, TR774-PLAY-001). The hop of `translation-772.md` keeps
  milliseconds (TR772-PLAY-001).

Provenance: `black_box_confirmed` (server capture) for the units, `design` for the product. Kind:
wire. Confidence: high.

### TR773-PLAY-004: Entity event of a kinetic hit

- **Observer:** the client of 773.
- **Behavior:** 774 adds the entity event 2, a kinetic hit of a spear. The server sends it for
  the attacker after a hit with a spear that charges. The client of 773 has no event 2. The down
  hop does not send an `entity_event` with the event 2.
- **Count:** each such packet adds 1 to `dropped` (TR777-GEN-004, step 1).
- **Witness:** a husk with an iron spear that hits a player gives `damage_event` for the player and
  `entity_event` with the event 2 for the husk. A client of 773 that gets the event 2 for its own
  player shows no error and stays connected.
- **Behavior:** each other entity event does not change.

Provenance: `black_box_confirmed` (kinetic hit, client injection) for the event and for the client.
`design` for the removal. Reason: the event has no meaning in 773 for an entity of any type. Kind:
wire. Confidence: high.

### TR773-PLAY-005: Warning time of a world border

- **Observer:** a player near the world border.
- **Behavior:** `initialize_border` and `set_border_warning_delay` carry the warning time, a
  VarInt. 774 states it in ticks, and its default is 300. 773 states it in seconds, and its
  default is 15.
- **Witness:** the default of the server of 773 is 15, and the default of the server of 774 is
  300. The command `worldborder warning time 20` sends 20 on both servers. On 774, the value is 20
  ticks, and `worldborder warning time 20s` sends 400.
- **Behavior:** the 773 client and the 774 client use the warning time in the same way. Each
  shows the warning when the border reaches the player within the warning time.
- **Down hop:** the hop writes `floor((t + 10) / 20)`, with `t` the time in ticks. Thus 300
  becomes 15, and a time of 10 to 29 ticks becomes 1.
- **Count:** a time that is a multiple of 20 ticks keeps the meaning and adds to no counter
  (TR777-GEN-004, step 7). Each other time adds 1 to `degraded`, because the client gets another
  warning time (step 6).
- **Once on the path:** only this hop changes the unit. The hops above it keep ticks. The hop of
  `translation-772.md` keeps seconds.

Provenance: `black_box_confirmed` (server capture) for the units and the defaults,
`source_suggested` for the use by the client, `design` for the rounding. Reason: the warning shows
only on the screen. `world-border.md`, WBD-NET-003, confirms seconds in 772 and ticks in 778. Kind:
wire. Confidence: medium.

---

## 6. Entities

### TR773-ENT-001: Spawn of an entity

- **Observer:** the client of 773.
- **Behavior:** the entity type of `add_entity` maps by TR773-SUB-002. The other fields do not
  change.

Provenance: `design`. Kind: wire. Confidence: medium.

### TR773-ENT-002: Serializers of entity data

- **Observer:** the client of 773.
- **Behavior:** each entity data value carries the id of its serializer. The down hop maps the id
  by this table.

| 774 serializer id | 773 serializer id |
|-------------------|-------------------|
| 0 to 27 | the same id |
| 28, zombie nautilus variant | no form; TR773-ENT-004 removes the value |
| 29 to 37 | the id minus 1, 28 to 36 |
| 38, humanoid arm | 0, Byte; the value is the id of the arm: left 0, right 1 |

- **Lists:** 774 has 39 serializers, 0 to 38. 773 has 37 serializers, 0 to 36. Id 36 of 773 is
  the resolvable profile.
- **Witness:** a `minecraft:block_display` with a translation and a left rotation that are not
  the default. In 774, index 11 has the serializer 35 and index 13 has the serializer 36. In 773,
  they have 34 and 35. Index 23, the block state, has 14 in both.
- **Witness:** index 15 of a player with the left main arm has the serializer 38 and the value 0 in
  774. In 773, it has the serializer 0 and the value 0. The anger values have the serializer 2 in
  774 and 1 in 773. The owner of a nautilus has the serializer 13, and the variant of a zombie
  nautilus has 28.

Provenance: `black_box_confirmed` (`tools/vanilla-server/experiments/entity-data-forms/run.sh`
with `VANILLA_RELEASE` 1.21.10 and 1.21.11, server capture, layouts) for some ids. These are the
ids 0, 1, 2, 3, 8, 13, 14, 28 and 38 of 774 and the rows of the vector3 and the quaternion.
`source_suggested` for the other ids. Reason: the experiments send no value with these serializers. Kind: wire. Confidence:
medium.

### TR773-ENT-003: Changed indices of existing types

- **Observer:** the client of 773 and a player.
- **Main arm:** for `minecraft:player` and `minecraft:mannequin`, index 15 is the main arm. 774
  uses the humanoid arm serializer, and 773 uses a Byte. TR773-ENT-002 converts it.
- **Anger:** index 18 of `minecraft:bee` and index 21 of `minecraft:wolf` carry the anger. 774
  sends the game time at which the anger ends, a Long. The value −1 means no anger. 773 sends the
  remaining time of the anger in ticks, an Int.
- **Source behavior:** while the target of an angry wolf or bee is present, the server of 774
  sends a new end time on each tick. When it ticks the entity after the end time, it sends −1.
- **Target behavior:** the server of 773 sends the remaining time on each tick while the anger
  lasts. Its last value is 0.
- **Copy:** the writer copy maps the value. `set_entity_data` and `set_time` are packets of the
  writer copy (TR773-GEN-005).
- **Behavior:** the down hop writes the end time minus the game time of the hop (TR773-GEN-005),
  with a minimum of 0 and a maximum of 2147483647. For an end time of 0 or less, it writes 0.
- **Only these indices:** the down hop changes a Long to an Int only at index 18 of an id with the
  kept type `minecraft:bee`, and at index 21 of an id with the kept type `minecraft:wolf`
  (TR773-ENT-005). It also changes the serializer id 2 to 1 there. Each other Long keeps the
  serializer id 2 and its value (TR773-ENT-002).
- **Substitutes and ids with no type:** a bee and a wolf are never a substitute and never a
  source-only type. TR773-ENT-004 removes each index of a substitute whose serializer of 773 is not
  in the layout of the substitute type. An id with no kept type gets no anger map: TR773-ENT-005
  drops the packet when it has an index of 16 or more.
- **Accuracy:** the game time of the hop is never more than the game time of the server
  (TR773-GEN-005). Thus the value is never less than the remaining time on the server. It is too
  large by the difference that TR773-GEN-005 states. A value of 0 never comes before
  the end of the anger on the server.
- **Count:** the change of the value keeps the meaning and adds to no counter (TR777-GEN-004,
  step 7).

Provenance: `black_box_confirmed` (server capture) for the layouts and the behaviour of each
server, `design` for the values and for the clock. Reason: the client of 773 shows the anger while
the value is more than 0 (TR773-EMU-001). A value that is too large changes only the end of the
anger, and TR773-EMU-001 states that end. Kind: wire. Confidence: high.

### TR773-EMU-001: End of anger

- **Observer:** a player, through the eyes of an angry wolf and the look and sound of an angry
  bee.
- **Source behavior:** the client of 774 compares the end time with the game time. The server of
  774 sends −1 only when it ticks the entity (TR773-ENT-003). When the server does not tick the
  entity, the anger ends with no packet.
- **Target behavior:** the client of 773 shows the anger while the remaining time is more than 0.
- **Copy:** the writer copy keeps the end times. `set_entity_data`, `remove_entities` and
  `set_time` are packets of the writer copy (TR773-GEN-005).
- **Kept end time:** for each entity whose last anger value of TR773-ENT-003 was more than 0, the
  hop keeps the end time and the anger index.
- **Due:** a kept end time is due when the game time of the hop is equal to or more than the end
  time. The game time of the hop changes only at a `set_time`. Thus an end time becomes due only
  at a `set_time`.
- **Added packet:** the writer copy handles a `set_time` that makes a kept end time due. Before that
  `set_time`, it adds `set_entity_data` for the entity id, with the Int 0 at the anger index. Then
  it forgets the end time.
- **Packet that wins:** the hop adds no packet, and it forgets the end time, when the writer copy
  handles one of these packets before the end time is due:
  - `remove_entities` with that entity id;
  - `set_entity_data` with a new anger value for that entity id. TR773-ENT-003 maps the new value.
- **Forget:** the hop forgets each kept end time at the change to CONFIGURATION. Thus it never adds
  the packet before `login`.
- **End on the client:** the client of 773 ends the anger at the first of these packets:
  1. the anger value −1 of the server, which TR773-ENT-003 maps to 0. The server sends it when it
     ticks the entity after the end time. This end has no delay.
  2. the added packet at the first `set_time` after the end time. With a vanilla server of 774,
     this packet comes at most 20 ticks after the end time.
  3. `remove_entities` with that entity id.
- **Degradation:** when the server does not tick the entity and sends no `set_time`, the client of
  773 shows the anger after its end. The client of 774 ends it at the end time by its own clock.
  The client of 773 ends it at the next packet of the item "End on the client".
- **Count:** the added packet replaces no packet of the server. It adds to no counter of
  TR777-GEN-004. A late end adds to no counter, because the hop handles no packet at the end time.
- **Count down:** the rule gives the same result when the client of 773 counts the time down and
  when it does not. The added value 0 is then equal to the value of the client, or it ends the
  anger.

Provenance: `black_box_confirmed` (server capture) for the packets of each server and for the
interval of `set_time`. `source_suggested` for the clients. `design` for the emulation, the copy,
the clock and the degradation. Reason: without the added packet, the client of 773 can show the
anger after its end. Only the writer copy handles the entity packets and `set_time`, and no client
tick reaches that copy (TR773-GEN-005). The hop writes only while it handles a clientbound packet.
The look of anger shows only on the screen. Kind: semantic. Confidence: medium.

### TR773-ENT-004: Entity data of a substitute

- **Observer:** the client of 773.
- **Generating rule:** the down hop keeps each index whose serializer of 773 is the same in the
  layout of the substitute type. It removes each other index. An index that the substitute has and
  the source does not have keeps the default of the client.
- **Layouts:**

| 774 type | 774 indices above 15 | Kept for the substitute |
|----------|----------------------|-------------------------|
| `minecraft:camel_husk` | 16 baby, 17 flags, 18 dash, 19 last pose change tick | all |
| `minecraft:parched` | none | all |
| `minecraft:nautilus` | 16 baby, 17 tame flags, 18 owner, 19 dash | 16 |
| `minecraft:zombie_nautilus` | 16 baby, 17 tame flags, 18 owner, 19 dash, 20 variant | 16 |

- **Behavior:** the indices 0 to 15 are the indices of each living mob, and they stay.
- **Count:** a removed index adds to no counter, because only the source type has it (TR777-GEN-004,
  step 5).
- **Empty packet:** after the removal, a `set_entity_data` packet can have no index. The down hop
  does not send such a packet. Each such packet adds 1 to `dropped`, and its removed indices add
  nothing more (TR777-GEN-004, step 1).
- **Values:** in each kept value, each block state, item stack, particle, text and other id maps by
  sections 3, 7 and 8.

- **Witness:** a tame baby camel husk of 774 and a tame baby camel of 773 have the same values at
  16 and 17. A baby squid of 773 has index 16, a Boolean. A baby nautilus with an owner has 16, 17
  and 18 with the values of the table. A zombie nautilus of the variant `warm` has index 20.

Provenance: `black_box_confirmed` (server capture, layouts) for the layouts of 773 and for some
indices of 774. These are 16, 17 and 19 of the camel husk, 16 to 18 of the nautilus and 20 of the
zombie nautilus.
`source_suggested` for the dash indices and for 16 to 19 of the zombie nautilus. Reason: no
experiment makes a dash, a baby zombie nautilus or a tame zombie nautilus. `design` for the rule.
Kind: wire. Confidence: medium.

### TR773-ENT-005: Entity type of an entity id

- **Observer:** the client of 773 and a user of the library.
- **Behavior:** TR773-ENT-003, TR773-ENT-004 and TR773-PLAY-002 need the entity type of an id. The
  hop keeps the type of each id from `add_entity` until `remove_entities` for each session.
- **Copy:** the writer copy keeps the types. `add_entity`, `remove_entities` and `set_entity_data`
  are packets of the writer copy (TR773-GEN-005).
- **Player of the session:** `login` has the entity id of the player of the session, with no
  `add_entity`. The hop keeps the type `minecraft:player` for this id from `login`. The writer copy
  reads this id from `login` by the item "Other records" of TR773-GEN-005. This id is not in the
  limit, and `remove_entities` does not remove it.
- **Limit:** the hop keeps at most 4096 ids for each session. A user can configure this value. Over
  the limit, the spawn goes to the client, and the hop keeps no type for its id.
- **Count:** each spawn over the limit adds 1 to `entity_cap_reached`.
- **Change of level:** a `respawn` does not change the id of the player, so its type stays. The
  client drops the entities of the old level at a `respawn` to another level. The server can omit
  their `remove_entities` (`dimension-change.md`, DIM-CHG-007). Thus the hop forgets their types at
  that `respawn` and at each `login`. A `respawn` in the same level keeps the types.
- **End:** at the change to CONFIGURATION, the hop forgets each kept type, also the type of the
  player. The next `login` gives the id of the player again.
- **Never too early:** the hop never forgets a type for another reason. A type that the hop forgot
  too early gives wrong entity data.
- **Behavior:** the down hop does not send a `set_entity_data` for an id with no kept type when the
  packet has an index of 16 or more. Such a packet adds 1 to `dropped` (TR777-GEN-004, step 1).
- **Exception:** a `set_entity_data` for an id with no kept type, with each index below 16, goes to
  the client. Its values map by TR773-ENT-002. No rule of this document changes an index below 16
  by the entity type, so the packet is correct for each type.

Provenance: `design`. Reason: an owner decision sets the limit. The exception follows
`translation-777.md`, TR777-ENT-003. The entity packets reach only the writer copy, so the types are
in that copy. `source_suggested` for the removals after a change of level.
Kind: semantic. Confidence: medium.

---

## 7. Text

### TR773-TXT-001: Atlas of a sprite object

- **Observer:** a player.
- **Behavior:** a text component with object content can show a sprite of an atlas. 774 has the
  atlases `minecraft:items` and `minecraft:celestials`, and 773 does not.
- **Behavior:** an atlas `minecraft:items` becomes `minecraft:blocks`. The atlas of the blocks of
  773 has the same sources as the atlas of the items of 774. These are each texture of `item/` and
  the palettes of the armour trims. A sprite keeps its id, for example `minecraft:item/apple`.
- **Behavior:** an atlas `minecraft:celestials` does not change. 773 has no atlas of the sun and
  the moon, so the client of 773 has no such sprite.
- **Client:** the client of 773 accepts an atlas that it does not have. It shows the text and stays
  connected.
- **Behavior:** each other part of a text component has the same form in both versions.
- **Where:** the rule applies to each text component in a packet, an entity data value, an item
  component, a body and the data of a block entity.

Provenance: `black_box_confirmed` (client jars) for the atlases, `black_box_confirmed` (client
decode) for the client. `source_suggested` for what the screen shows. Reason: the sprite shows
only on the screen. Kind: wire. Confidence: medium.

### TR773-TXT-002: Hover of a text

- **Observer:** the client of 773 and a player.
- **Hover:** the forms of a hover are those of `translation-775.md`, TR775-SUB-015. They are the
  same in 774 and in 773. The down hop maps each hover by its field. It never maps a String of a
  text by its value.
  1. `id` of `show_item` maps by TR773-SUB-003. Thus `minecraft:iron_spear` becomes
     `minecraft:trident`.
  2. `components` of `show_item` is a patch in the persistent form. It changes by section 8, as the
     patch of an item stack. Each key of a static registry in it maps by section 3, at each depth.
     An example is the item of a stack in `minecraft:container` (`translation-nbt.md`,
     TRN-NBT-001).
  3. The persistent form of the animation of `minecraft:consumable` maps by TR773-ITEM-002, item
     "Persistent form".
  4. `id` of `show_entity` maps by TR773-SUB-002. Thus `minecraft:nautilus` becomes
     `minecraft:squid`. The UUID and the name of the entity do not change.
- **No removal for a key:** each source-only key of `minecraft:item` and of
  `minecraft:entity_type` has a substitute, so a source-only key never removes a hover. A component
  or a hover with no valid value goes away by `translation-nbt.md`, TRN-NBT-004.
- **Error:** the client of 773 does not decode a hover with a source-only key or a source-only
  component type. Then the text of the packet does not decode.
- **Count:** a substitute of `id` adds to no counter (TR777-GEN-004, step 5). A change of
  `components` adds to the same counter as the same change of a patch by section 8 (TR777-GEN-004,
  item "NBT form").
- **Where:** the rule applies to each text and each style of the places of `translation-775.md`,
  TR775-SUB-016, that 774 has. The items "Depth", "Dialog in a click event", "Style", "Chat",
  "Chat type" and "Signed parts" of TR775-SUB-015 apply also. In a body, the rule applies to each
  text, for example in a body of a dialog. In the data of a block entity, the rule applies to each
  text (TR773-CHK-001).
- **Text in a stack:** the rule applies also to each text in a component of an item stack in the
  network form, at each depth.
- **Result for a player:** the tooltip of the hover shows the substitute.
- **Experiment, lock injection:** the client of 1.21.10 answers the ping after a `show_entity`
  hover with `uuid` as a String in the hyphenated form. The form of `uuid` is that of
  `translation-772.md`, TR772-TXT-002, items "Form of `uuid`" and "772 form of `uuid`".
- **Experiment, value forms:** the client of 1.21.10 answers the pings after the hover with the
  String in mixed case and after the hover with the List of four Ints.

Provenance: `black_box_confirmed` (lock injection, value forms) for the forms of `uuid`.
`source_suggested` for the equal forms and for the error. `design` for the map by field
and the count. Reason: the field of a hover gives its registry, and a map by value changes the text
that a player reads. Kind: wire. Confidence: medium.

---

## 8. Items

### TR773-ITEM-001: Component types

- **Observer:** the client of 773.
- **Behavior:** the ids of the components map by a join by key.
- **Behavior:** the down hop removes each added entry and each removal entry of these source-only
  types from the patch of a stack: `minecraft:use_effects`, `minecraft:minimum_attack_charge`,
  `minecraft:damage_type`, `minecraft:attack_range`, `minecraft:piercing_weapon`,
  `minecraft:kinetic_weapon`, `minecraft:swing_animation` and `minecraft:zombie_nautilus/variant`.
- **Behavior:** each id of a static registry in a component maps by section 3.
- **Predicates:** `minecraft:can_place_on` and `minecraft:can_break` carry block predicates. Each
  block predicate has a map of partial component predicates. The keys of the map differ:
  - In 773, a key is the id of a data component predicate type. Its value follows.
  - In 774, a Boolean comes before each key. `true` means that the key is the id of a data
    component predicate type, as in 773. `false` means that the key is the id of a data component
    type, and the value is an empty compound. This entry is a check that the component has any
    value.
  - The 14 data component predicate types are equal in both versions. Each other part of a block
    predicate has the same form.
- **Exact component list:** the down hop removes each entry of a source-only type from the list of
  exact components of a block predicate, and it writes the new count. The other entries stay.
- **Down hop:** the down hop removes the Boolean `true` before each key. It removes each entry
  with the Boolean `false`. The other entries of the block predicate stay.
- **Witness:** a stone with `minecraft:can_break` and the predicate `minecraft:damage` with
  `durability` 1 gives, in the map of partial component predicates:
  - on 773, the count 1, the key 0 and the NBT value;
  - on 774, the count 1, the Boolean `true`, the key 0 and the NBT value.
  A check of any value of `minecraft:custom_name` gives on 774 the Boolean `false`, the key 6 and
  an empty compound. The command of 773 rejects such a check, because the key is not a data
  component predicate type.
- **Persistent form:** a map of partial component predicates is a compound in both versions. In
  774, a key that is a data component predicate type is a predicate. Each other key is a data
  component type, and the entry is a check of any value. 773 has only the first kind of key. The
  down hop removes each key of the second kind from the compound. This applies in a hover and in
  NBT.
- **Error:** a stack that the client cannot decode closes the client. 773 has no form for a check
  of any value.
- **Count:** these changes add to `degraded` (TR777-GEN-004, step 6, and item "Older hops").
  - Each removed added component of a source-only type adds 1.
  - A removed component type has the prefix `!`. When its type is source-only, it adds 1 only
    when the 774 item has a default of that type (TR777-GEN-004, item "Same meaning"). Each 774
    item has a default `minecraft:swing_animation` and a default `minecraft:use_effects`.
  - Each removed entry with the Boolean `false` adds 1 (TR777-GEN-004, item "Entries of a test").
    Each removed entry of an exact component list adds 1 in the same way.
    Each removed key of the persistent form adds 1 in the same way.
  - The removal of the Boolean `true` keeps the meaning and adds to no counter (step 7).

Provenance: `black_box_confirmed` (`registries.json`) for the types, `black_box_confirmed` (server
capture, actions) for the network forms of the predicates and for the two kinds of key of the
persistent form. The command reads the persistent form: 1.21.11 accepts a component type as a key,
and 1.21.10 rejects it. `design` for the removal. Kind: wire. Confidence:
high.

### TR773-ITEM-002: Animation of a use

- **Observer:** a player.
- **Behavior:** `minecraft:consumable` carries the animation of a use as an id. Id 5 is the same
  animation in both versions. Its name is `spear` in 773 and `trident` in 774.
- **Behavior:** 774 adds the id 11, `spear`. The down hop writes 5.
- **Witness:** the animation `spear` of a stack gives the id 5 on 773 and the id 11 on 774. The
  animation `trident` gives the id 5 on 774. The command of 773 rejects the name `trident`.
- **Persistent form:** the persistent form carries the animation as a name. The down hop writes
  the 773 name `spear` for the 774 names `trident` and `spear`. This applies in a hover and in
  NBT.
- **Count:** the id 11 and the name `spear` of 774 become the animation 5 of 773. This is a
  substitute and adds to no counter (TR777-GEN-004, step 5). The id 5 and the name `trident` keep
  the meaning (step 7).

Provenance: `black_box_confirmed` (server capture) for the ids and the names, `design` for the
map. Kind: wire. Confidence: high.

### TR773-ITEM-003: Patch against the defaults of 773

- **Observer:** the client of 773.
- **Client:** the client builds a stack from the patch and from the defaults of its own item. It
  drops each added entry that is equal to the default of the item. It drops each removal of a type
  that the item has no default for.
- **Item of the defaults:** the defaults are those of the 773 item of the stack. This is the item
  after the join by key and the substitute of TR773-SUB-003.
  `assets/mcrs/protocol_translation/773/item_defaults.json` gives the default components of each
  773 item, in the persistent form.
- **Down hop:** the down hop does not compare an entry with the default of the 773 item. It
  keeps each added entry and each removal that the other rules of this document keep. The client
  drops the entries that are equal to the default and the removals with no default.
- **Equal value:** the client compares the value of an entry with the default. The down hop has
  no part in this comparison.
- **Where:** the rule applies to the patch of each stack in the network form. This includes a
  nested stack and a stack in entity data. A stack in NBT, for example the item of a hover, does
  not change by this rule. The client drops the same entries there.
- **Result:** the stack of the client is the same with and without these entries.
- **Different defaults:** these defaults of a 774 item differ from the defaults of the 773 item
  with the same key. No other default of these items differs. This includes
  `minecraft:equippable`. A substitute of TR773-SUB-003 is another item with its own defaults, and
  the down hop compares with them.
  - In 774, each item has a default `minecraft:swing_animation` and a default
    `minecraft:use_effects`. 773 has no such types. TR773-ITEM-001 removes each entry of these
    types before this rule.
  - In 774, `minecraft:cod_bucket`, `minecraft:salmon_bucket`, `minecraft:pufferfish_bucket` and
    `minecraft:tropical_fish_bucket` have a default `minecraft:food`. In 773, they have none. A
    removal of food from such a stack is thus dropped.
- **A default that differs:** the down hop adds no entry for a default of 774 that differs from
  the default of 773. A fish bucket thus has no food in the client of 773.
- **Count:** an entry that the client drops has no effect on the stack of the client. The rule
  adds to no counter (TR777-GEN-004, step 7).
- **Experiment, item patch:** the client of 1.21.10 gets 1 stone with the added
  `minecraft:max_stack_size` 64 and the removed `minecraft:custom_name`. In its
  `set_creative_mode_slot` for the slot 36, the stack is 1 stone with no added component and no
  removed component. The client thus drops each entry that is equal to the default and each
  removal with no default.

Provenance: `black_box_confirmed` (`item_defaults.json` of both versions) for the defaults,
`black_box_confirmed` (item patch) for the client, `design` for the patch of the down hop and for
a default that differs. Reason: the client drops an entry that is equal to its default, so the
stack of the client is the same with and without the entry. A comparison in the hop changes no
result that an observer sees. Kind: wire. Confidence: high.

### TR773-ITEM-004: Lock of a container

- **Observer:** the client of 773.
- **Form:** the value of `minecraft:lock` is one network NBT with a Compound in both versions. The
  Compound is the persistent form of an item predicate. It has the optional keys `items`, `count`,
  `components` and `predicates`. The id of the component type maps by TR773-ITEM-001.
  - `items` is an item key, a list of item keys or an item tag.
  - `components` is a compound of exact components in the persistent form.
  - `predicates` is a compound of partial predicates in the persistent form.
- **Differences:** a lock of 774 can hold two values that 773 has no form for:
  - a key of `components` that is a source-only component type of TR773-ITEM-001;
  - a key of `predicates` that is a data component type. It is a check of any value
    (TR773-ITEM-001, item "Persistent form").
- **Down hop:** the hop keeps the Compound, and it applies these steps at each depth:
  1. It maps each key of a static registry by section 3. It finds a key by its field, never by the
     value of a String. Thus `minecraft:nautilus_spawn_egg` in `items` becomes
     `minecraft:squid_spawn_egg` by TR773-SUB-003. A tag name does not change.
  2. In `components`, it removes each key of a source-only component type. The value of each
     other key changes as the same value in a patch, by section 8. An example is the animation of
     TR773-ITEM-002, item "Persistent form".
  3. In `predicates`, it removes each key that is a data component type, by TR773-ITEM-001, item
     "Persistent form".
- **Client agreement:** the client of 773 decodes the Compound against its own registries. An
  item key or a component type that 773 does not have closes the session at the packet.
- **Tag name:** a tag name has the rule of `translation-772.md`, TR772-ITEM-005, item "Tag name".
  The down hop keeps each tag of `minecraft:item` of the server in the update tags packet, also a
  tag name that 773 does not have (TR773-CFG-008, item "Names of 774").
- **Valid lock:** after steps 1 to 3, each item predicate of 774 has a 773 form. The data
  component predicate types are equal in both versions. Each other source-only key has a
  substitute or a rule of section 3 (TR773-GEN-004, item "Complete tables").
- **Two keys with one substitute:** a list of item keys can hold two source-only keys with the same
  substitute, for example `minecraft:nautilus_spawn_egg` and `minecraft:zombie_nautilus_spawn_egg`.
  The down hop keeps each entry of the list, so the list then holds the same key two times. The
  client of 773 accepts such a list.
- **No 773 form:** a Compound that is not an item predicate of 774 has no 773 form. The down hop
  removes it by `translation-nbt.md`, TRN-NBT-004.
- **Other places:** the steps apply to each lock in a stack and in a test. The places are those of
  `translation-772.md`, TR772-ITEM-005, item "Lock in other places".
- **Holder of a removed entry:** steps 2 and 3 remove an entry, not the lock. The lock stays with
  its other keys. Unlike the hop of `translation-772.md`, a valid lock of this hop can lose an
  entry.
- **Count:**
  - A substitute adds to no counter (TR777-GEN-004, step 5).
  - Each key that step 2 removes adds 1 to `degraded`. It is an entry of a test (TR777-GEN-004,
    item "Entries of a test"). Step 3 counts by TR773-ITEM-001.
  - Each removed lock adds 1 to `degraded`. Its values add nothing more.
- **Up hop:** in a stack from the client, the hop maps each key of the Compound by a join by key,
  at each depth. Each key of 773 is also a key of 774. In `components`, the animation name `spear`
  of `minecraft:consumable` becomes `trident`, by TR773-ITEM-002. The other values do not change.
- **Hash:** a lock with a substitute or with a removed entry has another persistent form in the
  client. Its hash then differs from the hash of the server, with the result of TRC-CLM-005.
- **Experiment, lock capture:** the lock is the component id 76 in 1.21.11 and 69 in 1.21.10. In
  each version, it is one network NBT with the Compound of the item predicate. 1.21.11 gives the
  stone with `minecraft:use_effects` in `components` and the key `minecraft:custom_name` in
  `predicates`, and it writes both keys in the Compound.
- **Experiment, lock injection:** the client of 1.21.10 answers the ping after the lock with
  `minecraft:squid_spawn_egg`. It closes the session at the lock with
  `minecraft:nautilus_spawn_egg`, and at the lock with `minecraft:use_effects`. Each report of the
  close names the decode of `container_set_slot`.
- **Experiment, value forms:** the client of 1.21.10 answers the ping after the lock whose list
  holds `minecraft:squid_spawn_egg` two times.
- **Experiment, lock tag:** the client of 1.21.10 answers the ping after the lock with
  `#minecraft:planks`. It closes the session at the lock with `#mcrs:none`. The text names the
  decode of `container_set_slot`.

Provenance: `black_box_confirmed` (lock capture, lock injection, value forms, lock tag) for the forms and the client
agreement, `design` for the map and the removals. Reason: the client of 773 has no form for a key
that only 774 has. A removed entry of a test costs less than a closed session, and the server
checks each lock with its own stack. The removal at the direct holder keeps each other entry, as
in the hop of `translation-772.md`. Kind: wire. Confidence: high.

### TR773-ITEM-005: Components with no change

- **Observer:** the client of 773.
- **Behavior:** the values of these types have the same network form and the same persistent form
  in 773 and 774. The down hop and the up hop change only the id of the component type, by
  TR773-ITEM-001.
  - `minecraft:intangible_projectile`: an empty Compound.
  - `minecraft:map_decorations`: `type` of a decoration is a key of
    `minecraft:map_decoration_type`. This registry is equal in both versions.
  - `minecraft:debug_stick_state`: each key is a block key, and its value is a property name of
    that block. The blocks and their properties are equal in both versions (TR773-SUB-001). Thus
    `translation-nbt.md`, TRN-NBT-005, changes no entry in this hop.
  - `minecraft:recipes`: a List of recipe keys.
  - `minecraft:container_loot`: a Compound with the loot table key `loot_table` and the Long
    `seed`.
- **Keys of a data registry:** the client of 773 does not check a recipe key or a loot table key
  against a registry. A recipe or a loot table that only the server of 774 has thus needs no change.
- **Experiment, lock capture:** the values of the five types of the third stone have the same
  bytes in both versions. The ids of their types differ.
- **Experiment, lock injection:** the client of 1.21.10 answers the pings after the recipe key
  `mcrs:none` and the loot table key `mcrs:none`.

Provenance: `black_box_confirmed` (`registries.json` and `blocks.json` of both versions, lock
capture, lock injection). Kind: wire. Confidence: high.

### TR773-ITEM-006: Entity data and block entity data of an item

- **Observer:** the client of 773 and a player.
- **Form:** the value of `minecraft:block_entity_data` is the VarInt id of a block entity type and
  one network NBT with a Compound. The value of `minecraft:entity_data` is the VarInt id of an
  entity type and one such NBT. In NBT, each is a Compound with the type in the key `id`. Each form
  is equal in both versions.
- **Behavior:** the down hop maps the Compound as the NBT of the packet `block_entity_data`
  (TR773-CHK-001, item "Block entity data"). The rule applies in a patch, in an exact component
  list and in a compound `components` in NBT, at each depth.
- **Entity data:** the down hop maps the Compound of `minecraft:entity_data` in the same way. It does
  the same for the entity data of each occupant of `minecraft:bees`.
- **Map by value:** the hop finds each other key of the Compound by its value (`translation-nbt.md`,
  TRN-NBT-001, item "Map by value"). An example is an entity data with a passenger
  `minecraft:nautilus`. The passenger becomes `minecraft:squid`.
- **Type:** the block entity types are equal in both versions, so the type does not change. The type
  of `minecraft:entity_data` maps by TR773-SUB-002.
- **Reader:** the client of 773 reads one name of `minecraft:block_entity_data`. The tooltip of the items
  `minecraft:spawner` and `minecraft:trial_spawner` reads the entity type in
  `SpawnData.entity.id`.
  - When the client has the entity type, the tooltip shows the name of that type.
  - Otherwise, the tooltip shows the general text of a spawner with no entity type.
- **Result for a player:** the tooltip of a spawner item with `minecraft:nautilus` shows the name of
  the substitute of TR773-SUB-002, the squid. This is also the entity that the placed spawner shows.
  With no map, the tooltip shows the general text, and the session stays open.
- **Up hop:** the Compound keeps its keys, because each key of 773 is also a key of 774. A creative
  player who moves the item thus puts the substitute on the server. Each component compound in the
  Compound changes by the up hop of its component.
- **Count:** a substitute adds to no counter (TR777-GEN-004, step 5). A removal adds to the same
  counter as the same removal in the block entity data packet.
- **Hash:** a Compound with a change has another hash in the client, with the result of
  TRC-CLM-005.

Provenance: `black_box_confirmed` (`registries.json` of both versions) for the types and the
source-only entity types, `source_suggested` for the reader, because no run shows the tooltip,
`design` for the map. Reason: the item and the placed block then show the same entity. Kind:
semantic. Confidence: medium.

---

## 9. Command tree

### TR773-CMD-001: Argument types

- **Observer:** the client of 773.
- **Behavior:** the argument types and their properties are equal in both versions.
- **Resource argument:** the down hop changes each resource argument by its registry name, as
  `translation-777.md`, TR777-CMD-005, states. It applies the first case that matches.
  1. **Held:** the client of 773 holds the registry. The argument does not change.
  2. **In 773, not held:** the registry is a registry of 773. The registry name does not change.
     `minecraft:resource` becomes `minecraft:resource_key`. `minecraft:resource_or_tag` becomes
     `minecraft:resource_or_tag_key`. `minecraft:resource_selector` becomes
     `minecraft:resource_location` with no properties. `minecraft:resource_key` and
     `minecraft:resource_or_tag_key` do not change.
  3. **Absent:** the registry is not a registry of 773. The argument becomes
     `minecraft:resource_location` with no properties. An example is `minecraft:timeline`.
- **Data:** the down hop derives each case from data. The held registries are the static
  registries of `773/registries.json` and the synchronized registries of TR773-CFG-002. The
  registries of 773 are these and the data registries of the 773 version report. No list of names
  in this rule adds to these inputs.
- **Vanilla tree:** the resource arguments of the vanilla tree of an operator name the same
  registries in both versions. Thus case 3 applies to no argument of the vanilla tree. A plugin
  can add an argument for a registry of 774 only.
- **Count:** each case keeps the meaning of the tree for the client and adds to no counter
  (TR777-GEN-004, step 7).
- **Copy:** the queue copy applies this rule. The rule keeps no state of the session.

Provenance: `black_box_confirmed` (`registries.json`) for the types, `black_box_confirmed`
(command tree) for the vanilla tree, `design` for the cases. Reason: the client of 773 cannot
suggest entries of a registry that it does not hold. Kind: wire. Confidence: medium.

---

## 10. Serverbound

### TR773-SB-001: Player action

- **Observer:** a player.
- **Behavior:** 774 adds the action 7, stab. The actions 0 to 6 are equal in both versions. The
  client of 773 never sends the action 7.
- **Witness:** the server of 773 closes the session when it gets the action 7. The server of 774
  ignores the action 7 when the item in the main hand is an iron sword.
- **Result:** a player of 773 cannot stab with a spear into the air.

Provenance: `black_box_confirmed` (stab form, actions). Kind: wire. Confidence: high.

### TR773-SB-002: Item stacks from the client

- **Observer:** a player in creative mode.
- **Behavior:** the up hop maps each item, each component type and each id of an item stack by a
  join by key. Each key of 773 in these registries is also a key of 774.
- **Substitutes:** a substitute stays the 773 item. For example, a trident that substitutes a
  spear comes back as a trident.
- **Animation:** the animation id 5 of `minecraft:consumable` stays 5.
- **Lock:** the keys of `minecraft:lock` change by TR773-ITEM-004, item "Up hop".
- **Predicates:** in `minecraft:can_place_on` and `minecraft:can_break`, the up hop writes the
  Boolean `true` before each key of a map of partial component predicates (TR773-ITEM-001).
- **Count:** these changes remove no value, so they add to no counter (TR777-GEN-004, step 7). The
  removal of a value in NBT that is not valid adds 1 to `pruned` (`translation-nbt.md`, TRN-NBT-004).
- **Error:** a stack that does not decode closes the session as a protocol close
  (TR773-GEN-004).

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `design` for the map. Kind:
wire. Confidence: medium.

### TR773-SB-003: Hashed stacks of a container click

- **Observer:** a player.
- **Behavior:** the up hop changes each claim as `translation-claims.md`, TRC-CLM-002 to
  TRC-CLM-004, states. It maps the item id and the id of each component type by a join by key. It
  keeps each hash value and the count.
- **Different persistent forms of this hop:**
  - `minecraft:consumable` with the animation id 5: 773 writes the name `spear`, and 774 writes
    `trident`. With the animation id 11, 774 writes `spear`. The down hop writes 5 for the id 11
    (TR773-ITEM-002), so the name `spear` has the same meaning on the client in both versions.
    The type is safe (TRC-HOP-001).
  - The source-only types of TR773-ITEM-001 have no 773 form.
  - `minecraft:lock` with a substitute or with a removed entry (TR773-ITEM-004). The type is safe.
  - `minecraft:block_entity_data`, `minecraft:entity_data` and `minecraft:bees` with a substitute or
    with a removed value (TR773-ITEM-006). These types are safe.
  - `minecraft:can_place_on` and `minecraft:can_break` with a check of any value: the down hop
    removes the check (TR773-ITEM-001). The persistent form of the result is that of the 774 value
    with no such check. Each other value has the same persistent form in both versions. The type
    is safe.
- **Different defaults of this hop:** TR773-ITEM-003. A hash that differs follows TRC-CLM-005.
- **Never-matching claim:** the up hop sends it only when it cannot map an id of the claim
  (TRC-CLM-003, TRC-CLM-004).
- **Count:** each never-matching claim adds 1 to `resynced` only (TR777-GEN-004, step 2). Each
  other change adds to no counter.

Provenance: `design`. Reason: an owner decision makes an untranslatable claim a never-matching
claim. Kind: semantic. Confidence: medium.

### TR773-SB-004: Attack with a spear

- **Observer:** a player and the target of an attack.
- **Behavior:** the up hop sends each `interact` of the type attack with no change. It adds no
  packet.
- **Source behavior:** the server of 774 accepts an attack by `interact` when the item in the main
  hand is a spear. The target takes the damage of the spear, with the damage type
  `minecraft:spear`.
- **Witness:** an attack with an iron spear hits an iron golem whose centre is 1.1 blocks or 2.7
  blocks from the player. A stab of 774 after the attack also hits the golem.
- **Result:** a player of 773 attacks with a spear when the cursor is on an entity. The attack hits
  only the entity under the cursor.

Provenance: `black_box_confirmed` (actions). Kind: semantic. Confidence: high.

---

## 11. Degradations

Each row is a result that a player of 773 sees, and the rule that states it.

| Result | Rule |
|--------|------|
| a fixed-time dimension that is not of the nether shows the sky of noon | TR773-CFG-004 |
| a biome shows one fog, sky, particle, sound and music for all times and positions | TR773-CFG-005 |
| the client selects the creative and the underwater music by its own rules | TR773-CFG-005 |
| some effects of an enchantment are not predicted | TR773-CFG-006 |
| a camel husk looks like a camel, and a parched like a skeleton | TR773-SUB-002 |
| a nautilus and a zombie nautilus look like a squid | TR773-SUB-002 |
| a spear looks like a trident | TR773-SUB-003 |
| nautilus armour looks like horse armour | TR773-SUB-003 |
| the tooltip of a spawner item with a new entity type names the substitute entity | TR773-ITEM-006 |
| a creative player who moves a spawner item with a new entity type puts the substitute on the server | TR773-ITEM-006 |
| a creative player who moves an item with stacks in its block entity data removes the component types that only 774 has from these stacks | TR773-ITEM-001, TR773-ITEM-006 |
| some new sounds do not play | TR773-SUB-004 |
| breath of the nautilus shows as water breathing | TR773-SUB-005 |
| the distance on a nautilus is not in the statistics | TR773-SUB-006 |
| the screen of a nautilus does not open | TR773-PLAY-002 |
| a spear cannot stab into the air | TR773-SB-001 |
| an attack with a spear hits only the entity under the cursor | TR773-SB-004 |
| the client gets no event of a kinetic hit | TR773-PLAY-004 |
| a block predicate of a stack loses a check of any value of a component | TR773-ITEM-001 |
| a container lock in the stack of the client loses a test of a component type that only 774 has | TR773-ITEM-004 |
| a statistic of a new block, item or entity type is not in the statistics | TR773-SUB-006 |
| a sprite of the celestial atlas is missing | TR773-TXT-001 |
| a dimension type of a data pack can show other gameplay values for beds, respawn anchors and raids | TR773-CFG-004 |
| a biome of a level whose dimension type is not the dimension type of the biome shows the fog, sky and music of the wrong type | TR773-CFG-005 |
| a wolf or a bee that the server does not tick shows its anger after the end, until the next `set_time` or the next anger value of the server; a vanilla server of 774 ends it at most 20 ticks late | TR773-EMU-001 |

---

## 12. Intentional deviations

None.

## 13. Unresolved

- **TQ-05: Ride on a substitute of a nautilus** (TR773-SUB-002). TR773-SUB-002 gives the squid
  as the substitute of the nautilus and of the zombie nautilus. It is not known whether a player of
  773 can ride and steer such a squid with no setback. No experiment with the vanilla servers
  decides this item. The client of 773 sees the squid only through a hop that changes the entity
  type.
