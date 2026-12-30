# Translation between 1.21.6 and 1.21.5: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states what a 1.21.5 client sees when it plays through the hop between 1.21.6 and
1.21.5. The hop translates each packet between the two versions. The 1.21.5 client has protocol
version 770. Only the release 1.21.5 has this protocol version. The 1.21.6 form has protocol
version 771, and only the release 1.21.6 has it.

This document has the same layout as `translation-772.md`. It uses the terms and the rules of
`translation-777.md`, `translation-775.md` and `translation-772.md` by reference. It states only
what the 1.21.5 client, a player or a user of the library can see.

## 0. Conventions

### 0.1 Terms

- The terms of `translation-777.md`, section 0.1, apply, with these changes.
- **Source version**: 1.21.6, protocol 771. Each packet comes to the down hop in the 771 form. It
  comes from a server of 1.21.6, or it is the output of the down hop of `translation-771.md`.
- **Target version**: 1.21.5, protocol 770. The client reads and writes each packet in the form of
  this version.
- **Translated session**: a session of a client of the target version through this hop.
- **Up hop**: the change of a serverbound packet from the 770 form to the 771 form.
- **Compat table**: the files of `assets/mcrs/protocol_translation/771/` and
  `assets/mcrs/protocol_translation/770/`.
- **Direct form**: the form of a sound event holder that names the sound by its key. In a packet,
  the holder is a VarInt `0`, a String key and a Boolean. When the Boolean is `true`, a Float with
  the fixed range follows. In NBT, it is a compound with the String `sound_id`.
- **Registered form**: the form of a holder with a registry id. In a packet, it is the VarInt
  `id + 1`. In NBT, it is a String key.
- **Harness**: one of the 16 items `minecraft:<c>_harness`, for each dye colour `<c>`.
- **Ghastling**: a `minecraft:happy_ghast` that is a baby.
- **Dialog**: as `dialog.md` defines it. Only the source version has dialogs.
- **Hashed stack**, **claim**, **never-matching claim**, **unsafe type** and **false match**: as
  `translation-claims.md`, section 0.1, defines them.
- **Queue copy**, **writer copy** and **reader copy**: as TR772-GEN-004 defines them.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". A rule with the label `design` states a translation choice.
The reference has no translation, so such a rule is never a deviation.

A rule with the label `black_box_confirmed` cites a file of `assets/mcrs/protocol_translation/` or
an experiment of section 0.3. The label `documentation` cites the public documentation of the
Java edition protocol for the versions 770 and 772. No rule of this document takes a behaviour
from the reference code. Section 13 lists each question that no experiment answers yet.

### 0.3 Artefacts cited

- `assets/mcrs/protocol_translation/770/`: the version report of 1.21.5. `schema.json` gives
  protocol 770, the release 1.21.5 and data version 4325.
- `assets/mcrs/protocol_translation/771/`: the version report of 1.21.6, with data version 4435.
- In each folder, `packets.json` gives the packet tables, `registries.json` the static
  registries, `blocks.json` the block states and `item_defaults.json` the default components of
  each item.

The experiments below run each release with the tools of `README.md`, section "Experiments". The
scripts and the inputs are in `tools/vanilla-server/experiments/translation-770/` and in the
folders of the other hops. `translation-770/README.md` gives the files and the environment of each
run. A rule cites an experiment by its name.

- **Server capture:** a bot joins the server of each release and stays. The console runs the same
  commands. Decode each capture and compare the bodies of each packet name.
- **Packet sweeps:** run the sweeps of `translation-772/` for each release. For each packet name,
  compare the set of body lengths of the two releases with `lengths.py`. A random value, a count or
  a time can also change a length, so check each difference.
- **Summon sweep:** summon each entity type and set its entity data. Compare the entity data of
  each type, index by index, with `ents.py`.
- **Tag capture:** compare `update_tags` of the two server captures with `tags.py`, by keys.
- **Component sweep:** give one stack for each component type and for the special values of a
  component. Compare the `container_set_slot` bodies of the two releases in their order.
- **New features:** run `commands-new-771.txt` for 1.21.6. The console gives and equips each new
  item, summons a happy ghast and a ghastling, and places a dried ghast. It gives stacks with each
  form of the changed components, and it sends dialogs, waypoints and texts with the new click
  events.
- **Command tree:** decode `commands` of the two server captures. Compare the nodes by their path.
- **Client join, 770 form:** the client of 1.21.5 joins its own server through an injector. The
  frames of `inject-kept.txt` hold the 770 forms that the down hop writes. A `ping` follows each
  frame. The client passes when it answers the `ping` with `pong` and stays.
- **Client injection, source form:** as the run above, with one frame in the 771 form for each
  run. The files are `inject-click-custom.txt`, `inject-click-dialog.txt`, `inject-source-ui.txt`,
  `inject-hover-item.txt` and `inject-hover-attribute.txt`. Read whether the client closes the
  session, and the packet that its report names.
- **Server load of texts:** run `run.sh` for 1.21.5 and for 1.21.6. The console sets each block of
  the table of TR770-TXT-001, and summons a pig and a text display. It does this three times for
  each text field, with a click event `custom`, `show_dialog` and, as the control, `open_url`. Read
  the data of each block and of each entity with `data get`, and read the log. The experiment makes
  no stack in a brushable block or a vault, and no spawner. A campfire cooks its items at once, so
  it gives no result.
- **Client disconnect:** the injector sends a `disconnect` of CONFIGURATION with a literal text to
  the client of 1.21.5 (`inject-disconnect.txt`).
- **Client packets:** the client of 1.21.5 decodes the frames of `translation-772/inject-t.txt`.
  A `ping` follows each frame.
- **Client sneak:** the client of 1.21.5 holds and releases the sneak key, and then the sprint
  key. Read `player_input` and `player_command` in the log of the injector.
- **Block facts:** run the golden `block_facts` of `tools/vanilla-oracle/older-release/run.sh` for
  26.1.2, with `block-facts-770.txt`. It gives the hardness, the collision box and the outline box
  of each state. No tool gives these facts for 1.21.5 and 1.21.6.
- **Client files:** the texts of `en_us.json`, the sound events of `sounds.json` and the asset
  index of the 1.21.5 client.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TR770-GEN` | the general rules of the hop |
| `TR770-LOG` | the LOGIN state |
| `TR770-CFG` | the CONFIGURATION state: registries, known packs, tags |
| `TR770-DLG` | dialogs |
| `TR770-SUB` | the substitutes of source-only keys |
| `TR770-CHK` | the chunk data |
| `TR770-PLAY` | the PLAY packets, clientbound |
| `TR770-ENT` | entity types and entity data |
| `TR770-TXT` | texts |
| `TR770-ITEM` | item components |
| `TR770-CMD` | the command tree |
| `TR770-SB` | the serverbound packets |

### 0.5 Scope

In scope: the packets of the LOGIN state and each packet of the CONFIGURATION and PLAY states in
both directions in a translated session.

Out of scope: the handshake, the version check and the rest of LOGIN (`login.md`), and the frame
format (`compression.md`). The hops above 1.21.6 and a server of 1.21.5 with a client of 1.21.6
are also out of scope.

---

## 1. General rules

### TR770-GEN-001: Packet ids

- **Observer:** the 1.21.5 client.
- **Behavior:** the down hop and the up hop find each packet by its name. TR777-GEN-001 states
  this, with 771 and 770 in place of 778 and 777.
- **Changes of the tables:** 771 adds these packets. No packet exists only in 770.

| State | Direction | Packet | Id in 771 | Rule |
|-------|-----------|--------|-----------|------|
| CONFIGURATION | clientbound | `clear_dialog` | `0x11` | TR770-DLG-001 |
| CONFIGURATION | clientbound | `show_dialog` | `0x12` | TR770-DLG-001 |
| CONFIGURATION | serverbound | `custom_click_action` | `0x08` | TR770-SB-006 |
| PLAY | clientbound | `waypoint` | `0x83` | TR770-PLAY-002 |
| PLAY | clientbound | `clear_dialog` | `0x84` | TR770-DLG-002 |
| PLAY | clientbound | `show_dialog` | `0x85` | TR770-DLG-002 |
| PLAY | serverbound | `change_game_mode` | `0x04` | TR770-SB-006 |
| PLAY | serverbound | `custom_click_action` | `0x41` | TR770-SB-006 |

- **Shift:** each serverbound PLAY packet after `change_difficulty` has an id that is 1 more in
  771 than in 770. Each other packet has the same id in both versions.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/771/packets.json`,
`assets/mcrs/protocol_translation/770/packets.json`). Kind: wire. Confidence: high.

### TR770-GEN-002: Ids of registry entries

- **Observer:** the 1.21.5 client.
- **Behavior:** each field with the numeric id of an entry of a static registry maps the id by a
  join by key (TR777-GEN-002). A source-only key maps by the rule in the table.
- **Behavior:** an entry of a synchronized registry keeps its id (TR770-CFG-002).
- **Registries that differ and are on the wire:**

| Registry | Count, 770 to 771 | Source-only keys | Shifted keys | Rule |
|----------|-------------------|------------------|--------------|------|
| `minecraft:item` | 1396 to 1415 | 19 | 777 | TR770-SUB-002 |
| `minecraft:block` | 1104 to 1105 | `minecraft:dried_ghast` | 389 | TR770-SUB-001 |
| `minecraft:entity_type` | 150 to 151 | `minecraft:happy_ghast` | 94 | TR770-SUB-003 |
| `minecraft:sound_event` | 1702 to 1727 | 29 | 1246 | TR770-SUB-004 |
| `minecraft:attribute` | 32 to 35 | `minecraft:camera_distance`, `minecraft:waypoint_transmit_range`, `minecraft:waypoint_receive_range` | 24 | TR770-SUB-006 |
| `minecraft:custom_stat` | 75 to 76 | `minecraft:happy_ghast_one_cm` | 58 | TR770-SUB-007 |
| `minecraft:command_argument_type` | 55 to 57 | `minecraft:hex_color`, `minecraft:dialog` | 38 | TR770-CMD-001 |

- **Only in tags:** `minecraft:point_of_interest_type` has one source-only key,
  `minecraft:test_instance`. Its ids are only in `update_tags` (TR770-CFG-004).
- **Not on the wire:** `minecraft:block_type`, `minecraft:sensor_type` and
  `minecraft:trigger_type` differ, and no packet has an id of them. 770 does not have
  `minecraft:dialog_action_type`, `minecraft:dialog_body_type`, `minecraft:dialog_type` and
  `minecraft:input_control_type`. Only dialogs use them.
- **Target-only keys:** only `minecraft:sound_event` has keys of 770 that 771 does not have:
  `minecraft:block.sand.wind`, `minecraft:entity.leash_knot.break`,
  `minecraft:entity.leash_knot.place` and `minecraft:entity.puffer_fish.ambient`. The up hop maps
  them by TR770-SUB-004.
- **Equal registries:** each other static registry has the same keys in the same order. This
  includes `minecraft:data_component_type`, `minecraft:particle_type`,
  `minecraft:block_entity_type`, `minecraft:menu`, `minecraft:mob_effect`, `minecraft:potion`,
  `minecraft:stat_type`, `minecraft:slot_display`, `minecraft:recipe_display` and
  `minecraft:recipe_book_category`.
- **Postcondition:** the down hop never sends an id that 770 does not have.

Provenance: `black_box_confirmed` (`registries.json` of both folders) for the key sets, the
counts and the order, `design` for the map. Kind: wire. Confidence: high.

### TR770-GEN-003: A rule for each packet

- **Observer:** a user of the library.
- **Behavior:** each clientbound packet of 771 has one of four rules for 770: the same body, a
  changed body, an emulation or a counted degradation. TR770-PLAY-001 lists the packets with the
  same body.
- **Behavior:** the hop never drops a packet with no count. The exceptions are the packets of
  TR777-GEN-004, step 1, whose result the server makes itself. TR770-SB-002 names the one case.
- **Copies:** the items "Copies", "Facts", "Each hop" and "Direction of an output" of
  TR772-GEN-004 apply.
- **Packets of the writer copy:** the rules of this document need `add_entity`,
  `remove_entities`, `set_entity_data` and `update_attributes` of PLAY in the writer copy. A hop
  above can add a packet for its own rules.
- **Other records:** the writer copy reads three facts from the other packets: a `login`, a
  `respawn` to another level, and the change to CONFIGURATION (TR770-ENT-005).
- **State of the hop:** the writer copy keeps the values of TR770-ENT-005. The queue copy and the
  reader copy keep no value.
- **Clock:** no rule of this hop needs a clock.
- **Counted cases:** each row is a case of this document, with its counter and its unit. The
  counters are those of `translation-777.md`, TR777-GEN-004.

| Rule | Case | Counter | Unit |
|------|------|---------|------|
| TR770-CFG-002 | the registry data of `minecraft:dialog` | `pruned` | each packet |
| TR770-CFG-004 | the tags of `minecraft:dialog` | `pruned` | each registry |
| TR770-CFG-004 | a tag entry with a source-only key | `pruned` | each entry |
| TR770-DLG-001 | `show_dialog` and `clear_dialog` of CONFIGURATION | `dropped` | each packet |
| TR770-DLG-002 | `show_dialog` and `clear_dialog` of PLAY | `dropped` | each packet |
| TR770-PLAY-002 | `waypoint` | `dropped` | each packet |
| TR770-SUB-006 | an entry of `update_attributes` for a source-only attribute | `degraded` | each entry, with its modifiers |
| TR770-SUB-006 | `update_attributes` with no entry that stays | `dropped` | each packet; its entries add nothing |
| TR770-SUB-006 | a modifier of a source-only attribute in `minecraft:attribute_modifiers` | `degraded` | each modifier |
| TR770-CFG-003 | an effect of an enchantment that names a source-only attribute | `degraded` | each effect |
| TR770-SUB-007 | the entry `minecraft:happy_ghast_one_cm` of `award_stats` | `degraded` | each entry |
| TR770-SUB-004 | a sound with no substitute in `sound`, `sound_entity` or `explode`, when the direct form replaces its id | `degraded` | each sound |
| TR770-ENT-003 | `set_entity_data` of a happy ghast with no index that stays, when the hop sends no packet for it | `dropped` | each packet |
| TR770-ENT-005 | `add_entity` over the limit of kept ids | `dropped` and `entity_cap_reached` | each packet |
| TR770-TXT-001 | a click event `show_dialog` or `custom` | `degraded` | each click event |
| TR770-TXT-002; `translation-nbt.md`, TRN-NBT-004 | a component in NBT, or a hover, with no 770 form | `degraded` | each removed key, or each removed hover |
| TR770-ITEM-002 | the display `hidden` or `override` of a modifier that stays | `degraded` | each modifier |
| `translation-nbt.md`, TRN-NBT-005 | an entry of `minecraft:debug_stick_state` with a source-only block key | `degraded` | each entry |
| TR770-SB-005 | a known pack in the answer of the client | `pruned` | each pack |
| `translation-claims.md`, TRC-CLM-004 | a never-matching claim that the up hop makes | `resynced` | each claim |

- **Emulation:** the scale of a ghastling (TR770-ENT-004) adds to no counter. It is an added
  packet, and no packet of the source goes away for it.
- **No count:** each other change of this hop adds to none of `dropped`, `degraded` and `pruned`.
  Examples are each substitute of section 4 and the entity data that only a happy ghast has
  (TR777-GEN-004, step 5).
- **Untranslatable value:** a value that no rule can map closes the session as an internal close
  (`login.md`, LOGIN-OTH-005).
- **Malformed wire:** a serverbound packet that does not decode in the 770 form closes the session
  as a protocol close (`nbt-quota.md`, NBQ-REF-002).
- **Complete tables:** each source-only key of the registries of TR770-GEN-002 has a rule. A new
  version report with a source-only key that has no rule is an error before the translation
  starts.

Provenance: `design`. Reason: an owner decision forbids a silent drop. The counters follow
TR777-GEN-004. The entity rules need the order of the wire, so their state is in the writer copy.
Kind: semantic. Confidence: medium.

### TR770-GEN-004: Limits of the output

- **Observer:** the 1.21.5 client and a user of the library.
- **Count of packets:** each rule gives at most one 770 packet for one 771 packet. TR770-ENT-004
  is the exception: it gives at most two.
- **Size of a packet:** each 770 packet of the down hop obeys the frame limits of
  `compression.md`, FRAME-003. A packet that does not fit is an untranslatable value.
- **Depth:** the down hop reads a nested value to a depth of at most 512. A deeper value is an
  untranslatable value.
- **Up hop:** one 770 packet gives at most one 771 packet.

Provenance: `design`. Reason: a bound on each hop keeps the cost of a chain known for each input
packet. Kind: semantic. Confidence: medium.

### TR770-GEN-005: Signed chat

- **Observer:** the 1.21.5 client, the 1.21.6 server and a player.
- **Behavior:** as TR775-GEN-005. Each hop sends each signed packet on with the same bytes in each
  signed part. It never drops a signed packet.
- **Same form:** the chat packets and the chat session packets have the same layout in both
  versions. A chat type by registry id keeps its id (TR770-CFG-002).
- **Texts:** TR770-TXT-001 and TR770-TXT-002 can change the unsigned content, the names and the
  styles of an inline chat type. These parts are outside the signature.

Provenance: `design`. Reason: the reason of TR775-GEN-005 applies. Kind: semantic. Confidence:
medium.

### TR770-GEN-006: Releases of the two versions

- **Observer:** a user of the library.
- **Behavior:** the hop has one form for the target version. Only 1.21.5 has the protocol version
  770, and only 1.21.6 has the protocol version 771. The hop needs no value of the release.

Provenance: `black_box_confirmed` (`schema.json` of both folders). Kind: wire. Confidence: high.

---

## A. LOGIN

### TR770-LOG-001: Login packets

- **Observer:** the 1.21.5 client.
- **Behavior:** the LOGIN packets of the two versions have the same names, ids and layouts, and the
  hop changes none.
- **Text of a disconnect:** `login_disconnect` holds the JSON form of a text. A click event of
  TR770-TXT-001 and a hover of TR770-TXT-002 change in this form as in the NBT form.
- **Experiment, server capture:** `login_finished`, `hello` of the client and `login_acknowledged`
  have the same body length in both versions.

Provenance: `black_box_confirmed` (server capture, `packets.json` of both folders) for the three
packets and the tables, `documentation` for the other layouts, `design` for the text. Kind: wire.
Confidence: medium.

---

## 2. Configuration

### TR770-CFG-001: Known packs

- **Observer:** the 1.21.5 client.
- **Behavior:** as TR777-CFG-001, with 771 and 770 in place of 778 and 777. The version of the
  core pack is the name of the release, `1.21.5` or `1.21.6`. TR770-SB-005 states the answer.
- **Experiment, server capture:** the server of each release offers the core pack with the name of
  its release.

Provenance: `black_box_confirmed` (server capture) for the pack version, `design` for the rest. Kind:
wire. Confidence: high.

### TR770-CFG-002: Synchronized registries

- **Observer:** the 1.21.5 client.
- **Behavior:** the down hop does not send the registry data of `minecraft:dialog`. 770 has no
  such registry. The packet adds 1 to `pruned`.
- **Behavior:** the down hop sends each other registry data packet, with each entry in its order.
  Thus each entry of a synchronized registry keeps its id in each packet and in each tag.
- **Set of 770:** the 1.21.5 server sends these 20 registries, in this order:
  `minecraft:worldgen/biome`, `minecraft:chat_type`, `minecraft:trim_pattern`,
  `minecraft:trim_material`, `minecraft:wolf_variant`, `minecraft:wolf_sound_variant`,
  `minecraft:pig_variant`, `minecraft:frog_variant`, `minecraft:cat_variant`,
  `minecraft:cow_variant`, `minecraft:chicken_variant`, `minecraft:painting_variant`,
  `minecraft:dimension_type`, `minecraft:damage_type`, `minecraft:banner_pattern`,
  `minecraft:enchantment`, `minecraft:jukebox_song`, `minecraft:instrument`,
  `minecraft:test_environment` and `minecraft:test_instance`.
- **Set of 771:** the same 20 registries in the same order, and then `minecraft:dialog`.
- **New entry:** `minecraft:jukebox_song` has 19 entries in 770 and 20 in 771. The new entry is
  `minecraft:tears`, with the id 17. It stays in the registry.
- **Other keys:** a key of a data pack or of a hop above stays also.
- **Experiment, server capture:** the two captures have these registries, this order and these
  entries.

Provenance: `black_box_confirmed` (server capture) for the sets and the order, `design` for the
removal and the new entry. Reason: the client of 770 cannot hold a registry that it does not know.
A kept entry keeps the ids after it. Kind: wire. Confidence: high.

### TR770-CFG-003: Changes of a body

- **Observer:** the 1.21.5 client.
- **Songs:** in a body of `minecraft:jukebox_song`, the field `sound_event` is a reference by key
  or a direct form. The down hop maps the sound by TR770-SUB-004. Thus `minecraft:tears` has the
  direct form of `minecraft:music_disc.tears`. The length, the comparator output and the
  description stay.
- **Dimension types:** 771 adds the optional Int `cloud_height`. The down hop does not remove it.
  The 1.21.5 client ignores an unknown key of a dimension type and draws the clouds at its own
  height.
- **Enchantments:** in a body of `minecraft:enchantment`, an effect that names a source-only
  attribute of TR770-SUB-006 goes away. In a list of effects, only that element goes away. Each
  removed effect adds 1 to `degraded`.
- **Texts:** each text of a body maps by TR770-TXT-001 and TR770-TXT-002. An example is the
  description of a song.
- **References by key:** each other reference to a source-only key maps by TR770-CFG-005.
- **Other bodies:** each other field and each other body stays the same.
- **Experiment, server capture:** the bodies of the entries of both versions are equal, except
  `cloud_height` 192 of `minecraft:overworld` and `minecraft:overworld_caves`.
- **Experiment, client join, 770 form:** the 1.21.5 client joins with a dimension type that has
  `cloud_height`. It joins also with a song in the direct form of a sound that it does not have.

Provenance: `black_box_confirmed` (server capture, client join, 770 form), `design` for the
direct form. Reason: a reference by key to an unknown sound stops the decode of the registry, and
the direct form does not. Kind: wire. Confidence: high.

### TR770-CFG-004: Tags

- **Observer:** the 1.21.5 client.
- **Behavior:** as TR777-CFG-005, with 771 and 770 in place of 778 and 777. Each tag keeps its
  name. The entries of a static registry map by a join by key. The down hop removes an entry with
  a source-only key, and it does not put the substitute in the tag.
- **Removed registry:** the down hop removes the tags of `minecraft:dialog`. In the vanilla data,
  these are `minecraft:pause_screen_additions` and `minecraft:quick_actions`.
- **Source-only registry of 770:** the hop removes the tags of a static registry that 770 does not
  have in the same way. The vanilla server has no such tags.
- **Tag that only 770 has:** the block tag `minecraft:plays_ambient_desert_block_sounds`. The down
  hop adds it with the entries of `minecraft:triggers_ambient_desert_dry_vegetation_block_sounds`
  of 771, when the packet has that tag. The client of 770 uses the tag for the ambient sounds of a
  desert.
- **Tags that only 771 has:** these tags keep their name. The client of 770 does not use them.
- **Both states:** the rule applies to `update_tags` of CONFIGURATION and of PLAY.
- **Experiment, tag capture:** 770 has 556 tags and 771 has 566. The entries of the two desert tags
  above are equal: 17 terracotta blocks, `minecraft:sand` and `minecraft:red_sand`. Of the tags of
  both versions, the only differences are:
  - `minecraft:happy_ghast` in the entity type tags `minecraft:fall_damage_immune` and
    `minecraft:dismounts_underwater`;
  - `minecraft:carrot` in the item tag `minecraft:horse_food`.

Provenance: `black_box_confirmed` (tag capture) for the tags, `design` for the contents. Reason:
the client predicts with the tags of its blocks, so a substitute must not change them. Kind: wire.
Confidence: high.

### TR770-CFG-005: References by key in NBT

- **Observer:** the 1.21.5 client.
- **Scope:** each body of TR770-CFG-003 and the NBT of each block entity (TR770-CHK-003). These
  values name an entry by a String key.
- **Mapped set:** the source-only keys of `minecraft:item`, `minecraft:block`,
  `minecraft:entity_type` and `minecraft:sound_event`.
- **Behavior:** a String value that is a key of the mapped set maps to its substitute
  (section 4). This applies to a String in a compound and to a String element of a list.
  `minecraft:dried_ghast` is a block and an item, and both map to `minecraft:sniffer_egg`.
- **Key with no namespace:** `translation-nbt.md`, TRN-NBT-007, gives the places where such a String
  is a reference.
- **Sound with no substitute:** the String becomes the compound of the direct form. An example is
  the field `sound_event` of a song (TR770-CFG-003).
- **Shapes first:** as TR777-CFG-006, item "Shapes first". The values of `translation-nbt.md`,
  TRN-NBT-002, never change. A text maps by section 7, and a compound
  `components` maps by TR770-ITEM-006.
- **Not mapped:** the down hop never maps by value a key of a registry out of the mapped set.
- **Entity data in an item:** the String `id` in `minecraft:entity_data` and
  `minecraft:block_entity_data` of an item stack stays (TR770-ITEM-004).

Provenance: `design`. Reason: the map gives a decorated pot, a vault and a spawner a key that the
client can show. Kind: wire. Confidence: medium.

---

## 3. Dialogs

### TR770-DLG-001: Dialog in CONFIGURATION

- **Observer:** a player.
- **Source behavior:** a server can send `show_dialog` in CONFIGURATION and wait for a
  `custom_click_action` of the client. The down hop of `translation-772.md`, TR772-EMU-001, does
  this for the code of conduct.
- **Waiting dialog:** a dialog of `show_dialog` is a waiting dialog when it can send a
  `custom_click_action`. It has at any depth of its NBT one of these values:
  - a String `type` with the value `minecraft:custom` or `minecraft:dynamic/custom`;
  - a String `action` with the value `custom`.

  A String `type` with no namespace has the namespace `minecraft`.
- **Behavior, waiting dialog:** the down hop does not send the dialog. It sends one `disconnect` of
  CONFIGURATION with a literal text in its place. The client then closes the connection.
- **After the `disconnect`:** the hop does not close the session, and it keeps no state for this
  case. Later packets of the server can follow the `disconnect`. They have no effect on a client
  that left.
- **Text for the code of conduct:** the text is
  `This server has rules that your version cannot show. Join with version 1.21.6 or later.` The
  hop uses this text when the NBT has a String `id` with the value `mcrs:code_of_conduct/accept`.
- **Text for each other waiting dialog:** the text is
  `This server asks a question that your version cannot show. Join with version 1.21.6 or later.`
- **Version in the text:** the text does not name the version of the client. A client of an older
  release also gets this text, through the hops below.
- **Behavior, other dialog:** the down hop does not send the dialog, and the session continues.
- **Behavior, clear:** the down hop does not send `clear_dialog`.
- **Count:** each `show_dialog` and each `clear_dialog` adds 1 to `dropped`.
- **Never accepted:** the hop never accepts the rules of a server for the player.
- **Copy:** the queue copy applies this rule.
- **Experiment, client disconnect:** the 1.21.5 client leaves CONFIGURATION at the `disconnect`
  and shows the text.

Provenance: `design` for the behavior of the hop, `black_box_confirmed` (client disconnect) for the
result. Reason: 770 has no
packet that shows a question and gives an answer. With no answer, the server waits and the player
sees an endless join. An automatic accept tells the server that a player accepted rules that the
player never saw. Kind: semantic. Confidence: medium.

### TR770-DLG-002: Dialog in PLAY

- **Observer:** a player.
- **Source form:** `show_dialog` of PLAY has a dialog holder: the VarInt `id + 1` of an entry of
  `minecraft:dialog`, or the VarInt `0` and one NBT. `clear_dialog` has no field.
- **Behavior:** the down hop does not send `show_dialog` and `clear_dialog`. Each packet adds 1 to
  `dropped`.
- **Result for a player:** no dialog opens. The player continues to play, so the session never
  waits for the client. A server that needs an answer gets none.
- **Experiment, new features:** the server of 1.21.6 sends the two forms of the holder for
  `dialog show`, and an empty body for `dialog clear`.

Provenance: `black_box_confirmed` (new features) for the forms, `design` for the drop. Reason: a
chat text in place of a dialog loses the inputs and the buttons, and it can flood the chat. Kind:
semantic. Confidence: medium.

---

## 4. Substitutes

### TR770-SUB-001: Blocks

- **Observer:** the 1.21.5 client and a player.
- **Behavior:** a block with a key of 770 keeps its key and each property. The properties, their
  order and the default state of each such block are equal in both versions.
- **Dried ghast:** the block `minecraft:dried_ghast` maps to `minecraft:sniffer_egg`.
- **States of 771:** the dried ghast has 32 states, from the state id 13826: `facing` (`north`,
  `south`, `west`, `east`), `hydration` (0 to 3) and `waterlogged` (`true`, `false`). The first
  property changes slowest.
- **State of the substitute:** `sniffer_egg` has the property `hatch` (0 to 2). The other
  properties of the dried ghast go away.

| `hydration` | `hatch` |
|-------------|---------|
| 0 | 0 |
| 1 | 1 |
| 2, 3 | 2 |

- **State ids:** 770 has 27914 block states, and 771 has 27946. The states of the 389 blocks after
  the dried ghast have an id that is 32 more in 771.
- **Where:** each block state id and each block id of a packet:
  - the sections of a chunk (TR770-CHK-001), `block_update` and `section_blocks_update`;
  - the block id of `block_event`;
  - the data of the level events 2001 and 3008;
  - the data of `add_entity` for `minecraft:falling_block`;
  - an entity data value of the serializers block state and optional block state;
  - the options of the block particles (TR770-SUB-009);
  - a holder set of blocks in a component.
- **Shape:** the outline of the dried ghast is 10 pixels wide, long and high. The outline of the
  sniffer egg is 14 by 12 pixels and 16 pixels high, and it contains the outline of the dried
  ghast. Thus the client never enters a space that the server holds solid.
- **Water:** the sniffer egg cannot hold water. The client shows no water in the block of a
  waterlogged dried ghast. The server keeps the water.
- **Dig:** the hardness of the dried ghast is 0. The server breaks it at the start of the dig, so
  the client finishes no dig of the substitute.
- **Experiment, block facts:** the boxes and the hardness above.

Provenance: `black_box_confirmed` (`blocks.json` of both folders, block facts) for the states, the
shapes and the hardness, `design` for the substitute. Reason: the preferences of TR772-SUB-001. A
smaller shape, for example that of `minecraft:heavy_core`, gives the player a setback on the block
and at its sides. The sniffer egg is also a block from which a mob comes, and its cracks show the
progress. Kind: semantic. Confidence: medium.

### TR770-SUB-002: Items

- **Observer:** the 1.21.5 client and a player.
- **Behavior:** an item with a key of 770 keeps its key.
- **Other items:**

| 771 item | Substitute in 770 |
|----------|-------------------|
| `minecraft:dried_ghast` | `minecraft:sniffer_egg` |
| `minecraft:<c>_harness`, for each of the 16 dye colours `<c>` | `minecraft:leather_horse_armor` |
| `minecraft:happy_ghast_spawn_egg` | `minecraft:ghast_spawn_egg` |
| `minecraft:music_disc_tears` | `minecraft:music_disc_13` |

- **Patch:** the client takes the default components from the substitute. The down hop adds these
  entries to the patch, as TR775-SUB-013 states for its table. It adds an entry only when the
  patch of the source has no entry and no removal for that component type.

| 771 item | Added entries |
|----------|---------------|
| `minecraft:dried_ghast` | `minecraft:rarity` = `common` |
| `minecraft:<c>_harness` | `minecraft:equippable` = the default value of the source item, in the 770 form of TR770-ITEM-003; `minecraft:attribute_modifiers` = an empty list; `minecraft:dyed_color` = the colour of the table below |
| `minecraft:happy_ghast_spawn_egg` | none |
| `minecraft:music_disc_tears` | `minecraft:jukebox_playable` = `minecraft:tears`, by key |

- **Colours of a harness:** each colour is the RGB value of the component, an Int.

| `<c>` | Colour | `<c>` | Colour |
|-------|--------|-------|--------|
| `white` | `0xF9FFFE` | `light_gray` | `0x9D9D97` |
| `orange` | `0xF9801D` | `cyan` | `0x169C9C` |
| `magenta` | `0xC74EBD` | `purple` | `0x8932B8` |
| `light_blue` | `0x3AB3DA` | `blue` | `0x3C44AA` |
| `yellow` | `0xFED83D` | `brown` | `0x835432` |
| `lime` | `0x80C71F` | `green` | `0x5E7C16` |
| `pink` | `0xF38BAA` | `red` | `0xB02E26` |
| `gray` | `0x474F52` | `black` | `0x1D1D21` |

- **Song by key:** in the network form, `minecraft:jukebox_playable` is a Boolean and a value. With
  `true`, the value is a song holder. With `false`, it is a String key. The added entry has
  `false` and the key `minecraft:tears`.
- **Ignored defaults:** the source item and its substitute also differ in `minecraft:item_model`
  and `minecraft:item_name`. The down hop adds no value for them, because the client of 770 has
  no model and no text of the new items. The stack shows the model and the name of the substitute.
- **Same defaults:** each other default component of a source item is equal to that of its
  substitute. An example is the stack size 1 of a harness and of a disc.
- **Where:** the items "Nested stacks", "Other stacks" and "No default values" of TR775-SUB-013
  apply. A stack in NBT gets only the key of the substitute and TR770-ITEM-006.
- **Cooldown group:** the group of `cooldown` and of a stack maps by `translation-nbt.md`,
  TRN-NBT-006.
- **Experiment, client join, 770 form:** the 1.21.5 client stays with a leather horse armour that
  has a value of `minecraft:equippable` with the model of a harness and a colour. It stays with a
  stack that names its song by key.

Provenance: `black_box_confirmed` (`registries.json` and `item_defaults.json` of both folders,
client join, 770 form) for the keys, the defaults and the forms, `design` for the substitutes and
the colours. Reason: a harness is armour of an animal in 16 colours, and leather horse armour is
the one item of this kind with a colour. The other substitutes are of the same kind as the source
item. Kind: semantic. Confidence: medium.

### TR770-SUB-003: Entity types

- **Observer:** the 1.21.5 client and a player.
- **Behavior:** `minecraft:happy_ghast` maps to `minecraft:ghast`. Each other entity type keeps its
  key. The entity data follows TR770-ENT-003.
- **Where:** the type of `add_entity`, the statistics of TR770-SUB-007, the hover of
  TR770-TXT-002 and the NBT of TR770-CFG-005.

Provenance: `black_box_confirmed` (`registries.json` of both folders) for the keys, `design` for
the substitute. Reason: an adult of each type has the same size, 4 blocks, and the same shape, and
both fly. Kind: semantic. Confidence: medium.

### TR770-SUB-004: Sound events

- **Observer:** a player.
- **Behavior:** a sound key of both versions keeps its key.
- **Down hop:** a source-only sound key maps by this table. `<e>` is the last part of the key. Each
  key is in the namespace `minecraft`.

| 771 sound | Substitute in 770 |
|-----------|-------------------|
| `block.dried_ghast.<e>` for `<e>` = `break`, `fall`, `place`, `step` | `block.bone_block.<e>` |
| `block.dried_ghast.place_in_water` | `block.bone_block.place` |
| `block.dried_ghast.ambient`, `block.dried_ghast.ambient_water`, `block.dried_ghast.transition` | none |
| `block.dry_grass.ambient` | `block.sand.wind` |
| `entity.ghastling.<e>` and `entity.happy_ghast.<e>` for `<e>` = `ambient`, `death`, `hurt` | `entity.ghast.<e>` |
| `entity.ghastling.spawn` | `entity.ghast.ambient` |
| `entity.happy_ghast.equip` | `entity.horse.saddle` |
| `entity.happy_ghast.unequip`, `item.horse_armor.unequip`, `item.llama_carpet.unequip`, `item.saddle.unequip` | `item.armor.unequip_wolf` |
| `entity.happy_ghast.harness_goggles_down`, `entity.happy_ghast.harness_goggles_up` | `item.armor.equip_generic` |
| `entity.happy_ghast.riding` | none |
| `item.lead.tied` | `entity.leash_knot.place` |
| `item.lead.untied`, `item.lead.break` | `entity.leash_knot.break` |
| `item.shears.snip` | `entity.sheep.shear` |
| `music_disc.tears` | none |

- **Count of the table:** the table covers the 29 source-only sound keys.
- **No substitute:** a registered form of such a key becomes the direct form with the 771 key and
  the Boolean `false`. The client then plays nothing, unless a resource pack has that sound. In the
  packets `sound`, `sound_entity` and `explode`, each such sound adds 1 to `degraded`
  (TR777-GEN-004, step 6).
- **Form:** a registered form with a substitute stays a registered form, with the id of the
  substitute. A direct form keeps its form and its range, and the down hop maps only its key. A
  direct form with a key that has no substitute does not change.
- **Where:** the packets `sound`, `sound_entity` and `explode`, the String key of `stop_sound`, a
  sound holder in a component at each depth, and the NBT of TR770-CFG-003, TR770-CFG-005 and
  TR770-ITEM-006.
- **Up hop:** in a stack from the client, the up hop maps the sound keys that only 770 has:

| 770 sound | 771 sound |
|-----------|-----------|
| `block.sand.wind` | `block.dry_grass.ambient` |
| `entity.leash_knot.place` | `item.lead.tied` |
| `entity.leash_knot.break` | `item.lead.untied` |
| `entity.puffer_fish.ambient` | none; the registered form becomes the direct form with the 770 key |

- **Volume and pitch:** the down hop does not change them.
- **Experiment, client files:** the 1.21.5 client has no sound event and no sound file for the 29
  keys. It has the events of the second column.
- **Experiment, client join, 770 form:** the client stays after the direct form of a sound that it
  does not have. It writes a warning that names the key.

Provenance: `black_box_confirmed` (`registries.json` of both folders, client files, client join,
770 form) for the keys and the direct form, `design` for the substitutes. Reason: the client of
770 has no file for a new sound, so the direct form alone would be silent for all 29 keys. The
sounds with no substitute are music or weak ambient sounds, and no sound of 770 is near them. Kind:
semantic. Confidence: medium.

### TR770-SUB-005: Sound source

- **Observer:** the 1.21.5 client and a player.
- **Source form:** the sound source of `sound`, `sound_entity` and `stop_sound` is a VarInt. 770
  has the values 0 (`master`) to 9 (`voice`). 771 adds the value 10 (`ui`).
- **Behavior:** the down hop writes 0 for the value 10. Each other value stays.
- **Result for a player:** the master volume alone changes such a sound. A stop of the source `ui`
  stops the sounds of the source `master`.
- **Count:** the change adds to no counter. It is a substitute (TR777-GEN-004, step 5).
- **Experiment, new features:** the 1.21.6 server sends the value 10 for a sound of the source
  `ui`.
- **Experiment, client injection, source form:** the 1.21.5 client closes the session at a
  `sound` with the value 10.

Provenance: `black_box_confirmed` (new features, client injection, source form) for the values and
the close, `design` for the substitute. Reason: the master source is the one source whose volume
always applies, so the player hears the sound. Kind: wire. Confidence: high.

### TR770-SUB-006: Attributes

- **Observer:** the 1.21.5 client and a player.
- **Source-only attributes:** `minecraft:camera_distance`, `minecraft:waypoint_transmit_range` and
  `minecraft:waypoint_receive_range`.
- **Layout of `update_attributes`:** the entity id (VarInt), a count, and then the entries. An
  entry has the attribute (VarInt id), the base value (Double), a count, and then the modifiers. A
  modifier has a String id, a Double amount and a Byte operation. The layout is the same in both
  versions.
- **Behavior, `update_attributes`:** the down hop removes the entry of each source-only attribute.
  Each removed entry adds 1 to `degraded`. When no entry stays, the down hop does not send the
  packet. The packet then adds 1 to `dropped`, and its entries add nothing.
- **Behavior, component:** the down hop removes each modifier of such an attribute from
  `minecraft:attribute_modifiers` (TR770-ITEM-002). Each removed modifier adds 1 to `degraded`.
- **Result for a player:** the camera of the third person has the distance of 770. A waypoint has
  no result in 770 (TR770-PLAY-002).
- **Experiment, new features:** the 1.21.6 server sends `minecraft:camera_distance` for a happy
  ghast and for the player. Its id is 8.

Provenance: `black_box_confirmed` (new features, packet sweeps, `registries.json` of both folders)
for the layout and the keys, `design` for the removal. Reason: no attribute of 770 has the meaning
of these attributes. Kind: wire. Confidence: high.

### TR770-SUB-007: Statistics

- **Observer:** a player on the statistics screen.
- **Layout:** `award_stats` has the same layout in both versions, and `minecraft:stat_type` is
  equal.
- **Removed statistic:** the down hop removes the entry `minecraft:happy_ghast_one_cm` of
  `minecraft:custom`. Each removed entry adds 1 to `degraded`.
- **Other statistics:** a statistic of an item, a block or an entity type maps its value by a join
  by key. A source-only key maps to its substitute.
- **Sum:** two entries can then name the same statistic. The down hop sends one entry with the sum
  of their values, at the place of the first entry. The sum stops at the largest VarInt.
- **Known limit:** the server sends only the statistics that changed. A later packet with one of
  the two keys gives the value of that key alone.

Provenance: `black_box_confirmed` (`registries.json` of both folders, packet sweeps) for the
layout and the keys, `design` for the sum and the removal. Reason: the client keeps one value for
each key, and a sum shows no value twice. 770 has no text for the new distance. Kind: semantic.
Confidence: medium.

### TR770-SUB-008: Slot displays and recipes

- **Observer:** the 1.21.5 client, in the recipe book.
- **Behavior:** each slot display, each recipe display and each recipe has the same form in both
  versions. Its item ids map by a join by key, and a source-only item maps by TR770-SUB-002. The
  patch of an `item_stack` display maps by section 8.
- **Order of the fields:** the stack of an `item_stack` display and the stack of an advancement icon
  have the network form of an item stack. The count is before the item id, and the patch is after
  the item id. 772, 773 and 774 have the same order. 775 has the item id before the count.
- **Kept recipes:** a recipe of a new item stays in the recipe book, with its substitute. The ids
  of the recipes stay.
- **Packets:** the rule applies to `recipe_book_add`, `update_recipes`, `place_ghost_recipe` and
  the icons of `update_advancements`.
- **Duplicates:** two items of a property set of `update_recipes` can map to one item. The down hop
  keeps it one time.
- **Experiment, server capture:** one decoder reads `recipe_book_add` of both versions to its last
  byte. 770 has 1360 recipes, and 771 has 1394.
- **Experiment, order of the fields:** servers of 1.21.6, 1.21.8, 1.21.10 and 1.21.11 send
  `update_recipes` with the recipe of `minecraft:andesite_slab`. The bytes of its stack are the count
  2, the id of the slab and an empty patch. The 124 icons of 1.21.6 also have this order. A client of
  1.21.5 closes the session when the two fields are in the other order.

Provenance: `black_box_confirmed` (server capture) for the form, `design` for the map. Kind: wire.
Confidence: high.

### TR770-SUB-009: Particles

- **Observer:** the 1.21.5 client.
- **Behavior:** `minecraft:particle_type` is equal in both versions, and the options of each
  particle have the same form. The options map as follows:
  - the stack of `minecraft:item`, by TR770-SUB-002 and section 8;
  - the block state of `minecraft:block`, `minecraft:block_marker`, `minecraft:falling_dust`,
    `minecraft:dust_pillar` and `minecraft:block_crumble`, by TR770-SUB-001.
- **Packets:** the rule applies to `level_particles`, to `explode` and to a particle value of
  entity data.

Provenance: `black_box_confirmed` (packet sweeps, `registries.json` of both folders) for the
forms, `design` for the map. Kind: wire. Confidence: high.

---

## 5. Chunk data

### TR770-CHK-001: Sections of a chunk

- **Observer:** the 1.21.5 client.
- **Behavior:** a section has the same form in both versions. Each palette entry and each global
  id of a block state maps by TR770-SUB-001. Two palette entries can map to the same state, and
  the palette keeps both.
- **Global ids:** the count of block states needs 15 bits in both versions. Thus the bits of a
  direct palette do not change.
- **Counts:** the substitute of the dried ghast is not air. Thus the count of blocks that are not
  air does not change.
- **Other parts:** the heightmaps, the biomes and the light data do not change.
- **Experiment, server capture:** the heightmaps, the sections and the block entities of the two
  versions have the same layout.

Provenance: `black_box_confirmed` (`blocks.json` of both folders, server capture), `design` for
the map. Kind: wire. Confidence: high.

### TR770-CHK-002: Spare bytes after the sections

- **Observer:** the 1.21.5 client.
- **770 form:** the byte array of the sections in `level_chunk_with_light` and in `chunks_biomes`
  has zero bytes after the last section. The 1.21.5 server writes them, and the client does not
  read them. The length of the array includes them.
- **771 form:** the array ends at the last section.
- **Behavior:** the down hop writes no spare byte. The length of the array is the length of the
  sections.
- **Experiment, server capture:** the arrays of 1.21.5 have the spare bytes, and the arrays of
  1.21.6 have none.
- **Experiment, client join, 770 form:** the 1.21.5 client accepts a `level_chunk_with_light` with
  no spare byte, and it stays.

Provenance: `black_box_confirmed` (server capture, client join, 770 form), `design` for the output.
Reason: the client ignores the bytes, so they only cost space. Kind: wire. Confidence: high.

### TR770-CHK-003: Block entities

- **Observer:** the 1.21.5 client and a player.
- **Behavior:** the block entity types are equal in both versions. The NBT of each entry of a chunk
  and of `block_entity_data` maps by these rules:
  - a reference by key, by TR770-CFG-005. Examples are the sherds of a decorated pot, the item in
    it, the display item of a vault and the entity of a spawner;
  - a compound `components` of an item stack, by TR770-ITEM-006;
  - a text, by TR770-TXT-001 and TR770-TXT-002. The table of TR770-TXT-001 names each text field.
- **Result of an unknown value:** the client decodes the NBT when it loads the block entity, not
  when it decodes the packet. A value that does not decode writes an error to the log. It does not
  close the session.
- **Dried ghast:** the block has no block entity, and its substitute has none.

Provenance: `black_box_confirmed` (packet sweeps, `registries.json` of both folders) for the form,
`source_suggested` for the result of an unknown value, because no run gives such NBT to the client,
`design` for the map. Kind: wire. Confidence: medium.

---

## 6. PLAY and entities, clientbound

### TR770-PLAY-001: Packets with the same body

- **Observer:** the 1.21.5 client.
- **Behavior:** each packet of the lists below has the same layout in both versions.
- **Mapped values:** in these packets, the ids of static registries map by TR770-GEN-002. The texts
  map by section 7, and the item stacks by section 8.
  - texts: `boss_event`, `command_suggestions`, `disguised_chat`, `map_item_data`, `open_screen`,
    `player_chat`, `player_combat_kill`, `player_info_update`, `server_data`,
    `set_action_bar_text`, `set_objective`, `set_player_team`, `set_score`, `set_subtitle_text`,
    `set_title_text`, `system_chat`, `tab_list`, `test_instance_block_status` and
    `update_advancements`; and `disconnect`, `resource_pack_push` and `server_links` of
    CONFIGURATION and PLAY;
  - item stacks: `container_set_content`, `container_set_slot`, `merchant_offers`,
    `set_cursor_item`, `set_equipment`, `set_player_inventory` and `update_advancements`;
  - blocks: `block_event`, `block_update`, `level_event` and `section_blocks_update`
    (TR770-SUB-001);
  - particles and sounds: `explode` and `level_particles` (TR770-SUB-004, TR770-SUB-009).
- **No mapped value, PLAY:** `animate`, `block_changed_ack`, `block_destruction`,
  `bundle_delimiter`, `change_difficulty`, `chunk_batch_finished`, `chunk_batch_start`,
  `clear_titles`, `container_close`, `container_set_data`, `cookie_request`,
  `custom_chat_completions`, `custom_payload`, `custom_report_details`, `damage_event`,
  `debug_sample`, `delete_chat`, `entity_event`, `entity_position_sync`, `forget_level_chunk`,
  `game_event`, `horse_screen_open`, `hurt_animation`, `initialize_border`, `keep_alive`,
  `light_update`, `login`, `move_entity_pos`, `move_entity_pos_rot`, `move_entity_rot`,
  `move_minecart_along_track`, `move_vehicle`, `open_book`, `open_sign_editor`, `ping`,
  `player_abilities`, `player_combat_end`, `player_combat_enter`, `player_info_remove`,
  `player_look_at`, `player_position`, `player_rotation`, `pong_response`, `projectile_power`,
  `recipe_book_remove`, `recipe_book_settings`, `remove_entities`, `remove_mob_effect`,
  `reset_score`, `resource_pack_pop`, `respawn`, `rotate_head`, `select_advancements_tab`,
  `set_border_center`, `set_border_lerp_size`, `set_border_size`, `set_border_warning_delay`,
  `set_border_warning_distance`, `set_camera`, `set_chunk_cache_center`,
  `set_chunk_cache_radius`, `set_default_spawn_position`, `set_display_objective`,
  `set_entity_link`, `set_entity_motion`, `set_experience`, `set_health`, `set_held_slot`,
  `set_passengers`, `set_simulation_distance`, `set_time`, `set_titles_animation`,
  `start_configuration`, `store_cookie`, `tag_query`, `take_item_entity`, `teleport_entity`,
  `ticking_state`, `ticking_step`, `transfer` and `update_mob_effect`.
- **No mapped value, CONFIGURATION:** `cookie_request`, `custom_payload`, `finish_configuration`,
  `keep_alive`, `ping`, `reset_chat`, `resource_pack_pop`, `store_cookie`, `transfer`,
  `update_enabled_features` and `custom_report_details`.
- **Level event 1010:** its data is the registry id of a song. A synchronized registry keeps its
  ids, so the data does not change.
- **NBT of `tag_query`:** it is the NBT of an entity or a block entity for the debug screen. The
  down hop does not change it.
- **Packets with another rule:** each packet of 771 that is in none of these lists has its own
  rule:

| Packet | Rule |
|--------|------|
| `registry_data`, `update_tags`, `select_known_packs` | section 2 |
| `show_dialog`, `clear_dialog` | section 3 |
| `cooldown` | TR770-SUB-002; `translation-nbt.md`, TRN-NBT-006 |
| `sound`, `sound_entity`, `stop_sound` | TR770-SUB-004, TR770-SUB-005 |
| `update_attributes` | TR770-SUB-006, TR770-ENT-004 |
| `award_stats` | TR770-SUB-007 |
| `recipe_book_add`, `update_recipes`, `place_ghost_recipe` | TR770-SUB-008 |
| `level_chunk_with_light`, `chunks_biomes`, `block_entity_data` | section 5 |
| `waypoint` | TR770-PLAY-002 |
| `add_entity`, `set_entity_data` | TR770-ENT-001 to TR770-ENT-005 |
| `commands` | section 9 |

- **Experiment, packet sweeps:** the sets of body lengths are equal for each packet that both
  releases make. The packets with sets that differ are those with a rule of this document, and
  packets with a random count or a random text.
- **Experiment, client packets:** the 1.21.5 client answers the `ping` after each of
  `store_cookie`, `cookie_request`, `custom_chat_completions`, `custom_report_details`,
  `server_links`, `tab_list`, `set_chunk_cache_radius`, `set_simulation_distance`,
  `resource_pack_push`, `resource_pack_pop` and `custom_payload`. It answers
  `start_configuration`. The frames have the form of 772.

Provenance: `black_box_confirmed` (packet sweeps, client packets) for the packets of the
experiments, `documentation` for `block_event`, `delete_chat`, `disconnect` of PLAY,
`light_update` and the CONFIGURATION packets that no run makes. Kind: wire. Confidence: high for
the packets of an experiment, medium for the others.

### TR770-PLAY-002: Waypoints

- **Observer:** a player.
- **Source form:** `waypoint` tells the client to track, to update or to stop to track a waypoint
  of the locator bar. 770 has no locator bar.
- **Behavior:** the down hop does not send the packet. Each packet adds 1 to `dropped`.
- **Result for a player:** the experience bar shows at all times, and no direction of another
  player shows.
- **Rate:** a server can send many waypoints. The down hop does not read the body.

Provenance: `design`. Reason: a text or an entity in place of the bar would hide the play. Kind:
semantic. Confidence: high.

### TR770-ENT-001: Spawn of an entity

- **Observer:** the 1.21.5 client.
- **Behavior:** `add_entity` has the same layout in both versions. The entity type maps by
  TR770-SUB-003. The data field is a block state id for `minecraft:falling_block`, and it maps by
  TR770-SUB-001. For each other type, the data stays.
- **Direction of a frame and a painting:** the data field holds the direction in both versions.
  Thus the client of 770 gets the direction from the spawn (TR770-ENT-002).
- **Experiment, summon sweep:** `add_entity` of an item frame that faces up has the data 1 in both
  versions.

Provenance: `black_box_confirmed` (summon sweep), `design` for the map. Kind: wire. Confidence:
high.

### TR770-ENT-002: Entity data of frames and paintings

- **Observer:** the 1.21.5 client.
- **Serializers:** the ids and the forms of the entity data serializers are equal in both versions.
- **Layouts:** 771 adds the direction of the entity at index 8. The later indices of these types
  move by 1.

| Entity type | Value | Serializer id | Index in 771 | Index in 770 |
|-------------|-------|---------------|--------------|--------------|
| `minecraft:item_frame`, `minecraft:glow_item_frame` | direction | 12 | 8 | none |
| | item stack | 7 | 9 | 8 |
| | rotation | 1 | 10 | 9 |
| `minecraft:painting` | direction | 12 | 8 | none |
| | variant | 30 | 9 | 8 |

- **Behavior:** for an entity of these types, the down hop removes the value of index 8. It writes
  index 9 as index 8, and index 10 as index 9. The indices 0 to 7 stay.
- **No value left:** when no value stays, the down hop does not send the packet. It adds to no
  counter, because the spawn gives the same direction (TR777-GEN-004, step 7).
- **Known limit:** 771 can change the direction of an entity that exists. The client of 770 keeps
  the direction of the spawn. The vanilla server never turns a frame or a painting that hangs.
- **Other types:** each other entity type has the same indices and serializers in both versions,
  except the happy ghast (TR770-ENT-003).
- **Values:** each item stack, block state, particle and text of the entity data maps by its rule,
  for each entity type.
- **Variant of a painting:** the value is a VarInt, which is the id of the variant plus 1. After the
  VarInt 0, the variant follows in its direct form, and its title and its author map by section 7.
  770, 771 and 772 have the same form.
- **Experiment, summon sweep:** the entity data of each entity type of both versions is equal, index
  by index, except for the three types of the table.
- **Experiment, painting:** the variant in the entity data of a summoned painting is the VarInt 24
  at index 9 of 771. The client of 1.21.5 shows no error when it gets the same VarInt at index 8.

Provenance: `black_box_confirmed` (summon sweep) for the layouts, `design` for the removal. Kind:
wire. Confidence: high.

### TR770-ENT-003: Entity data of a happy ghast

- **Observer:** the 1.21.5 client.
- **Layout of 771:** the indices 0 to 15 are those of each mob. The happy ghast then has the
  Booleans 16 (baby), 17 (holds a leash) and 18 (stays still).
- **Layout of the ghast of 770:** the indices 0 to 15 are the same. Index 16 is a Boolean that
  shows the face of an attack.
- **Behavior:** the down hop removes the indices 16, 17 and 18. Index 16 goes to TR770-ENT-004. The
  indices 0 to 15 stay.
- **Count:** the removed values add to no counter (TR777-GEN-004, step 5). A packet with no value
  that stays adds 1 to `dropped`, unless TR770-ENT-004 sends a packet for it.
- **Harness:** `set_equipment` of the slot 6, the body, maps its stack by TR770-SUB-002. The client
  of 770 draws no body item for a ghast.
- **Result for a player:** a happy ghast looks like a ghast with a normal face and no harness. A
  player cannot steer it and cannot stand on it. The server alone moves it.
- **Experiment, new features:** the indices 16 to 18 are Booleans. A ghastling has the index 16
  with `true`.

Provenance: `black_box_confirmed` (new features, summon sweep) for the indices, `documentation`
for index 16 of a ghast, `design` for the removal. Reason: a kept index 16 would give each
ghastling the face of an attack. Kind: wire. Confidence: high.

### TR770-ENT-004: Size of a ghastling

- **Observer:** a player.
- **Difference:** a ghastling is 0.95 blocks wide and high. A ghast of 770 is 4 blocks wide and
  high, and it has no baby.
- **Emulation:** the down hop gives the client the size of a ghastling by the attribute
  `minecraft:scale`. The factor of a ghastling is 0.2375, which is 0.95 / 4. The factor of an adult
  is 1.
- **Kept values:** for each kept happy ghast, the hop keeps whether it is a baby. It keeps also the
  last entry of `minecraft:scale` that the server sent, with its base and its modifiers. At the
  spawn, it is not a baby, and the entry has the base 1.0 and no modifier.
- **Behavior, `set_entity_data`:** when index 16 changes the kept value, the down hop sends
  `update_attributes` after the entity data. The packet has one entry: `minecraft:scale` with the
  kept base times the factor, and the kept modifiers.
- **Behavior, `update_attributes`:** when the server sends an entry of `minecraft:scale` for a
  kept happy ghast, the hop keeps the entry. It writes the base times the factor.
- **Bundle:** the added packet stays in the bundle of the packet that caused it.
- **Known limit:** a modifier that adds a value to the scale adds the full value to a ghastling.
- **Experiment, client join, 770 form:** the 1.21.5 client accepts the scale 0.2375 for a ghast
  that a packet spawned.

Provenance: `design`, `black_box_confirmed` (client join, 770 form) for the packet,
`documentation` for the sizes. Reason: with no emulation, a player sees a body of 4 blocks where
the server has 1 block. The hits of the player on that body then miss. Kind: semantic. Confidence:
medium.

### TR770-ENT-005: Entity type of an entity id

- **Observer:** the 1.21.5 client and a user of the library.
- **Behavior:** TR770-ENT-002 to TR770-ENT-004 need the entity type of the id of a packet. The
  session keeps this type as TR772-ENT-006 states, items "Copy", "Player of the session", "New
  spawn", "End of the level" and "Limit". The limit is one limit for the entities of each type.
- **Values of a happy ghast:** the writer copy keeps the values of TR770-ENT-004 for each kept
  happy ghast. These values go away with the type.
- **Over the limit:** the down hop does not send the `add_entity` of an entity with other indices
  when the session keeps no type for its id. These types are `minecraft:item_frame`,
  `minecraft:glow_item_frame`, `minecraft:painting` and `minecraft:happy_ghast`. The packet adds 1
  to `dropped`. The session adds 1 to `entity_cap_reached`, as for each spawn over the limit.
- **Id that is not kept:** the packets of such an id change by no rule of TR770-ENT-002 to
  TR770-ENT-004. This is correct for each other entity type, because its indices are equal. The
  client has no frame, painting or ghast for an id over the limit, so the packet has no result
  there.

Provenance: `design`. Reason: one owner of the kept types gives one limit and one count for each spawn. A frame with the indices of 771 closes the
session of the client, so the hop never spawns an entity that it does not keep. Kind: semantic.
Confidence: medium.

---

## 7. Texts

### TR770-TXT-001: Click events

- **Observer:** the 1.21.5 client and a player.
- **Source form:** the style of a text can have a compound `click_event` with a String `action`.
  771 adds two actions:
  - `show_dialog`, with the key `dialog`: a String key of `minecraft:dialog`, or an inline dialog;
  - `custom`, with the String `id` and the optional NBT `payload`.
- **Same actions:** `open_url`, `run_command`, `suggest_command`, `change_page` and
  `copy_to_clipboard` have the same form in both versions.
- **Client agreement:** the client of 770 decodes a text of a packet, of a component or of a hover
  when it decodes the packet. An action that it does not have then closes the session. The NBT of a
  block entity is different, as item "Block entity" states.
- **Behavior:** the down hop removes `click_event` from a style when its action is `show_dialog` or
  `custom`. The text, its hover and the other fields of the style stay.
- **Count:** each removed click event adds 1 to `degraded`.
- **Where:** each text and each style of TR775-SUB-016, at each depth (TR775-SUB-015, item
  "Depth"). This includes:
  - the texts in a component of an item stack and in the entity data;
  - the texts in a body;
  - each text field of the NBT of a block entity, as item "Text fields of a block entity" states;
  - the texts of a compound `components` in NBT.
- **Page of a book in NBT:** an entry of `pages` of `minecraft:written_book_content` is a text, or a
  compound with the text `raw` and the optional text `filtered`. The rule applies to each of these
  texts.
- **Experiment, page of a book:** the 1.21.6 server sends the hover of a written book in
  `system_chat`. The page is a compound with the key `raw`. The 1.21.5 client closes the session when
  the click event `show_dialog` stays in `raw`.
- **Text fields of a block entity:** the table gives each text that `block_entity_data` and the
  block entities of a chunk can hold (`block-entity-sync.md`, BES-KEY-001).

| Block entity | Text fields |
|--------------|-------------|
| sign, hanging sign | each element of `messages` and of `filtered_messages`, in `front_text` and in `back_text` |
| banner, beacon, command block | `CustomName` |
| skull | `custom_name` |
| command block | `LastOutput` |
| test instance block | `error_message` in the compound `data` |
| spawner | `CustomName` and `text` of the compound `entity` in `SpawnData`, and of each entity in its `Passengers` |
| trial spawner | the same fields of the compound `entity` in `spawn_data` |
| banner, and each block entity with an item stack | each text of a compound `components` (TR770-ITEM-006) |

- **Stacks of a block entity:** the last row includes these stacks:
  - `item` of a decorated pot and of a brushable block;
  - `Items` of a campfire;
  - `display_item` of a vault;
  - a stack of the entity of a spawner.
- **Not a text:** these values are Strings with no style, and they stay:
  - `message` of a test block;
  - `name`, `author` and `metadata` of a structure block;
  - each value of a jigsaw block.
- **Field with no reader:** the client of 770 does not read `errors` of a test instance block. The
  down hop does not have to change its texts.
- **Block entity:** the client of 770 decodes these texts when it loads the NBT into the block
  entity. An unknown action does not close the session. When the click event stays, the client has
  these results:

| Field | Result of an unknown action |
|-------|-----------------------------|
| `messages`, `CustomName`, `custom_name`, `LastOutput`, a text in `components` | the text stays, and only its click event is lost |
| `filtered_messages` | the list is lost, and the side shows `messages` to each player |
| `error_message` | the full compound `data` is lost, and the block has its default values |
| `text` of a text display | the full text is lost |

- **Last output:** the client reads `LastOutput` only when `TrackOutput` is true. The screen of the
  command block shows it as a String with no style, so a player cannot click it.
- **Result for a player:** the text shows, and a click on it does nothing.
- **Experiment, server load of texts:** the 1.21.5 server gives the results of the table for
  `custom` and for `show_dialog`. It writes the unknown name to its log. The control keeps each
  value. The 1.21.6 server keeps each click event in each field.
- **Experiment, new features:** the 1.21.6 server sends both actions in `system_chat`, in these
  forms.
- **Experiment, client injection, source form:** the 1.21.5 client closes the session at a
  `system_chat` with the action `custom`, and at one with the action `show_dialog`.

Provenance: `black_box_confirmed` (new features, client injection, source form) for the forms and
the close, `source_suggested_black_box_confirmed` (server load of texts) for the results in a block
entity, `design` for the removal. `source_suggested` for the same decode in the client and for the
item "Last output", because no run gives such NBT to the client. Reason: no action of 770
opens a dialog or sends an id to the server. A command in place of the action would run in the name
of the player. In a block entity, the removal keeps each value that the client would lose, and it
writes no error to the log. Kind: wire. Confidence: high for a packet, medium for a block entity.

### TR770-TXT-002: Hover of a text

- **Observer:** the 1.21.5 client and a player.
- **Forms:** `show_text`, `show_item` and `show_entity` have the same form in both versions
  (TR772-TXT-002, items "Forms" and "Form of `uuid`").
- **Client agreement:** the client of 770 decodes each hover when it decodes the packet. A
  source-only key closes the session.
- **Behavior:** the down hop maps each hover by its field. It never maps a String of a text by its
  value.
  1. `id` of `show_item` maps by TR770-SUB-002. The hop adds no entry to `components`.
  2. `components` of `show_item` maps by TR770-ITEM-006.
  3. `id` of `show_entity` maps by TR770-SUB-003.
  4. The text of `show_text` and the `name` of `show_entity` map by this rule and by
     TR770-TXT-001.
- **No 770 form:** a value of `components`, `id`, `count` or `uuid` with no 770 form goes away by
  `translation-nbt.md`, TRN-NBT-004.
- **Where:** as TR770-TXT-001.
- **Other fields:** each other value of a text stays. Thus the name of a new item in a text shows
  as a key, for example `item.minecraft.red_harness`.
- **Experiment, client injection, source form:** the 1.21.5 client closes the session at a hover
  with a source-only item. It closes the session at a hover with a modifier of a source-only
  attribute.

Provenance: `black_box_confirmed` (client injection, source form) for the close, `design` for the
map. Reason: as TR772-TXT-002. Kind: wire. Confidence: high.

---

## 8. Items

### TR770-ITEM-001: Patch of a stack

- **Observer:** the 1.21.5 client.
- **Behavior:** the component types and their ids are equal in both versions. Two types have
  another network form: `minecraft:attribute_modifiers` (TR770-ITEM-002) and
  `minecraft:equippable` (TR770-ITEM-003).
- **Defaults:** the down hop compares no entry with the default of the 770 item. TR772-ITEM-002
  states what the client does with an entry that is equal to its default. For an item of both
  versions, the down hop adds no entry.
- **Different defaults of an item of both versions:** there are two groups.
  - `minecraft:carved_pumpkin` and the seven heads and skulls have one modifier of
    `minecraft:waypoint_transmit_range` in 771 and no modifier in 770.
  - The 16 carpets, `minecraft:saddle`, `minecraft:wolf_armor` and the four horse armours have
    `can_be_sheared` and `shearing_sound` in 771. 770 does not have the two fields.
- **Result:** no player sees a difference by these defaults. The attribute has no result in 770, and
  the server alone uses the two fields.
- **Where:** the rules of this section apply to each stack in the network form and to each entry of
  an exact component list. This includes a nested stack, a merchant offer and a stack in entity
  data, a particle and a slot display.
- **Experiment, component sweep:** each stack of the sweep has the same bytes in both versions,
  except the registry ids and the two types above. The order of the enchantments in one value is
  random in both versions, so a difference of that order is not a difference of the form.

Provenance: `black_box_confirmed` (component sweep, `item_defaults.json` of both folders) for the
forms and the defaults, `design` for the patch. Reason: an added entry for a default gives a claim
that never matches (TR772-ITEM-002). Kind: wire. Confidence: high.

### TR770-ITEM-002: Attribute modifiers

- **Observer:** the 1.21.5 client and a player.
- **Forms:** the value is a VarInt count and then the modifiers.

| Field of a modifier | Type | 770 | 771 |
|---------------------|------|-----|-----|
| attribute | VarInt id | yes | yes |
| id | String | yes | yes |
| amount | Double | yes | yes |
| operation | VarInt | yes | yes |
| slot group | VarInt | yes | yes |
| display type | VarInt: 0 `default`, 1 `hidden`, 2 `override` | no | yes |
| display text | text, only for `override` | no | yes |

- **Down hop:** it removes the display of each modifier. It then removes each modifier of a
  source-only attribute (TR770-SUB-006). A list with no modifier stays as an empty list.
- **Count:** a display `hidden` or `override` of a modifier that stays adds 1 to `degraded`. A
  display `default` adds nothing. A modifier that goes away counts one time.
- **Up hop:** it adds the display type 0 to each modifier.
- **Persistent form:** the display is the compound `display`, and the server omits it for the type
  `default`. Thus a value with only default displays has the same hash in both versions.
- **Result for a player:** the tooltip shows the line of the modifier in the form of 770, also for a
  hidden modifier.
- **Experiment, new features:** the 1.21.6 server sends the three display types in this form.

Provenance: `black_box_confirmed` (new features, component sweep) for the forms, `design` for the
map. Kind: wire. Confidence: high.

### TR770-ITEM-003: Equippable

- **Observer:** the 1.21.5 client.
- **Forms:** the fields have this order.

| Field | Type | 770 | 771 |
|-------|------|-----|-----|
| slot | VarInt: 0 `mainhand`, 1 `feet`, 2 `legs`, 3 `chest`, 4 `head`, 5 `offhand`, 6 `body`, 7 `saddle` | yes | yes |
| equip sound | sound event holder | yes | yes |
| model | optional String key | yes | yes |
| camera overlay | optional String key | yes | yes |
| allowed entities | optional holder set of entity types | yes | yes |
| dispensable | Boolean | yes | yes |
| swappable | Boolean | yes | yes |
| damage on hurt | Boolean | yes | yes |
| equip on interact | Boolean | yes | yes |
| can be sheared | Boolean | no | yes |
| shearing sound | sound event holder | no | yes |

- **Down hop:** it removes the last two fields. The equip sound maps by TR770-SUB-004. In a direct
  holder set, each entity type maps by a join by key. `minecraft:happy_ghast` maps to its substitute
  `minecraft:ghast` (TR770-SUB-003), as in the persistent form (TR770-ITEM-006). The set by tag
  stays.
- **Up hop:** it adds "can be sheared" with `false`, and the shearing sound
  `minecraft:item.shears.snip` in the registered form.
- **Count:** the removal of the two fields adds to no counter. The server alone uses them, and the
  client of 771 shows them in no tooltip (TR777-GEN-004, item "Same meaning", case 3). The substitute
  of an entity type also adds to no counter (step 5).
- **Persistent form:** 771 adds the keys `can_be_sheared` and `shearing_sound`. The server omits
  each key that has its default value. The defaults are `false` and `minecraft:item.shears.snip`.
  The defaults of the other fields are `true` for `dispensable`, `swappable` and `damage_on_hurt`,
  `false` for `equip_on_interact`, and `minecraft:item.armor.equip_generic` for `equip_sound`.
- **Default value of a harness:** the slot `body`, the equip sound
  `minecraft:entity.happy_ghast.equip`, the model `minecraft:<c>_harness`, the tag
  `#minecraft:can_equip_harness`, and `true` for `equip_on_interact`. The other fields have the defaults above. TR770-SUB-002 uses this value.
- **Experiment, new features:** the 1.21.6 server sends the eleven fields. The bytes after "equip on
  interact" are the Boolean and the holder.
- **Experiment, client join, 770 form:** the 1.21.5 client accepts the nine fields with a sound in
  the direct form and with the model of a harness.

Provenance: `black_box_confirmed` (new features, component sweep, client join, 770 form,
`item_defaults.json` of both folders) for the forms and the defaults, `design` for the map. Kind:
wire. Confidence: high.

### TR770-ITEM-004: Other components

- **Observer:** the 1.21.5 client.
- **Behavior:** each other component has the same network form and the same persistent form in both
  versions. These values in it change, at each depth:
  - an item, a block, an entity type or a sound, by section 4;
  - a nested stack, by TR770-SUB-002 and this section;
  - a text, by section 7;
  - an NBT predicate of a stack, for example in `minecraft:lock` or in a partial predicate of
    `minecraft:can_break`, by TR770-ITEM-006.
- **Songs, instruments, trims and variants:** a holder of a synchronized registry keeps its id. In
  an inline song and an inline instrument, the sound maps by TR770-SUB-004.
- **NBT values:** `minecraft:entity_data`, `minecraft:block_entity_data`,
  `minecraft:bucket_entity_data`, `minecraft:custom_data` and the entity data of
  `minecraft:bees` stay as they are, also with the `id` `minecraft:happy_ghast`. The client of 770
  does not check these values, and the up hop then gives the same value back.
- **Block predicates:** the form is that of TR772-ITEM-004 in both versions.
- **Experiment, component sweep:** the stacks with these components have the same bytes in both
  versions, except the registry ids.
- **A tag and a variant:** the value of `minecraft:provides_banner_patterns` is the String key of a
  tag. The value of `minecraft:chicken/variant` is a Boolean `h`. A VarInt id follows when `h` is
  true, and a String key follows when `h` is false. 772, 773 and 774 have the same two forms.
- **Experiment, tag and variant:** servers of 1.21.6, 1.21.8, 1.21.10 and 1.21.11 give one stone with
  each of the two components. The patch of the first stone ends with the String
  `minecraft:pattern_item/flower`. The patch of the second stone ends with a Boolean and a VarInt.

Provenance: `black_box_confirmed` (component sweep), `design` for the map. Kind: wire. Confidence:
high.

### TR770-ITEM-005: State of a debug stick

- **Observer:** the 1.21.5 client.
- **Behavior:** `translation-nbt.md`, TRN-NBT-005, applies in both directions. This hop has no rename.
  The only source-only block is `minecraft:dried_ghast`, so the down hop removes only the entry with
  this key.

Provenance: `black_box_confirmed` (`blocks.json` of both folders) for the blocks. TRN-NBT-005 gives
the rest. Kind: wire. Confidence: high.

### TR770-ITEM-006: Components in NBT

- **Observer:** the 1.21.5 client.
- **Scope:** each compound `components` of an item stack in NBT, for example in a hover, in a block
  entity and in an NBT predicate.
- **Behavior:** the down hop changes these values by `translation-nbt.md`, TRN-NBT-001 and
  TRN-NBT-003:
  1. In `minecraft:attribute_modifiers`, it removes each modifier whose `type` is a source-only
     attribute.
  2. In each component, a key of an item, a block, an entity type or a sound maps by section 4.
     The key of a sound with no substitute becomes the compound of the direct form.
  3. Each text maps by section 7.
  4. `minecraft:debug_stick_state` changes by TR770-ITEM-005, not by item 2.
- **Kept keys:** the keys `display` of a modifier, and `can_be_sheared` and `shearing_sound` of
  `minecraft:equippable` stay. The client of 770 ignores them. They add to no counter.
- **Up hop:** the client of 770 sends none of these keys back. The up hop adds none of them. In 771,
  the absent keys have the values of the persistent form in TR770-ITEM-002 and TR770-ITEM-003.
  Thus the network form and the NBT get the same value.
- **NBT predicate:** the rule applies also to the exact components and to the partial predicates of
  an item predicate. The item keys `items` of the predicate map by TR770-SUB-002.
- **Source-only attribute in a partial predicate:** the down hop removes the whole partial predicate
  `minecraft:attribute_modifiers` when it names a source-only attribute, in the network form and in
  NBT. It adds 1 to `degraded`. The server decides the result of the predicate, so the client only
  shows a wider condition.
- **Experiment, client join, 770 form:** the 1.21.5 client stays after a hover whose modifier has
  the key `display`, and after a hover whose equippable has the two new keys.
- **Experiment, client injection, source form:** the 1.21.5 client closes the session at a hover
  with a modifier of `minecraft:waypoint_transmit_range`.

Provenance: `black_box_confirmed` (client join, 770 form, client injection, source form) for the
keys, `design` for the map. Reason: a map of a key that the client ignores changes no result.
Kind: wire. Confidence: high.

---

## 9. Command tree

### TR770-CMD-001: Argument types

- **Observer:** the 1.21.5 client and a player.
- **Behavior:** the argument types of both versions have the same properties. Their ids map by a
  join by key.
- **Source-only types:**

| 771 type | Properties in 771 | 770 type |
|----------|-------------------|----------|
| `minecraft:hex_color` | none | `brigadier:string` with the property VarInt `0`, a single word |
| `minecraft:dialog` | none | `minecraft:resource_location`, which has no properties |

- **Resource arguments:** the three cases of `translation-777.md`, TR777-CMD-005, apply, with 770
  in place of 26.3. The held registries are the static registries of 770 and the 20 registries of
  TR770-CFG-002. `minecraft:dialog` is absent. In the vanilla tree, each resource argument is held.
- **Kept commands:** each command of the tree stays, also `dialog` and `waypoint`. The server parses
  the command.
- **Inline dialog:** the client shows the text of an inline dialog as an error, and it sends the
  command all the same.
- **Copy:** the queue copy applies section 9. The rules keep no state and add to no counter.
- **Experiment, command tree:** the two new types have no properties. The other nodes of both
  versions have the same type and the same properties.

Provenance: `black_box_confirmed` (command tree) for the types, `design` for the map. Reason: an
unknown type closes the session at the packet. The two types of 770 accept the same words. Kind:
wire. Confidence: high.

### TR770-CMD-002: Suggestions

- **Observer:** a player who types a command.
- **Difference:** in 770, the argument nodes of `minecraft:loot_table`, `minecraft:loot_predicate`
  and `minecraft:loot_modifier` have the flag `0x10` and the suggestion type
  `minecraft:ask_server`. In 771, they have neither. The client of 771 makes the suggestion itself.
- **Behavior:** the down hop adds the flag `0x10` and the type `minecraft:ask_server` to each
  argument node of these types when it has no suggestion type. It does the same for each node of
  TR770-CMD-001 with a source-only type.
- **Order:** in a node, the suggestion type is the last field, after the properties.
- **Request:** the client then sends `command_suggestion`, and the server answers with
  `command_suggestions`. The up hop and the down hop do not change the two packets, except the
  texts.
- **Experiment, command tree:** the flags and the types of the nodes in both versions.
- **Experiment, new features:** the 1.21.6 server answers a request for a loot table and for a
  dialog with the keys. It answers a request for a hexadecimal colour with example values.

Provenance: `black_box_confirmed` (command tree, new features) for the nodes and the answers,
`design` for the added type. Reason: with no suggestion type, the player of 770 gets no list.
Kind: semantic. Confidence: high.

### TR770-CMD-003: Restricted commands

- **Observer:** the 1.21.5 client.
- **Source form:** 771 adds the flag `0x20` to a node: the command needs a higher permission. The
  client of 771 uses it to warn the player before a click event runs the command.
- **Behavior:** the down hop clears the flag `0x20`. The other flags stay.
- **Count:** the change adds to no counter. The client of 770 never gives this warning.
- **Experiment, command tree:** 1.21.6 sets the flag on commands for operators. 1.21.5 never sets
  it.
- **Experiment, client join, 770 form:** the 1.21.5 client accepts a node with the flag and
  ignores it.

Provenance: `black_box_confirmed` (command tree, client join, 770 form) for the flag,
`documentation` for its meaning, `design` for the removal. Reason: the output then has only bits
that 770 defines. Kind: wire. Confidence: high.

---

## 10. Serverbound

### TR770-SB-001: Packets with the same body

- **Observer:** the 1.21.6 server.
- **Behavior:** each serverbound packet that no rule of this section names keeps its body. Its
  packet id maps by its name (TR770-GEN-001).
- **PLAY:** `accept_teleportation`, `block_entity_tag_query`, `bundle_item_selected`,
  `change_difficulty`, `chat_ack`, `chat_command`, `chat_command_signed`, `chat`,
  `chat_session_update`, `chunk_batch_received`, `client_command`, `client_tick_end`,
  `client_information`, `command_suggestion`, `configuration_acknowledged`,
  `container_button_click`, `container_close`, `container_slot_state_changed`, `cookie_response`,
  `custom_payload`, `debug_sample_subscription`, `edit_book`, `entity_tag_query`, `interact`,
  `jigsaw_generate`, `keep_alive`, `lock_difficulty`, `move_player_pos`, `move_player_pos_rot`,
  `move_player_rot`, `move_player_status_only`, `move_vehicle`, `paddle_boat`,
  `pick_item_from_block`, `pick_item_from_entity`, `ping_request`, `place_recipe`,
  `player_abilities`, `player_action`, `player_input`, `player_loaded`, `pong`,
  `recipe_book_change_settings`, `recipe_book_seen_recipe`, `rename_item`, `resource_pack`,
  `seen_advancements`, `select_trade`, `set_beacon`, `set_carried_item`, `set_command_block`,
  `set_command_minecart`, `set_jigsaw_block`, `set_structure_block`, `set_test_block`,
  `sign_update`, `swing`, `teleport_to_entity`, `test_instance_block_action`, `use_item_on` and
  `use_item`.
- **CONFIGURATION:** `client_information`, `cookie_response`, `custom_payload`,
  `finish_configuration`, `keep_alive`, `pong` and `resource_pack`.
- **Ids of effects:** `set_beacon` holds two optional ids of `minecraft:mob_effect`. The registry is
  equal in both versions.
- **Experiment, packet sweeps:** the servers of both releases accept the same bodies from the bot
  for the packets that it sends. `translation-770/README.md` names the inputs.

Provenance: `black_box_confirmed` (packet sweeps, client sneak) for the packets of the bot and for
`player_input`, `documentation` for the others. Kind: wire. Confidence: medium.

### TR770-SB-002: Sneak and player commands

- **Observer:** the 1.21.6 server, a player and each player that sees the player.
- **Layout:** `player_command` has the entity id (VarInt), the action (VarInt) and the jump power
  (VarInt) in both versions.
- **Actions:**

| Action | 770 | 771 |
|--------|-----|-----|
| press the sneak key | 0 | none |
| release the sneak key | 1 | none |
| leave the bed | 2 | 0 |
| start to sprint | 3 | 1 |
| stop to sprint | 4 | 2 |
| start the jump of a horse | 5 | 3 |
| stop the jump of a horse | 6 | 4 |
| open the inventory of a vehicle | 7 | 5 |
| start to fly with an elytra | 8 | 6 |

- **Behavior:** the up hop writes the action less 2 for the values 2 to 8.
- **Behavior:** the up hop does not send a `player_command` with the action 0 or 1. The packet adds
  to no counter, because the server makes the same result from `player_input` (TR777-GEN-004, step
  1).
- **Sneak by `player_input`:** the packet has one Byte of flags in both versions. The flag `0x20` is
  the sneak key. The client of 770 sends the packet for each change of a key, so the 1.21.6 server
  gets each sneak. The up hop does not change the packet.
- **Other values:** an action below 0 or above 8 is malformed wire (TR770-GEN-003).
- **Experiment, client sneak:** the 1.21.5 client sends `player_input` with the flag `0x20` when the
  player presses the sneak key, and with no flag when the player releases it. It sends the actions
  0 and 1 of `player_command` at the same time. For the sprint key, it sends the flags `0x41` and
  the actions 3 and 4.
- **Experiment, new features:** the player of the 1.21.6 server sneaks after `player_input` with the
  flag `0x20`, with no `player_command`.

Provenance: `black_box_confirmed` (client sneak, new features) for the two packets of the sneak,
`documentation` for the numbers of the other actions, `design` for the packets that the up hop
does not send. Kind: wire. Confidence: high.

### TR770-SB-003: Item stacks from the client

- **Observer:** a player in creative mode.
- **Behavior:** in `set_creative_mode_slot`, the up hop maps each item, each component type and each
  other id of a static registry by a join by key. Each item, block and entity type of 770 is also
  in 771.
- **Forms:** `minecraft:attribute_modifiers` and `minecraft:equippable` change by the item "Up hop"
  of TR770-ITEM-002 and TR770-ITEM-003. A sound changes by TR770-SUB-004, item "Up hop". The rule
  applies at each depth.
- **Substitutes:** a substitute stays the 770 item. A creative player who moves the substitute of a
  red harness puts a leather horse armour with a red colour on the server.
- **Lost values:** the server stack loses the values that the down hop removed. Examples are the
  display of a modifier and a shearing sound.
- **Shearing sound:** each `minecraft:equippable` that comes back has the shearing sound
  `minecraft:item.shears.snip`, in the network form and in NBT. This includes an equippable that the
  server had with no shearing sound or with another one. The hop does not keep the first value. It adds to no counter: the value is a field of the server (TR777-GEN-004, item "Same
  meaning", case 3), and the up hop removes nothing.
- **Result for a lock:** a lock can have a `minecraft:equippable` as an exact component. After a
  creative player moves the stack with the lock, only a key item with the shearing sound
  `minecraft:item.shears.snip` opens it. A key item that made the same round trip has this sound.
  A key item that kept another shearing sound does not open it.

Provenance: `black_box_confirmed` (`registries.json` of both folders for the keys,
`docs/spec/fixtures/item-component-absent-fields.json` for the absent shearing sound), `design` for
the map. Reason: the up hop cannot know the source of a stack, because a player can make the same
stack. Kind: wire. Confidence: high.

### TR770-SB-004: Hashed stacks of a container click

- **Observer:** a player.
- **Behavior:** the up hop changes each claim of `container_click` as `translation-claims.md`,
  TRC-CLM-002 to TRC-CLM-004, states. It maps the item id and each component type id by a join by
  key. It keeps each hash and each count.
- **No unsafe type:** no component type is unsafe at this hop (TRC-HOP-001). No value of 770 has the
  persistent form of a value of 771 that the down hop changes.
  - A value of 770 has no key `display`, `can_be_sheared` or `shearing_sound`.
  - A value of 770 has no source-only key and no new click event.
- **Hashes that differ:** these stacks give a claim that does not match. The server sends the slot
  again (TRC-CLM-005):
  - a stack of a source-only item;
  - a modifier with a display that is not `default`;
  - an equippable value with a new field that is not the default;
  - a text with a removed click event or a changed hover;
  - each component with a value that a substitute of section 4 changes.
- **Never-matching claim:** the up hop sends it only when it cannot map an id of the claim. Each id
  of the 770 registries maps.
- **Other fields:** the other fields of `container_click` do not change.

Provenance: `black_box_confirmed` (new features, `registries.json` of both folders) for the forms,
`design` for the claim. Reason: a kept hash that differs has the result of a never-matching claim,
and it never gives a false match. Kind: semantic. Confidence: medium.

### TR770-SB-005: Answer of known packs

- **Observer:** the 1.21.6 server, the 1.21.5 client and a user of the library.
- **Behavior:** as TR771-SB-003, with 771 and 770 in place of 772 and 771. The core pack of `1.21.5`
  becomes the core pack of `1.21.6`.

Provenance: `design`. Reason: TR777-CFG-001 gives the change of the version. Kind: wire. Confidence:
medium.

### TR770-SB-006: Packets that the client cannot send

- **Observer:** a player.
- **`change_game_mode`:** the client of 771 sends it for the game mode key of the debug keys. The
  client of 770 sends the chat command `gamemode` for the same keys. The up hop sends that command
  on with no change, and the player gets the same result.
- **`custom_click_action`:** the client of 770 has no dialog and no click event `custom`. It never
  sends the packet, and the up hop makes none (TR770-DLG-001, TR770-TXT-001).

Provenance: `documentation` for the use of the packets, `design` for the up hop. Kind: semantic.
Confidence: medium.

---

## 11. Degradations

Each row is a result that a 1.21.5 player sees, and the rule that states it.

| Result | Rule |
|--------|------|
| a server with a code of conduct refuses the player with a text | TR770-DLG-001 |
| a server that asks a question by a dialog before the join refuses the player with a text | TR770-DLG-001 |
| no dialog opens in play, and the pause screen has no button of the server | TR770-DLG-002, TR770-CFG-002 |
| a click on a text that opens a dialog or sends an id does nothing | TR770-TXT-001 |
| no locator bar shows | TR770-PLAY-002 |
| a happy ghast looks like a ghast, with no harness | TR770-SUB-003, TR770-ENT-003 |
| a player cannot steer a happy ghast and falls through its back | TR770-ENT-003 |
| a ghastling looks like a small ghast | TR770-ENT-004 |
| a dried ghast looks like a sniffer egg, and it shows no direction and no water | TR770-SUB-001 |
| a harness is a leather horse armour with a colour, and its tooltip shows the colour as a dye | TR770-SUB-002 |
| the new disc has the name and the model of the disc 13; its song has no sound and shows as a key | TR770-SUB-002, TR770-SUB-004 |
| some new sounds play as an older sound or do not play | TR770-SUB-004 |
| the volume slider of the interface has no result on a server sound | TR770-SUB-005 |
| the distance of the camera does not change | TR770-SUB-006 |
| the statistics have no distance by happy ghast, and a new item counts with its substitute | TR770-SUB-007 |
| the clouds of a custom dimension are at the height of 770 | TR770-CFG-003 |
| the tooltip shows a hidden modifier and does not show a replaced text of a modifier | TR770-ITEM-002 |
| an inline dialog in a command shows as an error, and the command runs | TR770-CMD-001 |
| a click on some stacks makes the server send the slot again | TR770-SB-004 |
| a creative player who moves a substitute puts the substitute on the server | TR770-SB-003 |
| a creative player who moves an equippable item sets its shearing sound to that of the shears | TR770-SB-003 |

---

## 12. Intentional deviations

None.

## 13. Unresolved

No question of this list blocks an implementation. Each rule stands with no answer.

- **Player on a happy ghast.** No run shows how often the server puts back a 1.21.5 player who
  walks into the back of a happy ghast that stays still (TR770-ENT-003).
- **Look of the ghastling.** The client accepts the scale. No run compares the look and the target
  box with those of a 1.21.6 client (TR770-ENT-004).
- **Numbers of the player commands.** The runs show the actions 0, 1, 3 and 4 of the 1.21.5 client.
  The other numbers are from the public documentation (TR770-SB-002). A run with a bed, a horse and
  an elytra on a server of each release can check them.
- **Packets that no run makes in both releases.** Their layout is from the public documentation:
  - clientbound: `block_event`, `delete_chat`, `disconnect` of PLAY, and in CONFIGURATION
    `cookie_request`, `keep_alive`, `ping`, `reset_chat`, `resource_pack_pop`,
    `resource_pack_push`, `store_cookie`, `transfer`, `custom_report_details` and `server_links`;
  - serverbound: the packets of TR770-SB-001 that the bot of the sweeps does not send, for example
    `edit_book`, `set_beacon` and `sign_update`.
- **Hash values of a claim.** No run compares the hash of a component between the two versions
  (TR770-SB-004). A run with `container_click` for each release can check it.
