# Spectator camera: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |

A spectator can take another entity as its camera. It presses the attack input at the entity, and
the client sends `spectator_action`. This document states what the server does with that packet:
the checks, the change of the camera and the packets that the player receives.
`client-block-breaking.md`, CBK-INP-008, states when the client sends the packet.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla client**, **clientbound**, **serverbound**, **VarInt**: as
  `login.md`, section 0.1, defines them.
- **Camera**, **network id**: as `dimension-change.md`, section 0.1, defines them. A player that has
  no other camera has itself as its camera.
- **Loaded client**: as `arm-swing.md`, section 0.1, defines it.
- **Idle time**: as `item-use.md`, section 0.1, defines it.
- **Entity range** `R_e`: as `reach.md`, section 0.1, defines it. The server uses the value of the
  attribute at the time of the packet.
- **Spectator**: a player in the game mode `spectator`.
- **Eye**: the position of the player, with the eye height of the pose of the player added to `y`.
- **Requested id**: the network id that a `spectator_action` names (SPC-PKT-001).
- **Target**: the entity that has the requested id, in the dimension of the player (SPC-ACT-004).
- **Multipart entity**: an entity that owns parts. A part is an entity with its own network id and
  its own box, and it has one owner. The ender dragon is a multipart entity.
- **Aimable entity**: an entity that is not removed and that is in one of these groups:
  - a living entity, except a spectator, an armor stand with the marker flag and the ender
    dragon;
  - a boat and a raft of each type, with or without a chest;
  - a minecart of each type;
  - an item frame, a glow item frame, a painting, a leash knot and a cushion;
  - an end crystal, a shulker bullet, an `interaction` entity, a falling block and a primed TNT;
  - a part of a multipart entity;
  - a projectile whose type is in the tag `#minecraft:redirectable_projectile`.

  No other entity is aimable. An item entity, an experience orb, an arrow and a display entity are
  examples.

### 0.2 Provenance

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". Section 4 lists the experiments.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `SPC-PKT` | the packets |
| `SPC-ACT` | what the server does with `spectator_action` |

### 0.4 Packets

| State, direction | Name | Id |
|------------------|------|----|
| PLAY, serverbound | `spectator_action` | 63 |
| PLAY, clientbound | `player_position` | 74 |
| PLAY, clientbound | `set_camera` | 96 |

Source of the ids: `assets/mcrs/reports/packets.json`.

### 0.5 Scope

This document does not state:

- the client side of the press. `client-block-breaking.md`, CBK-INP-008, states it;
- how the camera follows the target after the change;
- the other changes of the camera. The camera becomes the player again after these events:
  - a sneak of the player;
  - the death or the removal of the target;
  - a teleport of the player (`command-teleport.md`);
  - a change of the game mode (`command-gamemode.md`);
  - a dimension change of the target (`dimension-change.md`, DIM-CHG-008);
- the command `spectate`.

## 1. The packets

### SPC-PKT-001: The form of spectator_action

- **Observer:** the vanilla client: the bytes on the wire.
- **Behavior:** the packet has one field, a VarInt `v`. The value 0 names no entity. A value that
  is not 0 names the requested id `v − 1`.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high. Experiments: S1
and S4. `client-block-breaking.md`, experiment X20, shows the values that the vanilla client sends.

### SPC-PKT-002: The form of set_camera

- **Observer:** the vanilla client.
- **Behavior:** the packet has one field, a VarInt. It is the network id of the new camera. When
  the camera becomes the player again, it is the network id of the player.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high. Experiment: S1.

## 2. The action

### SPC-ACT-001: The packet has no effect for a player that is not a spectator

- **Observer:** a player: the camera does not change, and the player can become idle.
- **Behavior:** the server ignores `spectator_action` in each of these cases:
  - the client is not a loaded client;
  - the player is not a spectator.

  The server then does not change the idle time and does not change the camera. It sends no
  packet.

Provenance: `source_suggested_black_box_confirmed` for the case of the game mode, with the
experiments S1 and S3. `source_suggested` for the case of the loaded client: no experiment sends
the packet before the client has loaded. This case is the gate of `block-placing.md`, PLC-REQ-005.
Kind: semantic. Confidence: high for the game mode, medium for the loaded client.

### SPC-ACT-002: The packet resets the idle time

- **Observer:** a player: a server with an idle limit does not disconnect the player.
- **Behavior:** when the client is a loaded client and the player is a spectator, the server sets
  the idle time of the player to 0. It does this for each value, also for 0 and for a requested id
  that changes nothing.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high. Experiments:
S2 and S3.

### SPC-ACT-003: The value 0

- **Observer:** the vanilla client.
- **Behavior:** a packet with the value 0 has no effect other than SPC-ACT-002. The camera does not
  change, and the server sends no packet.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high. Experiment: S1.

### SPC-ACT-004: The target is in the dimension of the player

- **Observer:** a player: the camera.
- **Behavior:** the server looks for the requested id only among the entities of the dimension of
  the player. A requested id that no entity of that dimension has gives no target. This is also true
  when an entity of another dimension has the requested id. A packet with no target has no effect
  other than SPC-ACT-002.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high. Experiment: S1.

### SPC-ACT-005: The checks of the target

- **Observer:** a player: the camera.
- **Behavior:** the camera can change only when each of these conditions is true:
  1. The block position of the target is inside the world border of the dimension of the player.
  2. `d² < (R_e + 3.0)²`, where `d` is the distance from the eye to the nearest point of the box of
     the target. The comparison is strict.
  3. The target is an aimable entity.

  When one condition is false, the packet has no effect other than SPC-ACT-002. The server sends
  no packet.
- **Note:** the vanilla client selects an entity target only within the entity range
  (`client-block-breaking.md`, CBK-TGT-010). Thus it does not send a target that fails condition 2.

Provenance: `source_suggested_black_box_confirmed` for conditions 1 and 2, with the experiment S1.
`reach.md`, RCH-VAN-002, states the same range test for `interact`. For condition 3, S1 confirms
these types: a pig, a sheep, a goat, a wolf, a cat, a minecart, an oak boat, an end crystal, an
`interaction` entity and a fireball are aimable; a spectator, a marker armor stand, an item entity,
a block display and an arrow in the air are not. The other types of the set have the label
`source_suggested`. Kind: semantic. Confidence: high for the confirmed parts, medium for the others.

### SPC-ACT-006: The change of the camera

- **Observer:** the vanilla client: the packets; a player: the camera and the position.
- **Behavior:** when the target passes SPC-ACT-005, and the target is not the camera of the
  player, the server does these steps. When the target is a part, SPC-ACT-007 replaces the target
  with its owner in each step:
  1. The camera of the player becomes the target. This also applies when the old camera is another
     entity.
  2. The player moves to the position of the target. It keeps its own yaw and pitch.
  3. The server sends `player_position` to the player. It has the position of the target, a zero
     velocity, the yaw and the pitch of the player, and no relative flag.
  4. The server sends `set_camera` with the network id of the target (SPC-PKT-002).

  The two packets go out in this order. When the target is already the camera, the packet has no
  effect other than SPC-ACT-002, and the server sends no packet.
- **Postconditions:** the player is now at the position of the target. A later
  `spectator_action` measures `d` of SPC-ACT-005 from the eye at that position.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high. Experiments:
S1 and S4.

### SPC-ACT-007: A part of a multipart entity

- **Observer:** a player: the camera and the position; the vanilla client: the packets.
- **Behavior:** the requested id can name a part of a multipart entity. The server does the
  checks of SPC-ACT-004 and SPC-ACT-005 on the part, with the box and the block position of the
  part. When the part passes, the camera becomes the owner of the part, not the part. The player
  moves to the position of the owner. `player_position` has that position. `set_camera` has the
  network id of the owner. When the owner is already the camera, the packet has no effect other
  than SPC-ACT-002.
- **Postconditions:** the camera is never a part.

Provenance: `design`. Reason: a part is an internal detail of the multipart entity, so the camera
follows the whole entity. This deviates from the reference, which makes the part the camera.
Kind: semantic. Confidence: high. No experiment applies, because the deviation is on purpose.

## 3. Unresolved

None.

## 4. Experiments

The runs use the vanilla server and the scripts of `tools/vanilla-server/experiments/translation-776/`.
The inputs are in `tools/vanilla-server/experiments/spectator-camera/`. Its `README.md` gives the
commands.

| Experiment | Steps | Result | Rules |
|------------|-------|--------|-------|
| S1 | A bot stands at `0.5 101 0.5` with the yaw 0, and sends `spectator_action` at a set of entities. The data pack summons each target just before an entity of another type, so the bot knows the requested id from the network id of that second entity. The console shows that the pig in the Nether exists. | In creative mode, the pig at 2.55 blocks gives no packet. In spectator mode, these give no packet: the value 0, the requested id 999999, the bot itself, a pig in the Nether, a marker armor stand, an item entity, a block display, an arrow in the air, a goat at 6.1 blocks, an `interaction` entity at exactly 6.0 blocks, a cat at 8.2 blocks and a wolf outside the world border. These each give `player_position` and then `set_camera` with the id of the target: the wolf inside the world border, the pig, a sheep at 5.9 blocks, a minecart, an oak boat, an end crystal, an `interaction` entity at 3.6 blocks and a fireball. The position is that of the target, and the yaw and the pitch stay 0, also for the wolf with the yaw 90. The pig a second time gives no packet. While the camera is the pig, the minecart becomes the camera, and the cat becomes the camera from the eye at the pig. With the entity range 4, the goat at 6.1 blocks gives the camera. | SPC-PKT-001, SPC-PKT-002, SPC-ACT-001, SPC-ACT-003 to SPC-ACT-006 |
| S2 | Set the idle limit to 1 minute. Two bots join as spectators. One bot sends `spectator_action` with the value 0 at 40 seconds. The other bot sends nothing. | The bot with the packet is disconnected for idle time at 100 seconds. The other bot is disconnected at 60 seconds. | SPC-ACT-002 |
| S3 | As S2, but the bot with the packet stays in creative mode. | Both bots are disconnected for idle time at 60 seconds. | SPC-ACT-001, SPC-ACT-002 |
| S4 | A vanilla client in spectator mode presses the attack input at a pig at `0.5 101 -1.5`, then sneaks. | The client sends the value 2 for the pig with the network id 1. The server sends `player_position` with the position of the pig and the yaw −180 and the pitch 30 of the client, then `set_camera` with the id 1. | SPC-PKT-001, SPC-ACT-006 |
