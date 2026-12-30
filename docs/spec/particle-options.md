# Particle options on the wire: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states the wire form of a particle: its type and its options, from protocol 772 to
protocol 778. The packets that carry a particle state their other fields. Examples are
`explosions.md`, EXP-KNB-002, and the entity data serializers of `entity-tracking.md`,
TRK-DATA-001.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla client**, **clientbound**: as `login.md`, section 0.1, defines
  them.
- **Particle type**: an entry of the registry `minecraft:particle_type`.
- **Options**: the fields that follow the particle type on the wire. A particle type with no
  options has no bytes after its id.
- **Particle**: a particle type and its options.
- **Block state id**: a VarInt, the global id of a block state in the version of the session.
- **Packed block position**: a Long. Its bits 38 to 63 hold `x`, its bits 12 to 37 hold `z`, and
  its bits 0 to 11 hold `y`. Each value is in two's complement.

### 0.2 Wire types

VarInt and Long have the forms of `login.md`, section 0.2. Int, Float and Double have the forms of
`commands-packet.md`, section 0.2.

### 0.3 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.4 Artefacts cited

- `assets/mcrs/protocol_translation/<v>/registries.json`: the registries of the protocol `<v>`. The entry
  `minecraft:particle_type` gives the particle types in the order of their ids. The entry
  `minecraft:position_source_type` gives the position source types.

### 0.5 ID prefixes

| Prefix | Subject |
|--------|---------|
| `PTO-NET` | the wire form of a particle |

---

## 1. Wire form

### PTO-NET-001: A particle

- **Observer:** the vanilla client.
- **Behavior:** a particle has these parts, in this order:
  1. a VarInt: the id of the particle type;
  2. the options of the particle type (PTO-NET-002).
- **Ids:** the id is the index of the type in the registry `minecraft:particle_type` of the
  version. The ids change between versions. Each hop maps them by key.
- **List of particles:** a VarInt count, then that number of particles.
- **Unknown id:** an id out of the registry is a decode error of the packet.

Provenance: `source_suggested_black_box_confirmed` (`assets/mcrs/protocol_translation/<v>/registries.json` for
the ids). Kind: wire. Confidence: medium.

### PTO-NET-002: Options of each particle type in 778

- **Observer:** the vanilla client.
- **Behavior:** the options of each particle type are, in this order:

| Particle type | Options |
|---------------|---------|
| `block`, `block_marker`, `falling_dust`, `dust_pillar`, `block_crumble` | block state: block state id |
| `dust` | colour: Int; scale: Float |
| `dust_color_transition` | from colour: Int; to colour: Int; scale: Float |
| `entity_effect`, `tinted_leaves`, `flash` | colour: Int |
| `effect`, `instant_effect` | colour: Int; power: Float |
| `dragon_breath` | power: Float |
| `sculk_charge` | roll: Float |
| `shriek` | delay in ticks: VarInt |
| `item` | item: an item template (`item-stack.md`, STK-TPL-003) |
| `vibration` | destination: a position source (below); arrival in ticks: VarInt |
| `trail` | target: three Doubles x, y and z; colour: Int; duration in ticks: VarInt |
| `geyser`, `geyser_plume` | water blocks: Int |
| `geyser_base`, `geyser_poof` | water blocks: Int; burst impulse base: Float |
| `current_down` | radius: Float |
| `bubble_column_up` | pop chance: Float |
| each other type | none |

- **Names:** each name of the table has the namespace `minecraft`.
- **Position source:** a VarInt, the id of a type of the registry `minecraft:position_source_type`,
  and then the fields of the type:
  - `minecraft:block` (id 0): the position, a packed block position;
  - `minecraft:entity` (id 1): the entity id, a VarInt; then the y offset, a Float.
- **Errors:** a payload that ends before the last field, a block state id out of the registry and a
  position source type out of its registry are decode errors of the packet.
- **Range:** the decoder does not check the range of a Float. For example, a radius of −1, a pop
  chance of 2 and a NaN decode. The ranges of REG-FLD-271 and REG-FLD-272 of `registry-fields.md`
  apply only to the file form and to the NBT form.
- **Colour:** an Int holds a colour as `0xAARRGGBB`. PTOQ-02 asks which types use the alpha
  byte.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### PTO-NET-003: Options in each version

- **Observer:** the vanilla client of each version.
- **Behavior:** the options of a particle type that exists in two versions are the same, except
  for these changes:

| Particle type | Change | Hop rule |
|---------------|--------|----------|
| `bubble_column_up`, `current_down` | 778 adds a Float. 777 and earlier have no option. | `translation-777.md`, TR777-SUB-006 |
| `geyser`, `geyser_plume`, `geyser_base`, `geyser_poof` | 776 adds the types. | `translation-775.md`, TR775-SUB-006 |
| `item` | 775 and later have an item template. 774 and earlier have an item stack (`item-stack.md`, STK-NET-001). | `translation-774.md`, TR774-SUB-005 |
| `dragon_breath`, `effect`, `instant_effect`, `flash` | 773 adds the options of PTO-NET-002. 772 and earlier have no option. | `translation-772.md`, TR772-SUB-006 |

- **Ids in the options:** a block state id, an item id and an entity id have the values of the
  version. Each hop maps them by its own section 3.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

---

## 2. Known vanilla quirks

None.

## 3. Intentional deviations

None.

## 4. Unresolved

- **PTOQ-01: Capture of the options** (PTO-NET-002). Run `particle` once for each particle type
  with options on a 26.4 server. Record `level_particles` with
  `tools/mcrs_minecraft_client_recorder`. Confirm each row of the table.
- **PTOQ-02: Colour of the dust** (PTO-NET-002). Confirm whether the client uses the alpha byte of
  the colour of `dust`, of `dust_color_transition`, of `effect` and of `trail`.
- **PTOQ-03: Versions between the ends** (PTO-NET-003). Repeat PTOQ-01 on a server of 772
  and 773. Confirm the changes of the table.
