# Translation between 26.2 and 26.1: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states what a 26.1 client sees when it plays through the hop between 26.2 and
26.1. The hop translates each packet between the two versions. The 26.1 client has protocol
version 775. The releases 26.1, 26.1.1 and 26.1.2 have this protocol version. The 26.2 form has
protocol version 776.

This document has the same layout as `translation-777.md`. It uses the terms and the rules of
that document by reference. It states only what the 26.1 client, a player or a user of the
library can see.

## 0. Conventions

### 0.1 Terms

- The terms of `translation-777.md`, section 0.1, apply, with these changes.
- **Source version**: 26.2. Each packet comes to the down hop in the 26.2 form. It comes from a
  server of 26.2, or it is the output of the down hop of `translation-776.md`.
- **Target version**: 26.1. The client reads and writes each packet in the form of this version.
- **Translated session**: a session of a client of the target version through this hop.
- **Up hop**: the change of a serverbound packet from the 26.1 form to the 26.2 form. The output
  goes to a server of 26.2, or to the up hop of `translation-776.md`.
- **Compat table**: the files of `assets/mcrs/protocol_translation/776/` and
  `assets/mcrs/protocol_translation/775/`. They hold the packet tables, the registries, the block
  states and the default components of the items of each version.
- **Hashed stack**: a stack of a container click in the hashed form. It has an item id, a count,
  and a hash for each added component and each removed component type.
- **Claim**, **never-matching claim**, **unsafe type** and **false match**: as
  `translation-claims.md`, section 0.1, defines them.
- **Bed state**: a block state of one of the 16 bed blocks of 26.1, for example
  `minecraft:red_bed`.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". A rule with the label `design` states a translation choice.
The reference has no translation, so such a rule is never a deviation.

A rule with the label `black_box_confirmed` cites a file of `assets/mcrs/protocol_translation/` or
an experiment of section 0.3. A fact from the reference that an experiment confirms has the label
`source_suggested_black_box_confirmed`. Section 11 lists each question that no experiment answers
yet.

### 0.3 Artefacts cited

- `assets/mcrs/protocol_translation/775/`: the version report of 26.1.2. `schema.json` gives
  protocol 775, the releases 26.1, 26.1.1 and 26.1.2, and data version 4790.
- `assets/mcrs/protocol_translation/776/`: the version report of 26.2.
- In each folder, `packets.json` gives the packet tables, `registries.json` the static
  registries, `blocks.json` the block states and `item_defaults.json` the default components of
  each item.

The experiments below run each release with the tools of `README.md`, section "Experiments". The
scripts are in `tools/vanilla-server/experiments/translation-776/`, in
`tools/vanilla-server/experiments/translation-775/` and in `tools/vanilla-oracle/older-release/`.
A rule cites an experiment by its name. To compare two captures, decode each with `decode.py` and
compare the bodies of each packet name with the report `body`.

- **Server capture:** run `run.sh` for 26.1.2 and for 26.2 with `commands-776.txt` of
  `translation-776/`. Decode each `session.cap` with `decode.py`. The console lines set blocks,
  block entities, entities, particles, sounds and advancements. The bot joins and stays.
- **Sulfur:** run `run.sh` for 26.1.2 with `commands-sulfur-775.txt` and for 26.2 with
  `commands-sulfur-776.txt`. The README of `translation-775/` lists the steps. The console places
  beds, makes teams with each kind of colour, summons cube mobs, a TNT minecart and falling blocks,
  and measures each cube mob with volume selectors. In 26.2, it also makes a geyser, summons sulfur
  cubes and an armor stand, and sets the new attributes of the bot.
- **Client capture:** run `run.sh` for each release with `client-commands.txt` of
  `translation-776/` and `CLIENT_INPUT=client-input.txt` of `translation-775/`. The vanilla client
  of that release plays behind the frame tee of `tools/mcrs_minecraft_client_recorder`. The client
  attacks a pig, uses an item on a block, uses an item, digs, edits both sides of a sign and rides
  a boat. Then it changes to spectator mode, attacks a pig, and attacks the air.
- **Trade and map:** run `run.sh` with `commands-trade-776.txt` and `BOT_SECONDS=38`, for 26.1.2
  with `actions-trade-775.txt` and for 26.2 with `actions-trade-776.txt`. The bot uses a villager,
  opens a barrel, uses two maps, sleeps in a bed and requests its statistics.
- **Particles:** run `run.sh` for 26.2 with `commands-particles-776.txt` of `translation-775/`.
  The console sends each of the eight new particle types once, with a different value in each
  option.
- **Summon sweep:** run `run.sh` for each release with `commands-summon-all.txt` and
  `BOT_SECONDS=60`. Then run `entity_data.py` with `PROTOCOLS=775,776` on the two captures of the
  sweep and the two captures of the sulfur experiment.
- **Body decode:**
  1. Write the report `registry-nbt` of `decode.py` for the 26.2 server capture.
  2. Rewrite it with `bodies.py` of `translation-775/`, with `--cases`.
  3. Run the golden `registry_bodies` of `older-release/run.sh` for 26.1.2 on the result.
  4. Run the same golden on the output of `bodies.py` with `--cases --raw`.

  For 26.1.2, the golden writes `ok` and the body that 26.1.2 encodes again from the decoded
  value.
- **Component encode:** run the golden `item_plain` of `older-release/run.sh` for 26.1.2 and for
  26.2. Give it the rows of `tools/item-component-samples/cases.json`,
  `older-release/cases-776.json` and `older-release/cases-entity-data.json` in one file. Compare
  the bytes and the hash of each row.
- **Trim forms:** the experiment of `translation-774.md` with the same name. Compare the
  captures of 26.1.2 and 26.2.
- **Client injection:** run `run.sh` for 26.1.2 with `commands-inject.txt`,
  `CLIENT_INPUT=client-inject-input.txt` and `INJECT=inject-775.txt` of `translation-775/`. The
  frames are the frames `entities` and `bad` of `inject-776.txt`.
- **Entity data injection:** run `run.sh` for 26.1.2 with `commands-inject.txt` of
  `translation-776/`, `NO_TEE=1` and `CLIENT_INPUT=client-data-input.txt` of `translation-775/`.
  The client sends the chat message `data`, and two seconds later the message `after`. Each
  `INJECT` file of `translation-775/` has one frame `data`: a `set_entity_data` for `{self}` with
  one value. Do one run for each file:
  1. `inject-data-index.txt`: index 99, the serializer 1 (Int) and the value 1;
  2. `inject-data-kind.txt`: index 0, the serializer 8 (Boolean) and the value `true`;
  3. `inject-data-byte.txt`: index 0, the serializer 0 (Byte) and the value 0.

  Read the close in the log of the injector and the error in the output of the client.
- **Block facts:** run the golden `block_facts` of `older-release/run.sh` for 26.2 with
  `block-facts-776.txt` of `translation-775/`, and for 26.1.2 with `block-facts-775.txt`. Line `n`
  of the second file is the substitute state of line `n` of the first file. Compare the two
  outputs line by line.
- **Hover:** run `run.sh` for 26.2 with `commands-hover-776.txt` of `translation-775/`. The
  console makes the bot an operator. It gives the bot a bucket of a sulfur cube with no
  components and one with a sulfur cube content, and summons a sulfur cube. The sulfur cube then
  kills the bot. Decode the NBT of each `system_chat`.
- **Hover injection:** write the frames with `hover.py` of `translation-775/`, as its README
  states. Run `run.sh` for 26.1.2 with `commands-hover-client.txt`,
  `CLIENT_INPUT=client-hover-input.txt`, `NO_TEE=1` and `INJECT` set to the frames. Each frame is a
  `system_chat` with one hover. The client sends `ok`, then `alive`, then `bad`. Do one run for
  each frame of `bad`, and read the report of the close in the folder `debug` of the client.
- **Release reports:** for each server jar of 26.1, 26.1.1 and 26.1.2, run the report generator
  of the jar. Compare the reports, the file `version.json` and the data packs in the jars.
- **Client jars:** read the files of each client jar and of its asset index: the block states and
  the models of the beds, the texts of `en_us.json` and the sound events of `sounds.json`.
- **Debug request:** run `run.sh` with `BOT_SECONDS=14`, `commands-debug-request.txt` of
  `translation-775/` and an actions file of the same folder. The console file has the lines
  `WAIT 2`, `JOIN` and `WAIT 14`. Each line of the actions file sends one
  `debug_subscription_request`, one second after the line before it. These are the runs:
  1. 26.1.2, `actions-debug-request-775.txt`: the id 0 two times, the id 0 33 times, the id 15,
     and then the id 16.
  2. 26.2, `actions-debug-request-776.txt`: the id 0 two times, the id 0 32 times, the id 15, and
     then the id 0 33 times.
  3. 26.2, `actions-debug-request-776-id.txt`: the id 15, and then the id 16.
- **Wire forms:** run `run.sh` for 26.1.2 and for 26.2 with `commands-wire.txt` of
  `translation-775/`. The console makes a team with each field, makes the bot an operator, and
  gives the bot an attribute modifier. It fills three blocks of one section, sends a particle for
  each layout of options, and plays a note block near an allay. Decode `set_player_team`,
  `update_attributes`, `section_blocks_update`, `block_update` and `level_particles` with the
  report `body`. Run `tree.py` of `translation-775/` with the parser id 16.
- **Pack answer:** run `run.sh` for 26.2 with `--known-packs`, and again with no flag. Then let
  the bot of `experiments/bot.py` answer a 26.2 server with `minecraft:core` of version `26.1.2`.
  Decode `select_known_packs` and `registry_data` of each capture.
- **Client pack answer:** run `run.sh` for 26.1.2 with `commands-hover-client.txt` of
  `translation-775/`, `CLIENT_INPUT=client-hover-input.txt`, `NO_TEE=1`, an empty `INJECT` file,
  `INJECTOR=packs.py` and `REPLACE=26.2`. The injector changes the version of each offered pack to
  `26.2`. It logs the answer of the client, and for each `registry_data`, whether an entry has a
  body. Run it again with `REPLACE=26.1.2`.
- **Text carriers:** run `run.sh` for 26.2, 26.3 and 26.4 with `commands-texts.txt` of
  `translation-775/` and `BOT_SECONDS=30`. Each console text has a hover `show_item` of
  `minecraft:tadpole_bucket`. The console puts such a text into each place of TR775-SUB-016 that a
  command can reach. Run `texts.py` of `translation-775/` on each capture.
  It names each clientbound packet with the key of the hover in its body.
- **Carrier injection:** write the frames with `carriers.py` of `translation-775/`, as its README
  states. Each frame puts a text with a hover `show_item` into one place of TR775-SUB-016 that a
  vanilla server never fills. Run `run.sh` for the target client with
  `commands-hover-client.txt`, `CLIENT_INPUT=client-carriers-input.txt`, `NO_TEE=1` and `INJECT`
  set to the frames. The client sends the commands `ok`, `alive`, `bad` and `after`. The injector
  sends a CONFIGURATION frame before the end of CONFIGURATION. The frames `ok` have the key
  `minecraft:tadpole_bucket` in each place. Do one run for each place with a source-only key in
  the frames `bad`. Read the report of the close in the folder `debug` of the client. For 26.1.2,
  the source-only key is `minecraft:sulfur_cube_bucket`.
- **Text layouts:** run `run.sh` for 26.1.2, 26.2, 26.3 and 26.4 with `commands-layouts.txt` of
  `translation-775/`, `PROPERTIES=properties-layouts.txt` and `BOT_SECONDS=25`. The server has a
  message of the day and a pack with a prompt. The bot declines the pack. The console makes a boss
  bar and an objective in the sidebar, changes each field of both, summons a wither and gives the
  bot a score with each number format. Decode `boss_event`, `set_objective`, `set_score`,
  `server_data` and `resource_pack_push` with the report `body`.
- **Layout injection:** run `run.sh` for 26.1.2, 26.2, 26.3 and 26.4 as the carrier injection
  does, with `INJECT=inject-layouts.txt` of `translation-775/`. The frames `ok` are three
  operations of `boss_event`, a `server_data` with an icon and a `test_instance_block_status` with
  a size. The frame `bad` is the same `test_instance_block_status` with one more byte.
- **Login reason:** run `login.py` of `translation-775/` with a key, and connect the target client
  to it. The script answers the login with a `login_disconnect` with the text `h` and a hover
  `show_item` of the key. A close in LOGIN gives no report, so take a picture of the screen of the
  client. Do one run with `minecraft:tadpole_bucket` and one run with the source-only key of the
  carrier injection.
- **Limit injection:** write the frames with `limits.py` of `translation-775/`. Run `run.sh` for
  26.2 as the hover injection does. The frames `ok` are an `update_attributes` of the player with
  128 entries and a `container_set_slot` of a crossbow with 1024 stacks in
  `minecraft:charged_projectiles`. The frame `bad` has 129 entries in one run, and 1025 stacks in
  the other run.
- **Creative limit:** run `run.sh` for 26.2 with `commands-limit-sb.txt` of `translation-775/`.
  The actions file is the output of `limits.py` for `5,slot,1024` and `9,slot,1025`. The bot is
  in creative mode and sends a crossbow with 1024 stacks, and then one with 1025 stacks. Read the
  time of the disconnect in the server log.
- **Spectator result:** run `run.sh` for 26.2 with `client-commands.txt` of `translation-776/` and
  `CLIENT_INPUT=client-input.txt` of `translation-775/`. Read `spectator_action` and `set_camera`
  of the capture. Then run the idle run of `spectator-camera/` for 26.2. The idle limit is one
  minute. The spectator bot sends `spectator_action` with the value 0 after 40 seconds.
- **Events:** run `run.sh` for 26.1.2 and for 26.2 with `commands-events.txt` and
  `actions-events.txt` of `translation-776/`, and with `OBSERVER=30`. Compare the `level_event`
  and `entity_event` frames of the console lines and the actions in both captures of each
  release.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TR775-GEN` | the general rules of the hop |
| `TR775-LOG` | the LOGIN state |
| `TR775-CFG` | the CONFIGURATION state: registries, known packs, tags |
| `TR775-SUB` | the substitutes of source-only keys and the changed values |
| `TR775-CHK` | the chunk data |
| `TR775-PLAY` | the PLAY packets, clientbound |
| `TR775-ENT` | entity types, entity data and entity events |
| `TR775-CMD` | the command tree |
| `TR775-SB` | the serverbound packets |

### 0.5 Scope

In scope: the packets `login_finished` and `login_disconnect` of LOGIN, and each packet of the
CONFIGURATION and PLAY states in both directions in a translated session.

Out of scope: the handshake and the rest of LOGIN (`login.md`), and the frame format
(`compression.md`). The hops above 26.2 and a server of 26.1 with a client of 26.2 are also out of
scope.

---

## 1. General rules

### TR775-GEN-001: Packet ids

- **Observer:** the 26.1 client.
- **Behavior:** the down hop and the up hop find each packet by its name, as TR777-GEN-001
  states, with 26.2 and 26.1 in place of 26.4 and 26.3.
- **Changes of the tables:**
  - PLAY, serverbound: at `0x3e`, 26.2 has `minecraft:spectator_action`, and 26.1 has
    `minecraft:spectate_entity` (TR775-SB-001). No other id moves.
  - Each other state and direction: the tables are equal.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/packets.json`,
`assets/mcrs/protocol_translation/775/packets.json`). Kind: wire. Confidence: high.

### TR775-GEN-002: Ids of registry entries

- **Observer:** the 26.1 client.
- **Behavior:** each field with the numeric id of an entry of a static registry maps the id by a
  join by key, as TR777-GEN-002 states. A source-only key maps by section 3.
- **Behavior:** the entries of a synchronized registry keep their ids (TR775-CFG-002).
- **Set of registries:** the registries in this table differ between the compat tables, and a
  packet carries their numeric ids.

| Registry | Count, 26.1 to 26.2 | Source-only keys |
|----------|---------------------|------------------|
| `minecraft:block` (blocks and block states) | 1168 to 1196 | 28 (TR775-SUB-002) |
| `minecraft:item` | 1506 to 1537 | 31 (TR775-SUB-003) |
| `minecraft:entity_type` | 157 to 158 | `minecraft:sulfur_cube` |
| `minecraft:data_component_type` | 110 to 111 | `minecraft:sulfur_cube_content` |
| `minecraft:sound_event` | 1902 to 1968 | 66 (TR775-SUB-005) |
| `minecraft:particle_type` | 117 to 125 | 8 (TR775-SUB-006) |
| `minecraft:attribute` | 35 to 40 | 5 (TR775-SUB-007) |
| `minecraft:block_entity_type` | 49 to 49 | `minecraft:potent_sulfur` (TR775-SUB-008) |
| `minecraft:game_event` | 60 to 61 | `minecraft:bounce` (TR775-CFG-006) |

- **Order:** in `minecraft:block` and `minecraft:item`, the keys of both versions do not have the
  same relative order. A join by key is thus necessary also for a key of both versions.
- **Target-only key:** `minecraft:bed` of `minecraft:block_entity_type` is in 26.1 only, at id 25.
  Thus each block entity type from id 25 has a different id in the two versions.
- **Same ids:** `minecraft:command_argument_type` has 57 entries in both versions. The key at
  id 16 is `minecraft:color` in 26.1 and `minecraft:team_color` in 26.2. The ids do not change
  (TR775-CMD-001).
- **Registries with no numeric id in a packet:** the ids of these registries also differ.
  `minecraft:block_type`, `minecraft:block_predicate_type`, `minecraft:entity_sub_predicate_type`,
  `minecraft:test_environment_definition_type`, `minecraft:worldgen/density_function_type`,
  `minecraft:worldgen/feature` and `minecraft:worldgen/structure_processor`.
- **Postcondition:** the down hop never sends an id that 26.1 does not have.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/775/registries.json`) for the key sets, the counts and the
order, `black_box_confirmed` (server capture, component encode) for the fields with a numeric id,
`design` for the map. Kind: wire. Confidence: high.

### TR775-GEN-003: Input of the hop and a rule for each packet

- **Observer:** a user of the library.
- **Behavior:** each packet of the source version has a rule, as TR777-GEN-003 states, with 26.2
  and 26.1 in place of 26.4 and 26.3. An untranslatable value closes the session as an internal
  close (`login.md`, LOGIN-OTH-005).
- **Results of the hops above:** a hop above this hop gives a packet in the 26.2 form, or no packet.
  An emulation and a counted degradation of that hop are thus no special case. This hop translates
  such a packet as each other packet.
- **Claims:** a never-matching claim from a lower hop stays a never-matching claim
  (`translation-claims.md`, TRC-CLM-003). This hop counts only its own changes, by the counters of
  `translation-777.md`, TR777-GEN-004.
- **Complete tables:** in each registry of TR775-GEN-002, each source-only key has a substitute or
  a rule of section 3.

Provenance: `design`. Reason: each hop sees only the forms of its two versions, so a chain of hops
is a chain of independent maps. Kind: semantic. Confidence: medium.

### TR775-GEN-004: Limits of the output

- **Observer:** the 26.1 client and a user of the library.
- **Count of packets:** one 26.2 packet gives a bounded count of 26.1 packets:

| Rule | 26.1 packets for one 26.2 packet |
|------|----------------------------------|
| TR775-CHK-002, `block_update` of a bed state | two |
| TR775-CHK-002, `section_blocks_update` | `1 + n`, with `n` the count of its entries with a bed state |
| each other rule | at most one |

- **Size of a packet:** each 26.1 packet of the down hop obeys the frame limits of
  `compression.md`, FRAME-003. A 26.1 packet that does not fit is an untranslatable value
  (TR775-GEN-003). An example is a chunk packet near the limit that gets bed entries.
- **Depth:** the down hop reads a nested value to a depth of at most 512. This applies to NBT
  (`nbt-quota.md`), to a nested slot display and to a nested text. A deeper value is an
  untranslatable value.
- **Up hop:** one 26.1 packet gives at most one 26.2 packet.

Provenance: `design`. Reason: a bound on each hop keeps the cost of a chain known for each input
packet. Kind: semantic. Confidence: medium.

### TR775-GEN-005: Signed chat

- **Observer:** the 26.1 client, the 26.2 server and a player.
- **Behavior:** as TR776-GEN-005. Each hop sends each signed packet on with the same bytes in each
  signed part. It never drops a signed packet.
- **Same form:** the chat packets and the chat session packets have the same layout in both
  versions. A chat type by registry id keeps its id, because TR775-CFG-002 keeps each entry of a
  synchronized registry.
- **Hover:** TR775-SUB-015 can change the unsigned content, the names and the styles of an inline
  chat type. These parts are outside the signature.

Provenance: `design`. Reason: the reason of TR776-GEN-005 applies. A changed byte of a signed part
fails the check of the signature, so no change of the hop can make a message valid that its
sender did not sign. Kind: semantic. Confidence: medium.

### TR775-GEN-006: Releases of the target version

- **Observer:** a user of the library.
- **Behavior:** the hop has one form for the releases 26.1, 26.1.1 and 26.1.2. The packet tables,
  the registries, the block states and the item defaults of the three releases are equal.
- **Difference:** the version of the core pack is the name of the release of the client, for
  example `26.1.1` (TR775-CFG-001). The hop needs no value of the release. In a translated session,
  the answer of the client does not name the release (TR775-SB-006).
- **Data packs:** the data packs of the three releases differ only in some structure files. These
  files never go to the client.
- **Experiment, release reports:** the reports `blocks.json`, `commands.json`, `packets.json`,
  `registries.json` and the item components of the three server jars are the same bytes. Each jar
  gives the protocol version 775. The data version is 4786 in 26.1, 4788 in 26.1.1 and 4790 in
  26.1.2. No packet carries the data version. In the jars, only files of `structure/` differ in
  the data pack.
- **Experiment, client capture:** the 26.1.2 client answers `select_known_packs` with the core
  pack of version `26.1.2`.

Provenance: `black_box_confirmed` (release reports, client capture). Kind: wire. Confidence: high.

---

## A. LOGIN

### TR775-LOG-001: Login finished

- **Observer:** the 26.1 client.
- **Behavior:** the 26.1 `login_finished` has the profile only. The 26.2 `login_finished` has the
  profile and then the session id, a UUID. `login.md`, LOGIN-VER-004, states the layout for each
  protocol version. The server writes the 26.3 form. This hop removes the session id, so the
  26.1 client receives the profile only.
- **Other LOGIN packets:** the LOGIN packets of 26.1 and 26.2 have the same names, ids and
  layouts (`login.md`, LOGIN-VER-004). This hop changes no other LOGIN packet.
- **Experiment, server capture:** `login_finished` has 21 bytes in 26.1.2 and 37 bytes in 26.2.
  The 26.2 body is the 26.1.2 body and then 16 bytes.

Provenance: `black_box_confirmed` (server capture) for the layout, `design` for the removal.
Reason: the 26.2 server makes a new session id for each run, and the 26.1 client has no field for
it. Kind: wire. Confidence: high.

---

## 2. Configuration

### TR775-CFG-001: Known packs

- **Observer:** the 26.1 client.
- **Behavior:** as TR777-CFG-001, with 26.2 and 26.1 in place of 26.4 and 26.3. The version of
  the core pack is the name of the release. Protocol 775 has the releases `26.1`, `26.1.1` and
  `26.1.2`, so the offer has three core packs.
- **Experiment, client capture:** the server of each release offers the core pack with the name
  of its release. The client of that release answers with the same pack.

Provenance: `source_suggested_black_box_confirmed` (client capture) for the pack version, `design`
for the rest. Kind: wire. Confidence: high.

### TR775-CFG-002: Synchronized registries

- **Observer:** the 26.1 client.
- **Behavior:** 26.2 adds the synchronized registry `minecraft:sulfur_cube_archetype` after
  `minecraft:painting_variant`. 26.1 has no such registry. The down hop sends no registry data
  packet for it. Its bodies thus never reach the 26.1 client. The registry adds 1 to `pruned`
  (`translation-777.md`, TR777-GEN-004).
- **Behavior:** each other synchronized registry of 26.2 has a registry data packet with the same
  entries in the same order. The order of these registries is the same in both versions.
- **New keys:** a new key of 26.2 stays in its registry with its body. These keys are
  `minecraft:sulfur_caves` (biome), `minecraft:sulfur_cube_hot` (damage type) and
  `minecraft:bounce` (jukebox song). Thus the ids of the entries after them are the 26.2 ids, in
  each packet and in each tag.
- **Experiment, server capture:** 26.1.2 sends 28 registry data packets, and 26.2 sends 29. The
  bodies of the keys of both versions are equal, with these exceptions:
  - 11 enchantments have an entity predicate (TR775-CFG-005);
  - two dimension types and one biome have the same attributes in a different order;
  - the timeline `minecraft:day` has other colours of fog. This is a change of the data.
- **Experiment, body decode:** the 26.1.2 golden decodes each 26.2 body of a key of both versions
  with no change. It rejects the body of `minecraft:sulfur_caves` and of `minecraft:bounce` for an
  unknown sound, and each body of `minecraft:sulfur_cube_archetype` for an unknown registry. It
  decodes each body after TR775-CFG-004.

Provenance: `black_box_confirmed` (server capture, body decode) for the order, the set and the
bodies, `design` for the new keys. Reason: the same entries keep the ids of each synchronized
registry, so an id in a PLAY packet does not change. Kind: wire. Confidence: high.

### TR775-CFG-003: What the 26.1 client accepts in a synchronized registry

- **Observer:** the 26.1 client.
- **Behavior:** as TR777-CFG-003, with 26.1 in place of 26.3. A body that does not decode stops
  the configuration. A reference by key to a static registry must name a key of 26.1.
- **Unknown field:** the 26.1 client ignores an unknown field of a body. The field is lost.
- **Non-empty registries:** the same registries as in TR777-CFG-003 must have one entry or more.
- **Experiment, body decode:** without the rewrite of TR775-CFG-005, the golden decodes each
  enchantment of 26.2. The body that 26.1.2 encodes again has an empty predicate `{}` in place of
  each entity predicate.

Provenance: `source_suggested_black_box_confirmed` (body decode). Kind: client agreement.
Confidence: high.

### TR775-CFG-004: Changes of a body

- **Observer:** the 26.1 client.
- **Behavior:** the down hop changes each body by these rules, in each synchronized registry.
  1. **Source-only sound:** a sound key of TR775-SUB-005 maps to its substitute. Another
     source-only sound key becomes the direct form of a sound event, as TR777-CFG-004, rule 2,
     states. Examples: the background music of `minecraft:sulfur_caves` becomes
     `minecraft:music.overworld.dripstone_caves`. The sound of the song `minecraft:bounce` becomes
     the direct form of `minecraft:music_disc.bounce`.
  2. **Infiniburn:** in 26.2, the field `infiniburn` of a dimension type is a block list. It is a
     tag, an id or a list of ids. In 26.1, the field is a tag only. A tag stays. An id or a list
     becomes the tag `#minecraft:infiniburn_overworld`.
  3. **Difficulty environment:** 26.2 adds the test environment type `minecraft:difficulty`. Each
     such definition, at each depth, becomes `{"type": "minecraft:all_of", "definitions": []}`.
     This definition has no effect.
  4. **Entity predicate:** each entity predicate changes by TR775-CFG-005.
  5. **Death message:** the body of `minecraft:sulfur_cube_hot` keeps its message id
     `sulfurCubeHot`.
  6. **Source-only key of a static registry:** each other reference by key maps by TR775-CFG-007.
     An example is a particle of the ambient particles of a biome.
- **Behavior:** the down hop keeps each other field.
- **Experiment, body decode:** the 26.1.2 golden rejects an infiniburn list ("Not a string"), an
  infiniburn id ("Not a tag id") and a difficulty environment ("Unknown registry key"). It decodes
  each of them after the change. The vanilla data packs of both versions give a tag in each
  infiniburn.
- **Experiment, client jars:** the 26.1.2 client has no text for the death message
  `sulfurCubeHot`. The 26.2 client has it.

Provenance: `black_box_confirmed` (body decode, client jars) for the forms and the texts, `design`
for the changes. Reason: each change is the nearest 26.1 form that decodes. A tag of a dimension
type and a test environment are used by the server, not by the client. Kind: wire. Confidence:
high.

### TR775-CFG-005: Entity predicates in a body

- **Observer:** the 26.1 client.
- **26.2 form:** an entity predicate is a map. Each key names a part of the predicate, in the
  namespace `minecraft`. The 26.2 server writes the keys with the namespace, for example
  `minecraft:flags`.
- **26.1 form:** an entity predicate is a compound with fixed field names. The 26.1 client
  ignores an unknown field (TR775-CFG-003). Thus the 26.1 client decodes a 26.2 predicate with no
  change to a predicate that matches each entity.
- **Behavior:** the down hop rewrites each entity predicate in each body. It applies the rewrite
  at each depth: in the conditions of an enchantment, in a damage source predicate, and in the
  parts `vehicle`, `passenger` and `targeted_entity`.

| 26.2 key | 26.1 field |
|----------|------------|
| `minecraft:entity_type` | `type` |
| `minecraft:type_specific/<t>` | `type_specific`, with `type` = `minecraft:<t>` and the fields of the part |
| `minecraft:type_specific/cube_mob` | `type_specific`, with `type` = `minecraft:slime` and the field `size` |
| `minecraft:entity_tags` | none: the down hop removes the part |
| each other key `minecraft:<n>` | `<n>` |

- **Other keys:** these are `location`, `stepping_on`, `movement_affected_by`, `distance`,
  `movement`, `effects`, `nbt`, `flags`, `equipment`, `periodic_tick`, `vehicle`, `passenger`,
  `targeted_entity`, `team`, `slots`, `components` and `predicates`. The value of each part has
  the same form in both versions.
- **Values of `<t>`:** `lightning`, `fishing_hook`, `player`, `raider` and `sheep`.
- **One type-specific part:** 26.1 allows one `type_specific` field. A 26.2 predicate can have
  more than one type-specific part. Then the down hop keeps the first part in the id order of
  `minecraft:entity_sub_predicate_type`.
- **Scoreboard tags:** `minecraft:entity_tags` tests the scoreboard tags of the entity. 26.1 has
  no such test.
- **Coverage:** the table covers each of the 25 keys of `minecraft:entity_sub_predicate_type` in
  26.2.
- **Result:** a predicate with `minecraft:entity_tags` matches more entities in 26.1.
- **Experiment, body decode:** after the rewrite, 26.1.2 encodes each predicate again with its
  parts: `type`, `type_specific` with `minecraft:slime` and `size`, `type_specific` with
  `minecraft:player` for a predicate with a player part and a sheep part, and `vehicle` with
  `flags` and `type`. Each rewritten body of 26.2 is equal to the 26.1.2 body of the same key, with
  the tag types, except the timeline `minecraft:day` (TR775-CFG-002).

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`, body
decode) for the key set and the forms, `design` for the rewrite. Reason: the field names of 26.1
are the paths of the 26.2 keys, except the entity type and the type-specific parts. Kind: wire.
Confidence: high.

### TR775-CFG-006: Tags

- **Observer:** the 26.1 client.
- **Behavior:** as TR777-CFG-005, with 26.2 and 26.1 in place of 26.4 and 26.3, and with these
  changes.
- **Removed registry:** the update tags packet of the down hop has no tags of
  `minecraft:sulfur_cube_archetype`. This adds 1 to `pruned` (`translation-777.md`, TR777-GEN-004).
- **Entries:** the down hop removes each entry with a source-only key. The ids of the other
  entries map by a join by key. This applies also to `minecraft:game_event`: the down hop removes
  `minecraft:bounce` from `minecraft:vibrations` and from `minecraft:warden_can_listen`. Each
  removed entry adds 1 to `pruned`.
- **Synchronized registries:** an entry of a tag of a synchronized registry keeps its id
  (TR775-CFG-002).
- **New tags:** a tag that only 26.2 has keeps its name, for example `minecraft:speleothems` and
  the tags `minecraft:sulfur_cube_archetype/<a>` of items. The 26.1 client uses no such tag.
- **Renamed tag:** the block tag `minecraft:concrete_powder` of 26.1 has the name
  `minecraft:concrete_powders` in 26.2. The down hop keeps the 26.2 tag, and it adds the tag
  `minecraft:concrete_powder` with the same entries.
- **Tags from the previous hop:** the 26.1 client also reads `minecraft:convertable_to_mud` of blocks
  and `minecraft:brewing_fuel` of items. The 26.2 packet has them (`translation-776.md`,
  TR776-CFG-005), and they keep their names.
- **Experiment, server capture:** 26.1.2 has one tag that 26.2 does not have:
  `minecraft:concrete_powder` of blocks. 26.2 has 37 tags that 26.1.2 does not have. For the tags
  of both versions in `minecraft:block`, `minecraft:item`, `minecraft:entity_type` and
  `minecraft:fluid`, the keys are equal after the removal of the source-only keys. In
  `minecraft:game_event`, only `minecraft:bounce` differs.

Provenance: `black_box_confirmed` (server capture) for the tags, `design` for the contents and the
added tag. Reason: the 26.1 client predicts with the tags of its blocks, so a substitute must not
change them. With the added tag and the tags of the previous hop, the 26.1 client has each tag of
26.1.2 that it reads.
Kind: wire. Confidence: high.

### TR775-CFG-007: References by key in NBT

- **Observer:** the 26.1 client.
- **Scope:** each body of TR775-CFG-004, each NBT value of TR775-CHK-002 and each NBT compound of
  TR775-SUB-014. These values name an entry by a String key, not by a numeric id. The down hop
  finds a reference by its value, as TR777-CFG-006 states.
- **Shapes first:** as TR777-CFG-006, item "Shapes first". The values of `translation-nbt.md`,
  TRN-NBT-002, never change.
- **Mapped set:** the source-only keys of `minecraft:block`, `minecraft:item`,
  `minecraft:entity_type`, `minecraft:sound_event` and `minecraft:particle_type`.
- **Behavior:** a String value that is a key of the mapped set maps to its substitute (section 3).
  This applies to a String in a compound and to a String element of a list.
- **Same substitute:** a key in more than one registry of the mapped set has the same substitute
  in each. Examples: `minecraft:sulfur` is a block and an item, and both map to
  `minecraft:dripstone_block`. `minecraft:polished_cinnabar_wall` is a block and an item, and both
  map to `minecraft:granite_wall`.
- **Block entity type:** `minecraft:potent_sulfur` is also a key of `minecraft:block_entity_type`.
  In the NBT of a block entity, the field `id` names a block entity type. When its value is
  `minecraft:potent_sulfur`, the down hop removes the block entity. In an item stack, it removes
  the component `minecraft:block_entity_data`. Each removal adds 1 to `degraded` (`translation-777.md`, TR777-GEN-004).
- **Not mapped:** the down hop never maps by value a key of a registry out of the mapped set.
- **Sound with no substitute:** the String becomes the direct form of TR775-CFG-004, item 1. In a
  list, the down hop then writes each element of that list in the direct form.
- **Key of a compound:** in a compound `components` of an item stack, the key
  `minecraft:sulfur_cube_content`, also with the prefix `!`, is removed with its value. The
  removal of the key without the prefix adds 1 to `degraded`. The removal of the key with the
  prefix adds nothing, for the reason of TR775-SUB-009, item "Removed type".
- **Key of a predicate:** an item predicate has a compound `components` and a compound
  `predicates`. In each, the key `minecraft:sulfur_cube_content` is removed with its value. Each
  removal adds 1 to `degraded`, as TR775-SUB-009, item "Entries of a test", states.
- **Modifiers in NBT:** in the same compound, the value of `minecraft:attribute_modifiers` is a
  list of modifiers. The down hop removes each modifier with a field `type` that names an
  attribute of TR775-SUB-007. Each removed modifier adds 1 to `degraded`.
- **Block state:** the NBT form of a block state is the same in both versions: a compound with a
  String `Name` and an optional compound `Properties`. In each such compound, `Name` maps by
  TR775-SUB-002, and the down hop removes each property that the 26.1 block does not have.
- **Experiment, server capture:** each version writes the state of a falling block in a spawner as
  `Name` and `Properties`, with the same values.
- **Postcondition:** no reference by key to a key of the mapped set reaches the 26.1 client. The
  value of `sound_id` in a direct form is not a reference by key, and it can keep a 26.2 key.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/775/registries.json`) for the keys and the shared keys,
`black_box_confirmed` (server capture) for the block state form, `design` for the map. Reason: the
26.1 client decodes a key of a static registry in a body or in a block entity, and a source-only
key stops the decode. Kind: wire. Confidence: high.

---

## 3. Substitutes and changed values

### TR775-SUB-001: Block states

- **Observer:** the 26.1 client and a player.
- **Behavior:** as TR777-SUB-001, with 26.2 and 26.1 in place of 26.4 and 26.3. The requirements
  and the preferences of a substitute block are the same.
- **Properties:** the blocks with a key of both versions have the same properties and values.
  A source-only block maps by TR775-SUB-002.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/blocks.json`,
`assets/mcrs/protocol_translation/775/blocks.json`) for the properties, `design` for the map.
Reason: the client predicts collisions, friction and break time. Kind: semantic. Confidence: high.

### TR775-SUB-002: Override list of blocks

- **Observer:** the 26.1 client and a player.
- **Behavior:** each 26.2 block in the first column maps to the 26.1 block in the second column.

| 26.2 block | Substitute in 26.1 | Properties |
|------------|--------------------|------------|
| `minecraft:sulfur` | `minecraft:dripstone_block` | none |
| `minecraft:potent_sulfur` | `minecraft:dripstone_block` | the down hop drops `potent_sulfur_state` |
| `minecraft:sulfur_slab` | `minecraft:tuff_slab` | all stay |
| `minecraft:sulfur_stairs` | `minecraft:tuff_stairs` | all stay |
| `minecraft:sulfur_wall` | `minecraft:tuff_wall` | all stay |
| `minecraft:polished_sulfur` | `minecraft:polished_tuff` | none |
| `minecraft:polished_sulfur_slab` | `minecraft:polished_tuff_slab` | all stay |
| `minecraft:polished_sulfur_stairs` | `minecraft:polished_tuff_stairs` | all stay |
| `minecraft:polished_sulfur_wall` | `minecraft:polished_tuff_wall` | all stay |
| `minecraft:sulfur_bricks` | `minecraft:tuff_bricks` | none |
| `minecraft:sulfur_brick_slab` | `minecraft:tuff_brick_slab` | all stay |
| `minecraft:sulfur_brick_stairs` | `minecraft:tuff_brick_stairs` | all stay |
| `minecraft:sulfur_brick_wall` | `minecraft:tuff_brick_wall` | all stay |
| `minecraft:chiseled_sulfur` | `minecraft:chiseled_tuff` | none |
| `minecraft:cinnabar` | `minecraft:granite` | none |
| `minecraft:cinnabar_slab` | `minecraft:granite_slab` | all stay |
| `minecraft:cinnabar_stairs` | `minecraft:granite_stairs` | all stay |
| `minecraft:cinnabar_wall` | `minecraft:granite_wall` | all stay |
| `minecraft:polished_cinnabar` | `minecraft:polished_granite` | none |
| `minecraft:polished_cinnabar_slab` | `minecraft:polished_granite_slab` | all stay |
| `minecraft:polished_cinnabar_stairs` | `minecraft:polished_granite_stairs` | all stay |
| `minecraft:polished_cinnabar_wall` | `minecraft:granite_wall` | all stay |
| `minecraft:cinnabar_bricks` | `minecraft:mud_bricks` | none |
| `minecraft:cinnabar_brick_slab` | `minecraft:mud_brick_slab` | all stay |
| `minecraft:cinnabar_brick_stairs` | `minecraft:mud_brick_stairs` | all stay |
| `minecraft:cinnabar_brick_wall` | `minecraft:mud_brick_wall` | all stay |
| `minecraft:chiseled_cinnabar` | `minecraft:polished_granite` | none |
| `minecraft:sulfur_spike` | `minecraft:pointed_dripstone` | all stay |

- **Kept values:** each value of a kept property is also a value of that property in the
  substitute.
- **Block entity:** `minecraft:potent_sulfur` has a block entity in 26.2. Its substitute has none
  (TR775-SUB-008).
- **Requirements:** each pair of the table meets the requirements and the first two preferences of
  TR777-SUB-001. The source and the substitute have the same collision shape, friction, speed
  factor, jump factor, destroy time, mineable tags and flag "needs the correct tool for drops".
- **Experiment, block facts:** for 52 states of the table, the two releases give the destroy time
  1.5, the same flag "needs the correct tool for drops", the friction 0.6, the speed factor 1, the
  jump factor 1 and the same collision boxes. The states include each thickness of a sulfur spike
  that points up, and two that point down. The flag is `false` for each spike state and `true`
  for each other state.
- **Experiment, server capture:** each source block and its substitute are in the same mineable
  tags and tool tags of the update tags packet.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/blocks.json`,
`assets/mcrs/protocol_translation/775/blocks.json`, block facts, server capture) for the keys, the
properties, the values and the facts, `design` for the choices. Reason: the tuff family and the granite family have the structure of the
two new families. The dripstone blocks have the look of sulfur. Kind: semantic. Confidence: medium.

### TR775-SUB-003: Items

- **Observer:** the 26.1 client and a player.
- **Behavior:** an item with a key of 26.1 keeps its key.
- **Block items:** the item of a block of TR775-SUB-002 maps to the item of the substitute block.
  Thus `minecraft:sulfur` and `minecraft:potent_sulfur` both map to
  `minecraft:dripstone_block`.
- **Other items:**

| 26.2 item | Substitute in 26.1 |
|-----------|--------------------|
| `minecraft:sulfur_cube_bucket` | `minecraft:tadpole_bucket` |
| `minecraft:sulfur_cube_spawn_egg` | `minecraft:slime_spawn_egg` |
| `minecraft:music_disc_bounce` | `minecraft:music_disc_13` |

- **Components:** as TR777-SUB-003. The client takes the default components from the substitute
  item. The patch maps by TR775-SUB-009 and TR775-SUB-013.
- **Cooldown group:** the group of `cooldown` and of a stack maps by `translation-nbt.md`,
  TRN-NBT-006.
- **Count:** the substitutes cover each of the 31 source-only items.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/776/item_defaults.json`,
`assets/mcrs/protocol_translation/775/item_defaults.json`) for the keys and the defaults, `design`
for the substitutes. Reason: the bucket of a tadpole has the maximum stack size 1 and the same
default components as the 26.2 bucket of a sulfur cube. A bucket of a tadpole places water, so the
26.1 client can show water until the server corrects the block. Kind: semantic. Confidence:
medium.

### TR775-SUB-004: Entity types

| 26.2 entity type | Substitute in 26.1 |
|------------------|--------------------|
| `minecraft:sulfur_cube` | `minecraft:slime` |

- **Observer:** the 26.1 client and a player.
- **Behavior:** each other entity type keeps its key. The entity data of the substitute follows
  TR775-ENT-002.
- **Size:** the hitbox of a cube mob is a cube. Its width is its base width times the value of
  `size`. The base width of a sulfur cube is 0.49, and that of a slime is 0.52. The value of `size`
  does not change. Thus the 26.1 client sees a box that is about 6 % wider.
- **Baby:** a baby sulfur cube has the hitbox of an adult sulfur cube of the same size. The flag
  "baby" is lost (TR775-ENT-002).
- **Experiment, sulfur:** the console measures each cube mob of size 2 with volume selectors at
  steps of 0.02. A slime is 1.04 wide and high in 26.1.2 and in 26.2. An adult sulfur cube and a
  baby sulfur cube are 0.98 wide and high in 26.2.

Provenance: `black_box_confirmed` (sulfur) for the sizes, `design` for the substitute. Reason: the
slime has the layout of the 26.2 cube mobs after TR775-ENT-002, and a near hitbox. Kind: semantic.
Confidence: high.

### TR775-SUB-005: Sound events

- **Observer:** a player.
- **Behavior:** a sound event key of 26.1 keeps its key.
- **Override list:** a source-only sound key in the first column maps to the key of the second
  column. `<e>` is the last part of the key, and it is the same in both columns.

| 26.2 sound | Substitute in 26.1 | Values of `<e>` |
|------------|--------------------|-----------------|
| `item.bucket.empty_sulfur_cube` | `item.bucket.empty_tadpole` | |
| `item.bucket.fill_sulfur_cube` | `item.bucket.fill_tadpole` | |
| `music.overworld.sulfur_caves` | `music.overworld.dripstone_caves` | |
| `block.sulfur_spike.<e>` | `block.pointed_dripstone.<e>` | `break`, `fall`, `hit`, `land`, `place`, `step` |
| `block.sulfur.<e>`, `block.potent_sulfur.<e>` | `block.dripstone_block.<e>` | `break`, `fall`, `hit`, `place`, `step` |
| `block.cinnabar.<e>` | `block.stone.<e>` | `break`, `fall`, `hit`, `place`, `step` |
| `block.potent_sulfur.<e>` | `block.bubble_column.upwards_ambient` | `geyser_eruption`, `geyser_eruption_active`, `geyser_continuous_eruption`, `geyser_continuous_eruption_active` |
| `entity.sulfur_cube.<e>` | `entity.slime.<e>` | `death`, `hurt`, `jump`, `squish` |
| `entity.small_sulfur_cube.<e>` | `entity.slime.<e>_small` | `death`, `hurt`, `jump`, `squish` |
| `entity.small_sulfur_cube.eat` | `entity.generic.eat` | |
| `entity.sulfur_cube.absorb`, `entity.sulfur_cube.eject` | `entity.slime.squish` | |
| `entity.sulfur_cube.bounce` | `entity.slime.jump` | |

- **Namespace:** each key of the table is in the namespace `minecraft`.
- **Other source-only sounds:** a sound packet carries the direct form of the sound event, with the
  26.2 key, as TR777-SUB-005 states. The 26.1 client then plays nothing, unless a resource pack
  has that sound. These sounds are `music_disc.bounce`, `block.potent_sulfur.noxious_gas`, and
  the 24 sounds `entity.sulfur_cube.<a>.hit` and `entity.sulfur_cube.<a>.push`.
- **Values of `<a>`:** `regular`, `bouncy`, `slow_bouncy`, `slow_flat`, `fast_flat`, `light`,
  `fast_sliding`, `slow_sliding`, `sticky`, `high_resistance`, `explosive` and `hot`.
- **Count:** the table maps 40 keys. With the 26 keys of the direct form, this is each of the 66
  source-only keys.
- **Experiment, sulfur:** the 26.2 server sends `sound` with
  `minecraft:block.potent_sulfur.geyser_continuous_eruption` when a geyser starts to erupt, and
  `minecraft:entity.sulfur_cube.death` when a sulfur cube dies.
- **Experiment, client jars:** the `sounds.json` of the asset index of 26.1.2 has 1902 sound
  events, and none of the 66 source-only keys.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/775/registries.json`, sulfur, client jars) for the keys and the
packets, `design` for the table. Reason: each substitute is a sound of the substitute block or
entity. Kind: semantic. Confidence: medium.

### TR775-SUB-006: Particles

- **Observer:** a player.
- **Behavior:** a particle type of 26.1 keeps its key. The options of a particle map each block
  state, item stack and other id by section 3.
- **Source-only types:**

| 26.2 particle | Options in 26.2 | Substitute in 26.1 |
|---------------|-----------------|--------------------|
| `minecraft:sulfur_bubbles` | none | `minecraft:bubble` |
| `minecraft:noxious_gas` | none | `minecraft:smoke` |
| `minecraft:noxious_gas_cloud` | none | `minecraft:large_smoke` |
| `minecraft:geyser` | water blocks: Int | `minecraft:splash` |
| `minecraft:geyser_plume` | water blocks: Int | `minecraft:cloud` |
| `minecraft:geyser_base` | water blocks: Int; burst impulse base: Float | `minecraft:splash` |
| `minecraft:geyser_poof` | water blocks: Int; burst impulse base: Float | `minecraft:poof` |
| `minecraft:sulfur_cube_goo` | none | `minecraft:item_slime` |

- **Options:** each substitute has no option in 26.1. The down hop removes the options of the
  26.2 particle. Int and Float are 4 bytes each, big-endian.
- **Particle on the wire:** a particle is the VarInt id of its type in `minecraft:particle_type`,
  and then the options of that type. The options of a type of both versions have the same form in
  both versions:

| Particle types | Options, in order |
|----------------|-------------------|
| `block`, `block_marker`, `falling_dust`, `dust_pillar`, `block_crumble` | a block state id, a VarInt |
| `dust` | the colour, an Int; the scale, a Float |
| `dust_color_transition` | the first colour, an Int; the last colour, an Int; the scale, a Float |
| `effect`, `instant_effect` | the colour, an Int; the power, a Float |
| `entity_effect`, `tinted_leaves`, `flash` | the colour, an Int |
| `dragon_breath` | the power, a Float |
| `sculk_charge` | the roll, a Float |
| `shriek` | the delay, a VarInt |
| `vibration` | a position source; the travel time in ticks, a VarInt |
| `trail` | the target, three Doubles x, y and z; the colour, an Int; the duration, a VarInt |
| `item` | an item stack: the item id, a VarInt; the count, a VarInt; the component patch |
| each other type of 26.1 | none |

- **Namespace:** each type of the table is in the namespace `minecraft`.
- **Position source:** the VarInt id of a type in `minecraft:position_source_type`, and then its
  fields. The id 0 is `minecraft:block`, with the packed block position, a Long. The id 1 is
  `minecraft:entity`, with the entity id, a VarInt, and the offset in y, a Float. The registry is
  the same in both versions.
- **Item stack of a particle:** the item id maps by TR775-SUB-003. The patch maps by TR775-SUB-009
  and TR775-SUB-013, as for each item stack.
- **Head of `level_particles`:** the particle comes after a head of 46 bytes, in both versions:
  two flags, a Boolean each; the position, three Doubles; the spread, three Floats; the maximum
  speed, a Float; the count, an Int. The down hop keeps the two flags. The particle is the last
  field of the packet.
- **Experiment, particles:** in `level_particles`, the particle id is the last field before the
  options. `minecraft:geyser` with the water blocks 3 gives the Int `00000003`.
  `minecraft:geyser_base` with 7 and 1.5 gives `00000007` and then `3fc00000`. The three types
  with no option end the packet at the id.
- **Experiment, wire forms:** each release sends `level_particles` with a body of the same length
  for each particle. The options have the same bytes in both releases, except the ids of the
  block state, the item and the particle type. Examples:
  - `dust` with the colour 16744512 and the scale 2 gives `00ff8040` and then `40000000`.
  - `vibration` to the block at 1 102 3 gives `00`, `0000004000003066` and the time `09`.
  - `vibration` to an allay gives `01`, the entity id, `3eb851ec` and the time `03`.
  - `trail` gives three Doubles, then `00333333` and `0b`.
  - `item` with two diamonds and a maximum stack size of 5 gives the item id, `02` and then the
    patch `01 00 01 05`.
  - The head has 46 bytes, and the particle id follows it.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
particles) for the keys and the new options, `source_suggested_black_box_confirmed` (wire forms)
for the option layouts and the head, `design` for the substitutes. Reason: each substitute is the
26.1 particle nearest to the look of the 26.2 particle. A capture does not show the type of a
small value, so the reference gives the types. Kind: wire. Confidence: high.

### TR775-SUB-007: Attributes

- **Observer:** the 26.1 client and a player.
- **Behavior:** an attribute of 26.1 keeps its key, and its id maps by a join by key.
- **Source-only attributes:** `minecraft:air_drag_modifier`, `minecraft:below_name_distance`,
  `minecraft:bounciness`, `minecraft:friction_modifier` and `minecraft:name_tag_distance` have no
  substitute.
  - In `update_attributes`, the down hop removes the entry of each such attribute. Each removed
    entry adds 1 to `degraded` (`translation-777.md`, TR777-GEN-004). The down hop does not send a packet with no entry
    that stays. Such a packet adds 1 to `dropped` only.
  - In the component `minecraft:attribute_modifiers`, the down hop removes each modifier of such
    an attribute. Each removed modifier adds 1 to `degraded` (TR775-SUB-009).
  - In a body of `minecraft:enchantment`, the down hop removes each effect that names such an
    attribute. In a list of effects, only that element goes away. Each removed effect adds 1 to
    `degraded`.
- **Experiment, sulfur:** when the console sets the base of `minecraft:bounciness` or of
  `minecraft:friction_modifier` of the bot, the 26.2 server sends `update_attributes` with one
  entry for the bot.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/775/registries.json`, sulfur) for the keys and the packet,
`design` for the removal. Reason: no 26.1 attribute has the meaning of these attributes. The 26.2
client moves the player with them, so a 26.1 player with a changed value can get a correction of
its position. Kind: wire. Confidence: high.

### TR775-SUB-008: Block entity types

- **Observer:** the 26.1 client and a player.
- **Behavior:** a block entity type of 26.1 keeps its key, and its id maps by a join by key.
- **`minecraft:potent_sulfur`:** this type has no substitute. The down hop removes each entry of
  this type from the chunk data (TR775-CHK-002). The down hop does not send a `block_entity_data`
  packet of this type (TR775-PLAY-005).
- **Packets of a geyser:** the 26.2 server sends `block_event` and `sound` when a geyser of potent
  sulfur starts to erupt (TR775-PLAY-005, TR775-SUB-005). It sends `set_entity_motion` for each
  entity that the geyser launches, except a player.
- **`minecraft:bed`:** 26.2 has no such type. The down hop adds a bed block entity for each bed
  state (TR775-CHK-002).
- **Experiment, sulfur:** the console places potent sulfur over lava, with water above it. The
  26.2 server sends `sound` with the continuous eruption and `block_event` with the values 0 and 0
  for `minecraft:potent_sulfur`. An armor stand above the geyser gets `set_entity_motion` in each
  tick. The bot stands on the geyser for 4 seconds and gets no `set_entity_motion`.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/775/registries.json`, sulfur) for the keys and the packets,
`design` for the removal. Reason: the substitute block of potent sulfur has no block entity. The
26.2 client makes the gas, the plume and the launch of its own player from this block entity, and
the 26.1 client has no such block entity. Kind: wire. Confidence: high.

### TR775-SUB-009: Item components

- **Observer:** the 26.1 client.
- **Behavior:** the down hop changes the patch of each item stack.
  1. It removes `minecraft:sulfur_cube_content`, as an added value and as a removed type. 26.1
     has no such component.
  2. In `minecraft:attribute_modifiers`, it removes the modifiers of TR775-SUB-007.
  3. In `minecraft:block_entity_data`, a block entity type with no 26.1 key removes the component
     (TR775-CFG-007).
  4. Each id of a static registry in a component maps by section 3, at each depth. Examples: the
     item of a stack in a bundle or a container, the block of a block predicate, the entity type
     of entity data, a sound.
- **Behavior:** the ids of the components map by a join by key.
- **Behavior:** each other component has the same network form and the same hash in both
  versions.
- **Direct values:** in both versions, a direct trim material is a String asset name, a map of
  overrides and a text description. The map goes from the key of an equipment asset to a String. This is the material of
  `minecraft:trim` and of `minecraft:provides_trim_material`. In NBT, it has the keys `asset_name`,
  `override_armor_assets` and `description`. A direct instrument has no field
  `durability_damage` in either version.
- **Experiment, trim forms:** the stacks of `minecraft:provides_trim_material` and of
  `minecraft:instrument` have the same bytes in 26.1.2 and 26.2. Only the ids of the items and of
  the sound events differ. Both loaders reject a material with `palette_id` and no `asset_name`. Both
  loaders drop `durability_damage`.
- **Depth:** the rule applies to each item stack, also to a stack in a component of another
  stack (TR775-SUB-013).
- **Count:** the down hop adds 1 to `degraded` (`translation-777.md`, TR777-GEN-004) for each of these changes, at
  each depth:
  - each added value of `minecraft:sulfur_cube_content` that it removes;
  - each modifier that it removes from `minecraft:attribute_modifiers`;
  - each `minecraft:block_entity_data` that it removes (TR775-CFG-007).
- **Removed type:** the removal of the removed type `minecraft:sulfur_cube_content` adds to no
  counter (TR777-GEN-004, item "Same meaning"). No item of 26.2 has a default value of this type,
  so the removed type has no effect in 26.2. The 26.1 item has no such type, so the patch keeps its meaning.
- **Exact component list:** a list of entries, each with the VarInt id of a component type and a
  value in the form of an added value. A cost of a merchant offer (TR775-PLAY-008) and the exact
  components of a block predicate carry such a list.
  - The down hop maps each entry as an added value of a patch, by this rule.
  - It removes an entry of `minecraft:sulfur_cube_content`, and it writes the new count. Each
    removed entry adds 1 to `degraded`.
  - An entry of `minecraft:attribute_modifiers` loses the modifiers of item 2, with the same
    count.
  - The down hop adds no entry to the list for a default value of TR775-SUB-013.
  - A stack in the value of an entry is an item stack. It maps by this rule and by TR775-SUB-013,
    at each depth, as the same value in a patch. An example is a stack in the value of
    `minecraft:bundle_contents`.
- **Presence test:** the partial predicates of a block predicate are a list. An entry names a
  predicate type or a component type. An entry with a component type has an empty value, and it
  tests that the stack has the component. The down hop removes such an entry of
  `minecraft:sulfur_cube_content`, and it writes the new count.
- **Entries of a test:** these entries test the components of a stack:
  - an entry of an exact component list;
  - an entry of a presence test;
  - the type of a `minecraft:only_with_component` display (TR775-SUB-012);
  - a key of a compound `components` or `predicates` of an item predicate in NBT
    (TR775-CFG-007).

  The removal of such an entry adds 1 to `degraded`, also when the entry has no value. The
  removal makes the test true for more stacks. The exception of item "Removed type" applies only
  to a removed type of a patch.
- **Experiment, component encode:** 172 samples. Each sample of a type of both versions gives the
  same hash in both versions. The bytes differ only in the ids of static registries and of the
  synchronized registry of jukebox songs. 26.1.2 rejects `minecraft:sulfur_cube_content` as an
  unknown component type. A sample of `minecraft:charged_projectiles` gives the same bytes, apart
  from the item id.

Provenance: `black_box_confirmed` (component encode, trim forms,
`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/776/item_defaults.json`) for the types, the forms and the
defaults, `design` for the removals, the nested stacks of a list and the counts. Reason: 26.1
cannot decode a component type or an attribute that it does not have. Each removed value is
information that the 26.1 client does not get, so a user of the library can see it in the
counter `degraded`. A removed entry of a test changes the result of the test, and a removed type of a patch
does not. A value in a list and the same value in a patch get the same map, so two equal values
stay equal. Kind: wire. Confidence: high.

### TR775-SUB-010: Map decorations

- **Observer:** a player with a map.
- **Behavior:** the registry `minecraft:map_decoration_type` has the same keys in the same order
  in both versions. `map_item_data` and the component `minecraft:map_decorations` keep their
  bodies.
- **Experiment, trade and map:** `map_item_data` of a map with a mansion decoration and a banner
  decoration has the same bytes in both versions.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/775/registries.json`, trade and map). Kind: wire. Confidence:
high.

### TR775-SUB-011: Statistics

- **Observer:** a player on the statistics screen.
- **Layout:** `award_stats` has the layout of TR777-PLAY-010 in both versions.
- **Ids:** `minecraft:stat_type` and `minecraft:custom_stat` have the same keys in the same order in
  both versions.
- **Behavior:** a statistic of a block, an item or an entity type maps its key by section 3.
- **Sum:** two or more entries of `award_stats` can map to the same statistic. The down hop sends
  one entry with the sum of their values. Examples: `minecraft:sulfur` and
  `minecraft:potent_sulfur` map to `minecraft:dripstone_block`. `minecraft:chiseled_cinnabar` and
  `minecraft:polished_cinnabar` map to `minecraft:polished_granite`.
- **Experiment, trade and map:** `award_stats` has 9 entries in both versions. The custom entries
  have the same ids, and the item ids and block ids differ.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/775/registries.json`, trade and map) for the layout and the ids,
`design` for the sum. Reason: the 26.1 client keeps one value for each key. Kind: semantic.
Confidence: high.

### TR775-SUB-012: Slot displays

- **Observer:** the 26.1 client, in the recipe book.
- **Behavior:** each slot display has the same form in both versions. Its ids map by section 3.
  A tag display carries the tag name in both versions.
- **Display with a component:** `minecraft:only_with_component` is a slot display, and then the
  VarInt id of a data component type. The type id maps by a join by key in
  `minecraft:data_component_type`.
  - When the type is `minecraft:sulfur_cube_content`, the down hop writes the inner display in
    place of this display. This adds 1 to `degraded` (`translation-777.md`, TR777-GEN-004).
  - The inner display maps by this rule, at each depth.
  - The patch of an `item_stack` display maps by TR775-SUB-009 and TR775-SUB-013.
- **Packets:** the rule applies to each slot display in the recipe book packets and in the
  recipe packets.
- **Experiment, trade and map:** the console gives the bot each recipe. Each `recipe_book_add` of
  the same length in both versions differs only in the ids of items and of recipe displays. The
  tag displays have the same bytes, for example `minecraft:planks`.

Provenance: `black_box_confirmed` (trade and map) for the forms, `design` for the inner
display. Reason: the inner display is the nearest display that the 26.1 client can show, as
TR776-SUB-010 states. Kind: wire. Confidence: high.

### TR775-SUB-013: Default components of the item of a stack

- **Observer:** the 26.1 client and a player.
- **Behavior:** as TR776-SUB-011, with 26.2 and 26.1 in place of 26.3 and 26.2, and with the
  substitutes of TR775-SUB-003.
- **Result:** with the version reports of section 0.3, this is the only difference:

| 26.2 item | Change of the patch |
|-----------|---------------------|
| `minecraft:music_disc_bounce` | `minecraft:jukebox_playable` = `minecraft:bounce`. The 26.1 item has `minecraft:13`. |

- **Same defaults:** the bucket of a sulfur cube and the bucket of a tadpole have equal defaults.
  The default entity data of the spawn egg of a sulfur cube is equal to that of the slime after
  TR775-SUB-014.
- **Keys of both versions:** an item with a key of both versions keeps its patch. The default
  `minecraft:tool` of `minecraft:shears` names block tags in 26.2 and blocks in 26.1, and the
  blocks of the two values are equal.
- **Result for a player:** the disc plays the song `minecraft:bounce` in a jukebox. Its sound
  follows TR775-SUB-005.
- **Nested stacks:** the rule applies to each item stack in the network form, at each depth. A
  stack in a component of another stack gets the same change of its patch as a stack in a slot.
  In 26.2, these are all the components that hold nested stacks:
  - `minecraft:bundle_contents`, `minecraft:container` and `minecraft:charged_projectiles`: each
    stack of the list;
  - `minecraft:use_remainder`: its stack.
- **Removed holder:** `minecraft:sulfur_cube_content` also holds a stack. The down hop removes
  this component (TR775-SUB-009), so its stack gets no change.
- **Other stacks:** some examples of stacks that are not nested are the stack of a slot, the
  result of a merchant offer, an item stack value of entity data, the stack of an `item` particle
  (TR775-SUB-006) and the stack of an `item_stack` slot display. Each gets the rule.
- **No default values:** the rule does not apply to these values:
  - the entries of an exact component list, for example the cost of a merchant offer. A stack in
    the value of an entry gets the rule (TR775-SUB-009);
  - an item stack in NBT. Its compound `components` maps only by TR775-CFG-007. The item of a
    hover in a text is such a stack (TR775-SUB-015).
- **Example:** a disc of `minecraft:music_disc_bounce` in a bundle becomes a disc of
  `minecraft:music_disc_13` in the bundle, with `minecraft:jukebox_playable` =
  `minecraft:bounce` in its patch.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/item_defaults.json`,
`assets/mcrs/protocol_translation/775/item_defaults.json`, the two `registries.json`, server
capture) for the differences and the tags of shears, `design` for the patch and the nested
stacks. Reason: a nested stack becomes a stack of a slot when a player takes it out of its holder.
With the patch at each depth, the nested stack and the stack of the slot have the same components
in the 26.1 client. A cost is a test of the stacks of the player, not a stack, and the server
tests the cost again. A stack in an entry of a cost is a stack. The 26.1 client compares it with
the nested stack of the player after this rule. An NBT stack maps by key only, as TR775-CFG-007
states. Kind: semantic. Confidence: high.

### TR775-SUB-014: Entity data of an item stack

- **Observer:** the 26.1 client.
- **Behavior:** as TR776-SUB-012 for `minecraft:entity_data`,
  with these changes.
- **Entity type:** the id of the entity type maps by TR775-SUB-004. A sulfur cube becomes
  `minecraft:slime`.
- **NBT:** the compound maps by TR775-CFG-007. The block state fields keep their form, because the
  form is the same in both versions.
- **Experiment, component encode:** each sample of `older-release/cases-entity-data.json` with a
  key of both versions gives the same hash in both versions.

Provenance: `black_box_confirmed` (component encode) for the forms, `design` for the map. Kind:
wire. Confidence: high.

### TR775-SUB-015: Hover of a text

- **Observer:** the 26.1 client and a player.
- **Form:** the style of a text can have a compound `hover_event` with a String `action`. Both
  versions have these three forms:
  - `show_item`: a String `id`, which is a key of `minecraft:item`, an optional Int `count`, and
    an optional compound `components`. The compound has the NBT form of a patch.
  - `show_entity`: a String `id`, which is a key of `minecraft:entity_type`, an Int array `uuid`,
    and an optional text `name`.
  - `show_text`: a text `value`.
- **26.1 client:** it decodes each hover when it decodes the packet. These values stop the decode,
  and the client closes the session with a protocol error:
  - a source-only key in `id` of `show_item` or `show_entity`;
  - a component type in `components` that 26.1 does not have.
- **Behavior:** the down hop maps each hover by its field. It never maps a String of a text by its
  value.
  1. `id` of `show_item` maps by TR775-SUB-003.
  2. `components` of `show_item` maps as the compound `components` of an item stack in NBT
     (TR775-CFG-007 and `translation-nbt.md`, TRN-NBT-001). Thus the key
     `minecraft:sulfur_cube_content` is removed with its value.
  3. `id` of `show_entity` maps by TR775-SUB-004.
- **No substitute:** each source-only key of `minecraft:item` and `minecraft:entity_type` has a
  substitute (TR775-GEN-003, complete tables). Thus a source-only key never removes a hover. A
  component or a hover with no valid value goes away by `translation-nbt.md`, TRN-NBT-004.
- **Count:** each key that the down hop removes from `components` of `show_item` adds 1 to
  `degraded`, with the condition of `translation-777.md`, TR777-GEN-004, item "Same meaning":
  - A key with no prefix `!` always adds 1. The tooltip of the hover does not show its value.
  - A key with the prefix `!` adds 1 only when the item of the hover has a default of that type in
    the source version. `item_defaults.json` of the source version gives the defaults. With no
    default, the removal has no effect, and it adds nothing.
  - In this hop, no 26.2 item has a default value of `minecraft:sulfur_cube_content`. Thus only
    the key with no prefix adds 1, as TR775-CFG-007 states.
- **Text in a stack:** the rule and its count apply also to each text in a component of an item
  stack in the network form, at each depth (TR775-SUB-016, table "Components").
- **Other fields:** each other value of a text keeps its value. Examples are a literal text
  `minecraft:sulfur` and the key `item.minecraft.sulfur_cube_bucket` of a translation.
- **No default values:** a hover item is an item stack in NBT, so TR775-SUB-013 does not apply.
- **Depth:** the rule applies to each text in a text. These are the elements of `extra` and of
  `with`, `separator`, `fallback` of an object content, `value` of `show_text` and `name` of
  `show_entity`.
- **Dialog in a click event:** a click event with the action `show_dialog` holds a dialog. The
  dialog is a registry key or an inline dialog. The rule applies to each text and each item of an
  inline dialog, as TR775-SUB-016, item "Dialog", states.
- **Style:** a style with no text can also hold a hover. The rule maps the hover of each such
  style. TR775-SUB-016 names each style of this kind.
- **Chat:** `player_chat` and `disguised_chat` carry a bound chat type. It has a chat type, a
  sender name and an optional target name (TR775-SUB-016). The rule applies to these parts:
  1. the unsigned content of `player_chat` and the message of `disguised_chat`;
  2. the sender name and the target name;
  3. for an inline chat type, the style of the chat decoration and the style of the narration
     decoration.
- **Chat type:** a decoration has a translation key, a list of parameters and a style. It has no
  text. The key and the parameters keep their value. A chat type by registry id holds no style in
  the packet. Its body is in the registry data, and each style in it maps by this rule.
- **Signed parts:** the message of `player_chat` in the signed body is a String, not a text, and it
  keeps its bytes. Each part that this rule changes is outside the signature (TR775-GEN-005).
- **Where:** the rule applies to each text and each style of TR775-SUB-016. A text in an NBT value
  of TR775-CFG-007 maps by this rule also.
- **Result for a player:** the tooltip of the hover shows the substitute. The name of a new item or
  entity in the text is a translation that the 26.1 client does not have. Thus the client shows
  the key of the translation, for example `item.minecraft.sulfur_cube_bucket`.
- **Experiment, hover:** the 26.2 server writes the feedback of `give` and `summon` and a death
  message by a sulfur cube with these hovers:
  - `show_item` with `id` `minecraft:sulfur_cube_bucket` and no `count`;
  - `show_item` with `components` `{"minecraft:sulfur_cube_content": {id: "minecraft:stone"}}`;
  - `show_entity` with `id` `minecraft:sulfur_cube`, `uuid` and the `name` of the entity.
- **Experiment, hover injection:** the 26.1.2 client stays in the session after a hover with
  `minecraft:tadpole_bucket` or `minecraft:slime`. It closes the session on a hover with
  `minecraft:sulfur_cube_bucket`, `minecraft:sulfur_cube` or a component
  `minecraft:sulfur_cube_content`. Its report of the close names the unknown key.

Provenance: `black_box_confirmed` (hover, hover injection) for the forms and the close of the 26.1
client, `black_box_confirmed` (carrier injection) for the close on a style of a chat type,
`design` for the map by field, the count and the parts of a chat. Reason: a map by value
changes the text that a player reads. The field of a hover gives its registry. A removed value is
information that the client does not get. A removed type of an item with no default of that type
changes nothing. The client decodes each style of a chat type, so a style with a source-only key
closes the session as a text does. Kind: wire. Confidence: high.

### TR775-SUB-016: Texts in packets

- **Observer:** the client of the target version and a player.
- **Scope:** this rule lists each place of a clientbound packet that holds a text or a style. The
  hover rules of the three hops use it: TR775-SUB-015, TR776-SUB-013 and TR777-SUB-011.
- **Same places:** 26.1, 26.2, 26.3 and 26.4 have the same places, with one exception. The
  component types `minecraft:sign_text_front` and `minecraft:sign_text_back` first exist in 26.3.
- **STATUS:** the status response also holds a text. STATUS is out of scope of each hop.
- **Forms:**
  - A **text** is the NBT form of a text, as `text-component.md` states it. The packet
    `login_disconnect` is the one exception. It holds the JSON form of a text in a String.
  - A **style** is a compound with the style fields of a text and no content. It can hold
    `hover_event` and `click_event`.
  - A **chat type holder** is a VarInt `n`. When `n` is 0, an inline chat type follows. When `n`
    is more than 0, the value is the registry id `n − 1` of `minecraft:chat_type`.
  - An **inline chat type** has two decorations: chat, then narration. A decoration is a String
    translation key, a list of VarInt parameters, and a style.
  - A **bound chat type** is a chat type holder, the sender name (a text), and an optional target
    name (a text).
- **Packets:** these fields hold a text or a style.

| State | Packet | Field | Form |
|-------|--------|-------|------|
| LOGIN | `login_disconnect` | reason | text in JSON |
| CONFIGURATION, PLAY | `disconnect` | reason | text |
| CONFIGURATION, PLAY | `resource_pack_push` | prompt, optional (TR775-PLAY-011) | text |
| CONFIGURATION, PLAY | `server_links` | label of each link, when the label is not a known link type | text |
| CONFIGURATION, PLAY | `show_dialog` | the dialog: inline in CONFIGURATION, a holder in PLAY | item "Dialog" |
| CONFIGURATION | `registry_data` | each text and each dialog of a body | text, item "Dialog" |
| PLAY | `system_chat` | content | text |
| PLAY | `set_action_bar_text`, `set_title_text`, `set_subtitle_text` | the text | text |
| PLAY | `tab_list` | header, footer | text |
| PLAY | `boss_event` | name, in the operations add and update name (TR775-PLAY-009) | text |
| PLAY | `server_data` | message of the day (TR775-PLAY-011) | text |
| PLAY | `set_objective` | display name, in the methods add and change (TR775-PLAY-010) | text |
| PLAY | `set_objective`, `set_score` | number format, optional: `fixed` has a text, `styled` has a style (TR775-PLAY-010) | text, style |
| PLAY | `set_score` | display name, optional (TR775-PLAY-010) | text |
| PLAY | `set_player_team` | display name, prefix and suffix, in the methods add and change | text |
| PLAY | `player_info_update` | display name of each entry, optional, with the action update display name | text |
| PLAY | `player_combat_kill` | message | text |
| PLAY | `open_screen` | title | text |
| PLAY | `disguised_chat` | message | text |
| PLAY | `disguised_chat` | bound chat type | item "Chat" |
| PLAY | `player_chat` | unsigned content, optional | text |
| PLAY | `player_chat` | bound chat type | item "Chat" |
| PLAY | `command_suggestions` | tooltip of each suggestion, optional | text |
| PLAY | `test_instance_block_status` | status (TR775-PLAY-011) | text |
| PLAY | `map_item_data` | name of each decoration, optional | text |
| PLAY | `update_advancements` | title and description of the display of each added advancement | text |
| PLAY | `set_entity_data` | each value of the serializers text and optional text | text |
| PLAY | `set_entity_data` | an inline painting variant: title and author, each optional | text |
| PLAY | `block_entity_data`, `level_chunk_with_light` | the texts of a block entity (`translation-nbt.md`, TRN-NBT-001) | text |
| PLAY | each packet with an item stack in the network form | the components of the stack | table "Components" |

- **Chat:** in a bound chat type, the sender name and the target name are texts. An inline chat
  type adds the style of each of its two decorations. A chat type by registry id adds no style.
  The message of `player_chat` in the signed body is a String, not a text.
- **Dialog:** a dialog holder has the form of a chat type holder, with `minecraft:dialog`. An inline
  dialog is NBT. These parts of an inline dialog hold a text, as `dialog.md` states the fields:
  - `title` and `external_title`;
  - `contents` of each `plain_message` and `description` of each `item` element;
  - `label` of each input, and `display` of each option of a `single_option` input;
  - `label` and `tooltip` of each action button;
  - the inline dialog of an action that is a `show_dialog` click event, with the same parts;
  - each inline dialog of `dialogs` of a `dialog_list`, with the same parts.

  The `item` of an `item` element is an item stack in NBT. It maps as the item of `show_item`
  (`translation-nbt.md`, TRN-NBT-001). TRN-NBT-004 gives the result of an item with no valid value.
- **Stacks:** TR775-SUB-013 lists the item stacks in the network form, also the nested stacks. A
  `set_entity_data` value of the serializer item stack and the stack of an `item` particle are
  such stacks. Each value of an exact component list, for example the cost of a merchant offer,
  has the form of its type.
- **Components:** these component types hold a text in the network form.

| Component type | Text |
|----------------|------|
| `minecraft:custom_name` | the value |
| `minecraft:item_name` | the value |
| `minecraft:lore` | each line |
| `minecraft:written_book_content` | each page, and the filtered form of a page when it is present |
| `minecraft:attribute_modifiers` | the display of each modifier, when its type is `override` |
| `minecraft:trim` | the description of an inline material and of an inline pattern |
| `minecraft:provides_trim_material` | the description of an inline material |
| `minecraft:instrument` | the description of an inline instrument |
| `minecraft:jukebox_playable` | the description of an inline song |
| `minecraft:painting/variant` | the title and the author of an inline variant, each optional |
| `minecraft:sign_text_front`, `minecraft:sign_text_back` | each of the four lines, and each filtered line when present |

- **NBT components:** `minecraft:block_entity_data`, `minecraft:entity_data` and
  `minecraft:bucket_entity_data` hold NBT. In a hop that maps this NBT, a text in it maps by its
  shape. `translation-nbt.md`, TRN-HOP-001, gives these hops.
- **Not a text:** these values are Strings, and they keep their value:
  - the pages of `minecraft:writable_book_content`;
  - the title and the author of `minecraft:written_book_content`;
  - the translation key of a banner pattern and of a decoration.
- **Hover:** each text and each style of this rule can hold a hover. No field of this rule has a
  form with fewer style fields.
- **Experiment, text carriers:** the 26.2, 26.3 and 26.4 servers each send the hover of the console
  texts in these packets: `boss_event`, `set_objective`, `set_score`, `set_player_team`,
  `system_chat`, `disguised_chat`, `set_action_bar_text`, `set_title_text`, `set_subtitle_text`,
  `set_entity_data`, `container_set_slot`, `show_dialog`, `player_combat_kill` and `disconnect`.
  - `set_objective` and `set_score` hold it in the display name, in a `fixed` format and in a
    `styled` format.
  - Each `container_set_slot` of a given stack holds it. The stacks have `minecraft:custom_name`,
    `minecraft:item_name`, `minecraft:lore`, `minecraft:written_book_content`,
    `minecraft:attribute_modifiers` with a display, `minecraft:trim` with an inline material and
    pattern, `minecraft:instrument` with an inline instrument, and a bundle with a named stack.
  - `set_entity_data` holds it in the text of a text display and in the custom name of a pig.
- **Close:** a hover with a key that the client does not have closes the session in each place of
  this rule, except a block entity. The client closes it when it decodes the packet. The packet does
  not reach the game. `translation-nbt.md`, TRN-CLS-001, gives the result in a block entity and in
  the registry data.
- **Reason of a disconnect:** `login_disconnect` and `disconnect` end the session in any case. With
  such a hover in the reason, the client does not show the reason. It shows a decode error that
  names the packet. Thus the hop maps the hover of a reason as each other hover.
- **Experiment, carrier injection:** the 26.1.2, 26.2 and 26.3 clients accept the frames `ok` of
  each row below and stay in the session. Each client closes the session on the frame `bad` of each
  row. The report names the packet of the row and the source-only key. These are the rows:
  - CONFIGURATION: `disconnect`, `show_dialog` with an inline dialog, `resource_pack_push` and
    `server_links`;
  - PLAY: `resource_pack_push`, `server_links`, `tab_list`, `server_data`, `player_info_update`,
    `open_screen`, `player_chat` with the unsigned content, `command_suggestions`,
    `test_instance_block_status`, `map_item_data` and `update_advancements`;
  - PLAY: `disguised_chat` with an inline chat type, with the hover in the style of the chat
    decoration in one frame, and in the style of the narration decoration in another frame;
  - PLAY: `set_entity_data` with an inline painting variant;
  - PLAY: `container_set_slot` with each of `minecraft:provides_trim_material`,
    `minecraft:jukebox_playable` and `minecraft:painting/variant`, each with an inline value;
  - PLAY, 26.3 only: `container_set_slot` with `minecraft:sign_text_front` and with
    `minecraft:sign_text_back`.

  The source-only keys are `minecraft:sulfur_cube_bucket` for 26.1.2, `minecraft:red_cushion` for
  26.2 and `minecraft:ice_ball` for 26.3. In a row with more than one text, the first text holds
  the hover: the header of `tab_list`, the title of a dialog, of an advancement and of a painting
  variant, the first line of a sign, and the first entry of a list.
- **Experiment, login reason:** the 26.1.2, 26.2 and 26.3 clients show "Failed to connect to the
  server" and the reason `h` for the key `minecraft:tadpole_bucket`. For the source-only key, each
  client shows a decode error that names `login_disconnect`, and not `h`.

Provenance: `black_box_confirmed` (text carriers, carrier injection, login reason) for each
packet row and each component type, `source_suggested` for the other texts of a row with more than
one text, `design` for the scope. The bound chat type of `player_chat`
has the form of the bound chat type of `disguised_chat`, which the text carriers confirm. The rows
of `registry_data` and of a block entity have the provenance of TRN-CLS-001. Reason: the client
decodes each text and each style of a packet, so each can close the session. Kind: wire.
Confidence: high.

### TR775-SUB-017: Source-only attribute in a partial predicate

- **Observer:** the 26.1 client and a player.
- **Scope:** the partial predicate `minecraft:attribute_modifiers` of an item predicate. The rule
  applies to the network form and to NBT.
- **Behavior:** the down hop removes each source-only attribute of TR775-SUB-007 from each
  attribute set of the partial predicate. Each removed attribute adds 1 to `degraded`.
- **Kept predicate:** the down hop keeps the partial predicate, also when an attribute set has no
  element.
- **Difference:** the hop to 770 removes the whole partial predicate (`translation-770.md`,
  TR770-ITEM-006, item "Source-only attribute in a partial predicate").

Provenance: `design`. Reason: the rest of the predicate keeps its meaning. The server decides the
result of the predicate, so the client only shows the condition. Kind: wire. Confidence: high.

---

## 4. Chunk data

### TR775-CHK-001: Block states of a section

- **Observer:** the 26.1 client.
- **Behavior:** as TR777-CHK-001, with 26.2 and 26.1 in place of 26.4 and 26.3. Each palette
  entry and each global id maps by TR775-SUB-001.
- **Global ids:** 26.1 has 29873 block states, and 26.2 has 32366. Both need 15 bits for a global
  id. Thus `b` does not change.
- **Counts:** the substitutes keep "is air" and the fluid. Thus the count of blocks that are not
  air and the count of fluid blocks do not change.
- **Other parts:** the heightmaps and the biomes have the same form in both versions.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/blocks.json`,
`assets/mcrs/protocol_translation/775/blocks.json`) for the state counts, `black_box_confirmed`
(server capture) for the layout, `design` for the map. Kind: wire. Confidence: high.

### TR775-CHK-002: Block entities of a chunk and beds

- **Observer:** the 26.1 client and a player.
- **Layout:** each entry of the block entity list has the same layout in both versions:
  1. the packed xz position, a Byte, equal to `(x & 15) << 4 | (z & 15)`;
  2. the y position, a Short;
  3. the type, a VarInt;
  4. the data, an NBT tag. An entry with no data has the end tag.
- **Behavior:** the type of each entry maps by TR775-SUB-008. The down hop removes each entry of
  the type `minecraft:potent_sulfur`. Each removed entry adds 1 to `degraded` (`translation-777.md`, TR777-GEN-004).
- **Beds in 26.1:** each bed state has a block entity in 26.1. The block entity draws the bed. The
  block model of a bed in 26.1 has no faces. Thus a bed with no block entity is not visible.
- **Chunk:** for each bed state in a section of the chunk data, the down hop adds one entry to the
  list. The entry has the position of the block, the type `minecraft:bed` (id 25 in 26.1) and the
  end tag. A section with no bed state in its palette gets no bed entry.
- **Block update:** right after a `block_update` with a bed state, the down hop sends
  `block_entity_data` for that position, with the type `minecraft:bed` and an empty compound.
- **Section update:** right after a `section_blocks_update`, the down hop sends one such
  `block_entity_data` for each entry with a bed state, in the order of the entries.
- **Input of the session:** the y position of a bed entry is a world position. The down hop
  computes it from the index of the section and the minimum y of the current dimension. Thus the
  down hop keeps the minimum y of the dimension type of each `login` and `respawn` packet.
- **Once on the path:** only this hop adds bed entries. The lower hops keep them and add none
  (TR774-CHK-001, TR773-CHK-001, TR772-CHK-001).
- **Experiment, sulfur:** the 26.1.2 chunk data has one entry of type 25 with the end tag for each
  bed block. The 26.2 chunk data has no entry for a bed. It has an entry of type
  `minecraft:potent_sulfur` with the end tag for each potent sulfur block. After a bed is placed,
  the 26.1.2 server sends `block_update` and then `block_entity_data` with the type 25 and the
  compound `0a00`. The 26.2 server sends only `block_update`.
- **Experiment, trade and map:** when the bot sleeps and wakes up, each server sends a
  `section_blocks_update` with the two parts of the bed. The 26.1.2 server then sends one
  `block_entity_data` for each part. The `block_update` that answers the use of the bed has no
  `block_entity_data` in either version.
- **Experiment, client jars:** the 26.1.2 block state file of each bed names the model
  `minecraft:block/bed`, which has a particle texture and no elements. The 26.2 file names a model
  for each part.

Provenance: `black_box_confirmed` (sulfur, trade and map, client jars) for the entries, the
packets and the models, `design` for the added packets. Reason: 26.2 has no bed block entity, and
the 26.1 client draws a bed only through one. The 26.1 client also makes the block entity of a new
bed state when it sets the block. The added packets give the same result as the packets of a
26.1.2 server, and an extra packet for an answer to a use has no visible effect. Kind: wire.
Confidence: high.

### TR775-CHK-003: Light data

- **Observer:** the 26.1 client.
- **Behavior:** the light data has the same form in both versions. The four masks are bit sets in
  the long form (`chunk-data.md`, CHD-LGT-001). The down hop keeps them.
- **Experiment, server capture:** the masks of each chunk are equal in both versions.

Provenance: `black_box_confirmed` (server capture). Kind: wire. Confidence: high.

### TR775-CHK-004: Block updates

- **Observer:** the 26.1 client.
- **`block_update`:** the packet has the same layout in both versions:
  1. the block position, a Long, packed as `(x & 0x3FFFFFF) << 38 | (z & 0x3FFFFFF) << 12 |
     (y & 0xFFF)`;
  2. the block state id, a VarInt.
- **`section_blocks_update`:** the packet has the same layout in both versions:
  1. the section position, a Long, packed as `(sx & 0x3FFFFF) << 42 | (sz & 0x3FFFFF) << 20 |
     (sy & 0xFFFFF)`. `sx`, `sy` and `sz` are the section coordinates, and each part is signed;
  2. a VarInt count of entries;
  3. each entry, a VarLong.
- **Entry:** an entry is `state << 12 | x << 8 | z << 4 | y`. `state` is the block state id.
  `x`, `y` and `z` are the coordinates of the block in the section, from 0 to 15.
- **Block position of an entry:** the world position is `16 sx + x`, `16 sy + y` and
  `16 sz + z`. TR775-CHK-002 uses this position for a bed.
- **Behavior:** the down hop maps each block state id by TR775-SUB-001. It keeps the position
  bits of each entry, the order of the entries and the count.
- **Experiment, wire forms:** the console fills the blocks from 1 101 1 to 3 101 1 with stone.
  Each release sends `section_blocks_update` with the section position `0000000000000006`, the
  count `03` and the entries `9526`, `9524` and `9522`. The first entry is `0x1315`: the state 1,
  x 3, z 1 and y 5. The console then sets a note block at 3 101 -5. Each release sends
  `block_update` with the position `000000ffffffb065` and the state `f804`.

Provenance: `source_suggested_black_box_confirmed` (wire forms) for the layouts, `design` for the
map. Reason: a capture does not show the type of a small value, so the reference gives the
types. Kind: wire. Confidence: high.

---

## 5. PLAY, clientbound

### TR775-PLAY-001: Packets with the same body

- **Observer:** the 26.1 client.
- **Behavior:** each PLAY packet that no rule of this document names keeps its body. Its ids of
  static registries map by TR775-GEN-002.
- **Behavior:** the text components, the chunk batch packets and the player list packets have
  the same form in both versions. The named colours of a text are the same. The keys of a hover
  in a text map by TR775-SUB-015.
- **World border:** the time of a border change is a VarLong in ticks in both versions. The hop
  does not change it. Only the hop of `translation-773.md`, TR773-PLAY-003, changes the unit.
- **Experiment, server capture:** these packets have the same bytes in both versions:
  `respawn`, `player_info_update`, `game_event`, `initialize_border`, `change_difficulty`,
  `set_health`, `set_experience`, `update_mob_effect`, `remove_mob_effect`, `player_abilities`,
  `server_data`, `set_default_spawn_position`, `player_combat_kill`, `ticking_state`,
  `ticking_step` and `block_changed_ack`. `explode` and `level_particles` have the same length in
  both versions, and only the ids of particles, blocks and sounds differ.
- **Experiment, trade and map:** `merchant_offers` has 88 bytes in both versions, and only the item
  ids differ. `container_set_content` has the same length in both versions, and only the item ids
  differ. `open_screen` has the same length in both versions.

Provenance: `black_box_confirmed` (server capture, trade and map) for each packet of the
experiments. `source_suggested` for each other packet. Reason: between the reference versions,
only the layouts of the packets that a rule of this document names change. A capture holds only
the packets that its run makes, and no run makes each packet. Kind: wire. Confidence: medium.

### TR775-PLAY-002: Login and online mode

- **Observer:** the 26.1 client and a player.
- **Behavior:** the 26.2 `login` packet has one more Boolean than the 26.1 packet. The added
  Boolean is "online mode". The 26.1 packet has only "enforces secure chat" after the spawn info.
- **Order:** the 26.2 packet ends with two Booleans after the spawn info. The first is "online
  mode", and the second is "enforces secure chat".
- **Behavior:** the down hop removes the first of the two last Booleans of the 26.2 packet. The
  last Boolean stays as "enforces secure chat".
- **Values:** the two Booleans differ only on a server with online mode and with no enforcement of
  secure chat. A server with online mode `false` has no enforcement of secure chat.
- **Experiment, server capture:** `login` has 112 bytes in 26.1.2 and 113 bytes in 26.2. The 26.2
  body is the 26.1.2 body with one more byte `00` after the spawn info. The server runs without
  online mode, so both Booleans are `false`.

Provenance: `black_box_confirmed` (server capture) for the added Boolean and its place,
`source_suggested` for the order, the meaning and the values, `design` for the Boolean that the
hop removes. Reason: no capture decides the order. A server without online mode sends `false` in
both Booleans. A run with online mode needs a Mojang account, and the tools of `README.md` join
only a server without online mode. The last Boolean of the 26.1 packet also has the meaning
"enforces secure chat". Kind: wire. Confidence: high.

### TR775-PLAY-003: Team parameters

- **Observer:** the 26.1 client and a player.
- **Packet:** `set_player_team` has these fields in both versions, in order:
  1. the team name, a String;
  2. the method, a Byte: 0 makes a team, 1 removes it, 2 changes it, 3 adds names and 4 removes
     names;
  3. the team parameters, only for the methods 0 and 2;
  4. a VarInt count of names, and then each name as a String, only for the methods 0, 3 and 4.
- **Behavior:** the team parameters have a different order in the two versions.
- **26.2 parameters,** in order:
  1. the display name, a text;
  2. the prefix, a text;
  3. the suffix, a text;
  4. the name tag visibility, a VarInt;
  5. the collision rule, a VarInt;
  6. the colour;
  7. the options, a Byte.
- **26.1 parameters,** in order:
  1. the display name, a text;
  2. the options, a Byte;
  3. the name tag visibility, a VarInt;
  4. the collision rule, a VarInt;
  5. the colour, a VarInt;
  6. the prefix, a text;
  7. the suffix, a text.
- **Text:** a text has the network form of a text component, an NBT tag with no name. The form is
  the same in both versions (TR775-PLAY-001).
- **Same values:** the name tag visibility is 0 "always", 1 "never", 2 "hide for other teams" or
  3 "hide for own team". The collision rule is 0 "always", 1 "never", 2 "push other teams" or
  3 "push own team". Bit 0 of the options is "friendly fire", and bit 1 is "see invisible team
  members". The down hop keeps each of these values.
- **Colour in 26.2:** a Boolean, and when it is `true`, a VarInt from 0 to 15.
- **Colour in 26.1:** a VarInt, the index of a formatting code. The indices 0 to 15 are the same
  colours as the 26.2 values 0 to 15. The index 21 is "reset", the colour of a team with no
  colour.
- **Behavior:** the down hop writes the 26.1 order. A colour `n` becomes `n`. An absent colour
  becomes 21.
- **Behavior:** the other fields keep their values and their forms.

| Value | Colour |
|-------|--------|
| 0 to 3 | black, dark blue, dark green, dark aqua |
| 4 to 7 | dark red, dark purple, gold, gray |
| 8 to 11 | dark gray, blue, green, aqua |
| 12 to 15 | red, light purple, yellow, white |

- **Experiment, sulfur:** the console makes teams with the colours black, dark purple, white and
  red, a team with no colour and a team with the colour reset.
  - Black, dark purple and white are `01 00`, `01 05` and `01 0f` in 26.2, and `00`, `05` and `0f`
    in 26.1.2.
  - The team with no colour and the team with the colour reset have no colour in 26.2. Both have
    21 in 26.1.2.
  - The team with each option has the name tag visibility 2, the collision rule 3, the options 0
    and the colour 12 in both versions.
- **Experiment, wire forms:** the console makes the team `full` before the bot joins. The display
  name is "Full", the prefix "P" and the suffix "S". The team has no friendly fire, and its
  members see invisible members.
  - 26.1.2 sends `04 66756c6c`, `00`, `08 0004 46756c6c`, `02`, `02`, `03`, `0c`,
    `08 0001 50`, `08 0001 53` and `00`.
  - 26.2 sends `04 66756c6c`, `00`, `08 0004 46756c6c`, `08 0001 50`, `08 0001 53`, `02`, `03`,
    `01 0c`, `02` and `00`.
  - When the bot joins the team, both releases send `04 66756c6c`, `03`, `01` and
    `03 426f74`.

Provenance: `black_box_confirmed` (sulfur) for the colours, `source_suggested_black_box_confirmed`
(wire forms) for the layout and the types. Reason: a capture does not show the type of a small
value, so the reference gives the types. Kind: wire. Confidence: high.

### TR775-PLAY-004: Attributes

- **Observer:** the 26.1 client.
- **Layout:** `update_attributes` has the same layout in both versions:
  1. the entity id, a VarInt;
  2. a VarInt count of entries, and then each entry.
- **Entry:** the fields of an entry are these, in order:
  1. the attribute id in `minecraft:attribute`, a VarInt;
  2. the base value, a Double;
  3. a VarInt count of modifiers, and then each modifier.
- **Modifier:** the fields of a modifier are these, in order:
  1. the modifier id, a String with a resource location;
  2. the amount, a Double;
  3. the operation, a VarInt: 0 `add_value`, 1 `add_multiplied_base` or 2
     `add_multiplied_total`.
- **Behavior:** the attribute of each entry maps by TR775-SUB-007. When the down hop removes an
  entry, it removes the entry with its modifiers, and it writes the new count of entries.
- **Count:** a 26.2 packet has at most 128 entries, and 26.1 has no limit. The down hop removes
  entries and never adds one.
- **Experiment, server capture:** `update_attributes` has the same length in both versions for
  the same entity, and only the attribute ids differ.
- **Experiment, wire forms:** the console gives the bot the modifier `minecraft:probe` with the
  amount 0.25 and the operation `add_multiplied_total` on `minecraft:movement_speed`. Each
  release sends the entity id, `01`, the attribute id, `3fb99999a0000000`, `01`,
  `0f 6d696e6563726166743a70726f6265`, `3fd0000000000000` and `02`. The attribute id is 22 in
  26.1.2 and 26 in 26.2.
- **Experiment, limit injection:** the 26.2 client accepts an `update_attributes` with 128
  entries. It closes the session on a packet with 129 entries.

Provenance: `black_box_confirmed` (server capture) for the layout,
`source_suggested_black_box_confirmed` (wire forms) for the types of the fields,
`black_box_confirmed` (limit injection) for the limit 128. Reason: a capture does not show the type
of a small value, so the reference gives the types. Kind: wire. Confidence: high.

### TR775-PLAY-005: Block entity data and block events

- **Observer:** the 26.1 client.
- **Behavior:** the type of `block_entity_data` maps by TR775-SUB-008. The down hop does not send
  the packet for the type `minecraft:potent_sulfur`. It adds 1 to `dropped` (`translation-777.md`, TR777-GEN-004).
- **Behavior:** the block of `block_event` maps by TR775-SUB-002. The down hop does not send a
  `block_event` for `minecraft:potent_sulfur`. It adds 1 to `dropped`.
- **Experiment, sulfur:** the 26.2 server sends `block_event` with the values 0 and 0 for
  `minecraft:potent_sulfur` when a geyser starts to erupt.

Provenance: `black_box_confirmed` (sulfur) for the packet, `design` for the removal. Reason: the
substitute `minecraft:dripstone_block` has no block event, so the 26.1 client does nothing with the
event. Kind: wire. Confidence: high.

### TR775-PLAY-006: Level events

- **Observer:** a player.
- **Behavior:** the data of the level events 2001 and 3008 is a block state id. It maps by
  TR775-SUB-001.
- **Behavior:** 26.2 adds the level event 1052, a sulfur spike lands. The down hop maps it to
  1045, a pointed dripstone lands, with the same position and data.
- **Behavior:** each other level event does not change.
- **Experiment, sulfur:** a falling pointed dripstone that lands gives the level event 1045 in both
  versions. A falling sulfur spike that lands gives the level event 1052 in 26.2.
- **Experiment, events:** a splash potion of an instant effect gives the level event 2007, and
  one of a lasting effect gives 2002. The position and the data are the same in both versions.

Provenance: `black_box_confirmed` (sulfur, events) for the events 1045, 1052, 2002 and 2007,
`source_suggested` for the other events, `design` for the map. Reason: the 26.1
event plays the substitute sound of TR775-SUB-005. No run makes each level event. Kind: semantic. Confidence: high.

### TR775-PLAY-007: Debug values

- **Observer:** the 26.1 client and a user of the library.
- **Behavior:** `debug/block_value`, `debug/chunk_value`, `debug/entity_value` and `debug/event`
  are in both tables. The down hop does not send them. Each adds 1 to `dropped`, as TR776-PLAY-012
  states.
- **Behavior:** `debug_sample` keeps its body. The registry `minecraft:debug_subscription` has the
  same 16 entries in the same order in both versions.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/775/registries.json`) for the registry, `design` for the drop.
Reason: the reason of TR776-PLAY-012 applies. Kind: semantic. Confidence: medium.

### TR775-PLAY-008: Merchant offers

- **Observer:** a player on the trade screen of a villager or a wandering trader.
- **Layout:** `merchant_offers` has the same layout in both versions. The layout is that of
  TR776-PLAY-013, with its offer and its cost.
- **Item ids:** the item id of each cost and of each result maps by TR775-SUB-003.
- **Result:** the result is an item stack. It maps by TR775-SUB-009 and TR775-SUB-013.
- **Required components:** the required components of a cost are an exact component list. They
  map by TR775-SUB-009, item "Exact component list".
  - The down hop removes an entry of `minecraft:sulfur_cube_content`, and it writes the new
    count. Each removed entry adds 1 to `degraded` (`translation-777.md`, TR777-GEN-004).
  - The down hop adds no entry to a cost for a default value of TR775-SUB-013.
  - A stack in the value of an entry maps by TR775-SUB-009 and TR775-SUB-013, at each depth.
- **Example:** a cost has `minecraft:bundle_contents` with a disc of `minecraft:music_disc_bounce`.
  The disc becomes `minecraft:music_disc_13` with `minecraft:jukebox_playable` =
  `minecraft:bounce` in its patch. The same bundle of the player gets the same change, so it
  passes the test of the 26.1 client.
- **Result for a player:** a cost with a removed entry passes the test of the 26.1 client with
  more stacks. The client can move such a stack into a trade slot. The server tests the cost
  again, and it gives no result for the stack.
- **Experiment, trade and map:** `merchant_offers` has 88 bytes in both versions, and only the item
  ids differ. The first cost has one required component, `minecraft:custom_name`.

Provenance: `black_box_confirmed` (trade and map) for the layout, `design` for the map of the
required components. Reason: the 26.1 client decodes no entry of a type that it does not have. A
value of a cost and the same value on a stack of the player get the same map (TR775-SUB-009).
Kind: wire. Confidence: high.

### TR775-PLAY-009: Boss bar

- **Observer:** the client of the target version and a player, through the boss bar on the screen.
- **Same layout:** `boss_event` has the same layout in 26.1, 26.2, 26.3 and 26.4. Each hop keeps
  the layout. It maps only the name by the hover rule of the hop (TR775-SUB-016).
- **Packet:** `boss_event` has these fields, in order:
  1. the id of the bar, a UUID;
  2. the operation, a VarInt;
  3. the fields of the operation.
- **Operations:**

| Value | Operation | Fields, in order |
|-------|-----------|------------------|
| 0 | add | the name, a text; the progress, a Float; the colour, a VarInt; the overlay, a VarInt; the flags, an unsigned Byte |
| 1 | remove | none |
| 2 | update progress | the progress, a Float |
| 3 | update name | the name, a text |
| 4 | update style | the colour, a VarInt; the overlay, a VarInt |
| 5 | update flags | the flags, an unsigned Byte |

- **Colour:** 0 pink, 1 blue, 2 red, 3 green, 4 yellow, 5 purple and 6 white.
- **Overlay:** 0 progress, 1 notched 6, 2 notched 10, 3 notched 12 and 4 notched 20.
- **Flags:** bit 0 darkens the screen, bit 1 plays the boss music and bit 2 makes fog.
- **Experiment, text layouts:** the console makes the bar "B", shows it to the bot, and then
  changes each field. Each colour and each overlay gives a different body.
  - The add of the bar is `00 08 0001 42 00000000 06 00 00` after the UUID. The progress 0.3 is
    `02 3e99999a`. The colour blue with the overlay progress is `04 01 00`.
  - A wither gives the flags 1 (darken) and the colour purple.
  - The bodies of 26.1.2, 26.2, 26.3 and 26.4 are the same, byte for byte.
- **Experiment, layout injection:** the client of each version takes an add with the overlay 4,
  the flags 6 and a remove. It stays in the session.

Provenance: `source_suggested_black_box_confirmed` (text layouts, layout injection). Reason: a
capture does not show the type of a small value, so the reference gives the types. Kind: wire.
Confidence: high.

### TR775-PLAY-010: Objectives, scores and number formats

- **Observer:** the client of the target version and a player, through the sidebar and the list
  of players.
- **Same layout:** `set_objective` and `set_score` have the same layouts in 26.1, 26.2, 26.3 and
  26.4. Each hop keeps the layouts. It maps only the texts and the styles by the hover rule of the
  hop (TR775-SUB-016).
- **`set_objective`** has these fields, in order:
  1. the name of the objective, a String;
  2. the method, a Byte: 0 adds the objective, 1 removes it and 2 changes it;
  3. only for the methods 0 and 2: the display name, a text;
  4. only for the methods 0 and 2: the render type, a VarInt: 0 integer and 1 hearts;
  5. only for the methods 0 and 2: an optional number format.
- **`set_score`** has these fields, in order:
  1. the owner, a String;
  2. the name of the objective, a String;
  3. the score, a VarInt;
  4. an optional display name, a text;
  5. an optional number format.
- **Optional value:** a Boolean, and the value when the Boolean is `true`.
- **Number format:** a VarInt type id, and then the body of the type. The id is the registry id of
  `minecraft:number_format_type`. The ids are the same in the four versions.

| Id | Type | Body |
|----|------|------|
| 0 | `minecraft:blank` | none |
| 1 | `minecraft:styled` | a style |
| 2 | `minecraft:fixed` | a text |

- **Experiment, text layouts:** the console makes the objective `o` with the display name "O" in
  the sidebar, and gives the bot a score. Then it changes each field.
  - The add is `01 6f 00 08 0001 4f 00 00`. The number format `styled` with the colour red is
    `01 01 0a 08 0005 636f6c6f72 0003 726564 00` at the end of a change.
  - The score 300 of the bot is `03 426f74 01 6f ac02 00 00`. The score -1 is `ffffffff0f`.
  - A fixed number format "G" of a score is `01 02 08 0001 47`.
  - The bodies of 26.1.2, 26.2, 26.3 and 26.4 are the same, byte for byte.

Provenance: `source_suggested_black_box_confirmed` (text layouts, the version reports). Reason: a
capture does not show the type of a small value, so the reference gives the types. Kind: wire.
Confidence: high.

### TR775-PLAY-011: Server data, pack push and test status

- **Observer:** the client of the target version and a player, through the list of servers, the
  pack screen and the test block.
- **Same layout:** the three packets of this rule have the same layout in 26.1, 26.2, 26.3 and
  26.4. Each hop keeps the layouts. It maps only the texts by the hover rule of the hop
  (TR775-SUB-016).
- **`server_data`** has these fields, in order:
  1. the message of the day, a text;
  2. an optional icon, a byte array: a VarInt length and then the bytes.
- **`resource_pack_push`** has the same layout in CONFIGURATION and in PLAY. It has these fields,
  in order:
  1. the id of the pack, a UUID;
  2. the URL, a String;
  3. the hash, a String of at most 40 characters;
  4. "required", a Boolean;
  5. an optional prompt, a text.
- **`test_instance_block_status`** has these fields, in order:
  1. the status, a text;
  2. an optional size: three VarInts, `x`, `y` and `z`.
- **Experiment, text layouts:** the server has a message of the day "M" and a pack with a prompt
  "P", and the pack is not required.
  - `server_data` is `08 0001 4d 00`.
  - In CONFIGURATION, `resource_pack_push` has the UUID, the URL, the hash of 40 characters, `00`
    and then `01 08 0001 50`.
  - The bodies of 26.1.2, 26.2, 26.3 and 26.4 are the same, byte for byte.
- **Experiment, layout injection:** the client of each version takes a `server_data` with an icon
  of 3 bytes, and a `test_instance_block_status` with the size 300, -1 and 5. It stays in the
  session. A `test_instance_block_status` with one more byte closes the session of each client,
  and the client names that packet.
- **Experiment, carrier injection:** the 26.1.2, 26.2 and 26.3 clients take `resource_pack_push`
  in PLAY with a prompt (TR775-SUB-016). No experiment sent this packet in PLAY to the 26.4
  client.
- **Icon:** the injection does not decide what the client shows for an icon that is not a valid
  image (`status.md`, STATUS-PLAY-001).

Provenance: `source_suggested_black_box_confirmed` (text layouts, layout injection, carrier
injection). Reason: the server of the capture has no icon, and a vanilla server sends no test
status to the bot, so an injection confirms these fields. Kind: wire. Confidence: high.

---

## 6. Entities

### TR775-ENT-001: Spawn of an entity

- **Observer:** the 26.1 client.
- **Behavior:** as TR777-ENT-001. The entity type of `add_entity` maps by TR775-SUB-004. The data
  of a falling block maps by TR775-SUB-001.
- **Experiment, summon sweep:** `add_entity` has the same layout in both versions. Only the entity
  type id and the data of a falling block differ.

Provenance: `black_box_confirmed` (summon sweep) for the layout, `design` for the map. Kind: wire.
Confidence: high.

### TR775-ENT-002: Entity data of the cube mobs

- **Observer:** the 26.1 client.
- **Behavior:** the serializers of entity data are the same in both versions.
- **26.1 slime and magma cube:** the indices 0 to 15 are those of each mob. Index 16 is the size,
  an Int.
- **26.2 slime and magma cube:** index 16 is "baby", a Boolean. Index 17 is "age locked", a
  Boolean. Index 18 is the size, an Int.
- **26.2 sulfur cube:** the indices 16 to 18 are those of the 26.2 slime. Index 19 is the maximum
  fuse, an Int. Index 20 is "from a bucket", a Boolean.
- **Behavior:** for `minecraft:slime`, `minecraft:magma_cube` and `minecraft:sulfur_cube`, the
  down hop removes the indices 16, 17, 19 and 20. Index 18 becomes 16, with the same value.
- **Behavior:** the down hop does not send a `set_entity_data` packet with no index that stays.
  Such a packet adds 1 to `dropped` (`translation-777.md`, TR777-GEN-004).
- **Values:** in each entity data value, each block state, item stack, particle and other id maps
  by section 3.
- **Entity type of an id:** the rule needs the entity type of each id. The server keeps it as
  TR777-ENT-003 states, with the entity types of 26.2. The exception of TR777-ENT-003 for the
  indices below 19 does not apply to this hop.
- **Id with no kept type:** the down hop does this for a `set_entity_data` of such an id:
  - When each index is below 16, the packet goes to the client. Its values map by section 3.
  - When an index is 16 or more, the down hop does not send the packet. It adds 1 to
    `dropped`.
- **Below 16:** no index below 16 changes between the versions, for each entity type. Thus such a
  packet is correct for each type.
- **Result for the client:**
  - For an id that the client does not have, the client ignores the packet (TR775-ENT-004). Only
    the counter `dropped` shows a difference.
  - For an id over the limit of TR777-ENT-003, the client has the entity. It gets each packet with
    the indices below 16, and no packet with an index of 16 or more.
- **Experiment, summon sweep:** 945 pairs of an entity type and an index have the same serializer
  in both versions, for 146 entity types. The only moved index is the size of the slime: index 16
  in 26.1.2 and index 18 in 26.2. Both versions use the same nine serializers.
- **Experiment, sulfur:** the size of a slime of size 2 is the Int 2 at index 16 in 26.1.2 and at
  index 18 in 26.2. A baby sulfur cube has the Boolean `true` at index 16 in 26.2.
- **Experiment, entity data injection:** the 26.1.2 client gets a `set_entity_data` for its own
  player, which has 21 indices.
  - A value at index 99 closes the session. The client reports an index out of bounds.
  - A Boolean at index 0, where the player has a Byte, closes the session. The client reports an
    invalid type of entity data.
  - A Byte at index 0 keeps the session open, and the next chat message of the client comes to
    the server.

Provenance: `source_suggested_black_box_confirmed` (summon sweep, sulfur) for the layout,
`black_box_confirmed` (entity data injection) for the close, `design` for the map and for an id
with no kept type. Reason: an index of 16 or more can be a value of a cube mob. The 26.1 slime has
no index 17 or 18, and its index 16 is an Int. Such a value closes the session of the 26.1 client.
Kind: wire. Confidence: high.

### TR775-ENT-003: Entity event of a TNT minecart

- **Observer:** a player.
- **Behavior:** a TNT minecart that starts its fuse sends an entity event. The event is 70 in 26.2
  and 10 in 26.1.
- **Behavior:** for an entity of the type `minecraft:tnt_minecart`, the down hop maps the event 70
  to 10. For an id with no kept type, the down hop does not send the event 70. It adds 1 to
  `dropped` (`translation-777.md`, TR777-GEN-004).
- **Behavior:** each other entity event does not change.
- **Experiment, sulfur:** a TNT minecart on a powered activator rail gives `entity_event` 10 in
  26.1.2 and 70 in 26.2.
- **Experiment, events:** the player of the run gets the entity events 9, 24 and 46. The events
  have the same values in both versions.

Provenance: `black_box_confirmed` (sulfur) for the events 10 and 70, `black_box_confirmed`
(events) for the events 9, 24 and 46, `source_suggested` for the other events, `design` for the
map. Reason: in 26.1, the event 10 of a minecart starts its fuse on the client. No run makes each
entity event. Kind: wire. Confidence: high.

### TR775-ENT-004: Packets for an id that the client does not have

- **Observer:** the 26.1 client.
- **Behavior:** as TR776-ENT-004, with 26.1 in place of 26.2.
- **Experiment, client injection:** the result of TR776-ENT-004 is the same for the 26.1.2 client.

Provenance: `black_box_confirmed` (client injection). Kind: client agreement. Confidence: high.

---

## 7. Command tree

### TR775-CMD-001: Argument types

- **Observer:** the 26.1 client and a player.
- **Behavior:** the argument types have the same ids and the same properties in both versions.
  The commands packet does not change, except its ids of static registries.
- **Colour:** id 16 is `minecraft:team_color` in 26.2 and `minecraft:color` in 26.1. Neither has
  properties.
- **Map of a parser id:** the down hop maps the parser id of each argument node by a join by key in
  `minecraft:command_argument_type`, with one rename: the key `minecraft:team_color` of 26.2 joins
  the key `minecraft:color` of 26.1. Each other key of 26.2 has the same key in 26.1. Thus each of
  the 57 ids maps to the same id, and 16 maps to 16.
- **Up hop:** no serverbound packet carries a parser id. The up hop has no map of this registry.
- **Accepted values:** the 26.1 parser accepts the 16 colour names of TR775-PLAY-003 and `reset`.
  The 26.2 parser accepts the 16 colour names. In the 26.2 tree, each node of this parser has a
  sibling literal `reset`. The 26.1 client parses `reset` as that literal, because a literal that
  matches the input has priority over an argument. Thus the 26.1 client and the 26.2 server accept
  the same input at these nodes.
- **Experiment, server capture:** the command trees of the two versions have the same nodes. The
  only difference is the name of the parser at id 16.
- **Experiment, wire forms:** the bot is an operator. The tree of each release has two argument
  nodes with the parser id 16: `team modify <team> color <value>` and
  `waypoint modify <waypoint> color <color>`. In 26.2, the siblings are `reset`, and `hex` and
  `reset`. In 26.1.2, the first node has no sibling, and the second node has `hex` and `reset`.
- **Experiment, sulfur:** each server accepts `team modify <team> color reset`. In 26.1.2, the
  node of the parser has no sibling, so the parser accepts `reset`.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/775/registries.json`, server capture, wire forms, sulfur) for the
ids, the nodes and the siblings, `source_suggested_black_box_confirmed` (sulfur) for the accepted
values, `design` for the rename. Reason: the two keys name the parser of the same colour nodes,
at the same id. Kind: wire.
Confidence: high.

### TR775-CMD-002: Registry of a resource argument

- **Observer:** the 26.1 client.
- **Behavior:** the down hop applies the cases of TR777-CMD-005 to each resource argument
  (`translation-777.md`, section 0.1), with 26.1 as the target version. This includes
  `minecraft:resource_key` and `minecraft:resource_or_tag_key`. Their ids are equal in 26.2 and
  26.1 (TR775-CMD-001).
- **Data:** `minecraft:sulfur_cube_archetype` is the only registry that the 26.2 client holds and
  the 26.1 client does not hold. It is absent in 26.1, so an argument of this registry becomes
  `minecraft:resource_location` (case 3).
- **Vanilla tree:** no argument of the 26.2 tree names `minecraft:sulfur_cube_archetype`. The
  registries of the table of nodes of TR777-CMD-005 are registries of 26.1 that the 26.1 client
  does not hold. Their arguments are `minecraft:resource_key` and `minecraft:resource_or_tag_key`,
  so case 2 does not change their type.

Provenance: `black_box_confirmed` (server capture) for the vanilla tree, `black_box_confirmed`
(TR777-CMD-005, client injection with the 26.1.2 client; the version reports of 26.2 and 26.1.2;
the synchronized registries of TR775-CFG-002) for the registries that the 26.1 client holds,
`design` for the map. Reason: the 26.1 client has no such registry, so it cannot suggest its
entries. Kind: wire. Confidence: medium.

---

## 8. Serverbound

### TR775-SB-001: Spectator action

- **Observer:** a player in spectator mode.
- **26.1:** `spectate_entity` has one VarInt, an entity id. The 26.1 client sends it when the
  spectator attacks an entity. It sends nothing when the spectator attacks no entity.
- **26.2:** `spectator_action` has one VarInt. It is 0 when the attack hits no entity, and the
  entity id plus 1 when the attack hits an entity. The 26.2 client sends it on each attack of a
  spectator.
- **Behavior:** the up hop changes `spectate_entity` with the id `n` to `spectator_action` with
  `n + 1`. For an id `n` that is less than 0 or equal to 2147483647, the up hop sends no packet.
  It adds 1 to `dropped` (`translation-777.md`, TR777-GEN-004).
- **Result:** with an entity, the 26.2 server sets the camera as the 26.1 server does. With no
  entity, it resets the idle time of the player. Thus an attack of a 26.1 spectator at no entity
  does not reset its idle time.
- **Experiment, client capture:** the spectator attacks a pig with the entity id 1, and then the
  air. The 26.1.2 client sends `spectate_entity` `01`, and then no packet. The 26.2 client sends
  `spectator_action` `02`, and then `spectator_action` `00`.
- **Experiment, spectator result:** after `spectator_action` `02`, the 26.2 server sends
  `set_camera` with the pig. The idle limit is one minute. One spectator sends
  `spectator_action` `00` after 40 seconds, and another spectator sends nothing. The server
  disconnects the first spectator about 40 seconds after the second.

Provenance: `black_box_confirmed` (client capture) for the forms, `black_box_confirmed`
(spectator result) for the result on the 26.2 server, `design` for the map. Kind: wire. Confidence: high.

### TR775-SB-002: Item stacks from the client

- **Observer:** a player in creative mode.
- **Behavior:** as TR777-SB-002, with 26.1 and 26.2 in place of 26.3 and 26.4. Each key of 26.1
  in `minecraft:item`, `minecraft:block`, `minecraft:entity_type`, `minecraft:sound_event`,
  `minecraft:particle_type`, `minecraft:attribute` and `minecraft:data_component_type` is also a
  key of 26.2.
- **Components:** no component changes its form. A substitute stays the 26.1 item.
- **Bed block entity:** `minecraft:bed` of `minecraft:block_entity_type` has no 26.2 key. The up
  hop removes a component `minecraft:block_entity_data` of this type. This adds 1 to `pruned`
  (`translation-777.md`, TR777-GEN-004), because the 26.1 client keeps its own stack.
- **Charged projectiles:** 26.2 reads at most 1024 stacks in `minecraft:charged_projectiles`. 26.1
  has no limit. A stack with more than 1024 is an error of the decode, as TR777-SB-002 states.
- **Experiment, limit injection:** the 26.2 client accepts a crossbow with 1024 stacks in
  `minecraft:charged_projectiles`. It closes the session on a crossbow with 1025 stacks.
- **Experiment, creative limit:** the 26.2 server accepts a `set_creative_mode_slot` with such a
  crossbow of 1024 stacks. It closes the session on a crossbow with 1025 stacks.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/776/registries.json`,
`assets/mcrs/protocol_translation/775/registries.json`, component encode) for the keys and the
forms, `black_box_confirmed` (limit injection, creative limit) for the limit 1024, `design` for
the removal and the error. Reason: a
bed block entity of 26.2 does not exist,
and its data is an empty compound. Kind: wire. Confidence: high.

### TR775-SB-003: Hashed stacks of a container click

- **Observer:** a player.
- **Behavior:** the up hop changes each claim as `translation-claims.md`, TRC-CLM-002 to
  TRC-CLM-004, states. It maps the item id and each component type id by a join by key, from 26.1
  to 26.2. It keeps each hash and each count.
- **No unsafe value:** each component type of 26.1 has the same persistent form and the same hash
  in 26.2. In the NBT of `minecraft:entity_data`, `minecraft:block_entity_data` and
  `minecraft:bees`, the down hop makes only changes of a name (TR775-CFG-007,
  `translation-claims.md`, TRC-CLM-008). Thus no type is unsafe at this hop.
- **Hashes that differ:** the down hop can change the persistent form of a stack. Then the 26.1
  hash of the slot differs from the 26.2 hash of the stack of the server, with the result of
  TRC-CLM-005. These are the cases:
  1. the stack has `minecraft:sulfur_cube_content`, which 26.1 does not have (TR775-SUB-009);
  2. a component names a source-only key at some depth, for example a source-only item in a
     bundle, a source-only block in a block predicate, or a source-only passenger in entity data;
  3. `minecraft:attribute_modifiers` has a modifier of TR775-SUB-007;
  4. the item is a source-only item, and the claim names its substitute;
  5. the patch has a value of TR775-SUB-013.
- **Never-matching claim:** the up hop sends it only when it cannot map an id of the claim
  (TRC-CLM-003). In this hop, each id of a 26.1 claim maps.
- **Experiment, component encode:** each sample of a type of both versions gives the same hash in
  both versions.

Provenance: `black_box_confirmed` (component encode) for the hashes, `design` for the claim.
Reason: a kept hash that differs has the result of a never-matching claim, and it never gives a
false match. Kind: semantic. Confidence: high.

### TR775-SB-004: Debug subscription request

- **Observer:** the 26.1 client, the 26.2 server and a user of the library.
- **Layout:** `debug_subscription_request` has the same layout in both versions: a VarInt count,
  and then the id of each subscription in `minecraft:debug_subscription`. The registry has the
  same 16 entries, with the ids 0 to 15, in both versions (TR775-PLAY-007).
- **26.1:** the count has no limit, and an id can occur more than one time. An id outside the
  registry is a decode error, and the server closes the session.
- **26.2:** the count is at most 32. This limit applies to the count on the wire, with each
  repeated id. A larger count or an id outside the registry is a decode error, and the server
  closes the session.
- **Id outside the registry:** a packet with an id that is less than 0 or more than 15 does not
  decode in the 26.1 form. The hop closes the session as a protocol close (TR777-GEN-003).
- **Behavior:** the up hop writes each id once, in the order of its first place. Thus the 26.2
  count is at most 16, and the 26.2 server never closes the session for the count.
- **Count:** the hop must not close the session for the count of a 26.1 packet. A packet with more
  than 32 ids is valid in 26.1. After the check of each id, more than 16 different ids cannot
  occur.
- **Experiment, debug request:** the 26.1.2 server accepts the id 0 two times, the id 0 33 times
  and the id 15. It closes the session on the id 16. The 26.2 server accepts the id 0 two times,
  the id 0 32 times and the id 15. It closes the session on the id 0 33 times, and on the id 16.
  Each close is a decode error of the packet.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/775/registries.json`) for the
registry, `source_suggested_black_box_confirmed` (debug request) for the limits and the closes,
`design` for the map. Reason: the request is a set of subscriptions, so a repeated id has no
meaning. The hop accepts each packet that a server of 26.1 accepts. Kind: wire. Confidence: high.

### TR775-SB-005: Packets with the same body

- **Observer:** the 26.2 server.
- **Behavior:** each serverbound packet that no rule of this section names keeps its body. Its ids
  of static registries map by a join by key, from 26.1 to 26.2.
- **Experiment, client capture:** these packets have the same bytes in both versions for the same
  input: `accept_teleportation`, `attack`, `interact`, `swing`, `use_item`, `use_item_on`,
  `player_action`, `sign_update`, `player_input`, `chat_command`, `client_information` and
  `player_loaded`. `move_player_*`, `move_vehicle`, `paddle_boat` and `select_known_packs` have the
  same layout. TR775-SB-006 states the body of `select_known_packs`.

Provenance: `black_box_confirmed` (client capture) for each packet of the experiment,
`source_suggested` for each other packet. Reason: between the reference versions, only the layouts
of the packets that a rule of this document names change. A capture holds only the packets that
its run makes, and no run makes each packet. Kind: wire. Confidence: medium.

### TR775-SB-006: Answer of known packs

- **Observer:** the 26.2 server, the 26.1 client and a user of the library.
- **Layout:** `select_known_packs` of CONFIGURATION has the same layout in both versions. It has a
  VarInt count of at most 64, and then the namespace, the id and the version of each pack. A larger
  count does not decode in the 26.1 form (TR777-GEN-003).
- **26.1 client:** it answers with each offered pack that it has, with the same namespace, id and
  version.
- **26.2 server:** an answer can be equal to the offer, pack by pack and in the same order. Then the
  server sends no body for the entries of those packs. For each other answer, it sends the body of
  each entry. The server does not close the session for such an answer.
- **Behavior:** the up hop writes the answer by TR777-CFG-001. The core pack of `26.1`, `26.1.1` or
  `26.1.2` becomes the core pack of `26.2`. A core pack of another version goes away, also one of
  `26.2`.
- **Count:** each pack that goes away adds 1 to `pruned` (`translation-777.md`, TR777-GEN-004). For a
  vanilla 26.1 client, the count is 0.
- **Experiment, pack answer:** the 26.2 server offers `minecraft:core` of version `26.2`. With an
  answer that is equal to the offer, no entry of `registry_data` has a body. With an empty answer,
  and with `minecraft:core` of version `26.1.2`, each entry has a body, and the bot joins.
- **Experiment, client pack answer:** the 26.1.2 client gets an offer of `minecraft:core` of
  version `26.2`. It answers with an empty list. The server then sends each entry with a body, and
  the client joins. With an offer of version `26.1.2`, the client answers with the same pack.

Provenance: `source_suggested_black_box_confirmed` (pack answer) for the result on the 26.2 server,
`black_box_confirmed` (client pack answer) for the answer of the 26.1 client, `design` for the
change of the version. Reason: TR777-CFG-001 gives it. Kind: wire. Confidence: high.

---

## 9. Degradations

Each row is a result that a 26.1 player sees, and the rule that states it.

| Result | Rule |
|--------|------|
| a sulfur or cinnabar block looks like its substitute | TR775-SUB-002 |
| potent sulfur shows no gas and no geyser, and a geyser does not launch the player | TR775-SUB-008 |
| a geyser plays the sound of an upward bubble column | TR775-SUB-005 |
| a death by a hot sulfur cube shows the key of the text, not a message | TR775-CFG-004 |
| a new item has the name, the model and the tooltip of its substitute | TR775-SUB-003 |
| the use of a bucket of a sulfur cube can show water until the server corrects the block | TR775-SUB-003 |
| a sulfur cube looks like a slime with a box about 6 % wider, and a baby looks like an adult | TR775-SUB-004, TR775-ENT-002 |
| an entity over the limit of kept ids gets no entity data with an index of 16 or more | TR775-ENT-002 |
| the hit and push sounds of a sulfur cube, the new music disc and the gas do not play | TR775-SUB-005 |
| a change of friction, air drag or bounciness of the player can give a correction of its position | TR775-SUB-007 |
| the name tag distances of 26.2 do not apply | TR775-SUB-007 |
| a tooltip does not show the block in a bucket of a sulfur cube | TR775-SUB-009 |
| a predicate of an enchantment with scoreboard tags matches more entities | TR775-CFG-005 |
| the debug screen shows no block, chunk or entity values of the server | TR775-PLAY-007 |
| an attack of a spectator at no entity does not reset its idle time | TR775-SB-001 |
| a click on a stack with a new key or a new component makes the server send the slot again | TR775-SB-003 |
| a trade with a required sulfur cube content accepts more stacks on the client than on the server | TR775-PLAY-008 |
| a recipe display that asks for a sulfur cube content shows each stack of its inner display | TR775-SUB-012 |
| a text shows the key of the name of a new item or entity, and its hover shows the substitute | TR775-SUB-015 |

---

## 10. Intentional deviations

None.

## 11. Unresolved

None.
