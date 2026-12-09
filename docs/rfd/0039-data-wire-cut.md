# RFD 39: Cut the data and wire hubs

- Authors: andreypfau
- State: prediscussion
- Labels: crate, data, wire

This RFD gives the design for seven `wide-directory` lines of `.deslop-please.allow`: `nbt`,
`volume`, `keys`, `environment`, `game_registries`, `protocol_game` and `anvil`. Each crate is a
hub: many crates depend on it. Three crates get a cut with a measured witness. One crate gets a
change of the generator. One crate gets a first cut that does not close it. Two crates have no
cut with a witness, and this RFD gives the cause and the direction of a new design. Read this RFD
before you split one of the seven crates or move one of their files.

Names in this RFD drop the prefix `mcrs_minecraft_`. This RFD holds no code.

## Problem

The limit of RFD 14 is 15 entries in a `src/` directory. The seven crates have 17 to 29 entries.
RFD 26 gives the order of the tests: placement, the feature test, the layer test, the profile
test, the witness test of RFD 14. A cut of a hub changes the manifest of each user. Thus each
step of this RFD is one pull request that merges before the next step starts.

## What is known

The author read the facts on the branch `d2-rfd-datawire` at commit `a8f72dfd5`. Each
`cargo tree` command ran with `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the environment.

### The counts

"Entries" is `ls <crate>/src | wc -l`. "Above" is the count of
`cargo tree -i <crate> -e normal --prefix none --workspace | cut -d' ' -f1 | sort -u`, without the
crate itself. "Manifests" is the count of `Cargo.toml` files that name the crate, with
dev-dependencies.

| Crate | Directory | Entries | Above | Manifests |
|---|---|---|---|---|
| `nbt` | `crates/wire` | 21 | 164 | 60 |
| `volume` | `crates/data/storage` | 21 | 71 | 26 |
| `keys` | `crates/data/registry` | 21 | 68 | 9 |
| `environment` | `crates/data/world` | 17 | 59 | 16 |
| `game_registries` | `crates/data/registry` | 24 | 50 | 48 |
| `protocol_game` | `crates/data/protocol` | 29 | 48 | 39 |
| `anvil` | `crates/data/world` | 26 | 33 | 7 |

`game_registries` has 21 files and three submodule directories: `entity/`, `item/` and
`worldgen/`. The three directories hold four source files together.

### The method

The author read the `use` paths of each user crate with a script. The script separates the paths
of `src/` from the paths of test code. It does not resolve a glob import, so the author checked
each named witness with `grep` on its `src/`. For each witness, the author listed the crates of
its normal dependency closure (`cargo metadata`) that name the cut crate. A witness is "measured
before the cut" when no crate of its closure names an item of the other part. The check after
the cut is the stand-alone tree of RFD 26.

### Other work on these crates

- Pull request #707 publishes `nbt` at version 0.6.0. It changes only the manifest of `nbt`. A
  published crate fixes its public items. No other open pull request touches a file of the seven
  crates (#1145, #1158, #1205, #1217).
- The generator `tools/mcrs_minecraft_update` writes each file of `keys`. It writes five files of
  `game_registries`: `registry_keys.rs`, the two `test_*_keys.rs` files and the two
  `world_preset_*.rs` key files. A hand move of a generated file is undone by the next run.
- Ten files of `docs-site` name a source path of `nbt`, `volume`, `anvil`, `game_registries` or
  `protocol_game` in their `sources`.
- `crates/data/world` holds 15 crates today. It can take no new crate.

### `volume`

The crate has no feature and four dependencies: `mcrs_voxel`, `chunk`, `core` and `thiserror`.
Its files form three sets.

| Set | Files | Edges |
|---|---|---|
| The view traits | `access`, `block`, `block_entity`, `bounds`, `columns`, `cursor`, `dense`, `light`, `restrict`, `visit`, `voxels`, `box_volume` | none to the other sets |
| The volumes over chunk containers | `paletted`, `snapshot`, `sparse` | to the view traits; they are the only files that name `chunk` |
| The scheduled ticks | `kinds`, `tick_kind`, `tick_urgency`, `pending_tick`, `schedule_ticks` | to `access` only (`Volume`, `Denied`) |

- `collision_table` names `BlockVolume`, `SectionBlocks`, `PaletteBuffer` and `Unavailable`.
- `mesh` names `Access`, `BlockVolume`, `DenseSection`, `LightVolume`, `SectionBlocks`,
  `Unavailable` and `Volume`.
- `light_engine` names `PalettedSection`, `Snapshot`, `SectionBox`, `ColumnLayout` and view
  traits. It names no tick type.
- In the closure of each of the three crates, no other crate names `volume`.
- `SparseVolume` has no production user. Only test code names it.
- `sparse.rs` calls three crate-private functions of the view files: `section_inside`,
  `section_meets` and `walk`.

### `environment`

| Set | Files | Edges |
|---|---|---|
| The attributes | `attribute_id`, `attribute_map`, `attribute_value`, `color`, `kind`, `mob_spawns`, `operation`, `value` | none to the other sets |
| The timelines | `easing`, `track`, `timeline`, `time_marker` | `track` and `easing` name the attributes |
| The world clocks | `clock_time`, `clock_markers`, `world_clocks`, `world_clock_plugin` | `world_clocks` names `clock_time` only |

- The attributes hold the dependencies `entity`, `item`, `particle`, `sound`, `value_provider`,
  `trig` and `numeric`. The timelines and the clocks use none of them.
- `biome_file` names `AttributeError`, `MobSpawnSettings`, `ModifierMap`, `Operation` and
  `attribute_id`. `loot_condition` names `AttributeType`, `AttributeValue`, `default_value` and
  `info`. In the closure of each, no other crate names `environment`.
- `save` names only `ClockTime`. `engine_shared` names only `ClockEdit`. The closure of each
  holds `dimension_environment`, which names the attributes and the timelines.
- `easing.rs` calls the crate-private function `read_float` of `attribute_value.rs`.
- `world_clock_plugin.rs` is a Bevy plugin with a system behind the feature `bevy`. `AGENTS.md`
  says that a feature `bevy` below layer 5 adds no system.

### `game_registries`

| Set | Files | Production users |
|---|---|---|
| The declaration list | `registries`, `packs`, `declaration_error`, `registry_keys`, `chat_type`, `sulfur_cube_archetype`, `test_types`, two `test_*_keys` files | `client_world`, `engine_registries`, two examples |
| The dimension list | `chunk_generator`, `dimension`, `worldgen/world_preset`, two `world_preset_*` key files | `save`, `engine_shared`, `engine_server`, `worldgen_generator` |
| The item table load | `registry_names`, `item_table_inputs`, `loaded_items`, `item/definitions` | `inventory_server`, `inventory_client`, `vanilla_inventory`, `client_gui`, `client`, `engine_registries`, `client_world` |
| The variant files | `variant` | `entity_render`, `worldgen_generator`, `client` |
| The fixtures | `test_registries`, `test_corpus`, `registry_load`, `entity/census` | test code only |

- `registries.rs` names the dimension list and the variant files. It names no item file.
- The feature `test-support` gates `test_registries` and `test_corpus`. It adds four
  dependencies: `client_jar`, `registry_load`, `registry_receive` and `worldgen_builtin`.
  `registry_load.rs` holds only re-exports behind that feature.
- 29 crates name `game_registries` only as a dev-dependency, and they name only the fixtures.
  Three crates pass the feature on: `gui_primitives`, `worldgen_generator`, `engine_registries`.
- `entity/census.rs` is a test module with a fixture directory in `src/`.
- `entity_render` names only `FrogVariantFile` and `PigVariantFile`. No other crate of its
  closure names `game_registries`. Its stand-alone tree holds 368 crates.
- `save` names only `DimensionEntry` and `WorldPreset`. No other crate of its closure names
  `game_registries`.
- `inventory_server` names only `RegistryNames`. Its closure holds `engine_shared` and `save`,
  which name the dimension list only.
- RFD 18 proposes the variant files as a crate of their own, and names the cut
  `item_registries`.

### `keys`

The crate has 19 key modules and `registry.rs`. The generator writes there the names of each
static registry that no crate keys by a type.

- `command_argument_type` has typed readers: `command_tree`, `command_argument_vanilla`.
- `creative_mode_tab` has typed readers: `menu_geometry`, `creative_report`.
- `vanilla_command` and `client_world` read the constant `POINT_OF_INTEREST_TYPE` of
  `registry.rs`.
- `game_event_tags` and `point_of_interest_type_tags` have no reader.
- The other 15 modules have one reader: `registry_catalog` reads `ENTRIES` of each. No crate
  reads a constant of these modules.

### `protocol_game`

`clientbound.rs` (1001 lines), `serverbound.rs` (376 lines) and `table.rs` name the other 25
files. No other file names these three. 24 crates name `clientbound`, and 17 name `serverbound`.

- `chat_client` names only `CommandSuggestion` and `text`. `engine_physics` names only `Hand`,
  `SwingAnimationKind` and `entity`. In the closure of each, no other crate names
  `protocol_game`.
- `crates/profiles.json` has one row with the root crate `protocol_game`.

### `nbt`

- `test.rs` (591 lines) is a test module in `src/`.
- `nbt_compress.rs` (35 lines, four functions) is the only file that uses `flate2`. The
  stand-alone tree of `wire` holds no `flate2`. The stand-alone tree of `text` holds `flate2`,
  and the only paths to it go through `nbt`.
- `wire.rs` is the only file that uses the crate `wire`.
- `nbt_tag.rs` implements `Serialize` and `Deserialize` for the tag type. That impl reads a
  thread-local flag that `deserializer.rs` and `tag_deserializer.rs` set
  (`binary_read_guard.rs`). `budget.rs` holds a second thread-local value.
- `network` names only `NbtBudget` and `NbtQuotaExceeded`. `command_argument_vanilla` names only
  `NbtCompound`. The closure of each holds `text`, and `text` names the serde helpers.
- `bedrock_protocol_game` names only the tag types, the encodings and the binary reader. No
  crate uses `bedrock_protocol_game`.
- The stand-alone tree of the example `status_ping` holds 163 crates, with `nbt`, `text` and
  `flate2`, and without `bevy_ecs`.

### `anvil`

| Set | Files |
|---|---|
| The region file | `region`, `record_write`, `record_payload`, `record_compression`, `record_method`, `method_recovery`, `region_layout`, `region_record`, `sector_record`, `placed_record`, `directory_entry`, `held_header`, `synchronous_writes`, `unforced`, `written_batch` |
| The chunk model | `chunk`, `chunk_read`, `palette`, `record`, `retrogen`, `structures`, `ticks`, `write` |
| A fixture | `fixture`, behind the feature `bench-helpers` |

- The region file uses `flate2`, `lz4-java-wrc`, `mcrs_atomic_file` and the file system. The
  chunk model uses `nbt`, `serde`, `codec`, `chunk`, `block_key` and `structure_piece`.
- One edge joins the sets: `RegionFile::read_chunk` calls the chunk parser. It tries each
  compression method until the parser accepts the result.
- `region_disk` names both sets. `engine_columns` and `vanilla_worldgen` name only types of the
  chunk model, but each is above `region_disk`. Each production crate above `anvil` is also
  above `region_disk`. The example `worldgen_preview` is not a witness (RFD 26).
- `region_disk` has no line in the allow file.

## Determination

The maintainer decided open question 2: `SparseVolume` stays. It is the one writable store of
paletted sections with absent sections. `BoxVolume` is dense, and `Snapshot` is read-only. A bot
world, a viewer and a test host need this store, so it is a library type. It moves to
`volume_paletted`.

Each other point of section "Proposal" is proposed. Section "Open questions" lists the points
that need a decision of the maintainer.

## Proposal

### The crate table

| Crate today | Entries | Result | Entries after |
|---|---|---|---|
| `volume` | 21 | `volume` (views), `volume_paletted`, `scheduled_tick` | 13, 4, 6 |
| `environment` | 17 | `environment_attribute`, `environment` (timelines and clocks) | 9, 8 |
| `game_registries` | 24 | `game_registries`, `world_preset`, `item_registries`, `variant_file`, `registry_fixtures` | 10, 7, 5, 2, 3 |
| `keys` | 21 | `keys`, by a change of the generator | 4 |
| `protocol_game` | 29 | `protocol_game` (packets), `protocol_field` | 4, 24 to 26: not closed |
| `nbt` | 21 | no cut with a witness; placement only | 20: not closed |
| `anvil` | 26 | no cut with a witness; placement only | 25: not closed |

### `volume`: three crates

| Crate | Layer and directory | Files |
|---|---|---|
| `volume` | 4, `crates/data/storage` | the twelve view files and `lib.rs` |
| `volume_paletted` | 4, `crates/data/storage` | `paletted`, `snapshot`, `sparse`, `lib.rs` |
| `scheduled_tick` | 4, `crates/data/storage` | `kinds`, `tick_kind`, `tick_urgency`, `pending_tick`, `schedule_ticks`, `lib.rs` |

`volume_paletted` and `scheduled_tick` depend on `volume`. No edge joins the two.

| Pair | Witness | State |
|---|---|---|
| `volume`, `volume_paletted` | `collision_table` and `mesh` build `volume` without `volume_paletted` | measured before the cut |
| `volume`, `scheduled_tick` | `mesh`, `collision_table` and `light_engine` build `volume` without `scheduled_tick` | measured before the cut |
| `volume_paletted`, `scheduled_tick` | `light_engine` builds `volume_paletted` without `scheduled_tick` | measured before the cut |

`volume_paletted` also passes the own-dependency test: `volume` loses the dependency `chunk`.
After step 3, the stand-alone tree of `mesh` holds no `chunk`.

`sparse.rs` uses three crate-private functions of `volume`. The cut makes each of them a public
method of the type that it tests: `SectionPos::intersects` and `SectionPos::is_inside` take a
`BoundingBox`, and `SectionBox::visit` walks a volume. No function becomes public as a free
function. `paletted.rs` also needs the two constructors of `Palette`: `Palette::uniform` and
`Palette::listed` become public.

RFD 14 names the sub-group directory `crates/data/storage` for `chunk`, `volume`, `heightmap`,
`anvil` and `save`. The first step of the migration makes it, because `crates/data/world` is
full.

### `environment`: two crates

| Crate | Layer and directory | Files |
|---|---|---|
| `environment_attribute` | 4, `crates/data/world` | `attribute_id`, `attribute_map`, `attribute_value`, `color`, `kind`, `mob_spawns`, `operation`, `value`, `lib.rs` |
| `environment` | 4, `crates/data/world` | `easing`, `track`, `timeline`, `time_marker`, `clock_time`, `clock_markers`, `world_clocks`, `lib.rs` |

`environment` depends on `environment_attribute`. The witness is the own-user test of RFD 14,
determination 13: `biome_file` and `loot_condition` build the attributes without the timelines
and the clocks. The state is measured before the cut. The feature `bevy` stays in `environment`
only. `read_float` becomes public. `world_clock_plugin` moves to `engine_registries`, which
adds the plugin today. `WorldClockSystems` moves with it.

A third crate for the world clocks has no witness today. `save` and `engine_shared` name only a
clock type, but each holds the attributes through `dimension_environment`. This RFD does not
make that crate.

### `game_registries`: five crates

| Crate | Layer and directory | Files | Entries |
|---|---|---|---|
| `game_registries` | 4, `crates/data/registry` | `registries`, `packs`, `declaration_error`, `registry_keys`, `chat_type`, `sulfur_cube_archetype`, `test_types`, two `test_*_keys` files, `lib.rs` | 10 |
| `world_preset` | 4, `crates/data/world` | `chunk_generator`, `dimension`, `world_preset`, `world_preset_keys`, `world_preset_tag_keys`, `registry_keys`, `lib.rs` | 7 |
| `item_registries` | 4, `crates/data/item` | `registry_names`, `item_table_inputs`, `loaded_items`, `item_definitions`, `lib.rs` | 5 |
| `variant_file` | 4, `crates/data/variant` | `variant`, `lib.rs` | 2 |
| `registry_fixtures` | fixtures, `crates/data/registry` | `test_registries`, `test_corpus`, `lib.rs` | 3 |

`game_registries` depends on `world_preset` and `variant_file`. `registry_fixtures` depends on
`game_registries` and `item_registries`. No other edge exists between the parts.

- `registry_fixtures` passes step 2 of RFD 26. The feature `test-support` gates four
  dependencies, and each build with the feature off is a witness. The feature ends. The 29
  dev-dependencies and the three features that pass it on name the new crate.
  `registry_load.rs` goes, because it holds only re-exports. `entity/census.rs` becomes a module
  of `tests/it` of the crate that owns its fixture (determination 19 of RFD 14).
- `variant_file` follows the direction of RFD 18, section "The variant files".
- The generator changes the owner row of `minecraft:worldgen/world_preset` to `world_preset`.
  It then writes the three generated files of that crate.

| Pair | Witness | State |
|---|---|---|
| `variant_file`, each other part | `entity_render` builds `variant_file` alone | measured before the cut |
| `world_preset`, `game_registries` | `save` and `engine_shared` build `world_preset` without the declaration list | measured before the cut |
| `world_preset`, `item_registries` | `save` builds `world_preset` without `item_registries` | measured before the cut |
| `item_registries`, `game_registries` | `inventory_server` builds `item_registries` without the declaration list | predicted: its closure holds `engine_shared` and `save`, which move to `world_preset` |
| `registry_fixtures`, each other part | each production build, by the feature test | measured before the cut |

### `keys`: a change of the generator

No cut applies: the crate is generated, and its 19 modules are one kind of file. The cause of
the count is that the generator writes one module for each registry, also when no code reads a
constant of it.

Proposed, as stage B of RFD 16 says: the generator writes the name list of a static registry
with no typed reader into `registry_catalog`. It writes a key module only for a registry that
has a typed reader. It writes no tag file without a reader (determination 11 of RFD 14).

| File of `keys` | After |
|---|---|
| `lib.rs`, `registry.rs` | stay |
| `command_argument_type.rs`, `creative_mode_tab.rs` | stay: each has typed readers |
| `game_event_tags.rs`, `point_of_interest_type_tags.rs` | go: no reader |
| the other 15 modules | go: the catalog holds their name lists |

The crate ends at 4 entries. No user crate changes, because no user names a module that goes.
The table of typed readers lives in the generator, beside `NAMED_ENTRIES`.

The other choice is determination 1 of RFD 18: list the 15 registries as `Names::Reported`. The
load then reads their names from the report file. RFD 18 says that a proxy needs the names
without a data pack. Thus this RFD prefers the constant lists in the catalog.

### `protocol_game`: one cut, not closed

| Crate | Layer and directory | Files | Entries |
|---|---|---|---|
| `protocol_game` | 4, `crates/data/protocol` | `clientbound`, `serverbound`, `table`, `lib.rs` | 4 |
| `protocol_field` | 4, `crates/data/protocol` | the other 25 files and `lib.rs` | 26 |

`protocol_game` depends on `protocol_field`. The witness is the own-user test: `chat_client` and
`engine_physics` build the field types without the packet lists. The state is measured before
the cut. The row of `crates/profiles.json` keeps the root crate `protocol_game`, and a second
row with the same refused costs gets the root crate `protocol_field`.

Placement moves `Difficulty` into `serverbound.rs` before the cut, if only that file names it.
`protocol_field` still has about 25 entries. This RFD does not close it. The candidates for its
parts are the chunk codecs (`chunk`, `section`, `light_codec`), the entity fields, and the item,
recipe and trade fields. The author did not measure a witness for each pair. That work is
step 8 of the migration, and it can end in step 6 of RFD 26.

### `nbt`: no cut with a witness

Placement moves `test.rs` to `tests/it` (determination 19 of RFD 14). The crate has 20 entries
after it. No rule of placement moves a further file.

No cut passes.

- **The tag tree below the serde format.** The only crate that builds the tag tree without a
  serde helper is `bedrock_protocol_game`, and no crate uses it. `network` and
  `command_argument_vanilla` hold the serde helpers through `text`. The cut also puts a
  thread-local flag on a crate boundary.
- **The gzip functions.** `flate2` is a measured cost of `text`. But the part is one file of
  four functions, and step 2 of RFD 26 rejects a part of that size.
- **The wire functions.** `wire.rs` is one file. Each of its users also names other items of
  `nbt`.
- **A profile.** No row of the profile table refuses a dependency of `nbt`.

The cause is that the crate holds three things: the tag tree with its binary form, the serde
format, and the helpers of other formats (gzip, the packet form). The serde impl of the tag
type joins the first two through hidden state.

The direction of the new design, for the RFD of `nbt` (step 6 of RFD 26):

1. Replace the thread-local read flag with a value that the deserializer states. Then the tag
   tree does not read the state of the serde format.
2. Make the lower crate the tag tree, the three encodings, the binary reader and the budget.
   Make the upper crate the serde format, the array helpers and the flag helpers.
3. Move the NBT form of a text component out of `text` into a crate above `text`, or measure
   that no proxy path needs it. Then `network` is a real witness: it builds the budget and the
   tag tree without the serde format.
4. Give the gzip functions to the crate that owns the compressed file form, when one exists.

Point 3 decides the cut. Without it, the design has no witness and does not start.

### `anvil`: no cut with a witness

Placement moves `fixture.rs` out of `src/` (determination 19 of RFD 14). The integration tests
and the bench `decode_region` use it, so it goes to a fixtures module that both name. The
feature `bench-helpers` ends. The crate has 25 entries after it.

The two sets are two abstractions: a region file is a container of compressed records, and the
chunk model is the meaning of one record. No cut passes today, because `region_disk` is the
one user of both, and each other user is above `region_disk`. `region_disk` is not in the
baseline, so step 5 of RFD 26 gives no witness. No profile refuses a cost of one set.

The direction of the new design, for the RFD of `anvil` (step 6 of RFD 26):

1. `RegionFile` reads a record through a parser that the caller passes as `impl Fn`. The method
   recovery stays in the region file and calls that parser. Then no edge joins the two sets.
2. The region file becomes the crate `region_file` (15 files, 14 after placement of
   `WrittenBatch`). Its dependencies are `flate2`, `lz4-java-wrc`, `mcrs_atomic_file` and
   `mcrs_voxel`.
3. `anvil` keeps the chunk model (8 files).
4. The witness must be a production crate that builds one part alone. Two candidates exist.
   A store of entity records or of point records reads region files and no chunk model. A rules
   crate of world generation that makes `ChunkStructures` or `UpgradeData` builds the chunk
   model and no region file.

Neither candidate exists today. The author found no crate for either one.

### The profiles

The request for this RFD names two users that the table of RFD 26 does not hold: the save editor
and the example `status_ping`. This RFD uses neither as a witness. It proposes two rows for the
decision of the maintainer.

| Profile | It builds | It refuses |
|---|---|---|
| Save editor | `save`, `anvil`, `world_preset` | Bevy, `tokio`, `network`, `protocol_game`, the declaration list `game_registries` |
| Status ping | layers 1 to 3 | Bevy, each crate of layer 4 and higher |

The row "Save editor" keeps the cut of `world_preset` true after it merges. The row "Status
ping" keeps a boundary of today true. Neither row changes a result of this RFD.

### The directories after

| Directory | Today | After |
|---|---|---|
| `crates/data/world` | 15 | 12: five crates leave, `environment_attribute` and `world_preset` come |
| `crates/data/storage` | new | 7: `chunk`, `volume`, `heightmap`, `anvil`, `save`, `volume_paletted`, `scheduled_tick` |
| `crates/data/registry` | 13 | 14: `registry_fixtures` |
| `crates/data/item` | 13 | 14: `item_registries` |
| `crates/data/variant` | 13 | 14: `variant_file` |
| `crates/data/protocol` | 3 | 4: `protocol_field` |
| `crates/data` | 10 | 11: `storage` |

## Migration

Each step is one pull request and one implementer job. The order follows the count "Above", so
that the hub with the most users moves first. A step starts after the step before it merges.

Each step that adds or moves a crate changes the root `Cargo.toml`, `Cargo.lock`,
`docs/crates.md` and `.deslop-please.allow`. Thus no two steps run at the same time. Each step
runs `cargo run -p xtask -- crate-map`, runs `cargo nextest run` for each changed crate, and
prints the stand-alone tree of each witness in the pull request.

1. **`nbt`, placement.** Move `src/test.rs` into `tests/it`. Entries: 21 to 20. The line of the
   allow file stays. Conflict: #707 changes the manifest of `nbt`.
2. **The directory `crates/data/storage`.** Move `chunk`, `volume`, `heightmap`, `anvil` and
   `save` there. No source file changes. Update the paths of the root manifest, of the generator
   and of the `sources` of `docs-site` that name `volume` and `anvil`. Entries of
   `crates/data/world`: 15 to 10. Conflict: each step below that touches `volume` or `anvil`.
3. **`volume`.** Make `scheduled_tick` and `volume_paletted`. Entries: 21 to 13, 6 and 4. Check
   the three pairs of section "`volume`: three crates". Update the 26 manifests and the three
   `sources` entries of `docs-site`. Remove the allow line.
4. **`keys`, the generator.** Change `tools/mcrs_minecraft_update`: the table of typed readers,
   the name lists in the catalog, no tag file without a reader. Run the generator; do not edit a
   generated file. Entries: 21 to 4. Check: the registry order and each network id are equal to
   the values before the change. Remove the allow line. Conflict: step 6, which also changes
   the generator.
5. **`environment`.** Make `environment_attribute`. Move `world_clock_plugin` to
   `engine_registries`. Entries: 17 to 9 and 8. Check: the
   stand-alone trees of `biome_file` and `loot_condition` hold no `mcrs_minecraft_environment`.
   Update the 16 manifests. Remove the allow line.
6. **`game_registries`, the fixtures.** Make `registry_fixtures`. Move `entity/census.rs` to
   `tests/it`. End the feature `test-support`. Rewrite the 29 dev-dependencies and the three
   features. The tests of `block`, `worldgen_builtin` and `game_registries` that read the corpus
   move to the fixtures crate, because it is the lowest crate that sees both. In a crate that
   holds the tests of several crates, the test tree has one directory per crate under test.
   Entries: 24 to 20. Update the `sources` entry of `docs-site` that names `registry_load.rs`.
7. **`game_registries`, the three parts.** Make `variant_file`, `world_preset` and
   `item_registries`. Change the owner row of the world preset and run the generator. Entries:
   20 to 10, 2, 7 and 5. Check the pairs of section "`game_registries`: five crates"; the pair
   with `inventory_server` is predicted. `inventory_server` names no part after the cut of
   `inventory_server_sync`, so `inventory_server_sync` and `inventory_server_decode` are the
   witnesses of that pair. Remove the allow line. Conflict: step 4 (generator
   files `owners.rs`, `key_fixture.rs`, `catalog.rs`).
8. **`protocol_game`.** Make `protocol_field`. Entries: 29 to 4 and about 25. Check: the
   stand-alone trees of `chat_client` and `engine_physics` hold no
   `mcrs_minecraft_protocol_game`. Add the profile row. Update the 39 manifests and the
   `sources` entries of `docs-site` that name `table.rs` and `serverbound.rs`. The allow line moves to `protocol_field`. Then measure the pair witnesses
   of the parts of `protocol_field` and write its cut, or its new design.
9. **`anvil`, placement.** Move `fixture.rs` out of `src/` and end the feature `bench-helpers`.
   Entries: 26 to 25. The allow line stays.
10. **The RFD of `nbt`** and **the RFD of `anvil`**, by step 6 of RFD 26.

Steps 1 and 9 can run beside another step, because each changes one crate and no manifest of a
user. Steps 4 and 7 never run together.

## Options not chosen

- **A crate for the gzip functions of `nbt`.** One file of four functions. Step 2 of RFD 26
  rejects it.
- **The tag tree of `nbt` with `bedrock_protocol_game` as the witness.** A library that no crate
  uses spares no build.
- **A cut of `anvil` without a witness.** It lowers the count and changes no build of a user.
- **The world clocks as a third crate of `environment`.** No crate builds a clock without the
  attributes today.
- **The three submodule directories of `game_registries`.** They lower the count of files and
  change no build. The proposal removes each of them.
- **`Names::Reported` for the 15 registries of `keys`.** It adds a file read to each load and
  takes the names away from a build without a data pack.
- **A stores crate of `volume` with `BoxVolume` and `DenseSection`.** It makes five private
  functions public, and `mesh` then is no witness for the pair with the views.

## Open questions

1. `keys`: constant name lists in the catalog (proposed), or `Names::Reported`? Decided: constant
   name lists in the catalog. A proxy reads the names without a data pack, and a load reads no
   report file for them.
2. `volume`: does `SparseVolume` stay? Decided: it stays (section "Determination").
3. `nbt`: does the NBT form of a text component leave `text`? This decides whether `nbt` has a
   cut. Does #707 wait for the RFD of `nbt`?
4. `anvil`: is a store of entity records or of point records planned? It is the witness of the
   region file.
5. The profile rows "Save editor" and "Status ping": accepted or refused?
6. `environment`: `world_clock_plugin.rs` adds a system below layer 5. Which engine crate takes
   it? Decided: `engine_registries`. This crate adds the plugin today. `WorldClockSystems` moves
   with the plugin. A user imports them from `engine_registries`, and `environment` keeps no
   re-export.
7. `protocol_field` stays above the limit after step 8. Is a first cut that does not close the
   line accepted, or does the whole crate wait for its own RFD?

## What would reopen this

- A stand-alone tree after a step holds a crate that the pair table says it does not hold.
- A glob import that the script did not read gives a witness a use of the other part.
- A new user of `SparseVolume`, of a clock type alone, or of a region file alone.
- A change of the profile table of RFD 26.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 14: The crate rule and the sub-group directories of a layer.
- RFD 16: The loot registry identities. Stage B.
- RFD 18: The registry identities. Sections "The key crates" and "The variant files".
- RFD 20: The builder of the registries.
- RFD 23: The core numeric and voxel interfaces.
- RFD 26: The cut criteria for a crate that has no witness.
- `AGENTS.md`, sections "Layers" and "Working discipline".
- `.agents/rules/codec.md`, `.agents/rules/memory.md`.
- `crates/profiles.json`, `tools/mcrs_minecraft_update/src/owners.rs`.

## Status

2026-12-09: first text. The author measured the facts at commit `a8f72dfd5`. No determination
exists.

2026-12-09: the maintainer decided open question 2. `SparseVolume` stays. Step 3 is done.

2026-12-09: the maintainer decided open question 6. The world clock plugin moves to
`engine_registries`. Step 5 is done.
