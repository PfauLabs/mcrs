# Dimension generator: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states how a dimension gets its generator. The generator comes from one of five
places: the saved recipe of a created dimension, a dimension file, the server list, the save or a
world preset. It also states what occurs when a dimension cannot open. The flat generator is in
`flat-generator.md`. The files of a created dimension are in `persistence.md`, SAVE-DIM-001 to
SAVE-DIM-004. These are outside this document:

- the fields of the noise generator and of the debug generator;
- the fields of the generator of a plugin;
- the dimension type;
- the selection of a world preset for a new world;
- the names of the calls and of their answers, which RFD 89 states.

## 0. Conventions

### 0.1 Terms

- **Dimension file**: an entry of the data pack registry `minecraft:dimension`, in the file
  `data/<namespace>/dimension/<path>.json`. Its key is the key of the dimension.
- **Generator**: the object in the field `generator` of a dimension file, of a world preset
  entry, of a saved dimension or of a template.
- **Generator type**: the field `type` of a generator. Its value is an identifier (REG-ID-001).
- **Vanilla type**: a generator type that is an entry of the static registry
  `minecraft:worldgen/chunk_generator`.
- **Plugin type**: a generator type whose namespace is not `minecraft`.
- **Provider**: the plugin that adds a generator type to the server. It reads the other fields of
  the generator and generates the columns. A vanilla type also needs a provider.
- **World preset**: an entry of the data pack registry `minecraft:worldgen/world_preset`. Its field
  `dimensions` maps a dimension key to an object with the fields of a dimension file.
- **Enabled pack**: a data pack of the pack stack of the world (`registry.md`, REG-PACK).
- **New world**: a world with no save at the start of the server.
- **First start**: the start that SAVE-NEW-002 of `persistence.md` defines.
- **Recipe**: the dimension type, the generator, the seed and the structure option of a dimension.
- **Structure option**: the value that states whether a dimension generates structures.
- **Template**: the values that a user of the library gives to create a dimension. It holds the
  recipe, the storage (`persistence.md`, SAVE-DIM-001) and two settings that are not in the recipe.
- **Created dimension**: a dimension that a user of the library created from a template.
- **Server list**: the dimensions that the plugin configuration of the server gives. A server can
  have no server list.
- **Start list**: the keys of the dimensions that the server opens at its start (DIM-GEN-004).
- **Spawn dimension**: the dimension of the key `spawn` of `level.dat`. When the start list does not
  have that dimension, the spawn dimension is the overworld (`player-death.md`, PLD-RSP-004). When the
  start list has no overworld, the spawn dimension is the first dimension of the start list.

### 0.2 Provenance and kind

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `DIM-GEN` | the fields of a dimension file, the source of the recipe of a dimension and a dimension that cannot open |
| `DIM-GEN-DEV` | intentional deviations |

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
| a plugin type | the fields that its provider reads (DIM-GEN-003) |

- **Failure:** a dimension file fails to decode in each of these cases:
  - The field `type` or the field `generator` is absent.
  - The generator has no `type`, or its `type` is not an identifier.
  - The generator type is in the namespace `minecraft` and is not a vanilla type.
  - The other fields of a vanilla type do not decode.
- **Report:** the load reports the error under the key of the dimension file (`registry.md`,
  REG-ERR-002). A load at server start then fails (REG-ERR-003).

Provenance: `source_suggested_black_box_confirmed`. The registry report
`assets/mcrs/reports/registries.json` lists the three vanilla types. FLAT-E4 of
`flat-generator.md` shows the failures for an absent `type`, for an absent `generator` and for an
unknown generator type. `design` for the plugin type (DIM-GEN-DEV-001). Kind: semantic; deviation
for the plugin type. Confidence: high.

### DIM-GEN-003: The generator type of a plugin

- **Observer:** a data pack, a save file, and a user of the library.
- **Places:** a plugin type can be in each place that holds a vanilla type:
  - a dimension file;
  - an entry of a world preset;
  - `world_gen_settings.dat` (`persistence.md`, SAVE-DATA-001);
  - `dimension.dat` (`persistence.md`, SAVE-DIM-002);
  - the server list and a template.
- **Form:** the generator is an object with the field `type` and the fields of the provider, at the
  same level. A save holds the same object as NBT. This dimension file is an example:

```json
{ "type": "minecraft:overworld",
  "generator": { "type": "plots:grid", "plot_size": 42, "road": "minecraft:stone" } }
```

- **Load:** the load of the data packs and of the save does not check a plugin type. It does not
  check that a provider exists or that the other fields are correct. Thus a pack with a dimension
  file of an absent plugin loads with no error.
- **Open:** the server looks for the provider when the dimension opens. The provider then reads the
  other fields. It fails for a field that it refuses. DIM-GEN-006 states the result of the failure.
- **Sea level:** a provider can give the sea level of its dimension. When it gives none, the sea
  level is 63.
- **Vanilla type with no provider:** a server can have no provider for a vanilla type. The load then
  succeeds, and the dimension cannot open (DIM-GEN-006).
- **Two providers:** when two plugins add the same generator type, the server does not start. The
  error names the generator type.
- **Postconditions:** each open dimension has a generator. A dimension of air is a dimension with
  the generator type `minecraft:flat` and an empty list `layers`.

Provenance: `design`. The game has no generator type of a plugin. RFD 89 gives the reasons. Kind:
deviation (DIM-GEN-DEV-001). Confidence: high.

## 2. The source of a recipe

### DIM-GEN-002: The dimension file wins

- **Observer:** a player in normal play, and a data pack.
- **Scope:** this rule orders the data pack and the save. DIM-GEN-004 adds one source
  before them and one source between them.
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

### DIM-GEN-004: The sources in their order

- **Observer:** a player in normal play, a data pack, a save file, and a user of the library.
- **Behavior:** the recipe of a key comes from the first source of this table that has the key:

| Number | Source | Seed and structure option |
|--------|--------|---------------------------|
| 1 | `dimension.dat` of a created dimension (`persistence.md`, SAVE-DIM-002) | those of the file |
| 2 | a dimension file of an enabled pack | the seed of the world; the structure option of the server list for the key, or of the world when the server list does not have the key |
| 3 | the server list | the seed of the world; the structure option of the list |
| 4 | for a new world with no `world_gen_settings.dat`, the world preset; for each other world, `world_gen_settings.dat` | those of the world |

- **World values:** the seed and the structure option of the world are `seed` and
  `generate_structures` of `world_gen_settings.dat`. When the world generates no structures, the
  sources 2 to 4 give no structures.
- **Structures of the server list:** the server list states a structure option for each of its
  keys. The default is on. A dimension file replaces the dimension type and the generator of such a
  key, and the structure option of the list stays.
- **No second source:** the server uses only the first source that has the key. When the recipe of
  that source is damaged, or when the dimension cannot open, the server does not try the next
  source.
- **Start list:** the start list holds each key of these sets:
  - the keys of the server list, or the keys of source 4 when there is no server list;
  - the keys of the dimension files of the enabled packs;
  - the keys of `start_dimensions.dat` (`persistence.md`, SAVE-DIM-003).
- **Closed keys:** a key of a source that is not in the start list stays closed. A user of the
  library can open it. A key of source 4 in a world with a server list is an example.
- **Create:** a user of the library cannot create a dimension with a key that a source has. The call
  gets an error, and nothing changes.
- **Conflict:** a later data pack or server list can add the key of a created dimension. The
  dimension then opens from `dimension.dat`. At that start, the server logs a message with the key
  and the source that it did not use.

Examples:

| `dimension.dat` | Server list | Dimension file | Save | Result |
|-----------------|-------------|----------------|------|--------|
| absent | absent | flat | noise | flat |
| absent | noise | flat | noise | flat |
| absent | noise | absent | flat | noise |
| `plots:grid` | absent | flat | absent | `plots:grid`, and a message with the conflict |
| damaged | absent | flat | absent | the dimension does not open |

Provenance: `design`. Reason for source 1: its columns exist, and another generator makes a seam in
the terrain. The order of the sources 2 and 4 is DIM-GEN-002. Reason for source 2 before source 3:
a data pack changes a dimension of the server with no change of the server. Kind: semantic.
Confidence: high.

### DIM-GEN-005: A saved recipe wins

- **Observer:** a player in normal play, and a user of the library.
- **Inputs:** a user of the library asks to open a dimension or to create it when it does not exist.
  The key has a `dimension.dat`, and the dimension is closed. The user gives a template.
- **Behavior:** the dimension opens from the saved recipe. The recipe of the template has no effect,
  and `dimension.dat` does not change.
- **Comparison:** the server compares the two recipes in this order, and it stops at the first
  difference:
  1. `type`: the two dimension type keys are equal.
  2. `generator`: the two generators are equal, as the paragraph "Generators" states.
  3. `seed`: the two integers are equal.
  4. `generate_structures`: the two values are equal.
- **Empty values:** a template can have no seed and no structure option. The server puts the value
  of the world in its place before the comparison.
- **Generators:** two generators with different generator types are different. For one generator
  type, the provider reads each of the two and writes it again with all its fields. The two are
  equal when the two written forms are equal:
  - The order of the fields has no effect. The order of a list has an effect.
  - A field that is absent and a field with its default value are equal.
  - The form of the source, JSON or NBT, has no effect.
- **Answer:** when the recipes are equal, the answer states that the saved dimension opened. When
  they are different, the answer states this and names the first field that differs. It is a
  success.
- **Log:** the server logs a difference one time for each generator type in one run.
- **Open dimension:** when the dimension is already open, the server does not compare the recipes.
  It compares only the storages. When they are equal, the call succeeds, the answer states that the
  dimension is already open, and no setting of the template has an effect.
- **Storage:** the storage is not a part of the recipe. SAVE-DIM-001 of `persistence.md` states the
  error for a different storage, of a closed and of an open dimension.

Examples, for a provider whose field `road` has the default `minecraft:stone`. The world seed is 42:

| Saved recipe | Template | Result |
|--------------|----------|--------|
| `plot_size` 42, `road` `minecraft:stone` | `plot_size` 42, no `road` | equal |
| `plot_size` 42 | `plot_size` 48 | opens with 42; the answer names `generator` |
| `seed` 42 | no seed | equal |
| `seed` 7, `plot_size` 42 | no seed, `plot_size` 48 | opens with 7 and 42; the answer names `generator` |

Provenance: `design`. Reason: a new recipe beside old columns makes a seam in the terrain. To get
the new recipe, a user deletes the dimension and creates it again. Kind: semantic. Confidence: high.

## 3. A dimension that cannot open

### DIM-GEN-006: Failures

- **Observer:** a player in normal play, the operator through the log, and a user of the library.
- **Causes:** a dimension cannot open in each of these cases:
  - The generator type has no provider.
  - The provider refuses the fields of the generator, or it cannot make its tables from them.
  - `dimension.dat` is damaged, or it has another `DataVersion` (SAVE-DIM-002).
  - The key is in `start_dimensions.dat`, and no source has a recipe for it.
  - The named folder is absent, or the server cannot take its lock (SAVE-LOCK-004).
- **Behavior:** the result depends on the world and on the dimension:

| World | Dimension that fails | Result |
|-------|----------------------|--------|
| at its first start | any dimension of the start list | the server does not start, and it writes no file (`persistence.md`, SAVE-NEW-003) |
| at each other start | the spawn dimension | the server does not start |
| at each other start | any other dimension of the start list | the dimension stays closed, its files do not change, and the server starts |
| while the server runs | the dimension of a call | the call gets the error, and no file changes |

- **Report:** each failure gives a message with the key of the dimension and the cause. When the
  cause is the generator type, the message also names it. An error that stops the start has the same
  content.
- **No replacement:** the server never opens the dimension with another generator.
- **Next start:** the key stays in `start_dimensions.dat`. The next start tries again. Thus the
  dimension returns with its saved columns when its plugin returns.
- **Players:** a player whose saved dimension stays closed joins at the world spawn
  (`persistence.md`, SAVE-PLAYER-001, paragraph "Closed dimension").

Examples, for a world that had a start before. Its spawn is in the overworld:

- A pack holds a dimension file `plots:main` with the generator type `plots:grid`. The operator
  removes the plugin. The server starts, `plots:main` stays closed, and the log names `plots:main`
  and `plots:grid`.
- The dimension file of `minecraft:overworld` names `plots:grid`, and the plugin is absent. The
  server does not start.
- A dimension file names `minecraft:grid`. The load of the packs fails (DIM-GEN-001).

Provenance: `design`. RFD 89 gives the reasons. Kind: deviation (DIM-GEN-DEV-001). Confidence: high.

## Unresolved

None.

## Intentional deviations

### DIM-GEN-DEV-001: An unknown generator type closes one dimension

- **Rule:** DIM-GEN-001, DIM-GEN-003 and DIM-GEN-006.
- **Reference:** each generator type that is not a vanilla type fails the decode of the dimension
  file. The load of the packs fails, and the server does not start (FLAT-E4 of `flat-generator.md`).
- **Reason:** a plugin adds its own generator types, and a data pack and a save name them. An
  operator who removes a plugin must still get a server that runs. The columns of the dimension must
  stay as they are until the plugin returns.
- **Scope:** the difference applies only to a generator type outside the namespace `minecraft`. A
  plugin type in the spawn dimension, or at the first start of a world, still stops the start.
- **Visible to the client:** yes. The player joins the server, and the dimension is not in the list
  of dimensions (`login.md`, LOGIN-JOIN-010). The reference server does not start.
- **Bug reference:** none.
- **Test:** a differential test uses only vanilla types in its packs and saves.

## Known vanilla quirks

None.
