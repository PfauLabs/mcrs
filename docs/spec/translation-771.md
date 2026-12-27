# Translation between 1.21.8 and 1.21.6: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states what a 1.21.6 client sees when it plays through the hop between 1.21.8 and
1.21.6. The hop translates each packet between the two versions. The 1.21.6 client has protocol
version 771. Only the release 1.21.6 has this protocol version. The 1.21.8 form has protocol
version 772, and the release 1.21.7 has it too.

This document has the same layout as `translation-775.md`. It uses the terms and the rules of
`translation-777.md` by reference. It states only what the 1.21.6 client, a player or a user of
the library can see.

## 0. Conventions

### 0.1 Terms

- The terms of `translation-777.md`, section 0.1, apply, with these changes.
- **Source version**: 1.21.8. Each packet comes to the down hop in the 1.21.8 form. It comes from
  a server of 1.21.7 or 1.21.8, or it is the output of the down hop of `translation-772.md`.
- **Target version**: 1.21.6. The client reads and writes each packet in the form of this version.
- **Translated session**: a session of a client of the target version through this hop.
- **Up hop**: the change of a serverbound packet from the 1.21.6 form to the 1.21.8 form. The
  output goes to a server of 1.21.7 or 1.21.8.
- **Compat table**: the files of `assets/mcrs/protocol_translation/772/` and
  `assets/mcrs/protocol_translation/771/`. They hold the packet tables, the registries, the block
  states and the default components of the items of each version.
- **New disc**: the item `minecraft:music_disc_lava_chicken`. Only the source version has it.
- **New song**: the jukebox song `minecraft:lava_chicken`. Only the source version has it.
- **New sound**: the sound event `minecraft:music_disc.lava_chicken`. Only the source version has
  it.
- **New painting**: the painting variant `minecraft:dennis`. Only the source version has it.
- **Direct form**: the form of a sound event holder that names the sound by its key, and not by a
  registry id. In a packet, the holder is a VarInt `0`, and then a String key. In NBT, it is a
  compound with the String `sound_id`.
- **Hashed stack**: a stack of a container click in the hashed form. It has an item id, a count,
  and a hash for each added component and each removed component type.
- **Claim**, **never-matching claim**, **unsafe type** and **false match**: as
  `translation-claims.md`, section 0.1, defines them.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". A rule with the label `design` states a translation choice.
The reference has no translation, so such a rule is never a deviation.

A rule with the label `black_box_confirmed` cites a file of `assets/mcrs/protocol_translation/` or
an experiment of section 0.3. No rule of this document takes a behaviour from the reference code.
Section 11 lists each question that no experiment answers yet.

### 0.3 Artefacts cited

- `assets/mcrs/protocol_translation/771/`: the version report of 1.21.6. `schema.json` gives
  protocol 771, the release 1.21.6 and data version 4435.
- `assets/mcrs/protocol_translation/772/`: the version report of 1.21.7 and 1.21.8.
- In each folder, `packets.json` gives the packet tables, `registries.json` the static
  registries, `blocks.json` the block states and `item_defaults.json` the default components of
  each item.

The experiments below run each release with the tools of `README.md`, section "Experiments". The
scripts are in `tools/vanilla-server/experiments/translation-771/`, in
`tools/vanilla-server/experiments/translation-772/` and in
`tools/vanilla-server/experiments/translation-776/`. A rule cites an experiment by its name. To
compare two captures, decode each with `decode.py` and compare the bodies of each packet name.

- **Server capture:** run `run.sh` for 1.21.6 and for 1.21.8 with `commands-772.txt` and
  `actions-772.txt` of `translation-772/`, and `BOT_SECONDS=40`. Decode each `session.cap`. The
  bot joins and stays.
- **Packet sweeps:** run `run.sh` for each release with each file that the table of
  `translation-771/README.md` names. Collect, for each packet name, the set of body lengths over
  all captures of one release. Compare the sets of the two releases with `lengths.py`. A random
  value, a count or a time can also change a length, so check each difference.
- **Version tables:** compare the files of the two compat folders. Compare the data packs in the
  server jars of the two releases.
- **Tag capture:** decode `update_tags` of the two server captures with `tags.py`. The script
  compares the tags by their keys and not by their ids.
- **Jukebox capture:** run `run.sh` for 1.21.8 with `commands-jukebox-772.txt` and for 1.21.6 with
  `commands-jukebox-771.txt`. The console places a jukebox, starts a disc, gives the disc, and
  plays sounds. Decode `level_event`, `sound` and `container_set_slot`.
- **Chunk capture:** run `run.sh` for 1.21.8 with `commands-chunk-772.txt` and for 1.21.6 with
  `commands-chunk-771.txt`. The console places a jukebox, a chest, a chiseled bookshelf, a barrel,
  a campfire and a decorated pot, each with a disc. It summons an item frame, a dropped item and a
  painting. Look in the chunk packet and in `set_entity_data` for the keys of the discs.
- **Patch capture:** run `run.sh` for 1.21.8 with `commands-patch-772.txt` and for 1.21.6 with
  `commands-patch-771.txt`. The console gives discs with a rarity and with a song. Decode the
  slots.
- **Song injection:** run `run.sh` for 1.21.6 with `../translation-772/commands-client.txt`,
  `NO_TEE=1`, `CLIENT_INPUT=client-input-song.txt` and `INJECT` set to one of the files
  `inject-song-key.txt`, `inject-song-key-control.txt` and `inject-song-direct.txt`. Each frame is
  a `registry_data` of `minecraft:jukebox_song` with the entry `mcrs:t`. The sound of the entry is
  one of three values. It is the key of a sound that 1.21.6 does not have, or the key of a sound
  that it has (the control). It is also the direct form of the new sound. Read the end of the
  session in the log of the injector, and the errors in the output of the client.
- **Client join:** run `run.sh` for 1.21.6 with `commands-client-771.txt`, `NO_TEE=1`,
  `CLIENT_INPUT=client-input-771.txt`, `INJECT=inject-none.txt` and
  `DATAPACK=packs/client-771/pack`. The pack adds the new song with a direct sound, and the new
  painting. The console places a jukebox with a disc of `minecraft:music_disc_13` that has the new
  song, a painting of the new variant, and gives such discs to the client.
- **Client sound:** run `run.sh` for 1.21.6 with `commands-client-sound-771.txt`, `NO_TEE=1`,
  `CLIENT_INPUT=client-input-sound.txt` and `INJECT=inject-none.txt`. The server of 1.21.6 plays
  the new sound, a sound that no release has, and a sound of 1.21.6 to the client. The 1.21.6
  server does not know the new sound, so it sends the direct form.
- **Pot injection:** run `run.sh` for 1.21.6 with `commands-client-pot-771.txt`, `NO_TEE=1`,
  `CLIENT_INPUT=client-input-pot.txt` and `INJECT=inject-pot.txt`. The frames are two
  `block_entity_data` for a decorated pot that exists. The item of the first frame is the disc
  `minecraft:music_disc_13`, and that of the second frame is the new disc. The client chats the
  markers `ok`, `alive`, `bad` and `after`.
- **Predicate load:** run `run.sh` for 1.21.6 and for 1.21.8. The console sets a chest and puts one
  stone in each of eight slots with `item replace block`. Then it reads the chest with `data get
  block`. The stones have these components:
  1. `minecraft:lock` with `items` `"minecraft:music_disc_lava_chicken"`;
  2. a lock with `items` as a list that holds `minecraft:music_disc_13` two times;
  3. a lock whose `components` has `minecraft:break_sound` with the key of the new sound;
  4. the same with the direct form of the new sound;
  5. a lock with a predicate `minecraft:container` that names the new disc in `items`;
  6. a lock with a predicate `minecraft:jukebox_playable` with the song `minecraft:lava_chicken`;
  7. `minecraft:can_break` with the predicate `minecraft:container` of the stone 5;
  8. a lock whose `components` has `minecraft:note_block_sound` with the key of the new sound.
- **Hover injection:** run `run.sh` for 1.21.6 with `commands-hover-client.txt` of
  `translation-775/`, `NO_TEE=1`, `CLIENT_INPUT=client-hover-input.txt` and `INJECT` set to the
  frames of `hover.py` of `translation-775/`. Each frame is a `system_chat` with a hover
  `show_item`. The item of the frame `ok` is `minecraft:music_disc_13`, and that of the frame `bad`
  is the new disc.
- **Client jars:** read the files of the 1.21.6 client jar and of its asset index: the texts of
  `en_us.json`, the textures of the paintings and the sound events of `sounds.json`.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TR771-GEN` | the general rules of the hop |
| `TR771-LOG` | the LOGIN state |
| `TR771-CFG` | the CONFIGURATION state: registries, known packs, tags |
| `TR771-SUB` | the substitutes of source-only keys and the changed values |
| `TR771-CHK` | the chunk data |
| `TR771-PLAY` | the PLAY packets, clientbound |
| `TR771-ENT` | entity types, entity data and entity events |
| `TR771-SB` | the serverbound packets |

### 0.5 Scope

In scope: the packets of the LOGIN state and each packet of the CONFIGURATION and PLAY states in
both directions in a translated session.

Out of scope: the handshake, the version check and the rest of LOGIN (`login.md`), and the frame
format (`compression.md`). The hops above 1.21.8 and a server of 1.21.6 with a client of 1.21.8
are also out of scope.

---

## 1. General rules

### TR771-GEN-001: Packet ids

- **Observer:** the 1.21.6 client.
- **Behavior:** the down hop and the up hop find each packet by its name. TR777-GEN-001 states
  this, with 1.21.8 and 1.21.6 in place of 26.4 and 26.3.
- **Changes of the tables:** none. In each state and direction, the two tables have the same names
  in the same order, with the same ids. No packet moves, appears or goes away.
- **Equal bodies:** a packet that no rule of this document names keeps its body (TR771-PLAY-001,
  TR771-SB-004).

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/772/packets.json`,
`assets/mcrs/protocol_translation/771/packets.json`). Kind: wire. Confidence: high.

### TR771-GEN-002: Ids of registry entries

- **Observer:** the 1.21.6 client.
- **Behavior:** each field with the numeric id of an entry of a static registry maps the id by a
  join by key (TR777-GEN-002). A source-only key maps by section 3.
- **Behavior:** the entries of a synchronized registry keep their ids (TR771-CFG-002).
- **Set of registries:** two registries differ between the compat tables.

| Registry | Count, 1.21.6 to 1.21.8 | Source-only key | Place of the key in 1.21.8 |
|----------|-------------------------|-----------------|----------------------------|
| `minecraft:item` | 1415 to 1416 | `minecraft:music_disc_lava_chicken` | between `minecraft:music_disc_far` and `minecraft:music_disc_mall` |
| `minecraft:sound_event` | 1727 to 1728 | `minecraft:music_disc.lava_chicken` | between `minecraft:music_disc.far` and `minecraft:music_disc.mall` |

- **Shift:** in `minecraft:item`, the 159 keys after the new disc have an id that is 1 more in
  1.21.8 than in 1.21.6. In `minecraft:sound_event`, the 788 keys after the new sound have an id
  that is 1 more. Thus a join by key is necessary for each id of these registries. Each other key
  has the same id in both versions.
- **Other registries:** each other static registry has the same keys in the same order in both
  versions. This includes `minecraft:block` with its 27946 block states,
  `minecraft:data_component_type`, `minecraft:entity_type`, `minecraft:particle_type`,
  `minecraft:attribute`, `minecraft:block_entity_type` and `minecraft:command_argument_type`.
- **Target-only key:** none. Each key of 1.21.6 is also a key of 1.21.8 in each registry.
- **Postcondition:** the down hop never sends an id that 1.21.6 does not have.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/772/registries.json`,
`assets/mcrs/protocol_translation/771/registries.json`, `blocks.json` of both folders) for the key
sets, the counts and the order, `design` for the map. Kind: wire. Confidence: high.

### TR771-GEN-003: Input of the hop and a rule for each packet

- **Observer:** a user of the library.
- **Behavior:** each packet of the source version has a rule, as TR777-GEN-003 states, with
  1.21.8 and 1.21.6 in place of 26.4 and 26.3. An untranslatable value closes the session as an
  internal close (`login.md`, LOGIN-OTH-005).
- **Results of the hops above:** a hop above this hop gives a packet in the 1.21.8 form, or no
  packet. An emulation and a counted degradation of that hop are thus no special case. This hop
  translates such a packet as each other packet.
- **Claims:** a never-matching claim from a lower hop stays a never-matching claim
  (`translation-claims.md`, TRC-CLM-003). This hop counts only its own changes, by the counters of
  `translation-777.md`, TR777-GEN-004.
- **Complete tables:** in each registry of TR771-GEN-002, the source-only key has a substitute or
  a rule of section 3.
- **Counters:** the down hop adds to no counter of loss for the changes of section 3, with one
  exception. TR771-SUB-002 states the count of a new sound in a packet. The result
  for a player of each change is in section 9. The counters `translated`, `pruned` and
  `resynced` count as TR777-GEN-004 states.

Provenance: `design`. Reason: each hop sees only the forms of its two versions, so a chain of hops
is a chain of independent maps. A substitute that keeps the meaning of the packet is a
translation and not a loss. Kind: semantic. Confidence: medium.

### TR771-GEN-004: Limits of the output

- **Observer:** the 1.21.6 client and a user of the library.
- **Count of packets:** each rule of this document gives at most one 1.21.6 packet for one
  1.21.8 packet.
- **Size of a packet:** each 1.21.6 packet of the down hop obeys the frame limits of
  `compression.md`, FRAME-003. A 1.21.6 packet that does not fit is an untranslatable value
  (TR771-GEN-003). The substitute of the new disc and its patch add some bytes to a stack, so a
  packet near the limit can become too large.
- **Depth:** the down hop reads a nested value to a depth of at most 512. This applies to NBT
  (`nbt-quota.md`), to a nested slot display and to a nested text. A deeper value is an
  untranslatable value.
- **Up hop:** one 1.21.6 packet gives at most one 1.21.8 packet.

Provenance: `design`. Reason: a bound on each hop keeps the cost of a chain known for each input
packet. Kind: semantic. Confidence: medium.

### TR771-GEN-005: Signed chat

- **Observer:** the 1.21.6 client, the 1.21.8 server and a player.
- **Behavior:** as TR775-GEN-005. Each hop sends each signed packet on with the same bytes in each
  signed part. It never drops a signed packet.
- **Same form:** the chat packets and the chat session packets have the same layout in both
  versions. A chat type by registry id keeps its id, because TR771-CFG-002 keeps each entry of a
  synchronized registry.
- **Hover:** TR771-SUB-009 can change the unsigned content, the names and the styles of an inline
  chat type. These parts are outside the signature.

Provenance: `design`. Reason: the reason of TR775-GEN-005 applies. A changed byte of a signed part
fails the check of the signature. Thus no change of the hop can make a message valid that its
sender did not sign. Kind: semantic. Confidence: medium.

### TR771-GEN-006: Releases of the target version

- **Observer:** a user of the library.
- **Behavior:** the hop has one form for the target version. Only the release 1.21.6 has the
  protocol version 771.
- **Source form:** the compat folder 772 holds the form of the releases 1.21.7 and 1.21.8. Both
  have the new disc, the new song and the new sound. The hop needs no value of the release.
- **Core pack:** the version of the core pack is the name of the release, for example `1.21.6` or
  `1.21.8` (TR771-CFG-001). In a translated session, the answer of the client does not name the
  release (TR771-SB-003).
- **Experiment, server capture:** the server of 1.21.6 offers the core pack of version `1.21.6`.
  The server of 1.21.8 offers the core pack of version `1.21.8`.

Provenance: `black_box_confirmed` (server capture, `assets/mcrs/protocol_translation/771/schema.json`,
`assets/mcrs/protocol_translation/772/schema.json`). Kind: wire. Confidence: high.

---

## A. LOGIN

### TR771-LOG-001: Login packets

- **Observer:** the 1.21.6 client.
- **Behavior:** the LOGIN packets of the two versions have the same names, ids and layouts, and the
  hop changes none. In particular, `login_finished` has the profile only in both versions.
- **Experiment, server capture:** `login_finished` has the same body length in both versions.
- **Other packets:** the packets `hello`, `login_compression`, `custom_query`, `cookie_request`,
  `login_disconnect`, `key`, `custom_query_answer` and `cookie_response` are in no run of the
  experiments (section 11).

Provenance: `black_box_confirmed` (server capture) for `login_finished`, `design` for the rest.
Kind: wire. Confidence: medium.

---

## 2. Configuration

### TR771-CFG-001: Known packs

- **Observer:** the 1.21.6 client.
- **Behavior:** as TR777-CFG-001, with 1.21.8 and 1.21.6 in place of 26.4 and 26.3. The version of
  the core pack is the name of the release, for example `1.21.6` or `1.21.8`.
- **Experiment, server capture:** the server of each release offers the core pack with the name of
  its release.

Provenance: `black_box_confirmed` (server capture) for the pack version, `design` for the rest. Kind:
wire. Confidence: high.

### TR771-CFG-002: Synchronized registries

- **Observer:** the 1.21.6 client.
- **Behavior:** the two versions have the same 21 registry data packets in the same order, and the
  same synchronized registries.
- **New keys:** a new key of 1.21.8 stays in its registry with its body. These keys are the new
  song `minecraft:lava_chicken` of `minecraft:jukebox_song` and the new painting
  `minecraft:dennis` of `minecraft:painting_variant`. Thus the ids of the entries after them are
  the 1.21.8 ids, in each packet and in each tag.
- **Counts:** `minecraft:jukebox_song` has 20 entries in 1.21.6 and 21 in 1.21.8. The new song is
  between `minecraft:far` and `minecraft:mall`. `minecraft:painting_variant` has 50 entries in
  1.21.6 and 51 in 1.21.8.
- **Experiment, server capture:** the two captures have 21 registry data packets in the same order.
  The bodies of the keys of both versions are equal. Only the two registries above differ, by the
  new entry.
- **Experiment, client join:** a data pack adds a song and a painting variant that 1.21.6 does not
  have. The 1.21.6 client joins the server of 1.21.6 and stays in the session. A painting with the
  new variant exists in the world, and a jukebox holds a disc with the new song.

Provenance: `black_box_confirmed` (server capture, client join) for the set, the order and the
bodies, `design` for the new keys. Reason: the same entries keep the ids of each synchronized
registry, so an id in a PLAY packet does not change. Kind: wire. Confidence: high.

### TR771-CFG-003: Changes of a body

- **Observer:** the 1.21.6 client.
- **Behavior:** the down hop changes the body of the new song. The field `sound_event` is a
  reference by key to the new sound in 1.21.8. The down hop writes the direct form of the new
  sound in its place.
- **Behavior:** the down hop keeps each other field and each other body. The body of the new
  painting has a String `asset_id`, a width, a height, a title and an author. It stays as it is.
- **Behavior:** a reference by key to another source-only key maps by TR771-CFG-005.
- **Experiment, song injection:** the 1.21.6 client closes the configuration on an entry with a
  reference by key to the new sound. Its output names the sound key that it cannot find in
  `minecraft:sound_event`. It joins and stays 15 seconds in two other cases. One entry has a
  reference to a key that 1.21.6 has (the control). The other entry has the direct form of the new
  sound.
- **Experiment, server capture:** in 1.21.8, the body of each song has the sound as a String key.
  The body of the new song has the String `minecraft:music_disc.lava_chicken`.

Provenance: `black_box_confirmed` (song injection) for the close and the direct form, `design`
for the change. Reason: the 1.21.6 client has no new sound in its registry, and the direct form
needs no registry id. Kind: wire. Confidence: high.

### TR771-CFG-004: Tags

- **Observer:** the 1.21.6 client.
- **Behavior:** as TR777-CFG-005, with 1.21.8 and 1.21.6 in place of 26.4 and 26.3.
- **Entries:** the ids of each static registry map by a join by key. The down hop removes each
  entry with a source-only key. No tag of 1.21.8 has the new disc or the new sound, so the down
  hop removes no entry. Each removed entry would add 1 to `pruned`
  (`translation-777.md`, TR777-GEN-004).
- **Synchronized registries:** an entry of a tag of a synchronized registry keeps its id
  (TR771-CFG-002). The tag `minecraft:placeable` of `minecraft:painting_variant` has the new
  painting in 1.21.8. The down hop keeps this entry.
- **Experiment, tag capture:** the two captures have 566 tags each, with the same keys. Only
  the tag `minecraft:placeable` of `minecraft:painting_variant` differs, and it has the new painting
  in 1.21.8. The ids of the tags of `minecraft:item` and `minecraft:sound_event` differ only by
  the shift of TR771-GEN-002.
- **Experiment, data packs:** in the data packs of the server jars, no tag of items names the new
  disc. The new disc is in the loot table of a zombie, which the client never gets.

Provenance: `black_box_confirmed` (tag capture, version tables) for the tags, `design` for the
contents. Kind: wire. Confidence: high.

### TR771-CFG-005: References by key in NBT

- **Observer:** the 1.21.6 client.
- **Scope:** each body of TR771-CFG-003, each NBT value of TR771-CHK-001 and each NBT compound of
  TR771-SUB-008. These values name an entry by a String key, not by a numeric id. The down hop
  finds a reference by its value, as TR777-CFG-006 states.
- **Shapes first:** as TR777-CFG-006, item "Shapes first". An item predicate maps by TR771-SUB-011.
  The values of `translation-nbt.md`, TRN-NBT-002, never change.
- **Mapped set:** the source-only keys of `minecraft:item` and `minecraft:sound_event`.
- **Behavior:** a String value that is the key of the new disc maps to `minecraft:music_disc_13`
  (TR771-SUB-001). This applies to a String in a compound and to a String element of a list.
- **Sound:** the key of the new sound is a reference in a body of TR771-CFG-003, and in a sound
  holder of a compound `components` (TR771-SUB-011, item "Sound holder"). Each other String with
  this key stays as it is.
- **Not mapped:** the down hop never maps by value a key of a registry out of the mapped set.
- **Experiment, pot injection:** the 1.21.6 client stays in the session when a decorated pot gets
  an item with the key of the new disc. It writes a warning that names the unknown key, and it
  keeps no item in the pot. With the key of the disc 13, it stays and keeps the item.
- **Postcondition:** no reference by key to a key of the mapped set reaches the 1.21.6 client.

Provenance: `black_box_confirmed` (pot injection) for the result of an unknown key,
`black_box_confirmed` (`assets/mcrs/protocol_translation/772/registries.json`,
`assets/mcrs/protocol_translation/771/registries.json`) for the keys, `design` for the map. Reason:
the map gives the pot an item that the client can show. Kind: wire. Confidence: high.

---

## 3. Substitutes and changed values

### TR771-SUB-001: Items

- **Observer:** the 1.21.6 client and a player.
- **Behavior:** an item with a key of 1.21.6 keeps its key.
- **Other items:**

| 1.21.8 item | Substitute in 1.21.6 |
|-------------|----------------------|
| `minecraft:music_disc_lava_chicken` | `minecraft:music_disc_13` |

- **Components:** as TR777-SUB-003. The client takes the default components from the substitute
  item. The patch maps by TR771-SUB-003 and TR771-SUB-004.
- **Cooldown group:** the group of `cooldown` and of a stack maps by `translation-nbt.md`,
  TRN-NBT-006.
- **Count:** the table covers the one source-only item.
- **Experiment, hover injection:** the 1.21.6 client closes the session when a text has a hover
  `show_item` with the key of the new disc. It stays when the key is `minecraft:music_disc_13`.
  Its output names the unknown key of the registry of items.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/772/registries.json`,
`assets/mcrs/protocol_translation/772/item_defaults.json`,
`assets/mcrs/protocol_translation/771/item_defaults.json`, hover injection) for the keys, the
defaults and the close, `design` for the substitute. Reason: the disc 13 is a disc with a song.
It has the same stack size and the same default components as the new disc, with the differences
of TR771-SUB-004. Kind: semantic. Confidence: high.

### TR771-SUB-002: Sound events

- **Observer:** a player.
- **Behavior:** a sound event key of 1.21.6 keeps its key.
- **New sound:** the new sound has no substitute. A packet or a component that holds a sound
  holder with the id of the new sound carries the direct form of the new sound. The 1.21.6 client
  then plays the sound by its key. These places hold such a holder:
  - the packets `sound` and `sound_entity`, as TR777-SUB-005 states;
  - the sound of the packet `explode`;
  - a sound holder in a component of an item stack, at each depth;
  - the sound of a jukebox song in a body (TR771-CFG-003).
- **Count:** each new sound of the packets `sound`, `sound_entity` and `explode` adds 1 to
  `degraded`. The count is equal in each hop, because a hop does not know the sound files of the
  client. The other places add to no counter.
- **Registered form:** a holder with the id of a sound of both versions is `id + 1` in a packet.
  The id maps by a join by key (TR771-GEN-002).
- **Experiment, jukebox capture:** the console command that plays a sound gives a `sound` packet
  with the direct form. This holds in each release, also for a sound that the server knows. The
  1.21.8 server sends the new sound in the direct form. The 1.21.6 server sends the sound
  `minecraft:music_disc.13` in the direct form. A sound that the game plays by itself, for
  example a block sound, gives the registered form.
- **Experiment, client sound:** the server of 1.21.6 plays the new sound to the client in the
  direct form. The client stays in the session, and it writes no warning for the sound. For a key
  that no release has, it writes a warning that it cannot play an unknown sound, and it stays in
  the session.
- **Experiment, client jars:** the asset index of the 1.21.6 client lists a sound file for the new
  sound. Its `sounds.json` has the event `music_disc.lava_chicken`.

Provenance: `black_box_confirmed` (jukebox capture, client sound, client jars) for the forms and
the result, `design` for the map. Reason: the direct form needs no registry id, and the client
resolves the key by its own sound files. Kind: semantic. Confidence: high.

### TR771-SUB-003: Item components

- **Observer:** the 1.21.6 client.
- **Behavior:** the down hop changes the patch of each item stack.
  1. Each id of a static registry in a component maps by a join by key, at each depth. Examples:
     the item of a stack in a bundle or a container, a sound holder (TR771-SUB-002).
  2. The item of a stack with a source-only key maps by TR771-SUB-001, and its patch maps by
     TR771-SUB-004.
- **Behavior:** the ids of the components map by a join by key. The registry
  `minecraft:data_component_type` is the same in both versions, so the ids do not change.
- **Behavior:** each other component has the same network form and the same hash in both
  versions. This includes `minecraft:jukebox_playable`, which holds the registry id of a jukebox
  song. The registry `minecraft:jukebox_song` is synchronized, and its ids do not change
  (TR771-CFG-002).
- **Depth:** the rule applies to each item stack, also to a stack in a component of another stack
  (TR771-SUB-004).
- **Exact component list:** a list of entries. Each entry has the VarInt id of a component type
  and a value in the form of an added value. A cost of a merchant offer and the exact components
  of a block predicate carry such a list.
  - The down hop maps each entry as an added value of a patch, by this rule.
  - It removes no entry, because 1.21.6 has each component type of 1.21.8.
  - A stack in the value of an entry is an item stack. It maps by this rule and by TR771-SUB-004,
    at each depth.
- **Item predicate in NBT:** `minecraft:lock` maps by TR771-SUB-011. This applies also to each
  partial predicate of `minecraft:can_place_on` and of `minecraft:can_break`.
- **Count:** the changes of this rule add to no counter of loss.
- **Experiment, patch capture:** a disc with a song and a rarity gives the same component type ids
  in both versions. The song is a flag `true` and then the VarInt `id + 1` of the entry in
  `minecraft:jukebox_song`. The rarity is a VarInt: 0 is common, 1 is uncommon, 2 is rare and 3 is
  epic.

Provenance: `black_box_confirmed` (patch capture, server capture,
`assets/mcrs/protocol_translation/772/registries.json`,
`assets/mcrs/protocol_translation/771/registries.json`) for the types and the forms, `design` for
the map. Kind: wire. Confidence: high.

### TR771-SUB-004: Default components of the item of a stack

- **Observer:** the 1.21.6 client and a player.
- **Behavior:** as TR775-SUB-013, with 1.21.8 and 1.21.6 in place of 26.2 and 26.1, and with the
  substitute of TR771-SUB-001. The client takes the default components of a stack from its item.
  A stack of the substitute must thus have a patch that gives the components of the source item.
- **Result:** with the version reports of section 0.3, the source item and its substitute differ
  in these default components:

| Component | Default of the new disc | Default of the disc 13 | Change of the patch |
|-----------|-------------------------|------------------------|---------------------|
| `minecraft:jukebox_playable` | the song `minecraft:lava_chicken` | the song `minecraft:13` | add the song `minecraft:lava_chicken` |
| `minecraft:rarity` | `rare` | `uncommon` | add `rare` |
| `minecraft:item_model` | the key of the new disc | the key of the disc 13 | none, see "Ignored" |
| `minecraft:item_name` | the name of the new disc | the name of the disc 13 | none, see "Ignored" |

- **Ignored:** the model and the name of the new disc are not in the 1.21.6 assets. The stack
  keeps the model and the name of the disc 13 (TR771-SUB-001). The down hop adds no value of
  `minecraft:item_model` or `minecraft:item_name`.
- **Same defaults:** each other default component of the new disc is equal to that of the disc
  13, for example the stack size 1.
- **Keys of both versions:** an item with a key of both versions keeps its patch. The default
  components of these items are equal in both versions.
- **Result for a player:** the disc plays the song `minecraft:lava_chicken` in a jukebox. Its
  name has the rarity `rare`. Its sound follows TR771-SUB-002.
- **Nested stacks:** the rule applies to each item stack in the network form, at each depth. A
  stack in a component of another stack gets the same change of its patch as a stack in a slot.
  The components that hold nested stacks are `minecraft:bundle_contents`, `minecraft:container`,
  `minecraft:charged_projectiles` and `minecraft:use_remainder`.
- **Other stacks:** these stacks are not nested, and each gets the rule:
  - the stack of a slot;
  - the result of a merchant offer;
  - an item stack value of entity data;
  - the stack of an `item` particle (TR771-SUB-007);
  - the stack of an `item_stack` slot display.
- **No default values:** the rule does not apply to these values:
  - the entries of an exact component list, for example the cost of a merchant offer. A stack in
    the value of an entry gets the rule (TR771-SUB-003);
  - an item stack in NBT. Its compound `components` maps only by TR771-CFG-005. The item of a
    hover in a text is such a stack (TR771-SUB-009).
- **Example:** the new disc in a bundle becomes `minecraft:music_disc_13` in the bundle. Its patch
  has `minecraft:jukebox_playable` = `minecraft:lava_chicken` and `minecraft:rarity` = `rare`.
- **Texts:** the 1.21.6 client has no text for the name of the song. A tooltip and the "now
  playing" message show the key `jukebox_song.minecraft.lava_chicken`.
- **Experiment, client jars:** the file `en_us.json` of the 1.21.6 client has the keys
  `item.minecraft.music_disc_13` and `jukebox_song.minecraft.13`. It has no key with
  `lava_chicken`.
- **Experiment, client join:** the 1.21.6 client stays in the session with such a disc in a slot
  and in a jukebox. The disc is `minecraft:music_disc_13` with the song `minecraft:lava_chicken`.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/772/item_defaults.json`,
`assets/mcrs/protocol_translation/771/item_defaults.json`, patch capture, client join, client
jars) for the differences, the forms and the texts, `design` for the patch and the nested stacks.
Reason: a nested stack becomes a stack of a slot when a player takes it out of its holder. With the
patch at each depth, the nested stack and the stack of the slot have the same components in the
1.21.6 client. An NBT stack maps by key only, as TR771-CFG-005 states. Kind: semantic. Confidence:
high.

### TR771-SUB-005: Statistics

- **Observer:** a player on the statistics screen.
- **Layout:** `award_stats` has the same layout in both versions. `minecraft:stat_type` and
  `minecraft:custom_stat` have the same keys in the same order in both versions.
- **Behavior:** a statistic of an item maps its key by a join by key. The new disc maps to
  `minecraft:music_disc_13`.
- **Sum:** two entries of `award_stats` can map to the same statistic: the new disc and the disc 13
  of the same stat type. The down hop sends one entry with the sum of their values.
- **Experiment, packet sweeps:** `award_stats` has the same set of body lengths in both versions.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/772/registries.json`,
`assets/mcrs/protocol_translation/771/registries.json`, server capture) for the layout and the ids,
`design` for the sum. Reason: the 1.21.6 client keeps one value for each key. Kind: semantic.
Confidence: high.

### TR771-SUB-006: Slot displays and recipes

- **Observer:** the 1.21.6 client, in the recipe book.
- **Behavior:** each slot display and each recipe has the same form in both versions. Its item ids
  map by a join by key, and the new disc maps by TR771-SUB-001. A tag display carries the tag name
  in both versions.
- **Stacks:** the patch of an `item_stack` display maps by TR771-SUB-003 and TR771-SUB-004.
- **Packets:** the rule applies to each slot display in the recipe book packets and in the recipe
  packets.
- **No recipe:** no recipe of 1.21.8 has the new disc as an ingredient or as a result.
- **Experiment, data packs:** the recipes of the data packs of the two jars are equal.
- **Experiment, server capture:** the `update_recipes` bodies of the two captures have the same
  length. They differ in the order of the recipe property sets, for example the first two sets.
  Each set has a key, so the order carries no meaning.

Provenance: `black_box_confirmed` (data packs) for the recipes, `design` for the map. Kind: wire.
Confidence: medium. The layouts of the recipe packets are in section 11.

### TR771-SUB-007: Particles with an item

- **Observer:** the 1.21.6 client.
- **Behavior:** the registry `minecraft:particle_type` is equal in both versions (TR771-GEN-002).
  The particle `minecraft:item` holds an item stack. The down hop maps this stack by TR771-SUB-003
  and TR771-SUB-004.
- **Packets:** the rule applies to `level_particles` and to the particles in `explode`
  (TR771-PLAY-003).

Provenance: `design`. Reason: a stack in a particle is an item stack in the network form. Kind:
wire. Confidence: medium. The layout of `level_particles` is in section 11.

### TR771-SUB-008: Entity data

- **Observer:** the 1.21.6 client.
- **Behavior:** the registry of entity data serializers and the registry `minecraft:entity_type`
  are equal in both versions. The down hop maps these values of `set_entity_data`:
  - an item stack value, by TR771-SUB-003 and TR771-SUB-004 (an example is the stack of a
    dropped item);
  - a particle value, by TR771-SUB-007;
  - an NBT value, by TR771-CFG-005.
- **Experiment, chunk capture:** in 1.21.8, the entity data of a dropped item holds the item stack
  with the id of the new disc. The same data in 1.21.6 holds the disc 13.
- **Experiment, packet sweeps:** the summon sweep makes each entity type of 1.21.6. The bodies of
  `set_entity_data` have the same bytes in both versions, except the item ids of the dropped items.

Provenance: `black_box_confirmed` (chunk capture, packet sweeps) for the forms, `design` for the
map. Kind: wire. Confidence: high.

### TR771-SUB-009: Hover of a text

- **Observer:** the 1.21.6 client and a player.
- **Form:** the style of a text can have a compound `hover_event` with a String `action`. The
  forms `show_item`, `show_entity` and `show_text` are as TR775-SUB-015 states.
- **1.21.6 client:** it decodes each hover when it decodes the packet. A source-only key in `id` of
  `show_item` stops the decode, and the client closes the session.
- **Behavior:** the down hop maps each hover by its field. It never maps a String of a text by its
  value. The `id` of `show_item` maps by TR771-SUB-001. The compound `components` of `show_item`
  maps as the compound `components` of an item stack in NBT (TR771-CFG-005, TR771-SUB-011).
- **No substitute:** the one source-only key of `minecraft:item` has a substitute (TR771-GEN-003,
  complete tables). Thus a source-only key never removes a hover. A component or a hover with no
  valid value goes away by `translation-nbt.md`, TRN-NBT-004.
- **Count:** a substitute and a direct form add to no counter of loss.
- **Text in a stack:** the rule applies also to each text in a component of an item stack. This
  holds at each depth (TR771-SUB-010).
- **No default values:** a hover item is an item stack in NBT, so TR771-SUB-004 does not apply. The
  tooltip of the hover shows the substitute with its default components.
- **Other fields:** each other value of a text keeps its value. An example is the key
  `item.minecraft.music_disc_lava_chicken` of a translation. The client shows this key, because it
  has no text for it.
- **Experiment, hover injection:** the 1.21.6 client stays in the session after a hover with
  `minecraft:music_disc_13`. It closes the session on a hover with the new disc. Its output names
  the unknown key.

Provenance: `black_box_confirmed` (hover injection) for the close, `design` for the map by field.
Reason: a map by value changes the text that a player reads. The field of a hover gives its
registry. Kind: wire. Confidence: high.

### TR771-SUB-010: Texts in packets

- **Observer:** the 1.21.6 client and a player.
- **Behavior:** the text and the style of a clientbound packet are in the same places in both
  versions, as TR775-SUB-016 lists them. The down hop maps the hovers of each such place by
  TR771-SUB-009.
- **Experiment, packet sweeps:** these carriers have the same set of body lengths in both
  versions: `boss_event`, `command_suggestions`, `disguised_chat`, `map_item_data`, `open_screen`,
  `player_chat`, `player_combat_kill`, `player_info_update`, `server_data`, `set_action_bar_text`,
  `set_objective`, `set_player_team`, `set_score`, `set_subtitle_text`, `set_title_text` and
  `show_dialog`. The lengths of `system_chat` change with the feedback texts of the console.

Provenance: `black_box_confirmed` (server capture) for the packets that the runs make, `design`
for the rest. Kind: wire. Confidence: medium. The carriers that no run makes are in section 11.

### TR771-SUB-011: Item predicates in NBT

- **Observer:** the 1.21.6 client.
- **Places:** the down hop maps the item predicate or the partial predicate in each of these
  places, at each depth:
  1. the value of `minecraft:lock`. It is one network NBT with the persistent form of an item
     predicate, as `translation-772.md`, TR772-ITEM-005, states;
  2. each partial predicate of a block predicate, in `minecraft:can_place_on` and in
     `minecraft:can_break`. It is the VarInt id of its type and a network NBT;
  3. a lock or a block predicate in a compound `components` in NBT. Examples are a hover, a
     decorated pot and another lock.
- **Form:** the item predicate has the optional keys `items`, `count`, `components` and
  `predicates`. The form and the types of a partial predicate are equal in both versions.
- **Behavior:** the down hop keeps the NBT and changes only these values:
  1. The key `minecraft:music_disc_lava_chicken` becomes `minecraft:music_disc_13`
     (TR771-SUB-001). This applies to `items` as a String and to each element of `items` as a list.
     It applies also to the `id` of a stack in `components`.
  2. In `components`, each sound holder maps by item "Sound holder".
  3. The item predicates in a partial predicate map by this rule. Examples are those of
     `minecraft:container` and of `minecraft:bundle_contents`.
- **Field:** the down hop finds a key by its field, never by the value of a String. A text and a
  String of `minecraft:custom_data` thus stay.
- **Sound holder:** a field with a sound holder is a String key or the compound of the direct form.
  The key of the new sound becomes the direct form
  `{sound_id: "minecraft:music_disc.lava_chicken"}`. This applies to each compound `components` in
  NBT. The fields are:
  - the value of `minecraft:break_sound`;
  - `equip_sound` of `minecraft:equippable`, and each other sound of that component;
  - `block_sound` and `disabled_sound` of `minecraft:blocks_attacks`;
  - `sound` of `minecraft:consumable`, and `sound` of a consume effect `minecraft:play_sound`;
  - `sound_event` of an inline instrument.
- **Not a sound holder:** the value of `minecraft:note_block_sound` is a resource location. The
  client does not look for it in a registry, and it stays.
- **Not mapped:** a tag name stays. The song `minecraft:lava_chicken` stays, because the client gets
  its entry (TR771-CFG-002).
- **Two keys with one substitute:** a list can hold the new disc and the disc 13. The down hop keeps
  each element, so the list then holds the same key two times. The 1.21.6 client accepts it.
- **Client agreement:** the client of 1.21.6 decodes these values when it decodes the packet. An item
  key or a sound key that it does not have closes the session.
- **No removal for a key:** each valid value of 1.21.8 has a 1.21.6 form after these steps. A value
  that is not valid, for example a lock that is not an item predicate, goes away by
  `translation-nbt.md`, TRN-NBT-004.
- **Count:** a substitute and a direct form add to no counter (TR777-GEN-004, step 5). A removal
  counts by TRN-NBT-004.
- **Up hop:** the hop keeps each key, because each key of 1.21.6 is also a key of 1.21.8. A
  substitute stays the disc 13.
- **Hash:** a value with a substitute or with a direct form has another persistent form in the
  client. Its hash then differs from the hash of the server, with the result of TRC-CLM-005.
- **Experiment, predicate load:** the 1.21.8 server accepts the eight stones. The 1.21.6 server
  accepts the stones 2, 4 and 8. It refuses the stones 1, 3, 5 and 7, and its message names the
  unknown item or the unknown sound. It refuses the stone 6 also, because its data pack does not
  have the song. A client that gets the song does not have this error.

Provenance: `black_box_confirmed` (predicate load) for the forms and the unknown keys,
`source_suggested` for the close, because no run gives such a stack to the 1.21.6 client, `design`
for the map. The lock injection of `translation-772.md` shows the same close for the 1.21.8 client.
Reason: the client has the disc 13 in place of the new disc. The predicate then names the stack that
the client has. Kind: wire. Confidence: high.

---

## 4. Chunk data

### TR771-CHK-001: Block entities of a chunk

- **Observer:** the 1.21.6 client and a player.
- **Behavior:** `blocks.json` is equal in both versions, with 27946 block states. Thus the block
  states in a section, the heightmaps, the light data and the block updates keep their bytes.
- **Block entities:** each entry of the block entity list has the type and the NBT data. The block
  entity types are equal in both versions. The down hop maps the NBT data of each entry by
  TR771-CFG-005. The rule applies also to `block_entity_data`.
- **Behavior:** a decorated pot with the new disc has the item in its data as a compound with a
  String `id`. The down hop writes `minecraft:music_disc_13` in this `id`.
- **Not in the chunk:** a jukebox, a chest, a chiseled bookshelf, a barrel and a campfire send no
  item in their data. The item stays on the server.
- **Experiment, chunk capture:** the chunk packet of 1.21.8 has the key of the new disc one time.
  It is in the compound `item` of the decorated pot. The data of the campfire has an empty list
  `Items`. The chunk packet has no other item key of the new disc, and no field `RecordItem`.
- **Experiment, pot injection:** see TR771-CFG-005.

Provenance: `black_box_confirmed` (chunk capture, pot injection,
`assets/mcrs/protocol_translation/772/blocks.json`,
`assets/mcrs/protocol_translation/771/blocks.json`) for the data, `design` for the map. Kind:
wire. Confidence: high.

---

## 5. PLAY, clientbound

### TR771-PLAY-001: Packets with the same body

- **Observer:** the 1.21.6 client.
- **Behavior:** each PLAY packet that no rule of this document names keeps its body. Its ids of
  static registries map by TR771-GEN-002.
- **Experiment, packet sweeps:** these clientbound PLAY packets have the same set of body lengths
  in both versions: add_entity, animate, award_stats, block_changed_ack, block_entity_data, block_update, boss_event, bundle_delimiter, change_difficulty, chunk_batch_finished, chunk_batch_start, chunks_biomes, clear_dialog, clear_titles, command_suggestions, commands, container_close, container_set_content, container_set_data, container_set_slot, cooldown, damage_event, debug_sample, disguised_chat, entity_event, entity_position_sync, explode, forget_level_chunk, game_event, hurt_animation, initialize_border, keep_alive, level_event, level_particles, login, map_item_data, move_entity_pos, move_entity_pos_rot, move_entity_rot, open_book, open_screen, open_sign_editor, player_abilities, player_chat, player_combat_end, player_combat_enter, player_combat_kill, player_info_update, player_look_at, player_position, player_rotation, pong_response, recipe_book_remove, recipe_book_settings, remove_entities, remove_mob_effect, reset_score, respawn, rotate_head, select_advancements_tab, server_data, set_action_bar_text, set_border_center, set_border_lerp_size, set_border_size, set_border_warning_delay, set_border_warning_distance, set_camera, set_chunk_cache_center, set_cursor_item, set_default_spawn_position, set_display_objective, set_entity_link, set_entity_motion, set_equipment, set_experience, set_health, set_held_slot, set_objective, set_passengers, set_player_team, set_score, set_subtitle_text, set_time, set_title_text, set_titles_animation, show_dialog, sound_entity, stop_sound, tag_query, ticking_state, ticking_step, transfer, update_attributes, update_mob_effect and update_recipes.
- **Experiment, server capture:** the `login` bodies of the two captures have the same length. They
  differ only in the order of the names of the dimensions, the end and the nether.
- **Differences of the lengths:** ten clientbound PLAY packets have sets that differ. For each
  one, the cause is not a change of layout:
  - `update_tags` has one more entry in 1.21.8 (TR771-CFG-004);
  - `sound` differs because the console plays other keys in the jukebox capture;
  - `level_chunk_with_light`, `light_update`, `section_blocks_update`, `set_entity_data`,
    `system_chat`, `recipe_book_add`, `update_advancements` and `waypoint` change from run to run
    in each release. The content depends on the random world, on the texts of the feedback, and on
    the recipes and the advancements that the bot unlocks.
- **Experiment, server capture:** the runs of 1.21.6 make `take_item_entity`, and the runs of
  1.21.8 do not. It depends on the time at which the bot picks up a dropped item.
- **Experiment, server capture:** `registry_data` and `update_tags` differ as the rules of section
  2 state.

Provenance: `black_box_confirmed` (packet sweeps, server capture) for each packet of the
experiments. Reason: between the two versions, only the registries of TR771-GEN-002 and the
synchronized registries of TR771-CFG-002 differ in the artefacts. Kind: wire. Confidence: medium.
The packets that no run makes are in section 11.

### TR771-PLAY-002: Level events

- **Observer:** a player.
- **Behavior:** the data of the level event 1010, a jukebox starts, is the registry id of the song
  in `minecraft:jukebox_song`. This registry keeps its ids (TR771-CFG-002), so the data does not
  change. The data 0 stops the song.
- **Behavior:** the data of the level events that hold a block state id keeps its value, because
  `blocks.json` is equal.
- **Behavior:** each other level event does not change.
- **Experiment, jukebox capture:** a jukebox with the new disc gives `level_event` 1010 with the
  registry id of the new song in 1.21.8. A jukebox with the disc 13 gives 1010 with the id of the
  song `minecraft:13` in 1.21.6. The two ids are the ids of the entries in the registry data of
  the same server.

Provenance: `black_box_confirmed` (jukebox capture) for the events 1010, `design` for the rest.
Kind: semantic. Confidence: high.

### TR771-PLAY-003: Explosion

- **Observer:** the 1.21.6 client.
- **Behavior:** `explode` holds a particle, a sound holder and a list of weighted particles for
  blocks. The ids of particles are equal in both versions. The sound holder maps by TR771-SUB-002,
  and the id of a registered sound maps by a join by key. A particle with an item maps by
  TR771-SUB-007.
- **Experiment, server capture:** `explode` has the same length in both versions, and only the
  registry id of the sound differs.

Provenance: `black_box_confirmed` (server capture) for the length, `design` for the map. Kind:
wire. Confidence: medium.

---

## 6. Entities

### TR771-ENT-001: Painting variants

- **Observer:** the 1.21.6 client and a player.
- **Behavior:** a painting entity holds the variant as a holder of `minecraft:painting_variant`.
  This registry is synchronized, so the id of the variant does not change (TR771-CFG-002). The
  down hop keeps the new painting.
- **Result for a player:** the 1.21.6 client has no texture for the new painting in its jar. The
  texture name is `dennis`, and the folder of paintings in the client jar has no such file. The look
  of the painting in the client is not observed (section 11). The client stays in the session.
- **Experiment, client join:** the 1.21.6 client stays in the session with a painting of the new
  variant in the world.
- **Experiment, client jars:** the folder of painting textures of the 1.21.6 client jar has no file
  `dennis.png`. The file `en_us.json` has no key of the new painting.

Provenance: `black_box_confirmed` (client join, client jars) for the stay and the missing assets,
`design` for the choice to keep the entry. Reason: the entry in the registry must keep its place so
that each id of a synchronized registry stays the same on both sides. A removed entry would shift
the ids of the entries after it. Kind: semantic. Confidence: medium.

---

## 8. Serverbound

### TR771-SB-001: Item stacks from the client

- **Observer:** a player in creative mode.
- **Behavior:** as TR777-SB-002, with 1.21.6 and 1.21.8 in place of 26.3 and 26.4. Each key of
  1.21.6 in `minecraft:item` and `minecraft:sound_event` is also a key of 1.21.8. The up hop maps
  the ids by a join by key. It keeps each patch.
- **Components:** no component changes its form. A substitute stays the 1.21.6 item. The up hop does
  not change a disc 13 with the song `minecraft:lava_chicken` into the new disc.
- **Result for a player:** a creative player moves the substitute of the new disc. The server then
  holds `minecraft:music_disc_13` with the song `minecraft:lava_chicken` and the rarity `rare`.
  Players of 1.21.8 see that disc, not the new disc.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/772/registries.json`,
`assets/mcrs/protocol_translation/771/registries.json`) for the keys, `design` for the stack.
Reason: the up hop cannot know that a disc 13 with this patch came from the new disc, because a
player can make the same stack. Kind: wire. Confidence: high.

### TR771-SB-002: Hashed stacks of a container click

- **Observer:** a player.
- **Behavior:** the up hop changes each claim as `translation-claims.md`, TRC-CLM-002 to
  TRC-CLM-004, states. It maps the item id and each component type id by a join by key, from
  1.21.6 to 1.21.8. It keeps each hash and each count.
- **Equal types:** `minecraft:data_component_type` has the same keys in the same order in both
  versions. The hop treats no type as unsafe (TRC-HOP-001). No run compares the hashes (section 11).
- **Hashes that differ:** the down hop changes the stack of the new disc. The 1.21.6 claim has the
  item id of the disc 13 and the patch of TR771-SUB-004. The 1.21.8 server holds the new disc. The
  claim does not match, with the result of TRC-CLM-005. The server sends the slot again. These
  claims are never a false match. The same applies to a stack that TR771-SUB-011 changes.
- **Never-matching claim:** the up hop sends it only when it cannot map an id of the claim
  (TRC-CLM-003). In this hop, each id of a 1.21.6 claim maps.

Provenance: `black_box_confirmed` (`assets/mcrs/protocol_translation/772/registries.json`,
`assets/mcrs/protocol_translation/771/registries.json`) for the component types, `design` for the
claim. Reason: a kept hash that differs has the result of a never-matching claim, and it never
gives a false match. Kind: semantic. Confidence: medium.

### TR771-SB-003: Answer of known packs

- **Observer:** the 1.21.8 server, the 1.21.6 client and a user of the library.
- **Layout:** `select_known_packs` of CONFIGURATION has the same layout in both versions. It has a
  VarInt count, and then the namespace, the id and the version of each pack.
- **Behavior:** the up hop writes the answer by `translation-777.md`, TR777-CFG-001. The core pack of
  `1.21.6` becomes the core packs of `1.21.7` and `1.21.8`. A core pack of another version goes away.
- **Count:** each pack that goes away adds 1 to `pruned` (`translation-777.md`, TR777-GEN-004).

Provenance: `design`. Reason: TR777-CFG-001 gives the change of the version. Kind: wire. Confidence:
medium.

### TR771-SB-004: Packets with the same body

- **Observer:** the 1.21.8 server.
- **Behavior:** each serverbound packet that no rule of this section names keeps its body. Its ids
  of static registries map by a join by key, from 1.21.6 to 1.21.8.
- **Experiment, packet sweeps:** the bot sends these serverbound packets in both versions:
  the packets `accept_teleportation`, `chat`, `chunk_batch_received`, `client_command`,
  `client_information`, `command_suggestion`, `debug_sample_subscription`, `entity_tag_query`,
  `keep_alive`, `move_player_pos_rot`, `ping_request`, `player_action`, `player_loaded`,
  `seen_advancements`, `set_carried_item`, `swing`, `use_item` and `use_item_on` of PLAY, and
  `finish_configuration` and `select_known_packs` of CONFIGURATION. The set of body lengths of each
  is equal in both versions.

Provenance: `black_box_confirmed` (packet sweeps) for the packets of the experiment. Reason: the
two packet tables are equal, and only the registries of TR771-GEN-002 differ. Kind: wire.
Confidence: medium. The packets that no run makes are in section 11.

---

## 9. Degradations

Each row is a result that a 1.21.6 player sees, and the rule that states it.

| Result | Rule |
|--------|------|
| the new disc has the name, the model and the tooltip of the disc 13, with the rarity `rare` | TR771-SUB-001, TR771-SUB-004 |
| the tooltip and the "now playing" message of the new disc show the key `jukebox_song.minecraft.lava_chicken` | TR771-SUB-004 |
| a text shows the key of the name of the new disc, and its hover shows the disc 13 | TR771-SUB-009 |
| the new painting has no texture and no text in the 1.21.6 client | TR771-ENT-001 |
| a creative player who moves the new disc puts a disc 13 with the new song on the server | TR771-SB-001 |
| a click on a stack of the new disc makes the server send the slot again | TR771-SB-002 |
| a click on a stack whose predicate names the new disc makes the server send the slot again | TR771-SUB-011, TR771-SB-002 |

---

## 10. Intentional deviations

None.

## 11. Unresolved

- **Look of the new painting.** The 1.21.6 client stays in the session with a painting of the new
  variant. No experiment shows what the client draws for it. TR771-ENT-001 keeps the entry, and it
  does not depend on the answer.
- **Packets that no run makes.** The runs make no packet of the lists below in both releases, so
  the layouts of these packets are not compared. The packet tables are equal (TR771-GEN-001), and
  the registries that differ are in section 3. Until a run shows a difference, the rule for each
  such packet is the rule of TR771-PLAY-001 or TR771-SB-004, with the maps of section 3 for the
  item stacks and the sounds that it holds.
  - CONFIGURATION, clientbound: `cookie_request`, `disconnect`, `keep_alive`, `ping`,
    `reset_chat`, `resource_pack_pop`, `resource_pack_push`, `store_cookie`, `transfer`,
    `custom_report_details`, `server_links`, `clear_dialog` and `show_dialog`.
  - CONFIGURATION, serverbound: `client_information`, `cookie_response`, `custom_payload`,
    `keep_alive`, `pong`, `resource_pack` and `custom_click_action`.
  - LOGIN, clientbound: `login_disconnect`, `hello`, `login_compression`, `custom_query` and
    `cookie_request`.
  - LOGIN, serverbound: `key`, `custom_query_answer` and `cookie_response`.
  - STATUS: `status_response`, `pong_response`, `status_request` and `ping_request`.
  - PLAY, clientbound: `block_destruction`, `block_event`, `cookie_request`,
    `custom_chat_completions`, `custom_payload`, `delete_chat`, `disconnect`, `horse_screen_open`,
    `merchant_offers`, `move_minecart_along_track`, `move_vehicle`, `ping`, `place_ghost_recipe`,
    `player_info_remove`, `resource_pack_pop`, `resource_pack_push`, `set_chunk_cache_radius`,
    `set_player_inventory`, `set_simulation_distance`, `start_configuration`, `store_cookie`,
    `tab_list`, `take_item_entity`, `teleport_entity`, `test_instance_block_status`,
    `projectile_power`, `custom_report_details` and `server_links`.
  - PLAY, serverbound: `block_entity_tag_query`, `bundle_item_selected`, `change_difficulty`,
    `change_game_mode`, `chat_ack`, `chat_command`, `chat_command_signed`, `chat_session_update`,
    `client_tick_end`, `configuration_acknowledged`, `container_button_click`, `container_click`,
    `container_close`, `container_slot_state_changed`, `cookie_response`, `custom_payload`,
    `edit_book`, `interact`, `jigsaw_generate`, `lock_difficulty`, `move_player_pos`,
    `move_player_rot`, `move_player_status_only`, `move_vehicle`, `paddle_boat`,
    `pick_item_from_block`, `pick_item_from_entity`, `place_recipe`, `player_abilities`,
    `player_command`, `player_input`, `pong`, `recipe_book_change_settings`,
    `recipe_book_seen_recipe`, `rename_item`, `resource_pack`, `select_trade`, `set_beacon`,
    `set_command_block`, `set_command_minecart`, `set_creative_mode_slot`, `set_jigsaw_block`,
    `set_structure_block`, `set_test_block`, `sign_update`, `teleport_to_entity`,
    `test_instance_block_action` and `custom_click_action`.
- **Hash values of a claim.** No run compares the hash of a component between the two versions.
  TR771-SB-002 assumes the same hash for each component type of both versions. A run with
  `container_click` of each release can check this.
- **Recipe, particle and text carriers.** TR771-SUB-006, TR771-SUB-007 and TR771-SUB-010 name the
  packets by the layout of 1.21.8. No run puts the new disc in `update_recipes`, `recipe_book_add`,
  `place_ghost_recipe`, `level_particles`, `merchant_offers` and `update_advancements`.
- **LOGIN of protocol 771.** `login.md` states a server that rejects the protocol version 771. A
  server that accepts a client of this protocol needs an update of that document.
