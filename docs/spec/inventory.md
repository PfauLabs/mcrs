# Player inventory: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states the slots of a player, the inventory menu, the selected slot and the insert
rule. It also states the creative inventory, the state id with the resync, and the close of a
menu.

`inventory-transactions.md` states the request, the operations and the clicks. `item-stack.md`
states the stack. `persistence.md` states the player file. This document refers to their rules by
id.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla server**, **clientbound**, **serverbound**: as `login.md`,
  section 0.1, defines them.
- **Stack**, **empty stack**, **count**, **maximum stack size**: as `item-stack.md`, section 0.1,
  defines them.
- **Holder**, **slot**, **slot reference**, **cursor**, **operation**, **request**, **slot limit**,
  **capacity**, **take filter**, **place filter**, **dropped stack**, **edge**, **clicked slot**,
  **drag**, **plugin**, **denial**: as `inventory-transactions.md`, section 0.1, defines them.
- **Player inventory**: the holder of a player that has the 41 slots of INV-SLT-001.
- **Hotbar**: the slots 0 through 8 of the player inventory.
- **Main slots**: the slots 0 through 35 of the player inventory. The hotbar is a part of them.
- **Armour slots**: the slots 36 through 39 of the player inventory.
- **Off-hand slot**: the slot 40 of the player inventory.
- **Craft grid**: the holder of a player that has the 4 slots of the 2 by 2 grid.
- **Craft result**: the holder of a player that has the one result slot of the craft grid.
- **Selected slot**: the slot of the hotbar that is the main hand of the player (INV-SEL-001).
- **Menu**: an ordered list of slot references that a player has open. Each entry has a menu index.
- **Inventory menu**: the menu of INV-MNU-001. Each player always has one.
- **Open menu**: the menu that the clicks of a player go to (INV-MNU-002).
- **Container id**: the number that names a menu of a player in the menu packets.
- **Menu type**: an entry of the `minecraft:menu` registry. The vanilla client selects the screen
  of a menu by its menu type.
- **Button entry**: an entry of a menu that the opener declares as a button (INV-MNU-012).
- **Gesture**: an action of a player with a mouse button or with a key in a menu screen.
- **Press**: the message that tells the plugins which gesture a player made on a button entry
  (INV-MNU-013). The act of a mouse button is a mouse press, not a press.
- **Mouse press**, **mouse release**, **Shift**: as `client-inventory.md`, section 0.1, defines
  them.
- **Primary button**, **secondary button**: the left and the right mouse button.
- **Opener**: the block, the entity or the plugin that opens a menu for a player.
- **State id**: a number of a menu that the server and the client use to find a lost update
  (INV-SYN-001).
- **Client view**: what the server knows of the stack that the client holds for a slot
  (INV-SYN-002).
- **Uncovered slot**: a slot of `P[0]` through `P[35]`, or `P[40]`, for which the open menu has no
  entry. The inventory menu has no uncovered slot.
- **Alike stack**: a stack in a slot that can accept more items of a given stack (INV-INS-001).
- **Infinite materials**: the ability that a player in creative mode has.
- **Dimension change**: as `dimension-change.md`, section 0.1, defines it.

### 0.2 Provenance

The labels are those of `inventory-transactions.md`, section 0.2. A rule states its kind after the
label (`README.md`, section "Semantics, not accidents").

### 0.3 Artefacts cited

- `assets/mcrs/reports/packets.json`: the packet id report of the game. It gives the packet names
  that this document uses.
- The data pack of the game: the `minecraft:equippable` component of each item, and the
  enchantment effect `minecraft:prevent_armor_change`.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `INV-SLT` | the holders and the slots of a player, their slot limits and filters |
| `INV-MNU` | the inventory menu and the open of another menu |
| `INV-SEL` | the selected slot and the hand actions |
| `INV-INS` | the insert rule |
| `INV-CRE` | the creative inventory and the operations that make items |
| `INV-SYN` | the state id, the client view and the packets that the server sends |
| `INV-CLS` | the cursor stack and the craft grid when a menu closes, the player leaves or the player changes dimension |
| `INV-SAV` | the player file |

### 0.5 Notation

The notation is that of `inventory-transactions.md`, section 0.5. `P[i]` is the slot `i` of the
player inventory. `M[i]` is the entry with the menu index `i` of the inventory menu.

## 1. The slots of a player

**INV-SLT-001** (`source_suggested_black_box_confirmed`, wire). The player inventory has 41 slots.
The `set_player_inventory` packet uses these indices. The `Slot` field of the player file uses
the indices `0..35` (INV-SAV-001).

| Index | Name | Slot limit | Filters |
|-------|------|------------|---------|
| `0..8` | hotbar | 99 | none |
| `9..35` | the main slots that are not in the hotbar | 99 | none |
| 36 | feet | 1 | INV-SLT-003, INV-SLT-004 |
| 37 | legs | 1 | INV-SLT-003, INV-SLT-004 |
| 38 | chest | 1 | INV-SLT-003, INV-SLT-004 |
| 39 | head | 1 | INV-SLT-003, INV-SLT-004 |
| 40 | off hand | 99 | none (INV-SLT-005) |

**INV-SLT-002** (`design`, semantic). A player has four holders: the player inventory, the cursor,
the craft grid and the craft result. The craft grid has the slots `0..3`, in rows from the top
left. The craft result has the slot 0. The slot limit of each of these six slots is 99. An action
that states "each slot of the player" applies to each slot of the four holders. Reason: issue 521
decides that the cursor stack is a slot of the player.

**INV-SLT-003** (`source_suggested`, semantic). The place filter of an armour slot permits a stack
when each of these conditions is true:

- the stack has the `minecraft:equippable` component;
- the `slot` of that component is the name of the armour slot;
- that component has no `allowed_entities`, or `allowed_entities` contains `minecraft:player`.

The component is the effective component of the stack (`item-stack.md`, STK-PAT-002). Its shape is
in `item-stack.md`, STK-SHP-028. The names of the armour slots are `feet` for `P[36]`, `legs` for
`P[37]`, `chest` for `P[38]` and `head` for `P[39]`. A stack without the component does not go into
an armour slot.

`allowed_entities` is an entity type set (`item-stack.md`, STK-SHP-030). It contains
`minecraft:player` as `item-stack.md`, STK-SHP-031, states:

- A list contains `minecraft:player` when an element of the list is `minecraft:player`.
- A tag contains `minecraft:player` when `minecraft:player` is a resolved member of that tag of the
  registry `minecraft:entity_type` (`registry.md`, REG-TAG-005). The filter uses the members at
  the time of the request. Thus a data pack can change the result.
- The empty list does not contain `minecraft:player`.

For example, `minecraft:carved_pumpkin` has the slot `head` and no `allowed_entities`, so it can go
into `P[39]`. `minecraft:shield` has the slot `offhand`, so it does not go into an armour slot.

**INV-SLT-004** (`source_suggested`, semantic). The take filter of an armour slot refuses when
these two conditions are true:

- the stack of the slot has an enchantment with the effect `minecraft:prevent_armor_change`;
- the player is not in creative mode.

In each other case the take filter permits.

ENCH-MRK-001 of `enchantment-effects.md` states when a stack has an enchantment with the effect. The
component `minecraft:stored_enchantments` does not count. Thus an enchanted book in an armour slot
does not lock the slot. In the vanilla data pack, only `minecraft:binding_curse` has this effect. A
data pack can add the effect to another enchantment, or remove it.

**INV-SLT-005** (`design`, semantic). The off-hand slot has no take filter and no place filter.
It accepts each stack in each edition, and no configuration changes this. Reason: decision of the
owner in issue 521. A later version of Bedrock Edition gives the player a full second hand, so the
off hand accepts each item and mcrs needs no switch.

**INV-SLT-006** (`source_suggested_black_box_confirmed`, semantic). The place filter of the slot of
the craft result refuses each stack. Its take filter belongs to the specification of the craft.

**INV-SLT-007** (`design`, semantic). The filters of this section apply to a request. They do not
apply to the `set` operation (INV-CRE-001) or to a command. Reason: a command and the creative
inventory must be able to fill each slot.

**INV-SLT-008** (`design`, semantic). Until the specification of the craft exists, the slot of the
craft result holds the empty stack. A change of the craft grid does not change it. Reason: the
specification of the craft states the content of the slot. The vanilla server shows
the result of a recipe there. The vanilla server sends `M[0]` at each change of the craft grid, and each such packet
increases the state id. Thus a parity test must compare neither `M[0]` nor a state id before that
specification exists.

## 2. The inventory menu

**INV-MNU-001** (`source_suggested_black_box_confirmed`, wire). The inventory menu has the
container id 0 and 46 entries.

| Menu index | Slot |
|------------|------|
| 0 | the slot of the craft result |
| `1..4` | the slots `0..3` of the craft grid |
| 5 | `P[39]`, head |
| 6 | `P[38]`, chest |
| 7 | `P[37]`, legs |
| 8 | `P[36]`, feet |
| `9..35` | `P[9]` through `P[35]` |
| `36..44` | `P[0]` through `P[8]` |
| 45 | `P[40]`, off hand |

The inventory menu has no data values.

**INV-MNU-002** (`source_suggested_black_box_confirmed`, semantic). The inventory menu exists from
the join of the player until the player leaves. No packet opens it. The open menu is the inventory
menu when the player has no other menu open. The inventory menu is always valid for the player
(ITX-JAV-001, check 3).

**INV-MNU-003** (`source_suggested`, semantic). The button of the swap click names a slot of the
player inventory (ITX-JAV-010). The buttons `0..8` name `P[0]` through `P[8]`. The button 40 names
`P[40]`. This rule applies to each menu.

**INV-MNU-004** (`source_suggested_black_box_confirmed`, semantic). A quick move in the inventory
menu has the
destination list of the first row whose condition is true (ITX-JAV-009). `e` is the `slot` of the
`minecraft:equippable` component of the stack of `S`. `A(e)` is the entry of the inventory menu
for that armour slot.

| # | Condition | Destinations, in order |
|---|-----------|------------------------|
| 1 | `S` is `M[0]`. | `M[44]` down to `M[9]` |
| 2 | `S` is one of `M[1]` through `M[8]`. | `M[9]` up to `M[44]` |
| 3 | `e` is `head`, `chest`, `legs` or `feet`, and `A(e)` holds the empty stack. | `A(e)` |
| 4 | `e` is `offhand`, and `M[45]` holds the empty stack. | `M[45]` |
| 5 | `S` is one of `M[9]` through `M[35]`. | `M[36]` up to `M[44]` |
| 6 | `S` is one of `M[36]` through `M[44]`. | `M[9]` up to `M[35]` |
| 7 | `S` is `M[45]`. | `M[9]` up to `M[44]` |

The repeat of a quick move (`inventory-transactions.md`, ITX-JAV-026) applies to each row,
also to `M[0]`. Each pass uses the first row whose condition is true at the start of that pass.
For example, `M[9]` holds 64 carved pumpkins, and `A(head)` and the hotbar hold the empty stack.
The first pass uses row 3 and puts 1 carved pumpkin in `A(head)`. The second pass uses row 5 and
puts 63 carved pumpkins in `M[36]`.

Rows 3 and 4 do not read `allowed_entities`. When the place filter of the one destination
refuses, the click moves no item. Section 11, U4, asks the owner about the kind of this result.
Deviation D4 of `inventory-transactions.md` does not show in
this menu.

**INV-MNU-005** (`source_suggested_black_box_confirmed`, semantic). In the inventory menu, pick up
all cannot take from `M[0]` (ITX-JAV-011). The inventory menu permits a drag to each entry
(ITX-JAV-017).

**INV-MNU-006** (`source_suggested`, semantic). A player on the server can always drop items. Thus
the last condition of ITX-JAV-013 is always true.

### 2.1 The open of another menu

**INV-MNU-007** (`source_suggested`, semantic). The server opens a menu other than the inventory
menu for a player in these steps:

1. When the open menu is not the inventory menu, the server closes it as INV-CLS-002 states. It
   sends `container_close` with the container id of that menu. It then does the steps of
   INV-CLS-001.
2. The new menu gets its container id (INV-MNU-008).
3. The server sends `open_screen` for the new menu (INV-MNU-009).
4. The server sends `container_set_content` for the new menu, with the state id 1 (INV-SYN-001).
   The client view of each entry of the new menu and of the cursor becomes the sent stack.
5. When the new menu has data values, the server sends one `container_set_data` packet for each
   data value.
6. The new menu becomes the open menu.

The server does the six steps in one tick, before the next comparison of INV-SYN-003. The packets
are in the order of the steps. When step 1 closes a menu, it empties the cursor before the new
menu exists. Thus the cursor of the new menu then holds the empty stack.

The vanilla client also accepts `open_screen` without `container_close` before it. With the
`container_close` of step 1, the vanilla client closes the screen of the replaced menu first. It
then shows the new screen and puts the mouse pointer at the centre of the window. INV-MNU-011
states the cursor when the inventory menu is the open menu.

**INV-MNU-008** (`source_suggested`, semantic). Each player has a menu counter. The counter is
0 when the player joins. Step 2 of INV-MNU-007 sets the counter to `(counter mod 100) + 1`. The new
menu gets this value as its container id. Thus the first menu after the join has the container id
1, and the container ids are 1 through 100 in turn.

A new menu never has the container id of the menu that it replaces. Thus a `container_click` for
the replaced menu fails check 1 of ITX-JAV-001. The vanilla server sets the counter to 0 again at a
respawn. A parity test must not compare a container id after a respawn.

**INV-MNU-009** (`source_suggested_black_box_confirmed`, wire). The `open_screen` packet has these
fields, in this order:

1. the container id, a VarInt;
2. the menu type, a VarInt: the network id of the entry in the `minecraft:menu` registry;
3. the title, a text in the wire form of TXT-NBT-003.

The opener gives the title. The vanilla client shows the title in the screen of the menu. For
example, the vanilla server gives the translatable text `container.chest` to a chest without a
custom name.

**INV-MNU-010** (`design`, semantic). When the opener gives no title, the title of the menu is the
empty text (TXT-MOD-004). The `open_screen` packet then carries the bytes `08 0000` as the title.
The vanilla client then shows no text in the place of the title. Reason: the packet has no form
without a title. The game has no default title for a menu type, because each opener gives its own
title. For example, a chest and a barrel have the same menu type and different titles.

**INV-MNU-011** (`design`, semantic). When the inventory menu is the open menu, step 1 of
INV-MNU-007 does nothing. The cursor stack stays in the cursor slot. The `container_set_content`
packet of step 4 carries that stack as the cursor, and the screen of the new menu shows it.
The vanilla server sends the empty stack as the cursor and keeps the stack where the player cannot
see it. Reason: each player has one cursor slot (INV-SLT-002), and the player can see each stack
that the player holds. See deviation D8.

### 2.2 The button entries

**INV-MNU-012** (`design`, deviation). The opener of a menu can declare entries of that menu as
button entries. While that menu is open, the slot of a button entry refuses each take and each place
of a click. This applies to each click kind:

- a click on the button entry gives no operation, and clone copies no stack;
- a quick move puts no items into the button entry (ITX-JAV-009);
- pick up all takes no items from the button entry (ITX-JAV-011);
- a drag puts no items into the button entry (ITX-JAV-018, ITX-JAV-020);
- a swap neither takes from the slot `H` nor puts items into it, when `H` is the slot of a button
  entry (ITX-JAV-010);
- the insert of a swap skips the slot of a button entry (ITX-JAV-010, row 9).

This rule applies only to clicks. A command, a pickup or a plugin can change the stack of a button
entry.

The vanilla client does not know which entries are button entries. Thus its local result can move
the stack of a button entry. After the click, the server does ITX-JAV-004 and INV-SYN-011, and the
client gets back the stacks that the server holds. This paragraph has the label `source_suggested`
for the client.

Reason: the stack of a button entry is a picture. The player does not own that stack. See deviation
D9.

**INV-MNU-013** (`design`, deviation). A click on a button entry gives one press when it passes the
checks of ITX-JAV-001 and the table has a row for it. The press names the player, the menu, the
entry and the gesture.

| Click kind | Button | Gesture |
|------------|--------|---------|
| pick up | 0 | the primary button |
| pick up | 1 | the secondary button |
| quick move | 0 | the primary button with Shift |
| quick move | 1 | the secondary button with Shift |
| swap with a hotbar key | `0..8` | the hotbar key of the slot `P[button]` |
| swap with a hotbar key | 40 | the off-hand key |
| throw | 0 | the drop key, for one item |
| throw | each other value | the drop key, for the full stack |
| clone | each value | the pick key |

A drag whose set has only one entry also gives a press when that entry is a button entry. The end
packet gives it (ITX-JAV-018). The gesture is the primary button for the drag kind 0 and the
secondary button for the drag kind 1. The drag kind 2 gives no press. A drag whose set has two or
more entries gives no press.

A click that gives a press makes no request. Thus it does not reach the denial point (ITX-ATM-008).
Each other click on a button entry gives no press. INV-MNU-014 states the pick up all.

Reason: the plugin decides which gestures have a result, so it must receive each gesture that the
server can identify. A player can hold a stack and move the mouse a little during a click. The
client then sends a drag with one entry, not a pick up (CCS-DRG-002). For the player, the two are
the same gesture.

**INV-MNU-014** (`design`, deviation). A click of the click kind pick up all on a button entry gives
no press. The vanilla client sends this click at the release of a double click (CCS-DBL-002). The
clicks that it sends for the second mouse press depend on the cursor stack that it shows at that
time (`source_suggested`):

| Cursor stack of the client at the second mouse press | Clicks for the second mouse press and its release |
|------|------|
| the empty stack | pick up, then pick up all |
| each other stack | only pick up all |

The first mouse click on a button entry puts the stack of the entry in the cursor of the client. The
answer of the server empties that cursor again. On a slow connection, the answer arrives after the
second mouse press. A player can also hold a stack before the double click. In these two cases, the
second mouse click arrives only as pick up all, and it gives no press.

Reason: the server cannot tell the two rows of the table apart. The packet of pick up all does not
state which cursor stack the client showed at the second mouse press. On a slow connection, three
mouse clicks can give pick up, pick up and pick up all. On a fast connection, two mouse clicks give
the same three clicks. With a press for pick up all, each double click on a fast connection gives
one press too many. An absent press is the smaller defect, because the player can click again.

**INV-MNU-015** (`design`, deviation). ITX-JAV-016 states a click on a button entry while a drag is
open. The click resets the drag and gives no press.

**INV-MNU-016** (`source_suggested`, client agreement). One double click with Shift can give up to
three presses for one button entry. It can also give a press for other button entries. The vanilla
client sends these quick moves (CCS-DBL-003):

1. one at each of the two mouse presses, for the entry at the pointer, when the cursor is empty;
2. at the release, one for each entry of the same holder whose stack has the item and the components
   of the remembered stack. The entry at the pointer can be one of them.

With a cursor stack, step 1 sends only one quick move, at the first mouse release (CINV-GES-002).
The remembered stack is the stack that the entry showed at the last quick move of step 1. When that
stack is the empty stack, step 2 sends no quick move.

The counts of the stacks have no effect on the equality. The server cannot tell these clicks from
single clicks. Thus each of them gives a press by INV-MNU-013.

## 3. The selected slot and the hand actions

**INV-SEL-001** (`source_suggested_black_box_confirmed`, semantic). Each player has a selected
slot, a number in the range `0..8`. The main hand of the player is the stack of `P[n]`, where `n`
is the selected slot. A change of the selected slot moves no stack. The selected slot of a new
player is 0.

**INV-SEL-002** (`source_suggested`, semantic). The serverbound `set_carried_item` packet has one
short. When the value is in the range `0..8`, it becomes the selected slot. When the value changes
the selected slot and the player uses the item of the main hand, that use stops. The server
ignores each other value and keeps the connection.

**INV-SEL-003** (`source_suggested_black_box_confirmed`, wire). The clientbound `set_held_slot`
packet has one VarInt, the selected slot. The server sends it in each of these cases:

- when the player joins;
- when the server sends the full state of the player again, after a respawn or a change of
  dimension;
- when the server changes the selected slot itself.

The server does not send it as an answer to `set_carried_item`.

**INV-SEL-004** (`source_suggested_black_box_confirmed`, semantic). The `player_action` packet
with the status 4 or 5 drops from the selected slot. `n` is the selected slot. The status 4 gives
the request `drop(P[n], count(P[n]))`. The status 5 gives the request `drop(P[n], 1)`. When
`P[n]` holds the empty stack, the server does nothing. The server ignores the packet of a
spectator. IEN-SPN-001 states the item entity. After the drop, the client view of `P[n]` is the
stack that the server holds. ITX-JAV-022 states the result when a plugin denies the request.

**INV-SEL-005** (`design`, semantic). The `player_action` packet with the status 8 gives the
request `swap(P[n], P[40])`, where `n` is the selected slot. When the two slots hold the empty
stack, the server does nothing. When the request applies and the player uses an item, that use
stops. The server ignores the packet of a spectator. Reason: a request is the only path that
changes a slot, so the filters of the two slots apply with no other rule.

**INV-SEL-006** (`design`, client agreement). When the request of INV-SEL-005 has a rejection or
a denial (ITX-JAV-022), the client view of `P[n]` and of `P[40]` becomes not known. The
comparison of INV-SYN-003 then sends the two stacks. Reason: the server does not know what the
client shows for the two slots, so it sends both. ITX-JAV-025 states that the vanilla client
changes neither slot before the answer. By default, the two slots have no filter (INV-SLT-001,
INV-SLT-005). Only a filter that a plugin gives to `P[n]` or to `P[40]` can cause such a
rejection.

## 4. The insert rule

**INV-INS-001** (`source_suggested_black_box_confirmed`, semantic). The insert rule puts the items
of a stack `T` into the player inventory. A slot holds an alike stack when each of these
conditions is true:

- the slot holds a stack with the item and the components of `T` (STK-EQ-001);
- that stack can stack (STK-EQ-003);
- its count is smaller than the capacity of the slot for it.

While `T` has items, the server selects the first slot of this list and moves items to it:

1. the selected slot, when it holds an alike stack;
2. the off-hand slot, when it holds an alike stack;
3. the first main slot that holds an alike stack, from `P[0]` to `P[35]`;
4. the first main slot that holds the empty stack, from `P[0]` to `P[35]`.

The slot receives as many items as its capacity permits. The insert ends when `T` has no items or
when the list gives no slot. The insert rule never fills an armour slot. It never fills an
off-hand slot that holds the empty stack. A stack with a damage value above 0 cannot stack. Thus
it goes only to a main slot that holds the empty stack.

**INV-INS-002** (`design`, semantic). The insert rule has one result: the number of items that
found no room. The caller decides what these items become. This table lists the callers.

| Caller | The items that found no room |
|--------|------------------------------|
| a pickup of an item entity | IEN-PCK-002, IEN-PCK-005, IEN-PCK-006 |
| the `give` command | IEN-SPN-004 |
| the displaced stack in row 9 of ITX-JAV-010 | a dropped stack of the request |
| the cursor stack and the craft grid at a menu close, a leave or a dimension change (INV-CLS-001, INV-CLS-003) | an item entity, IEN-SPN-001 |

**INV-INS-003** (`design`, semantic). At each step of INV-INS-001, the insert rule does not select
a slot whose place filter refuses the stack `T`. This applies to each caller of INV-INS-002:

- the pickup of an item entity;
- the `give` command;
- row 9 of ITX-JAV-010;
- the close of a menu, a leave and a dimension change (INV-CLS-001, INV-CLS-003).

The items that find no room go to the caller, as INV-INS-002 states.

| Before the insert | After the insert |
|-------------------|------------------|
| A plugin refuses each stack in `P[3]`, which holds 10 stone. `T` is 20 stone. | `P[3]` holds 10. The 20 stone go to the other main slots. |
| As the row above, and each other main slot holds dirt. | `P[3]` holds 10. The 20 stone find no room. |

Reason: a plugin can give each slot a place filter. A slot that refuses must not stop or capture
an insert while another slot has room. The vanilla server has no such slot, so the default
behaviour does not change. See deviation D7.

## 5. The creative inventory

The vanilla client does not send a click for its creative inventory screen. It computes the
result and sends one `set_creative_mode_slot` packet for each slot that changed.

**INV-CRE-001** (`design`, semantic). `set(X, stack)` is an operation that only the edge can add
to a request. It puts a given stack, or the empty stack, in the slot `X`. It reads no filter and
no slot limit. The stack that `X` held does not go to another slot. ITX-ATM-005 does not apply
to a request that has a `set`. A `set` applies when `X` exists; in the other case the rejection is
`no_such_slot`. Reason: issue 660 lists the creative set as an operation, and the clicks of
INV-CRE-005 make items. This rule answers question Q1 of `inventory-transactions.md`.

**INV-CRE-002** (`source_suggested_black_box_confirmed`, wire). The serverbound
`set_creative_mode_slot` packet has a short, the slot number, and a wire stack with length prefix
(STK-NET-007). STK-NET-009 applies to the stack.

**INV-CRE-003** (`source_suggested`, semantic). The server does these checks on the packet, in
this order. The first check that fails ends the work on the packet. The server then changes no
slot, and INV-CRE-006 applies.

1. The player has infinite materials.
2. The feature flags of the world enable the item of the stack.
3. The stack is the empty stack, or its count is not larger than its maximum stack size.
4. The slot number is in the range `1..45`, or it is negative.

A negative slot number is a creative drop. IEN-SPN-007 states one more check for it, the
counter of the connection, after check 4.

**INV-CRE-004** (`source_suggested`, semantic). A packet that passes the checks with a slot number
`i` in the range `1..45` gives the request `set(M[i], stack)`. `M[i]` is an entry of the
inventory menu, also when the player has another menu open. The client view of `M[i]` becomes
that stack. Thus the server sends no packet for the slot when the request applies. An armour slot
can hold a stack that its place filter refuses, with a count above 1.

**INV-CRE-005** (`design`, semantic). Two clicks make items with the `set` operation:

- The clone click of ITX-JAV-012 gives `set(C, stack)`. The stack is a copy of the stack of `S`
  with the count `max(S)`.
- The drag of drag kind 2 of ITX-JAV-020 gives one `set(X, stack)` for each slot `X` that changes.
  One `set(C, stack)` follows, with the count that ITX-JAV-020 states.

The conditions and the counts are those of ITX-JAV-012 and ITX-JAV-020.

**INV-CRE-006** (`design`, client agreement). A packet that fails a check of INV-CRE-003 with a
slot number `i` in the range `0..45` is a claim of the client. The client view of `M[i]` becomes
the stack of the packet. The comparison of INV-SYN-003 then sends the stack that the server holds,
when the two differ. INV-SYN-006 states the time of that packet for an entry that the open menu does
not have. A packet with each other slot number changes no client view.

Reason: a refusal has the path of each other change (INV-SYN-004), and the client must not keep a
stack that the server does not hold. A denial of the request of INV-CRE-004 has the same result
(ITX-JAV-022). See deviation D3.

**INV-CRE-007** (`source_suggested`, semantic; `design` for the order; confidence high). A
`set_creative_mode_slot` packet whose stack does not decode closes the connection. `compression.md`,
FRAME-009, states the disconnect packet. The server changes no slot. It sends no packet for the slot,
and INV-CRE-006 does not apply.

The stack does not decode in the cases of STK-NET-003, STK-NET-009 and STK-NET-010, and when a
text of a component is not valid (`text-component.md`, TXT-NBT-007). An example is a text with an
inline dialog that is not valid (`dialog.md`, DLG-WIRE-007).

The decode comes before the checks of INV-CRE-003. Thus the result is the same for a player with no
infinite materials. Reason: a refusal needs the stack of the packet for the client view
(INV-CRE-006), and the budget of `nbt-quota.md`, NBQ-UNIT-001, also applies at the decode. See
deviation D12.

Experiment: `translation-nbt.md`, TRN-EXP-003, shows the close for a creative player. To confirm
the reference of D12, send the same stack as a player in survival mode.

## 6. The state id and the client view

**INV-SYN-001** (`source_suggested`, wire). Each menu has a state id. It starts at 0 when the menu
starts to exist. Before the server sends a `container_set_content` packet or a
`container_set_slot` packet for the menu, it sets the state id to `(state id + 1) & 32767`. The
packet carries the new value. No other packet changes the state id. The `container_click` packet
carries the last state id that the client received for the menu.

**INV-SYN-002** (`source_suggested`, client agreement). For each entry of the open menu and for
the cursor, the server keeps a client view. While another menu is open, the server also keeps the
client view of each entry of the inventory menu. A client view is one of these:

- not known;
- a stack: the stack that the server sent last for the slot, or the stack of a
  `set_creative_mode_slot` packet for the slot (INV-CRE-004, INV-CRE-006);
- a hashed stack: the value that the last `container_click` packet gave for the slot.

The server holds a stack that matches a client view when one of these conditions is true:

- the client view is a stack, and the two stacks are equal (STK-EQ-002);
- the client view is a hashed stack, and it matches the stack of the server (STK-HSH-003).

A client view that is not known matches no stack.

**INV-SYN-003** (`source_suggested_black_box_confirmed`, client agreement; unspecified for the
number of comparisons in one tick). The server compares at least one time in each tick of the
player. It also compares after each `container_click` packet that passes the checks of
ITX-JAV-001 and has the state id of the server. Row 1 of ITX-JAV-004 states the other case.

For each entry of the open menu that does not match its client view, the server sends the stack
in a `container_set_slot` packet. When the cursor stack does not match its client view, the server
sends it in a `set_cursor_item` packet. The client view of each slot that the server sends becomes
the sent stack. ITX-JAV-004 states the same comparison after a click. INV-SYN-011 states the packets
for an uncovered slot.

The server can compare more than one time in a tick, and then sends more than one packet for one
slot. The client view after the last packet of the tick is the same in each case.

Experiment: run the probe scenario `tools/mcrs_minecraft_probe/scenarios/give_shared_rules.json`.
From the console, run `execute as @a run give A minecraft:stone 1` with three players online. `A`
gets three `container_set_slot` packets for slot 36, with the counts 1, 2 and 3. Then `A` sends a
pickup click on slot 36 with the result that the server computes: no packet comes. `A` sends a
pickup click on the empty slot 37 with the stone on the cursor and no changed slot: `A` gets
`container_set_slot` for slot 37 with the stone, and `set_cursor_item` with the empty stack. At the end
of the scenario, one command summons two item entities of one cobblestone each at `A`. `A` picks
them up and gets two `container_set_slot` packets for slot 40, with the counts 1 and 2. The
number of packets in the steps `sync-one-tick` and `sync-tick-pickup` is unspecified. A parity
test compares only the last stack of each slot in these steps.

**INV-SYN-004** (`design`, client agreement). Outside the cases of INV-SYN-005, a change of an
entry of the open menu or of the cursor reaches the client by the comparison of INV-SYN-003. This
does not depend on the cause of the change: a request, a pickup, a command, the use of an item or
another plugin. Reason: one path gives the
same result for each writer of a slot, and issue 409 decides it for a refused click.

**INV-SYN-005** (`source_suggested_black_box_confirmed`, wire). A `container_set_content` packet has
the container id, the state id, the stack of each entry of the menu and the cursor stack. The
entries are in the order of the menu index.

The server sends the packet for the inventory menu in each of these cases:

- when the player joins;
- when the server sends the full state of the player again, after a respawn or a change of
  dimension.

The server sends the packet for the open menu in each of these cases:

- when the menu opens (INV-MNU-007, step 4);
- after a click of a spectator or of a dead player (ITX-JAV-001, check 2);
- after a click whose state id is not the state id of the server (ITX-JAV-004, row 1).

INV-SYN-006 states a full content that is due for the inventory menu while another menu is open. The
vanilla server also sends the packet after the use of an item (deviation D11).

After the packet, the client view of each entry and of the cursor is the sent stack. The first
packet after the join has the state id 1 and 46 stacks.

Experiment: in the probe scenario `tools/mcrs_minecraft_probe/scenarios/give_shared_rules.json`,
each of the three players gets `container_set_content` with the state id 1 and 46 stacks at the
join. A pickup click with the state id of the server plus 1, and a click of a spectator, each give
one `container_set_content` with the cursor stack. A teleport to the Nether gives one
`container_set_content`. In the experiment `tools/vanilla-server/experiments/chat-command-checks`,
a respawn after `kill @s` gives `respawn` and then `container_set_content` with the state id 1 and
46 stacks. A teleport to the Nether and back to the Overworld each give `respawn` and then one
`container_set_content`.

**INV-SYN-006** (`source_suggested_black_box_confirmed`, client agreement). The server compares
only the open menu. While another menu is open, a change of an entry of the inventory menu that
the open menu does not have sends no packet. Such entries are the armour slots, the off-hand slot
and the craft grid. INV-SYN-011 states the one exception.

These statements also apply while another menu is open (`design`, deviation D11):

- A `set_creative_mode_slot` packet changes the client view of `M[i]` in the inventory menu
  (INV-CRE-004, INV-CRE-006). When the open menu does not have that slot, the server sends no packet
  for it.
- The server does not send a full content that is due for the inventory menu. The client view of
  each entry of the inventory menu becomes not known.

The first comparison after that menu closes sends each entry of the inventory menu that does not
match its client view. The craft result is not in this rule. The specification of the craft states
when the server sends it.

**INV-SYN-011** (`design`, deviation). The local result of the vanilla client can change an
uncovered slot. The `container_click` packet does not list that slot, because the open menu has no
entry for it (`source_suggested`, ITX-JAV-021). The generic menus have one uncovered slot, `P[40]`.
These clicks can change it:

- a swap with the button 40;
- a swap with a hotbar key whose displaced stack enters `P[40]` (ITX-JAV-010, row 9);
- a take from a craft result, when a craft remainder enters `P[40]` by the insert rule.

After each `container_click` packet that names the open menu, the client view of each uncovered slot
in the inventory menu becomes not known. This applies also to each of these clicks:

- a click of a spectator or of a dead player, and a click in a menu that is not valid (ITX-JAV-001,
  checks 2 and 3);
- a click whose state id is not the state id of the server;
- a click that gives a press, and a click whose request has a rejection or a denial.

The exception is a click that fails check 4 of ITX-JAV-001, because its slot index is out of range.
The server ignores that click, and no client view becomes not known.

The server sends each uncovered slot whose client view is not known in each of these two cases:

- A comparison sends a `container_set_slot` packet for an entry of the open menu, or a
  `set_cursor_item` packet. It has no effect if a click listed that entry.
- The server sends the full content of the open menu as the answer to a click (INV-SYN-005).

The packet for an uncovered slot is a `container_set_slot` with the container id 0 (CINV-RCV-001).
It goes out in the same comparison. When a comparison sends no packet for the open menu, it also
sends no packet for these slots. The first comparison after the close sends them (INV-SYN-006).

Reason: a click moves items between the slots, or drops them. Thus, when an uncovered slot of the
client is wrong, an entry of the open menu or the cursor is wrong too. A click with a correct local
result gets no packet, as on the vanilla server. In these rare cases, only the uncovered slot is
wrong, and the comparison after the close corrects it:

- The client puts a stack in `P[40]`, but a plugin refuses it there. No other slot has room, so the
  server drops the stack.
- The server denies a swap. Before the next comparison, a second click drops the wrong stack.
- The server puts a craft remainder in `P[40]`, and the client does not know that remainder.
- `P[40]` changes on the server while the menu is open. A swap then moves only a part of the stack
  of `P[40]`, and each entry of the open menu matches.

In one case, no comparison corrects the client. The server closes or replaces a menu while a click
in that menu travels. The click fails check 1 of ITX-JAV-001, so the server ignores it, as the
vanilla server does. No client view becomes not known. An uncovered slot that the client changed
stays wrong until the server sends that slot for another cause.

See deviation D10.

**INV-SYN-007** (`source_suggested_black_box_confirmed`, client agreement). When a menu closes, the
inventory menu takes the client view of each slot that the two menus share. Thus the server does
not send the main slots again after a close. An entry that the closed menu does not have keeps its
client view, also when that view is not known (INV-SYN-011). The state id of the inventory menu does
not change at a close.

**INV-SYN-009** (`source_suggested`, client agreement). At the close of a menu other than the
inventory menu, in each of the two directions, the client view of the cursor becomes the empty
stack. Thus the comparison sends no `set_cursor_item` for the cursor that step 1 of INV-CLS-001
empties. At the close of the inventory menu, the client view of the cursor does not change.

**INV-SYN-008** (`design`, unspecified). The server can also send a `set_player_inventory` packet
for a slot of the player inventory. INV-SYN-010 states its fields. It carries no state id. A parity test must not compare if a change arrives in this packet
or in a `container_set_slot` packet. Reason: the vanilla client shows the same stack for each of
the two.

**INV-SYN-010** (`source_suggested_black_box_confirmed`, wire). The three clientbound slot
packets have these fields, in this order. Each protocol version from 772 to 778 has the same
fields. Only the form of the wire stack changes between the versions.

| Packet | Fields |
|--------|--------|
| `container_set_slot` | the container id, a VarInt; the state id, a VarInt; the slot, a signed 16-bit big-endian integer; a wire stack |
| `set_player_inventory` | the slot, a VarInt, the index of INV-SLT-001; a wire stack |
| `set_cursor_item` | a wire stack |

- **Wire stack:** each field "a wire stack" is the optional wire stack of the version. The empty
  stack is allowed and is the single byte `00` (STK-NET-001).
- **Container id:** the container id 0 names the inventory menu. The vanilla client applies a
  `container_set_slot` packet to the inventory menu when the container id is 0. It applies the
  packet to the open menu when the container id is the id of the open menu. It ignores each other
  packet.
- **Example:** the bytes `00 02 00 24 00` are a `container_set_slot` packet body for the
  inventory menu, the state id 2 and the slot 36, with the empty stack.

Provenance: `source_suggested_black_box_confirmed` for the field order of `container_set_slot`
at 772 and 778, and of `set_player_inventory` and `set_cursor_item` at 772. The fixtures
`crates/data/protocol/mcrs_minecraft_protocol_layout/tests/fixtures/772-items.cap` and
`778-items.cap` in the same directory hold these packets. `source_suggested` for the other
versions, for `set_player_inventory` and `set_cursor_item` at 778, and for the use of the
container id. Confidence: high. See U5.

## 7. The close of a menu, the leave and the dimension change

**INV-CLS-001** (`source_suggested_black_box_confirmed`, semantic). The serverbound
`container_close` packet closes the
open menu. The server does not compare the container id of the packet. The server then does these
steps:

1. The cursor stack enters the player inventory by the insert rule (INV-INS-001). The items that
   find no room become one item entity (IEN-SPN-001). The cursor then holds the empty stack.
2. When the open menu is the inventory menu, each stack of the craft grid does step 1 also. The
   order is from the slot 0 to the slot 3. The craft result then holds the empty stack.
3. The open menu becomes the inventory menu.

The inventory menu continues to exist after the packet. IEN-SPN-006 states the same result for the
cursor stack. A plugin cannot deny the moves of steps 1 and 2 (ITX-ATM-012). INV-CLS-004 and
INV-CLS-005 state the slots that these moves fill and the filters that they read.

**INV-CLS-002** (`source_suggested_black_box_confirmed`, semantic). The server sends no packet as an
answer to `container_close`. The comparison of INV-SYN-003 sends the slots that step 1 and step 2
changed.
When the server closes a menu itself, it sends a clientbound `container_close` packet with the
container id of that menu. It then does the steps of INV-CLS-001. The server never closes the
inventory menu. INV-SYN-009 states the client view of the cursor after a close.

**INV-CLS-003** (`design`, semantic). The server does the steps of INV-CLS-001 at these events:

- the player leaves the server;
- the player does a dimension change.

It does them for the open menu and then for the inventory menu. Thus the cursor stack and the stacks
of the craft grid enter the player inventory.
Only the items that find no room become item entities. These item entities are in the dimension
that the player leaves.

At a leave, the server does the steps before it writes the player file. Thus the player file holds
these stacks in the player inventory. At a dimension change, the server does the steps before the
player enters the new dimension. When the open menu is not the inventory menu, the server sends
`container_close` as INV-CLS-002 states.

Reason: issue 521 decides that a dimension change closes the menus as a leave does. Thus the
stacks stay with the player. See deviations D4 and D6.

**INV-CLS-004** (`source_suggested_black_box_confirmed`, semantic). The moves of a close fill only
the slots that the insert rule selects, in the order of INV-INS-001. Thus a close can fill only
these slots:

1. the selected slot, when it holds an alike stack;
2. the off-hand slot, when it holds an alike stack;
3. a main slot.

A close never fills an armour slot, an off-hand slot that holds the empty stack, a slot of the craft
grid or the craft result. The insert of a close skips each slot whose place filter refuses the
stack (INV-INS-003). On the vanilla server, no main slot and no off-hand slot has a place filter.
Thus no destination of a close refuses a stack there.

**INV-CLS-005** (`design`, semantic). The moves of a close read no take filter. Thus each stack of
the cursor and of the craft grid leaves its slot. The items that find no room become item entities,
as step 1 of INV-CLS-001 states. Thus the moves of a close never have a rejection of ITX-REJ-001,
and a close never loses a stack.

| Before the close | After the close |
|------------------|-----------------|
| A plugin refuses each take from the slot 0 of the craft grid. That slot holds 20 stone. | That slot holds the empty stack. The 20 stone are in the player inventory. |

Reason: the player file does not hold the cursor and the craft grid (INV-SAV-001). A stack that
stays there at a leave is lost.

## 8. The player file

**INV-SAV-001** (`source_suggested_black_box_confirmed`, semantic). The player file holds the
player inventory and the selected slot. It does not hold the cursor stack, the craft grid or the
craft result. `persistence.md`, section "Player keys", states the fields.

| Slots | Field |
|-------|-------|
| `P[0]` through `P[35]` | an entry of `Inventory` with the same number in `Slot` |
| `P[36]`, `P[37]`, `P[38]`, `P[39]` | `equipment.feet`, `equipment.legs`, `equipment.chest`, `equipment.head` |
| `P[40]` | `equipment.offhand` |
| the selected slot | `SelectedItemSlot` |

A slot that holds the empty stack has no entry and no key.

**INV-SAV-002** (`design`, semantic). A load does not read a filter or a slot limit. A slot holds
the stack that the file gives for it. A `SelectedItemSlot` outside the range `0..8` loads as 0.
Reason: a file that an earlier run wrote must load, and the reference gives an internal error for
such a selected slot.

**INV-SAV-003** (`source_suggested`, semantic). A player that joins again has the stacks and the
selected slot that the file holds. The server sends them as INV-SEL-003 and INV-SYN-005 state.

## 10. Intentional deviations

**D1.**

- **Rule**: INV-SAV-002.
- **Reference**: a player file with a `SelectedItemSlot` outside `0..8` gives an internal error
  when the player joins.
- **Visible to the client**: no. The game does not write such a file.

**D2.**

- **Rule**: INV-SYN-008.
- **Reference**: after a menu close, the reference sends one `set_player_inventory` packet for
  each move into a slot, with the stack after that move. Then it sends one `container_set_slot`
  packet for each such slot, with the last stack.
- **Visible to the client**: no. The last packet of each slot carries the same stack.

**D3.**

- **Rule**: INV-CRE-006.
- **Reference**: the reference sends nothing for a `set_creative_mode_slot` packet that fails a
  check. The client then shows a stack that the server does not hold.
- **Visible to the client**: yes. The client gets the stack that the server holds for the slot.
  A vanilla client meets this when the server changes its game mode while the packet travels.

**D4.**

- **Rule**: INV-CLS-003.
- **Reference**: when a player leaves, the cursor stack and the stacks of the craft grid become
  item entities at the player. They do not enter the player inventory.
- **Visible to the client**: yes. Other players see no item entity at the place of the leave. The
  player has the stacks in the player inventory after the next join.

**D5.**

- **Rule**: INV-SEL-005.
- **Reference**: the hand swap of the reference reads no filter and no slot limit.
- **Visible to the client**: only when a plugin gives `P[n]` or `P[40]` a filter. The reference
  has no such plugin.

**D6.**

- **Rule**: INV-CLS-003.
- **Reference**: a dimension change does not close a menu on the server. The cursor stack and the
  stacks of the craft grid stay where they are. The vanilla client sends `container_close` in two
  cases:
  - it shows a menu screen while the player is in a portal. The close then occurs before the
    dimension change.
  - it gets the `respawn` packet while a menu other than the inventory menu is open. The items
    that find no room then become item entities in the new dimension.

  In the other cases, the cursor stack stays on the server until the next `container_close`. An
  example is a `teleport` command while the inventory screen is open.
- **Visible to the client**: yes. After a dimension change, the cursor stack and the stacks of the
  craft grid are in the player inventory. The items that find no room are in the old dimension.

**D7.**

- **Rule**: INV-INS-003.
- **Reference**: the reference has no place filter on a main slot or on the off-hand slot. Thus no
  insert of the reference skips a slot.
- **Visible to the client**: only when a plugin gives a main slot or the off-hand slot a place
  filter. The reference has no such plugin.

**D8.**

- **Rule**: INV-MNU-011.
- **Reference**: when the server opens a menu while the inventory menu is the open menu, the cursor
  stack stays with the inventory menu. The new menu has the empty stack as its cursor.
- **Visible to the client**: yes. The stack shows on the cursor of the new screen.

**D9.**

- **Rule**: INV-MNU-012 to INV-MNU-016.
- **Reference**: the reference has no button entry. Each entry of a menu is a slot, and a click
  moves its stack when the filters permit.
- **Reason**: a plugin can show a menu in which the player selects an entry. The server then states
  one result for each click kind, and each plugin gets the gesture in one form.
- **Visible to the client**: only when a plugin opens a menu with a button entry. The stacks that
  the client moved then go back.
- **Bug reference**: none.
- **Test**: a differential test does not open a menu with a button entry.

**D10.**

- **Rule**: INV-SYN-011.
- **Reference**: a click does not change the client view of an uncovered slot. While the menu is
  open, the server sends no packet for the slot. After the close, the server sends the slot only
  when its stack differs from the stack that it sent last. Thus a stack that only the client changed
  stays wrong after the close.
- **Reason**: the client must not keep a stack that the server does not hold. For example, a
  spectator uses the off-hand key in a chest, and `P[40]` then shows a stack of the chest.
- **Visible to the client**: yes. After a click that the server refuses, `P[40]` shows the stack of
  the server again. After each other click, the comparison after the close sends `P[40]` one time
  more than the reference. That packet carries the stack that the client already shows.
- **Bug reference**: none.
- **Test**: after a click in another menu, a differential test does not compare two things. They are
  the `container_set_slot` packets of an uncovered slot, and the state id of the inventory menu.

**D11.**

- **Rule**: INV-SYN-004, INV-SYN-005 and INV-SYN-006.
- **Reference**: these actions send packets for the inventory menu, also while another menu is open:
  - A `set_creative_mode_slot` packet that passes the checks compares each entry of the inventory
    menu. The pick of a block or of an entity does the same.
  - The use of an item that changes the stack in the hand sends the full content of the inventory
    menu.
- **Reason**: each change of a slot reaches the client by one path (INV-SYN-004).
- **Visible to the client**: no, in normal play. The vanilla client does these actions only while no
  other menu is open, and the comparison then sends each stack that changed.
- **Bug reference**: none.
- **Test**: a differential test compares the last stack of each entry after these actions, not the
  packets.

**D12.**

- **Rule**: INV-CRE-007.
- **Reference**: when the player has no infinite materials, the server ignores the packet and does
  not decode its stack. A stack that does not decode thus does not close the connection.
- **Reason**: INV-CRE-006 needs the stack of the packet, also for a player who left creative mode
  while the packet travels.
- **Visible to the client**: only for a client that sends a stack that does not decode. The vanilla
  client sends no such stack in survival mode.
- **Bug reference**: none.
- **Test**: a differential test sends a stack that does not decode only as a player in creative mode.

## 11. Unresolved

- **U2**: INV-SYN-003. The place of the comparison in the tick of the player, relative to the
  pickup and to the packets of other domains.

- **U4**: INV-MNU-004, rows 3 and 4. A quick move of a helmet with `allowed_entities` of
  `minecraft:zombie` from `M[9]` moves no item, also when `M[36]` holds the empty stack. A player can expect the
  helmet to go to the hotbar by row 5. Is this result a quirk that mcrs keeps, or a deviation? Until
  the owner decides, the rule
  states the vanilla result.

- **U5**: INV-SYN-010. No capture of the protocol version 778 holds a `set_player_inventory` or a
  `set_cursor_item` packet. A capture of the vanilla server of 778 with the actions of the 772
  fixture of INV-SYN-010 can confirm the two rows.
- **U6**: INV-SYN-011 and ITX-JAV-021. No recording shows the vanilla client that uses the off-hand
  key in a chest. A recording of `tools/mcrs_minecraft_client_recorder` can confirm that the click
  does not list `P[40]`. A recording as a spectator can confirm that `P[40]` stays wrong after the
  close on the vanilla server.
- **U7**: INV-MNU-013, INV-MNU-014 and INV-MNU-016. No recording shows a mouse click with a cursor
  stack and a small move of the mouse. No recording shows a double click with and without Shift. The
  double click needs one recording with a slow answer of the server and one with a fast answer.
