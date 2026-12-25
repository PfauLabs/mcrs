# Skin parts and main arm of a player

Version: see `assets/minecraft/version.json`.

| Field | Value |
|-------|-------|
| Status | `draft` |

A player selects in the options which parts of the skin show, and which arm is the main arm. This
document states how the server gives this selection to each client.

## 0. Conventions

- **Own player**, **viewer**: as `player-pose.md`, section 0.1, defines them.
- **Skin parts**: one byte with one bit for each part of the skin. A bit that is on shows the part.
- **Main arm**: the arm that holds the item of the main hand, `left` or `right`.
- **Selection**: the skin parts and the main arm of the last `client_information` of the player,
  in the configuration state or in the play state.

The labels of `registry.md`, section 0.3, apply. The ID prefix is `SKP`.

This artefact confirms the index and the serializer of each entry of SKP-NET-001:
`crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`.

## 1. The entries

### SKP-NET-001: The entity data entries

- **Behavior:** two entity data entries of `minecraft:player` carry the selection:

| Index | Serializer | Value | Default |
|-------|------------|-------|---------|
| 15 | 42 (arm) | the main arm, a VarInt: `left` 0, `right` 1 | `right` |
| 16 | 0 (byte) | the skin parts | 0 |

- The bits of the skin parts are the same in `client_information` and in the entry:

| Bit | Part |
|-----|------|
| 0 (0x01) | cape |
| 1 (0x02) | jacket |
| 2 (0x04) | left sleeve |
| 3 (0x08) | right sleeve |
| 4 (0x10) | left trouser leg |
| 5 (0x20) | right trouser leg |
| 6 (0x40) | hat |

- **Postconditions:** the default value 0 hides each part. A client that receives no entry 16 for
  a player draws that player with no cape and with no second layer.

Provenance: `source_suggested`. Kind: wire. Confidence: high.

### SKP-NET-002: The server sends the selection

- **Behavior:** the entries of a player hold its selection. The server does not change a bit.
  1. The selection of the configuration state applies from the join.
  2. A `client_information` in the play state replaces the selection. The server sends each changed
     entry in `set_entity_data` to each viewer and to the own player.
  3. After a `login`, a respawn and a change of dimension, the server sends the two entries to the
     own player, also at their default values (POSE-NET-003 of `player-pose.md`).
  4. A viewer that starts to track the player receives each entry that is not at its default value
     (TRK-SPN-001 of `entity-tracking.md`).
- **Postconditions:**
  - The own player sees its selection in the third-person view.
  - A respawn and a change of dimension keep the selection. The client of the own player shows the
    selection after each of them.
- **Edge cases:**
  - A `client_information` that is equal to the last one sends no entry.
  - A `client_information` that changes only another option can send the two entries again to the
    own player, with the same values. The client shows no difference.

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

The hat bit also goes into the player list (PLIST-UPD-002 of `player-list.md`).

## 2. Unresolved

None.

## 3. Experiments

- SKP-E1: join the vanilla server with two clients, and set each skin part and the main arm of one
  client. Read the entries 15 and 16 on both clients. This experiment has not run. It confirms
  SKP-NET-001 and SKP-NET-002.
