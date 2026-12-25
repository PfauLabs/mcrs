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
- **Denial**: the answer of a user of the library that a step must have no effect.
- **Claim**: the answer of a user of the library that it does the use itself. Nothing else then acts on it.
- **Lasting use**: a use that a user of the library started, and that lasts until section 6 ends it.
- **Hand slot**: the selected hotbar slot for the main hand, and the off-hand slot for the off hand.
- **Point**: the place on the target that the player clicked, in world coordinates.

### 0.2 Provenance

The labels are those of `registry.md`, section 0.3. Section 8 lists the experiments and their results. The
experiments E1, E2, E4 and E5 ran on the server 26.4 and on the vanilla client 26.4. Their files and their
recordings are in `tools/vanilla-server/experiments/item-use/`. The experiments E3 and E6 did not run. Section 9
names what depends on them. A rule with the label `design` states what mcrs does. When a recording shows the
same behaviour in the reference, the rule names the experiment.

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

**ITU-CAN-001** (`source_suggested_black_box_confirmed`, semantic, confidence: high). When the server handles the action 7
`cancel_use_item` of a player, it does these steps in order:

1. It stops the use of the item with no release effect. A bow shoots no arrow, a crossbow does not
   finish its charge. A food item is not eaten.
2. It sets the idle time of the player to 0.
3. When the player was using an item at step 1, the flag `using` of the entity data flags becomes
   false, and the server sends the entity data update to the viewers of the player. The server then
   sends the game event `item_interact_finish` from the player.

When the player was not using an item, steps 1 and 3 change nothing, and the server sends no game event.
The server ignores the action until the client has loaded the level (`entity-damage.md`, DMG-SHD-005).

Experiment E1 shows the flag, and that an action 6 after the cancel shoots no arrow. It does not show the idle
time and the game event (U6).

## 2. The interaction with an entity

**ITU-ENT-001** (`source_suggested_black_box_confirmed`, semantic, confidence: medium). When the server handles the packet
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

Experiment E2 shows steps 2 and 3 with a saddled pig: a player with a snowball mounts it, and a player with a
snowball on cooldown does not. It shows step 1 for an entity with no menu: a spectator does not mount the pig.
Step 4 and the menu of step 1 have no recording (U1).

## 3. The packets of one click

**ITU-CLK-001** (`black_box_confirmed`, wire, confidence: high). A click has at most four steps, in this
order:

1. The use of the target with the main hand: `interact` for an entity, `use_item_on` for a block.
2. `use_item` with the main hand, when the main hand holds an item.
3. The use of the target with the off hand.
4. `use_item` with the off hand, when the off hand holds an item.

A click with no target has the steps 2 and 4 only. The client ends the click after the step that it
predicts to have an effect. Thus a click on an entity can also give a `use_item` for the same hand, and
a click can reach the server for both hands. All the steps come before the `client_tick_end` of their
client tick.

In experiment E4, a stick and a stone on a pig give `interact` and `use_item` with the main hand, and then both
with the off hand. A snowball in the main hand ends the click at step 2, also when the off hand
holds a snowball. A chest that opens and a dirt block that the client places
end it at step 1. Thus a client sends no `use_item` for a block that it places.

**ITU-CLK-002** (`design`, semantic, confidence: high). The server puts the packets of a player into
clicks. A packet continues the last click when both these conditions are true:

- no `client_tick_end` came after the last packet of that click;
- the step of the packet comes after the step of that last packet.

Otherwise the packet starts a new click. The rule reads no time and no sequence, so the delay of the
network does not change its result.

**ITU-CLK-003** (`black_box_confirmed`, wire, confidence: high). While the use key stays down, the client
starts a new click each 4 client ticks, also when the item is on cooldown. While the client draws a bow, it starts
no click. At the release of the key it sends the action 6. Experiment E4.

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

**ITU-REF-002** (`design`, semantic, confidence: medium). The server checks each step when its packet
arrives. The first row whose condition is true decides the step:

| Order | Reason | Steps | Condition |
|-------|--------|-------|-----------|
| 1 | sequence | `use_item`, `use_item_on` | the sequence of the packet is negative |
| 2 | look | `use_item` | the yaw or the pitch of the packet is not a finite number |
| 3 | target | `interact` | the target is dead, is a player in spectator mode, or is the player itself |
| 4 | reach | `interact`, `use_item_on` | the target is out of reach (ITU-REF-003, ITU-REF-006) |
| 5 | height | `use_item_on` | the block is outside the height limits (ITU-REF-008) |
| 6 | teleport | `use_item_on` | the player has an open teleport (ITU-REF-007) |
| 7 | rate | each | the click is above the limit of ITU-CLK-005 |
| 8 | none: the step is claimed | each | an earlier step of the click is claimed (ITU-EVT-002) |
| 9 | empty hand | each | the hand is empty (ITU-REF-005) |
| 10 | spectator | `interact`, `use_item` | the player is in spectator mode |
| 11 | cooldown | `interact`, `use_item` | the item in the hand of the step is on cooldown |
| 12 | denied | each | a user of the library denies the step (ITU-EVT-002) |

The rows 1 to 6 come before the rate, so a click above the limit gives a client no answer that the same
click below the limit does not give. The rows 10 and 11 come after the claim, so a cooldown that starts
with the claim does not refuse the rest of the click.

A spectator and a cooldown do not refuse a `use_item_on`. In spectator mode, a block with a screen opens
(`block-placing.md`, PLC-INT-005), and the clicked block acts before the server looks at the cooldown of the
item (PLC-ORD-001, steps 7 and 8). In experiment E2, a chest opens for a spectator and for a player with an item on
cooldown. The behaviour that acts on the block must test both itself. The vanilla placement does this.

In experiment E2, a `use_item` and an `interact` do nothing in spectator mode and on cooldown.

A step that the rows 1 to 11 decide gives no check event. A negative sequence closes the connection too, whatever the reason of
the refusal is (`block-placing.md`, PLC-SEQ-006). An `interact` with the id of no entity in the dimension of the player
gives no event at all.

**ITU-REF-003** (`source_suggested_black_box_confirmed`, semantic, confidence: high). The entity is in
reach as RCH-VAN-002 of `reach.md` states. The box of an `interaction` entity has the size of its entity
data (`client-entities.md`, CENTS-DATA-006). A negative size counts as 0.

**ITU-REF-004** (`design`, semantic, confidence: medium). The point is the position of the entity on the
server plus the location of the packet. The distance from the eye to the point must obey the limit of
RCH-VAN-002 too. Without this rule, a client can give a user of the library a point at any distance.

**ITU-REF-005** (`design`, semantic, confidence: medium). An empty hand refuses a `use_item` with either
hand, and each step with the off hand. The client sends no `use_item` for an empty hand (ITU-CLK-001). A
use of a target with an empty main hand is a normal use: the hand opens a door.

**ITU-REF-006** (`design`, semantic, confidence: high). A clicked block is in reach when PLC-RCH-001 and
PLC-CUR-001 of `block-placing.md` accept it. A click that one of those rules refuses gets the answer of
that rule, and the state of the click is refused with the reason reach.

**ITU-REF-007** (`black_box_confirmed`, semantic, confidence: high). An open teleport is a teleport that the
client has not accepted (`teleport-confirmation.md`). It refuses a `use_item_on` with the refresh and the
acknowledgement (`block-placing.md`, PLC-TEL-001). It does not refuse the other two packets. In experiment E2, a
player with an open teleport throws a snowball and mounts a pig, and does not open a chest.

**ITU-REF-008** (`design`, semantic, confidence: high). A clicked block outside the height limits of the
dimension is refused with the answer of PLC-HGT-001 of `block-placing.md`.

## 5. The events of a use

The events follow the rule of `docs/rfd/0076-actions-that-a-plugin-can-stop.md`: first the check, then the
claim, then the request.

**ITU-EVT-001** (`design`, semantic, confidence: high). Each step that no row 1 to 11 of ITU-REF-002 decides
gives one check event. The event has the player, the hand, the stack in the hand slot, the look of the player,
the held mark and the step. The step is an entity with its point for `interact`, a block with its face and its
cursor for `use_item_on`, or the item for `use_item`. The look is the look of the packet for `use_item`, and the
last look of the player for the other two.

**ITU-EVT-002** (`design`, semantic, confidence: high). A user of the library can deny the step in the check
event. One denial is enough, and nothing lifts it. A denial refuses its own step only: the later steps of the
click give their own check events. When nobody denies the step, the server gives one claim event with the same
data. A user of the library can claim the step there. Only the first claim succeeds. A claim covers all the later
steps of the click, for both hands. Those steps give no check event and no claim event.

**ITU-EVT-003** (`design`, semantic, confidence: high). After these events, each step gives one request event
with its state: open, refused with its reason, or claimed. An `interact` gives the request for the entity,
a `use_item` gives the request for the item, and a `use_item_on` gives the request for the block. Vanilla
behaviour and the plugins that add behaviour act on an open request. Thus an item acts at its own step, also when
the click was on a block or on an entity (ITU-ENT-001).

**ITU-EVT-004** (`design`, semantic, confidence: high). A `use_item_on` that is not open places no block and
takes no item. Its refresh and its acknowledgement still go out (`block-placing.md`, PLC-SEQ-002 and
PLC-SEQ-001). There are two exceptions: a request that is refused with the reason reach or height gets no
refresh (PLC-RCH-001, PLC-HGT-001), and a negative sequence gets neither (PLC-SEQ-006). A request that a plugin
denied or claimed, or that is above the rate, gets no message of PLC-HGT-004.

**ITU-EVT-005** (`design`, semantic, confidence: medium). The client predicts the result of a step before
the server answers: it can lower the count of the stack, and it can start the animation of a use. Thus a
step gets this correction when it is refused, and when it is claimed and its hand has no lasting use at the end of
the tick. A lasting use that starts and ends in one tick gets it too, because the viewers of section 6 see no change:

1. The server sends the content of the hand slot again.
2. The server sends the entity data entry 8 (`entity-tracking.md`) of the player to that player, with the
   value that the server has. Without a lasting use, the value is 0.

The correction goes out at the end of the tick, one time for all the steps of the tick. A step that an empty
hand refuses gets no correction, because the client had nothing to predict. A negative sequence gets none,
because the connection closes. That the client ends the animation at step 2 is unverified (U5).

## 6. A lasting use

**ITU-LST-001** (`design`, semantic, confidence: high). A user of the library can start a lasting use of a hand
of a player at each moment: a plugin after its claim, and a vanilla behaviour on an open request. Nothing starts
for an empty hand, for a spectator, for a player in the dead state, and before the client has loaded the level.
The server keeps the hand, the stack and the start tick with the player. A player has at most one
lasting use: a new one cancels the last one. The server gives no lasting use an effect of its own, and it
has no duration that ends one. A user of the library that finishes a use early, as a food that is eaten,
ends it without an event.

**ITU-LST-002** (`design`, semantic, confidence: high). The end of a lasting use is one event: a release or a
cancel. Each has the hand, the stack and the number of ticks since the start tick. The table gives the
event:

| Cause | Event |
|-------|-------|
| The action 6 `release_use_item`, and the hand slot holds the stack of the use, and the player is not in spectator mode | release |
| The action 6 in each other case | cancel |
| The action 7 `cancel_use_item` | cancel |
| The action 8 `swap_item_with_offhand` | cancel |
| At the end of a tick, the hand slot holds another stack or none | cancel |
| The dead state of the player starts | cancel |
| At the end of a tick, the player is in spectator mode | cancel |
| A new lasting use starts | cancel |
| The player leaves the dimension, for another one or for good, or a user of the library removes the state of the use | cancel |

In experiment E1, the reference ends the draw of a bow for each cause of the first five rows, and in spectator
mode. The flag `using` becomes false, and only the first row shoots an arrow. The other rows have no recording.

The actions 6 to 8 are those of `entity-damage.md`, DMG-SHD-005. The state is gone before the event. After
the last cause, the entity of the player can be gone too. A change of the count or of a component of the
same stack ends nothing.

**ITU-LST-003** (`design`, wire, confidence: medium). The entity data entry 8 (`entity-tracking.md`) of the
player shows the lasting use: bit 0 is set during the use, and bit 1 is set with it for the off hand. The
server sends each change to the player and to its viewers. A viewer that starts to see the player gets the
entry with the spawn.

In experiment E1, the reference sends the value 1 for the main hand and 3 for the off hand. After the release of
the off hand it sends 2: it keeps bit 1. mcrs sends 0. Bit 1 has no meaning when bit 0 is not set.

## 7. The cooldown and the acknowledgement

**ITU-CDN-001** (`design`, semantic, confidence: medium). The cooldown group of a stack is the field
`cooldown_group` of its component `use_cooldown`. Without that field, the group is the item of the
stack. The item gives its name to the group, so a stack with the `cooldown_group` `minecraft:ender_pearl` shares
the cooldown of an ender pearl. A cooldown has an end tick, and the group is active in each tick before the end tick.
A cooldown of 0 ticks ends the cooldown of the group. A player that leaves the dead state has no cooldown
(`player-death.md`, PLD-RST-002), and its first step starts a new click.

**ITU-ACK-001** (`black_box_confirmed`, semantic, confidence: high). The server acknowledges the sequence of
each `use_item`, refused or not, as it acknowledges a `use_item_on` (`block-placing.md`, PLC-SEQ-001 and
PLC-SEQ-006). The requests of one tick share one acknowledgement with the highest sequence. The client
drops its prediction of the blocks with that packet. In experiment E5, the sequences 5 and 6 of one tick give one
acknowledgement with 6, and the sequences 9 and 7 give one with 9. An empty hand, a cooldown and spectator mode
give an acknowledgement too. A negative sequence gives a disconnect.

## 8. Experiments

| Experiment | Steps | Rules |
|------------|-------|-------|
| E1 | Run the cases `lasting`. The bot draws a bow and sends the action 7, the action 6, another hotbar slot or the action 8. It also gets spectator mode and another stack during the draw, and draws with the off hand. The observer reads the entry 8. Result: the entry is 1 during a draw, 3 with the off hand, and bit 0 is not set after each cause. Only the action 6 with the bow still in the hand gives an arrow. A `use_item_on` on stone and a `use_item` in one tick draw the bow. | ITU-CAN-001, ITU-LST-002, ITU-LST-003 |
| E2 | Run the cases `refusals` and `open`. The bot uses a chest and a saddled pig with a snowball, with a snowball on cooldown, in spectator mode, and with a teleport that it does not accept. Result: the chest opens in the first three cases, and not with the open teleport. The bot mounts the pig in the first case and with the open teleport. With the open teleport, a `use_item` throws a snowball. | ITU-ENT-001, ITU-REF-002, ITU-REF-007 |
| E3 | Hold a stack with `equip_on_interact` and right-click a sheep. Read the game events and the hand stack. Repeat in creative mode. Did not run. | ITU-ENT-001 |
| E4 | Run the vanilla client with `client.py`. It presses the use key for one client tick on a pig, on stone, on a chest and on nothing, with pairs of items in the two hands. It holds the key for 20 client ticks. Read the packets between two `client_tick_end` packets. Result: `recordings/client.txt`. | ITU-CLK-001, ITU-CLK-003 |
| E5 | Run the cases `refusals`. The bot sends two sequences between two ticks, and then the sequence -1. Result: `recordings/refusals.txt`. | ITU-ACK-001 |
| E6 | Connect the vanilla client. Claim the `use_item` of a bow, then of a bread. Read the screen for 40 ticks: the animation, the count and the packets `player_action`. Repeat without step 2 of ITU-EVT-005. Did not run. | ITU-EVT-005, ITU-LST-003 |

## 9. Unresolved

- **U1**: ITU-ENT-001, step 1. The set of entities that provide a menu to a spectator has no specification.
  Step 4 has no recording. Experiment E3 decides it.
- **U4**: the clientbound packet that shows a cooldown on the item has no specification here. Without it,
  the client does not show a cooldown that only the server started.
- **U5**: no recording shows what the client does with the entry 8 of its own player. When the client ignores
  it, the animation of a claimed use continues until the player releases the key. The uses of the server
  stay correct. Experiment E6 decides it.
- **U6**: ITU-CAN-001 names an idle time and a game event. No recording shows them, and mcrs implements neither
  of them.
