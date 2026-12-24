# Translation between 1.21.10 and 1.21.8: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states one hop of the translation chain. The source version is 1.21.10, with
protocol version 773. The target version is 1.21.8, with protocol version 772. Protocol 773 is
also the protocol of 1.21.9, and protocol 772 is also the protocol of 1.21.7.

The login is in `login.md`. The model of a hop is in `translation-777.md`. This document states
the translation of the CONFIGURATION and PLAY states and of the chunk data for this hop. It
states only what a client of 772, a player or a user of the library can see.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **clientbound**, **serverbound**: as `login.md`, section 0.1, defines
  them.
- **Source version**: 1.21.10, protocol 773. The hop gets each clientbound packet in the form of
  this version.
- **Target version**: 1.21.8, protocol 772. The hop writes each clientbound packet in the form of
  this version, and reads each serverbound packet in this form.
- **Down hop**: the change of a clientbound packet from the source form to the target form.
- **Up hop**: the change of a serverbound packet from the target form to the source form.
- **Key**: the identifier of a registry entry, for example `minecraft:snowball`.
- **Join by key**: a map of ids between the two versions. It maps the id of an entry to the id
  of the entry with the same key. The renamed keys of TR772-GEN-003 count as the same key.
- **Source-only key**: a key that a registry of the source version has, and the same registry of
  the target version does not have.
- **Substitute**: the key of the target version that the down hop uses for a source-only key
  (section 3).
- **Counter** and **counted degradation**: as `translation-777.md`, section 0.1, defines them.
  TR777-GEN-004 of that document gives the counter of each counted degradation of this document.
- **Body**: the data of a registry entry in the registry data packet, as `registry.md` states it.
- **Claim**, **never-matching claim**, **unsafe type** and **false match**: as
  `translation-claims.md`, section 0.1, defines them.
- **NPC**: a player entity that no client controls. The hop spawns it on the client of 772 to show
  a mannequin (TR772-EMU-002).
- **Queue copy**, **writer copy** and **reader copy**: the three copies of the transform of a
  session (TR772-GEN-004). Each copy has its own state.
- **Packet of the writer copy**: a clientbound packet that the writer copy handles, and the queue
  copy does not handle (TR772-GEN-004).

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". A fact that comes from an artefact of section 0.3 has the
label `black_box_confirmed`. A fact that an experiment of section 0.3 shows has the same label,
and the rule names the experiment. A rule with the label `design` states a translation choice. The
reference has no translation, so such a rule is never a deviation.

### 0.3 Artefacts cited

- `assets/mcrs/protocol_translation/773/` and `assets/mcrs/protocol_translation/772/`: the version reports of each version.
  - `registries.json`: the entries of each static registry, in id order.
  - `packets.json`: the packet names of each state and direction, in id order.
  - `blocks.json`: the blocks, their first state, their default state and their properties.
  - `item_defaults.json`: the default components of each item.
  - `data_registries.json`: the names of the data registries with elements, from the data pack
    report. The data generator of 1.21.8 and that of 1.21.10 both write this report.
  - `schema.json`: the protocol, the release, the world version and the hashes of the reports.
- The version report of 1.21.8 and the version report of 1.21.10. They are not in the repository.
  Their data pack reports give the registries of each version. Their command reports give the
  resource arguments of each vanilla command tree. No report marks a registry as synchronized.

The experiments below run the releases 1.21.8 and 1.21.10 with the tools of `README.md`, section
"Experiments". They use `run.sh`, `bot.py` and `decode.py` of
`tools/vanilla-server/experiments/translation-776/`. Give `run.sh` the release 1.21.8 for protocol
772 and 1.21.10 for protocol 773. The inputs of each experiment are in
`tools/vanilla-server/experiments/translation-772/`, and its `README.md` gives the command of each
experiment. A rule cites an experiment by its name. To compare two captures, decode each with
`decode.py` and compare the bodies of each packet name with the report `body`.

- **Server capture:** run `run.sh` for each release. The bot sends `client_information` with the
  right main hand. The console does these steps:
  1. It sets the world border to 200, and then to 100 in 10 seconds.
  2. It sets the world spawn to 3, −60, 4 with the yaw 45. For 1.21.10, it also gives the pitch
     30.
  3. It rotates the bot to the yaw 30 and the pitch 40. Then it rotates the bot by `~10 ~-5`.
  4. It summons an arrow and a snowball with no gravity. Their motions are (1, 0.5, −5) and
     (0.25, −0.125, 2).
  5. For 1.21.10, it sends each particle of the table of TR772-SUB-006 one time with options. It
     sends `dragon_breath`, `effect` and `instant_effect` also one time with no options. The
     command rejects `flash` with no colour, so `flash` has only the run with options.
  6. It summons an item display with the context `fixed` and an allay. For 1.21.10, it also
     summons an item display with the context `on_shelf`, a weathered copper golem and a
     mannequin. The mannequin has the profile name `Steve`, the left main hand, the cape hidden,
     `immovable` and the description `Hi`.
  7. It adds 7 experience points and an absorption effect to the bot.
  8. It sends texts with `tellraw`: a text with a style, a translation and a key bind. For 1.21.10,
     it also sends a sprite `block/stone` and the head of the profile name `Steve`.
  9. It gives the bot a player head with a profile name, and for 1.21.10 one with a texture. It
     gives a spawn egg with entity data, a spawner with block entity data, a fish bucket with
     bucket entity data and a stone with custom data. It reads the inventory with `data get`.
  10. It summons a TNT with the fuse 0 near the bot.
- **Shoulders:** write a player file for the bot with the creative mode and a parrot on each
  shoulder, with the variants 2 and 4. Run `run.sh` for each release. The console summons arrows
  with the motions (0.0001, −0.0001, 0.00019) and (3.9, −3.95, 0.3).
- **Debug sample:** run `run.sh` for each release, with the bot as an operator. The 1.21.8 bot
  sends one `debug_sample_subscription` for the tick time at second 5, and stays for 160 seconds.
  The 1.21.10 bot sends `debug_subscription_request` with `minecraft:dedicated_server_tick_time` at
  second 5, and with an empty set at second 25.
- **Code of conduct:** run `run.sh` for 1.21.10 with `enable-code-of-conduct=true` in the server
  properties and the file `codeofconduct/en_us.txt` in the folder of the server. The bot answers with
  `accept_code_of_conduct`. In a second run, the bot sends no answer and stays for 20 seconds.
- **Summon sweep:** run `run.sh` for each release with `commands-summon-all.txt`. Run it again with
  a script that summons mobs with a value that is not the default for each variant, villager
  data, painting, block state, item, particle and pose. A third script summons a cat with the
  variant `jellie` and a collar colour, and a pig and a sniffer with a mob effect. For each entity
  type and index, compare the serializer id in both releases.
- **Pack load:** start the server of a release with one data pack, and read the log. The packs
  are these:
  1. a jukebox song with an extra field `mcrs_extra`;
  2. a jukebox song with the sound key `minecraft:block.shelf.place_item`, which only 773 has;
  3. the same song with the direct form `{sound_id: "minecraft:block.shelf.place_item"}`;
  4. an enchantment with a condition `minecraft:entity_properties` on the entity `target_entity`;
  5. an enchantment with a condition `minecraft:location_check` on the block tag
     `#minecraft:lightning_rods`.
- **Client join:** run `run.sh` for 1.21.8 with the vanilla client of 1.21.8. The world has a data
  pack with the packs 3 and 5 of the pack load. The pack also defines the block tag
  `minecraft:lightning_rods`. The client stays for 10 seconds and leaves.
- **Dig:** run `run.sh` for each release with the bot in the survival mode and an empty hand. The
  bot stands on the ground. It sends the start and the stop of a dig at the same time, for one
  block next to it. The server breaks the block when its own progress is full, and sends
  `block_update`. In 1.21.10, the bot digs a copper chest, a copper golem statue and an oak shelf.
  In 1.21.8, it digs a chest, a copper block and oak planks.
- **Survival run:** run `run.sh` for each release with the player file of the shoulders
  experiment. The console makes a floor of stone and puts three stone blocks next to the bot. It
  sets the survival mode. For 1.21.10, the bot holds a copper pickaxe, then a stone pickaxe, then
  an iron pickaxe, and digs one of the three blocks with each, as in the dig experiment. The bot
  stays on the ground. Then the console of 1.21.10 sends the texts
  `{text: "t", sprite: "block/stone"}`, `{text: "t", player: {name: "Steve"}}` and
  `{translate: "t", sprite: "block/stone"}` with `tellraw`. In both releases, the console then
  gives the bot 1 damage, and the parrots leave the shoulders.
- **Item patch:** run `run.sh` for 1.21.8 with the vanilla client of 1.21.8 in the survival mode,
  and with `inject.py` of `translation-776/` between the client and the server. When the client
  sends the chat text `slot`, `inject.py` sends `container_set_slot` for the container 0 and the
  slot 36. The stack is 1 stone. Its patch adds `minecraft:max_stack_size` with the value 64, and
  removes `minecraft:custom_name`. The client opens its inventory and clicks the slot 36. Read
  the carried stack in the `container_click` of the client.
- **Packet sweep:** run `run.sh` for each release, three times.
  1. The console sends titles, a scoreboard objective and score, a team, the center and the
     warnings of the world border, a mob effect and its removal, a sound and a stop of sounds. It
     summons a pig on a leash of the bot, and the bot rides the pig and gets off. It changes the
     biome of an area and the text of a sign. It gives a recipe and takes it. It rotates the bot
     to face a point, and shows and clears a dialog. The bot spectates the pig. The bot goes to the
     nether and back, is killed and is transferred.
  2. The console says a text, reloads the data packs, and damages the bot by the pig. The bot
     asks for its statistics, asks for the suggestions of a command and sends a ping.
  3. A second bot joins. The bot uses a furnace and a sign, swings its arm and starts a dig.
     Then the console removes the furnace.
  4. The bot is an operator in the survival mode. It uses a written book, an ender pearl and an
     empty map. It opens an advancement tab, asks for the data of its own entity, sends a chat
     text and uses a furnace. The console rotates an armour stand, and puts a stone in the hotbar
     and a dirt on the cursor of the bot.
- **Second packet sweep:** run `run.sh` for each release with the experimental pack
  `minecart_improvements` on. The bot is an operator in the survival mode. Do these steps:
  1. Summon a villager with one trade, a tame horse, an oak boat and a sheep. Put a dispenser
     with shears in front of the sheep.
  2. Put a test instance block next to the bot. Summon a minecart with a motion on a line of rails.
  3. Power the dispenser. Summon a fireball with a motion and an acceleration power.
  4. The bot uses the villager and closes the trade screen.
  5. The bot uses the horse while it sneaks, and closes the screen of the horse.
  6. Put a stone on the cursor of the bot. The bot closes its inventory.
  7. The bot has no ingredients. It asks for the placement of three recipes in its inventory.
  8. The bot rides the boat and sends a move of the boat to a point 40 blocks away.
  9. Teleport the boat with the bot in it.
  10. Set the creative mode. The bot asks for the status of the test instance block.
- **Client injection:** run `run.sh` for each release with the vanilla client of that release.
  Put the injector `inject-log.py` of `translation-772/` between the client and the server. Do
  these steps:
  1. The client sends one chat marker for each packet of the list below.
  2. For each marker, the injector sends the packet to the client, and then a `ping` with a new
     id.
  3. The injector keeps the answers `pong`, `cookie_response`, `resource_pack` and
     `configuration_acknowledged` from the server. Its log shows each answer.

  The packets have the same bytes for both clients. Each list has at least one entry, and each
  optional value is present:
  1. `store_cookie` with the key `mcrs:k` and a payload of 3 bytes;
  2. `cookie_request` with the same key;
  3. `custom_chat_completions` with the action that adds, and two entries;
  4. `custom_report_details` with two entries;
  5. `server_links` with a link of the known type `announcements` and a link with a text label;
  6. `tab_list` with a string header and a compound footer with a style;
  7. `set_chunk_cache_radius` with the value 5;
  8. `set_simulation_distance` with the value 6;
  9. `resource_pack_push` with `required` false and a prompt;
  10. `resource_pack_pop` with the UUID of that pack;
  11. `custom_payload` on the channel `minecraft:brand`;
  12. `start_configuration`. After it, the injector holds each packet of the server.

  Run the client of each release two more times. In the second run, the injector sends `ping`
  and then `tab_list` with one extra byte, as a control. In the third run, it sends `delete_chat`
  with a full signature and then `ping`. Then it sends `delete_chat` with the index 0
  of the signature cache of the client.
- **Block facts:** run the golden `block_facts` of `tools/vanilla-oracle/older-release/run.sh`
  for 26.1.2. This is the oldest release that the tool runs. The input has one state of each 773
  block of TR772-SUB-001, and the state of its substitute on the next line.
- **Predicate form:** run `run.sh` for each release with `commands-predicate.txt`. The console
  gives the bot two stones with block predicates. Then it sends a text with a `show_item` hover and
  a text with a `show_entity` hover with `tellraw`. On 1.21.10, it also sends a `show_item` hover of
  a player head with a skin patch, and gives a stone with a `minecraft:container` predicate. Compare the bodies of `container_set_slot`
  and `system_chat`.
- **Reports:** make the version report of 1.21.8 and of 1.21.10 with the data generator of each
  server jar. Compare the registries of the two data pack reports. Compare each resource argument
  of the two command reports.
- **Component forms:** run `run.sh` for each release with `commands-components.txt`. Before each
  `give`, the console clears the inventory of the bot. After each `give`, it reads the inventory
  with `data get`. The stacks have these components:
  1. `minecraft:lock` with `items`, `count`, `components` and the partial predicate
     `minecraft:damage`; with an item tag; with a list of two items; with a partial predicate
     `minecraft:container`; with the data component type `minecraft:custom_name` as a key of
     `predicates`;
  2. `minecraft:bees` with one bee, with and without the key `id` in its entity data;
  3. `minecraft:blocks_attacks` with four damage reductions, of a tag, of one key, of a list and
     of no type, and with `bypassed_by`;
  4. `minecraft:charged_projectiles` with two stacks, and in a last `give` with 1025 stacks;
  5. `minecraft:map_color`;
  6. `minecraft:trim` with a direct material, one time with the key `override_armor_assets` and
     one time with the key `overrides`;
  7. `minecraft:provides_trim_material` with a direct material, and with the key `palette_id`;
  8. `minecraft:instrument` with a direct instrument, with and without `durability_damage`.

  Compare the stacks of `container_set_slot` of the two captures, and the results of `data get`.
- **Component sweep:** run `run.sh` for each release with `commands-component-sweep.txt`. The sweep
  takes each component type of 772 with a sample in
  `docs/spec/fixtures/item-component-samples.json`. For each type, the console clears the
  inventory and says the name of the type. Then it gives one stone with the sample, and reads the
  inventory with `data get`. The sweep has 93 types. The fixture has no sample for
  `minecraft:creative_slot_lock`, `minecraft:map_color` and `minecraft:map_post_processing`.
  Compare the stack of each type in `container_set_slot` of the two captures, and the results of
  `data get`. The second part, `commands-component-sweep-2.txt`, gives a valid value for each
  sample that both releases reject. It also gives `minecraft:creative_slot_lock` and
  `minecraft:map_post_processing`.
- **Lock injection:** run `run.sh` for 1.21.8 as in the team injection, with `inject-lock.txt`. At
  the first marker, the injector sends `container_set_slot` with a stone whose
  `minecraft:lock` has the item `minecraft:copper_nugget`, and then a `ping`. At the second marker,
  it sends a `ping`. The control run with `inject-lock-control.txt` sends the same slot with
  `minecraft:iron_nugget`.
- **Hover injection:** run `run.sh` for 1.21.8 with the vanilla client of 1.21.8,
  `client-input-hover.txt` and no frame tee. The client sends the chat markers `ok`, `alive`, `bad`
  and `after`. At `ok`, the injector sends two `system_chat` packets with a `show_item` hover: a
  stone, and a stone with `minecraft:unbreakable`. At `bad`, it sends one `system_chat` with a
  hover of a stone and one bad component. Do one run with each file:
  1. `inject-hover-type.txt`: `minecraft:max_stack_size` with an empty Compound, a wrong tag type;
  2. `inject-hover-key.txt`: the component type `minecraft:no_such_type`, which 772 does not have.
- **UUID form:** run `run.sh` for each release with `commands-uuid.txt`. The console sends three
  texts with a `show_entity` hover with `tellraw`. The `uuid` of the first is an Int array of four
  Ints, of the second a String in the hyphenated form, and of the third an Int array of three Ints.
  Compare the bodies of `system_chat`, and read the server log.
- **Saved components:** run `run.sh` for 1.21.8 as in the team injection, with
  `inject-saved.txt`. `frames.py` writes each file of this experiment. At each marker, the
  injector sends one packet and then a `ping`:
  1. `container_set_slot` with a stone with `minecraft:recipes` `["mcrs:none"]`;
  2. the same with `minecraft:container_loot` `{loot_table: "mcrs:none"}`;
  3. the same with `minecraft:intangible_projectile`;
  4. the same with `minecraft:map_decorations` with the type `minecraft:target_x`;
  5. the same with `minecraft:debug_stick_state` `{"minecraft:oak_log": "axis"}`;
  6. `system_chat` with a `show_entity` hover with `uuid` as an Int array of four Ints;
  7. the same with `uuid` as a String in the hyphenated form.

  Do one more run with each of these files. Each file sends one packet between two pings:
  1. `inject-uuid-short.txt`: a `show_entity` hover with `uuid` as an Int array of three Ints;
  2. `inject-decoration-key.txt`: `minecraft:map_decorations` with the type `mcrs:none`;
  3. `inject-debug-key.txt`: `minecraft:debug_stick_state` `{"minecraft:copper_chest": "facing"}`;
  4. `inject-debug-property.txt`: `minecraft:debug_stick_state` `{"minecraft:stone": "axis"}`.
- **Value forms:** run `run.sh` for 1.21.8 as in the team injection, with `inject-forms.txt`. At
  each marker, the injector sends one packet and then a `ping`:
  1. `container_set_slot` with a stone with a lock whose `items` is a list with
     `minecraft:iron_nugget` two times;
  2. `system_chat` with a `show_entity` hover with `uuid` `0000000A-000b-00Cd-0000-0000000000eF`;
  3. the same with `uuid` as a List of the four Ints 1, 2, 3 and 4.
- **Lock tag:** run `run.sh` for 1.21.8 as in the team injection, with `inject-lock-tag.txt`. At
  each marker, the injector sends a stone with a lock and then a `ping`. The `items` of the first
  lock is the tag `#minecraft:planks`, and that of the second lock is the tag `#mcrs:none`.
- **Team capture:** run `run.sh` for 1.21.8 with `commands-team.txt`. The console adds the team
  `mcrs.npc`, sets its name tag visibility and its collision rule to `never`, and adds the bot.
- **Team injection:** run `run.sh` for 1.21.8 with the vanilla client of 1.21.8 and `inject-log.py`.
  At each of two chat markers, the injector sends `set_player_team` that adds the team `mcrs.npc`
  with the name `npc-00000001`, and then a `ping`. The bytes of the team packet come from the team
  capture.
- **Unknown keys:** run `run.sh` for 1.21.8 as in the team injection, with `inject-unknown.txt`.
  At the first marker, the injector sends `player_info_remove` with a UUID that the client does
  not have, and then a `ping`. At the second marker, it sends `container_set_slot` with the
  `minecraft:container` predicate of the predicate form run, and then a `ping`. The control run
  with `inject-unknown-control.txt` sends the same slot with `minecraft:iron_nugget`.
- **Body forms:** run `forms.sh` of `tools/vanilla-server/experiments/translation-773/` for 1.21.8
  and for 1.21.10, as `translation-773.md`, section 0.3, states. Compare the entries that each
  loader rejects. Compare the biomes and the dimension types of the built-in data packs of the two
  server jars.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TR772-GEN` | the general rules of the hop |
| `TR772-CFG` | the CONFIGURATION state: known packs, registries, bodies, tags |
| `TR772-SUB` | the substitutes of source-only keys |
| `TR772-CHK` | the chunk data |
| `TR772-PLAY` | the PLAY packets, clientbound |
| `TR772-ENT` | entity types and entity data |
| `TR772-TXT` | text components |
| `TR772-ITEM` | item stacks and their components |
| `TR772-CMD` | the command tree |
| `TR772-SB` | the serverbound packets |
| `TR772-EMU` | an emulation: the hop sends a packet that the source did not send |

An emulation rule is in the section of its subject.

### 0.5 Scope

In scope: each packet of the CONFIGURATION and PLAY states in both directions of this hop.

Out of scope: the handshake and LOGIN (`login.md`), the frame format (`compression.md`), the other
hops, and a server of 772 with a client of 773.

---

## 1. General rules

### TR772-GEN-001: Chain of hops

- **Observer:** a user of the library.
- **Behavior:** the native server has protocol 778. A session of protocol N applies each down hop
  from 778 to N in order. Each hop takes the output of the hop above it.
- **Behavior:** the session applies each up hop from N to 778 in the reverse order.
- **Behavior:** this document states one hop, from 773 to 772. The hop above it is in
  `translation-773.md`. This hop is the lowest hop. No session has a protocol below 772.
- **Behavior:** a plugin sees no protocol version. It sends the same packets to each client.

Provenance: `design`. Reason: an owner decision makes the plugins independent of the version.
Kind: semantic. Confidence: high.

### TR772-GEN-002: Packet ids

- **Observer:** the client of 772.
- **Behavior:** the hop finds each packet by its name in the packet table of its version. A
  packet with the same name in both tables keeps its body, except where a rule of this document
  changes it.
- **Changes of the tables:**
  - CONFIGURATION, clientbound: 773 adds `minecraft:code_of_conduct` at `0x13` (TR772-EMU-001).
  - CONFIGURATION, serverbound: 773 adds `minecraft:accept_code_of_conduct` at `0x09`.
  - PLAY, clientbound: 773 adds `minecraft:debug/block_value`, `minecraft:debug/chunk_value`,
    `minecraft:debug/entity_value` and `minecraft:debug/event` at `0x1A` to `0x1D`, and
    `minecraft:game_test_highlight_pos` at `0x27`. Each later id differs (TR772-PLAY-006).
  - PLAY, serverbound: `minecraft:debug_sample_subscription` of 772 and
    `minecraft:debug_subscription_request` of 773 have the same id, `0x16` (TR772-SB-001).

Provenance: `black_box_confirmed` (`packets.json` of both versions). Kind: wire. Confidence: high.

### TR772-GEN-003: Ids of registry entries

- **Observer:** the client of 772.
- **Behavior:** each field that carries the numeric id of an entry of a static registry maps the
  id by a join by key. This applies in each packet, item stack, entity data value and particle.
- **Behavior:** a source-only key maps by section 3.
- **Rename:** the key `minecraft:iron_chain` of 773 is the key `minecraft:chain` of 772. This
  applies to the block and to the item, in both directions.
- **Registries with changed ids:**

| Registry | Entries, 773 to 772 | Source-only keys, rename excluded | Shifted ids |
|----------|---------------------|-----------------------------------|-------------|
| `minecraft:block` | 1166 to 1105 | 61 | 925 |
| `minecraft:item` | 1488 to 1416 | 72 | 1110 |
| `minecraft:entity_type` | 153 to 151 | 2 | 124 |
| `minecraft:sound_event` | 1771 to 1728 | 43 | 1654 |
| `minecraft:particle_type` | 115 to 114 | 1 | 109 |
| `minecraft:block_entity_type` | 49 to 47 | 2 | 7 |

- **Block states:** 773 has 29671 block states, and 772 has 27946. TR772-SUB-001 maps them.
- **Equal registries:** `minecraft:data_component_type`, `minecraft:menu`, `minecraft:potion`,
  `minecraft:mob_effect`, `minecraft:custom_stat`, `minecraft:stat_type`, `minecraft:fluid` and
  `minecraft:command_argument_type` are equal in both versions.
- **Registries with no form in 772:** `minecraft:debug_subscription`,
  `minecraft:incoming_rpc_methods` and `minecraft:outgoing_rpc_methods`.
- **Postcondition:** the down hop never sends an id that the target version does not have.

Provenance: `black_box_confirmed` (`registries.json` and `blocks.json` of both versions) for the
tables, `design` for the map. Kind: wire. Confidence: high.

### TR772-GEN-004: A rule for each packet

- **Observer:** a user of the library.
- **Behavior:** each clientbound packet of 773 has one of four rules for 772. The rules are the
  same body, a changed body, an emulation and a counted degradation.
- **Behavior:** each serverbound packet of 772 has the same body or a changed body. TR772-EMU-001
  ends the session at one serverbound packet, and it sends no packet to the server for it. This is
  the only exception.
- **Behavior:** the hop never drops a packet with no count. A counted degradation is the minimum.
  The counters are those of `translation-777.md`, TR777-GEN-004, item "Older hops": a counted
  degradation adds 1 to `dropped` when the hop does not deliver the packet, and 1 to `degraded` in
  each other case. The table "Counted cases" below gives each case of this hop.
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
  PLAY in the writer copy. A hop above can add a packet for its own rules.
  - `add_entity`, `remove_entities`, `set_entity_data` and `set_equipment`;
  - `rotate_head`, `move_entity_pos`, `move_entity_pos_rot`, `move_entity_rot`,
    `entity_position_sync` and `teleport_entity`;
  - `bundle_delimiter`.
- **Each hop:** when one hop of the route handles a packet in its writer copy, each hop of the route
  handles that packet in its writer copy.
- **Equipment:** in the writer copy, the rule of `translation-775.md` for the stacks of
  `set_equipment` reads the ids of the default patches. That value is a fact from the queue copy to
  the writer copy, by section "Facts between the copies of a transform" of RFD 59.
- **Other records:** the writer copy also gets each packet that is not a packet of the writer
  copy, in the form of the client of the session and in the order of the wire. It does not change
  such a packet. A rule of
  this hop reads only two facts from these packets: the entity id of the player in `login`, and the
  change to CONFIGURATION at `start_configuration`. No hop of the route changes these two facts.
  Before `login` and before `start_configuration`, the writer copy can add clientbound packets of
  PLAY (TR772-EMU-002).
- **Direction of an output:** the queue copy and the writer copy write clientbound packets. The
  reader copy writes only serverbound packets. No value goes from the reader copy to the other
  copies, so no rule of this hop answers a serverbound packet with a clientbound packet.
- **Clock:** no rule of this hop needs a clock.
- **State of the hop:** for each session, each copy keeps these values. Each value comes from an
  earlier packet of the session that the same copy handled.

| Copy | Value | Rule |
|------|-------|------|
| queue copy | the kept rotation of the player | TR772-PLAY-004 |
| writer copy | the kept type of each entity id | TR772-ENT-006 |
| writer copy | for each NPC: its profile, its position, its rotation, the last value of each entity data index and of each equipment slot | TR772-EMU-002 |
| writer copy | the held packets of an NPC spawn, and whether a bundle is open | TR772-EMU-002 |
| writer copy | whether the client has the team of the NPCs | TR772-EMU-003 |
| reader copy | no value | none |

- **Counted cases:** each row is a case of this document, with its counter and its unit.

| Rule | Case | Counter | Unit and condition |
|------|------|---------|--------------------|
| TR772-CFG-003, rule 2 | an effect of an enchantment with the entity target `target_entity` or `interacting_entity` | `degraded` | each effect |
| TR772-CFG-004 | the tags of a registry that 772 does not have | `pruned` | each registry |
| TR772-CFG-004 | a tag entry with a source-only key | `pruned` | each entry |
| TR772-SUB-002 | a block entity of the type `minecraft:shelf` or `minecraft:copper_golem_statue` in the chunk data | `degraded` | each block entity |
| TR772-SUB-002 | `block_entity_data` of the type `minecraft:shelf` or `minecraft:copper_golem_statue` | `dropped` | each packet |
| TR772-SUB-006 | the options of `dragon_breath`, `effect`, `instant_effect` and `flash` | `degraded` | each particle with options |
| TR772-SUB-007 | an entry of `award_stats` with a source-only value | `degraded` | each entry |
| TR772-PLAY-003 | the block particles of `explode` | `degraded` | each packet with a list of block particles that is not empty; the radius and the block count add nothing |
| TR772-PLAY-004 | a relative yaw or pitch of `player_rotation`, written from the kept rotation | `degraded` | each packet with a relative value |
| TR772-PLAY-005 | the dimension and the pitch of `set_default_spawn_position` | `degraded` | each packet |
| TR772-PLAY-006 | `debug/block_value`, `debug/chunk_value`, `debug/entity_value`, `debug/event` and `game_test_highlight_pos` | `dropped` | each packet |
| TR772-ENT-004 | the display context 9 | `degraded` | each value |
| TR772-ENT-005 | `set_entity_data` with no index that stays | `dropped` | each packet; its removed indices add nothing |
| TR772-ENT-006 | `set_entity_data` for an id with no kept type, with an index of 15 or more | `dropped` | each packet |
| TR772-ENT-006, TR772-EMU-002 | `add_entity` of a mannequin over the limit of kept ids | `dropped` | each packet |
| TR772-EMU-002 | index 18, "immovable", and index 19, the description, of a mannequin | `degraded` | each value `true` of index 18, and each present description |
| TR772-EMU-003 | `set_player_team` of the server for the team `mcrs.npc` | `dropped` | each packet |
| TR772-TXT-001 | an object content | `degraded` | each content |
| TR772-ITEM-001 | the skin patch of `minecraft:profile` | `degraded` | each profile with a present field in its skin patch |
| TR772-ITEM-003 | a component `minecraft:entity_data` or `minecraft:block_entity_data` with no 773 form, in a stack from the client | `pruned` | each component |
| TR772-ITEM-003 | an occupant of `minecraft:bees` with no 773 form, in a stack from the client | `pruned` | each occupant |
| TR772-ITEM-005 | a component `minecraft:lock` with no 772 form | `degraded` | each component |
| TR772-ITEM-005 | a lock with no 772 form in an exact component list, or in a compound `components` of an item predicate or of a stack in NBT | `degraded` | each lock |
| TR772-TXT-002 | a key of a compound `components` in a hover, with a value that has no 772 form | `degraded` | each key that is not a lock; a key with the prefix `!` adds nothing |
| TR772-TXT-002 | a hover whose `id`, `count` or `uuid` has no 772 form | `degraded` | each hover; its values add nothing |
| TR772-ITEM-007 | an entry of `minecraft:debug_stick_state` with a source-only block key | `degraded` | each entry |

- **Other counters:** these cases add to the other counters of TR777-GEN-004.

| Rule | Case | Counter |
|------|------|---------|
| TR772-EMU-001 | `code_of_conduct`, sent as `show_dialog` | `emulated` |
| TR772-EMU-002 | the spawn of a mannequin, sent as an NPC | `emulated` |
| TR772-ENT-006 | a spawn over the limit of kept ids | `entity_cap_reached` |
| `translation-claims.md`, TRC-CLM-004 | a never-matching claim that the up hop makes | `resynced` |

- **No count:** each other change of this hop adds to none of `dropped`, `degraded` and `pruned`.
  Examples are each substitute of section 3 (TR777-GEN-004, step 5) and the values of a copper
  golem that TR772-ENT-005 removes. These values go with the source-only key.
- **Untranslatable value:** a rule can meet a value that it cannot map. Then the server closes the
  session as an internal close (`login.md`, LOGIN-OTH-005).
- **Malformed wire:** a serverbound packet that does not decode in the form of 772 closes the
  session as a protocol close. The text is that of each decode error of a serverbound packet
  (`nbt-quota.md`, NBQ-REF-002).
- **Complete tables:** each source-only key of the registries of TR772-GEN-003 has a substitute or
  a rule of section 3. A new version report with a source-only key that has neither is an error
  before the translation starts.

Provenance: `design`. Reason: an owner decision forbids a silent drop. The counters follow
TR777-GEN-004. The copies and the state follow section "Facts between the copies of a transform"
of RFD 59. The entity packets and the bundles reach only the writer copy, so the state of the NPCs
is in that copy. Kind: semantic. Confidence: high.

---

## 2. Configuration

### TR772-CFG-001: Known packs

- **Observer:** the client of 772.
- **Behavior:** the version of the core pack of the game is the name of the game version. Thus a
  client of 1.21.8 never has the core pack of 1.21.10.
- **Behavior:** the server sends the body of each entry of each synchronized registry. It does not
  use a known pack for the target version.
- **Experiment, server capture:** in `select_known_packs`, the server of 1.21.8 offers the pack
  `minecraft:core` with the version `1.21.8`. The server of 1.21.10 offers it with `1.21.10`.
- **Experiment, client join:** the client of 1.21.8 answers with the pack of version `1.21.8`.

Provenance: `black_box_confirmed` (server capture, client join) for the pack version, `design` for
the full bodies. Reason: the down hop changes some bodies (TR772-CFG-003). Kind: wire. Confidence:
high.

### TR772-CFG-002: Synchronized registries

- **Observer:** the client of 772.
- **List of 772:** the synchronized registries of 772 are the 21 registries of
  `translation-773.md`, TR773-CFG-002, in the same order. No report of the data generator marks a
  registry as synchronized, so this rule gives the list. The list is not taken from
  `data_registries.json`, because that file also names registries that the server does not send.
- **No change:** the down hop removes no registry data packet and adds none. Each registry keeps
  its entries in the same order. Thus the id of each entry does not change.
- **Data registries:** the data registries of 772 are the names of
  `assets/mcrs/protocol_translation/772/data_registries.json`. The data pack report of 1.21.8 gives
  this file, as for each other version. TR772-CMD-001 reads it.
- **Behavior:** the client of 772 decodes each body by the form of 772. It ignores a field that
  this form does not have. A reference by key to an entry of a static registry must name a key of
  772. Another key, or a body that does not decode, stops the configuration with an error.
- **Tag of a body:** a body can name a tag that 772 does not have. The client of 772 accepts it when
  the update tags packet of the same configuration has that tag.
- **Experiment, server capture:** both servers send 21 registry data packets in the same order.
  Each packet has the same keys in the same order. The component forms experiment shows the same
  21 names, the same order and the same entries.
- **Experiment, reports:** the data pack reports of 1.21.8 and 1.21.10 have the same 42 data
  registries with elements. These are the names of `773/data_registries.json`.
- **Experiment, pack load:** the server of 1.21.8 loads pack 1 and enables it. It rejects pack 2,
  because it has no element of that key in `minecraft:sound_event`.
- **Experiment, client join:** the server of 1.21.8 sends the enchantment of pack 5 in a registry
  data packet. The tag `minecraft:lightning_rods` comes later, in the update tags packet. The client
  of 1.21.8 enters the PLAY state and leaves with no error.

Provenance: `black_box_confirmed` (server capture, component forms, reports, pack load, client
join). The loader of a data pack in 1.21.8 is the observer of an unknown field and of an unknown
key. `design` for the source of each list. Kind: client agreement. Confidence: medium.

### TR772-CFG-003: Changes of a body

- **Observer:** the client of 772.
- **Behavior:** the down hop changes each body by these rules.
  1. **Source-only sound:** a sound key of TR772-SUB-005 maps to its substitute. Another
     source-only sound key becomes the direct form of a sound event: a compound with the key and
     no range.
  2. **Entity target of a condition:** 773 adds the entity targets `target_entity` and
     `interacting_entity` to the conditions of an enchantment. The down hop removes the smallest
     effect of the enchantment that contains such a target.
  3. **Text:** each text component maps by TR772-TXT-001. Examples are the description of an
     enchantment and the texts of a dialog.
  4. **Other source-only keys:** each other reference by key maps by section 3.
- **Behavior:** each other part of a body has the same form in both versions.
- **Biome and dimension type:** the down hop does not change the form of these bodies. The written
  form of `translation-773.md`, TR773-CFG-004 and TR773-CFG-005, is also the form of 772. A music
  of a biome is a list of compounds `{data, weight}`, and `data` has `sound`, `min_delay`,
  `max_delay` and `replace_current_music`. A particle of a biome has `options` and `probability`.
  The client of 772 requires the same keys as the client of 773. A body of an enchantment with no
  effect map, or with an empty list of effects, is valid in both versions.
- **Tags in a body:** a tag name in a body does not change. The update tags packet keeps the tag
  (TR772-CFG-004), also when 772 has no tag of that name.
- **Source of rule 2:** a server of 773 does not load an enchantment with such a target when the
  effect gives no such entity. Rule 2 applies to each body that the hop gets, also to a body that a
  server sends with no such check.
- **Experiment, server capture:** the vanilla bodies of 1.21.10 differ from those of 1.21.8 only at
  these entries:
  - the trim material `minecraft:copper` adds `override_armor_assets` with the key
    `minecraft:copper`;
  - the dimension type `minecraft:the_end` has other values of `ambient_light`, `has_skylight` and
    `monster_spawn_light_level`;
  - the enchantment `minecraft:channeling` has a `minecraft:location_check` on the block tag
    `#minecraft:lightning_rods`. 772 has no tag of this name.
- **Experiment, pack load:** the server of 1.21.8 loads pack 3. It rejects pack 4 with an unknown
  element name `target_entity`. The server of 1.21.10 knows the name. It rejects pack 4 because the
  effect `minecraft:post_attack` gives no such entity. Pack 4 for 1.21.10 declares the format 88
  with `min_format` and `max_format` 88, as `registry.md`, REG-PACK, asks for a format above 81.
  The server then logs no pack metadata error, and the registry error above stops the load. With
  `pack_format` 88 alone, the server logs a pack metadata error because `min_format` and
  `max_format` are absent. It loads the pack (REG-PACK-005), and stops at the same registry
  error.
- **Experiment, client join:** the client of 1.21.8 accepts the direct form of a sound key that
  only 773 has, and the tag of pack 5.
- **Experiment, body forms:** the loaders of 1.21.8 and of 1.21.10 reject the same entries of
  the pack, each with the same missing key. They load the same smallest forms. The 65 biomes and
  the 4 dimension types of the two built-in data packs have the same keys at each level.

Provenance: `black_box_confirmed` (server capture, pack load, client join, body forms) for the forms, `design`
for the changes. Reason: an unknown value stops the decode of the client of 772. Kind: wire.
Confidence: high.

### TR772-CFG-004: Tags

- **Observer:** the client of 772.
- **Behavior:** the update tags packet of the down hop has no registry that 772 does not have.
- **Unknown registry:** the down hop keeps a registry that neither version names. It sends the
  tags of that registry with no change, and it adds to no counter.
- **Behavior:** each tag of each other registry keeps its name. Each entry maps by a join by key.
  The down hop removes an entry with a source-only key. It does not put the substitute in the tag.
- **Order:** the entries of a tag keep their order. A repeated id stays once, at its first place.
- **Both states:** the rule applies to the update tags packet in CONFIGURATION and in PLAY.
- **Count:** each removed registry and each removed entry adds 1 to `pruned` (TR772-GEN-004).
- **Experiment, server capture:** the update tags packets of both servers have the same registry
  names in another order. 1.21.10 has 203 block tags, and 1.21.8 has 194.
- **Experiment, packet sweep:** after `reload`, the server of each release sends `update_tags` in
  PLAY with 13 registries. The body has 29011 bytes in 1.21.10 and 27697 bytes in 1.21.8.

Provenance: `design`. Reason: the client of 772 predicts with the tags of its own blocks, so a
substitute must not change them. Kind: wire. Confidence: medium.

### TR772-EMU-001: Code of conduct

- **Observer:** a player.
- **Source behavior:** a server of 773 can send `code_of_conduct` with a text, a String. It then
  waits for `accept_code_of_conduct` before it ends the configuration. The player of a client of
  773 accepts the text or leaves the server.
- **Behavior:** the down hop sends `show_dialog` of the configuration state for
  `code_of_conduct`. The dialog has the type `minecraft:confirmation` (`dialog.md`,
  DLG-DATA-008):
  - its `title` is the literal text `Rules of this server`;
  - its body is one `plain_message` with the text of the packet as a literal text;
  - `can_close_with_escape` is `false`;
  - `yes` has the label `Accept` and the action `minecraft:custom` with the id
    `mcrs:code_of_conduct/accept`;
  - `no` has the label `Decline` and the action `minecraft:custom` with the id
    `mcrs:code_of_conduct/decline`.
- **After action:** the dialog has no `after_action`, so the value is `close` (`dialog.md`,
  DLG-FLOW-001). After a click, the client of 772 shows the screen of the connection.
- **Texts:** each text of the dialog is a literal text of this document. The client of 772 has no
  translation of the texts of 773.
- **Copies:** the queue copy sends the dialog. The reader copy maps the answer. The hop keeps no
  state for this rule, so no value goes between the copies (TR772-GEN-004).
- **Up hop, accept:** in CONFIGURATION, a `custom_click_action` with the id
  `mcrs:code_of_conduct/accept` becomes `accept_code_of_conduct`.
- **Up hop, decline:** in CONFIGURATION, a `custom_click_action` with the id
  `mcrs:code_of_conduct/decline` goes to no server. The reader copy ends the session at this packet.
- **Close of a decline:** the reader copy writes no clientbound packet (TR772-GEN-004). Thus the
  session ends as a protocol close (`login.md`, LOGIN-OTH-005). The client of 772 gets the
  `disconnect` of CONFIGURATION with the text of each decode error of a serverbound packet
  (`nbt-quota.md`, NBQ-REF-002). The close does not wait for a packet of the server.
- **Text of a decline:** the client of 772 does not show a text that names the rules. A user of the
  library sees the end of the session as a fault of the translation.
- **Other ids:** in each other case, a `custom_click_action` goes to the server with no change.
  This includes each `custom_click_action` in PLAY.
- **Answer with no dialog:** the up hop maps the id of the accept also when the server sent no
  `code_of_conduct`. A client of 772 sends that id only from the dialog of this rule, because the
  namespace `mcrs` marks a name of this library. Thus the server gets `accept_code_of_conduct` only
  after its `code_of_conduct`.
- **Count:** the removed answer of a decline adds to no counter (TR777-GEN-004, step 1). A client of
  773 sends no packet when the player declines, and the session ends in both cases.
- **Behavior:** the hop never accepts the code of conduct for the player.
- **Experiment, code of conduct:** the server of 1.21.10 sends `code_of_conduct` after
  `update_tags`. Its body is one String with the text of the file. After
  `accept_code_of_conduct`, the server sends `finish_configuration`. With no answer, the server
  sends only `keep_alive` for 20 seconds.
- **Packet tables:** 772 has `show_dialog` in CONFIGURATION, clientbound, and
  `custom_click_action` in CONFIGURATION, serverbound.

Provenance: `black_box_confirmed` (code of conduct) for the source behaviour, `black_box_confirmed`
(`packets.json`) for the packets of 772, `design` for the emulation, the copies and the close.
Reason: 772 has configuration dialogs, and a confirmation dialog gives the same two choices. The
answer reaches only the reader copy, and that copy writes no clientbound packet (TR772-GEN-004).
Thus the reader copy ends the session, and the hop keeps no state of the dialog. Kind: semantic.
Confidence: medium.

---

## 3. Substitutes

### TR772-SUB-001: Blocks

- **Observer:** the client of 772 and a player.
- **Generating rule:** a source-only block key maps by the first step that gives a key of 772.
  1. Remove the prefixes `waxed_`, `exposed_`, `weathered_` and `oxidized_` from the key. Call
     the result `K`.
  2. When `K` starts with `copper_`, replace that prefix with `iron_`.
  3. When `K` starts with `copper_`, remove that prefix.
  4. Use the override list for the key of 773.
- **Examples:** `minecraft:waxed_exposed_lightning_rod` becomes `minecraft:lightning_rod` by step
  1. `minecraft:copper_bars` becomes `minecraft:iron_bars` by step 2. `minecraft:oxidized_copper_chain`,
  `minecraft:copper_lantern`, `minecraft:copper_torch`, `minecraft:copper_wall_torch` and
  `minecraft:copper_chest` become `minecraft:chain`, `minecraft:lantern`, `minecraft:torch`,
  `minecraft:wall_torch` and `minecraft:chest` by step 3.
- **Override list:**

| 773 block | Substitute in 772 |
|-----------|-------------------|
| `minecraft:<w>_shelf`, for each wood `<w>` | `minecraft:<w>_planks` |
| `minecraft:copper_golem_statue` | `minecraft:copper_block` |
| `minecraft:<a>copper_golem_statue`, for `<a>` = `exposed_`, `weathered_`, `oxidized_` | `minecraft:<a>copper` without the trailing `_`: `exposed_copper`, `weathered_copper`, `oxidized_copper` |
| `minecraft:waxed_copper_golem_statue` | `minecraft:waxed_copper_block` |
| `minecraft:waxed_<a>copper_golem_statue`, for the same `<a>` | `minecraft:waxed_<a>copper`: `waxed_exposed_copper`, `waxed_weathered_copper`, `waxed_oxidized_copper` |

- **State:** each property with the same name keeps its value. A property that only 773 has is
  dropped. A property that only 772 has takes its default value of 772.
- **Required of a substitute block:** the same answer to "is air". A waterlogged block keeps
  `waterlogged` when its substitute has this property.
- **Exception:** a shelf and a copper golem statue can be waterlogged, and their substitutes
  cannot. The client of 772 shows no water at such a block. The server keeps the water.
- **Preferred, in this order:**
  1. the same collision shape;
  2. a collision shape that contains the shape of the source block, so that the client never
     enters a space that the server holds solid;
  3. the same mineable tags and a destroy time that is not shorter;
  4. the nearest look.
- **Shapes:** the copper chest, the copper bars, the chains, the lanterns, the torches and the
  lightning rods have the shape of their substitute. A shelf and a copper golem statue have no 772
  block with the same shape. Their substitutes are full blocks that contain their shapes.
- **Copper chest:** the substitute is `minecraft:chest`, against preference 3. A copper chest is
  in `minecraft:mineable/pickaxe` and needs a tool, and a chest does not. A chest keeps the block
  entity type, the property `type` of a double chest and the look. The client of 772 thus
  predicts another time for the dig of a copper chest. This choice is accepted: the copper chest
  stays `minecraft:chest` for the client of 772.
- **Copper golem statue:** the statue needs no tool, and its substitute needs one. The client of
  772 predicts a longer dig with no pickaxe. It never finishes a dig before the server.
- **Experiment, block facts:** the bars, the chain, the lanterns, the torches and the lightning rod
  have the same collision boxes and the same destroy time as their substitutes. The shelf and
  `minecraft:oak_planks` have the destroy time 2.0. The statue and its substitute have the destroy
  time 3.0. The copper chest has the destroy time 3.0, and the chest has 2.5.
- **Experiment, dig:** with an empty hand, the server of 1.21.10 breaks a copper chest in 300
  ticks, a copper golem statue in 90 ticks and an oak shelf in 60 ticks. The server of 1.21.8
  breaks a chest in 75 ticks, a copper block in 300 ticks and oak planks in 60 ticks.
- **Experiment, server capture:** in 1.21.10, each copper chest and each copper golem statue is in
  the block tag `minecraft:mineable/pickaxe`.

Provenance: `black_box_confirmed` (`registries.json` and `blocks.json`) for the keys and the
properties, `black_box_confirmed` (block facts, dig, server capture) for the shapes, the destroy
times and the tags, `design` for the choices. Reason: the client predicts collisions and break
time, so a smaller shape gives the player a setback. Kind: semantic. Confidence: medium.

### TR772-SUB-002: Block entity types

- **Observer:** the client of 772.
- **Behavior:** a copper chest has the block entity type `minecraft:chest` in both versions. Its
  data does not change.
- **Behavior:** the block entity types `minecraft:shelf` and `minecraft:copper_golem_statue` have no
  form in 772. Their substitute blocks have no block entity.
- **Chunk data:** the down hop removes the block entity of these types from the chunk data. Each
  removed block entity adds 1 to `degraded` (TR772-GEN-004).
- **Block entity data:** the down hop does not send a `block_entity_data` packet of these types.
  Each such packet adds 1 to `dropped`.
- **Result:** the client of 772 does not show the items on a shelf.

Provenance: `black_box_confirmed` (`registries.json`) for the types, `design` for the counted
degradation. Kind: wire. Confidence: medium.

### TR772-SUB-003: Items

- **Observer:** the client of 772 and a player.
- **Generating rule:**
  1. The item of a block maps to the item of the substitute block.
  2. The spawn egg of a source-only entity type maps to the spawn egg of the substitute of that
     type.
  3. A copper tool maps to the stone tool of the same kind.
  4. Each other source-only item maps by the override list.
- **Override list:**

| 773 item | Substitute in 772 |
|----------|-------------------|
| `minecraft:copper_helmet`, `minecraft:copper_chestplate`, `minecraft:copper_leggings`, `minecraft:copper_boots` | the chainmail item of the same slot |
| `minecraft:copper_horse_armor` | `minecraft:iron_horse_armor` |
| `minecraft:copper_nugget` | `minecraft:iron_nugget` |

- **Components:** the client takes the default components from the substitute item. The patch of
  the stack maps by section 8.
- **Tools:** a stone tool digs slower than a copper tool. The client thus never finishes a dig
  before the server.
- **Harvest:** the server decides each drop with its own copper tool. The client of 772 uses the
  stone tool to predict the dig. The stone tool and the copper tool have the same blocks that they
  cannot harvest. The client thus predicts the same harvest as the server.
- **Experiment, survival run:** the server of 1.21.10 breaks stone in 9 ticks with a copper
  pickaxe, in 12 ticks with a stone pickaxe and in 8 ticks with an iron pickaxe. The bot is on the
  ground in each dig. The copper pickaxe is thus faster than the stone pickaxe and slower than the
  iron pickaxe.
- **Experiment, server capture:** in 1.21.10, the block tag `minecraft:incorrect_for_copper_tool`
  has the same 17 blocks as `minecraft:incorrect_for_stone_tool`. In 1.21.8,
  `minecraft:incorrect_for_stone_tool` has the same 17 blocks.

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `black_box_confirmed` (survival
run, server capture) for the speed and the harvest, `design` for the substitutes. Reason: the
client has no model and no name for a new item. Kind: semantic. Confidence: medium.

### TR772-SUB-004: Entity types

- **Observer:** the client of 772 and a player.
- **Behavior:** `minecraft:copper_golem` maps to `minecraft:allay`. Both are small mobs that carry
  items.
- **Behavior:** `minecraft:mannequin` has no substitute. TR772-EMU-002 shows it as an NPC.
- **Behavior:** each other entity type keeps its key.

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `design` for the choices.
Kind: semantic. Confidence: low.

### TR772-SUB-005: Sound events

- **Observer:** a player.
- **Generating rule:** a source-only sound key maps by the first step that gives a key of 772.
  1. Remove the parts `_weathered` and `_oxidized` from the key. Call the result `K`.
  2. Use the override list for `K`.
  3. Otherwise, the sound packet carries the direct form of the sound event with the 773 key. The
     client then plays nothing, unless a resource pack has that sound.
- **Override list:**

| 773 sound | Substitute in 772 |
|-----------|-------------------|
| `block.copper_chest.open`, `block.copper_chest.close` | `block.chest.open`, `block.chest.close` |
| `block.copper_golem_statue.<e>` | `block.copper.<e>` |
| `block.shelf.<e>` | `block.wood.<e>` |
| `block.shelf.place_item` | `block.chiseled_bookshelf.insert` |
| `block.shelf.take_item` | `block.chiseled_bookshelf.pickup` |
| `entity.copper_golem.<e>` for `<e>` = `step`, `hurt`, `death` | `entity.iron_golem.<e>` |
| `item.armor.equip_copper` | `item.armor.equip_chain` |

- **Values of `<e>`:** for a block, `<e>` is `break`, `fall`, `hit`, `place` or `step`.
- **Namespace:** each key of this rule is in the namespace `minecraft`.
- **Examples of step 3:** `entity.copper_golem.spin`, `entity.copper_golem_become_statue`,
  `block.shelf.activate` and `weather.end_flash`.

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `design` for the map. Kind:
semantic. Confidence: low.

### TR772-SUB-006: Particles

- **Observer:** a player.
- **Behavior:** the particle type `minecraft:copper_fire_flame` maps to `minecraft:flame`. This is
  the particle of `minecraft:torch`, the substitute of the copper torch.
- **Behavior:** each other particle type keeps its key. The options of a particle map each block
  state, item stack and other id by section 3.
- **Options added in 773:** these particle types have options in 773 and no option in 772. The
  down hop removes the options:

| Particle type | Options in 773 |
|---------------|----------------|
| `minecraft:dragon_breath` | power: Float |
| `minecraft:effect` | colour: Int; power: Float |
| `minecraft:instant_effect` | colour: Int; power: Float |
| `minecraft:flash` | colour: Int |

- **Result:** the 772 client shows these particles with its own colour and power.
- **Count:** each particle whose options the down hop removes adds 1 to `degraded` (TR772-GEN-004).
- **Other options:** the options of each other particle type have the same form in both versions
  (`particle-options.md`, PTO-NET-002).
- **Experiment, server capture:** in `level_particles` of 1.21.10, each particle of the table
  carries its options. For `dragon_breath`, `effect` and `instant_effect`, it carries them also
  when the command gives none. Then the colour is `0xFFFFFFFF` and the power is 1.0. The command
  rejects `flash` with no colour. The fields before the particle id are equal in both versions.
  After the removal of the options and the map of the id, the 1.21.10 packet is equal to the
  1.21.8 packet of the same command.
- **Experiment, summon sweep:** the particle `minecraft:entity_effect` of a mob effect has the
  same colour option in both versions.

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `black_box_confirmed` (server
capture, summon sweep) for the options, `design` for the substitute. Kind: semantic for the
substitute, wire for the options. Confidence: high.

### TR772-SUB-007: Statistics

- **Observer:** a player, through the statistics screen.
- **Behavior:** in `award_stats`, the down hop removes an entry of the types mined, crafted, used,
  broken, picked up, dropped, killed or killed by when its block, item or entity type is
  source-only. Each removed entry adds 1 to `degraded` (TR772-GEN-004). The renamed key
  `minecraft:iron_chain` is not source-only (TR772-GEN-003).
- **Behavior:** the other entries of the packet stay. Their ids map by TR772-GEN-003.

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `design` for the counted
degradation. Reason: a substitute does not count the same thing. Otherwise one statistic of 772 gets
two entries in one packet, and the client shows only the last value. Kind: wire. Confidence: medium.

---

## 4. Chunk data

### TR772-CHK-001: Block states of a section

- **Observer:** the client of 772.
- **Behavior:** the block state container has the same layout in both versions. Each palette entry
  and each global id maps by TR772-SUB-001.
- **Behavior:** two palette entries can map to the same 772 state. The palette keeps both entries.
- **Global ids:** 773 has 29671 block states, and 772 has 27946. Both need 15 bits for a global id.
  Thus the bits of a direct palette do not change.
- **Counts:** the substitutes keep "is air" and the fluid. Thus the count of blocks that are not
  air does not change.
- **Block entities:** the types map by a join by key. TR772-SUB-002 removes the types with no form
  in 772.
- **Other parts:** the heightmaps, the biomes and the light data do not change.
- **Order:** the order of the entries of a palette and the order of the heightmaps have no
  meaning. The down hop keeps the order of 773.
- **Beds:** the input of this hop has a bed entry for each block with a bed state
  (`translation-775.md`, TR775-CHK-002). Each entry keeps its place, and its type maps by a join
  by key. This hop adds no bed entry.
- **Experiment, server capture:** the two servers send the same 36 chunks of a flat world. In each
  section, the count of blocks that are not air, the block state of each position as a global id
  and the biomes are equal. The heightmaps, the block entities and the light data are equal. The
  order of the palette entries and the order of the heightmaps differ between the versions.

Provenance: `black_box_confirmed` (`blocks.json`) for the counts, `black_box_confirmed` (server
capture) for the layout, `design` for the map. Kind: wire. Confidence: high.

---

## 5. PLAY, clientbound

### TR772-PLAY-001: Packets with the same body

- **Observer:** the client of 772.
- **Behavior:** each PLAY packet that no rule of this document names keeps its body. Its ids of
  static registries map by TR772-GEN-003. Its texts map by section 7. Its item stacks map by
  section 8.
- **Block states in packets:** the block state ids of `block_update`, `section_blocks_update` and
  of the level events 2001 and 3008 map by TR772-SUB-001. The level event 2014 does not reach
  this hop, because the hop of `translation-776.md`, TR776-PLAY-008, removes it.
- **Block of a block event:** `block_event` carries a block id, not a block state id. The block
  maps by the key rule of TR772-SUB-001.
- **World border:** the time of a border change is a VarLong in milliseconds in both versions.
  The hop does not change it. The hop of `translation-773.md`, TR773-PLAY-003, makes the
  milliseconds from the ticks of 774.
- **Experiment, server capture:** these packets have the same bytes in both versions: `login`,
  `change_difficulty`, `player_abilities`, `game_event`, `initialize_border`, `set_border_size`,
  `set_border_lerp_size`, `set_experience`, `set_health`, `set_held_slot`, `ticking_state`,
  `ticking_step`, `update_mob_effect`, `player_info_update`, `container_set_content`,
  `server_data`, `recipe_book_settings` and `chunk_batch_start`. In `set_border_lerp_size`, the
  time of 10 seconds is the VarLong 10000.
- **Experiment, server capture:** these packets have the same lengths in both versions, and differ
  only in values of the run, such as entity ids, positions and times: `keep_alive`,
  `chunk_batch_finished`, `forget_level_chunk`, `set_chunk_cache_center`, `player_position`,
  `block_update`, `entity_position_sync`, `move_entity_pos`, `move_entity_pos_rot`,
  `rotate_head`, `remove_entities`, `entity_event`, `damage_event`, `set_time`,
  `update_advancements`, `recipe_book_add` and `bundle_delimiter`. The bodies of `sound` differ
  only in the id of the sound event, which maps by TR772-GEN-003.
- **Experiment, server capture:** in `container_set_slot`, the container id, the state id, the
  slot and the count of the stack are equal in both versions. The item and the components of the
  stack map by section 8.
- **Experiment, server capture:** `update_recipes` differs in its property sets. In 1.21.10, the
  sets of the furnace input, the blast furnace input and the smithing base also hold the copper
  tools and the copper armour. These items map by TR772-SUB-003. The rest of the body has the same
  length.
- **Experiment, summon sweep:** `level_event` has the same bytes in both versions. `boss_event`
  has the same length, and differs only in the UUID of the bar. The bodies of `update_attributes`
  have the same lengths, and their attribute ids map by TR772-GEN-003.
- **Experiment, packet sweep:** these packets have the same bytes in both versions:
  `block_changed_ack`, `block_entity_data`, `chunks_biomes`, `clear_dialog`, `clear_titles`,
  `command_suggestions`, `container_close`, `container_set_data`, `cooldown`, `disconnect`,
  `disguised_chat`, `open_book`, `open_screen`, `open_sign_editor`, `player_combat_enter`,
  `player_combat_kill`, `player_info_remove`, `player_look_at`, `pong_response`,
  `remove_mob_effect`, `reset_score`, `select_advancements_tab`, `set_action_bar_text`,
  `set_border_center`, `set_border_warning_delay`, `set_border_warning_distance`,
  `set_cursor_item`, `set_display_objective`, `set_objective`, `set_player_team`, `set_score`,
  `set_subtitle_text`, `set_title_text`, `set_titles_animation`, `show_dialog`, `stop_sound` and
  `transfer`.
- **Experiment, packet sweep:** these packets have the same lengths in both versions, and differ
  only in ids, positions, times or a random value: `animate`, `award_stats`,
  `block_destruction`, `hurt_animation`, `map_item_data`, `move_entity_rot`,
  `player_chat`, `player_combat_end`, `recipe_book_remove`, `set_camera`, `set_entity_link`,
  `set_equipment`, `set_passengers`, `tag_query`, `take_item_entity` and `waypoint`.
- **Experiment, packet sweep:** in the first run, 1.21.8 sends two `light_update` packets and
  1.21.10 sends one. That one has the same bytes as one of the two packets of 1.21.8.
- **Experiment, packet sweep:** `respawn` has the same length in both versions. The same commands
  give the previous game mode −1 in 1.21.8 and 3 in 1.21.10. The other bytes are equal.
- **Experiment, second packet sweep:** these packets have the same bytes in both versions:
  `horse_screen_open`, `move_vehicle`, `move_minecart_along_track`, `set_player_inventory`,
  `teleport_entity` and `test_instance_block_status`. The server sends `move_vehicle` when the
  move of the boat is too far.
- **Experiment, second packet sweep:** these packets have the same lengths in both versions:
  - `merchant_offers` and `place_ghost_recipe` differ only in item ids. Each id maps by
    TR772-GEN-003.
  - `sound_entity` differs only in the id of the sound event and in the random seed.
  - `projectile_power` differs only in the entity id.
- **Experiment, client injection:** the client of each release decodes each packet of the list,
  and answers each `ping` with `pong`. It answers `cookie_request` with
  `cookie_response`, which has the key and the payload of `store_cookie`. It answers
  `start_configuration` with `configuration_acknowledged`. Thus these packets have the same body in
  both versions: `cookie_request`, `store_cookie`, `custom_payload`, `custom_chat_completions`,
  `custom_report_details`, `server_links`, `tab_list`, `ping`, `start_configuration`,
  `resource_pack_push`, `resource_pack_pop`, `set_chunk_cache_radius` and
  `set_simulation_distance`.
- **Experiment, client injection:** in the control, the client of each release closes the session
  with a decode error of `tab_list` for the extra byte, and sends no second `pong`. Thus the client
  does not ignore a byte at the end of a body.
- **Experiment, client injection:** the client of each release decodes `delete_chat` with a full
  signature, and answers the next `ping`. The index 0 of its signature cache holds no signature. The
  client then closes the session with the reason that the server sent an invalid packet. This is
  not a decode error. Thus `delete_chat` has the same body in both versions.

Provenance: `black_box_confirmed` (server capture, summon sweep, packet sweep, second packet
sweep, client injection). Kind: wire. Confidence: high.

### TR772-PLAY-002: Velocity of an entity

- **Observer:** the client of 772 and a player.
- **Source form:** in 773, `add_entity` has the velocity after the position. Its fields are the
  entity id, the UUID, the type, x, y, z, the velocity, the pitch, the yaw, the head yaw and the
  data. `set_entity_motion` has the entity id and the velocity. The velocity is in the
  low-precision vector form of MVC-PKT-022 (`movement-checks.md`).
- **Target form:** in 772, the velocity is three Shorts, x then y then z. In `add_entity`, they are
  the last fields, after the data.
- **Conversion:** the down hop decodes each part of the vector in blocks per tick. It limits each
  part to the range from −3.9 to 3.9. It multiplies the part by 8000 and drops the fraction. The
  result goes toward zero.
- **Precision:** the 773 form has less precision than the 772 form. A part of the result can
  differ by 1 from the value that a server of 772 sends for the same motion. This is 1/8000 of a
  block per tick, and a player cannot see it.
- **Experiment, server capture:** for the motions (1, 0.5, −5) and (0.25, −0.125, 2), 1.21.8
  sends (8000, 4000, −31200) and (2000, −1000, 16000) after the data of `add_entity`. The 1.21.10
  vector of the first motion decodes to (1.000122, 0.499908, −5.0).
- **Experiment, shoulders:** for the motion (0.0001, −0.0001, 0.00019), 1.21.8 sends (0, 0, 1).
  For the motion (3.9, −3.95, 0.3), it sends (31200, −31200, 2400).
- **Experiment, server capture:** each `set_entity_motion` of 1.21.8 is the entity id and three
  Shorts. In 1.21.10, a zero motion is the entity id and the single byte 0, and a motion
  that is not zero has the full vector form. 1.21.8 sends the zero motion as three Shorts 0.

Provenance: `black_box_confirmed` (server capture, shoulders). Kind: wire. Confidence: high.

### TR772-PLAY-003: Explosion

- **Observer:** a player.
- **773 layout:** center, radius Float, block count Int, optional knockback of the player,
  particle, sound, and a weighted list of block particles.
- **772 layout:** center, optional knockback of the player, particle, sound.
- **Behavior:** the down hop removes the radius, the block count and the list of block particles.
  The other fields do not change, except their ids.
- **Result:** the client of 772 shows no particle at the blocks of the explosion.
- **Count:** a packet with a list of block particles that is not empty adds 1 to `degraded`
  (TR772-GEN-004). The radius and the block count serve only the block particles, so they add
  nothing.
- **Experiment, server capture:** the TNT gives `explode` with 52 bytes in 1.21.8 and 81 bytes in
  1.21.10. The 1.21.10 packet has the radius 4.0 and a list of two block particles,
  `minecraft:poof` and `minecraft:smoke`. Without these fields, and with the particle id and the
  sound id of 772, it is equal to the 1.21.8 packet.

Provenance: `black_box_confirmed` (server capture). Kind: wire. Confidence: high.

### TR772-PLAY-004: Rotation of the player

- **Observer:** a player.
- **773 layout:** the yaw, a Boolean "the yaw is relative", the pitch, a Boolean "the pitch is
  relative".
- **772 layout:** the yaw and the pitch. Both are absolute.
- **Copy:** the queue copy keeps the rotation. `player_position` and `player_rotation` are not
  packets of the writer copy (TR772-GEN-004).
- **Kept rotation:** the hop keeps the last yaw and the last pitch that the server gave the player.
  A value comes only from `player_position` and from `player_rotation`. The serverbound moves of the
  client reach only the reader copy, so they do not change the kept rotation.
- **Start value:** at the start of each session, the kept yaw and the kept pitch are 0.
- **Value of `player_position`:** this packet has a relative flag for the yaw and a relative flag
  for the pitch. A relative value adds to the kept value. An absolute value replaces it. The down
  hop does not change the packet, because the client of 772 applies the flags itself.
- **Value of `player_rotation`:** the down hop keeps the result that it writes.
- **Behavior:** a relative yaw becomes the kept yaw plus the value. A relative pitch becomes the
  kept pitch plus the value. An absolute yaw does not change.
- **Pitch limit:** the hop limits the pitch of each result to the range from −90 to 90. This applies
  also to the kept pitch and to an absolute pitch. The client does the same (`entity-physics.md`, PHY-SRV-010).
- **Source of a relative value:** a server of 773 writes a relative value as the target rotation
  minus its own rotation of the player. A server of 772 writes the target rotation.
- **Degradation:** the server knows each turn of the player from the serverbound moves. The kept
  rotation does not have these turns. A relative value of the server adds to the kept value, so
  it does not remove the error. Thus for each axis, the absolute value differs from the target
  rotation by the turn of the player after the last absolute value of that axis. The player of 772
  turns to that value, and a player of 773 turns to the target rotation.
- **Example:** the server sends an absolute yaw of 30. The player turns by 50 to the yaw 80. The
  server sends `player_position` with a relative yaw of 0, and then `player_rotation` with a
  relative yaw of 10. The target yaw is 90, and the down hop writes the yaw 40.
- **Count:** each `player_rotation` with a relative yaw or a relative pitch adds 1 to `degraded`
  (TR772-GEN-004).
- **Experiment, server capture:** `rotate Bot 30 40` gives (30, absolute, 40, absolute) in
  1.21.10 and (30, 40) in 1.21.8. Then `rotate Bot ~10 ~-5` from the console gives (−20,
  relative, −45, relative) in 1.21.10 and (10, −5) in 1.21.8. The kept rotation (30, 40) plus the
  relative values gives the values of 1.21.8.

Provenance: `black_box_confirmed` (server capture) for the layouts and the example, `design` for
the kept rotation, the copy and the degradation. Reason: a hop that keeps no rotation cannot write
an absolute value. The rotations of the client reach only the reader copy, and no value goes from
the reader copy to the queue copy (TR772-GEN-004). Kind: semantic. Confidence: high.

### TR772-PLAY-005: Spawn position of the world

- **Observer:** a player, through a compass.
- **773 layout:** the dimension key, the block position, the yaw, the pitch.
- **772 layout:** the block position and the angle, a Float.
- **Behavior:** the down hop removes the dimension and the pitch. The angle is the yaw.
- **Result:** the compass of 772 points to the position also in another dimension of the same
  natural kind.
- **Count:** each packet adds 1 to `degraded` (TR772-GEN-004).
- **Experiment, server capture:** `set_default_spawn_position` has 12 bytes in 1.21.8: the
  position and the angle 45.0. In 1.21.10, it has `minecraft:overworld`, the position, the yaw 45.0
  and the pitch 30.0.

Provenance: `black_box_confirmed` (server capture). Kind: wire. Confidence: high.

### TR772-PLAY-006: Debug packets

- **Observer:** a user of the library.
- **Behavior:** `debug/block_value`, `debug/chunk_value`, `debug/entity_value`, `debug/event` and
  `game_test_highlight_pos` have no form in 772. The down hop does not send them. Each such packet
  adds 1 to `dropped` (TR772-GEN-004).
- **Behavior:** `debug_sample` has the same body in both versions.
- **Experiment, debug sample:** each `debug_sample` of both versions has 34 bytes: a list of four
  Longs and the sample type 0.

Provenance: `black_box_confirmed` (`packets.json`, debug sample). Kind: wire. Confidence: high.

---

## 6. Entities

### TR772-ENT-001: Spawn of an entity

- **Observer:** the client of 772.
- **Behavior:** the entity type of `add_entity` maps by TR772-SUB-004. A mannequin follows
  TR772-EMU-002.
- **Falling block:** for a `minecraft:falling_block`, the data field is a block state id. It maps by
  TR772-SUB-001.

Provenance: `design`. Kind: wire. Confidence: medium.

### TR772-ENT-002: Serializers of entity data

- **Observer:** the client of 772.
- **Behavior:** each entity data value carries the id of its serializer. The down hop maps the id
  by this table.

| 773 serializer id | 772 serializer id |
|-------------------|-------------------|
| 0 to 15 | the same id |
| 16 to 31 | the id plus 1, 17 to 32 |
| 32, copper golem state | no form; TR772-ENT-005 removes the value |
| 33, weathering state | no form; TR772-ENT-005 removes the value |
| 34, vector3 | 33 |
| 35, quaternion | 34 |
| 36, resolvable profile | no form; TR772-EMU-002 uses the value |

- **Lists:** 773 has 37 serializers, 0 to 36. 772 has 35 serializers, 0 to 34.
- **Id 16 of 772:** this is the compound tag. TR772-ENT-003 writes it.
- **Witness:** a `minecraft:block_display` with a translation and a left rotation that are not the
  default. In 772, index 11 has the serializer 33 and index 13 has the serializer 34. In 773, they
  have 34 and 35. Index 23, the block state, has 14 in both.
- **Experiment, summon sweep:** each pair of an entity type and an index of both versions has the
  serializer of this table. The pairs show the 773 ids 0, 1, 3, 5 to 9, 11 to 18, 20 to 27, 29, 31,
  34 and 35. Each of the ids 2, 4, 10, 19, 28 and 30 is between two ids with the same move, so it
  has that move too.
  The copper golem shows 33 at index 16, the weathering state. The mannequin shows 36 at index 17.
  The id 32 is the only id between 31 and 33 with no form in 772.
- **Experiment, shoulders:** index 19 and index 20 of the player have the serializer 16 in 1.21.8
  and 19 in 1.21.10.

Provenance: `black_box_confirmed` (`tools/vanilla-server/experiments/entity-data-forms/run.sh`
with `VANILLA_RELEASE` 1.21.8 and 1.21.10, summon sweep, shoulders). Kind: wire. Confidence: high.

### TR772-ENT-003: Entity data of a player

- **Observer:** the client of 772 and a player.
- **Behavior:** the indices above 14 of `minecraft:player` move by this table.

| 773 index | Value | 772 index |
|-----------|-------|-----------|
| 15 | main arm, Byte | 18 |
| 16 | parts of the skin that show, Byte | 17 |
| 17 | absorption, Float | 15 |
| 18 | score, Int | 16 |
| 19 | parrot on the left shoulder, optional unsigned Int | 19, compound tag |
| 20 | parrot on the right shoulder, optional unsigned Int | 20, compound tag |

- **Wire of a parrot value:** the optional unsigned Int is one VarInt. The VarInt 0 is an absent
  value. The VarInt `n` above 0 is the variant `n − 1`.
- **Parrot:** an absent value becomes an empty compound. A present variant `v` becomes a compound
  with `id` = `minecraft:parrot` and `Variant` = `v`, an Int.
- **Order:** the values of one packet keep their order of the 773 packet.
- **Experiment, server capture:** the score of 7 points is the Int 7 at index 16 in 1.21.8 and at
  index 18 in 1.21.10. The absorption is a Float at index 15 in 1.21.8 and at index 17 in 1.21.10.
- **Experiment, shoulders:** in 1.21.8, index 19 and index 20 hold the compounds
  `{Variant: 2, id: "minecraft:parrot"}` and `{Variant: 4, id: "minecraft:parrot"}`. In 1.21.10,
  they hold the VarInts 3 and 5. The parts of the skin are at index 17 in 1.21.8 and at index 16
  in 1.21.10. The main arm is at index 18 in 1.21.8 and at index 15 in 1.21.10.
- **Experiment, survival run:** after the damage, 1.21.8 sends index 19 and index 20 with the
  serializer 16 and an empty compound. 1.21.10 sends them with the serializer 19 and the VarInt 0.

Provenance: `black_box_confirmed` (server capture, shoulders, survival run) for the indices and
the parrots, `design` for the order. Kind: wire. Confidence: high.

### TR772-ENT-004: Display context of an item display

- **Observer:** a player.
- **Behavior:** the display context of `minecraft:item_display` is a Byte. 773 adds the value 9,
  on a shelf. The down hop writes 8, fixed.
- **Behavior:** the values 0 to 8 do not change.
- **Count:** each value 9 that the down hop writes as 8 adds 1 to `degraded` (TR772-GEN-004).
- **Experiment, server capture:** the display context is index 24. The context `fixed` is 8 in
  both versions. The context `on_shelf` of 1.21.10 is 9.

Provenance: `black_box_confirmed` (server capture) for the values, `design` for the map. Kind:
wire. Confidence: high.

### TR772-ENT-005: Entity data of a substitute

- **Observer:** the client of 772.
- **Generating rule:** the down hop keeps each index whose serializer of 772 is the same in the
  layout of the substitute type. It removes each other index. An index that the substitute has and
  the source does not have keeps the default of the client.
- **Copper golem:** index 16 is the weathering state, and index 17 is the state of the golem. The
  allay has two Booleans at these indices. The down hop removes both. The indices 0 to 15 stay.
- **Count:** the down hop does not send a `set_entity_data` packet with no value after the removal.
  Each such packet adds 1 to `dropped` (TR777-GEN-004, step 1). A removed value of a packet that
  the hop sends adds nothing (step 5).
- **Values:** in each kept value, each block state, item stack, particle, text and other id maps by
  sections 3, 7 and 8.
- **Experiment, server capture:** the weathered copper golem has a Byte at index 15 and the
  serializer 33 with the value 2 at index 16. The allay has a Byte at index 15 and a Boolean at
  index 17 in both versions.

Provenance: `black_box_confirmed` (server capture, summon sweep) for the layouts, `design` for the
rule. Kind: wire. Confidence: high.

### TR772-EMU-002: Mannequin as an NPC

- **Observer:** a player.
- **773 layout of a mannequin:** index 15 is the main arm, and index 16 is the parts of the skin
  that show. Index 17 is the profile, index 18 is the Boolean "immovable", and index 19 is the
  optional description.
- **Copy:** the writer copy keeps the NPCs and the hold. The entity packets and `bundle_delimiter`
  are packets of the writer copy (TR772-GEN-004).
- **Hold:** when the `add_entity` of a mannequin is in a bundle, the down hop holds it. It also
  holds each later packet of the writer copy until the hold ends. The hold ends at the first of
  these packets:
  1. the first `set_entity_data` for that entity;
  2. the end of the bundle that holds the `add_entity`.
- **End packet:** the packet that ends the hold is the last held packet.
- **Packets that pass:** a packet that is not a packet of the writer copy does not wait for the
  hold. When such a packet names the mannequin, it reaches the client of 772 before the NPC. The
  client of 772 ignores a packet for an entity id that it does not have, so the packet has no
  effect. Examples are `update_attributes` and `set_passengers`.
- **Spawn outside a bundle:** when the `add_entity` of a mannequin is not in a bundle, the hop does
  not hold it. It spawns the NPC at once, and the profile has no properties. A later value at index
  17 follows the item "Change of the profile".
- **Profile at the end of the hold:** the value of index 17 in the `set_entity_data` of case 1.
  When the hold ends with no value, the profile has no properties.
- **Partial profile:** a server of 773 can send a partial profile, for example only a name. The hop
  does not resolve it, because a hop makes no network request. The NPC then has no properties.
  A mannequin with only a name thus loses its skin on the client of 772. This result is accepted.
- **Spawn:** at the end of the hold, or at once outside a bundle, the down hop sends, in this
  order:
  1. `player_info_update` with the action "add player" for the NPC. The entry is not listed.
  2. `set_player_team` that adds the name of the NPC to the team of TR772-EMU-003.
  3. `add_entity` with the type `minecraft:player`, the UUID of the mannequin and the other fields
     of the source packet.
  4. each held packet other than that `add_entity`, in the order of the server, with the entity
     data of this rule. The client thus receives one `add_entity` for the NPC.
- **Profile of the NPC:** the id is the UUID of the mannequin. The name is `npc-` and the entity
  id in 8 lowercase hexadecimal digits. The properties are those of the profile of index 17.
- **Name:** the character `-` is not valid in the name of an account. Thus no real player has the
  name of an NPC.
- **Entity data:** index 15 becomes 18, and index 16 becomes 17. The indices 17, 18 and 19 of 773
  are removed.
- **Kept profile:** the hop keeps the properties of the profile of each NPC. A spawn with no value
  of index 17 keeps an empty list of properties. The name and the UUID of the profile of index 17
  are not kept, because the profile of the NPC does not use them.
- **Same profile:** a value at index 17 changes nothing when its properties are equal to the kept
  properties. Two lists are equal when they have the same properties in the same order, each with
  the same name, value and signature. A server of 773 sends the entity data of a new mannequin a
  second time, with the same profile. A profile with no properties after a spawn outside a bundle
  thus changes nothing.
- **Change of the profile:** a value at index 17 with other properties removes the NPC and spawns
  it again. The hop
  sends `remove_entities`, `player_info_remove`, and then steps 1 to 3 of the spawn. It then sends
  the last value of each entity data index and of each equipment slot that it keeps for the NPC.
- **Position of a new spawn:** a change of the profile sends a new `add_entity` in step 3. It
  has the position, the yaw, the pitch and the head yaw of the NPC on the client of 772 at that
  time. The hop takes them from the `add_entity` and from each later packet of the server that
  moves or turns the entity: `move_entity_pos`, `move_entity_pos_rot`, `move_entity_rot`,
  `entity_position_sync`, `teleport_entity` and `rotate_head`. A relative move adds its delta to
  the position that the hop keeps. For `teleport_entity`, the hop resolves the relative flags and
  limits the pitch as `client-entities.md`, CENTS-MOVE-004 states. The velocity of the new `add_entity` is zero. The other
  fields are those of the source packet.
- **Removal:** after `remove_entities` for the mannequin, the hop sends `player_info_remove` for
  the NPC. The entry of the player list stays until the entity is removed, because the client of
  772 takes the skin from it. The hop then forgets the NPC.
- **Same UUID:** a server of 773 can spawn a mannequin with the UUID of an NPC that the hop keeps.
  Before step 1 of that spawn, the hop sends `player_info_remove` for that UUID and forgets the
  older NPC. When the `add_entity` starts a hold, the hop sends the removal at once, before the hold.
  After the removal, the entry of step 1 is the only entry of that UUID on the client.
- **End of the level:** before each `start_configuration`, before each `login` and before each
  `respawn` to another level, the down hop sends one `player_info_remove` with the UUID of each NPC that it keeps. Then the writer copy
  forgets each NPC and each held packet. It sends no held packet. When the hop keeps no NPC, it
  sends no packet.
- **Result:** the client of 772 has no entry of an earlier NPC, also when it keeps its player
  list. The client is in PLAY when it gets the `player_info_remove`. The hop keeps no NPC before a
  `login` that ends a CONFIGURATION, so it sends no packet of PLAY in CONFIGURATION. When the
  server spawns a mannequin after the `login`, the hop spawns its NPC by this rule.
- **Unknown UUID:** the client of 772 stays in the session after a `player_info_remove` with a
  UUID that it does not have (experiment unknown keys).
- **Count:** each spawn of an NPC adds 1 to `emulated`. A spawn again after a change of the
  profile also adds 1. Each value `true` of index 18 and each present description at index 19
  adds 1 to `degraded`. The other removed values add nothing (TR777-GEN-004, step 5).
- **Skin:** the client of 772 shows the skin of the textures property only when the property has a
  valid signature. Otherwise it shows the default skin of the UUID.
- **Lost values:** the skin overrides of the profile, the description and the flag "immovable".
  After a change of the profile, the velocity of the NPC until the next `set_entity_motion`.
- **Experiment, server capture:** the mannequin of 1.21.10 has these values. Index 15 is the Byte
  0, the left hand. Index 16 is the Byte `0x7E`, with the cape hidden. Index 17 has the serializer
  36: a partial profile with the name `Steve`, no UUID, no properties and no skin overrides. Index
  18 is the Boolean true, and index 19 is the optional text `Hi`. The server does not resolve the
  profile. `add_entity` and the first `set_entity_data` are in one bundle. The server sends the
  same `set_entity_data` again later, outside the bundle. The hold thus ends inside the bundle,
  and the NPC has no delay.

Provenance: `black_box_confirmed` (server capture) for the layouts, the partial profile and the
bundle, `black_box_confirmed` (unknown keys) for an unknown UUID, `source_suggested` (TQ-05) for the
skin, `source_suggested` (TQ-08) for the packets that pass, `design` for the emulation, for the
partial profile, for the single `add_entity`, for the same UUID, for the copy, for the hold, for the
spawn outside a bundle, for the kept profile, for the end of the level and for the position of a new
spawn. Reason: an owner decision shows a mannequin below 773 as a player NPC. A hop that waits for a
service cannot keep the order of the packets, so it resolves no partial profile. Only the packets of
the writer copy reach the state of the NPCs, so only these packets can wait for the hold. The hop
does not know whether the client keeps its player list at the end of the level, and the removal of
an unknown UUID is safe. Kind: semantic. Confidence: medium.

### TR772-EMU-003: Team of the NPCs

- **Observer:** a player.
- **Copy:** the writer copy keeps whether the client has the team. The writer copy sends each NPC
  spawn (TR772-EMU-002).
- **Behavior:** before the first NPC of the session, and before the first NPC after each
  `start_configuration` and each `login`, the hop sends `set_player_team` that creates the team
  `mcrs.npc`. Its name tag visibility is `never`, and its collision rule is `never`. The hop does
  not know whether the client keeps its teams at these packets, so it creates the team again.
- **772 form of the creation:** the name, the method 0, the display name, the flags, the name tag
  visibility, the collision rule, the colour, the prefix, the suffix and the list of names. The
  hop writes these values:
  - the display name is the literal text `mcrs.npc`, and the flags are 3, the defaults of a new
    team;
  - the visibility and the collision rule are VarInts, and `never` is 1;
  - the colour is the VarInt 21, reset, and the prefix and the suffix are empty literal texts;
  - the list has the name of the first NPC.
- **Second creation:** a creation of a team that the client has already does not close the
  session of a client of 772. Thus the hop can create the team again after each
  `start_configuration` and each `login`, also when the scoreboard of the client stays.
- **Step 2 of a spawn:** for the first NPC of the item "Behavior", step 2 of TR772-EMU-002 is the
  creation. For each other NPC, step 2 is a `set_player_team` with the method 3, add names, and
  the name of the NPC.
- **Behavior:** the team holds only the names of NPCs. The hop removes a name from the team when
  it removes its NPC, with the method 4, remove names. At each `start_configuration` and each
  `login`, the hop forgets whether the client has the team. It sends no packet for the team at
  these packets.
- **Reserved name:** the down hop does not send a `set_player_team` of the server for the team
  `mcrs.npc`. Each such packet adds 1 to `dropped` (TR772-GEN-004). The queue copy applies this
  item, and the item needs no state.
- **Experiment, team capture:** in 1.21.8, `team add mcrs.npc` gives the method 0, the display
  name `mcrs.npc`, the flags 3, the VarInts 0 and 0, the colour 21, two empty texts and no name.
  The change to `never` gives the VarInt 1 for each value. A join has the method 3 and a list of
  one name.
- **Experiment, team injection:** the client of 1.21.8 gets the creation of `mcrs.npc` two times.
  It answers the `ping` after each creation, logs a warning about an existing team at the second
  creation, and stays in the session until it leaves by its input.
- **Result:** the client of 772 shows no name tag above an NPC.

Provenance: `black_box_confirmed` (team capture) for the 772 form, `black_box_confirmed` (team
injection) for a second creation, `design` for the rule and for the copy. Reason: a player entity
always shows its name, and the generated name has no meaning for the player. The namespace `mcrs`
marks a name of this library, so a data pack of the game does not use it. Kind: semantic.
Confidence: medium.

### TR772-ENT-006: Entity type of an entity id

- **Observer:** the client of 772 and a user of the library.
- **Behavior:** TR772-ENT-003, TR772-ENT-005 and TR772-EMU-002 need the entity type of the id of
  `set_entity_data`. The hop keeps the type of each id from `add_entity` until `remove_entities`
  for each session.
- **Copy:** the writer copy keeps the types. `add_entity`, `remove_entities` and `set_entity_data`
  are packets of the writer copy (TR772-GEN-004).
- **Player of the session:** the entity id of `login` has the type `minecraft:player`. The writer
  copy reads this id from `login` by the item "Other records" of TR772-GEN-004. The hop keeps this
  type from each `login` until the next `login`. `respawn` does not change it, and
  `remove_entities` does not remove it. This id is not part of the limit.
- **New spawn:** an `add_entity` for an id that has a kept type replaces that type.
- **End of the level:** the hop forgets the other kept types at each `login` and at a `respawn` to
  another level, as TR777-ENT-003 states. At the change to CONFIGURATION, it forgets each kept type.
- **Limit:** the hop keeps at most 4096 ids for each session. A user can configure this value. Over
  the limit, the spawn goes to the client, and the hop keeps no type for its id. The counter
  `entity_cap_reached` adds 1 for each such spawn.
- **Mannequin over the limit:** the down hop does not send the `add_entity` of a mannequin over the
  limit. The packet adds 1 to `dropped`. Each later packet for that id goes to the client with the
  rules of an id with no kept type.
- **No kept type:** for `set_entity_data` of an id with no kept type, two cases apply.
  - Each index of the packet is below 15. The down hop sends the packet, with the serializers of
    TR772-ENT-002 and the values of sections 3, 7 and 8. No rule of this hop changes an index
    below 15 by the entity type, so the packet is correct for each type.
  - The packet has an index of 15 or more. The down hop does not send it. The packet adds 1 to
    `dropped`.
- **Result:** the client of 772 gets no value of an unknown meaning for an index above 14.

Provenance: `design`. Reason: an owner decision sets the limit. The player of the session and the
exception follow `translation-777.md`, TR777-ENT-003, with the first index that this hop changes.
The entity packets reach only the writer copy, so the types are in that copy. Kind: semantic.
Confidence: medium.

---

## 7. Text

### TR772-TXT-001: Object content

- **Observer:** a player.
- **Behavior:** 773 adds the content type `object`. It shows a sprite of an atlas or the head of a
  player. 772 has no such content.
- **Behavior:** the down hop replaces an object content with a literal text. The style and the
  children of the component stay.
  - A sprite becomes `[` and the key of the sprite and `]`.
  - A head becomes `[` and the name of the profile and `]`. With no name, it becomes `[]`.
- **Count:** each replaced object content adds 1 to `degraded` (TR772-GEN-004).
- **Behavior:** each other part of a text component has the same form in both versions.
- **Detection:** a server of 773 writes an object content with no key `type`. A component has an
  object content when its `type` is `object`. With no `type`, it has an object content when it has
  the key `object`, `sprite` or `player`, and none of the keys `text`, `translate`, `score`,
  `selector`, `keybind` and `nbt`.
- **Where:** the rule applies to each text component in a packet, an entity data value, an item
  component, a body and the data of a block entity.
- **Experiment, server capture:** the text with a style, a translation and a key bind has the same
  bytes in `system_chat` of both versions. In 1.21.10, the sprite is the compound
  `{sprite: "minecraft:block/stone"}`, with no atlas and no type. The head is
  `{player: {name: "Steve"}}`.
- **Experiment, survival run:** in 1.21.10, `{text: "t", sprite: "block/stone"}` and
  `{text: "t", player: {name: "Steve"}}` are the plain text `t` in `system_chat`.
  `{translate: "t", sprite: "block/stone"}` is the translation `t`. A server of 773 thus writes no
  object content beside another content.

Provenance: `black_box_confirmed` (server capture, survival run) for the forms, `design` for the
replacement. Reason: a client of 772 cannot decode an object content. Kind: wire. Confidence: high.

### TR772-TXT-002: Hover of a text

- **Observer:** the client of 772 and a player.
- **Forms:** `show_text`, `show_item` and `show_entity` have the same form in both versions. The
  item of `show_item` has the key `id`, the key `count` and the compound `components` in the
  persistent form. The entity of `show_entity` has the key `id`, the key `uuid` and the key `name`.
- **Form of `uuid`:** the server of each version writes `uuid` as an Int array of four Ints. The
  loader of each version also reads a String with the UUID in the hyphenated form, and the server
  then writes the Int array. The client of each version reads both forms.
- **Behavior:** the down hop maps each hover by its field. It never maps a String of a text by its
  value.
  1. `id` of `show_item` maps by TR772-SUB-003.
  2. In `components` of `show_item`, each key of a static registry maps by section 3, at each
     depth. An example is an item key in a block predicate of `minecraft:can_break`. Each text
     maps by TR772-TXT-001 and by this rule. The block keys of `minecraft:debug_stick_state` are an
     exception, and they change by TR772-ITEM-007.
  3. In `components` of `show_item`, the down hop removes the keys `texture`, `cape`, `elytra` and
     `model` from the compound of `minecraft:profile`. These are the keys of the skin patch, and
     TR772-ITEM-001 removes the same values from a stack.
  4. `id` of `show_entity` maps by TR772-SUB-004. `minecraft:mannequin` becomes
     `minecraft:player`, the type of the NPC of TR772-EMU-002.
  5. The text of `show_text` and the text of `name` of `show_entity` map by TR772-TXT-001 and by
     this rule.
  6. `uuid` of `show_entity` does not change. The down hop does not write a String as an Int
     array.
- **772 form of `uuid`:** `uuid` has a 772 form when it is one of these values:
  - an Int array of four Ints;
  - a List of four Ints;
  - a String of 36 characters: five groups of 8, 4, 4, 4 and 12 hexadecimal digits, with a `-`
    between two groups. Upper case and lower case digits are both valid.

  Each other value has no 772 form. Examples are an Int array of three Ints and a String that is
  not in this form.
- **Exception, entity data:** these values have the 772 form in the persistent form of both
  versions (TR772-ITEM-003, item "Saved form"): `minecraft:entity_data`,
  `minecraft:block_entity_data` and the entity data of each occupant of `minecraft:bees`. Their key `id` keeps the 773 key, as in
  TR772-ITEM-003, item "Down hop". The other keys of their Compound do not change.
- **No removal for a key:** each source-only key of `minecraft:item` and `minecraft:entity_type`
  has a substitute or the type of the NPC. Thus a source-only key never removes a hover or a value
  of a hover. The only exception is an entry of `minecraft:debug_stick_state` with a source-only
  block key (TR772-ITEM-007).
- **Client agreement:** the client of 772 decodes each hover when it decodes the packet. A value
  in `components` of `show_item` with no 772 form stops the decode. The client then closes the
  session with a protocol error.
- **No 772 form:** a value has no 772 form when it does not have the persistent form of its type
  in 772. This applies at each depth. Examples are a value with a wrong tag type and a key that is
  not a component type of 772. A lock of TR772-ITEM-005, item "No 772 form", is also an example.
- **Removal:** after items 1 to 5, the down hop removes each value with no 772 form, by these
  steps:
  1. It finds the nearest key of a compound `components` that holds the value. It removes that key
     with its value. The hover and the other keys stay.
  2. For a value in a nested stack, for example a stack of `minecraft:container`, the nearest
     compound `components` is that of the nested stack.
  3. It removes a key with the prefix `!` when its type is not a component type of 772.
  4. No compound `components` holds `id` and `count` of `show_item`, or `id` and `uuid` of
     `show_entity`. When one of them has no 772 form, the down hop removes `hover_event` from the
     style. The text and the other fields of the style stay.

  This item is an exception to item "Untranslatable value" of TR772-GEN-004. The hop does not
  close the session for such a value, and it delivers the packet.
- **Count:** a substitute of `id` adds to no counter (TR777-GEN-004, step 5). A removed skin patch
  adds to `degraded` as in TR772-ITEM-001. An object content adds as in TR772-TXT-001.
- **Count of a removal:** each key that step 1 removes adds 1 to `degraded` (TR772-GEN-004).
  A removed lock counts one time, by TR772-ITEM-005. A key with the prefix `!` adds nothing
  (TR777-GEN-004, item "Same meaning"). No item has a default of a type that 772 and 773 do not
  have. Each hover that step 4 removes adds 1 to `degraded`, and its values add nothing
  more. An entry of `minecraft:debug_stick_state` counts by TR772-ITEM-007.
- **Where:** the rule applies at each place of TR772-TXT-001, item "Where". The items "Depth",
  "Dialog in a click event", "Style", "Chat", "Chat type" and "Signed parts" of
  `translation-775.md`, TR775-SUB-015, apply also. 772 has dialogs, so a dialog in a click event
  holds texts with a hover.
- **Result for a player:** the tooltip of the hover shows the substitute. The hover of a mannequin
  shows the type of a player. The tooltip does not show a removed value. A text with a removed
  hover shows no tooltip.
- **Experiment, predicate form:** a `show_item` hover with a count of 2 and a custom name, and a
  `show_entity` hover with an id, a UUID as an Int array and a name, have the same bytes in
  `system_chat` of 1.21.8 and 1.21.10. In 1.21.10, a `show_item` hover of a player head has the
  compound `minecraft:profile` with the keys `texture`, `name` and `model`. The feedback of `give`
  holds a `show_item` hover with the block predicates of the stack and their item keys.
- **Experiment, UUID form:** in `system_chat` of both releases, the server writes the hover with
  the Int array and the hover with the String as the same bytes: `uuid` is the Int array
  `[1, 2, 3, 4]`. Both servers reject the Int array of three Ints. The log names an input that is
  not a list of four Ints and not a String.
- **Experiment, saved components:** the client of 1.21.8 answers the pings after the hover with
  the Int array of four Ints and the hover with the String. It closes the session at the hover with
  the Int array of three Ints. The report of the close names the decode of `system_chat` and the
  same two errors as the server log.
- **Experiment, value forms:** the client of 1.21.8 answers the pings after the hover with the
  String in mixed case and after the hover with the List of four Ints.
- **Experiment, hover injection:** the client of 1.21.8 stays in the session after the hovers of
  a stone and of a stone with `minecraft:unbreakable`. It closes the session at the hover with
  `minecraft:max_stack_size` as a Compound, and at the hover with the type
  `minecraft:no_such_type`. Each report of the close names the decode of `system_chat`. The first
  names a value that is not a number, and the second names the unknown component type.

Provenance: `black_box_confirmed` (predicate form) for the forms and the keys `texture` and
`model`, `black_box_confirmed` (UUID form, saved components, value forms, and the lock injection of
`translation-773.md`) for the forms of `uuid`,
`black_box_confirmed` (hover injection, saved components) for the close of the client, `source_suggested`
for the keys `cape` and `elytra`, `design` for the map, the removal and the narrow String form of
`uuid`. Reason: the hops 774 to 776 map a hover by its field (`translation-774.md`, TR774-SUB-010). A
client that decodes a hover needs a key of its own registries. A value with no 772 form closes the session of the client. The
nearest key of `components` is the smallest part that the client can lose, and a lost tooltip
value costs less than a closed session. Kind: wire. Confidence: medium.

---

## 8. Items

### TR772-ITEM-001: Profile component

- **Observer:** a player, through the head of a player.
- **773 form:** a Boolean, then a full game profile when it is true or a partial profile when it is
  false, then a skin patch. A full profile has the UUID, the name and the properties. A partial
  profile has an optional name, an optional UUID and the properties. The skin patch has an
  optional texture, cape, elytra and model.
- **772 form:** an optional name of up to 16 characters, an optional UUID and the properties.
- **Behavior:** the down hop writes the name, the UUID and the properties of the profile. It
  removes the skin patch.
- **Where:** the rule applies to the component `minecraft:profile` in each stack.
- **Count:** each profile with a present field in its skin patch adds 1 to `degraded`
  (TR772-GEN-004). A skin patch with four absent fields adds nothing.
- **Experiment, server capture:** the head with the name `Steve` is `01 05 Steve 00 00` in 1.21.8:
  a present name, no UUID and no properties. In 1.21.10, it is the Boolean false, the same three
  fields and four absent fields of the skin patch. The head with a texture has the texture as a
  present String.

Provenance: `black_box_confirmed` (server capture). Kind: wire. Confidence: high.

### TR772-ITEM-002: Patch against the defaults of 772

- **Observer:** the client of 772.
- **Behavior:** the component types and their ids are equal in both versions.
- **Client:** the client builds a stack from the patch and from the defaults of its own item. It
  drops each added entry that is equal to the default of the item. It drops each removal of a type
  that the item has no default for.
- **Item of the defaults:** the defaults are those of the 772 item of the stack. This is the item
  after the join by key, the rename of TR772-GEN-003 and the substitute of TR772-SUB-003.
  `assets/mcrs/protocol_translation/772/item_defaults.json` gives the default components of each
  772 item, in the persistent form.
- **Down hop:** the down hop does not compare an entry with the default of the 772 item. It
  keeps each added entry and each removal that the other rules of this document keep. The client
  drops the entries that are equal to the default and the removals with no default.
- **Equal value:** the client compares the value of an entry with the default. The down hop has
  no part in this comparison.
- **Where:** the rule applies to the patch of each stack in the network form. This includes a
  nested stack and a stack in entity data. A stack in NBT, for example the item of a hover, does
  not change by this rule. The client drops the same entries there.
- **Result:** the stack of the client is the same with and without these entries.
- **Different defaults:** these defaults of a 773 item differ from the defaults of the 772 item
  with the same key, or with the old key of the rename. No other default of these items differs.
  A substitute of TR772-SUB-003 is another item with its own defaults, and the down hop compares
  with them.
  - In 773, 82 spawn eggs have a default `minecraft:entity_data` with the id of their entity type.
    In 772, they have none.
  - `minecraft:enchanted_book` has the rarity `rare` in 773 and `uncommon` in 772.
  - `minecraft:iron_chain` of 773 has the `minecraft:item_model` `minecraft:iron_chain` and the
    `minecraft:item_name` with the key `block.minecraft.iron_chain`. `minecraft:chain` of 772 has
    `minecraft:chain` and `block.minecraft.chain`.
- **A default that differs:** the down hop adds no entry for a default of 773 that differs from
  the default of 772. An enchanted book with no rarity in its patch thus has the rarity
  `uncommon` in the client of 772. A chain has the name and the model of 772. This result is
  accepted. An added entry would make the server send the slot again at each click, because the
  hash of the stack of the client would differ.
- **Count:** an entry that the client drops has no effect on the stack of the client. The rule
  adds to no counter (TR777-GEN-004, step 7).
- **Block predicates:** the blocks of `minecraft:can_place_on` and `minecraft:can_break` map by
  TR772-SUB-001. TR772-ITEM-004 gives their form.
- **Experiment, item patch:** the client of 1.21.8 gets 1 stone with the added
  `minecraft:max_stack_size` 64 and the removed `minecraft:custom_name`. In its `container_click`,
  the carried stack is 1 stone with no added component and no removed component. The client thus
  drops each entry that is equal to the default and each removal with no default.

Provenance: `black_box_confirmed` (`item_defaults.json` of both versions) for the defaults,
`black_box_confirmed` (item patch) for the client, `design` for the patch of the down hop and for
a default that differs. Reason: the client drops an entry that is equal to its default, so the
stack of the client is the same with and without the entry. A comparison in the hop changes no
result that an observer sees. An added entry for a default that differs stays in the stack of the
client. Each hash of that stack then differs from the hash of the server (TRC-CLM-005). Kind: wire.
Confidence: high.

### TR772-ITEM-003: Entity data and block entity data

- **Observer:** the client of 772, and a player in creative mode.
- **773 form:** the value of `minecraft:entity_data` is the id of an entity type, a VarInt, then
  one network NBT with a Compound. The value of `minecraft:block_entity_data` is the id of a block
  entity type, a VarInt, then one network NBT with a Compound. The Compound has no key `id`.
- **772 form:** the value of each of the two components is one network NBT with a Compound. The
  key `id` of the Compound is a String with the key of the type.
- **First protocol:** 773 is the first protocol with the 773 form. 772 is the last protocol with
  the 772 form.
- **Down hop:** the hop writes the Compound with the added key `id`. The value is the 773 key of
  the type, also for a type with no form in 772 or with a substitute. The hop does not change the
  other keys.
- **Up hop:** the hop removes the key `id` from the Compound. It maps the value by a join by key
  into the registry `minecraft:entity_type` or `minecraft:block_entity_type` of 773. It writes the
  id of the type, then the Compound.
- **Bees:** `minecraft:bees` is a list of occupants. Each occupant has its entity data, then the
  VarInt `ticks_in_hive` and the VarInt `min_ticks_in_hive`. The entity data of an occupant has the
  773 form or the 772 form of `minecraft:entity_data`. The down hop and the up hop change it as
  they change `minecraft:entity_data`. They do not change the other fields of an occupant.
- **Where:** the rule applies to the two components and to `minecraft:bees` in each stack. This
  includes a nested stack and a stack in entity data.
- **Key with no namespace:** the up hop reads `id` as a resource location. A key with no
  namespace has the namespace `minecraft`. Thus `bee` joins as `minecraft:bee`. The loader of
  1.21.8 keeps such a key, as the component sweep shows.
- **Error of the up hop:** a Compound with no String `id`, or with a key that is not in the
  registry of 773, has no 773 form. For `minecraft:entity_data` and `minecraft:block_entity_data`,
  the hop removes the component from the stack. For `minecraft:bees`, the hop removes the occupant
  from the list. Each removed component and each removed occupant adds 1 to `pruned`
  (TR777-GEN-004, step 3). The other values of the stack have a 773 form, so the hop does not close
  the session for this one value.
- **Bee with no id:** the loader of 1.21.8 accepts the entity data of an occupant with no key
  `id`. The loader of 1.21.10 rejects it. Thus a client of 772 in creative mode can hold such an
  occupant, and the error of the up hop applies to it.
- **Saved form:** the saved form of the two components, and of the entity data of an occupant, is
  the 772 form in both versions. The hash of a claim (TR772-SB-004) is thus the same.
- **Other components:** `minecraft:bucket_entity_data` and `minecraft:custom_data` have the 772
  form in both versions. The hop does not change them.
- **Experiment, server capture:** in 1.21.10, the entity data of the spawn egg is the VarInt 29,
  then a Compound with no key `id`. `data get` of the inventory shows the key `id` in the entity
  data and in the block entity data in both versions. The bucket entity data and the custom data
  have the same bytes in both versions.
- **Experiment, component forms:** in 1.21.8, the occupant of a beehive is a Compound with the key
  `id`, then the VarInt 5 and the VarInt 10. In 1.21.10, it is the VarInt id of `minecraft:bee`,
  then the Compound with no key `id`, then the same two VarInts. `data get` shows the key `id` in
  both versions. A bee with no key `id` gives a stack in 1.21.8. In 1.21.10, `give` fails with a
  malformed `minecraft:bees` component that has no element `id`.

Provenance: `black_box_confirmed` (`tools/vanilla-server/experiments/entity-data-forms/run.sh`
with `VANILLA_RELEASE` 1.21.8 and 1.21.10, a stack from `give` of each component, server capture,
component forms) for the forms, the saved form and the other components, `design` for the keys
and the error.
Reason: the 773 key gives back the same stack in the up hop and the same hash. Kind: wire.
Confidence: high.

### TR772-ITEM-004: Block predicates

- **Observer:** a player in adventure mode.
- **Form:** `minecraft:can_place_on` and `minecraft:can_break` have the same network form in 772
  and 773. Each is a list of block predicates. A block predicate has an optional holder set of
  blocks, an optional list of block state properties, an optional NBT and then the data component
  predicate.
- **Data component predicate:** it has the list of exact components, then the map of partial
  predicates.
  - The list of exact components is a VarInt count, then for each entry the VarInt id of a
    component type and the value of that type.
  - The map of partial predicates is a VarInt count, then for each entry the VarInt id of a data
    component predicate type and one network NBT with the value.
  - No Boolean comes before the id of an entry in either version.
- **Types of partial predicates:** the registry of the data component predicate types is equal in
  772 and 773. It has 14 entries.
- **Behavior:** the down hop maps each block id of a holder set by TR772-SUB-001. It maps each
  component of the exact list by section 8.
- **Keys in a partial predicate:** in the NBT of each partial predicate, each key of a static
  registry maps by section 3, at each depth. Examples are the item keys of `minecraft:container`
  and of `minecraft:bundle_contents`. The value has the persistent form of its type, so the down
  hop finds a key by its field, never by the value of a String.
- **Client agreement:** the client of 772 decodes the NBT of a partial predicate against its own
  registries. An item key that 772 does not have closes the session at the packet.
- **Count:** a substitute of a key adds to no counter (TR777-GEN-004, step 5).
- **Experiment, predicate form:** a stone with `can_break` for `minecraft:chest` and the partial
  predicate `minecraft:damage` has the same bytes in both versions, except the id of the chest.
  After the count 1 of partial predicates comes the id 0, `minecraft:damage`, and then the NBT
  Compound. A stone with `can_place_on` has two partial predicates, the ids 0 and 4, and one exact
  component, a custom name. A stone with a `minecraft:container` predicate for
  `minecraft:copper_nugget` has the predicate id 5 and the NBT
  `{items: {contains: [{items: "minecraft:copper_nugget"}]}}` in 1.21.10.
- **Experiment, unknown keys:** the client of 1.21.8 closes the session at a `container_set_slot`
  with that predicate. The text is an error that names the decode of `container_set_slot`. The
  same body with `minecraft:iron_nugget` does not close the session.

Provenance: `black_box_confirmed` (predicate form, unknown keys) for the forms, the registry and
the client agreement, `design` for the map. Kind: wire. Confidence: high.

### TR772-ITEM-005: Lock of a container

- **Observer:** the client of 772.
- **Form:** the value of `minecraft:lock` is one network NBT with a Compound in both versions. The
  Compound is the persistent form of an item predicate. It has the optional keys `items`, `count`,
  `components` and `predicates`.
  - `items` is an item key, a list of item keys or an item tag.
  - `components` is a compound of exact components in the persistent form.
  - `predicates` is a compound of partial predicates in the persistent form.
- **Same form:** the item predicate has the same persistent form in 772 and 773. In both versions,
  each key of `predicates` is a data component predicate type of TR772-ITEM-004. The loader of each
  version rejects a data component type as a key of `predicates`.
- **Down hop:** the hop keeps the Compound. It maps each key of a static registry by section 3, at
  each depth. It finds a key by its field, never by the value of a String. Examples are the item
  keys of `items` and the item keys of a partial predicate `minecraft:container`.
  1. A text in `components` maps by TR772-TXT-001 and TR772-TXT-002. A value of
     `minecraft:debug_stick_state` in `components` changes by TR772-ITEM-007.
  2. `minecraft:profile` in `components` loses the keys `texture`, `cape`, `elytra` and `model`, as
     TR772-TXT-002, item 3, states.
  3. In `components`, the key `id` of `minecraft:entity_data`, of `minecraft:block_entity_data` and
     of the entity data of each occupant of `minecraft:bees` keeps the 773 key (TR772-ITEM-003).
  4. A tag name does not change (TR772-CFG-004).
- **Client agreement:** the client of 772 decodes the Compound against its own registries. A key
  that 772 does not have closes the session at the packet.
- **Tag name:** the client of 772 also closes the session at a tag name that it did not get in the
  update tags packet. The down hop keeps each tag of `minecraft:item` of the server in that packet (TR772-CFG-004).
  Thus each tag that the server has is known to the client. The hop does not check a tag name in a
  lock against the tags, and it keeps a tag name that the server did not send.
- **No 772 form:** a Compound that is not an item predicate of 773 has no 772 form. The down hop
  then removes the component `minecraft:lock` from the patch. Each removed component adds 1 to
  `degraded` (TR772-GEN-004). This item is an exception to item "Untranslatable value" of
  TR772-GEN-004: the hop does not close the session for this value.
- **Lock in other places:** a lock with no 772 form can also be in a test or in a stack in NBT.
  The down hop then removes the lock from the list or the compound that holds it directly:
  1. an entry `minecraft:lock` of an exact component list of a block predicate (TR772-ITEM-004);
  2. a key `minecraft:lock` of a compound `components` of an item predicate in NBT. Examples are
     the compound `components` of another lock, and of an item predicate in a partial predicate
     `minecraft:container`;
  3. a key `minecraft:lock` of a compound `components` of a stack in NBT, for example the item of
     a hover (TR772-TXT-002);
  4. a component `minecraft:lock` of the patch of a nested stack in the network form. This
     applies also to a stack in the value of an entry of an exact component list.
- **Holder of a removed lock:** the list or the compound that held the lock stays, with its other
  entries. The down hop removes an inner lock before it checks the lock that holds it. Thus a lock
  whose only value with no 772 form is an inner lock stays without that inner lock.
- **Count in other places:** each removed lock adds 1 to `degraded` (TR772-GEN-004). The removal of
  an entry of a test makes the test true for more stacks (TR777-GEN-004, item "Entries of a
  test"). The hop does not close the session, and it delivers the packet.
- **Result in a block predicate:** a block predicate with a removed lock entry is true for more
  blocks. In adventure mode, the client of 772 can then predict a dig or a place that the server
  refuses. The server checks the block predicate with its own stack and puts the block back.
- **Equal registries:** the registry of the data component types and the registry of the data
  component predicate types are equal in 772 and 773. Each key of another static registry has a
  substitute or a rule of section 3 (TR772-GEN-004, item "Complete tables"). A block key of
  `minecraft:debug_stick_state` has the rule TR772-ITEM-007 of section 8. Thus a valid item
  predicate of 773 always has a 772 form.
- **Two keys with one substitute:** a list of item keys can hold two source-only keys with the same
  substitute, or a key and its substitute. The down hop keeps each entry of the list, so the list
  then holds the same key two times. The client of 772 accepts such a list.
- **Up hop:** in a stack from the client, the hop maps each key of the Compound by a join by key,
  at each depth. `minecraft:chain` becomes `minecraft:iron_chain` (TR772-SB-003). Each other key
  of 772 is also a key of 773.
- **Count:** a substitute adds to no counter (TR777-GEN-004, step 5). A removed skin patch and an
  object content add as TR772-TXT-002 states.
- **Hash:** a lock with a substitute has another persistent form in the client. Its hash then
  differs from the hash of the server, with the result of TRC-CLM-005.
- **Experiment, component forms:** each lock has the same bytes in both versions: the component id
  69, then one network NBT with a Compound. `data get` shows the same Compound in both versions.
  Both versions reject `minecraft:custom_name` as a key of `predicates`. The error names an
  unknown key of the registry `minecraft:data_component_predicate_type`.
- **Experiment, value forms:** the client of 1.21.8 answers the ping after the lock whose list
  holds `minecraft:iron_nugget` two times.
- **Experiment, lock tag:** the client of 1.21.8 answers the ping after the lock with
  `#minecraft:planks`. It closes the session at the lock with `#mcrs:none`. The text names the
  decode of `container_set_slot`.
- **Experiment, lock injection:** the client of 1.21.8 closes the session at the slot with
  `minecraft:copper_nugget`. The text names the decode of `container_set_slot`. In the control run
  with `minecraft:iron_nugget`, the client answers both pings and stays in the session.

Provenance: `black_box_confirmed` (component forms, lock injection, value forms, lock tag) for the forms and the client
agreement, `design` for the map and for the removal. Reason: the client of 772 has no form for a
key that only 773 has. A removed lock closes no session, and the server checks each lock with its
own stack. By item "Equal registries", only a lock that a client of 773 also rejects has no 772
form. The removal of one entry of a test costs less than a closed session, and the removal at
the direct holder keeps each other entry. The hops 775 to 777 remove an entry of a test in the
same way (TR777-GEN-004). Kind: wire. Confidence: high.

### TR772-ITEM-006: Other components

- **Observer:** the client of 772.
- **Behavior:** each component type that no other rule of section 8 names has the same network
  form and the same persistent form in 772 and 773. In its value, the down hop changes only the ids
  and the keys of static registries by section 3, and the texts by section 7.
- **Types with no such value:** the values of these types hold no id and no text. They hold no key
  of a static registry that has a source-only key. The down hop does not change them, in the network form and in
  the persistent form.
  - `minecraft:intangible_projectile`: an empty Compound.
  - `minecraft:map_decorations`: a Compound of decorations. The name of a decoration is free
    text. `type` of a decoration is a key of `minecraft:map_decoration_type`, and this registry is
    equal in 772 and 773.
  - `minecraft:recipes`: a List of recipe keys.
  - `minecraft:container_loot`: a Compound with the loot table key `loot_table` and the Long
    `seed`.
- **Keys of a data registry:** the client of 772 does not check a recipe key or a loot table key
  against a registry. It accepts a key that no data pack of the server has. Thus a recipe or a loot
  table that only the server of 773 has needs no change.
- **Debug stick:** `minecraft:debug_stick_state` changes by TR772-ITEM-007.
- **Experiment, saved components:** the client of 1.21.8 answers each ping after the stones with
  `minecraft:recipes`, `minecraft:container_loot`, `minecraft:intangible_projectile` and
  `minecraft:map_decorations`. The recipe key and the loot table key are `mcrs:none`. It closes the
  session at the decoration type `mcrs:none`. The report of the close names the decode of
  `container_set_slot` and the unknown key of `minecraft:map_decoration_type`.
- **Types with a likely difference:** the component forms experiment compares these types in
  detail:
  - `minecraft:blocks_attacks`: the type of a damage reduction is a tag, a damage type key or a
    list of keys in both versions. `bypassed_by` is a tag in both versions.
  - `minecraft:charged_projectiles`: the server of each version sends a crossbow with 1025
    projectiles. The down hop applies no limit to the list.
  - `minecraft:map_color`: an Int in both versions.
  - `minecraft:trim` and `minecraft:provides_trim_material`: a direct trim material has the keys
    `asset_name`, `override_armor_assets` and `description` in both versions. Both loaders drop
    the key `overrides`. Both loaders reject a material with `palette_id` and no `asset_name`.
  - `minecraft:instrument`: a direct instrument has the keys `sound_event`, `use_duration`,
    `range` and `description` in both versions. Both loaders drop the key `durability_damage`.
- **Experiment, component forms:** the stacks of these types have the same bytes in both versions,
  except the ids of items and of sound events. `data get` shows the same persistent forms.
- **Experiment, component sweep:** both versions give a stack for the same 81 types, and reject
  the same 11 samples with the same error. The sample of `minecraft:bees` gives a stack only in
  1.21.8. It has the entity data of the bee as a String. The loader of 1.21.8 reads that String as
  a Compound, and the loader of 1.21.10 rejects it. This difference is in the loader, not in the
  network form.
  - 72 stacks have the same bytes in both versions.
  - The stacks of `minecraft:consumable`, `minecraft:use_remainder`, `minecraft:equippable`,
    `minecraft:charged_projectiles` and `minecraft:instrument` differ only in the ids of items and
    of sound events.
  - The two entries of `minecraft:enchantments` come in the other order. The order of the
    entries is not part of the form, and the down hop keeps the order of the server.
  - `minecraft:entity_data`, `minecraft:block_entity_data` and `minecraft:profile` differ as
    TR772-ITEM-003 and TR772-ITEM-001 state.

  `data get` gives the same persistent form for each type, except `minecraft:profile` and
  `minecraft:bees`.
- **Experiment, component sweep, second part:** with a valid value, 7 of the 11 rejected samples
  give a stack in both versions. The other four types are in the component forms experiment.
  - `minecraft:max_damage`, `minecraft:can_place_on`, `minecraft:damage_resistant`,
    `minecraft:provides_banner_patterns` and `minecraft:container` have the same bytes.
  - `minecraft:bundle_contents` and `minecraft:pot_decorations` differ only in the ids of items.
  - `data get` gives the same persistent forms.
  - Both versions reject `minecraft:creative_slot_lock` and `minecraft:map_post_processing` as an
    unknown item component. These two types have no persistent form.
- **Types with no persistent form:** the down hop does not change the value of
  `minecraft:creative_slot_lock` and of `minecraft:map_post_processing`. The registry of the
  component types is equal in both versions (TR772-ITEM-005, item "Equal registries"). No
  experiment observes the network form of these two types (TQ-09).

Provenance: `black_box_confirmed` (component forms, component sweep) for each type with a
persistent form, `black_box_confirmed` (`registries.json` of both versions, saved components) for
the types with no such value and for the keys of a data registry, `design` for the two types with
no persistent form. Kind: wire. Confidence: high.

### TR772-ITEM-007: State of a debug stick

- **Observer:** the client of 772, and a player in creative mode.
- **Form:** the value of `minecraft:debug_stick_state` is one network NBT with a Compound, in both
  versions. Each key of the Compound is a block key. Its value is a String, the name of a property
  of that block.
- **Client agreement:** the client of 772 decodes the Compound against its own blocks. A block key
  that 772 does not have closes the session at the packet. A property name that the block of 772
  does not have also closes the session.
- **Blocks:** each block key of 773 that is not a source-only key has a block of 772 with the same
  properties. For `minecraft:iron_chain`, this is the block `minecraft:chain` of 772.
- **Down hop:**
  1. It writes `minecraft:chain` for the key `minecraft:iron_chain`, with the same property name.
     773 has no block `minecraft:chain`, so the new key is not a duplicate.
  2. It removes each entry whose key is a source-only key of `minecraft:block`. It does not use the
     substitute of TR772-SUB-001.
  3. The other entries do not change. A Compound with no entry stays as an empty Compound.
- **Where:** the rule applies to each value of the type, in the network form and in the persistent
  form. This includes a nested stack, a stack in entity data, an entry of an exact component list,
  the compound `components` of a hover and the compound `components` of an item predicate in NBT.
- **Count:** each removed entry adds 1 to `degraded` (TR772-GEN-004). The rename of step 1 adds to
  no counter (TR777-GEN-004, step 7).
- **Result for a player:** the debug stick of the client of 772 has no selected property for a
  block that only 773 has. The server uses its own stack when the player uses the debug stick. In
  creative mode, the client can send its stack back to the server. The server stack then loses
  the entry.
- **Up hop:** in a stack from the client, the hop writes `minecraft:iron_chain` for the key
  `minecraft:chain`. Each other block key of 772 is also a block key of 773 (TR772-SB-003).
- **Experiment, saved components:** the client of 1.21.8 stays in the session after a stone with
  `{"minecraft:oak_log": "axis"}`. It closes the session at a stone with
  `{"minecraft:copper_chest": "facing"}`, and at a stone with `{"minecraft:stone": "axis"}`. Each
  report of the close names the decode of `container_set_slot`. The first names the unknown block
  key, and the second names a property that the block does not have.

Provenance: `black_box_confirmed` (`blocks.json` of both versions) for the blocks and their
properties, `black_box_confirmed` (saved components) for the client agreement, `design` for the
removal. Reason: a substitute block can lack the property of the source block, and two source keys
can have one substitute. The same change of each value keeps two equal values equal, for example a
stack and the exact component list that tests it. Kind: wire. Confidence: high.

---

## 9. Command tree

### TR772-CMD-001: Argument types

- **Observer:** the client of 772 and a player.
- **Behavior:** the argument types have the same keys and ids in both versions. Their properties
  have the same form.
- **Resource argument:** the down hop changes each resource argument by `translation-777.md`,
  TR777-CMD-005, with 772 in place of 26.3. The input is the tree that the hop of 773 writes. The
  three cases apply, in their order:
  1. **Held:** the client of 772 holds the registry. The argument does not change.
  2. **In 772, not held:** the type changes by the table of case 2 of TR777-CMD-005.
  3. **Absent:** the registry is not a registry of 772. The argument becomes
     `minecraft:resource_location` with no properties.
- **Held registries:** the held registries of the client of 772 are the static registries of
  `assets/mcrs/protocol_translation/772/registries.json` and the 21 synchronized registries of
  TR772-CFG-002.
- **Absent registries:** a registry is absent when it is a static registry of
  `assets/mcrs/protocol_translation/773/registries.json` and not a static registry of 772. These
  are `minecraft:debug_subscription`, `minecraft:incoming_rpc_methods` and
  `minecraft:outgoing_rpc_methods`. Each other registry of 773 is also a registry of 772, because
  the two versions have the same data registries (TR772-CFG-002, item "Data registries"). Thus a
  registry name that is in neither static list is in case 1 or in case 2.
- **Vanilla tree:** the trees of 1.21.8 and 1.21.10 have the same resource arguments. Each argument
  of the type `minecraft:resource`, `minecraft:resource_or_tag` or `minecraft:resource_selector`
  has a held registry, so case 1 applies. Each other resource argument has the type
  `minecraft:resource_key`, `minecraft:resource_or_tag_key` or `minecraft:resource_location`, with
  a registry of 772. Such an argument does not change.
- **Plugin commands:** case 2, and case 3, apply only to a command of a plugin or a data pack.
- **Counters:** no case adds to a loss counter, as TR777-CMD-005 states.
- **Copy:** the queue copy applies this rule. The rule keeps no state of the session.
- **Experiment, reports:** the registries of 1.21.8 are those of 1.21.10, less the three absent
  registries. The command reports of both versions have the same 16 pairs of a resource argument
  type and a registry.

Provenance: `black_box_confirmed` (`registries.json` of both versions, reports) for the types,
the registries and the vanilla tree, `design` for the cases. Reason: as TR777-CMD-005. Kind: wire.
Confidence: medium.

---

## 10. Serverbound

### TR772-SB-001: Debug subscription

- **Observer:** an operator of the server, through the chart of the tick time.
- **772 form:** `debug_sample_subscription` names one sample type. After one such packet, the
  server of 772 sends `debug_sample` in each tick. It does not stop while the session is open.
- **773 form:** `debug_subscription_request` holds the set of subscriptions. The set stays until the
  next request.
- **Behavior:** for each `debug_sample_subscription`, the up hop writes a request with the set
  `minecraft:dedicated_server_tick_time`.
- **Behavior:** the up hop never writes a request with an empty set. The hop thus never
  unsubscribes the client from the debug sample, and the samples stop only at the end of the
  session, as on a server of 772. This choice is accepted.
- **Experiment, debug sample:** after one `debug_sample_subscription`, the server of 1.21.8 sends
  20 samples each second for 155 seconds, until the bot leaves. The server of 1.21.10 sends the
  samples from the request with the set until the request with the empty set, and then no sample.

Provenance: `black_box_confirmed` (`registries.json`) for the key, `black_box_confirmed` (debug
sample) for the forms and the behaviour of each server, `design` for the emulation. Reason: the
result does not depend on how often the client of 772 sends the packet. Kind: semantic. Confidence:
high.

### TR772-SB-002: Moves of the player

- **Observer:** a user of the library.
- **Behavior:** the serverbound moves keep their bodies. The up hop keeps no value from them.
  TR772-PLAY-004 states the result for the rotation of the player.

Provenance: `design`. Kind: wire. Confidence: medium.

### TR772-SB-003: Item stacks from the client

- **Observer:** a player in creative mode.
- **Behavior:** the up hop maps each item, each component type and each id of an item stack by a
  join by key. `minecraft:chain` becomes `minecraft:iron_chain`. Each other key of 772 in these
  registries is also a key of 773.
- **Substitutes:** a substitute stays the 772 item. For example, an iron nugget that substitutes a
  copper nugget comes back as an iron nugget.
- **Entity data:** `minecraft:entity_data`, `minecraft:block_entity_data` and the entity data of
  each occupant of `minecraft:bees` change their form by TR772-ITEM-003.
- **Lock:** the keys of `minecraft:lock` change by TR772-ITEM-005, item "Up hop".
- **Debug stick:** the keys of `minecraft:debug_stick_state` change by TR772-ITEM-007, item "Up
  hop".
- **Error:** a stack that does not decode closes the session as a protocol close
  (TR772-GEN-004).

Provenance: `black_box_confirmed` (`registries.json`) for the keys, `design` for the map. Kind:
wire. Confidence: medium.

### TR772-SB-004: Hashed stacks of a container click

- **Observer:** a player.
- **Behavior:** the up hop changes each claim as `translation-claims.md`, TRC-CLM-002 to
  TRC-CLM-004, states. It maps the item id and the id of each component type by a join by key. It
  keeps each hash value and the count.
- **Different persistent forms of this hop:** these types are safe (TRC-HOP-001). A hash that
  differs follows TRC-CLM-005.
  - `minecraft:profile` with a skin patch;
  - each component with a text that has object content (TR772-TXT-001);
  - each component with a text whose hover changes by TR772-TXT-002;
  - each component whose value holds a key with a substitute of section 3. Examples are an item of
    `minecraft:container` and an item key of `minecraft:lock` (TR772-ITEM-005).
  - each component that loses a lock by TR772-ITEM-005, item "Lock in other places".
  - `minecraft:debug_stick_state` with an entry that TR772-ITEM-007 removes or renames.
- **Different defaults of this hop:** TR772-ITEM-002.
- **Never-matching claim:** the up hop sends it only when it cannot map an id of the claim
  (TRC-CLM-003, TRC-CLM-004).

Provenance: `design`. Reason: an owner decision makes an untranslatable claim a never-matching
claim. Kind: semantic. Confidence: medium.

---

## 11. Degradations

Each row is a result that a player of 772 sees, and the rule that states it.

| Result | Rule |
|--------|------|
| the code of conduct shows as a dialog | TR772-EMU-001 |
| a player who declines the rules leaves at once, with the text of a protocol close and no text about the rules | TR772-EMU-001 |
| a copper block of 773 looks like its iron or plain substitute | TR772-SUB-001 |
| a shelf is a full block of planks, and a copper golem statue a full copper block | TR772-SUB-001 |
| a waterlogged shelf or copper golem statue shows no water | TR772-SUB-001 |
| a statistic of a new block, item or entity type is not in the statistics | TR772-SUB-007 |
| a shelf shows no items | TR772-SUB-002 |
| copper tools look like stone tools, and copper armour like chainmail | TR772-SUB-003 |
| a copper golem looks like an allay | TR772-SUB-004 |
| some new sounds do not play | TR772-SUB-005 |
| a copper torch has a normal flame | TR772-SUB-006 |
| an explosion shows no particles at its blocks | TR772-PLAY-003 |
| a compass can point to a spawn of another dimension | TR772-PLAY-005 |
| a mannequin is a player with no name tag and no description | TR772-EMU-002, TR772-EMU-003 |
| a mannequin with an unsigned skin or a partial profile shows the default skin of its UUID | TR772-EMU-002 |
| a mannequin whose spawn is not in a bundle, and whose profile has properties, shows the default skin first, and then spawns again with its profile | TR772-EMU-002 |
| a packet of a mannequin that comes before its first entity data, and that is not an entity packet of the writer copy, has no effect | TR772-EMU-002 |
| a relative turn from the server, for example `rotate` with `~`, does not include the turns of the player after the last absolute rotation from the server | TR772-PLAY-004 |
| the dig of a copper chest takes another time; with no pickaxe, the client ends it first and the server puts the block back | TR772-SUB-001 |
| a copper golem statue takes longer to dig with no pickaxe | TR772-SUB-001 |
| a sprite or a head in a text shows as a key in brackets | TR772-TXT-001 |
| the hover of a new item or entity shows its substitute, and the hover of a mannequin shows a player | TR772-TXT-002 |
| a player head loses its skin overrides | TR772-ITEM-001 |
| an enchanted book has the name colour of the rarity `uncommon` | TR772-ITEM-002 |
| a creative stack with entity data that has no valid `id` loses that component | TR772-ITEM-003 |
| a creative beehive loses each bee whose entity data has no valid `id` | TR772-ITEM-003 |
| a container lock with a value of 773 that is not an item predicate is not in the stack of the client | TR772-ITEM-005 |
| a block predicate that tests such a lock is true for more blocks, so the client can predict a dig or a place that the server refuses | TR772-ITEM-005 |
| the tooltip of a hover does not show a value with no 772 form, and a hover with an `id`, a `count` or a `uuid` with no 772 form shows no tooltip | TR772-TXT-002 |
| a debug stick in a creative inventory loses its selected property for a block that only 773 has | TR772-ITEM-007 |

---

## 12. Intentional deviations

None.

## 13. Unresolved

Each item names the experiment that decides it, and the reason that it is not run now.

- **TQ-02: Shapes of 1.21.x** (TR772-SUB-001). The collision boxes come from 26.1.2. The rule
  assumes the same boxes in 1.21.8 and 1.21.10. The dig shows the destroy times of three pairs in
  1.21.x, and the other pairs also come from 26.1.2. The golden `block_facts` of
  `tools/vanilla-oracle/older-release/` decides each value for a release with a patch. It has no
  patch for 1.21.x. This item blocks no rule of the hop. The generating rule and the list of
  overrides fix each substitute. The answer changes only the expected result for a player, not
  the packets of the hop.
- **TQ-05: Look of the NPC** (TR772-EMU-002). Confirm that the client of 772 shows the skin of a
  signed profile, and that it shows the default skin for an unsigned one. Confirm the pose and the
  equipment of the NPC. A picture of the client of 1.21.8 decides it. The input agent of 1.21.x
  in `tools/vanilla-client` makes no picture and reports no entity. This item blocks no rule of
  the hop. The hop sends the same packets for each answer. Only the rows of section 11 for the
  look of an NPC depend on the answer.
- **TQ-07: Code of conduct dialog** (TR772-EMU-001). Confirm that a client of 772 shows a
  confirmation dialog in the configuration state, and sends `custom_click_action` for each button.
  A server of 772 sends no dialog in the configuration state, so a vanilla server is not a witness.
  `inject.py` of `translation-776/` can send the dialog in the configuration state, but the input
  agent of 1.21.x has no action for a button of a dialog. This item blocks no rule of the hop. The hop sends and
  receives the same packets for each answer. A negative answer leaves a client of 772 with no way
  to accept the rules, and then a new rule is necessary.
- **TQ-08: Packet for an unknown entity** (TR772-EMU-002). Confirm that the client of 1.21.8
  ignores `update_attributes` and `set_passengers` for an entity id that it does not have, and
  stays in the session. The experiment client injection sends each packet with an unknown id and
  then a `ping`, as the experiment unknown keys does. It is not run, because it decides only a row
  of section 11 and the hop sends the same packets for each answer.
- **TQ-09: Network form of two components** (TR772-ITEM-006). Confirm that the client of 1.21.8
  decodes `minecraft:creative_slot_lock` and `minecraft:map_post_processing` in the form that a
  server of 1.21.10 writes. These types have no persistent form, so `give` cannot make them. An
  injection of a slot with each type, then a `ping`, as in the experiment unknown keys, decides
  it. It is not run, because the registry of the component types is equal in both versions, and
  the hop sends the same packets for each answer.
