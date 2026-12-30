# Chunk data on the wire: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states the wire form of the sections and of the light data of a chunk. It covers
the packets `level_chunk_with_light` and `light_update`, from protocol 772 to protocol 778. Other
documents state the other parts of the chunk packet:

- the heightmaps: `heightmap.md`;
- the biome container: `section-biomes.md`, BIO-SEC-001;
- the block entities: `block-entity-sync.md`, BES-NET-001;
- the changes of each hop: section 4 of each `translation-<v>.md`.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla client**, **clientbound**: as `login.md`, section 0.1, defines
  them.
- **Chunk**, **section**, **biome container**: as `section-biomes.md`, section 0.1, defines them.
- **Section count `S`**: the height of the dimension type divided by 16.
- **Minimum section `m`**: `min_y >> 4`. `min_y` is the field of the dimension type.
- **Cell index**: the index `y · 256 + z · 16 + x` of a block in a section. `x`, `y` and `z` are
  the local coordinates of the block, each from 0 to 15.
- **Block state container**: the container of a section with one block state id for each cell.
- **Bits `b`**: the byte at the start of a container on the wire.
- **Global bits `G`**: `ceil(log2(N))`, with `N` the number of block states of the version. The
  version report `assets/mcrs/protocol_translation/<v>/blocks.json` gives `N`.
- **Light section**: a section of light. A chunk has `S + 2` light sections. The light section
  with the index `i` is the section `m − 1 + i`.
- **Light array**: the 2048 bytes of light of one light section and one light kind. The light
  kinds are sky light and block light.
- **Bit set**: a set of indices from 0 up. Section 2 states its two wire forms.

### 0.2 Wire types

VarInt, Byte, Long and Byte Array (n) have the forms of `login.md`, section 0.2. Int has the
form of `commands-packet.md`, section 0.2. This type is also used:

| Type | Form |
|------|------|
| Short | 2 bytes, two's complement, big-endian |

### 0.3 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.4 Artefacts cited

- `crates/data/protocol/mcrs_minecraft_protocol_translation_core/tests/fixtures/772.cap`: a recorded
  session of a 1.21.8 client (protocol 772) with a vanilla server.
- `crates/data/protocol/mcrs_minecraft_protocol_translation_core/tests/fixtures/778.cap`: a recorded
  session of a 26.4 client (protocol 778) with a vanilla server.
- `assets/mcrs/protocol_translation/<v>/blocks.json`: the block states of the protocol `<v>`.

### 0.5 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CHD-PKT` | the order of the parts of the packets |
| `CHD-SEC` | the sections and the block state container |
| `CHD-LGT` | the light data and the bit sets |

---

## 1. Sections

### CHD-PKT-001: Parts of the chunk packet

- **Observer:** the vanilla client.
- **Behavior:** in 778, `level_chunk_with_light` has these parts, in this order:

| # | Part | Wire form |
|---|------|-----------|
| 1 | chunk `x` | Int |
| 2 | chunk `z` | Int |
| 3 | heightmaps | `heightmap.md` |
| 4 | length of the section data | VarInt, the number of bytes of part 5 |
| 5 | section data | `S` sections (CHD-SEC-001), the section `m` first |
| 6 | block entities | BES-NET-001 |
| 7 | light data | CHD-LGT-001 |

- **`light_update`:** in 778, it has a VarInt chunk `x`, a VarInt chunk `z` and the light data of
  CHD-LGT-001.
- **Other versions:** the order of the parts is the same from 772 to 778. The hop rules state the
  changes of each part.

Provenance: `source_suggested_black_box_confirmed` (the two fixtures of section 0.4) for the parts
of `level_chunk_with_light` in 772 and 778. `source_suggested` for `light_update` in 778 (CHDQ-01)
and for the versions between 772 and 778. Kind: wire. Confidence: high for the confirmed parts,
medium for the rest.

### CHD-SEC-001: A section

- **Observer:** the vanilla client.
- **Behavior:** in 778, a section has these parts, in this order:
  1. a Short: the count of cells whose block state is not air;
  2. a Short: the count of cells whose block state has a fluid;
  3. the block state container (CHD-SEC-002);
  4. the biome container (BIO-SEC-001).
- **Air:** `air`, `cave_air` and `void_air` are air.
- **Fluid count:** a waterlogged block and `bubble_column` also have a fluid. The server must send
  the count of the cells of the block state container. The client does not compute the count again
  from the cells. It adds or subtracts 1 when a block update changes whether a cell has a fluid.
- **Postcondition:** the client draws the fluid of a section with the fluid count 0. Its player
  touches no fluid when each section near the player has the fluid count 0 (`entity-fluids.md`,
  FLD-DET-002).
- **Other versions:** 775 to 778 have the same form. Before 775, a section has no fluid count
  (`translation-774.md`, TR774-CHK-001).

Provenance: `source_suggested_black_box_confirmed` (the two fixtures of section 0.4) for 772 and
778. In the 120 sections of `778.cap`, the two counts agree with the cells. 19 of these sections have
a fluid, and 4 have `cave_air` or `void_air`. `source_suggested` for the versions between them, and
for the use of the fluid count by the client. Kind: wire. Confidence: high at 772 and 778, medium
for the rest.

### CHD-SEC-002: Block state container

- **Observer:** the vanilla client.
- **Behavior:** the container has these parts, in this order:
  1. a Byte: the bits `b`;
  2. the palette, by the table below;
  3. the Longs of the cells, by the table below.

| `b` sent | Palette | Bits of a cell, `e` | Longs |
|----------|---------|---------------------|-------|
| 0 | one VarInt: the block state id of each cell | 0 | none |
| 1 to 4 | a VarInt count `n`, then `n` VarInt block state ids | 4 | 256 |
| 5 to 8 | a VarInt count `n`, then `n` VarInt block state ids | `b` | `ceil(4096 / floor(64 / b))` |
| 9 or more | none | `G` | `ceil(4096 / floor(64 / G))` |

- **Cells:** each Long holds `floor(64 / e)` cells. The cell with the cell index `c` is in the
  Long `c / floor(64 / e)`. Its value starts at the bit `(c mod floor(64 / e)) · e`, from the low
  bit. A cell never spans two Longs. The unused high bits of a Long are 0.
- **Value of a cell:** with a palette, the value is an index into the palette. With no palette,
  the value is the block state id.
- **The reader ignores `b`:** the vanilla client reads 4 bits for each cell when `b` is from 1 to
  4. It reads `G` bits for each cell when `b` is 9 or more.
- **Writer:** a server writes `b` as 0, as a value from 4 to 8, or as `G`. With a palette, `n` is
  at most `2^e`. Each value of a cell is less than `n`. Thus `b` always equals `e`, and a reader
  that takes `b` as the bits of a cell reads the same Longs as the vanilla client.
- **Global bits:** `G` is 16 in 777 and 778. It is 15 from 772 to 776.
- **Reader of a direct palette:** a reader of the form of a version `v` reads `G` of `v` bits for
  each cell when `b` is 9 or more. This applies also when `b` is not `G`, for example `b` = 15 in the
  form of 777. The count of Longs then also comes from `G`. A reader never takes such a `b` as the
  bits of a cell.
- **Translation:** a hop reads the section in the form of its source version, with `G` of that
  version. It writes `b` = `G` of its target version, and it packs the cells with that `G`.


Provenance: `source_suggested_black_box_confirmed` (the two fixtures of section 0.4) for the
layout with `b` of 0, 4, 5 and 6. `source_suggested` for the other values of `b` and for the
reader of `b`. `design` for the writer and the hop. Reason: a vanilla client of `v` decodes a
direct palette with `G` of `v`, so another reader gives the same cells only with the same `G`.
Kind: wire. Confidence: high for the confirmed layout,
medium for the rest.

---

## 2. Light

### CHD-LGT-001: Light data

- **Observer:** the vanilla client.
- **Behavior:** the light data has these parts, in this order:

| # | Part | Wire form |
|---|------|-----------|
| 1 | sky mask | bit set |
| 2 | block mask | bit set |
| 3 | empty sky mask | bit set |
| 4 | empty block mask | bit set |
| 5 | sky arrays | a VarInt count, then that number of Byte Array (2048) |
| 6 | block arrays | a VarInt count, then that number of Byte Array (2048) |

- **Bit index:** the bit `i` of a mask is the light section with the index `i`.
- **Arrays:** the sky arrays are in the order of the bits of the sky mask, the lowest index first.
  There is one sky array for each bit of the sky mask. The block arrays follow the same rule with
  the block mask. Each array has a VarInt length of 2048, then 2048 bytes.
- **Value in an array:** the light of the cell index `c` is in the byte `c / 2`. An even `c` uses
  the low 4 bits, and an odd `c` uses the high 4 bits.
- **Effect on the client:** for each light kind, the client looks at each light section `i` from 0
  to `S + 1`:
  - When the mask has the bit `i`, the light section gets the next array of the kind.
  - Else, when the empty mask has the bit `i`, each cell of the light section gets the light 0.
  - Else, the client keeps the light that it has for the light section.
- **Bits out of range:** the client ignores each bit at the index `S + 2` or more.
- **Writer:** a server sets no bit at the index `S + 2` or more. It sets no bit of an empty mask
  when the mask of the same kind has that bit.
- **Wrong array length:** the vanilla client fails on an array whose length is not 2048.

Provenance: `source_suggested_black_box_confirmed` (`778.cap` of section 0.4) for the layout.
`source_suggested` for the effect on the client and for the wrong array length. `design` for the
writer. Kind: wire. Confidence: high for the layout, medium for the rest.

### CHD-LGT-002: Wire forms of a bit set

- **Observer:** the vanilla client.
- **Byte form:** a VarInt count `k`, then `k` bytes. The bit `i` is the bit `i mod 8` of the byte
  `i / 8`. The bit 0 of a byte is its low bit.
- **Long form:** a VarInt count `k`, then `k` Longs. The bit `i` is the bit `i mod 64` of the Long
  `i / 64`. The bit 0 of a Long is its low bit.
- **Form of each version:** the light data of 777 and 778 uses the byte form. The light data of
  772 to 776 uses the long form. `translation-776.md`, TR776-CHK-003, changes the form.
- **Length:** the vanilla server writes the smallest count that holds the highest bit. The vanilla
  client accepts a larger count. The bits of the added bytes or Longs are 0.
- **Example:** the set {2, 3} is `01 0C` in the byte form. It is `01 00 00 00 00 00 00 00 0C` in
  the long form.

Provenance: `source_suggested_black_box_confirmed` (`772.cap` for the long form, `778.cap` for
the byte form) for the two forms at the ends. `source_suggested` for the versions between them
and for the length. Kind: wire. Confidence: high at 772 and 778, medium between them.

---

## 3. Known vanilla quirks

None.

## 4. Intentional deviations

None.

## 5. Unresolved

- **CHDQ-01: `light_update` of 778** (CHD-PKT-001). Place a block near a light source in a session of a 26.4 client with
  `tools/mcrs_minecraft_client_recorder`. Confirm the VarInt chunk coordinates and the byte form
  of the masks.
- **CHDQ-02: Versions between the ends** (CHD-LGT-002). Record a session of a 26.2 client and of
  a 26.3 client. Confirm the long form in 776 and the byte form in 777.
- **CHDQ-03: Bits of a cell** (CHD-SEC-002). Send a section with `b` of 2 to a 26.4 client of
  `tools/vanilla-client`, with 256 Longs of 4-bit cells. Confirm that the client shows the
  blocks. Send a section with `b` of 2 and 128 Longs, and record the failure.
- **CHDQ-04: Larger count of a bit set** (CHD-LGT-002). Send a light mask with two added zero
  bytes to a 26.4 client. Confirm that the client shows the same light.
