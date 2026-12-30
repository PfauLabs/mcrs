# Translation between 26.3 and 26.2: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states what a 26.2 client sees when it plays on a server that sends packets in the
form of 26.3. The server translates each packet between the two versions. The 26.2 client has
protocol version 776, and the form of 26.3 has protocol version 777.

The login is in `login.md`. The translation between 26.4 and 26.3 is in `translation-777.md`.
This document states the translation of the CONFIGURATION and PLAY states and of the chunk data.
It states only what the 26.2 client, a player or a user of the library can see.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **clientbound**, **serverbound**: as `login.md`, section 0.1, defines
  them.
- **Source version**: 26.3. A packet comes to this hop in the form of this version. It comes from
  a server of 26.3, or it is the output of the down hop of `translation-777.md`.
- **Target version**: 26.2. The client reads and writes each packet in the form of this version.
- **Chain**: a session of a 26.2 client with a 26.4 server uses two hops. A clientbound packet
  goes through the down hop of `translation-777.md`, and then through the down hop of this
  document. A serverbound packet goes through the up hop of this document, and then through the
  up hop of `translation-777.md`.
- **Down hop**, **up hop**, **key**, **join by key**, **version report**, **source-only key**,
  **substitute**, **override list**, **counter**, **counted degradation**, **body** and **packed
  angle**: as `translation-777.md`, section 0.1, defines them. Read 26.3 in place of 26.4, and 26.2 in place
  of 26.3.
- **Claim**, **never-matching claim**, **unsafe type** and **false match**: as
  `translation-claims.md`, section 0.1, defines them.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". A rule with the label `design` states a translation choice.
The reference has no translation, so such a rule is never a deviation.

A rule with the label `black_box_confirmed` cites a file of `assets/mcrs/protocol_translation/` or
an experiment of section 0.3. A fact from the reference that an experiment confirms has the label
`source_suggested_black_box_confirmed`. Section 11 lists each question that no experiment answers
yet.

### 0.3 Artefacts cited

- `assets/mcrs/protocol_translation/776/`: the version report of 26.2. `schema.json` gives protocol 776, release
  26.2 and data version 4903.
- `assets/mcrs/protocol_translation/777/`: the version report of 26.3. `schema.json` gives protocol 777, release
  26.3 and data version 5023.
- In each folder, `packets.json` gives the packet tables, `registries.json` the static
  registries, `blocks.json` the block states and `item_defaults.json` the default components of
  each item.

The experiments below run each release with the tools of `README.md`, section "Experiments". The
scripts are in `tools/vanilla-server/experiments/translation-776/` and in
`tools/vanilla-oracle/older-release/`. A rule cites an experiment by its name.

- **Server capture:**
  1. Run `run.sh` for 26.2 with `commands-776.txt` and `actions-776.txt`.
  2. Run `run.sh` for 26.3 with `commands-777.txt` and `actions-777.txt`.
  3. Decode each `session.cap` with `decode.py`.

  The console lines set blocks, block entities, entities, particles, sounds and advancements. The
  bot of `tools/vanilla-server/experiments/bot.py` joins in survival mode, digs two blocks, uses a dragon egg and uses a cushion.
- **Client capture:** run `run.sh` for each release with `client-commands.txt` and
  `CLIENT_INPUT=client-input.txt`. The vanilla client of that release plays behind the frame tee
  of `tools/mcrs_minecraft_client_recorder`. The client attacks a pig, uses an item on a block,
  uses an item, digs, changes the dig direction, edits both sides of a sign and rides a boat.
- **Client drop and chat:** run `run.sh` for each release with `client-commands.txt` and
  `CLIENT_INPUT=client-drop-input.txt`. The client drops one item with the drop key and sends the
  chat message "hello" with no chat session.
- **Cushion seat:** run `run.sh` for 26.2 with `commands-cushion.txt` and
  `CLIENT_INPUT=client-cushion-input.txt`. The client clicks an interaction entity of width 1.0 and
  height 0.25. The console then seats the client on it, and the client presses the forward key.
- **Seat size:** run `run.sh` for 26.2 with `commands-seat-776.txt` and for 26.3 with
  `commands-seat-777.txt`. Twelve volume selectors measure the box of the entity, and the bot rides it.
- **Slot source:** run `run.sh` for each release with `commands-slot-source.txt` and
  `DATAPACK=pack-slot-source`. The data pack adds the slot source `test:first`. The console tests
  the slots of a chest with a slot range, an id and an inline value.
- **Filter mask:** start `filter-stub.py` on port 25641. Then run `run.sh` for each release with
  `commands-filter.txt`, `actions-filter.txt`, `PROPERTIES=properties-filter.txt` and
  `OBSERVER=20`. The bot turns on text filtering and sends the chat message "hello". The stub
  filters the characters 1, 2 and 3 of the message.
- **Summon sweep:** run `run.sh` for each release with `commands-summon-all.txt` and
  `BOT_SECONDS=60`. Then run `entity_data.py` on the two `session.cap` files. The console summons
  one entity of each type near the bot, with a name, a glow and no gravity.
- **Observer capture:** run `run.sh` for each release with `commands-swing.txt`,
  `actions-swing-776.txt` or `actions-swing-777.txt`, and `OBSERVER=60`. A second bot records what
  another player sees while the first bot uses items, attacks a pig, sleeps and rides a boat.
- **Body decode:**
  1. Write the bodies of the server capture of 26.3 with the report `registry-nbt` of
     `decode.py`.
  2. Decode these bodies with the golden `registry_bodies` of `older-release/run.sh` for 26.2.
  3. Change the bodies with `bodies.py`, which applies TR776-CFG-002 and TR776-CFG-004.
  4. Decode the result with the same golden for 26.2.
- **Component encode:** run the golden `item_plain` of `older-release/run.sh` for 26.2 and for
  26.3. Give it `tools/item-component-samples/cases.json` and `older-release/cases-776.json`.
  Compare the bytes and the hash of each row.
- **Trim forms:** the experiment of `translation-774.md` with the same name. Compare the
  captures of 26.2 and 26.3.
- **Block facts:** run the golden `block_facts` of `older-release/run.sh` for 26.2 and for 26.3.
  Give it `block-facts-26.2.txt` or `block-facts-26.3.txt`: the blocks of TR776-SUB-002 and their
  substitutes, each in some states.
- **Bounce:** run `run.sh` for each release with `commands-bounce-776.txt` or
  `commands-bounce-777.txt`. An armor stand falls on a shelf mushroom in 26.3, and on a cocoa pod
  in 26.2. The bot records the moves of the armor stand.
- **Particle colours:** run `colours.py` with the client jar of each release, as
  `tools/vanilla-client` downloads it.
- **Particle modes:** run `run.sh` for each release with `commands-particles.txt` and
  `actions-particles-776.txt` or `actions-particles-777.txt`. The bot feeds a brown mooshroom
  twice.
- **Same bodies:** run `run.sh` for each release with `commands-same.txt`, `OBSERVER=40` and
  `BOT_SECONDS=20`. The console puts the bot in a team, changes a biome and changes the world
  border. The observer records `player_info_remove` when the bot leaves.
- **Events:** run `run.sh` for each release with `commands-events.txt`, `actions-events.txt` and
  `OBSERVER=30`. Two splash potions break, a shulker loses its block, and the bot eats a chorus
  fruit, uses `/me` and opens a written book.
- **Vehicle:** run `run.sh` for each release with `commands-vehicle.txt` and
  `actions-vehicle-776.txt` or `actions-vehicle-777.txt`. The bot rides a boat and moves it 40
  blocks in one packet, and the server puts the boat back.
- **Off hand:** run `run.sh` for each release with `commands-offhand.txt`,
  `actions-offhand-776.txt` or `actions-offhand-777.txt`, and `OBSERVER=30`. The bot throws a
  snowball from the off hand. In 26.2, it also swings the off hand alone.
- **Player actions:** run `run.sh` for each release with `commands-actions.txt`,
  `actions-actions-776.txt` or `actions-actions-777.txt`, and `OBSERVER=30`. The bot drops one
  item, swaps its hands, drops a stack, and starts and stops a dig.
- **Confirmation:** run `run.sh` for 26.2 with `commands-confirmation.txt`,
  `actions-confirmation.txt` and `BOT_SECONDS=10`, one time for each mode of `--confirm`. The mode
  gives the answer of the bot to each teleport. The console teleports the bot, and the bot then
  sends one probe move. The console reads the position and the rotation of the bot. Run it also for
  26.3 with `--confirm=none`.
- **Accept of 26.3:** run `run.sh` for 26.3 with `commands-confirmation.txt`, `--confirm=none` and
  `BOT_SECONDS=10`, one time with each of these two files:
  1. With `actions-accept-777.txt`, the accept has the destination, the yaw 190 and the pitch 120.
     A probe move comes in the same client tick.
  2. With `actions-accept-far-777.txt`, the accept has a position 1000 blocks from the destination.
- **Two positions:** run `run.sh` for 26.2 with `commands-confirmation.txt`,
  `actions-two-positions.txt` and `BOT_SECONDS=10`. The bot sends two positions in one client tick.
  Run it for 26.3 in each of these four states:
  1. No teleport is pending: the same files.
  2. A teleport is pending: add `--confirm=none`.
  3. The bot rides: use `commands-two-positions-ride.txt`.
  4. The client has not loaded: use `actions-two-positions-load.txt` and `--no-loaded`.
- **Teleport out of a boat:** run `run.sh` for 26.3 with `commands-ride-teleport.txt`,
  `actions-ride-teleport-777.txt` and `BOT_SECONDS=14`. The bot moves a boat 8 blocks, and the
  console then teleports the bot by a relative position.
- **Recording:** `tools/vanilla-server/experiments/translation-776/recordings/teleport-confirmation.txt`
  holds the result of each run of "Confirmation", "Accept of 26.3", "Two positions" and "Teleport out
  of a boat", one section for each run.
- **Attack strength:** run `run.sh` for each release with `commands-strength.txt` and
  `actions-strength-776.txt` or `actions-strength-777.txt`. The bot hits a pig with the hand. Two
  seconds later, it swings the arm and hits the pig again one tick after the swing.
- **Client injection:** run `run.sh` for each release with `commands-inject.txt`,
  `CLIENT_INPUT=client-inject-input.txt` and `INJECT=inject-776.txt` or `inject-777.txt`. The
  injector `inject.py` adds frames to the session when the client sends a marker as a chat
  message. The particle report of the client gives the position and the velocity of each new
  particle. The steps are these:
  1. The console line `particle minecraft:end_rod 0.5 103 0.5 1 0 0 0.1 0` runs.
  2. The marker `parts` adds `level_particles` packets of the end rod particle. 26.2 gets three
     packets of count 0 and one packet of count 64. 26.3 gets one packet of count 0 and one packet of count 64 for each of
     the modes 0, 1 and 2.
  3. The marker `chats` adds `custom_chat_completions` with the actions add, set and remove, and
     `delete_chat` with a full signature.
  4. In 26.2 only, the marker `entities` adds entity packets for the id 1000000, which the server
     never spawns.
  5. The marker `bad` adds a `set_entity_data` with one extra byte. This is the control: the
     client must close the session.
- **Client chat and debug:** run `run.sh` for each release with `commands-inject.txt` and
  `CLIENT_INPUT=client-chat-debug-input.txt`. The offline client sends the command
  `/say hello there` and the chat message "hi". It types `/function a` and then `b` in the chat
  screen. Then it opens the debug screen, turns its tick time chart on and off, and closes it.
- **Structure block:** run `run.sh` for each release with `commands-structure.txt`,
  `actions-structure.txt` and `BOT_SECONDS=15`. The bot sends `set_structure_block` for two
  structure blocks, with a value in each field. The console then reads each block entity with
  `data get block`.
- **Value sweep:** run `run.sh` for 26.2 with `commands-summon-values-776.txt` and for 26.3 with
  `commands-summon-values-777.txt`, with `BOT_SECONDS=60`. The console summons each entity type
  with values that are not the default, such as air, health, age, poses, effects, block states
  and items. Then run `entity_data.py` on the two captures of the summon sweep and the two
  captures of the value sweep.
- **Serializer sweep:** run `run.sh` for each release with `commands-summon-serializers.txt` and
  `BOT_SECONDS=20`. The console summons nine entities with a value of a serializer that the other
  sweeps do not show: variants and sound variants, an owner, a trusted player, a rotation of a
  display and a player profile. Two blocks of sand fall. Then add its two captures to the input of
  `entity_data.py`.
- **Item entity data:** run `run.sh` for each release with `commands-item-entity-data.txt`. Three
  dispensers fire an enderman spawn egg. Its `minecraft:entity_data` has `carriedBlockState` in
  the 26.2 form, in the 26.3 compound form or as the 26.3 String `"minecraft:sand"`. A fourth
  dispenser fires an axolotl bucket with `Age`, `Health` and `NoAI` in
  `minecraft:bucket_entity_data`. The console then reads each entity with `data get entity`.
- **Entity data encode:** run the golden `item_plain` of `older-release/run.sh` for 26.2 and for
  26.3 with `older-release/cases-entity-data.json`. Compare the wire bytes and the hash of each
  row.
- **Trade and map:** run `run.sh` for 26.2 with `commands-trade-776.txt` and
  `actions-trade-776.txt`, and for 26.3 with `commands-trade-777.txt` and `actions-trade-777.txt`.
  Set `BOT_SECONDS=38`. The steps are these:
  1. The console gives the bot each recipe.
  2. The bot uses a villager with two offers, and then it opens a barrel.
  3. The bot uses an empty map. Then it holds a map with a decoration in its components, and it
     uses that map on a banner with a name.
  4. The bot sleeps in a bed, a red bed in 26.2 and a straw bed in 26.3, and requests its
     statistics.
  5. The console moves the bot 200 blocks east.
- **Hover:** run `run.sh` for 26.3 with `commands-hover-777.txt` of `translation-775/`. The
  console makes the bot an operator. It gives the bot a red cushion and a poplar boat with
  `minecraft:waxed`, and summons a cushion and a poplar boat. Decode the NBT of each
  `system_chat`.
- **Hover injection:** as the experiment of `translation-775.md` with the same name, for the 26.2
  client. The frames name the keys of 26.3 and of 26.2.
- **Carrier injection and login reason:** as the experiments of `translation-775.md` with the same
  names, for the 26.2 client. The source-only key is `minecraft:red_cushion`.
- **Bundle weight:** run `run.sh` for 26.2 with `commands-bundle.txt`,
  `CLIENT_INPUT=client-bundle-input.txt`, `NO_TEE=1` and an empty `INJECT` file. The client gets
  two bundles, each with 16 snow, and two stacks of 64 snow, in survival mode. Only the snow in the
  first bundle has `minecraft:max_stack_size` = 16. The client clicks each stack of 64 snow onto
  the next bundle, and then reads its inventory with `data get entity`.
- **Pot sides:** run `run.sh` for 26.2 with `commands-pot-776.txt` and for 26.3 with
  `commands-pot-777.txt`. The run needs no bot. The console sets decorated pots with sherds in the
  form of the release, and puts the loot of each pot in a chest. `data get block` writes the
  sherds and the items of each chest to `server.log`.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TR776-GEN` | the general rules of the translation |
| `TR776-CFG` | the CONFIGURATION state: registries, known packs, tags |
| `TR776-SUB` | the substitutes of source-only keys and the changed values |
| `TR776-CHK` | the chunk data |
| `TR776-PLAY` | the PLAY packets, clientbound |
| `TR776-ENT` | entity types and entity data |
| `TR776-CMD` | the command tree |
| `TR776-SB` | the serverbound packets |

### 0.5 Scope

In scope: each packet of the CONFIGURATION and PLAY states in both directions in a translated
session.

Out of scope: the handshake, STATUS and LOGIN (`login.md`). The tables of these states are equal in
both versions, so this hop does not change them. The one exception is the text of
`login_disconnect`, which maps by TR776-SUB-013. Also out of scope: the frame format
(`compression.md`) and a server of 26.2 with a client of 26.3.

---

## 1. General rules

### TR776-GEN-001: Packet ids

- **Observer:** the 26.2 client.
- **Behavior:** as TR777-GEN-001, with 26.3 and 26.2 in place of 26.4 and 26.3.
- **Changes of the tables:**
  - CONFIGURATION, clientbound: 26.3 has 21 packets, and 26.2 has 20. 26.3 adds
    `minecraft:post_effects` (TR776-PLAY-009).
  - PLAY, clientbound: 26.3 has 144 packets, and 26.2 has 141. 26.3 adds
    `minecraft:add_transient_block` and `minecraft:post_effects` (TR776-PLAY-009), and
    `minecraft:swing_animation` (TR776-PLAY-007).
  - PLAY, serverbound: both tables have 69 packets. 26.3 has `minecraft:punch`, and 26.2 has
    `minecraft:swing` (TR776-SB-001). The two packets have different places in the tables. Thus
    the up hop must map each serverbound packet by its name, not by its id.
  - CONFIGURATION, serverbound, LOGIN, STATUS and the handshake: the tables are equal.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/packets.json`,
`assets/mcrs/protocol_translation/777/packets.json`). Kind: wire. Confidence: high.

### TR776-GEN-002: Ids of registry entries

- **Observer:** the 26.2 client.
- **Behavior:** as TR777-GEN-002, with 26.3 and 26.2 in place of 26.4 and 26.3.
- **Set of registries:** the ids differ in these static registries. A packet carries the numeric
  id of each.

| Registry | Entries, 26.3 to 26.2 | Rule for a source-only key |
|----------|-----------------------|----------------------------|
| `minecraft:block` | 1286 to 1196 | TR776-SUB-002 |
| `minecraft:item` | 1658 to 1537 | TR776-SUB-003 |
| `minecraft:entity_type` | 161 to 158 | TR776-SUB-004 |
| `minecraft:data_component_type` | 122 to 111 | TR776-SUB-009 |
| `minecraft:sound_event` | 1991 to 1968 | TR776-SUB-005 |
| `minecraft:particle_type` | 128 to 125 | TR776-SUB-006 |
| `minecraft:map_decoration_type` | 40 to 35 | TR776-SUB-007 |
| `minecraft:custom_stat` | 78 to 77 | TR776-SUB-008 |
| `minecraft:command_argument_type` | 62 to 57 | TR776-CMD-001 |

- **Order:** in each registry of the table except `minecraft:block`, the keys of 26.2 have the same
  order in 26.3. In `minecraft:block`, 26.3 moves `minecraft:smooth_stone_slab` and
  `minecraft:purpur_slab`. Thus the map of block ids is not an offset. It is a join by key.
- **Data component types:** 26.2 has two keys that 26.3 does not have:
  `minecraft:swing_animation` and `minecraft:map_color`. TR776-SUB-009 gives their rules.
- **Registries with no numeric id in a packet:** the ids or the names of these registries also
  differ, but no packet carries their numeric ids. They are `minecraft:environment_attribute`,
  `minecraft:context_key_set`, the context provider types, the worldgen types of TR776-CFG-005 and
  `minecraft:block_type`.
- **Same ids:** the ids of `minecraft:menu`, `minecraft:block_entity_type`,
  `minecraft:mob_effect`, `minecraft:potion`, `minecraft:fluid`,
  `minecraft:point_of_interest_type`, `minecraft:game_event`, `minecraft:attribute`,
  `minecraft:consume_effect_type`, `minecraft:slot_display` and `minecraft:recipe_display` are
  equal in both versions.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/777/registries.json`) for the counts and the order, `design` for the map.
Kind: wire. Confidence: high.

### TR776-GEN-003: A rule for each packet

- **Observer:** a user of the library.
- **Behavior:** as TR777-GEN-003, with 26.3 and 26.2 in place of 26.4 and 26.3.
- **Chain:** the input of this down hop can be the output of the down hop of `translation-777.md`.
  An emulation of that hop is a 26.3 packet. It goes through this hop by the rules of this
  document. An example is the explosion packet of TR777-PLAY-006 (TR776-PLAY-005).
- **Chain, up hop:** the output of this up hop is a 26.3 packet. It is the input of the up hop of
  `translation-777.md` when the server has the form of 26.4.
- **Complete tables:** each source-only key in the set of TR776-GEN-002 has a substitute or a rule
  of section 3.

Provenance: `design`. Reason: one hop for each pair of versions lets each hop stay small, and a
chain of hops serves an older client. Kind: semantic. Confidence: high.

### TR776-GEN-004: Limits of the output

- **Observer:** the 26.2 client and a user of the library.
- **Count of packets:** one 26.3 packet gives a bounded count of 26.2 packets:

| Rule | 26.2 packets for one 26.3 packet |
|------|----------------------------------|
| TR776-PLAY-004 | at most one for each step |
| TR776-PLAY-006 | at most the configured limit, 64 by default |
| TR776-ENT-001 | two for a cushion |
| each other rule | at most one |

- **Size of a packet:** each 26.2 packet of the down hop obeys the frame limits of
  `compression.md`, FRAME-003. A 26.2 packet that does not fit is an untranslatable value
  (TR777-GEN-003). The server closes the session as an internal close.
- **Depth:** the down hop reads a nested value to a depth of at most 512. This applies to NBT
  (`nbt-quota.md`), to a nested slot display and to a nested text. A deeper value is an
  untranslatable value.
- **Up hop:** one 26.2 packet gives at most one 26.3 packet.

Provenance: `design`. Reason: a bound on each hop keeps the cost of a chain known for each input
packet. Kind: semantic. Confidence: medium.

### TR776-GEN-005: Signed chat

- **Observer:** the 26.2 client, the 26.3 server and a player.
- **Signed packets:** these are the packets of a client with a chat session:
  - clientbound `player_chat` with a signature;
  - serverbound `chat` with a signature;
  - serverbound `chat_command_signed` with one or more argument signatures;
  - serverbound `chat_session_update`.
- **Behavior:** each hop sends each signed packet on. It never drops a signed packet. It keeps the
  index, the sender, the session, the signature, the message text, the time, the salt, the
  argument signatures, the list of the last seen messages and the public key with the same bytes.
- **Parts outside the signature:** in `player_chat`, the unsigned content, the filter mask and the
  bound chat type are not signed. TR776-PLAY-011 changes the filter mask. A chat type by registry
  id keeps its id, because TR776-CFG-002 keeps each entry of a synchronized registry. The hover
  rule TR776-SUB-013 can change the unsigned content, the names and the styles of an inline chat
  type.
- **Result:** a changed byte of a signed part fails the check of the signature. Thus no change of
  the hop can make a message valid that its sender did not sign.

Provenance: `design`. Reason: there is no test account with a chat session, and the first user of
this hop is an offline server. A drop is the other choice. A drop breaks the count of the
messages that the client and the server keep for a session, and this can close the session. A
signed packet that goes through unchanged gives no false acceptance. Kind: semantic. Confidence:
medium.

---

## 2. Configuration

### TR776-CFG-001: Known packs

- **Observer:** the 26.2 client.
- **Behavior:** as TR777-CFG-001, with 26.3 and 26.2 in place of 26.4 and 26.3.
- **Experiment:** in the client capture, the 26.3 server offers the core pack of version 26.3.
  The 26.2 server offers version 26.2, and the 26.2 client answers with the core pack of version
  26.2.

Provenance: `black_box_confirmed` (client capture) for the pack version and the answer, `design` for
the rest. Kind: wire. Confidence: high.

### TR776-CFG-002: Synchronized registries

- **Observer:** the 26.2 client.
- **Behavior:** 26.3 sends three synchronized registries that 26.2 does not synchronize. The
  server sends no registry data packet for them:
  - `minecraft:block_transformer`;
  - `minecraft:worldgen/block_state_provider`;
  - `minecraft:decorated_pot_pattern`. 26.2 has this registry as a static registry.

  Each such registry adds 1 to `pruned` (TR777-GEN-004).
- **Behavior:** the down hop sends each other registry data packet in the order of the server. It
  keeps each entry of the packet, in the same order. Thus a numeric id of an entry does not change.
  An entry that only 26.3 has also stays, for example the biome `minecraft:dappled_forest`. The
  26.2 client accepts it, because these registries are data-driven.
- **Decorated pot patterns:** the 26.2 client takes the patterns from its static registry. A 26.3
  pattern with a key that 26.2 does not have is not on the 26.2 client.
- **Experiment:** the server capture shows the same order of the registry data packets in both
  versions. The 26.3 server sends the three registries above after the others. In the body decode,
  the 26.2 decode fails on each body of these three registries with "no synchronized registry".
  It accepts each body of `minecraft:dappled_forest`.

Provenance: `black_box_confirmed` (server capture, body decode). Kind: wire. Confidence: high.

### TR776-CFG-003: What the 26.2 client accepts in a synchronized registry

- **Observer:** the 26.2 client.
- **Behavior:** as TR777-CFG-003, with 26.2 in place of 26.3. The 26.2 client ignores a field of a
  body that its form does not have. A key of a static registry that 26.2 does not have is an error
  of the decode.
- **Experiment:** the body decode with the option `--cases` of `bodies.py`. The 26.2 decode
  accepts an enchantment effect with an extra field, and an instrument with `durability_damage`.
  It fails on an instrument with a sound event key that 26.2 does not have.

Provenance: `black_box_confirmed` (body decode). Kind: client agreement. Confidence: high.

### TR776-CFG-004: Changes of a body

- **Observer:** the 26.2 client.
- **Behavior:** the down hop changes each body by these rules.
  1. **Trim material:** 26.3 has one palette identifier, for example `minecraft:trim/iron`. 26.2
     has an asset name and a map of overrides for the equipment assets.
     - The asset name is the path of the palette identifier after its last `/`. For
       `minecraft:trim/iron`, it is `iron`.
     - For the asset names `iron`, `netherite`, `copper`, `gold` and `diamond`, the map has one
       entry. The key is the equipment asset `minecraft:<n>`, and the value is `<n>_darker`. `<n>`
       is the asset name.
     - For each other asset name, the map is empty.
  2. **Instrument:** 26.3 adds the optional field `durability_damage`. The down hop keeps it,
     because the 26.2 client ignores it. In 26.3, the use duration can be 0. In 26.2, it must be
     more than 0. The down hop writes 0.05 seconds in place of 0. This adds 1 to `degraded`
     (`translation-777.md`, TR777-GEN-004).
  3. **Source-only key of a static registry:** each reference by key to a sound event, an item, a
     block, a particle type or another static entry maps by section 3. A source-only sound key
     with no substitute becomes the direct form of a sound event, as TR777-CFG-004 item 2 states.
  4. **Environment attributes:** 26.3 adds `minecraft:gameplay/straw_bed_rule`,
     `minecraft:gameplay/natural_mob_spawns` and
     `minecraft:gameplay/creature_world_gen_spawn_probability`. None of them is syncable, so the
     26.3 server does not send them. The down hop removes such a key when it is in an attribute map.
     Each removed key adds 1 to `pruned` (TR777-GEN-004).
  5. **References by key:** each String in a body that names an entry maps by TR776-CFG-006.
  6. **Conditions of an enchantment:** in 26.3, the type of a condition has the field name `type`.
     In 26.2, it has the field name `condition`. The down hop renames the field in each condition
     of the field `requirements` of an enchantment effect. It also renames it in each condition of
     the fields `terms` and `term` of a condition, at each depth.
  7. **Damage source tags:** in 26.3, each `id` of the list `tags` of a damage source predicate is
     a tag with the prefix `#`, for example `#minecraft:is_fire`. In 26.2, it has no prefix. The
     down hop removes the prefix.
  8. **Block state of an enchantment effect:** in 26.3, the field `block_state` of the effects
     `minecraft:replace_block` and `minecraft:replace_disk` has three forms: a block state, a typed
     block state provider, or a key of the registry `minecraft:worldgen/block_state_provider`. In
     26.2, it is a typed block state provider. The down hop writes the 26.2 provider
     `{type: "minecraft:simple_state_provider", state: S}`.
     - When the 26.3 value is a block state, S is that block state in the 26.2 form of
       TR776-CFG-006.
     - When the 26.3 value is a typed provider or a key, S is `{Name: "minecraft:air"}`.
  9. **Modifier `append` of an environment attribute:** in 26.3, an attribute of a biome can be
     `{modifier: "append", argument: X}`. 26.2 does not have this modifier. The down hop writes X
     as the value of the attribute. Each other modifier has the same form in both versions.
  10. **Potion predicate:** each `minecraft:potion_contents` predicate in a condition of an
     enchantment changes by TR776-SUB-009, item 8, and it has the count of that item.
- **Behavior:** each other body stays the same. A colour attribute of an environment has the same
  text form in both versions.
- **Experiment:** in the body decode, the 26.2 decode fails on 20 enchantments, on 11 trim
  materials and on 4 nether biomes in the 26.3 form. Each error names a field of item 1, 6, 7, 8
  or 9. After `bodies.py`, each of the 398 bodies decodes. With the option `--cases`, the 26.2
  decode accepts each block state provider of 26.3 after item 8, as a key and as a body. It fails
  on an instrument with a use duration of 0.
- **Enabled features:** `update_enabled_features` has the same body in both versions. Both
  versions have the same four feature flags.

Provenance: `black_box_confirmed` (body decode) for the forms, `design` for the asset name, the
overrides, the duration and the state of item 8. Reason: the overrides give the darker trim of
26.2 on armour of the same material. The client never runs the effects of item 8, because they
change blocks only on the server. A 26.3 provider type often has no 26.2 form, so the down hop
writes one form that the client always decodes. Kind: wire. Confidence: high.

### TR776-CFG-005: Tags

- **Observer:** the 26.2 client.
- **Behavior:** the update tags packet of the down hop names each registry by its 26.2 name. Four
  static registries have a different name in each version:

| 26.3 name | 26.2 name |
|-----------|-----------|
| `minecraft:worldgen/carver_type` | `minecraft:worldgen/carver` |
| `minecraft:worldgen/feature_type` | `minecraft:worldgen/feature` |
| `minecraft:worldgen/material_condition_type` | `minecraft:worldgen/material_condition` |
| `minecraft:worldgen/material_rule_type` | `minecraft:worldgen/material_rule` |

- **Behavior:** the down hop removes the tags of each registry that 26.2 does not have. These are
  `minecraft:context_float_provider_type`, `minecraft:context_int_provider_type`,
  `minecraft:context_key_set`, `minecraft:block_transformer` and
  `minecraft:worldgen/block_state_provider`.
- **Decorated pot patterns:** the tags of `minecraft:decorated_pot_pattern` stay. Each entry maps
  by a join by key to the id of the static registry of 26.2. The down hop removes an entry with a
  key that this static registry does not have.
- **Behavior:** in each other registry, each tag keeps its name. Each entry maps by a join by key.
  The down hop removes an entry with a source-only key, as TR777-CFG-005 states.
- **Tags that only 26.2 has:** the down hop adds two tags that the 26.2 client reads. It adds them
  after it removes the source-only entries, and it adds to no counter.
  - The block tag `minecraft:convertable_to_mud` has the entries of the block tag
    `minecraft:convertible_to_mud` of the same packet, in the same order. When the packet has no
    tag `minecraft:convertible_to_mud`, the down hop does not add the tag.
  - The item tag `minecraft:brewing_fuel` has each 26.2 item with the component
    `minecraft:brewing_fuel` in its default components of 26.3, in the order of the 26.2 ids. The
    list comes from `assets/mcrs/protocol_translation/777/item_defaults.json`. With the vanilla
    data, the only entry is `minecraft:blaze_powder`. When the packet has no record of
    `minecraft:item`, the down hop does not add the tag.
- **Same name in the packet:** when the packet already has a tag with one of these two names, for
  example from a data pack, that tag stays and the down hop does not add one.
- **Effect of the two tags:** the 26.2 client predicts with them.
  - A player uses a water bottle on dirt. With the tag, the client swings the arm and shows the mud
    at once. Without the tag, the client does not swing the arm, and it starts to drink the bottle.
  - A player puts blaze powder in the fuel slot of a brewing stand. Without the tag, the client
    refuses the item in this slot until the server corrects the screen.
- **Component of one stack:** 26.3 reads the fuel from the component of the stack, and 26.2 reads
  it from the tag. The tag does not follow a component that one stack adds or removes. The
  prediction of the 26.2 client is then different until the server corrects the screen.
- **Tags that the down hop does not add:** 26.2 also has the block tags
  `minecraft:nether_carver_replaceables` and `minecraft:overworld_carver_replaceables`. Only the
  world generation of the server reads them, so their absence has no effect on the client.
- **Both states:** the rule applies to the update tags packet in CONFIGURATION and in PLAY.
- **Count:** the tags of each removed registry add 1 to `pruned`. Each removed entry adds 1 to
  `pruned` (TR777-GEN-004).

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/777/registries.json`) for the registry names.
`source_suggested_black_box_confirmed` for the arm swing and the drink with a water bottle.
`source_suggested` for the mud that the client shows, for the effect on a brewing stand and for the
two tags that the down hop does not add. `design` for the contents. Kind: wire. Confidence: medium.

**Experiment** (`tools/vanilla-server/experiments/reconfiguration/`): connect a vanilla client of
26.2 and of 26.1.2 to its own server, in survival mode, with a water bottle in the hand and dirt in
front. Send the full update tags packet one time, and the packet without
`minecraft:convertable_to_mud` one time. Press the use key on the top face of the dirt.

Result: with the tag, each client sends `use_item_on` and `swing`. Without the tag, each client
sends `use_item_on` and `use_item`, and no `swing`.

### TR776-CFG-006: References by key in NBT

- **Observer:** the 26.2 client.
- **Scope:** each body of TR776-CFG-004, each NBT value of TR776-CHK-002 and each NBT compound of
  TR776-SUB-012. These values name an entry by a String key, not by a numeric id. The down hop
  finds a reference by its value, as TR777-CFG-006 states.
- **Shapes first:** as TR777-CFG-006, item "Shapes first". The values of `translation-nbt.md`,
  TRN-NBT-002, never change.
- **Mapped set:** the source-only keys of `minecraft:block`, `minecraft:item`,
  `minecraft:entity_type`, `minecraft:sound_event`, `minecraft:particle_type` and
  `minecraft:map_decoration_type`.
- **Behavior:** a String value that is a key of the mapped set maps to its substitute (section 3).
  This applies to a String in a compound and to a String element of a list.
- **Same substitute:** a key can be in more than one registry of the mapped set. In most cases,
  each registry gives the same substitute. Examples: `minecraft:poplar_boat` is an item and an
  entity type, and both map to `minecraft:pale_oak_boat`. `minecraft:straw_bed` is a block and an
  item, and both map to `minecraft:snow`.
- **Conflicts:** these keys have a different substitute in each registry.
  - `minecraft:red_poplar_leaves`, `minecraft:orange_poplar_leaves` and
    `minecraft:yellow_poplar_leaves` are blocks, items and particle types. As the value of a field
    `type`, each is a particle type. The down hop then writes `minecraft:tinted_leaves` in `type`,
    and it adds the field `color` with the Int of TR776-SUB-006. Each other such String maps to the
    block of TR776-SUB-002.
  - `minecraft:shelf_mushroom` is a block and an item. As the value of `Name` in a block state, or
    as the value or an element of a field `blocks`, it is a block, and it maps to
    `minecraft:cocoa`. Each other such String maps to the item `minecraft:cocoa_beans`.
  - `minecraft:cushion` is an entity type. It maps to `minecraft:interaction`. The item keys of
    cushions have the form `minecraft:<c>_cushion`, so they do not conflict.
- **Map decorations:** a key of `minecraft:map_decoration_type` maps only as the value of `type` in
  a compound that also has the fields `x`, `z` and `rotation`. `minecraft:mineshaft` and
  `minecraft:desert_pyramid` are also keys of `minecraft:worldgen/structure_type` in 26.2, and
  such a key keeps its value.
- **Not mapped:** the down hop never maps by value a key of a registry out of the mapped set.
- **Sound with no substitute:** the String becomes the direct form of TR776-CFG-004, item 3. In a
  list, the down hop then writes each element of that list in the direct form.
- **Key of a compound:** in a compound `components` of an item stack, a key or a key with the
  prefix `!` that is a component type of TR776-SUB-009, item 1, is removed with its value. The key
  `minecraft:attack_animation` becomes `minecraft:swing_animation`, as TR776-SUB-009, item 2,
  states. The other items of TR776-SUB-009 apply to the NBT form of each value, with the counts of
  TR776-SUB-009 (`translation-nbt.md`, TRN-NBT-001).
- **Count of a compound key:** each removed key adds 1 to `degraded`, with the condition of
  `translation-777.md`, TR777-GEN-004, item "Same meaning". The item of the stack gives the
  defaults.
- **Block state, 26.3 form:** a compound with a String `id` and an optional compound
  `properties`. The 26.3 server writes `properties` with each property for a state that is not the
  default state. For the default state, it writes only a String with the key of the block.
- **Block state, 26.2 form:** a compound with a String `Name` and an optional compound
  `Properties`.
- **Block state fields:** these fields hold a block state in the NBT of an entity or a block
  entity: `BlockState`, `block_state`, `carriedBlockState`, `inBlockState`, `DisplayState` and
  `blockState`. The down hop finds a block state only by these field names. A compound with `id`
  can also be an item stack or an entity, so the down hop does not find a block state by its value.
- **Block state, map:** in each block state field, the down hop writes the 26.2 form of the state.
  - A String gives a compound with `Name` and no `Properties`.
  - A compound gives `Name` from `id`, and `Properties` from `properties` when it is present.
  - A compound that already has `Name` keeps its form.
- **Block state, substitute:** the state then maps by TR776-SUB-001 and TR776-SUB-002, with the
  same result as a state id:
  - the down hop removes each property that the 26.2 block does not have;
  - a reversed `facing` of TR776-SUB-002 is reversed in `Properties`;
  - for `minecraft:straw_bed`, `Properties` gets `layers` = `"3"`.
- **Bodies:** in a body of `minecraft:enchantment`, the field `block_state` follows TR776-CFG-004,
  item 8, not this rule.
- **Experiment, NBT forms:**
  1. Run `run.sh` for 26.2 with `commands-nbt-776.txt`, and for 26.3 with `commands-nbt-777.txt`.
     The console lines summon a minecart, a primed TNT and an arrow with a stair state. Then they
     push a stair with a piston while the tick is frozen. For 26.3, they also summon a falling
     block with the 26.2 form.
  2. Run the server capture. Its console lines summon a block display and an enderman with a stair
     state, a block display with sand, and a spawner of a falling block.
  3. Read the result of each `data get` in the server log, and the spawner in the chunk data.

  Result: the 26.2 server writes `Name` and `Properties` with each property in each of the six
  fields. The 26.3 server writes `id` and `properties` with each property for the stair, and the
  String `"minecraft:sand"` for sand. The 26.3 server rejects a summon with the 26.2 form.
- **Postcondition:** no reference by key to a key of the mapped set reaches the 26.2 client. The
  exceptions are those of TR777-CFG-006, item "Postcondition".

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/777/registries.json`) for the keys and the conflicts,
`source_suggested_black_box_confirmed` (NBT forms) for the block state fields and forms, `design`
for the map. Reason: the 26.2 client decodes a key of a static registry in a body or in a block
entity, and a source-only key stops the decode. A list of field names is exact, and a test of each
compound by its value can change an item stack. Kind: wire. Confidence: medium.

---

## 3. Substitutes and changed values

### TR776-SUB-001: Block states

- **Observer:** the 26.2 client and a player.
- **Behavior:** as TR777-SUB-001, with 26.3 and 26.2 in place of 26.4 and 26.3. The requirements
  and the preferences are the same.
- **Same blocks:** each block with a key of 26.2 has the same properties and the same values in
  both versions. Thus its state maps by a join by key and by its property values.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/blocks.json`,
`assets/mcrs/protocol_translation/777/blocks.json`) for the properties, `design` for the rule. Kind: semantic.
Confidence: medium.

### TR776-SUB-002: Override list of blocks

- **Observer:** the 26.2 client and a player.
- **Behavior:** each 26.3 block in the first column maps to the 26.2 block in the second column.
  `<w>` is a suffix of a wood block: `planks`, `sapling`, `log`, `wood`, `sign`, `wall_sign`,
  `hanging_sign`, `wall_hanging_sign`, `pressure_plate`, `trapdoor`, `button`, `stairs`, `slab`,
  `fence_gate`, `fence`, `door` or `shelf`. `<c>` is one of the 16 dye colours.

| 26.3 block | Substitute in 26.2 | Destroy time, 26.3 to 26.2 | Properties |
|------------|--------------------|----------------------------|------------|
| `minecraft:poplar_<w>` | `minecraft:pale_oak_<w>` | equal | all stay |
| `minecraft:stripped_poplar_log`, `minecraft:stripped_poplar_wood` | `minecraft:stripped_pale_oak_log`, `minecraft:stripped_pale_oak_wood` | 2.0 to 2.0 | all stay |
| `minecraft:potted_poplar_sapling` | `minecraft:potted_pale_oak_sapling` | 0 to 0 | none |
| `minecraft:red_poplar_leaves` | `minecraft:cherry_leaves` | 0.2 to 0.2 | all stay |
| `minecraft:orange_poplar_leaves`, `minecraft:yellow_poplar_leaves` | `minecraft:birch_leaves` | 0.2 to 0.2 | all stay |
| `minecraft:straw_bed` | `minecraft:snow` with `layers` = 3 | 0.2 to 0.1 | `facing`, `occupied` and `part` are dropped |
| `minecraft:red_shrub` | `minecraft:crimson_roots` | 0 to 0 | none |
| `minecraft:shelf_mushroom` | `minecraft:cocoa` | 0 to 0.2 | `age` stays, `facing` is reversed |
| `minecraft:<c>_wool_stairs` | `minecraft:quartz_stairs` | 0.8 to 0.8 | all stay |
| `minecraft:<c>_wool_slab` | `minecraft:mud_brick_slab` | 0.8 to 1.5 | all stay |
| `minecraft:<c>_concrete_stairs` | `minecraft:smooth_quartz_stairs` | 1.8 to 2.0 | all stay |
| `minecraft:<c>_concrete_slab` | `minecraft:smooth_quartz_slab` | 1.8 to 2.0 | all stay |

- **Poplar:** each poplar block has the same shape, the same tool and the same destroy time as its
  pale oak block. Each `minecraft:pale_oak_<w>` key exists in 26.2.
- **Kept values:** each value of a kept property is also a value of that property in the
  substitute. The `age` of `minecraft:shelf_mushroom` is 0 or 1, and `minecraft:cocoa` accepts both.
- **Reversed facing:** the `facing` of a shelf mushroom points away from its wall. The `facing` of
  a cocoa pod points to its log. The down hop thus writes the opposite direction.
- **Missed requirements:** no 26.2 block has the shape of these blocks.
  - `minecraft:straw_bed` has a collision of 4 pixels. On the head half, a pillow makes one half
    of the block 1 pixel higher. `minecraft:snow` with 3 layers has a collision of 4 pixels over
    the full block. The server can thus correct the position of a player on the pillow.
  - `minecraft:shelf_mushroom` has a small shelf near the wall, and an entity bounces on it.
    `minecraft:cocoa` has a different box, and no entity bounces on it. The player gets a setback
    after a bounce.
- **Missed preferences:**
  - `minecraft:straw_bed` is mineable with a hoe and needs no tool. `minecraft:snow` is mineable
    with a shovel, and it needs the correct tool for drops. With the hand or a hoe, the dig of the
    client is slower, and never a delayed break. With a shovel, the dig of the client is faster than
    on the server, so it can be a delayed break.
  - A wool stair or slab needs no tool. Its substitute is mineable with a pickaxe, and it needs the
    correct tool for drops. The dig of the client is thus slower with the hand, and never a delayed
    break. A dig with a pickaxe is faster on the client than on the server, so it can be a delayed
    break.
  - A concrete stair or slab and its substitute both need a pickaxe. The destroy time of the
    substitute is more, so the dig of the client is slower, and never a delayed break.
- **Look:** a straw bed shows as snow, and a shelf mushroom as a cocoa pod. A wool or concrete
  stair or slab shows as quartz or mud bricks.
- **Experiment:** the block facts give the destroy times of the table, the tool requirements and
  the collision boxes of each block in some states. The report `block-tags` of `decode.py` on the
  server capture gives the tags `minecraft:mineable/<tool>` of each version.
  - A shelf mushroom with `facing` north has its shelf at the south side of the block. A cocoa pod
    with `facing` south is at the south side.
  - Among the 26.2 blocks of the experiment, only `minecraft:snow` with 3 layers has a collision
    of 4 pixels over the full block.
  - In the bounce experiment, the armor stand bounces some times on the shelf mushroom, with a
    sound at each bounce. It stays on the cocoa pod.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/blocks.json`,
`assets/mcrs/protocol_translation/777/blocks.json`) for the keys and the properties,
`black_box_confirmed` (block facts, server capture, bounce) for the destroy times, the tools,
the shapes and the bounce, `design` for the choices. Reason: each substitute meets the most requirements and
preferences of TR776-SUB-001 that a 26.2 block allows. Kind: semantic. Confidence: medium.

### TR776-SUB-003: Items

- **Observer:** the 26.2 client and a player.
- **Behavior:** an item with a key of 26.2 keeps its key.
- **Block items:** the item of a block of TR776-SUB-002 maps to the item of the substitute block.
  `minecraft:straw_bed` maps to `minecraft:snow`, `minecraft:red_shrub` to
  `minecraft:crimson_roots`, and `minecraft:shelf_mushroom` to `minecraft:cocoa_beans`.
- **Other items:**

| 26.3 item | Substitute in 26.2 |
|-----------|--------------------|
| `minecraft:poplar_boat` | `minecraft:pale_oak_boat` |
| `minecraft:poplar_chest_boat` | `minecraft:pale_oak_chest_boat` |
| `minecraft:<c>_cushion` | `minecraft:<c>_carpet` |
| each explorer map of the list below | `minecraft:filled_map` |

- **Explorer maps:** 26.3 adds 16 map items. They are `minecraft:ocean_monument_map`,
  `minecraft:woodland_mansion_map`, `minecraft:buried_trial_chambers_map`,
  `minecraft:jungle_pyramid_map`, `minecraft:swamp_hut_map`, `minecraft:desert_village_map`,
  `minecraft:plains_village_map`, `minecraft:savanna_village_map`, `minecraft:snowy_village_map`,
  `minecraft:taiga_village_map`, `minecraft:buried_treasure_map`,
  `minecraft:buried_ancient_city_map`, `minecraft:buried_mineshaft_map`,
  `minecraft:desert_pyramid_map`, `minecraft:abandoned_camp_map` and
  `minecraft:warm_ocean_ruins_map`. The patch of the stack keeps the map id and the decorations.
- **Components:** the client takes the default components from the substitute item. The patch of
  the stack maps by TR776-SUB-009, and TR776-SUB-011 adds values to it.
- **Cooldown group:** the group of `cooldown` and of a stack maps by `translation-nbt.md`,
  TRN-NBT-006.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/777/registries.json`) for the keys, `design` for the substitutes. Reason: the
26.2 client has no model and no name for a new item. Kind: semantic. Confidence: medium.

### TR776-SUB-004: Entity types

| 26.3 entity type | Substitute in 26.2 |
|------------------|--------------------|
| `minecraft:cushion` | `minecraft:interaction` (TR776-ENT-001) |
| `minecraft:poplar_boat` | `minecraft:pale_oak_boat` |
| `minecraft:poplar_chest_boat` | `minecraft:pale_oak_chest_boat` |

- **Behavior:** each other entity type keeps its key.
- **Boats:** a poplar boat has the same entity data as a pale oak boat in both versions.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/777/registries.json`) for the keys, `design` for the substitutes. Reason: a
player can click and ride an interaction entity, as a player sits on a cushion (TR776-ENT-001,
seat size). Kind: semantic. Confidence: high.

### TR776-SUB-005: Sound events

- **Observer:** a player.
- **Behavior:** a sound event key of 26.2 keeps its key.
- **Override list:** a source-only sound key in the first column maps to the key of the second
  column. `<e>` is the last part of the key, and it is the same in both columns.

| 26.3 sound | Substitute in 26.2 | Values of `<e>` |
|------------|--------------------|-----------------|
| `block.poplar_leaves.<e>` | `block.grass.<e>` | `break`, `fall`, `hit`, `place`, `step` |
| `block.straw_bed.<e>` | `block.grass.<e>` | `break`, `fall`, `hit`, `place`, `step` |
| `block.straw_bed.break_leave` | `block.grass.break` | |
| `block.red_shrub.<e>` | `block.roots.<e>` | `break`, `place` |
| `block.shelf_mushroom.<e>` | `block.fungus.<e>` | `break`, `fall`, `place`, `step` |
| `entity.cushion.break` | `block.wool.break` | |
| `entity.cushion.place` | `block.wool.place` | |
| `entity.cushion.sit`, `entity.cushion.get_up` | `block.wool.step` | |

- **Namespace:** each key of the table is in the namespace `minecraft`.
- **Other source-only sounds:** `block.poplar_leaves.ambient` and `block.shelf_mushroom.bounce`
  become the direct form of the sound event, as TR777-SUB-005 states. The 26.2 client then plays
  nothing, unless a resource pack has that sound.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/777/registries.json`) for the keys, `design` for the table. Reason: each
substitute is a 26.2 sound of a block of a similar material. Kind: semantic. Confidence: medium.

### TR776-SUB-006: Particles

- **Observer:** a player.
- **Behavior:** a particle type of 26.2 keeps its key. The options of the particle map each block
  state, item stack and other id by section 3. The network form of the options is the same in both
  versions.
- **No drop:** each 26.3 particle has a 26.2 particle by this rule. The down hop never drops a
  `level_particles` or a particle in another packet for its type or its options. An option with an
  id that section 3 does not map is an untranslatable value (TR777-GEN-003).
- **Source-only types:** each of these types becomes `minecraft:tinted_leaves` with an opaque
  colour:

| 26.3 particle | Mean colour of the 26.3 particle | Colour of `minecraft:tinted_leaves` |
|---------------|----------------------------------|-------------------------------------|
| `minecraft:red_poplar_leaves` | `#B03228` | `0xFFFF483A` |
| `minecraft:orange_poplar_leaves` | `#D36216` | `0xFFFF761B` |
| `minecraft:yellow_poplar_leaves` | `#EB992A` | `0xFFFFA62E` |

- **Colour:** the colour of `minecraft:tinted_leaves` is the mean colour of the 26.3 particle,
  scaled so that its largest channel is 255. The 26.2 client multiplies a grey leaf texture by
  this colour. The grey texture is darker than white, so the scaled colour gives the nearest hue.
- **Experiment:** the particle colours give the mean colour of the opaque pixels of the textures
  of each poplar particle in 26.3. The leaf textures of `minecraft:tinted_leaves` have a grey
  mean of `#656565` in both versions.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/777/registries.json`) for the keys, `black_box_confirmed`
(particle colours) for the mean colours, `design` for the substitutes and the scale. Reason: the 26.2
particle with a free colour and a leaf shape is `minecraft:tinted_leaves`. Kind: semantic.
Confidence: medium.

### TR776-SUB-007: Map decorations

- **Observer:** a player with a map.
- **Behavior:** the decoration types `minecraft:abandoned_camp`, `minecraft:ancient_city`,
  `minecraft:desert_pyramid`, `minecraft:mineshaft` and `minecraft:ocean_ruin_warm` map to
  `minecraft:red_marker`.
- **Behavior:** each other decoration type keeps its key.
- **Both places:** the rule applies to the `map_item_data` packet and to the component
  `minecraft:map_decorations`.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/777/registries.json`) for the keys, `design` for the substitute. Reason: the
red marker shows a place, and it has no meaning of its own. The icon of another structure, for
example `minecraft:monument` for a warm ocean ruin, names a structure that is not at that place.
Kind: semantic. Confidence: medium.

### TR776-SUB-008: Statistics

- **Observer:** a player on the statistics screen.
- **Layout:** `award_stats` has the layout of TR777-PLAY-010 in both versions.
- **Identity by key:** the down hop identifies each custom statistic by its key in the registry
  `minecraft:custom_stat`. It reads the id of each key from `registries.json` of each version
  (section 0.3). The rule has no list of ids.
- **Ids:** in 26.3, `minecraft:sleep_in_straw_bed` has the id 61. Each later key of 26.3 has an
  id that is 1 more than its id in 26.2. `minecraft:sleep_in_bed` has the id 60 in both versions.
- **Behavior:** the custom statistic `minecraft:sleep_in_straw_bed` maps to
  `minecraft:sleep_in_bed`. Each other custom statistic keeps its key.
- **Behavior:** a statistic of a block, an item or an entity type maps its key by section 3.
- **Sum:** two or more entries of `award_stats` can map to the same statistic. The down hop sends
  one entry with the sum of their values. An example is the 16 wool stairs, which map to
  `minecraft:quartz_stairs`.
- **Experiment, trade and map:** the bot requests its statistics after it opens a barrel and
  sleeps. In 26.2, it sleeps in a red bed. In 26.3, it sleeps in a straw bed. Result:
  - `award_stats` of 26.2 has the custom entries 60 (`minecraft:sleep_in_bed`) and 62
    (`minecraft:open_barrel`), each with the value 1.
  - `award_stats` of 26.3 has the custom entries 61 (`minecraft:sleep_in_straw_bed`) and 63
    (`minecraft:open_barrel`), each with the value 1.
  - The other entries have the same ids in both versions, except the item ids in
    `minecraft:used`.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/777/registries.json`, trade and map) for the keys and the ids,
`design` for the map. Kind: semantic. Confidence: high.

### TR776-SUB-009: Item components

- **Observer:** the 26.2 client.
- **Behavior:** the down hop changes the patch of each item stack.
  1. It removes each component type that 26.2 does not have, as an added value and as a removed
     type. These are `minecraft:interact_animation`, `minecraft:block_transformer`,
     `minecraft:villager_food`, `minecraft:compostable`, `minecraft:cooking_fuel`,
     `minecraft:brewing_fuel`, `minecraft:mob_visibility`,
     `minecraft:provides_pottery_pattern`, `minecraft:sign_text_front`,
     `minecraft:sign_text_back`, `minecraft:waxed` and `minecraft:cushion/color`.
  2. `minecraft:attack_animation` becomes `minecraft:swing_animation` with the same value. A
     removed `minecraft:attack_animation` becomes a removed `minecraft:swing_animation`.
  3. `minecraft:pot_decorations`: 26.3 has four optional item stacks, `back`, `left`, `right` and
     `front`. 26.2 has a list of up to four item ids in that order. Each present stack gives its
     item id, mapped by TR776-SUB-003. Each absent stack gives `minecraft:brick`. The count and the
     components of each stack are lost.
  4. `minecraft:trim` and `minecraft:provides_trim_material`: a direct trim material changes as
     TR776-CFG-004 item 1 states. A trim material by id does not change.
  5. `minecraft:instrument`: a direct instrument loses its VarInt `durability_damage`. A use
     duration of 0 becomes 0.05 seconds. An instrument by id does not change.
  6. `minecraft:consumable` and `minecraft:death_protection`: the consume effect
     `minecraft:teleport_randomly` has a Boolean "directional particles" in 26.3. The down hop
     removes it.
  7. `minecraft:map_decorations`: each decoration type maps by TR776-SUB-007.
  8. A partial predicate `minecraft:potion_contents` changes, in each place of item "Places of a
     potion predicate", in both directions (TR776-SB-005). In 26.3, the value is a compound with an
     optional `potions` holder set and an optional `effects` predicate. In 26.2, the value is the
     holder set alone, as a String or as a list of Strings. When `potions` is present, the down hop
     writes its value. When `potions` is absent, the down hop removes this predicate from its
     holder. An example is the empty compound. The `effects` predicate is lost.
  9. Each other id of a static registry in a component maps by section 3.
- **Places of a potion predicate:** item 8 applies to each compound `predicates` and to each list of
  partial predicates, at each depth. One rule finds them all: a compound with the key `predicates`
  and a Compound as its value is a test. A List with the key `predicates` is not a list of partial
  predicates. The places are:
  1. **Network form:** the list of partial predicates of a block predicate, in
     `minecraft:can_break` and `minecraft:can_place_on`. The stack can be in a patch, in an exact
     component list, or in another stack.
  2. **Block predicate in NBT:** the compound `predicates` of each block predicate of
     `minecraft:can_break` and `minecraft:can_place_on` in a compound `components`.
  3. **Item predicate:** the compound `predicates` of the item predicate in `minecraft:lock`. The
     value is NBT also in the network form of a stack.
  4. **Item predicate in a partial predicate:** in 26.2 and in 26.3, only the partial predicates
     `minecraft:container` and `minecraft:bundle_contents` hold item predicates. They are the
     elements of `items.contains`, and the field `test` of each element of `items.count`. Each such
     item predicate can hold the two partial predicates again.
  5. **Exact components of a test:** the compound `components` of an item predicate or of a block
     predicate can hold `minecraft:lock`, `minecraft:can_break` or a nested stack. Places 2 to 4
     apply there again.
  6. **Block entity:** the field `lock` of a block entity.
  7. **Enchantment:** in a body of `minecraft:enchantment`, the conditions of `requirements` hold item
     predicates, block predicates and entity predicates. An entity predicate has a compound
     `minecraft:predicates` or `predicates`. It holds item predicates in `minecraft:equipment` and
     `minecraft:slots`.
- **Carriers of places 2 to 5:** the item of a hover in each text, the item of a dialog, a stack in
  the NBT of a block entity, a stack in the NBT of an entity, and a stack in another component
  (`translation-nbt.md`, TRN-NBT-001).
- **Holder of a removed potion predicate:** the item predicate or the block predicate stays with its
  other entries. An item predicate with no entry stays, and it is true for each stack. The lock and
  the hover stay.
- **No "any value" form:** 26.2 has no partial predicate that is true for each value of
  `minecraft:potion_contents`. Thus the down hop writes nothing in place of a predicate with no
  `potions`.
- **26.2 client:** a potion predicate in the 26.3 form does not decode. In a stack in the network
  form, in a hover and in a dialog, the client then closes the session. In block entity data, it
  writes an error to its log and loses the lock or the component (`translation-nbt.md`,
  TRN-CLS-001).
- **Behavior:** the ids of the components map by a join by key.
- **Count:** these changes add 1 to `degraded` (`translation-777.md`, TR777-GEN-004), at each
  depth. The same counts apply to the NBT form of a value (TR776-CFG-006).
  - Item 1: each removed value. A removed type adds 1 only when the item of the stack has a default
    of that type in 26.3 (TR777-GEN-004, item "Same meaning").
  - Item 3: each side with a count other than 1, or with a patch that is not empty. A side of
    count 1 with no patch keeps the meaning, and an absent side gives the brick of 26.3.
  - Item 5: each `durability_damage` other than 0, and each use duration of 0.
  - Item 6: each "directional particles" Boolean with the value `false`. The value `true` is the
    26.3 default (TR776-SB-005).
  - Item 8: each `minecraft:potion_contents` predicate that loses its `effects` predicate, and each
    such predicate that the down hop removes. A removed predicate adds 1 also when it is empty,
    because it is an entry of a test. A predicate with `potions` and with no `effects` only changes
    its form, and it adds nothing. The count is the same in each place of a potion predicate, also in
    an enchantment body.

  Items 2, 4, 7 and 9 add to no loss counter.
- **Behavior:** the other components have the same network form in both versions. This applies
  also to bundle contents, container contents, charged projectiles, tool, blocks attacks, damage
  resistance, fireworks, the piercing weapon, typed entity data and attribute modifiers.
- **Experiment:** in the component encode, the samples cover each component type of both versions
  that has a network form. The three types `minecraft:creative_slot_lock`,
  `minecraft:additional_trade_cost` and `minecraft:map_post_processing` have none. Result:
  - each sample of a type of both versions gives the same bytes in both versions, apart from the
    ids of static registries and the items 2 to 8;
  - a direct instrument of 26.3 has a VarInt after the range, and a teleport consume effect of
    26.3 has a Boolean at the end;
  - pot decorations are four optional item stacks in 26.3, and four item ids in 26.2;
  - a direct trim material has `palette_id` in 26.3, and `asset_name` with a map of overrides in
    26.2;
  - a potion predicate is an NBT compound in 26.3, and an NBT String or list in 26.2. Each
    version rejects the form of the other version. The key decode of `translation-nbt.md`,
    TRN-EXP-001, gives the same result in a lock, in a hover and in a lock of a hover;
  - the 26.2 sample of `minecraft:swing_animation` and the 26.3 sample of
    `minecraft:attack_animation` give the same bytes.
- **Experiment, trim forms:** the direct material of `minecraft:provides_trim_material` is the
  VarInt 0, the String palette identifier and the description in 26.3. In 26.2, it is the VarInt
  0, the String asset name, the map of overrides and the description. The
  loader of 26.3 rejects a material with `asset_name` and no `palette_id`. The loader of 26.2
  rejects a material with `palette_id` and no `asset_name`. The material of `minecraft:trim` has
  the same forms. The direct instrument of 26.3 has a VarInt `durability_damage` after the range,
  and the direct instrument of 26.2 has none.
- **Defaults:** in 26.3, each item has default values of `minecraft:attack_animation` and
  `minecraft:interact_animation`. In 26.2, each item has a default value of
  `minecraft:swing_animation`. `minecraft:filled_map` has a default `minecraft:map_color` of
  4603950 in 26.2. The default pot decorations of `minecraft:decorated_pot` are four bricks in both
  versions. Thus an empty patch has the same meaning in both versions.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/item_defaults.json`,
`assets/mcrs/protocol_translation/777/item_defaults.json`, and the two `registries.json`) for the types and the
defaults, `black_box_confirmed` (component encode, trim forms, key decode of TRN-EXP-001) for the
forms, `source_suggested` for the lost value in block entity data and for places 4 and 7 of a potion
predicate, `design` for the changes. Reason
for item 8: no block of 26.2 or 26.3 has potion contents, so the predicate does not change what the
client predicts. The server tests each lock with its own stack. A lost entry costs less than a
closed session. Reason for the one count of item 8: the client tests a potion predicate in no place,
so no place has a smaller loss. Each other removal in a body also counts (`translation-nbt.md`,
TRN-NBT-003 and TRN-NBT-004). Kind: wire. Confidence: high.

### TR776-SUB-010: Slot displays

- **Observer:** the 26.2 client, in the recipe book.
- **Behavior:** in 26.3, the slot display `minecraft:tag` carries a holder set. It is a VarInt 0
  with a tag name, or a VarInt `n + 1` with `n` item ids. In 26.2, it carries a tag name only.
- **Behavior:** a holder set with a tag name gives the 26.2 tag display with that name.
- **Behavior:** a holder set with a list of ids gives a composite display. It has one item display
  for each id, in the same order. Each id maps by TR776-SUB-003.
- **Display with a component:** `minecraft:only_with_component` has the same form in both
  versions: a slot display, and then the VarInt id of a data component type. The display shows
  each stack of its inner display that has a value of that type.
  - The type id maps by a join by key in `minecraft:data_component_type`.
  - `minecraft:attack_animation` gives `minecraft:swing_animation`, as TR776-SUB-009 item 2
    states.
  - For each other type of TR776-SUB-009 item 1, the down hop writes the inner display in place
    of this display. This adds 1 to `degraded`.
  - The inner display maps by this rule, at each depth.
- **Behavior:** each other slot display has the same form. Its ids map by section 3.
- **Packets:** the rule applies to each slot display in the recipe book packets and in the
  recipe packets.
- **Experiment, trade and map:** the console gives the bot each recipe. In `recipe_book_add`, the
  dye recipes have `minecraft:only_with_component` with the tag display `minecraft:dyes`. The
  type id after it is 43 in 26.2 and 46 in 26.3. Both ids are `minecraft:dye` in the version
  reports. The report `body` of `decode.py` gives the bytes of each `recipe_book_add`.
- **Experiment:** in the server capture, the console gives the bot each recipe. In
  `recipe_book_add`, each tag display of 26.2 has the tag name after the display type. Each tag
  display of 26.3 with a tag name has the VarInt 0 before the name. The tags are the same, for
  example `minecraft:planks`. An ingredient of coal or charcoal gives a tag display with the
  VarInt 3 and the two item ids in 26.3. In 26.2, it gives a composite display of two item
  displays in the same order.

Provenance: `black_box_confirmed` (server capture, trade and map) for the forms, `design` for the
map of a type of 26.3 only. Reason: a 26.2 stack never has a value of such a type
(TR776-SUB-009), so the 26.2 client cannot do the test. The inner display shows each stack that
the 26.3 display can show. An empty display shows no ingredient. Kind: wire. Confidence: high.

### TR776-SUB-011: Default components of the item of a stack

- **Observer:** the 26.2 client and a player.
- **Data:** the rule reads only the version reports of section 0.3 and the substitutes of
  TR776-SUB-003.
  - `item_defaults.json` of each version gives the default components of each item, by item key.
    A type that is absent for an item has no default for that item.
  - `registries.json` of each version gives the item keys in `minecraft:item` and the component
    types in `minecraft:data_component_type`.
- **26.2 item:** for an item with a key of 26.2, the 26.2 item has the same key. For a
  source-only item, the 26.2 item is its substitute of TR776-SUB-003. For the item of a block of
  TR776-SUB-002, this is the item of the substitute block, for example `minecraft:snow` for
  `minecraft:straw_bed`.
- **Compared types:** the down hop compares each component type that both versions have, with
  these changes:
  - the down hop compares `minecraft:attack_animation` of 26.3 with `minecraft:swing_animation`
    of 26.2 (TR776-SUB-009, item 2);
  - the down hop does not compare `minecraft:item_model` and `minecraft:item_name`. The 26.2 client
    has no model and no name for a 26.3 item, so these types keep the default of the 26.2 item.
- **Comparison:** for each compared type, the down hop maps the default of the 26.3 item by
  TR776-SUB-009. It compares the result with the default of the 26.2 item. A default that is
  present and a default that is absent are different.
- **Patch:** for each compared type with a different result, the patch of the stack gets the
  mapped default of the 26.3 item. When the 26.3 item has no default of that type, the patch
  removes the type. A value that the patch of the 26.3 stack sets or removes stays as
  TR776-SUB-009 maps it.
- **Each item:** the rule applies to the stack of each item. It has no list of items and no list
  of types. The version reports give the result.
- **Result:** with the version reports of section 0.3, these are all the differences. An item with
  a key of 26.2 has no difference.

| 26.3 items | Change of the patch |
|------------|---------------------|
| `minecraft:straw_bed` and the 16 `minecraft:<c>_cushion` | `minecraft:max_stack_size` = 16. The 26.2 item has 64. |
| the 16 `minecraft:<c>_cushion` | `minecraft:equippable` is removed. The carpet has a default for the body of a llama. |

- **Same form:** the default `minecraft:pot_decorations` of `minecraft:decorated_pot` is an object
  in 26.3 and a list in 26.2. After the map of TR776-SUB-009, both are four bricks, so the patch
  does not change. The default `minecraft:attack_animation` of each item is equal to the default
  `minecraft:swing_animation` of its 26.2 item.
- **Explorer maps:** 26.3 has no type `minecraft:map_color`, so this rule adds no such value. The
  map shows the default colour of `minecraft:filled_map` in 26.2. The down hop adds no
  `minecraft:item_name`.
- **Up hop:** the up hop does not remove these values. A stack from a creative player keeps them,
  as TR776-SB-005 states for a substitute.
- **Nested stacks:** the rule applies to each item stack in the network form, at each depth. A
  stack in a component of another stack gets the same change of its patch as a stack in a slot.
  In 26.3, these are all the components that hold nested stacks:
  - `minecraft:bundle_contents`, `minecraft:container` and `minecraft:charged_projectiles`: each
    stack of the list;
  - `minecraft:use_remainder` and `minecraft:sulfur_cube_content`: its stack.
- **Lost holder:** `minecraft:pot_decorations` holds four stacks in 26.3. TR776-SUB-009, item 3,
  keeps only their item ids, so these stacks get no patch.
- **Bundle weight:** the 26.2 game gives each item of a nested stack the weight 1 divided by its
  maximum stack size. A bundle and a stack with bees have other weights. The maximum stack size
  comes from the patch of the nested stack, and else from its item.
  Thus a bundle with 16 straw beds is full in 26.3. With the patch, it is also full in the 26.2
  client. Without the patch, the client sees 16 snow with a weight of one quarter.
- **No default values:** the rule does not apply to these values:
  - an exact component list, for example the cost of a merchant offer (TR776-PLAY-013);
  - an item stack in NBT. Its compound `components` maps only by TR776-CFG-006. The item of a
    hover in a text is such a stack (TR776-SUB-013).
- **Experiment, bundle weight:** the first bundle keeps 16 snow, and the stack of 64 snow stays
  64. The second bundle takes 48 snow and then holds 64, and 16 snow stay in the slot.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/item_defaults.json`,
`assets/mcrs/protocol_translation/777/item_defaults.json`, and the two `registries.json`) for the
differences: 1658 items of 26.3, 121 of them source-only, 109 compared types and the renamed pair.
`black_box_confirmed` (bundle weight) for the weight of a nested stack in 26.2. `design` for the
patch and the nested stacks. Reason: the 26.2 client predicts a stack size, an equip action and
the space in a bundle from the defaults of each stack. A wrong prediction gives a slot that the
server corrects. A nested stack also becomes a stack of a slot when a player takes it out of its
holder. Kind: semantic. Confidence: high.

### TR776-SUB-012: Entity data of an item stack

- **Observer:** the 26.2 client, and a 26.2 game that later reads a stack that the client keeps,
  for example in a creative hotbar.
- **Components:** the rule applies to `minecraft:entity_data` in the patch of each item stack, and
  to the entity data of each occupant of `minecraft:bees`. `minecraft:bucket_entity_data` stays
  (TRN-HOP-001).
- **Network form:** `minecraft:entity_data` is the numeric id of an entity type, and then an NBT
  compound with no `id`. `minecraft:bucket_entity_data` is an NBT compound. Each form is the same
  in both versions.
- **Entity type:** the id of the entity type maps by TR776-SUB-004. A cushion becomes
  `minecraft:interaction`. A poplar boat and a poplar chest boat become the pale oak boat and the
  pale oak chest boat.
- **NBT:** the down hop changes the compound of each component by TR776-CFG-006, as it changes
  `minecraft:block_entity_data` (TR776-CHK-002).
  - Each block state field gets the 26.2 form and the substitute of TR776-SUB-001 and
    TR776-SUB-002. Examples: `BlockState` of a falling block, `carriedBlockState` of an
    enderman, `block_state` of a block display or a primed TNT, `DisplayState` of a minecart and
    `inBlockState` of an arrow.
  - Each String that is a key of the mapped set maps to its substitute. Examples: the `id` of a
    passenger and the entity type of the spawn data of a spawner minecart.
  - Each item stack in the compound maps its components by TR776-CFG-006 and TR776-SUB-009. An
    example is the equipment of an armor stand.
- **Other fields:** the down hop changes no other field. A field that only 26.3 writes stays. A
  variant key stays, because each entry of a synchronized registry stays (TR776-CFG-002).
- **Bucket:** the down hop does not change `minecraft:bucket_entity_data`. Each version reads the
  fields `Age`, `Health` and `NoAI` from a bucket.
- **Up hop:** TR776-SB-005 gives back the 26.3 form of each block state field. A substitute entity
  type or key stays the 26.2 key. Thus a creative player who moves a stack with the entity data of
  a cushion gives the server `minecraft:interaction`.
- **Experiment, entity data encode:** each version accepts each sample: an enderman with a block
  state in the 26.3 form and the 26.3 key `minecraft:poplar_stairs`, an enderman with a block
  state in the 26.2 form, and a falling block with the String `"minecraft:straw_bed"`. The wire
  starts with the VarInt of the entity type: 41 in 26.2 and 42 in 26.3 for the enderman. A
  compound with no `id` follows. Each sample has the same hash in both versions. 26.2 rejects
  `minecraft:cushion` as the entity type. A bucket sample with a 26.3 key gives the same bytes in
  both versions.
- **Experiment, item entity data:** the 26.2 enderman carries the block only from the 26.2 form.
  It carries nothing from the 26.3 compound form or from the String form. The 26.3 enderman
  carries the block from both 26.3 forms, and nothing from the 26.2 form. In both versions, the
  axolotl gets `Age`, `Health` and `NoAI` from the bucket.

Provenance: `black_box_confirmed` (entity data encode) for the network form, the entity type id
and the hash, `source_suggested_black_box_confirmed` (item entity data) for the block state forms
that each version reads and for the three fields of a bucket, `design` for the map of the NBT.
Reason: the 26.2 client accepts each compound, but a 26.2 game reads a block state only in the
26.2 form. The map gives the client a stack that a 26.2 game can use. Kind: wire for the entity
type id, semantic for the NBT. Confidence: medium.

### TR776-SUB-013: Hover of a text

- **Observer:** the 26.2 client and a player.
- **Form:** the forms of a hover are those of `translation-775.md`, TR775-SUB-015. They are the
  same in 26.3 and in 26.2.
- **26.2 client:** it closes the session with a protocol error on these values of a hover:
  - a source-only key in `id` of `show_item` or `show_entity`;
  - a component type in `components` that 26.2 does not have.
- **Behavior:** the down hop maps each hover by its field. It never maps a String of a text by its
  value.
  1. `id` of `show_item` maps by TR776-SUB-003. The key `minecraft:shelf_mushroom` is an item
     there, so it maps to `minecraft:cocoa_beans`.
  2. `components` of `show_item` maps by `translation-nbt.md`, TRN-NBT-001, with the changes of
     TR776-SUB-009. Thus a key of a component type of TR776-SUB-009, item 1, is removed with its
     value. A potion predicate changes by item 8, in each place of its item "Places of a
     potion predicate".
  3. `id` of `show_entity` maps by TR776-SUB-004. The key `minecraft:cushion` is an entity type
     there, so it maps to `minecraft:interaction`.
- **No substitute:** each source-only key of `minecraft:item` and `minecraft:entity_type` has a
  substitute (TR776-SUB-003, TR776-SUB-004). Thus a source-only key never removes a hover. A
  component or a hover with no valid value goes away by `translation-nbt.md`, TRN-NBT-004.
- **Count:** each key that the down hop removes from `components` of `show_item` adds 1 to
  `degraded`, with the condition of `translation-777.md`, TR777-GEN-004, item "Same meaning". The
  defaults are those of `assets/mcrs/protocol_translation/777/item_defaults.json`. Examples:
  - `{"minecraft:waxed": {}}` adds 1.
  - `!minecraft:compostable` on `minecraft:wheat_seeds` adds 1, because 26.3 gives that item a
    default value of the type.
  - `!minecraft:waxed` adds nothing, because no 26.3 item has a default value of that type.
  - `minecraft:attack_animation` is not removed. It becomes `minecraft:swing_animation`
    (TR776-CFG-006), and it adds nothing.
- **Text in a stack:** the rule and its count apply also to each text in a component of an item
  stack in the network form, at each depth (TR775-SUB-016, table "Components").
- **Other fields, depth, styles, chat and place:** as TR775-SUB-015. The places are those of
  `translation-775.md`, TR775-SUB-016. A text in an NBT value of TR776-CFG-006 maps by this rule
  also.
- **Sign texts:** the texts of `minecraft:sign_text_front` and `minecraft:sign_text_back` do not
  reach the 26.2 client. TR776-SUB-009 removes these components.
- **No default values:** a hover item is an item stack in NBT, so TR776-SUB-011 does not apply.
- **Result for a player:** the tooltip of the hover shows the substitute. The 26.2 client shows
  the key of the name of a new item or entity, for example `item.minecraft.red_cushion`.
- **Experiment, hover:** the 26.3 server writes the feedback of `give` and `summon` with these
  hovers:
  - `show_item` with `id` `minecraft:red_cushion` and no `count`;
  - `show_item` with `id` `minecraft:poplar_boat` and `components` `{"minecraft:waxed": {}}`;
  - `show_entity` with `id` `minecraft:cushion` or `minecraft:poplar_boat`, `uuid` and `name`.
- **Experiment, hover injection:** the 26.2 client stays in the session after a hover with
  `minecraft:red_carpet` or `minecraft:interaction`. It closes the session on a hover with
  `minecraft:red_cushion`, `minecraft:cushion` or a component `minecraft:waxed`.
- **Experiment, carrier injection:** the 26.2 client closes the session on a hover with
  `minecraft:red_cushion` in each place of `translation-775.md`, TR775-SUB-016, item "Experiment,
  carrier injection". In `login_disconnect`, it shows a decode error in place of the reason.

Provenance: `black_box_confirmed` (hover, hover injection, carrier injection, login reason) for
the forms, the places and the close of the 26.2 client, `design` for the map by field and the
count. Reason: a map by value changes the text that a player reads. The field of a hover gives its
registry, so a key with a conflict of TR776-CFG-006 has one meaning. The reason of TR775-SUB-015
applies to the count. Kind: wire. Confidence: high.

---

## 4. Chunk data

### TR776-CHK-001: Block states of a section

- **Observer:** the 26.2 client.
- **Behavior:** each palette entry and each global id maps by TR776-SUB-001. Two palette entries
  can map to the same 26.2 state. The palette keeps both entries.
- **Global ids:** 26.3 has 35723 block states, and 26.2 has 32366. A global id needs 16 bits in
  26.3 and 15 bits in 26.2.
- **Direct palette:** for a section with the direct palette, the down hop writes 15 as the bit
  count. It packs the 4096 mapped ids again with 15 bits for each entry. Each Long holds 4 entries,
  so the section has 1024 Longs in both versions.
- **Other palettes:** a single value palette and an indirect palette keep their bit count and
  their data. Only the ids in the palette change.
- **Counts:** the substitutes of TR776-SUB-002 keep "is air" and the fluid. Thus the count of
  blocks that are not air and the count of fluid blocks do not change.
- **Biomes:** the biome container has the same form in both versions, and the biome ids do not
  change.
- **Other parts:** the heightmaps do not change. TR776-CHK-003 changes the light data.
- **Experiment:** in the server capture, one section has 300 different block states. Result: the
  26.2 server writes this section with the direct palette and 15 bits. The 26.3 server writes it
  with the direct palette and 16 bits. Each other section has an indirect palette of 4 bits or a
  single value palette in both releases.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/blocks.json`,
`assets/mcrs/protocol_translation/777/blocks.json`) for the state counts, `black_box_confirmed`
(server capture) for the layout, `design` for the map. Kind: wire. Confidence: high.

### TR776-CHK-002: Block entities

- **Observer:** the 26.2 client and a player.
- **Behavior:** the block entity types have the same ids in both versions.
- **Decorated pot:** in 26.3, the field `sherds` of the data of a decorated pot is a compound with
  the optional keys `back`, `left`, `right` and `front`. Each value is an item stack. In 26.2,
  `sherds` is a list of up to four item keys in that order. The down hop writes the 26.2 list by
  the rule of TR776-SUB-009 item 3.
- **Drops of a side:** a 26.2 pot that breaks drops the item of each side. A side with no entry
  drops a brick. A 26.3 pot drops only the item of each present side. An absent side drops
  nothing.
- **Up hop:** the up hop writes the 26.3 compound from a 26.2 list. Each of the four sides is
  present.
  - The entries 0 to 3 of the list give `back`, `left`, `right` and `front`.
  - A side with no entry gives `minecraft:brick`.
  - Each side is a compound with the one key `id`, and the item key maps by a join by key. The
    compound has no `count` and no `components`. 26.3 reads a missing count as 1.
- **Cost of the up hop:** a 26.3 pot with an absent side goes down with a brick at that side.
  When a creative 26.2 player sends the stack back, the side is a present brick. The server then
  drops a brick for that side.
- **Places:** the rule applies to the block entities of a chunk, to the `block_entity_data`
  packet, and to the component `minecraft:block_entity_data` of an item stack.
- **Signs:** the data of a sign has the same form in both versions.
- **Other keys:** the NBT of each block entity maps by TR776-CFG-006. Its item stacks and its texts
  map by `translation-nbt.md`, TRN-NBT-001. Examples: the items of a shelf or a campfire, the entity
  type and the items of the spawn data of a spawner, and the block state of a falling block in that
  spawn data.
- **Client data:** the down hop does not remove a field that is not client data, as TR777-CHK-003
  states. The server must send only client data (`block-entity-sync.md`, BES-NET-003).
- **Experiment:** in the server capture, a decorated pot has an angler sherd at the back and an
  arms up sherd at the front. A sign has text on both sides, and a spawner has a falling block of
  a stair in its spawn data. Result: in the chunk data of 26.2, `sherds` is the list of the angler
  sherd, two bricks and the arms up sherd. In 26.3, `sherds` is a compound with `back` and `front`,
  and each value is a compound with `id`. The sign has the same fields in both releases. The
  spawn data has the block state in the form of each release (TR776-CFG-006).
- **Experiment, pot sides:** the console sets decorated pots, reads their `sherds`, and puts the
  loot of each pot in a chest. A cracked pot drops its sherds. Result:
  - In 26.2, the first cracked pot has a list of one angler sherd. The second cracked pot has the
    angler sherd and three bricks. Each pot drops the angler sherd and three bricks.
  - In 26.2, `data get` shows four entries for each pot.
  - In 26.3, a cracked pot with only `back` drops only the angler sherd. A cracked pot with
    `back` and three brick sides drops the angler sherd and three bricks.
  - In 26.3, `{id: "minecraft:angler_pottery_sherd"}`, the String
    `"minecraft:angler_pottery_sherd"` and a compound with `count: 1` each give the same side.
    `data get` shows each side as a compound with `id` only.
  - The default `minecraft:pot_decorations` of `minecraft:decorated_pot` in
    `assets/mcrs/protocol_translation/777/item_defaults.json` has four sides, each
    `{"id": "minecraft:brick"}`.

Provenance: `black_box_confirmed` (server capture, pot sides) for the forms and the drops,
`design` for the map. Reason for the up hop: four present sides give the drops that the 26.2
player expects. The default pot of 26.3 also has four present sides. Kind: wire.
Confidence: high.

### TR776-CHK-003: Bit sets of the light data

- **Observer:** the 26.2 client.
- **Behavior:** the four masks of the light data are bit sets (`chunk-data.md`, CHD-LGT-001). 26.3
  writes each mask in the byte form of CHD-LGT-002. 26.2 writes each mask in the long form.
- **Down hop:** for each mask, the hop reads the byte form and writes the long form of the same
  set. The count of Longs is `ceil(k / 8)`, with `k` the count of bytes. The hop puts the byte `j`
  in the bits `8 · (j mod 8)` to `8 · (j mod 8) + 7` of the Long `j / 8`.
- **Example:** the byte form `02 FF 01` is the set {0, ..., 8}. Its long form is `01` and then
  the Long `00 00 00 00 00 00 01 FF`.
- **Places:** the rule applies to the light data of `level_chunk_with_light` and of
  `light_update`. The light arrays do not change.
- **Once on the path:** only this hop changes the form. The hops from 775 to 772 keep the long
  form. The hop of `translation-777.md` keeps the byte form.
- **Experiment:** compare the light masks of the same chunks in the server capture. Result: the
  26.2 server writes a count of Longs and the Longs. The 26.3 server writes a count of bytes and
  the bytes of the same set, with the low byte first and with no zero bytes at the end. An example
  is the Long `00 00 00 00 00 00 3C 06` in 26.2 and the bytes `06 3C` in 26.3.

Provenance: `black_box_confirmed` (server capture). `chunk-data.md`, CHD-LGT-002, also confirms
the long form in 772 and the byte form in 778. Kind: wire. Confidence: high.

---

## 5. PLAY, clientbound

### TR776-PLAY-001: Packets with the same body

- **Observer:** the 26.2 client.
- **Behavior:** each PLAY packet that no rule of this document names keeps its body. Its ids of
  static registries map by TR776-GEN-002.
- **Same bytes:** 26.3 writes some packets with a new codec, but the bytes do not change. These
  are `login` (except the spawn info), `respawn` (except the spawn info), `level_chunk_with_light`
  (except TR776-CHK-001, TR776-CHK-002 and TR776-CHK-003), `light_update` (except
  TR776-CHK-003), `chunks_biomes`, `move_vehicle`, `player_chat` (except TR776-PLAY-011),
  `delete_chat`, `custom_chat_completions`, `player_info_update`,
  `player_info_remove`, `remove_entities`, `set_player_team`, `open_book` and `entity_event`.
  The frame of `commands` and of `update_tags` also does not change. Section 7 and TR776-CFG-005
  change their contents.
- **Sign editor:** in 26.3, `open_sign_editor` carries the side as a VarInt: 0 for the back and 1
  for the front. In 26.2, it carries a Boolean: `false` for the back and `true` for the front. The
  bytes are the same, so the body does not change.
- **World border:** the time of a border change is a VarLong in ticks in both versions. The hop
  does not change it. Only the hop of `translation-773.md`, TR773-PLAY-003, changes the unit.
- **Text:** the keys of a hover in a text map by TR776-SUB-013.
- **Experiment:** compare the bodies of these packets in the captures of both versions.
  - In the server capture, `login`, `respawn`, `player_info_update`, `remove_entities` and
    `entity_event` have the same bytes, except the spawn info and the ids of entities.
  - In the client capture, `open_sign_editor` has the bytes `00` for the back and `01` for the
    front in both versions.
  - In the same bodies, `set_player_team`, `player_info_remove`, `set_border_lerp_size` and
    `initialize_border` have the same bytes. `chunks_biomes` has the same layout, and only the ids
    of the biomes differ.
  - In the events, `open_book` and `disguised_chat` have the same bytes. In the vehicle, the
    clientbound `move_vehicle` has the same bytes.
  - The frames of `commands` and `update_tags` have the same layout in the server capture.
  - In the client drop and chat, `player_chat` of a message with no signature and the filter type
    0 has the same bytes, except the time and the salt.
- **Signed chat:** `player_chat` with a signature follows TR776-GEN-005.
- **Experiment, chat:** in the client injection, the 26.2 client and the 26.3 client each get
  `custom_chat_completions` with the actions add, set and remove, and `delete_chat` with a full
  signature of 256 bytes. Each client stays in the session. The control `bad` closes the session.

Provenance: `black_box_confirmed` (server capture, client capture, same bodies, events, vehicle,
client drop and chat, client injection) for each packet of the experiment, `design` for
`player_chat` with a signature (TR776-GEN-005). Kind: wire. Confidence: medium.

### TR776-PLAY-002: Spawn info

- **Observer:** the 26.2 client.
- **Behavior:** the packets `login` and `respawn` carry the spawn info.
- **Game mode:** 26.3 writes it as a VarInt, and 26.2 as a Byte. Each game mode id is less than
  128, so the bytes are the same.
- **Previous game mode:** 26.3 writes a VarInt: 0 for none, or the id plus 1. 26.2 writes a Byte:
  -1 for none, or the id. The down hop writes the 26.2 form.
- **Behavior:** the other fields of the spawn info do not change.
- **Experiment:** in the server capture, the bot joins in creative mode, and the console changes
  its game mode to survival. Result: in `login`, 26.2 writes the game mode `01` and the previous
  game mode `FF`, and 26.3 writes `01` and `00`. In `respawn`, 26.2 writes `00` and `01`, and 26.3
  writes `00` and `02`.

Provenance: `black_box_confirmed` (server capture). Kind: wire. Confidence: high.

### TR776-PLAY-003: Position sync

- **Observer:** the 26.2 client and a player.
- **26.3 layout:** entity id, a path, yaw Float, pitch Float, on ground Boolean. The path is a
  VarInt type and its data:
  - type 0, linear: the end position, three Doubles;
  - type 1, stepped: a list of steps. Each step is a position of three Doubles and a VarInt tick
    offset. The end position is the position of the last step.
- **26.2 layout:** entity id, position of three Doubles, velocity of three Doubles, yaw Float, pitch
  Float, on ground Boolean.
- **Behavior:** the down hop writes the end position, a velocity of zero, and the same yaw, pitch
  and on ground value. The 26.3 packet has no velocity.
- **Empty steps:** the down hop does not send a packet with a stepped path and no step. Such a
  packet adds 1 to `dropped` (TR777-GEN-004).
- **Result:** the 26.2 client gets only the end position. It does not show the steps.
- **Experiment:** in the server capture and in the bounce, the 26.3 server sends paths of type 0
  and of type 1 with one step, in the 26.3 layout. The 26.2 server sends the 26.2 layout.

Provenance: `black_box_confirmed` (server capture, bounce) for the layouts, `design` for the
velocity. Kind: wire. Confidence: high.

### TR776-PLAY-004: Relative moves

- **Observer:** the 26.2 client and a player.
- **26.3 layout of `move_entity_pos` and `move_entity_pos_rot`:** entity id, a VarInt of
  properties, the delta, and then the yaw and the pitch for `move_entity_pos_rot`. Bit 0 of the
  properties is "on ground". The value of the properties shifted right by 1 is the step count.
  - Step count 0: the delta is three Shorts.
  - Step count `n` more than 0: the delta is `n` steps. Each step is a VarInt tick count and three
    Shorts. Each step is relative to the position after the step before it.
- **26.2 layout:** entity id, three Shorts, then yaw and pitch for `move_entity_pos_rot`, then on
  ground Boolean.
- **Behavior, step count 0:** the down hop writes the three Shorts and the on ground bit in the
  26.2 layout.
- **Behavior, steps:** the down hop puts the steps in groups, in order. A group takes the next step
  when the sum of the deltas of the group stays from -32768 to 32767 on each axis. Otherwise the
  step starts a new group. The down hop writes one 26.2 packet for each group, in order. Each
  packet has the sums of its group as the three Shorts.
- **Last packet:** the last packet carries the yaw, the pitch and the on ground value. Each other
  packet is a `move_entity_pos` with on ground `false`.
- **Limit:** the down hop writes at most one packet for each step. A step has at least 7 bytes, so
  the output is never more than about twice the size of the input.
- **Result:** the sum of the deltas of the 26.2 packets is the sum of the deltas of the 26.3 steps
  on each axis. The 26.2 client does not get the tick counts and the positions between the steps.
- **Rotation only:** in 26.3, `move_entity_rot` has entity id, on ground, yaw, pitch. In 26.2, it
  has entity id, yaw, pitch, on ground. The down hop puts the on ground Boolean at the end.
- **Experiment:** in the bounce, the 26.3 server sends `move_entity_pos` with the step counts 0, 1
  and 2 in the 26.3 layout. In the server capture, it sends `move_entity_pos_rot` with one step and
  `move_entity_rot` in the 26.3 layout. The 26.2 server sends each of these packets in the 26.2
  layout.

Provenance: `black_box_confirmed` (server capture, bounce) for the layouts, `design` for the
groups. Reason: a delta is relative to the position before it, so a packet for each group gives
the same end with the fewest packets. Kind: wire. Confidence: high.

### TR776-PLAY-005: Explosion

- **Observer:** a player.
- **26.3 layout:** as TR777-PLAY-005 states it: center, radius, block count, optional knockback,
  particle, sound, block particles, and a Boolean "play the sound".
- **26.2 layout:** the same fields with no Boolean at the end. The 26.2 layout thus has no means to
  stop the sound.
- **Behavior:** when the Boolean is `true`, the down hop removes it, and the sound maps by
  TR776-SUB-005.
- **Behavior:** when the Boolean is `false`, the sound becomes `minecraft:intentionally_empty`. This
  sound event exists in 26.2 and plays nothing.
- **Chain:** the knockback emulation of TR777-PLAY-006 has the Boolean `false`. It thus goes
  through this hop and still plays no sound.
- **Experiment:** in the server capture, a primed TNT explodes. The 26.3 body has the fields of the
  26.2 body, with other registry ids, and the Boolean `true` at the end. The registry report of
  26.2 has `minecraft:intentionally_empty`.

Provenance: `black_box_confirmed` (server capture, `assets/mcrs/protocol_translation/776/registries.json`)
for the layouts and the sound event, `design` for the empty sound. Kind: wire. Confidence: high.

### TR776-PLAY-006: Particles

- **Observer:** a player.
- **26.3 layout:** particle, override limiter Boolean, always show Boolean, x, y, z Doubles, three
  Float distances, three Float speeds, a VarInt count, and a VarInt randomization mode.
- **26.2 layout:** override limiter, always show, x, y, z, three Float distances, one Float speed,
  an Int count, and the particle at the end.
- **Count 0:** the 26.3 client gives the particle the velocity `speed × distance` on each axis.
  The down hop writes speed 1, and a distance of `speed × distance` on each axis. The 26.2 client
  then gives the same velocity.
- **Default mode, count more than 0:** the down hop writes the largest of the three speeds. When
  the three speeds are equal, the result is the same.
- **Alternative modes, count more than 0:** the 26.3 client adds a uniform random offset from 0 to
  the distance on each axis. The down hop makes the same particles on the server. It sends one
  packet of count 0 for each particle, with the position and the velocity of that particle.
  - In mode 1, the velocity is the speed on each axis.
  - In mode 2, the velocity on each axis is the speed times a random value from 0 to 1.
  - The down hop sends at most 64 such packets for one 26.3 packet. A user of the library can
    configure this value. The down hop does not send the particles over the limit. Each 26.3
    packet with such particles adds 1 to `degraded` (TR777-GEN-004).
- **Particle:** the type and the options map by TR776-SUB-006.
- **Experiment:** in the server capture, the command `particle` gives the 26.3 layout with mode 0
  and three equal speeds, for a count of 10 and for a count of 0. In the particle modes, the feed
  of a brown mooshroom gives two 26.3 packets with mode 2 and the speeds 0, 0.2 and 0. For the same
  feed, the 26.2 server sends no `level_particles`. Each `level_particles` of the 26.2 server has
  the 26.2 layout.
- **Experiment, client:** the client injection uses the end rod particle. That particle keeps the
  velocity that the client gives it.
  - The 26.2 client makes one particle at the exact position for each packet of count 0. For the
    distances (0.01, 0.04, 0.09) and speed 1, the velocity is (0.01, 0.04, 0.09). For the
    distances (1, 2, 3) and speed 0.01, the velocity is (0.01, 0.02, 0.03).
  - For a 26.2 packet of count 64 with the distances (1, 2, 3) and speed 0.01, the client makes 64
    particles. The offsets and the velocities have both signs, as in mode 0 of 26.3. The spread of
    the velocity is the same on each axis. In mode 0 of 26.3, the spread on each axis grows with
    the speed of that axis.
  - The 26.3 client makes one particle at the exact position for the packet of count 0. For the
    distances (1, 2, 3) and the speeds (0.01, 0.02, 0.03), the velocity is (0.01, 0.04, 0.09).
  - For each 26.3 packet of count 64, the client makes 64 particles. In mode 1, each offset is from
    0 to the distance on its axis, and the velocity is (0.01, 0.02, 0.03). In mode 2, each offset
    is also from 0 to the distance. Each velocity is from 0 to the speed on its axis, with a
    different random value on each axis. In mode 0, the offsets and the velocities have both
    signs.
  - The console line `particle` with count 0 gives the velocity (0.1, 0, 0) in both versions.

Provenance: `black_box_confirmed` (server capture, particle modes) for the layouts,
`black_box_confirmed` (client injection) for the client behaviour, `design` for the emulation and
the limit. Reason: a packet of count 0 gives one particle at an exact position with an exact
velocity in 26.2. Kind: wire. Confidence: high.

### TR776-PLAY-007: Arm swing and animate

- **Observer:** a player.
- **Behavior:** 26.3 sends the arm swing of an entity as `swing_animation`. It has the entity id,
  the hand as a VarInt, and the swing animation value. The down hop sends `animate` with the entity
  id. The action is 0 for the main hand and 3 for the off hand. The swing animation value is lost.
- **Behavior:** in 26.3, `animate` has the actions 0 "wake up", 1 "critical hit" and 2 "magic
  critical hit". In 26.2, these actions are 2, 4 and 5. The down hop maps them.
- **Behavior:** the down hop does not send another action of 26.3. Each such packet adds 1 to
  `dropped` (TR777-GEN-004).
- **Experiment:** in the observer capture, the 26.3 server sends `swing_animation` with the hand 0
  after a use and after a punch. The 26.2 server sends `animate` with the action 0 for each swing
  of the main hand. A critical hit gives the actions 1 and 2 in 26.3, and 4 and 5 in 26.2. The
  exit from a bed gives the action 0 in 26.3, and 2 in 26.2. In the off hand, the 26.3 server
  sends `swing_animation` with the hand 1, and the 26.2 server sends `animate` with the action 3.

Provenance: `black_box_confirmed` (observer capture, off hand). Kind: wire. Confidence: high.

### TR776-PLAY-008: Level events

- **Observer:** a player.
- **Behavior:** the data of the level events 2001 and 3008 is a block state id. It maps by
  TR776-SUB-001.
- **Behavior:** these 26.3 events have no event of 26.2 with the same result. The down hop does not
  send them. Each adds 1 to `dropped` (TR777-GEN-004):

| 26.3 event | Meaning | Reason |
|------------|---------|--------|
| 1053, 1054 | the sound of a potion that breaks | the 26.3 server sends it after the event 2002 or 2007 at the same position, and the 26.2 events 2002 and 2007 play this sound |
| 2014 | the particles of a block, with no sound | the 26.2 server sends no level event for the same block |
| 2015 to 2018 | the trail of a teleport | the 26.2 server sends no level event for the same teleport |
| 2019, 2020 | the progress of a dig, to the player who digs | the 26.2 server sends no level event for the same dig |

- **Wax:** in 26.2, event 3003 shows the wax particles and plays the wax sound. The 26.3 server
  sends event 3003 and a separate wax sound. The down hop thus sends `level_particles` in place of
  event 3003:
  - the particle is `minecraft:wax_on`, at the center of the block of the event;
  - the count is 4, each distance is 0.35, and the speed is 0.
- **Behavior:** each other level event does not change.
- **Experiment:** in the server capture and in the events, the 26.3 server sends each event of the
  table, and event 3003 with a separate sound. For the same actions, the 26.2 server sends events
  2002, 2007 and 3003 with no separate sound, and no other event of the table.

Provenance: `black_box_confirmed` (server capture, events) for the events that each server sends,
`source_suggested_black_box_confirmed` (server capture, events) for the sounds of the 26.2 events
2002, 2007 and 3003, `design` for the map and the particles. Reason: the 26.2 player hears each
sound once, and sees no effect that the 26.2 server does not send. Kind: semantic. Confidence:
medium.

### TR776-PLAY-009: Packets that 26.2 does not have

- **Observer:** a player.
- **Transient block:** 26.3 sends `add_transient_block`, a position and a block state, when an
  entity of the type `minecraft:falling_block` lands. The 26.3 server also sends a `block_update`
  with the same position and state. The down hop does not send this packet. It adds 1 to
  `dropped` (TR777-GEN-004).
- **Post effects:** `post_effects` carries a list of identifiers of post effects. The down hop does
  not send it, in CONFIGURATION and in PLAY. It adds 1 to `dropped`.
- **Result:** the 26.2 client shows the block of the `block_update`. The 26.2 player does not see
  the post effects of a server.
- **Experiment:** in the server capture, a block of sand falls and lands. The 26.3 server sends
  `block_update` and `add_transient_block` with the same body in the same tick. It sends
  `post_effects` with an empty list after the join and after a change of a mob effect.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/packets.json`,
`assets/mcrs/protocol_translation/777/packets.json`, server capture) for the packets and the
block update, `design` for the drop. Kind: wire. Confidence: high.

### TR776-PLAY-012: Debug values

- **Observer:** the 26.2 client and a user of the library.
- **Behavior:** `debug/block_value`, `debug/chunk_value`, `debug/entity_value` and `debug/event`
  are in both tables. The down hop does not send them. Each adds 1 to `dropped` (TR777-GEN-004).
- **Reason for the drop:** a server sends these packets only for a subscription of the client. The
  debug screen of a 26.2 release client subscribes to the tick time samples, and those come in
  `debug_sample`. The values of the other subscriptions carry ids of blocks, entities and other
  registries that this hop would have to map.
- **Behavior:** `debug_sample` and `debug_subscription_request` keep their bodies. The registry
  of debug subscriptions has the same entries in the same order in both versions.
- **Experiment:** in the client chat and debug, the client of each version sends
  `debug_subscription_request` with the one id 0, the tick time of a dedicated server, when the
  tick time chart turns on. It sends the request with no id when the chart turns off. Between the
  two, the server sends `debug_sample` and no packet `debug/*`. The bytes are the same in both
  versions.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/packets.json`,
`assets/mcrs/protocol_translation/777/packets.json`, `registries.json`, client chat and debug) for
the packets, the registry and the subscription of the debug screen, `design` for the drop. Kind:
semantic. Confidence: medium.

### TR776-PLAY-010: Advancements

- **Observer:** a player on the advancements screen.
- **26.3 layout of `update_advancements`:** reset Boolean; a list of entries, each with an
  identifier, an advancement, an x Float and a y Float; the removed identifiers; the progress;
  and a show Boolean.
- **26.3 display:** title, description, icon, type VarInt, flags Int, and a background when its
  flag is set. It has no position.
- **26.2 display:** the same fields, and then an x Float and a y Float after the background.
- **Behavior:** the down hop moves the x and the y of each entry into the display of its
  advancement. An advancement with no display loses its x and its y.
- **Behavior:** the other fields do not change. The icon maps by section 3.
- **Experiment:** decode each `update_advancements` of the server capture with
  `advancements.py`, by the layout of each version. Each packet decodes to its end. In 26.3, each display has
  no position, and each entry has an x and a y. An entry with no display has the x 0 and the y 0.
  In 26.2, each display has an x and a y, and an entry has none.

Provenance: `black_box_confirmed` (server capture). Kind: wire. Confidence: high.

### TR776-PLAY-011: Filter mask of a player chat message

- **Observer:** a player who reads a message with filtered words.
- **Behavior:** the filter mask of `player_chat` starts with a VarInt type: 0 pass through, 1
  fully filtered, 2 partially filtered. Only the type 2 has a bit set after the type
  (`client-chat.md`, CHAT-RECV-002). The bit `i` filters the UTF-16 code unit `i` of the message.
- **26.3 form:** the bit set has the byte form of `chunk-data.md`, CHD-LGT-002.
- **26.2 form:** the bit set has the long form of CHD-LGT-002.
- **Down hop:** the hop writes the same set in the long form, as TR776-CHK-003 states. The types 0
  and 1 do not change.
- **Experiment:** in the client drop and chat, a message with the type 0 has the same bytes in both
  versions, except the time and the salt.
- **Experiment:** in the filter mask, the observer gets the type 2. The 26.3 mask is `02 01 0e`.
  The 26.2 mask is `02 01 00 00 00 00 00 00 00 0e`. The sender gets its own message with the
  type 0 in both versions.

Provenance: `black_box_confirmed` (client drop and chat, filter mask). Kind: wire. Confidence:
high.

### TR776-PLAY-013: Merchant offers

- **Observer:** a player on the trade screen of a villager or a wandering trader.
- **Layout:** `merchant_offers` has the same layout in both versions. The fields are these, in
  order:
  1. the container id, a VarInt;
  2. a VarInt count of offers, and then each offer;
  3. the level, a VarInt;
  4. the experience, a VarInt;
  5. "show progress", a Boolean;
  6. "can restock", a Boolean.
- **Offer:** the fields of an offer are these, in order:
  1. the first cost;
  2. the result, an item stack;
  3. an optional second cost: a Boolean, and then the cost when the Boolean is `true`;
  4. "out of stock", a Boolean;
  5. the uses, the maximum uses and the experience, each an Int;
  6. the special price, an Int;
  7. the price multiplier, a Float;
  8. the demand, an Int.
- **Cost:** a cost has the same form in both versions:
  1. the item id, a VarInt;
  2. the count, a VarInt;
  3. the required components: a VarInt count, and then each entry. An entry is the VarInt id of a
     data component type and a value of that type. It has the form of an added value in a patch.
- **Behavior:** the item id of a cost maps by TR776-SUB-003. The result maps as each item stack
  does (TR776-SUB-009, TR776-SUB-011).
- **Required components:** the down hop maps each entry as an added value of a patch, by
  TR776-SUB-009.
  - The down hop removes an entry of a type of TR776-SUB-009 item 1, and it writes the new count.
    Each removed entry adds 1 to `degraded` (TR777-GEN-004).
  - An entry of `minecraft:attack_animation` becomes an entry of `minecraft:swing_animation` with
    the same value.
  - The value of each other entry maps by TR776-SUB-009 items 3 to 9.
- **No defaults:** TR776-SUB-011 does not apply to a cost. The down hop adds no entry for a
  default of an item.
- **Experiment, trade and map:** a villager has two offers. The first offer costs three emeralds
  with the custom name "Coin" and two papers, and gives a diamond. The second offer costs 20
  wheat. The bot uses the villager. Result:
  - `merchant_offers` has 88 bytes in both versions. The bytes are the same, except the item ids.
  - The first cost has the count 3, one required component with the type id 6
    (`minecraft:custom_name`) and the name as an NBT String.
  - The second cost of the first offer has no required component.

Provenance: `black_box_confirmed` (trade and map) for the layout, `design` for the map of the
required components. Reason: when a player selects an offer, the 26.2 client moves the stacks that
pass the test of the cost into the trade slots. A client stack never has a type of 26.3 only
(TR776-SUB-009), so an entry of such a type never passes. The server tests the cost again with
its own stacks. Kind: wire. Confidence: high.

### TR776-PLAY-014: Map data

- **Observer:** a player with a map.
- **Layout:** `map_item_data` has the same layout in both versions. The fields are these, in
  order:
  1. the map id, a VarInt;
  2. the scale, a Byte;
  3. "locked", a Boolean;
  4. an optional list of decorations: a Boolean, and then a VarInt count and each decoration;
  5. the colour patch: an unsigned Byte width. When the width is 0, no other field follows.
     Else an unsigned Byte height, an unsigned Byte x, an unsigned Byte z and a byte array with
     a VarInt length follow.
- **Decoration:** the VarInt id of a decoration type, an x Byte, a z Byte, a rotation Byte, and
  an optional name. The name is a Boolean, and then a text component when the Boolean is `true`.
- **Behavior:** the decoration type maps by TR776-SUB-007. The other fields keep their bytes.
- **Rotation:** a 26.3 server gives a `minecraft:player_off_map` decoration the rotation of the
  player. A 26.2 server gives it the rotation 0. The down hop keeps the rotation of each
  decoration.
- **Experiment, trade and map:** the bot uses an empty map. Then it holds a map with a
  `minecraft:mansion` decoration in its components, and it uses that map on a white banner with
  the name "Base". Then the console moves it 200 blocks east and turns it to the yaw 90. Result:
  - The first `map_item_data` has 16406 bytes in both versions, with two decorations and a colour
    patch of 128 by 128. Only two colours differ. The bed is the only block that differs between
    the two worlds.
  - Each later packet with decorations has the same bytes in both versions until the move.
  - After the use on the banner, each packet has three decorations. The banner decoration has
    the type id 10 (`minecraft:banner_white`), the name Boolean `01` and the name as the NBT
    String "Base". The other two decorations have the name Boolean `00`.
  - After the move, the decoration `minecraft:player_off_map` has the rotation 0 in 26.2 and 4 in
    26.3.

Provenance: `black_box_confirmed` (trade and map) for the layout and the rotation, `design` for
the rotation of the down hop. Reason: the 26.2 client draws each decoration with the rotation of
the packet. Kind: wire. Confidence: high.

---

## 6. Entities

### TR776-ENT-001: Spawn of an entity

- **Observer:** the 26.2 client.
- **Behavior:** the entity type of `add_entity` maps by TR776-SUB-004.
- **Block that falls:** for a `minecraft:falling_block`, the data field of `add_entity` is a block
  state id. It maps by TR776-SUB-001.
- **Cushion:** after the `add_entity` of a cushion, the down hop sends `set_entity_data` with three
  values of the interaction entity:
  - index 8, Float width: 1.0;
  - index 9, Float height: 0.25;
  - index 10, Boolean response: `true`.
- **Result:** a cushion is invisible to the 26.2 player. The player can click it and sit on it.
- **Experiment:** in the server capture, the data field of a block that falls is the block state
  id of the release: 118 in 26.2 and 121 in 26.3 for sand. The state 71 of oak stairs has the id
  3978 in 26.2 and 5534 in 26.3.
- **Experiment:** in the seat size, the cushion of 26.3 and the interaction entity of 26.2 with
  these values have the same box. For a spawn at 0.5 101 0.5, the box is from 0.0 to 1.0 on x and
  z, and from 101.0 to 101.25 on y. A rider of each entity has the y position 100.65.
- **Experiment:** in the cushion seat, the 26.2 client sends `interact` and `swing` for the
  interaction entity. After it rides the entity, it sends only `move_player_rot` and
  `player_input`. In the server capture, the 26.3 server sends `set_passengers` after an
  `interact` on a cushion.

Provenance: `black_box_confirmed` (server capture, seat size, cushion seat) for the data field of a
block that falls, the size, the seat and the click; `design` for the choice of the interaction
entity. Reason: the size and the
seat height of the interaction entity are those of the cushion. Kind: semantic. Confidence: high.

### TR776-ENT-002: Entity data

- **Observer:** the 26.2 client.
- **Behavior:** 26.2 has 43 serializers, with the ids 0 to 42. 26.3 adds the serializer of a dye
  colour at id 43. Its value is a VarInt colour id. Each other serializer has the same id and the
  same form.
- **Behavior:** only the cushion uses the new serializer, at index 8. The indices 0 to 7 are those
  of each entity.
- **Behavior:** the down hop removes each value with the serializer 43. A removed value adds to no
  loss counter, because the substitute of a cushion has no colour (TR777-GEN-004, step 5).
- **Behavior:** the down hop does not send a `set_entity_data` packet with no other value. Such a
  packet adds 1 to `dropped`.
- **Behavior:** the indices and the serializers of each other entity type are the same in both
  versions.
- **No type:** the down hop finds the value of a cushion by its serializer. Thus this rule needs no
  entity type of an entity id.
- **Values:** in each entity data value, each block state, item stack, particle and other id maps
  by section 3. The serializer of the value tells its form.
- **Experiment:** in the server capture, the 26.3 server sends `set_entity_data` for the cushion
  with one value: index 8, serializer 43, and a VarInt colour. In all the captures of section 0.3,
  43 pairs of an entity type and an index occur in both versions. Each pair has the same serializer
  in both versions.
- **Experiment:** in the summon sweep, 951 pairs of an entity type and an index occur in both
  versions, for 147 entity types. Each pair has the same serializer in both versions. The
  serializers in the sweep are 0, 1, 3, 6, 7, 8, 12, 16 and 20. A spawn sends only the values that
  are not the default.
- **Experiment:** with the value sweep and the serializer sweep added, 1617 pairs occur in both
  versions, for 147 entity types. No pair has a different serializer. 39 serializers occur, the
  same set in each version: each id from 0 to 42 except 19, 33, 35 and 37.
  - The decode of a packet stops at a value that `entity_data.py` does not read. This occurs only
    at the item of an item entity, which is its last index, and at the profile of a mannequin.
  - The pair of the enderman and the index 6 occurs only in 26.2. The index 6 is the pose, with
    the serializer 20 for each entity type in both versions.
- **Serializers with no sample:** no sweep gives a value of the serializers 19 (optional unsigned
  integer), 33 (optional global position), 35 (sniffer state) and 37 (copper golem state). The
  game sets 19 for a parrot on the shoulder of a player, for the tongue of a frog and for a
  firework that pushes a player in flight. It sets 35 and 37 only while a sniffer or a copper
  golem acts. No entity type has a value of 33.

Provenance: `black_box_confirmed` (server capture, all the captures, summon sweep, value sweep,
serializer sweep) for the value of the cushion, the 1617 pairs and the 39 serializers,
`source_suggested_black_box_confirmed` (value sweep, serializer sweep) for the pairs and the
serializers with no sample. Kind: wire. Confidence: medium.

### TR776-ENT-003: Entity type of an entity id

- **Observer:** the 26.2 client and a user of the library.
- **Behavior:** the down hop of this document keeps no entity type for an entity id. TR776-ENT-001
  takes the type from `add_entity`, and TR776-ENT-002 finds a value by its serializer.
- **Unknown id:** a `set_entity_data` for an id that the server has not spawned goes through
  TR776-ENT-002 as each other such packet. No limit of TR777-ENT-003 applies to this hop.
- **Chain:** in a chain, the hop of `translation-777.md` keeps its own map, as TR777-ENT-003
  states. Its counted degradations and its exception for the indices below 19 apply before this
  hop.

Provenance: `design`. Reason: a rule by serializer has no memory cost and no limit. Kind:
semantic. Confidence: medium.

### TR776-ENT-004: Packets for an id that the client does not have

- **Observer:** the 26.2 client.
- **Behavior:** the 26.2 client keeps the session open when it gets an entity packet for an
  entity id that it does not have. This applies to the moves, the rotation, the head rotation,
  the entity data, the velocity, the equipment, the passengers, the position sync, the teleport,
  the effects, the hurt animation, the animation, the entity event, the attributes and the
  removal.
- **Result:** the down hop does not need to remove the packets of an entity whose spawn it did not
  send.
- **Experiment:** in the client injection, the marker `entities` sends `move_entity_pos`,
  `move_entity_pos_rot`, `move_entity_rot`, `rotate_head`, `set_entity_data`, `set_entity_motion`,
  `set_equipment`, `set_passengers`, `entity_position_sync`, `teleport_entity`,
  `update_mob_effect`, `remove_mob_effect`, `hurt_animation`, `animate`, `entity_event`,
  `update_attributes` and `remove_entities` for the id 1000000. The client stays in the session,
  and the console line `/say still here` after them comes back. The control `bad` closes the
  session with an error for one extra byte. Thus the client reads each frame of the injector to
  its end.

Provenance: `black_box_confirmed` (client injection). Kind: client agreement. Confidence: high.

---

## 7. Command tree

### TR776-CMD-001: Argument types

- **Observer:** the 26.2 client.
- **Behavior:** an argument type of 26.3 with a key of 26.2 maps by a join by key.
- **Other types:**

| 26.3 type | 26.2 type and its properties |
|-----------|------------------------------|
| `minecraft:context_float_provider`, `minecraft:context_int_provider` | `minecraft:resource_location` |
| `minecraft:slot_source` | `minecraft:item_slots` |
| `minecraft:feature` | `minecraft:resource_key` with the registry `minecraft:worldgen/configured_feature` |
| `minecraft:swing_animation` | `brigadier:string`, kind 0 |

- **Slot source:** a 26.3 slot source is a slot range, as `minecraft:item_slots` reads it, or an id
  or an inline value. The 26.2 client thus reads each slot range. It shows an id or an inline
  value as an error.
- **Experiment:** in the client capture, the player is an operator. In the tree of the 26.2
  server, the argument of `place feature` is `minecraft:resource_key` with the registry
  `minecraft:worldgen/configured_feature`. In the tree of the 26.3 server, it is
  `minecraft:feature`. The 26.3 tree has `minecraft:slot_source` at each node where the 26.2 tree
  has `minecraft:item_slots`, and at more nodes. The 26.3 tree has no `minecraft:item_slots`.
- **Experiment:** in the slot source, the 26.3 server reads `container.0`, `container.*`, the id
  `test:first` and the inline value `{type:"minecraft:slot_range",slots:"container.0"}`. It gives
  an error for the id `test:missing`. The 26.2 server reads `container.0` and `container.*`, and
  gives the error "Unknown slot" for each id and each inline value.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/777/registries.json`, client capture) for the types and the
argument of a feature, `source_suggested_black_box_confirmed` (slot source) for the forms that a
slot source reads, `design` for the map. Reason: a slot range is the form of the same argument
in 26.2. Kind: wire. Confidence: high.

### TR776-CMD-002: Registry of a resource argument

- **Observer:** the 26.2 client.
- **Behavior:** a resource argument names a registry. In 26.3, two names have a new meaning:
  - `minecraft:worldgen/feature` is the registry of configured features. In 26.2, its name is
    `minecraft:worldgen/configured_feature`.
  - `minecraft:worldgen/carver` is the registry of configured carvers. In 26.2, its name is
    `minecraft:worldgen/configured_carver`.
- **Behavior:** the down hop writes the 26.2 name. It maps the four names of TR776-CFG-005 in the
  same way.
- **Material rules:** in 26.3, `minecraft:worldgen/material_condition` and
  `minecraft:worldgen/material_rule` are data-driven registries. In 26.2, these names are static
  registries of types, and 26.2 has no data-driven registry of this content. The argument thus
  becomes `minecraft:resource_location`.
- **Types:** the rule applies to each resource argument (`translation-777.md`, section 0.1). This
  includes `minecraft:resource_key` and `minecraft:resource_or_tag_key`, which the down hop of
  `translation-777.md` can send. Their ids are equal in 26.3 and 26.2 (TR776-CMD-001).
- **Behavior:** after the names and the material rules above, the down hop applies the cases of
  TR777-CMD-005, with 26.2 as the target version. Thus:
  - when the 26.2 client holds the registry, the argument does not change;
  - when the registry is a registry of 26.2 that the 26.2 client does not hold, the type changes
    by the table of case 2;
  - when the registry is absent in 26.2, the argument becomes `minecraft:resource_location`.
- **Data:** each registry that the 26.3 client holds and the 26.2 client does not hold is absent in
  26.2, or has a new name above. Thus case 2 never meets `minecraft:resource`,
  `minecraft:resource_or_tag` or `minecraft:resource_selector` in a vanilla tree.
- **Vanilla tree:** the registries of the table of nodes of TR777-CMD-005 are registries of 26.2
  that the 26.2 client does not hold. Their arguments are `minecraft:resource_key` and
  `minecraft:resource_or_tag_key`, so case 2 does not change their type.
- **Experiment:** in the data pack of the client jar of 26.3, the configured features are in
  `worldgen/feature/`, the configured carvers in `worldgen/carver/`, and material conditions and
  rules in `worldgen/material_condition/` and `worldgen/material_rule/`. In 26.2, the configured
  features and carvers are in `worldgen/configured_feature/` and `worldgen/configured_carver/`.
  The 26.2 data pack has no directory of material conditions or rules. The registry reports give
  the static names of TR776-CFG-005.

Provenance: `black_box_confirmed` (the data pack of each client jar,
`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/777/registries.json`) for the names, `black_box_confirmed`
(TR777-CMD-005, client injection with the 26.2 client; the version reports of 26.3 and 26.2; the
synchronized registries of TR776-CFG-002) for the registries that the 26.2 client holds, `design`
for the map. Reason: in 26.2, `minecraft:worldgen/feature` names the static registry of feature
types. The client then suggests wrong entries. Kind: wire. Confidence: medium.

---

## 8. Serverbound

### TR776-SB-001: Swing and punch

- **Observer:** a player.
- **Behavior:** the 26.2 client sends `swing` with a hand. 26.3 has no `swing`. It has `punch` with
  no field, for a swing of the main hand.
- **Behavior:** the up hop maps a `swing` of the main hand to `punch`.
- **After a use or a drop:** the up hop drops a `swing` of the main hand that comes after one of
  these packets, and before the third `client_tick_end` after that packet:
  - `use_item_on`, `use_item` or `interact`;
  - `player_action` with the 26.2 action 4 (drop one item) or 3 (drop the stack).

  The 26.3 server swings the arm itself after a use and after a drop.
- **Behavior:** the up hop drops a `swing` of the off hand. The 26.3 server swings the off hand
  itself after a use with the off hand.
- **Count:** a `swing` that the up hop drops adds to no counter. The 26.3 server makes the same
  swing itself (TR777-GEN-004, step 1).
- **Order:** the 26.2 client sends `swing` after an attack. 26.3 also sends `punch` after an attack.
  Thus the order does not change.
- **Attack strength:** a `swing` resets the attack strength of the player on the 26.2 server, and a
  `punch` resets it on the 26.3 server. The 26.3 client sends no `punch` after a use or a drop.
  The removal of a `swing` after a use or a drop thus gives the attack strength of a 26.3 client.
- **Experiment:** in the client capture, the 26.2 client sends `swing` in the same millisecond as
  each `use_item_on`, `use_item` and `interact`. After a placed sign, it sends two `swing` packets
  after the second `client_tick_end`. The 26.3 client sends no `swing` and no `punch` after a use.
  It sends `punch` in each tick of a dig. The observer capture and the off hand show the swings of
  the 26.3 server after a use (TR776-PLAY-007).
- **Experiment, drop:** in the client drop and chat, the 26.2 client sends `swing` of the main hand
  in the same millisecond as the drop action. The 26.3 client sends nothing after the drop. In the
  player actions, the observer of the 26.3 server gets `swing_animation` of the main hand after
  each drop. The observer of the 26.2 server gets no `animate` for a drop.
- **Experiment, attack strength:** in the attack strength, the first hit takes 1 health from the
  pig in both versions. The hit one tick after the `swing` or the `punch` takes less than a third
  of that in both versions.
- **Experiment, attack:** in the client capture, the 26.2 client sends `attack` and then `swing` of
  the main hand in the same tick. The 26.3 client sends `attack` and then `punch` in the same tick.
  The body of `attack` has the same bytes in both versions. In a dig, the 26.2 client sends
  `swing` and the 26.3 client sends `punch` in the same ticks: two in the tick of the start, and
  one in each later tick.

Provenance: `black_box_confirmed` (client capture, observer capture, off hand, client drop and
chat, player actions, attack strength) for the swings after a use and after an item drop and for
the attack strength, `black_box_confirmed` (client capture) for the order of an attack and for a
dig, `design` for the removal of a `swing`. Reason: a late `swing` is a swing of the use, and the
removal of a free swing within three ticks only loses one animation. Kind: semantic. Confidence:
medium.

### TR776-SB-002: Accept a teleport

- **Observer:** a player.
- **26.2 client:** after a `player_position` packet, the client sends `accept_teleportation` with
  the id. It sends `move_player_pos_rot` at once after it. This move has these values:
  - The position and the rotation are those of the player after the teleport.
  - While the player rides, the client does not apply the teleport. The move then has the position
    and the rotation that the player had before the packet.
  - `flags` is 0: not on the ground, and no horizontal collision.
- **Time of the answer:** the client handles each `player_position` alone, in the order of the
  packets. Two teleports thus give an accept, a move, an accept and a move. The client also answers
  before it has loaded. No `client_tick_end` comes between an accept and its move. The answer to a
  `keep_alive` is the only packet that can come between them.
- **26.3 layout:** `accept_teleportation` has the id, x, y and z Doubles, and yaw and pitch Floats.
  The 26.3 client sends no move after it.
- **Owner of each value:** the server sends each absolute value, and the client does not change it. Only
  the client knows the position and the rotation before the teleport, so only the client knows the
  result of a relative value. The moves do not give these values:
  - A client that rides reports only its rotation (`movement-checks.md`, MVC-PKT-011).
  - The mouse and `player_look_at` turn the client, and the client reports the turn only in its next
    client tick (`movement-checks.md`, MVC-PKT-010).
- **Teleport with no relative position and no relative rotation:** the up hop writes the 26.3
  `accept_teleportation` at once, in place of the 26.2 packet. It takes the position and the rotation
  from the `player_position` packet with the same id.
- **Other teleport:** when `x`, `y`, `z`, the yaw or the pitch is relative, the up hop holds the accept
  until the answer. It then writes the accept. Each relative value comes from the answer. Each absolute
  value comes from the `player_position` packet.
- **Pitch limit:** the up hop limits an absolute pitch of `player_position` to the range from −90 to
  90. The client does the same before it answers (`entity-physics.md`, PHY-SRV-010).
- **Other id:** when the id is not the id of the last `player_position`, the up hop also holds the accept
  until the answer. It then writes the accept with the position and the rotation of the answer. The
  server ignores such an accept (TP-CONFIRM-ACC-010).
- **Repeated accept before the answer:** the up hop drops an accept with the id of the accept whose answer
  is due, and adds 1 to `dropped`. A 26.2 server disconnects the client for it (TP-CONFIRM-ACC-005).
  Some clients of players send it, and the teleport is already confirmed, so the hop keeps the session.
- **Repeated accept after the answer:** the up hop writes it as it writes the first one. When its id is
  the newest id, the server disconnects the client (TP-CONFIRM-ACC-005).
- **Answer to a held accept:** the answer is the next `move_player_pos_rot`. The up hop writes the
  accept in place of it.
- **Answer to a written accept:** the answer is the next `move_player_pos_rot` with the position of the
  accept. The up hop writes nothing for it, because the accept gave the server this position. The
  rotation does not decide. A `move_player_pos_rot` with another position goes through as a move, and it
  does not end the wait for the answer.
- **Late answer:** other packets and a `client_tick_end` can come before the answer. They do not end the
  wait. A late answer can come in the same client tick as a move. The two positions disconnect the
  client when both go to the server (MVC-VAN-003).
- **Output:** an accept and its answer give one 26.3 packet. The connection closes after 64 packets with
  no output, so the up hop must not drop both.
- **End of a held accept:**
  - The answer never comes: the accept stays held. A `move_player_*` packet that is not an answer
    causes a resend when more than 20 ticks have passed after the teleport (TP-CONFIRM-RES-006). The resend has no relative flag, so its accept does not wait.
  - An accept with another id comes first: it replaces the held one, and the up hop adds 1 to `dropped`.
  - The game state ends first: the up hop forgets the held accept and the due answer, and adds nothing.
    The ids start again after a new configuration (TP-CONFIRM-ID-001).
- **Answer that is not finite:** when the up hop does not hold the accept, the packet is not an answer
  and goes through as a move.
  For a held accept, a relative value of the answer goes into the accept. The server then does one of
  these:
  - It disconnects the client for a NaN coordinate, or for an angle that is NaN or infinite
    (MVC-VAN-001).
  - It sends a correction for an infinite coordinate (MVC-VAN-002). An mcrs server disconnects the client
    in this case too (`movement-checks.md`, MVC-CHK-023).
- **Packets between:** each other packet goes through as usual. After an accept that the up hop wrote,
  the teleport is not pending on the server. The server thus applies the moves that come between.
  While the up hop holds an accept, the server applies only the rotation of such a move
  (MVC-VAN-005), and the move can cause a resend (TP-CONFIRM-RES-006).
- **Two accepts and then two answers:** the vanilla client does not send this order. Only the first
  answer belongs to an accept. The second one goes through as a move.
- **Error:** a `move_player_pos_rot` that does not have 33 bytes is a protocol close (`login.md`,
  LOGIN-OTH-005).
- **Experiment:** in the client capture, the 26.2 client sends `move_player_pos_rot` as the next
  packet after each of 12 `accept_teleportation` packets, also in a boat. The 26.3 client sends
  `accept_teleportation` with the position and the rotation, and no move after it.
- **Experiment, confirmation:** the bot sends a probe move after a teleport. After an accept with
  the newest id and no `move_player_pos_rot`, the server applies the probe move. After no accept, or
  after an accept with an id that the server never sent, the server does not apply it. After
  two accepts with the newest id, the server disconnects the client with the translation key
  `multiplayer.disconnect.invalid_player_movement`.
- **Experiment, two positions:** the bot sends two `move_player_pos` packets with no
  `client_tick_end` between them. MVC-VAN-003 (`movement-checks.md`) gives the results of both versions.
- **Experiment, accept of 26.3:** the 26.3 server sets the rotation to the yaw −170 and the pitch
  90, and it applies the probe move. An accept 1000 blocks from the destination gives a new
  `player_position` with the destination, zero velocity and no relative flags. In the confirmation
  experiment, a probe move with no accept gives such a packet from 26.2 and from 26.3.
- **Experiment, teleport out of a boat:** the player is at the seat of the boat, at y 100.5875 and
  z 8.5. The server sends `set_passengers` with no passenger and then one `player_position`. The
  position is 0, 10 and 0, and each position flag is set. No packet before it has the position
  of the player. The console reports the destination y 110.5875 and z 8.5.

Provenance: `source_suggested_black_box_confirmed` (client capture) for the layouts, the order and
the position of the answer. `source_suggested_black_box_confirmed` (confirmation, two positions,
accept of 26.3, teleport out of a boat) for the behavior of the two servers. `source_suggested` for `flags`, the answer of a
player that rides, and the time of the answer. `design` for the other
statements. Kind: wire. Confidence: high.

Reason for the owner: a 26.2 server confirms a teleport on the id alone, but the 26.3 layout also needs
a position and a rotation. A vanilla 26.3 server handles this position as a move from the destination
(TP-CONFIRM-ACC-009). Other servers can accept only the destination (`movement-checks.md`,
MVC-LAT-008). A client that moved before its answer reports another position. The destination that the
server sent is thus correct for each server.

Reason for the position: the type of the packet does not show that it is an answer. A client that sends
no answer would lose its next move. In the production log of pull request 1463, each late answer had the
position of the teleport, and two clients sent no answer while the log was open. The log does not give the
rotation of a late answer.

Reason for the time: an accept that does not wait needs no answer, and a client can send its answer late
or never. The `teleport` command keeps the rotation with a relative yaw and pitch, so its accept waits.

### TR776-SB-003: Sign update

- **Observer:** a player.
- **26.2 layout:** position, a Boolean "front text", four Strings of at most 384 characters.
- **26.3 layout:** position, four Strings of at most 384 characters, a VarInt side: 0 for the back
  and 1 for the front.
- **Behavior:** the up hop writes the 26.3 layout. The Boolean `true` gives side 1, and `false`
  gives side 0.
- **Experiment:** in the client capture, the player edits the back and then the front of a sign.
  The 26.2 client writes the Booleans `false` and `true` after the position. The 26.3 client writes
  the sides 0 and 1 after the four Strings.

Provenance: `black_box_confirmed` (client capture). Kind: wire. Confidence: high.

### TR776-SB-004: Player action

- **Observer:** a player.
- **Behavior:** 26.3 adds the action "change the dig direction" at 1. The up hop maps each 26.2
  action 1 or more to the same action plus 1. The action 0 does not change.
- **Behavior:** 26.2 has no action "change the dig direction". The 26.3 server thus gets no action
  1 through this hop.
- **Experiment:** in the player actions, the 26.2 actions 4, 6, 3 and 1 and the 26.3 actions 5, 7,
  4 and 2 give the same result. The server drops one item, swaps the hands, drops the stack and
  stops the dig. In the client capture, the 26.3 client sends the action 1 when the player looks
  at another face of the same block during a dig.

Provenance: `black_box_confirmed` (player actions, client capture). Kind: wire. Confidence: high.

### TR776-SB-005: Item stacks from the client

- **Observer:** a player in creative mode.
- **Behavior:** the up hop maps each item, each component and each id of an item stack by a join by
  key. Each key of 26.2 in these registries is also a key of 26.3.
- **Components:**
  - `minecraft:swing_animation` becomes `minecraft:attack_animation` with the same value;
  - `minecraft:map_color` is removed. Each removed value and each removed type adds 1 to `pruned`
    (TR777-GEN-004, step 3);
  - `minecraft:pot_decorations`: the list gives the four sides in the order `back`, `left`,
    `right` and `front`. Each side is present, as TR776-CHK-002 states for the up hop. A side
    with no entry gives `minecraft:brick`. Each side has the count 1 and no components;
  - a direct `minecraft:instrument` gets `durability_damage` = 0;
  - a direct trim material with the asset name `<n>` gets the palette `minecraft:trim/<n>`. The map
    of overrides is removed;
  - `minecraft:teleport_randomly` in a consume effect gets "directional particles" = `true`;
  - in each place of TR776-SUB-009, item "Places of a potion predicate", the value of a
    `minecraft:potion_contents` predicate becomes a compound with this value as `potions`. The map
    applies at each depth: in the network list, in each lock, in each hover of a text of the stack,
    and in each stack or lock in the NBT of `minecraft:block_entity_data`, `minecraft:entity_data`
    and `minecraft:bees`. A body of an enchantment never comes from the client.
- **Block entity data:** the `sherds` of a decorated pot change in the same way. Each side is
  the NBT compound of TR776-CHK-002, with the key `id` only.
- **Block state fields:** in the NBT of `minecraft:block_entity_data`, `minecraft:entity_data`
  and `minecraft:bees`, each block state field of TR776-CFG-006 gets the 26.3 form.
  `Name` gives `id`, and `Properties` gives `properties`. The 26.3 server does not read a block
  state in the 26.2 form (TR776-SUB-012, item entity data).
- **Bucket:** `minecraft:bucket_entity_data` stays (`translation-nbt.md`, TRN-HOP-001).
- **Substitutes:** a substitute stays the 26.2 item. A substitute entity type or key in NBT stays
  the 26.2 key.
- **Error:** a stack that does not decode closes the session as a protocol close (`nbt-quota.md`,
  NBQ-REF-002).

- **Experiment:** in the component encode, a direct instrument of 26.3 with `durability_damage` 0
  gives the same hash as the 26.2 sample with no such field. A teleport consume effect of 26.3
  with "directional particles" `true` gives the same hash as the 26.2 sample.

Provenance: `black_box_confirmed` (component encode, the NBT forms of TR776-CFG-006) for the
forms, `design` for the values. Reason: each value is the 26.3 default, so the server gets the stack that the 26.2
player sees. Kind: wire. Confidence: high.

### TR776-SB-006: Claims of a container click

- **Observer:** a player.
- **Behavior:** the up hop changes each claim as `translation-claims.md`, TRC-CLM-002 to
  TRC-CLM-004, states. It maps the item id and the component type ids of a claim by a join by key.
  It keeps each hash and the count.
- **Type with no upper form:** `minecraft:map_color`, added or removed, gives a never-matching
  claim. 26.3 has no such type.
- **Unsafe values:** the values of these types can hold a block state field or the `sherds` of a
  decorated pot in NBT. Both versions accept each NBT compound with the same hash. The down hop
  changes the form of these fields (TR776-CFG-006, TR776-CHK-002, TR776-SUB-012). 26.2 does not
  read a block state in the 26.3 form.
  - `minecraft:entity_data`;
  - `minecraft:block_entity_data`;
  - `minecraft:bees`, in the entity data of an occupant.
- **Unsafe value inside another value:** `translation-claims.md`, TRC-CLM-009, adds the types that
  can hold such a value. `minecraft:pot_decorations` is safe. It is a list in 26.2 and an object
  in 26.3, so a 26.2 hash never has the form of a 26.3 value.
- **Renamed type:** `minecraft:swing_animation`, added or removed, becomes
  `minecraft:attack_animation` with the same hash.
- **Safe types with a changed value:** these types keep the hash. A hash that differs follows
  TRC-CLM-005.
  - `minecraft:trim` and `minecraft:provides_trim_material` with a direct material: each 26.3
    value has the field `palette_id`. Each 26.2 value has the field `asset_name` and no
    `palette_id`. Thus no form is in both versions.
  - `minecraft:instrument` with a direct value: a `durability_damage` of 0 has no field in the
    persistent form, and it has the 26.2 meaning. Each other `durability_damage` has a field that
    26.2 never writes. 26.2 also never writes a use duration of 0.
  - `minecraft:consumable` and `minecraft:death_protection`: the down hop removes only the Boolean
    "directional particles" of a teleport. The value `true` has no field and has the 26.2 meaning.
    26.2 never writes the value `false`.
  - The partial predicate `minecraft:potion_contents`: no form is in both versions (TR776-SUB-009).
- **Other types:** each other type of both versions keeps the hash.
- **Experiment:** in the component encode, each sample of a type of both versions gives the same
  hash in both versions, with these exceptions. A direct instrument with a `durability_damage`
  other than 0 and a teleport effect with "directional particles" `false` give another hash. A
  block predicate with a potion predicate, pot decorations and a direct trim material have no
  form that both versions accept. The 26.2 sample of `minecraft:swing_animation` and the 26.3
  sample of `minecraft:attack_animation` give the same hash.
- **Types of 26.3 only:** the patch of a 26.3 stack can add or remove a type of TR776-SUB-009
  item 1. A 26.2 claim cannot name such a type, so it does not match (TRC-CLM-005).
- **Later hop:** the hop of `translation-777.md`, TR777-SB-003, then applies its own list.
- **Substitutes:** a claim for a substitute item names the 26.2 item (TRC-CLM-005). This applies
  also to a substitute in a nested stack, with its values of TR776-SUB-011. The item id of the
  nested stack already differs, so the patch adds no new false match.

Provenance: `black_box_confirmed` (component encode; trim forms; body decode of TR776-CFG-004;
TR775-SUB-009 for the instrument of 26.2; `docs/spec/fixtures/item-component-absent-fields.json`)
for the hashes and the forms, `source_suggested_black_box_confirmed` (NBT forms, item entity data)
for the block state fields, `design` for the claims. Reason: a never-matching claim costs one
extra slot packet, and a false match leaves the slot of the client wrong. Kind: semantic.
Confidence: high.

### TR776-SB-007: Packets with the same body

- **Observer:** the 26.3 server.
- **Behavior:** each serverbound packet that no rule of this document names keeps its body. 26.3
  writes some packets with a new codec, but the bytes do not change. These are `use_item`,
  `use_item_on`, `move_vehicle`, `chat`, `chat_command_signed`, `chat_session_update`,
  `command_suggestion` and `set_structure_block`.
- **Command suggestions:** a 26.3 server can read a shorter command text from a player with no
  right to use command blocks. That limit is a rule of the server, not of this hop.
- **Experiment:** in the client capture, `use_item`, `use_item_on`, `move_vehicle`,
  `chat_command`, `interact`, `paddle_boat` and `player_input` have the same bytes in both
  versions, except the sequence numbers. In the client drop and chat, `chat` with no signature has
  the same bytes, except the time and the salt.
- **Signed chat:** `chat` with a signature, `chat_command_signed` with an argument signature and
  `chat_session_update` follow TR776-GEN-005.
- **Experiment, chat:** in the client chat and debug, the offline client of each version sends
  these packets with the same bytes, except the time and the salt:
  - `chat_command_signed` for `/say hello there`, with an empty list of argument signatures;
  - `chat` for "hi", with no signature.

  The client sends no `chat_session_update` and no `chat_ack`. For each text that it types in the
  chat screen, `command_suggestion` has the same bytes in both versions.
- **Experiment, structure block:** the bot sends the same two `set_structure_block` bodies to each
  server. In both versions, `data get block` then gives the same mode, rotation, mirror, offset,
  size, integrity, seed and flags. The rotations 1 and 3 give a turn of 90 degrees clockwise and
  counterclockwise.

Provenance: `black_box_confirmed` (client capture, client drop and chat, client chat and debug,
structure block) for the packets of the experiments, `design` for the signed forms
(TR776-GEN-005). Kind: wire. Confidence: medium.

---

## 9. Degradations

Each row is a result that a 26.2 player sees, and the rule that states it.

| Result | Rule |
|--------|------|
| a poplar block looks like a pale oak block | TR776-SUB-002 |
| poplar leaves look like cherry or birch leaves | TR776-SUB-002 |
| a straw bed looks like snow, and the player gets a setback on its pillow | TR776-SUB-002 |
| a shelf mushroom looks like a cocoa pod, and it does not bounce | TR776-SUB-002 |
| wool and concrete stairs and slabs look like quartz or mud bricks | TR776-SUB-002 |
| some substitute blocks break slower, or a block shows again after a dig until the server breaks it | TR776-SUB-001, TR776-SUB-002 |
| a cushion item is a carpet, and a cushion entity is invisible | TR776-SUB-003, TR776-ENT-001 |
| a creative player who moves a cushion or a straw bed stack gets a carpet or snow with a stack size of 16 | TR776-SUB-011 |
| a text shows the key of the name of a new item or entity, and its hover shows the substitute | TR776-SUB-013 |
| a creative player who moves a stack with the entity data of a cushion or a poplar boat gives the server the 26.2 entity type | TR776-SUB-012 |
| an explorer map item is a plain filled map | TR776-SUB-003 |
| some new sounds do not play | TR776-SUB-005 |
| a new map decoration shows as a red marker | TR776-SUB-007 |
| a sherd stack on a pot loses its count and its components | TR776-SUB-009 |
| a recipe display that needs a component of 26.3 only shows each stack of its inner display | TR776-SUB-010 |
| a trade cost that needs a component of 26.3 only shows without that component | TR776-PLAY-013 |
| the marker of a player outside a map turns with the player | TR776-PLAY-014 |
| a block predicate of a tool loses its test of potion effects | TR776-SUB-009 |
| a biome attribute that adds to the value of the dimension replaces that value | TR776-CFG-004 |
| a slot source by id or by an inline value shows as an error in the command line | TR776-CMD-001 |
| a command argument of a material condition or a material rule has no suggestions | TR776-CMD-002 |
| a stepped move shows only its end | TR776-PLAY-003, TR776-PLAY-004 |
| some particle bursts are smaller | TR776-PLAY-006 |
| a swing has the animation of the 26.2 client | TR776-PLAY-007 |
| teleport trails and dig progress of other players are absent | TR776-PLAY-008 |
| a potion that breaks with no sound plays a sound | TR776-PLAY-008 |
| a block that lands shows no transient state, and post effects are absent | TR776-PLAY-009 |
| some clicks in a container cause one extra slot update, for example a click on a stack with a component of 26.3 only, on a hive with bees or on a bundle that holds stacks | TR776-SB-006 |

---

## 10. Intentional deviations

None.

## 11. Unresolved

None.
