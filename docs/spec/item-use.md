# Item use: the use of an item and of an entity

Version: see `assets/minecraft/version.json`.

This document states two server effects of a player that holds an item: the stop of a use without
release (the action `cancel_use_item`), and the order of an interaction with an entity when the held
item is on cooldown. It also states how the packets of one click become one use, and the events that
a user of the library gets for that use. `entity-damage.md`, DMG-SHD-005, gives the layout of the packet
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
- **Point**: the place on the target that the player clicked, in world coordinates.

### 0.2 Provenance

The labels are those of `dispenser.md`, section 0.2. Section 7 lists the experiments. A rule with the
label `design` has none.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `ITU-CAN` | the action `cancel_use_item` |
| `ITU-ENT` | the interaction with an entity |
| `ITU-CLK` | the packets of one click |
| `ITU-REF` | the refusal of a step |
| `ITU-EVT` | the events of a use |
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

## 4. The refusal of a step

**ITU-REF-001** (`design`, semantic, confidence: high). The server ignores `interact` and `use_item`
while the client has not loaded the level, and in the whole dead state of the player (`player-death.md`,
PLD-DTH-003 and PLD-DTH-005). There is no event and no acknowledgement.

**ITU-REF-002** (`design`, semantic, confidence: high). The server checks each step when its packet
arrives. The first condition that is true refuses the step:

| Order | Reason | Condition |
|-------|--------|-----------|
| 1 | look | the yaw or the pitch of the packet is not a finite number |
| 2 | spectator | the player is in spectator mode |
| 3 | cooldown | the item in the hand of the step is on cooldown |
| 4 | target | the target is dead, is a player in spectator mode, or is the player itself |
| 5 | reach | the target is out of reach (ITU-REF-003) |

The reason 1 applies only to `use_item`. The reasons 4 and 5 apply only to `interact`. An `interact` with
the id of no entity in the dimension of the player gives no event.

**ITU-REF-003** (`source_suggested_black_box_confirmed`, semantic, confidence: high). The entity is in
reach as RCH-VAN-002 of `reach.md` states. The box of an `interaction` entity has the size of its entity
data (`client-entities.md`, CENTS-DATA-006).

**ITU-REF-004** (`design`, semantic, confidence: medium). The point is the position of the entity on the
server plus the location of the packet. The distance from the eye to the point must obey the limit of
RCH-VAN-002 too. Without this rule, a client can give a user of the library a point at any distance.

**ITU-REF-005** (`design`, semantic, confidence: medium). A step with the off hand gives no event when the
off hand is empty. The client sends such a step after a main hand that has no effect (ITU-CLK-001).

## 5. The events of a use

**ITU-EVT-001** (`design`, semantic, confidence: high). The server gives one check event for each hand of
a click: at the first step of that hand that is not refused. The event has the player, the hand, the
look of the player, the held mark, and the target with its point when the step is an `interact`. The
look is the look of the packet for `use_item`, and the last look of the player for `interact`.

**ITU-EVT-002** (`design`, semantic, confidence: high). A user of the library can claim the use in the
check event. Only the first claim succeeds. A claim covers all the later steps of the click, for both
hands. Those steps give no check event.

**ITU-EVT-003** (`design`, semantic, confidence: high). After the check, each step gives one request event
with its state: open, refused with its reason, or claimed. An `interact` gives the request for the
entity, and a `use_item` gives the request for the item. Vanilla behaviour and the plugins act on an open
request. Thus an item acts at its own step, also when the click was on an entity (ITU-ENT-001).

**ITU-EVT-004** (`design`, semantic, confidence: high). A `use_item_on` starts or continues a click
(ITU-CLK-002), and `block-placing.md` states its result. A `use_item` that follows it in the click gives
its own check event.

## 6. The cooldown and the acknowledgement

**ITU-CDN-001** (`design`, semantic, confidence: medium). The cooldown group of a stack is the field
`cooldown_group` of its component `use_cooldown`. Without that field, the group is the item of the
stack. A cooldown has an end tick, and the group is active in each tick before the end tick.

**ITU-ACK-001** (`documentation`, semantic, confidence: medium). The server acknowledges the sequence of
each `use_item`, refused or not, as it acknowledges a `use_item_on` (`block-placing.md`, PLC-SEQ-001 and
PLC-SEQ-006). The requests of one tick share one acknowledgement with the highest sequence. The client
drops its prediction of the blocks with that packet.

## 7. Experiments

| Experiment | Steps | Rules |
|------------|-------|-------|
| E1 | Draw a bow, send the action 7, read the entity data packets, the game events and the arrows. Send it again when not using. | ITU-CAN-001 |
| E2 | Hold an ender pearl on cooldown. Right-click a saddled horse and a villager. Repeat with no cooldown. Read the passenger and the menu packets. | ITU-ENT-001 |
| E3 | Hold a stack with `equip_on_interact` and right-click a sheep. Read the game events and the hand stack. Repeat in creative mode. | ITU-ENT-001 |
| E4 | Connect the vanilla client through a proxy that records each packet. Press the use key for one client tick on a pig, on stone and on nothing. Use these pairs of main hand and off hand: stick and stone, nothing and snowball, snowball and stone, stick and nothing. Hold the key for 20 client ticks. Read the packets between two `client_tick_end` packets. | ITU-CLK-001, ITU-CLK-003 |
| E5 | Send `use_item` with the sequence 5 and `use_item_on` with the sequence 6 between two ticks. Read `block_changed_ack`. Send `use_item` with the sequence -1. Read the disconnect. | ITU-ACK-001 |

## 8. Unresolved

- **U1**: ITU-ENT-001, step 1. The set of entities that provide a menu to a spectator has no specification.
- **U2**: ITU-CLK-001 and ITU-CLK-003 have no recording. Experiment E4 decides them.
- **U3**: ITU-ACK-001 has no recording. Experiment E5 decides it.
- **U4**: the clientbound packet that shows a cooldown on the item has no specification here. Without it,
  the client does not show a cooldown that only the server started.
