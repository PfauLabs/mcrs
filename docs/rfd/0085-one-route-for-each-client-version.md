# RFD 85: One route for each client version

- Authors: andreypfau
- State: published
- Labels: protocol, translation, performance, memory
- Amends: RFD 59, sections "The path of a frame", "What the copies share", "State of a hop" and "Rule 1".
  RFD 59, section on the prepared configuration: which data a translated client gets.
  RFD 65: the engine gets a plan for a whole route beside the rules of one hop.

This RFD says how the translator joins the rules of the hops before the first packet arrives, and
what each connection keeps in memory. Read it before you change `RouteTable`, `Stops`, `ChunkPlan`,
`EntityDataPlan`, `HopStates` or the session facts.

## Terms

- **Route**: the hops from the native protocol to the protocol of one client, in order.
- **Stop**: a hop that has a rule for a packet. Each other hop changes only the packet id.
- **Plan**: a table that holds the result of all hops of a route for one kind of packet.
- **Plain value**: a value of entity data that no hop rewrites, for example a number or a flag.

## Problem

A client of protocol 769 has nine hops. Before this RFD, each packet went through each hop. Most
hops only gave the packet a new id. A chunk was rebuilt by each hop that changes blocks, so the
translator unpacked and packed the same sections many times.

Each connection also held data that is the same for each connection, or that no hop needed yet. A
profile of a server with 2000 players showed about 6.6 KB for each player.

## Determination

### The route table

`RouteTable` belongs to one client version. `Selector` bakes it once, and each session of the
version holds the same `Baked` value.

1. **Stops.** For each position in the route and each packet id, a table gives the next stop and
   the packet id at that stop. The chain goes from stop to stop. A packet without a stop gets its
   final id from one table read.
2. **Chunks.** Each hop states its chunk differences as data, in `ChunkRules`. `ChunkPlan` joins
   them into one block state table, one direct width and one form of the section. The translator
   writes the chunk once.
3. **Entity data.** Each hop states how it moves an index of an entity type, in `EntityDataRules`.
   `EntityDataPlan` joins the indices and the serializer ids of the route. The translator writes a
   packet of plain values once. A packet with another value goes through the hops, as before.
   A hop whose state must see entity data says so with `holds`, and the packet then goes through
   the hops.

The rules of a hop stay the only description of that hop. A plan is derived from them. No person
writes a table for a pair of versions.

### The memory of a connection

1. **Route data is not session data.** The packet ids that change the phase or the level are in
   `RouteTable`, not in each of the three copies of the session.
2. **The state of a hop exists on demand.** `HopStates` keeps a box for a hop only after a rule
   changes the default state. A clone does not copy a default state.
3. **A repeated value is compared by its fingerprint.** Hop 772 must know if the skin of an NPC
   changed. It keeps the length and a 64-bit hash of the last skin that it sent, not the skin. A
   skin that waits for its packet is kept in full.
4. **Lists of small values are one buffer.** The registry names and the entity data of an NPC are
   each one buffer of encoded entries, not one allocation for each entry.
5. **The registry names have one buffer for each version.** The queue gives them to the writer as
   one `Bytes` value, beside the packets. The writer copies of all connections that join with one
   prepared configuration keep the same buffer.
6. **The entity types are a sorted list.** A lookup is a binary search.

The scratch buffers stay as they are. They belong to a worker, not to a player, and each tick uses
them. To release them after a tick means to allocate them in the next tick.

### The core pack of the client

The server does not send the data of a registry entry that the client has in its own core pack.
Before this decision only a native client had this. An older client got the data of each entry.

1. **The offer.** The route replaces the native core pack in the offer by the core pack of each
   release of the client protocol. The answer goes back to the native core pack. The rule belongs to
   the route and not to a hop, because no version between the two ends has a part in it.
2. **The data.** The configuration is translated with all data. At the end the translator removes the
   data of an entry when two facts are true. The server sends that entry by reference to a native
   client, and no hop of the route adds the entry to the core pack.
3. **The added entries.** `core_entries.json` lists the core entries of each version. The generator
   compares two adjacent versions and writes the added names in the schema table.
4. **An entry that a data pack changes** has data in the native form, so an old client gets it also.

The client uses the values of its own version for an entry without data. This is the
intention: the values of an unchanged entry differ between versions only where the game changed it.

A proxy does not have the data of the entries, so it cannot fill the entries that the client lacks.
For this reason the rule is off by default, and the answer of the client is then empty. The server
plugin `ServerNetworkPlugin` sets it on for each selector that it gets, because the server has all data.

A server that sets the rule on must send its registries through `PreparedConfiguration`. Only that
path removes the data.

## The short update tags packet

Each join sends the update tags packet, and the client reads only a part of its tags. A server can
send a short packet (`docs/spec/registry.md`, REG-NET-013 and REG-NET-014). The setting is off by
default, because a player can see some differences (REG-DEV-005).

- A generated table holds the tags that each release reads. The generator makes it from the core
  data of the release and from the client list. No code holds a list of tags.
- The server filters the packet after the translation, in the form of the release of the client.
  The source packet stays full, because the hops derive tags from it.
- The server writes each set of items in an item component as a member list. One encoded stack goes
  to clients with different protocols, so it cannot depend on the tags of one client.
- One value in the network plugin controls the filter and the member lists. Thus the two cannot
  disagree.
- A client of a release outside the client list receives the full packet.

## What is known

The old and the new code translated the same packets: 1 324 962 results over nine versions and both
directions, with random and damaged bodies. They were equal, with this exception:

- **A damaged chunk.** From protocol 775 to 769, a chunk with a cell outside its palette is no longer
  refused by hop 775. The cell goes to the client unchanged, as on the routes to 777 and 776. Some
  damaged chunks also give the error `Malformed` where they gave `Internal`. The server does not write
  such a chunk.

Instructions for one packet, before and after:

| Packet | 777 | 773 | 769 |
|---|---|---|---|
| `set_health` | 1942 → 719 | 6356 → 719 | 10662 → 719 |
| `level_chunk_with_light` | 41739 → 19219 | 250244 → 22065 | 357428 → 28059 |
| `container_set_content` | 22547 → 4502 | 112218 → 17628 | 197364 → 31106 |
| `set_entity_data` | 2595 → 1244 | 8701 → 1288 | 15348 → 1344 |
| `add_entity` | 2929 → 2619 | 8665 → 7616 | 16323 → 13441 |
| `sound` | 2934 → 2876 | 11963 → 10825 | 19732 → 17863 |

Live bytes for one connection with 40 entities and 4 NPCs, rounded to the size classes of the
allocator:

| Part | 777 | 773 | 772 | 769 |
|---|---|---|---|---|
| sessions | 3840 → 1344 | 3840 → 1344 | 3840 → 1344 | 3840 → 1344 |
| registry facts and hop states of the configuration | 64 → 0 | 376 → 409 | 376 → 409 | 3192 → 409 |
| world facts and hop states | 64 → 64 | 64 → 256 | 64 → 336 | 64 → 336 |
| entity types | 640 → 512 | 640 → 512 | 640 → 512 | 640 → 512 |
| NPCs | 0 | 0 | 6976 → 832 | 6976 → 832 |
| total | 4608 → 1920 | 4920 → 2521 | 11896 → 3433 | 14712 → 3433 |

Bytes on the wire of the whole configuration, compressed, with the vanilla data packs. The registry
column is the part of the registry packets. The tags take most of the rest, 15 to 16.5 KB:

| Client | Configuration | Registries |
|---|---|---|
| 777 | 39477 → 23952 | 22992 → 7467 |
| 776 | 35037 → 21934 | 19089 → 5986 |
| 775 | 33092 → 21235 | 17257 → 5356 |
| 774 | 32112 → 20923 | 16192 → 5000 |
| 773 | 30040 → 20948 | 14170 → 5053 |
| 772 | 29781 → 20688 | 14170 → 5053 |
| 769 | 27839 → 19789 | 12330 → 4278 |

The vanilla clients of the protocols 769 to 777 joined and stayed in the world with this configuration.

## What is not done

- Item stacks, texts, recipes and commands still go from stop to stop. Packets such as `add_entity`,
  `sound`, `recipe_book_add` and `player_info_update` gain at most 20 %.
- A connection that does not use the prepared configuration keeps its own registry names. This is a
  join with another compression threshold, or a join after a registry of a plugin.

## Options not chosen

- **Machine code made at run time.** The cost was repeated work, not slow code. Tables remove the
  repeated work. Generated machine code needs memory that is writable and executable, and a second
  test path.
- **Code generated for each version.** Nine versions give nine copies of each packet rule in the
  binary. The tables give the same single pass from the rules that exist.
- **An encoder of the typed packet for each version.** RFD 59 refuses it: a game system would know
  versions, and a proxy has no typed packet.
- **The full skin in memory.** It is about 1.2 KB for each NPC and each player. Two different skins
  with the same length and hash would leave an old skin on the screen of the client. The chance is
  about 1 in 2^64 for each change.

## What would reopen this

- A profile where item stacks or texts take most of the time of the translator.
- A hop whose chunk or entity data difference does not fit `ChunkRules` or `EntityDataRules`.

## Objections

- **Two paths for entity data.** The plan and the hops both translate plain values. The rule of each
  hop is one function that both paths call, so an index has one source. It stands until all values
  fit the plan.

## References

- RFD 59: Versions and protocol compatibility.
- RFD 60: Network seams for protocol translation.
- RFD 65: Hops as rules over a shared engine.
