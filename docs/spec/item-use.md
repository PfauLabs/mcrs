# Item use: the use of an item and of an entity

Version: see `assets/minecraft/version.json`.

This document states two server effects of a player that holds an item: the stop of a use without
release (the action `cancel_use_item`), and the order of an interaction with an entity when the held
item is on cooldown. It also states how the packets of one click become one use, the events that
a user of the library gets for that use, and the life of a use that lasts. `entity-damage.md`, DMG-SHD-005, gives the layout of the packet
`player_action` and the actions 6, 7 and 8. `client-block-breaking.md`, CBK-INP-010, states when the
client sends the action 7. `item-stack.md` states the component `use_cooldown`.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **viewer**, **tick**: as `entity-damage.md`, section 0.1, defines them.
- **Using**: the state of a player who holds a use of an item that lasts for more than one tick, for
  example a bow that is drawn. The flag `using` of the entity data flags of the player is true.
- **Idle time**: the counter of ticks since the last action of the player. A player that has the
  idle time above the limit of the server is disconnected (`login.md`).
- **Item on cooldown**: the stack in the hand has a cooldown group that is active for the player
  (`item-stack.md`, component `use_cooldown`).
- **Click**: one use of the use key by the player of a vanilla client. A key that stays down gives more
  than one click (ITU-CLK-003).
- **Step**: one packet of a click. ITU-CLK-001 gives the four steps and their order.
- **Claim**: the answer of a user of the library that the use is done. Nothing else then acts on it.
- **Lasting use**: a use that a user of the library started, and that lasts until section 6 ends it.
- **Hand slot**: the selected hotbar slot for the main hand, and the off-hand slot for the off hand.
- **Point**: the place on the target that the player clicked, in world coordinates.

### 0.2 Provenance

The labels are those of `registry.md`, section 0.3. Section 8 lists the experiments. A rule with the
label `design` has none. No experiment of this document has run. Thus each rule with the label
`source_suggested` or `documentation` is unverified, and section 9 names what depends on it.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `ITU-CAN` | the action `cancel_use_item` |
| `ITU-ENT` | the interaction with an entity |
| `ITU-CLK` | the packets of one click |
| `ITU-REF` | the refusal of a step |
| `ITU-EVT` | the events of a use |
| `ITU-LST` | a lasting use |
| `ITU-CDN` | the cooldown of an item |
| `ITU-ACK` | the acknowledgement |

## 1. The action cancel_use_item

**ITU-CAN-001** (`source_suggested`, semantic, confidence: high). When the server handles the action 7
`cancel_use_item` of a player, it does these steps in order:

1. It stops the use of the item with no release effect. A bow shoots no arrow, a crossbow does not
   finish its charge. A food item is not eaten.
2. It sets the idle time of the player to 0.
3. When the player was using an item at step 1, the flag `using` of the entity data flags becomes
   false, and the server sends the entity data update to the viewers of the player. The server then
   sends the game event `item_interact_finish` from the player.

When the player was not using an item, steps 1 and 3 change nothing, and the server sends no game event.
The server ignores the action until the client has loaded the level (`entity-damage.md`, DMG-SHD-005).

## 2. The interaction with an entity

**ITU-ENT-001** (`source_suggested`, semantic, confidence: medium). When the server handles the packet
`interact` for a player and an entity, it first sets the idle time to 0 and sets the shift key state of
the player from the packet. Then it runs the interaction for the hand of the packet:

1. A spectator does nothing to the entity, except that it opens the menu of the entity when the entity
   provides one. The result is "pass".
2. When the stack in the hand is on cooldown, the result is "pass", and the entity runs no interaction
   of its own. Thus an item on cooldown stops the mounting of a horse, a trade with a villager and
   each other interaction of an entity. This rule is new in 26.4.
3. Else the entity runs its own interaction first. When that interaction consumes the action, the
   result is that interaction, and the item does nothing.
4. Else, when the target is a living entity, the item runs its interaction with a living entity. When
   that interaction consumes the action, the server sends the game event `entity_interact` from the
   target, and a stack that has become empty in the hand is cleared, except for a player with infinite
   materials, who keeps the stack.
5. Else the result is "pass".

## 3. The packets of one click

**ITU-CLK-001** (`documentation`, wire, confidence: medium). A click has at most four steps, in this
order:

1. The use of the target with the main hand: `interact` for an entity, `use_item_on` for a block.
2. `use_item` with the main hand, when the main hand holds an item.
3. The use of the target with the off hand.
4. `use_item` with the off hand, when the off hand holds an item.

A click with no target has the steps 2 and 4 only. The client ends the click after the step that it
predicts to have an effect. Thus a click on an entity can also give a `use_item` for the same hand, and
a click can reach the server for both hands. All the steps come before the `client_tick_end` of their
client tick.

**ITU-CLK-002** (`design`, semantic, confidence: high). The server puts the packets of a player into
clicks. A packet continues the last click when both these conditions are true:

- no `client_tick_end` came after the last packet of that click;
- the step of the packet comes after the step of that last packet.

Otherwise the packet starts a new click. The rule reads no time and no sequence, so the delay of the
network does not change its result.

**ITU-CLK-003** (`documentation`, wire, confidence: medium). While the use key stays down, the client
starts a new click each 4 client ticks.

**ITU-CLK-004** (`design`, semantic, confidence: medium). Each click of a held key is one use, because
an item such as a snowball acts again on each of them. The server marks a click as held when it starts
exactly 4 `client_tick_end` packets after the start of the click before it. A player that presses the
key again with the same rhythm gives the same packets, so the mark is also set for that player.

**ITU-CLK-005** (`design`, semantic, confidence: medium). The server accepts at most 20 new clicks of a
player in one server tick. A step of a click above that limit is refused (ITU-REF-002). A vanilla client
that holds the key gives one click each 4 client ticks (ITU-CLK-003), so 20 clicks are 80 client ticks of
a connection that stalled. The limit bounds the work of one tick. It is not a cooldown: a player can still
make 20 uses in each tick. A user of the library that gives a use an effect needs a cooldown of its own
(ITU-CDN-001).

## 4. The refusal of a step

**ITU-REF-001** (`design`, semantic, confidence: high). The server ignores `interact`, `use_item` and
`use_item_on` while the client has not loaded the level, and in the whole dead state of the player
(`player-death.md`, PLD-DTH-003 and PLD-DTH-005). There is no event and no acknowledgement.

**ITU-REF-002** (`design`, semantic, confidence: high). The server checks each step when its packet
arrives. The first condition that is true refuses the step:

| Order | Reason | Steps | Condition |
|-------|--------|-------|-----------|
| 1 | rate | each | the click is above the limit of ITU-CLK-005 |
| 2 | sequence | `use_item`, `use_item_on` | the sequence of the packet is negative |
| 3 | look | `use_item` | the yaw or the pitch of the packet is not a finite number |
| 4 | target | `interact` | the target is dead, is a player in spectator mode, or is the player itself |
| 5 | reach | `interact`, `use_item_on` | the target is out of reach (ITU-REF-003, ITU-REF-006) |
| 6 | empty hand | each | the hand is empty (ITU-REF-005) |
| 7 | spectator | each | the player is in spectator mode |
| 8 | cooldown | each | the item in the hand of the step is on cooldown |

A refused step gives no check event. A negative sequence closes the connection too, whatever the reason of
the refusal is (`block-placing.md`, PLC-SEQ-006). An `interact` with the id of no entity in the dimension of the player
gives no event at all.

**ITU-REF-003** (`source_suggested_black_box_confirmed`, semantic, confidence: high). The entity is in
reach as RCH-VAN-002 of `reach.md` states. The box of an `interaction` entity has the size of its entity
data (`client-entities.md`, CENTS-DATA-006).

**ITU-REF-004** (`design`, semantic, confidence: medium). The point is the position of the entity on the
server plus the location of the packet. The distance from the eye to the point must obey the limit of
RCH-VAN-002 too. Without this rule, a client can give a user of the library a point at any distance.

**ITU-REF-005** (`design`, semantic, confidence: medium). An empty hand refuses a `use_item` with either
hand, and each step with the off hand. The client sends no `use_item` for an empty hand (ITU-CLK-001). A
use of a target with an empty main hand is a normal use: the hand opens a door.

**ITU-REF-006** (`design`, semantic, confidence: high). A clicked block is in reach when PLC-RCH-001 and
PLC-CUR-001 of `block-placing.md` accept it. A click that one of those rules refuses gets the answer of
that rule, and the state of the click is refused with the reason reach.

## 5. The events of a use

**ITU-EVT-001** (`design`, semantic, confidence: high). The server gives one check event for each hand of
a click: at the first step of that hand that is not refused. The event has the player, the hand, the
stack in the hand slot, the look of the player, the held mark, and the target of the step. The target is
an entity with its point for `interact`, a block with its face and its cursor for `use_item_on`, and
nothing for `use_item`. The look is the look of the packet for `use_item`, and the last look of the player
for the other two.

**ITU-EVT-002** (`design`, semantic, confidence: high). A user of the library can claim the use in the
check event. Only the first claim succeeds. A claim covers all the later steps of the click, for both
hands. Those steps give no check event.

**ITU-EVT-003** (`design`, semantic, confidence: high). After the check, each step gives one request event
with its state: open, refused with its reason, or claimed. An `interact` gives the request for the entity,
a `use_item` gives the request for the item, and a `use_item_on` gives the request for the block. Vanilla
behaviour and the plugins act on an open request. Thus an item acts at its own step, also when the click
was on an entity (ITU-ENT-001).

**ITU-EVT-004** (`design`, semantic, confidence: high). A `use_item_on` that is not open places no block and
takes no item. Its refresh and its acknowledgement still go out (`block-placing.md`, PLC-SEQ-002 and
PLC-SEQ-001). There are two exceptions: a request that is refused with the reason reach gets no refresh
(PLC-RCH-001), and a negative sequence gets neither (PLC-SEQ-006).

**ITU-EVT-005** (`design`, semantic, confidence: medium). The client predicts the result of a step before
the server answers: it can lower the count of the stack, and it can start the animation of a use. Thus a
step that is refused, or claimed while its hand has no lasting use, gets this correction:

1. The server sends the content of the hand slot again.
2. The server sends the entity data entry 8 (`entity-tracking.md`) of the player to that player, with the
   value that the server has. Without a lasting use, the value is 0.

A step that an empty hand refuses gets no correction, because the client had nothing to predict. That the
client ends the animation at step 2 is unverified (U5).

## 6. A lasting use

**ITU-LST-001** (`design`, semantic, confidence: high). A user of the library can start a lasting use in the
check event. That is also a claim, so it fails when the use is claimed already. It fails for an empty hand
too. The server keeps the hand, the stack and the start tick with the player. A player has at most one
lasting use: a new one cancels the last one. The server gives no lasting use an effect of its own, and it
has no duration that ends one. A user of the library that finishes a use early, as a food that is eaten,
ends it without an event.

**ITU-LST-002** (`design`, semantic, confidence: high). The end of a lasting use is one event: a release or a
cancel. Each has the hand, the stack and the number of ticks since the start tick. The table gives the
event:

| Cause | Event |
|-------|-------|
| The action 6 `release_use_item`, and the hand slot holds the stack of the use | release |
| The action 6, and the hand slot holds another stack or none | cancel |
| The action 7 `cancel_use_item` | cancel |
| The action 8 `swap_item_with_offhand` | cancel |
| At the end of a tick, the hand slot holds another stack or none | cancel |
| The dead state of the player starts | cancel |
| A new lasting use starts | cancel |
| The player leaves the dimension, for another one or for good | cancel |

The actions 6 to 8 are those of `entity-damage.md`, DMG-SHD-005. The state is gone before the event. After
the last cause, the entity of the player can be gone too. A change of the count or of a component of the
same stack ends nothing.

**ITU-LST-003** (`design`, wire, confidence: medium). The entity data entry 8 (`entity-tracking.md`) of the
player shows the lasting use: bit 0 is set during the use, and bit 1 is set with it for the off hand. The
server sends each change to the player and to its viewers. A viewer that starts to see the player gets the
entry with the spawn.

## 7. The cooldown and the acknowledgement

**ITU-CDN-001** (`design`, semantic, confidence: medium). The cooldown group of a stack is the field
`cooldown_group` of its component `use_cooldown`. Without that field, the group is the item of the
stack. A cooldown has an end tick, and the group is active in each tick before the end tick.

**ITU-ACK-001** (`documentation`, semantic, confidence: medium). The server acknowledges the sequence of
each `use_item`, refused or not, as it acknowledges a `use_item_on` (`block-placing.md`, PLC-SEQ-001 and
PLC-SEQ-006). The requests of one tick share one acknowledgement with the highest sequence. The client
drops its prediction of the blocks with that packet.

## 8. Experiments

| Experiment | Steps | Rules |
|------------|-------|-------|
| E1 | Draw a bow, send the action 7, read the entity data packets, the game events and the arrows. Send it again when not using. | ITU-CAN-001 |
| E2 | Hold an ender pearl on cooldown. Right-click a saddled horse and a villager. Repeat with no cooldown. Read the passenger and the menu packets. | ITU-ENT-001 |
| E3 | Hold a stack with `equip_on_interact` and right-click a sheep. Read the game events and the hand stack. Repeat in creative mode. | ITU-ENT-001 |
| E4 | Connect the vanilla client through a proxy that records each packet. Press the use key for one client tick on a pig, on stone and on nothing. Use these pairs of main hand and off hand: stick and stone, nothing and snowball, snowball and stone, stick and nothing. Hold the key for 20 client ticks. Read the packets between two `client_tick_end` packets. | ITU-CLK-001, ITU-CLK-003 |
| E5 | Send `use_item` with the sequence 5 and `use_item_on` with the sequence 6 between two ticks. Read `block_changed_ack`. Send `use_item` with the sequence -1. Read the disconnect. | ITU-ACK-001 |
| E6 | Connect the vanilla client. Claim the `use_item` of a bow, then of a bread. Read the screen for 40 ticks: the animation, the count and the packets `player_action`. Repeat without step 2 of ITU-EVT-005. | ITU-EVT-005, ITU-LST-003 |

## 9. Unresolved

- **U1**: ITU-ENT-001, step 1. The set of entities that provide a menu to a spectator has no specification.
  ITU-CAN-001 and ITU-ENT-001 have no recording. Experiments E1 to E3 decide them.
- **U2**: ITU-CLK-001 and ITU-CLK-003 have no recording. Experiment E4 decides them. When the client sends
  its steps in another order, one click gives more check events than ITU-EVT-001 states, and the held mark
  of ITU-CLK-004 is wrong when the period of the key is not 4 client ticks.
- **U3**: ITU-ACK-001 has no recording for `use_item`. Experiment E5 decides it.
- **U4**: the clientbound packet that shows a cooldown on the item has no specification here. Without it,
  the client does not show a cooldown that only the server started.
- **U5**: no recording shows what the client does with the entry 8 of its own player. When the client ignores
  it, the animation of a claimed use continues until the player releases the key. The uses of the server
  stay correct. Experiment E6 decides it.
- **U6**: ITU-CAN-001 names an idle time and a game event. mcrs implements neither of them.
