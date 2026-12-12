# Item use: server effects of stopping a use and of interacting with an entity

Version: see `assets/minecraft/version.json`.

This document states two server effects of a player that holds an item: the stop of a use without
release (the action `cancel_use_item`), and the order of an interaction with an entity when the held
item is on cooldown. `entity-damage.md`, DMG-SHD-005, gives the layout of the packet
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

### 0.2 Provenance

The labels are those of `dispenser.md`, section 0.2. Section 3 lists an experiment for each rule.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `ITU-CAN` | the action `cancel_use_item` |
| `ITU-ENT` | the interaction with an entity |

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

## 3. Experiments

| Experiment | Steps | Rules |
|------------|-------|-------|
| E1 | Draw a bow, send the action 7, read the entity data packets, the game events and the arrows. Send it again when not using. | ITU-CAN-001 |
| E2 | Hold an ender pearl on cooldown. Right-click a saddled horse and a villager. Repeat with no cooldown. Read the passenger and the menu packets. | ITU-ENT-001 |
| E3 | Hold a stack with `equip_on_interact` and right-click a sheep. Read the game events and the hand stack. Repeat in creative mode. | ITU-ENT-001 |

## 4. Unresolved

- **U1**: ITU-ENT-001, step 1. The set of entities that provide a menu to a spectator has no specification.
