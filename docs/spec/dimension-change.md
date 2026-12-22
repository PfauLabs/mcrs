# Dimension change: behavioural specification

| Field | Value |
|-------|-------|
| Packets | PLAY, clientbound: `respawn` 85, `change_difficulty` 11, `entity_event` 35, `commands` 17, `player_position` 74, `set_chunk_cache_center` 97, `player_abilities` 66, `initialize_border` 45, `set_time` 116, `set_default_spawn_position` 100, `game_event` 40, `ticking_state` 131, `ticking_step` 132, `container_set_content` 19, `set_held_slot` 108, `update_mob_effect` 136, `post_effects` 84, `set_health` 107, `set_experience` 106, `remove_entities` 79, `waypoint` 142, `system_chat` 125, `chunk_batch_start` 13, `add_entity` 1, `set_entity_data` 102, `set_camera` 96, `update_advancements` 134 |

Version: see `assets/minecraft/version.json`. Source of the packet ids:
`assets/mcrs/reports/packets.json`.

This document states what occurs when a teleport moves an entity from one dimension to another.
It states the packets that a player receives, in order, what other players observe, and what
the server changes. The `teleport` command uses these rules (`command-teleport.md`,
CMD-TP-005). It does not state portals, the respawn after death or the end credits. DIM-CHG-010
states the level packets, which a join and a respawn also send. It does not prescribe an
architecture.

## 0. Conventions

### 0.1 Terms

- **Teleport**: a move of an entity to a destination: a dimension, a position, a yaw, a pitch
  and a relative set.
- **Relative set**: as `command-teleport.md`, CMD-TP-006, defines it.
- **Old dimension**: the dimension of the entity before the teleport.
- **New dimension**: the destination dimension of the teleport.
- **Dimension change**: a teleport whose new dimension is not the old dimension.
- **Mover**: the entity that a dimension change moves.
- **Observer**: a player other than the mover.
- **Camera**: the entity through which a player sees the world. A spectator can take another
  entity as its camera.
- **Network id**: the integer id of an entity on the wire.
- **Level packets**: the packets that tell a player the state of the dimension that it enters.
  DIM-CHG-010 gives their content and order.
- Provenance labels: `registry.md`, section 0.3. ID prefix: `DIM-CHG`. The experiments are in
  section 3.

---

## 1. A player that changes dimension

### DIM-CHG-001: The player stays the same entity

- **Inputs:** a player mover, a destination.
- **Behavior:** the mover keeps its network id, its UUID, its inventory, its game mode, its
  attributes, its abilities with the two speeds, its active effects, its experience, its health and
  its food. The base value of `movement_speed` is one of these attributes: the server does not set
  it from the walking speed (`player-death.md`, PLD-RST-006). The server does not
  make a new player. The player list of the server does not change, and its order does not
  change.
- **Postconditions:**
  - The mover is in the player list of the new dimension. It is at the end of that list
    (`argument-entity.md`, ARG-ENT-DEV-007). It is no longer in the list of the old dimension.
  - A command that holds the mover as its source entity still holds it after the change.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIM-CHG-E1: after the move, `entity_event` of DIM-CHG-003 carries the network id of
the login. `list` gives the same order before and after. In the Nether, `@a` gives the mover
first and `Obs`, which arrives later, after it; after `Obs` leaves and arrives again, the order
is the same. The rule for a command that holds the mover is `design`: the mover is the same
entity.

### DIM-CHG-002: Changes before the packets

- **Behavior:** before the server sends the packets of DIM-CHG-003:
  1. A player that sleeps wakes up.
  2. When the camera of the player is another entity, the camera becomes the player. Before
     `respawn`, the player then receives `player_position` with a new teleport id and its own
     position in the old dimension. Next it receives `set_camera` with its own network id. When the
     camera of the player is the player, the server sends neither packet.
  3. The player leaves its vehicle. The vehicle stays in the old dimension.
  4. Each passenger of the player dismounts. The passengers stay in the old dimension.

Provenance: `source_suggested_black_box_confirmed` for items 2 and 3. Kind: semantic. Confidence:
high. Experiment DIM-CHG-E1, part 5: the boat stays in the Overworld with no passenger, and the
player is in the Nether. Experiment DIM-CHG-E2, part 3: the spectator mover receives `set_camera`
with the pig. Directly before `respawn`, it later receives `player_position` at its own position
and `set_camera` with its own id. The moves of parts 1 and 2, with the player as the camera, have
no `set_camera` and no `player_position` before `respawn`. Items 1 and 4 are `design`: a bed and a
passenger do not move with the player. A command cannot put a passenger on a player (`ride` fails
with `commands.ride.mount.failure.cant_ride_players`).

### DIM-CHG-003: Packets to the player, in order

- **Behavior** (kind: wire): the mover receives these packets in one tick. Steps 1 to 18 arrive
  in the order of the table, except step 2 and step 5. Step 2 comes after step 1. Step 5 follows
  the conditions below. The position of these two steps against the other steps is free.

| Step | Packet | Content |
|------|--------|---------|
| 1 | `respawn` | DIM-CHG-004 |
| 2 | `change_difficulty` | the world difficulty and the lock, as `difficulty.md`, DIFF-WIRE-002 states |
| 3 | `entity_event` | the network id of the mover, and the event `24 + p`. `p` is the permission level of the player, from 0 to 4 |
| 4 | `commands` | the command tree for the player (`commands-packet.md`) |
| 5 | `player_position` | a new teleport id, and the position, velocity, rotation and relative set of the teleport |
| 6 | `set_chunk_cache_center` | the chunk that contains the new position |
| 7 | `player_abilities` | the abilities of the player (`command-gamemode.md`, CMD-GM-008) |
| 8 | `initialize_border` | the world border of the new dimension |
| 9 | `set_time` | the game time and the state of every clock (`command-time.md`) |
| 10 | `set_default_spawn_position` | the respawn data of the new dimension |
| 11 | `game_event` × 3 | only in the rain case of DIM-CHG-010: event 1 (start rain) with 0; event 7 (rain level change) with the rain strength; event 8 (thunder level change) with the thunder strength (DIM-CHG-010) |
| 12 | `game_event` | event 13 (start of the chunk load) with 0 |
| 13 | `ticking_state` | the tick rate and the frozen flag of the server |
| 14 | `ticking_step` | the frozen ticks that remain |
| 15 | `container_set_content` | the inventory menu of the player, with the carried item |
| 16 | `set_held_slot` | the selected hotbar slot |
| 17 | `update_mob_effect` × n | one packet for each active effect of the player, without the blend flag |
| 18 | `post_effects` | the list of post effects of the player |

- Step 2 carries the fields of `difficulty.md`, DIFF-WIRE-001. Its only requirement is
  DIFF-WIRE-002, condition 2: the mover receives a `change_difficulty` after step 1, in the same
  tick. The number of these packets and their position against the other packets of the tick
  are unspecified (DIFF-WIRE-002). The last `change_difficulty` of the tick carries the values
  of the end of the tick.
- Steps 8 to 14 are the level packets of DIM-CHG-010, for the new dimension. They keep the order
  of DIM-CHG-010.
- Step 5 has no fixed position in the table. Only these conditions apply to it
  (`movement-checks.md`, MVC-PKT-013):
  1. Step 5 comes after step 1. A `player_position` before `respawn` changes the old local
     player, and the new local player does not get that position.
  2. Step 5 comes before step 12. After step 12, the load of MVC-PKT-012 can end in the next
     client tick. The first tick of the player then reads the position.
  3. Against the other steps, and against the chunks and the entities of the new dimension, the
     position of step 5 is free.
- **Postconditions:**
  - After step 4 and before step 6, the mover can receive `remove_entities` for the entities of the
    old dimension (DIM-CHG-007). It can also receive `waypoint` packets that untrack the
    waypoints of the old dimension.
  - Between step 6 and step 7, the mover can receive `waypoint` packets that track the waypoints
    of the new dimension. It can also receive the `system_chat` of an advancement that the change
    completes (DIM-CHG-005).
  - After step 18, in the same tick, the mover receives the feedback of the command when the mover
    gets one. Then it receives the chunks of the new dimension (DIM-CHG-007), and then the spawn
    packets of the entities of the new dimension. A change without a command, or a command whose
    feedback does not go to the mover, sends no feedback there.
  - On its next tick, the mover receives `set_health` and `set_experience`, also when the
    values did not change. The server sends them because a dimension change marks the sent
    values as unknown. The mover also receives `update_advancements`.
  - The server does not send `forget_level_chunk` for the chunks of the old dimension. The
    client drops them when it reads `respawn`.
  - The packets of these postconditions are of the kind unspecified for their count. A parity
    test compares steps 1, 3, 4 and 6 to 18 by the order of the table, and the
    position of each group against these steps. It compares step 2 only by the conditions of
    DIFF-WIRE-002, and step 5 only by the conditions above.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high.

Experiment DIM-CHG-E1, parts 1, 4 and 5: steps 1 to 18 arrive in one tick, in this order in the
experiment, with one `update_mob_effect` for the effect `speed`. The packet of step 2 is `03 00`,
directly after step 1. Step 3 is the event 28 for the permission level 4. Step 13 is the rate 20.0
and not frozen, and step 14 is 0. Part 4 adds the three `game_event` packets of step 11 in the
rain. The groups of the postconditions arrive at the stated places, and no `forget_level_chunk`
arrives.

Experiment DIM-CHG-E2: with no effect, step 17 is absent. Step 2 has no fixed position, because
the client takes only the difficulty and the lock from it, and no other step reads these values.
The `respawn` of step 1 sets the lock of the client to false, so the rule keeps step 2 after step
1 (DIFF-WIRE-002).

The free position of step 5 is `source_suggested`. When the client applies a packet of steps 2 to
4 and 6 to 11, it does not read the position of the local player. The client does not tick its
player before the load ends (MVC-PKT-012). Experiment E33 of `movement-checks.md` tests the order
of step 5 and step 12.

### DIM-CHG-004: The `respawn` packet

- **Behavior** (kind: wire): the fields are in this order:

| Field | Type | Value |
|-------|------|-------|
| dimension type | VarInt | the network id of the dimension type of the new dimension, in the synchronized registry `minecraft:dimension_type` |
| dimension | Identifier | the identifier of the new dimension |
| game mode | VarInt | the id of the game mode of the player |
| previous game mode | VarInt | 0 when the player has no previous game mode; otherwise the id of that mode plus 1 |
| flat | Boolean | true when the world is a flat world |
| last death location | optional | a Boolean; when true, then the Identifier of the dimension and the block position of the last death |
| portal cooldown | VarInt | the portal cooldown of the player, in ticks |
| sea level | VarInt | the sea level of the new dimension |
| data to keep | Byte | `3` |

- The game mode ids are `survival` 0, `creative` 1, `adventure` 2 and `spectator` 3.
- The data to keep has two bits. `0x01` tells the client to keep the attribute modifiers.
  `0x02` tells the client to keep the entity data of the player. A dimension change sets both.
- **Postconditions** (kind: client agreement): the client drops its old world. It makes a new
  world for the dimension and dimension type of the packet. It keeps its local player, with the
  attribute modifiers and the entity data. It then waits for chunks
  (DIM-CHG-007).
- **Edge cases:** the fields before the data to keep are the same fields, in the same order, as
  the spawn information of the `login` packet of the PLAY state.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high. Experiment
DIM-CHG-E1: the Nether `respawn` has the dimension type 3 and `minecraft:the_nether`. It has the
game mode 1, the previous game mode 0, flat true and no death location. It has the cooldown 0, the
sea level 32 and the data to keep 3. The Overworld `respawn` has the type 0 and the sea level -63.
The spectator of part 5 receives the game mode 3 and the previous game mode 2.

### DIM-CHG-005: State that the dimension change sets

- **Behavior:**
  - The player stops the use of its item. On the next tick, the mover and the observers in the
    new dimension receive `set_entity_data` that clears the use. A spawn packet of the change
    tick can still carry the use; that value is of the kind unspecified.
  - When the old dimension is `minecraft:overworld` and the new dimension is
    `minecraft:the_nether`, the server notes the old position as the Nether entry position.
  - The criterion trigger `minecraft:changed_dimension` fires with the old and the new
    dimension.
  - When the old dimension is `minecraft:the_nether`, the new dimension is
    `minecraft:overworld`, and a Nether entry position exists, the trigger
    `minecraft:nether_travel` fires with that position.
  - When the new dimension is not `minecraft:the_nether`, the Nether entry position is cleared.
  - The head yaw of the player becomes its final yaw, as in the same dimension
    (`command-teleport.md`, CMD-TP-005).
- **Postconditions:** a teleport does not start a new wait for the client to load. The server
  does not wait for the `player_loaded` packet after a dimension change by teleport.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIM-CHG-E1, part 1: `minecraft:story/enter_the_nether` becomes done. Experiment
DIM-CHG-E2: part 1 shows the end of the use of a shield and the head yaw 90 in the spawn of the
mover. Part 2 shows the Nether entry position. A return through the End to the Overworld
7100 blocks away gives no `minecraft:nether/fast_travel`. A return after a direct entry gives
it. The wait for `player_loaded` is `design`: the bot of the experiment never sends that
packet, and the server sends the packets of DIM-CHG-003 to it.

### DIM-CHG-006: What observers see

- **Behavior:**
  - Each observer in the old dimension that saw the mover receives `remove_entities` with the
    network id of the mover.
  - Each observer in the new dimension that is in range receives the spawn packets of the mover,
    as for any entity that enters its range.
  - No observer receives `player_info_update` because of the dimension change. The mover stays
    in the tab list of every player.
- **Postconditions:** the server moves the mover from the entity tracking of the old dimension
  to that of the new dimension in the same tick.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIM-CHG-E1, part 1: `Obs` in the Overworld receives `remove_entities` with the id of
the mover and no `player_info_update`. Experiment DIM-CHG-E2, part 1: `Obs` in the Nether
receives `add_entity` of the mover in the change tick.

### DIM-CHG-007: Chunks and entities of the new dimension

- **Behavior:**
  - The view of the mover in the new dimension starts empty. The server then sends the chunks
    around the new position, with the same rules as for a player that joins. The view distance
    does not change.
  - The server loads and generates the chunks of the new dimension as for a player that
    joins. A chunk that is not loaded does not stop the teleport.
  - The mover receives the spawn packets of the entities of the new dimension that are in its
    range.
  - The server stops the tracking of each entity of the old dimension for the mover.
- **Postconditions:**
  - In the reference, the mover also receives one `remove_entities` for each entity of the old
    dimension that it saw. The client has already dropped those entities when it read
    `respawn`. These packets are of the kind unspecified: an implementation can send them or
    not, and a parity test must not compare them.
  - The client shows its load screen after event 13 of `game_event`. It hides the screen when
    it has the chunk at its position (`client-title-screen.md`).

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIM-CHG-E1: the chunks arrive in a batch after step 18, and the spawn packets of
the Nether pig follow. Experiment DIM-CHG-E2, part 2: the first move to the End, which no
player has loaded, succeeds at once, and its chunks arrive in the same way. The screen of the
client is a client agreement of `client-title-screen.md`.

### DIM-CHG-008: Spectators that watch the mover

- **Behavior:** after the mover arrives, each player of the old dimension whose camera is the
  mover gets the same teleport. That player changes dimension with these rules. Then its camera
  becomes itself.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIM-CHG-E1, part 5: `Obs` spectates the mover. `Obs` receives the packets of
DIM-CHG-003 for the Nether, a second `player_position`, and `set_camera` with its own id. It
ends at `0.5 64 0.5`.

### DIM-CHG-010: The level packets

- **Inputs:** a player and a target dimension.
- **Behavior:** the server must send the level packets to the player in this order, in one tick:

| Step | Packet | Content |
|------|--------|---------|
| 1 | `initialize_border` | the world border of the target dimension (`world-border.md`) |
| 2 | `set_time` | the game time and the state of every clock (`command-time.md`, CMD-TIME-009) |
| 3 | `set_default_spawn_position` | the respawn data of the target dimension |
| 4 | `game_event` | event 1 (start rain) with 0. Only in the rain case |
| 5 | `game_event` | event 7 (rain level change) with the rain strength of the target dimension. Only in the rain case |
| 6 | `game_event` | event 8 (thunder level change) with the thunder strength of the target dimension (DIM-CHG-DEV-001). Only in the rain case |
| 7 | `game_event` | event 13 (start of the chunk load) with 0 |
| 8 | `ticking_state` | the tick rate and the frozen flag of the server (`command-tick.md`, CMD-TICK-013) |
| 9 | `ticking_step` | the frozen ticks that remain |

- **Rain case:** it rains in the target dimension (`command-weather.md`, section 0). The rain flag
  of the weather state does not decide the rain case. Thus a dimension that is not a weather
  dimension never gets steps 4 to 6.
- **Values:** the rain strength and the thunder strength are the values of the target dimension
  at the time of the send (`command-weather.md`, CMD-W-003). While a strength moves, the value
  can be between 0 and 1. In the rain case with the thunder strength 0, step 6 carries 0.
- **Occasions:** the server must send the level packets on each of these occasions:
  1. A join. The target dimension is the dimension of the player. The level packets come after
     `player_position` and the `player_info_update` packets of the join. They come before
     `update_mob_effect`, `post_effects` and `container_set_content` of the join.
  2. A dimension change. The target dimension is the new dimension (DIM-CHG-003, steps 8 to 14).
  3. A respawn (`player-death.md`, PLD-NET-001, step 8). The target dimension is the respawn
     dimension, also when it is the dimension of the player before the respawn.
- **Postconditions:** on each occasion, steps 4 to 6 must come before event 13 of step 7.

Provenance: `source_suggested_black_box_confirmed` for the order on a dimension change
(DIM-CHG-E1, parts 1 and 4); `source_suggested` for the rain case, the values, the join and the
respawn. Kind: wire for the order and the content; semantic for the rain case; deviation for the
value of step 6 (DIM-CHG-DEV-001). Confidence: high.

---

## 2. An entity that is not a player

### DIM-CHG-009: A new entity replaces the mover

- **Inputs:** a mover that is not a player, a destination.
- **Behavior:**
  1. The mover leaves its vehicle.
  2. Each passenger of the mover dismounts. Each passenger gets its own teleport to the new
     dimension, with the same offset to the mover and the same rotation difference.
  3. The server makes a new entity of the type of the mover in the new dimension. If the type
     cannot exist there, the teleport fails, and the mover stays.
  4. The new entity copies the data of the mover, the UUID included. It gets a new network id.
  5. The server removes the mover from the old dimension. It adds the new entity at the
     destination.
  6. Each passenger that arrived mounts the new entity.
  7. Spectators that watch the mover follow, as DIM-CHG-008 states.
- **Postconditions:**
  - Observers in the old dimension receive `remove_entities` for the old network id. Observers
    in the new dimension in range receive the spawn packets of the new entity.
  - A command that holds the mover as its source entity still holds the removed mover, not the
    new entity.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIM-CHG-E1, part 3: the pig in the Nether has the same UUID and a new network id.
Experiment DIM-CHG-E2, part 4: after the move, the chicken that rides a pig is in the Nether,
and it rides the pig there. No chicken stays in the Overworld. The failure for a type that
cannot exist in the new dimension and the rule for a command that holds the mover are
`design`.

---

## 3. Experiments

| Id | Tool | Inputs | Covers |
|----|------|--------|--------|
| DIM-CHG-E1 | `tools/vanilla-server/experiments/translation-776/run.sh` | `tools/vanilla-server/experiments/dimension-change/commands.txt` | DIM-CHG-001 to DIM-CHG-009 |
| DIM-CHG-E2 | the same | `commands-2.txt` and `actions-2.txt` of the same folder | DIM-CHG-002, DIM-CHG-003, DIM-CHG-005 to DIM-CHG-007, DIM-CHG-009 |

The README of `tools/vanilla-server/experiments/dimension-change/` states the parts of each
experiment and the command line.

## 4. Intentional deviations

### DIM-CHG-DEV-001: The thunder value of the level packets

- **Rule:** DIM-CHG-010, step 6.
- **Reference:** step 6 carries the thunder strength multiplied by the rain strength. The events 8
  of each tick (`command-weather.md`, CMD-W-003) carry the thunder strength without this
  multiplication. The client multiplies the value that it stores by the rain strength again
  (`client-weather-time.md`, CWT-INT-001).
- **Reason:** the player that arrives must see the same thunder as the players that are already
  in the dimension. With the reference value, the client shows a thunder strength that is too
  low until the next change of the thunder strength.
- **Visible to the client:** yes, only when the rain strength is more than 0.2 and less than 1,
  and the thunder strength is not 0, at the time of the send. The sky of that player is less
  dark. With the rain strength 1, the two values are equal.
- **Bug reference:** `none`.
- **Test:** a differential test sends the level packets only when the rain strength is 0 or 1.
  Otherwise it ignores the value of event 8 in the level packets.

## 5. Unresolved

None.
