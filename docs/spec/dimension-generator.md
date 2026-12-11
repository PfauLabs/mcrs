# Dimension generator: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states how a dimension gets its generator. The source is a dimension file of a
data pack, the save of the world or a world preset. The flat generator is in
`flat-generator.md`. These are outside this document:

- the fields of the noise generator and of the debug generator;
- the dimension type;
- the selection of a world preset for a new world;
- the set of dimensions of a world.

## 0. Conventions

### 0.1 Terms

- **Dimension file**: an entry of the data pack registry `minecraft:dimension`, in the file
  `data/<namespace>/dimension/<path>.json`. Its key is the key of the dimension.
- **Generator**: the object in the field `generator` of a dimension file or of a world preset
  entry.
- **Generator type**: the field `type` of a generator. Its value is an entry of the static
  registry `minecraft:worldgen/chunk_generator`.
- **World preset**: an entry of the data pack registry `minecraft:worldgen/world_preset`. Its field
  `dimensions` maps a dimension key to an object with the fields of a dimension file.
- **Enabled pack**: a data pack of the pack stack of the world (`registry.md`, REG-PACK).
- **New world**: a world with no save at the start of the server.

### 0.2 Provenance and kind

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `DIM-GEN` | the fields of a dimension file and the source of the generator of a dimension |

---

## 1. The dimension file

### DIM-GEN-001: Fields of a dimension file

- **Observer:** a data pack.
- **Behavior:** a dimension file is a JSON object with these fields:

| Field | Value | Required |
|-------|-------|----------|
| `type` | the key of an entry of the registry `minecraft:dimension_type` | yes |
| `generator` | a generator | yes |

- **Generator type:** the field `type` of the generator selects the other fields of the
  generator:

| Generator type | Other fields |
|----------------|--------------|
| `minecraft:flat` | `settings`, as `flat-generator.md` states |
| `minecraft:noise` | outside this document |
| `minecraft:debug` | outside this document |

- **Failure:** a dimension file with no `type`, with no `generator`, or with a generator type that is not an entry
  of `minecraft:worldgen/chunk_generator`, fails to decode. The load reports the error under the
  key of the dimension file (`registry.md`, REG-ERR-002). A load at server start then fails
  (REG-ERR-003).

Provenance: `source_suggested_black_box_confirmed`. The registry report
`assets/mcrs/reports/registries.json` lists the three generator types. FLAT-E4 of
`flat-generator.md` shows the three failures. Kind: semantic. Confidence: high.

## 2. The source of a generator

### DIM-GEN-002: The dimension file wins

- **Observer:** a player in normal play, and a data pack.
- **Behavior:** at each start of the server, each dimension gets its generator from one source.
  The source is the first item of this list with an entry for the key of the dimension:
  1. a dimension file of an enabled pack;
  2. for a new world, the world preset of the world; for a world with a save, the save.
- **Save:** for a new world, the save keeps the generator of each dimension of the world preset.
  It does not keep the generator of a dimension file. When a later start has no dimension file
  for that key, the dimension again gets the generator of the world preset.
- **Effect:** a column that the server generates uses the generator of this start. A column that
  a save holds keeps its blocks.

Provenance: `source_suggested_black_box_confirmed` by FLAT-E5 of `flat-generator.md`. In FLAT-E5,
a pack file for `minecraft:overworld` gives a flat overworld in a world with the world preset
`minecraft:normal`. After the pack leaves the world, a new column has the noise terrain of
`minecraft:normal`. Kind: semantic. Confidence: high.

## Unresolved

None.

## Intentional deviations

None.

## Known vanilla quirks

None.
