# Debug views: the path and the goals of a mob on the wire

This document states how a client asks for debug values of mobs, and how the server sends them. A debug
value shows what the AI of one mob does. The document states two types of values: the path of a mob, and
the goals of a mob.

The packets are those of the game. Thus a vanilla client with its debug flags shows the values of the
server. The document states each field, the conditions for a value, and the time of each packet. Section 7
records where the rules differ from the vanilla server.

`pathfinding.md` states the path and the path follower. `mob-goals.md` states the goal list. This document
does not repeat their rules.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **tick**, **entity**, **f32**: as `entity-physics.md`, section 0.1, defines them.
- **Viewer**, **subject**, **pairing**, **spawn bundle**: as `entity-tracking.md`, section 0.1, uses them. A
  pairing starts by TRK-SPN-001 and ends by TRK-REM-001.
- **Path**, **node**, **next node**, **path follower**, **target**, **open set**, **closed node**,
  **reached path**, **navigating mob**: as `pathfinding.md`, section 0.1, defines them.
- **Goal list**, **goal name**, **goal of the mind**, **plugin goal**: as `mob-goals.md`, section 0.1,
  defines them.
- **Operator**: as `command-permissions.md`, section 0.1, defines it. The operator level makes no
  difference here.
- **Type**: one entry of the registry `minecraft:debug_subscription`.
- **Request**: the packet of DBGV-SUB-001.
- **Subscription**: the set of types that a connection holds (DBGV-SUB-003).
- **Debug value**, **value**: the content of one type for one entity.
- **Clear**: a packet of DBGV-VAL-001 with no value. It removes the value that the client holds.
- **Debug views**: the server function that sends debug values. The user of the library turns it on or off
  (DBGV-SUB-004).
- **Receiver**: a connection that satisfies DBGV-VAL-002 for one type.
- **Search data**: the open set, the closed set and the target set of the search that gave a path.
- **Countdown**: the ticks that remain until the next stuck check of a path (DBGV-PTH-006).
- **Waypoint distance**: the distance at which a mob comes to its next node (DBGV-PTH-005).

### 0.2 Provenance

- `source_suggested_black_box_confirmed`: taken from the reference implementation, and consistent with an
  experiment.
- `black_box_confirmed`: shown by a report of the game or by an experiment against a vanilla server.
- `source_suggested`: taken from the reference implementation, with no experiment. The confidence is at
  most medium.
- `design`: a rule of mcrs.
- `unresolved`: not decided. Section 8 collects these items.

Each rule states its kind and its confidence. The kinds are those of `docs/spec/README.md`.

### 0.3 ID prefix

| Prefix | Subject |
|--------|---------|
| `DBGV-SUB` | the types, the request and the subscription |
| `DBGV-VAL` | the value packet, the receivers and the time of each packet |
| `DBGV-PTH` | the path value |
| `DBGV-GOL` | the goal value |
| `DBGV-PLG` | the values of plugins |
| `DBGV-CLI` | the vanilla client |
| `DBGV-DEV` | intentional deviations |

### 0.4 Scope

This document states the request, the packet of an entity value, and the types `entity_paths` and
`goal_selectors`. These parts are out of scope:

- the 14 other types of DBGV-SUB-001, and the packets for the values of a block and of a chunk and for an
  event;
- the packet `debug_sample`, which carries the tick times for the type 0;
- the debug view of the mcrs client and the control that turns it on.

### 0.5 Artefacts cited

- `assets/mcrs/reports/packets.json`: the ids of the packets.
- `assets/mcrs/reports/registries.json`: the ids of the types.
- `tools/vanilla-server/experiments/debug-views/recording.json`: the packets that a vanilla server sends
  about one wandering trader. `path` is one complete packet body. `steps` names each step of the run. A
  rule that names a step cites this file.

### 0.6 Wire forms

`VarInt` and string are as in REG-NET-010. Each other number is big-endian. An `i32` has 4 bytes, and an
`f32` has 4 bytes. A boolean is one byte, 0 or 1. A block position is one 64-bit integer. It
holds, from the high bits to the low bits, `x` in 26 bits, `z` in 26 bits and `y` in 12 bits. Each of the three
is a two's complement number.

A list is a `VarInt` count, and then its elements with no separator. Each count is the number of elements
that follow.

## 1. The subscription

**DBGV-SUB-001** (`source_suggested_black_box_confirmed`, wire, confidence: high). The registry
`minecraft:debug_subscription` has these types. The column "Kind" states what a value of the type belongs
to.

| Id | Type | Kind | In scope |
|----|------|------|----------|
| 0 | `dedicated_server_tick_time` | the server; no value, only `debug_sample` | no |
| 1 | `bees` | entity | no |
| 2 | `brains` | entity | no |
| 3 | `breezes` | entity | no |
| 4 | `goal_selectors` | entity | yes, section 4 |
| 5 | `entity_paths` | entity | yes, section 3 |
| 6 | `entity_block_intersections` | block | no |
| 7 | `bee_hives` | block | no |
| 8 | `pois` | block | no |
| 9 | `redstone_wire_orientations` | block | no |
| 10 | `village_sections` | block | no |
| 11 | `raids` | chunk | no |
| 12 | `structures` | chunk | no |
| 13 | `game_event_listeners` | block or entity | no |
| 14 | `neighbor_updates` | event | no |
| 15 | `game_events` | event | no |

`registries.json` gives the ids. The kinds of the types that are not in scope come from the reference only.

**DBGV-SUB-002** (`source_suggested_black_box_confirmed`, wire, confidence: high). A client sends its
subscription in the serverbound play packet `minecraft:debug_subscription_request`, with the packet id 23.
The body is a list of `VarInt` ids of DBGV-SUB-001. The list has at most 32 elements. The same id can occur
more than one time.

A count of more than 32 and an id outside the registry are decode errors, and the server must disconnect
the client. The key `refused` of the recording shows these two results, and that 32 equal ids are correct.

**DBGV-SUB-003** (`source_suggested_black_box_confirmed`, wire, confidence: high). A request replaces the
whole subscription of the connection. An empty list removes each type. The server sends no reply.

- The subscription is empty when the play state starts, thus also after a new configuration of the
  connection.
- The subscription stays when the player respawns, changes the dimension, or gets or loses the operator
  status. The client sends no new request in these cases.

The steps "request without paths", "back", "respawn" and "operator status again" show this. The start
after a new configuration comes from the reference only.

**DBGV-SUB-004** (`design`, wire, confidence: medium). Debug views are off by default. The user of the
library turns them on before the server starts. While they are off:

- the server accepts each correct request, and does not disconnect the client;
- the server sends no value and no clear.

A vanilla client sends a request also with no debug flag, when the player opens the chart of the tick
times. Thus a request is not an error of the client. DBGV-DEV-001 records the reference.

**DBGV-SUB-005** (`design`, wire, confidence: medium). A subscription to a type that is not in scope is
correct. The server sends no value for it.

## 2. The value packet

**DBGV-VAL-001** (`source_suggested_black_box_confirmed`, wire, confidence: high). The server sends one
value in the clientbound play packet `minecraft:debug/entity_value`, with the packet id 29. The body has
these fields, in this order:

1. The network id of the entity, a `VarInt`.
2. The id of the type, a `VarInt`.
3. A boolean: true when a value follows.
4. The value, in the form of its type (DBGV-PTH-001, DBGV-GOL-001), only when the boolean is true.

A body with the boolean false is a clear. It ends after the boolean.

**DBGV-VAL-002** (`design`, wire, confidence: medium). The server sends a value of a type to a connection
only when all these conditions are true at the time of the packet:

- debug views are on;
- the subscription of the connection has the type;
- the player of the connection is an operator;
- the entity and the player have a pairing, with the player as the viewer.

The player itself is not a subject. DBGV-DEV-001 and DBGV-DEV-002 record the difference from the reference.

**DBGV-VAL-003** (`design`, wire, confidence: medium). A receiver gets the current value of each entity
when it becomes a receiver for that entity. The packet comes not later than the next tick. When there is no
current value, the server sends nothing. These events make a connection a receiver:

- a request that adds the type;
- the start of a pairing. The value comes after the spawn bundle, because the client ignores a value of an
  entity that it does not know (DBGV-CLI-001);
- the operator status.

A respawn and a change of the dimension end each pairing and start new ones. Thus the values come again
after the new spawn bundles. The vanilla server does the same in the steps "back", "respawn" and "spawn
with the width 1.2".

A request that keeps a type does not send the values of that type again. The server reads the requests of one
tick in their order. Thus a request that removes a type and a later request that adds it again send the values
again.

**DBGV-VAL-004** (`design`, wire, confidence: medium). The server compares the
value at the end of each tick with the value that the client of a receiver holds. It sends the value when the
two differ. Two values are
equal when each field is equal. The packet comes not later than the next tick. DBGV-PTH-007 is the one
exception to this rule. A value that starts and ends in one tick gives no packet.

A client gets at most one packet for each type and entity in one tick. The order of the packets of
different types and entities in one tick is unspecified.

**DBGV-VAL-005** (`design`, wire, confidence: medium). This table states what the server sends when a value
or a receiver ends:

| Event | The server sends |
|-------|------------------|
| the entity has no value of the type now, for example at the end of its path | one clear, when the client holds a value |
| the player is no longer an operator | one clear for each value that the client holds (DBGV-DEV-002) |
| a request removes the type | nothing |
| the pairing ends, for example because the entity is removed | nothing except `remove_entities` |
| the player changes the dimension or respawns | nothing |

The client drops its values itself in the last three cases (DBGV-CLI-001). The steps "request without
paths", "removal", "other dimension" and "respawn" show that the vanilla server also sends nothing there.

The clears after the loss of the operator status come not later than the next tick. The subscription stays.
When the player is an operator again, the values come by DBGV-VAL-003.

**DBGV-VAL-006** (`design`, wire, confidence: high). A client of an older release gets no value. The
translation hops drop each packet of a debug value: TR777-PLAY-011, TR776-PLAY-012, TR775-PLAY-007 and
TR772-PLAY-006. The request of such a client is correct, and the server reads it as each other request.

## 3. The path value

### 3.1 Layout

**DBGV-PTH-001** (`source_suggested_black_box_confirmed`, wire, confidence: high). A value of
`entity_paths` has these fields, in this order:

| No. | Field | Form | Content |
|-----|-------|------|---------|
| 1 | reached | boolean | true for a reached path, false for a partial path |
| 2 | next node index | `i32` | the index of the next node in the list of field 4, from 0 |
| 3 | target | block position | the target of the path |
| 4 | nodes | list of nodes | the nodes of the path, from the start node to the end node |
| 5 | open set | list of nodes | DBGV-PTH-003 |
| 6 | closed set | list of nodes | DBGV-PTH-003 |
| 7 | target set | list of nodes | DBGV-PTH-003 |
| 8 | waypoint distance | `f32` | DBGV-PTH-005 |
| 9 | countdown | `VarInt` | DBGV-PTH-006 |

The next node index has a fixed size of 4 bytes. It is not a `VarInt`.

**DBGV-PTH-002** (`source_suggested_black_box_confirmed`, wire, confidence: high). A node has these fields,
in this order. The names in the column "Content" are those of PATH-SRC-002.

| No. | Field | Form | Content |
|-----|-------|------|---------|
| 1 | `x` | `i32` | the position |
| 2 | `y` | `i32` | the position |
| 3 | `z` | `i32` | the position |
| 4 | walked distance | `f32` | `walked` |
| 5 | malus | `f32` | the malus |
| 6 | closed | boolean | the closed mark |
| 7 | path type | `VarInt` | the number of the path type in the table of PATH-TYP-001 |
| 8 | total cost | `f32` | `f` |

A node thus has 26 bytes. The numbers of the path types are 0 to 26, from `BLOCKED` to
`BIG_MOBS_CLOSE_TO_DANGER`. A client reads each other number as 0. The recording shows only the numbers 0
and 2. The other numbers come from the reference.

### 3.2 Content

**DBGV-PTH-003** (`source_suggested_black_box_confirmed`, wire, confidence: medium). The search data of a
path has these lists. Each node field has its value at the end of the search.

- **Open set:** the nodes that are in the open set at the end, in the order of its array (PATH-SRC-005).
- **Closed set:** the nodes that the search popped. The node at which the search ended because it reached a
  target is not in the list. A node that has the closed mark only from a probe (PATH-NOD-005) is not in the
  list. The order is unspecified.
- **Target set:** one node for each target of the search. The node has the position of the target. The path
  type is 0, the closed mark is false, and each other field is 0. The order is unspecified.

The recording has only searches with one target that the mob reached. The other cases come from the reference.

**DBGV-PTH-004** (`design`, wire, confidence: medium). A navigating mob has a path value. A mob with no path,
or with a path that is done, has no path value (DBGV-DEV-005).

The value has the search data of the last search whose result the navigation accepted (PATH-REQ-004). This
is also true when that result has the node positions of the current path (DBGV-DEV-007).

The server must have search data for each search that starts one tick or more after an operator got this type
into its subscription. A path from an earlier search can have no search data. The server must also send such a path (DBGV-DEV-003), in this form:

- the open set and the closed set are empty;
- the target set has one node, at the target of field 3;
- in the nodes of field 4, the walked distance and the total cost can be 0, and the closed mark can be
  false. The position, the malus and the path type are correct.

Thus two empty sets mean "no search data". They do not mean that the search examined no node. A search that
gives a path always pops its start node or stops at it.

**DBGV-PTH-005** (`source_suggested_black_box_confirmed`, wire, confidence: high). The waypoint distance is
the limit `a` of PATH-FOL-002. For the width `w` of the mob, in f32:

- `a = w / 2` when `w > 0.75F`;
- `a = 0.75F - w / 2` in each other case.

A width of 0.6 gives 0.45, and a width of 1.2 gives 0.6. The steps "walk" and "spawn with the width 1.2" show
these values. Before the path follower of a mob examines its first path, the value can also be 0.5.

**DBGV-PTH-006** (`source_suggested_black_box_confirmed`, wire, confidence: high). The countdown is
`max(0, 100 - e)`. Here `e` is the tick count of the path follower minus the tick of the last stuck check
(PATH-FOL-003). A reset of the stuck check gives `e = 0`, thus the countdown is 100 at the end of that tick.
A new path and an advance to the next node are such resets. The countdown then decreases by 1 in each tick
of the path follower.

The countdown does not show the window of an order (PATH-ORD-007) or the timeout (PATH-FOL-004).

### 3.3 Time of the packets

**DBGV-PTH-007** (`design`, wire, confidence: medium). A change of a field of the path value that is not the
countdown goes to each receiver by DBGV-VAL-004. When only the countdown differs, the server sends the value
only in these cases:

- the countdown is larger than in the value that the client holds, thus after a reset;
- the countdown is a multiple of 10.

Each packet has the current countdown. A value that goes out for another reason can thus have a countdown
that is not a multiple of 10. DBGV-DEV-004 records the reference.

### 3.4 Example

**DBGV-PTH-008** (`design`, wire, confidence: high). This is the body of a packet for the entity 7. The path
has two nodes and no search data. The mob has the width 0.6. It goes from the block position `(3, -60, 6)`
to `(4, -60, 6)`. The next node has the index 1.

| Bytes | Content |
|-------|---------|
| `07 05 01` | the entity 7, the type 5, a value follows |
| `01` | reached |
| `00 00 00 01` | next node index |
| `00 00 01 00 00 00 6f c4` | target |
| `02` | count of the nodes |
| `00 00 00 03 ff ff ff c4 00 00 00 06 00 00 00 00 00 00 00 00 00 02 00 00 00 00` | first node, `WALKABLE` |
| `00 00 00 04 ff ff ff c4 00 00 00 06 00 00 00 00 00 00 00 00 00 02 00 00 00 00` | second node, `WALKABLE` |
| `00` | open set, empty |
| `00` | closed set, empty |
| `01` | count of the target set |
| `00 00 00 04 ff ff ff c4 00 00 00 06 00 00 00 00 00 00 00 00 00 00 00 00 00 00` | target node |
| `3e e6 66 66` | waypoint distance, 0.45 |
| `64` | countdown, 100 |

The key `path` of the recording gives a longer body with search data.

## 4. The goal value

**DBGV-GOL-001** (`source_suggested_black_box_confirmed`, wire, confidence: high). A value of
`goal_selectors` is a list. Each element is one goal, with these fields in this order:

| No. | Field | Form | Content |
|-----|-------|------|---------|
| 1 | priority | `VarInt` | the priority of the goal |
| 2 | running | boolean | true while the goal runs |
| 3 | name | string | the name of the goal, at most 255 UTF-16 code units |

A longer name is a decode error in the client. The limit comes from the reference only.

This is the body of a packet for the entity 7 with one goal of the priority 5, which runs:
`07 04 01 01 05 01 10`, and then the 16 bytes of `minecraft:stroll`.

**DBGV-GOL-002** (`design`, wire, confidence: medium). The value has each goal of the goal list of the mob,
in the order of the goal list (GOAL-FRM-001, GOAL-PLG-002). Thus it has the goals of the mind and the plugin
goals together. The goals of the target list are not in the value. The vanilla server also leaves them out.

- A goal that a plugin removed (GOAL-PLG-007) is not in the value after the removal acts. A goal that the
  plugin restores is in the value again when it can be examined.
- A plugin goal is in the value from the time when the mob gets it until the plugin withdraws it.
- A goal that got no place in the list (GOAL-PLG-008) is not in the value.

**DBGV-GOL-003** (`design`, wire, confidence: medium). The name of a goal is its goal name, for example
`minecraft:stroll` or `pets:follow_owner`. When a goal name is longer than 255 UTF-16 code units, the server
sends its first 255 code units. DBGV-DEV-006 records the reference.

**DBGV-GOL-004** (`design`, wire, confidence: medium). A mob with one or more goals in its goal list has a
goal value. For a mob with an empty goal list, the server can send an empty list or no value. The vanilla
client shows no difference. A change from one or more goals to no goal must give an empty list or a clear.

The server sends the value by DBGV-VAL-004: when a goal starts or stops, and when the list changes. A goal
that stops and starts again in one tick gives no packet.

## 5. The values of plugins

**DBGV-PLG-001** (`design`, semantic, confidence: medium). The observer is the author of a plugin. A plugin
can set or clear a value of `entity_paths` or `goal_selectors` for an entity that is not a player. A value for a
player has no effect. The value goes to the receivers by the rules of section 2. A plugin thus shows the path of
an entity that does not use the navigation of `pathfinding.md`.

The server owns the path value of a mob with a navigation and the goal value of a mob with a goal list. It
replaces a value that a plugin sets there.

A value stays until the server or a plugin sets or clears the value of that type for that entity. This is also
true for a value that a plugin sets before the first player can see the entity. A path with no nodes and an
empty goal list count as a clear. The last change of a tick holds. When the entity is removed, its values end. DBGV-PTH-007 also applies to the
countdown of a plugin value. A plugin cannot add a type, because a vanilla client cannot decode it.

## 6. The vanilla client

**DBGV-CLI-001** (`source_suggested`, client agreement, confidence: medium). The vanilla client keeps the
last value of each type for each entity. It does these steps itself:

- It ignores a value of an entity that it does not know, and a value of a type that it did not request.
- It drops the values of a type when its own subscription loses the type.
- It drops the values of an entity when the entity is removed.
- It drops each value when the dimension changes.
- It keeps its values when the player loses the operator status, because no packet tells it to drop them.

Experiment, drop of the values: start the vanilla client with the Java properties `MC_DEBUG_ENABLED` and
`MC_DEBUG_PATHFINDING`. Join a vanilla server as an operator, near a mob that walks. Send the player to another dimension and back.
Run `deop` for the player while the mob walks.

Result: the path is not on the screen after the change of the
dimension, until the server sends it again. The last path stays on the screen after `deop`.

**DBGV-CLI-002** (`source_suggested`, client agreement, confidence: medium). The vanilla client shows the
values in this way:

- **Path:** a box at the target, and a box at each node with half the width equal to the waypoint distance. The
  next node is red. Each node has its path type and its malus as text. The next node has the countdown. The
  client shows the open set and the closed set with smaller boxes. It does not read the target set, the walked
  distance, the total cost or the closed mark.
- **Goals:** the name of each goal above the mob, in the order of the list from the bottom to the top. A goal
  that runs is green. The client does not show the priority.

Experiment, view: start the vanilla client with the Java properties `MC_DEBUG_ENABLED`, `MC_DEBUG_PATHFINDING` and
`MC_DEBUG_GOAL_SELECTOR`. Join a vanilla server as an operator. Look at a mob that walks. The screen shows
the boxes and the names of this rule.

## 7. Intentional deviations

### DBGV-DEV-001: A switch for the debug views

- **Rule:** DBGV-SUB-004, DBGV-VAL-002.
- **Reference:** the vanilla server sends the values to each operator with a subscription. No setting turns
  this off.
- **Reason:** a stream of path values is large. The owner of a server must be able to refuse it. The default
  is off because the values are only for a developer.
- **Visible to the client:** yes. A client with its debug flags shows nothing while debug views are off.
- **Bug reference:** none.
- **Test:** a differential test of debug values turns debug views on.

### DBGV-DEV-002: The loss of the operator status clears the values

- **Rule:** DBGV-VAL-005.
- **Reference:** the vanilla server sends no packet after the loss of the operator status (step "loss of
  operator status"). The client keeps the last values.
- **Reason:** a value that no longer changes shows a wrong state of the mob.
- **Visible to the client:** yes. The paths and the goals go away from the screen after `deop`.
- **Bug reference:** none.
- **Test:** a differential test ignores the clears after `deop`.

### DBGV-DEV-003: A path with no search data has a value

- **Rule:** DBGV-PTH-004.
- **Reference:** the vanilla server records the search data only while a subscriber exists. It sends no value
  for a path with no search data. A mob that got its path before the subscription has no value until it gets
  another path.
- **Reason:** a developer turns on the view to look at a mob that already has a wrong path.
- **Visible to the client:** yes. The client shows the nodes of the path with no open set and no closed set.
- **Bug reference:** none.
- **Test:** a differential test subscribes before the mob gets its path.

### DBGV-DEV-004: The countdown goes out in steps of 10

- **Rule:** DBGV-PTH-007.
- **Reference:** the vanilla server compares the whole value with the countdown. Thus it sends the value with
  both sets in each tick of a walk (step "walk").
- **Reason:** the sets change only with a search. A search with many nodes gives a value of many kilobytes, and
  one number is no reason to send it in each tick.
- **Visible to the client:** yes. The number at the next node changes in steps of 10.
- **Bug reference:** none.
- **Test:** a differential test ignores a packet that changes only the countdown.

### DBGV-DEV-005: A path that is done has no value

- **Rule:** DBGV-PTH-004.
- **Reference:** the navigation keeps a path that is done until a goal clears it or a new path replaces it. The
  value then has a next node index that is equal to the number of nodes.
- **Reason:** the path has no more effect on the mob. The clear shows at once that the walk ended.
- **Visible to the client:** yes. The boxes of the path go away some ticks earlier, or much earlier for a mob
  whose goals do not clear the path.
- **Bug reference:** none.
- **Test:** a differential test ignores each value whose next node index is the number of nodes.

### DBGV-DEV-006: The name of a goal is its goal name

- **Rule:** DBGV-GOL-002, DBGV-GOL-003.
- **Reference:** the vanilla server sends an internal name of the goal. The list has the order in which the mob
  type adds its goals.
- **Reason:** the goal name is the public name of the goal. A plugin uses the same name to remove the goal. The
  internal names of the game are not a part of its data.
- **Visible to the client:** yes. The text above the mob is different.
- **Bug reference:** none.
- **Test:** a differential test compares the priority and the state of each goal, and not the name.

### DBGV-DEV-007: The search data of the last search

- **Rule:** DBGV-PTH-004.
- **Reference:** a search that gives the node positions of the current path does not change the path. The value
  keeps the search data of the first search, or stays absent when that search had no search data.
- **Reason:** the developer sees the search that the mob did last.
- **Visible to the client:** yes, rarely. The open set and the closed set can differ for the same nodes.
- **Bug reference:** none.
- **Test:** a differential test compares the search data only for a new path.

## 8. Unresolved

None.
