# RFD 39: Cut the data and wire hubs

- Authors: andreypfau
- State: prediscussion
- Labels: crate, data, wire

This RFD gives the design for seven `wide-directory` lines of `.deslop-please.allow`: `nbt`,
`volume`, `keys`, `environment`, `game_registries`, `protocol_game` and `anvil`. Each crate is a
hub: many crates depend on it. Six crates get a cut with a witness. One crate gets a change of
the generator. The first text closed four crates. The second text gives the design that closes
`protocol_game`, `nbt` and `anvil`. Read this RFD before you split one of the seven crates or move
one of their files.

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

**Superseded**: `SparseVolume` and `sparse.rs` are deleted, because nothing in production used them.
The two facts above describe the code before the removal.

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

### The second measurement

The author read the facts of `protocol_game`, `nbt` and `anvil` again on the branch `deslop` at
commit `3c895b1f8`. Steps 1 to 7 and step 9 of the first text are done at that commit.

| Crate | Directory | Entries | Above | Direct users |
|---|---|---|---|---|
| `nbt` | `crates/wire` | 20 | 200 | 61 |
| `protocol_game` | `crates/data/protocol` | 29 | 64 | 39 |
| `anvil` | `crates/data/storage` | 25 | 33 | 4 |

"Above" and "Direct users" come from `cargo metadata`, normal dependencies only. The name script
of section "The method" gave the items that each user names. For each witness, the author took
the union of the names over its normal closure.

- No file of the three crates is in `tools/mcrs_minecraft_keys_generator/src/owners.rs` or is
  written by `tools/mcrs_minecraft_update`.
- `tools/fixtures.json` names `anvil/src/fixtures/vanilla` as the target of four fixture files.
- `xtask/src/checks.rs` names `protocol_game`, `nbt` and `anvil` in its layer lists.
- `docs-site` names a path of `protocol_game` in four files, of `nbt` in three files, of `anvil`
  in two files and of `region_disk` in four files.
- Pull request #707 changes only the manifest of `nbt`. No other open pull request touches the
  three crates or `region_disk`.
- The lint `long-file` allows 2000 lines. The lint `shallow-module` reports a crate that shows
  more than 7 functions, has one list of more than 7, and hides no more functions than it shows.
  It does not count a function of a trait impl.

### `protocol_game`

`clientbound.rs` (1001 lines), `serverbound.rs` (376 lines) and `table.rs` name the other 25
files. `table.rs` holds one packet table for each direction.

- Five files hold a re-export of an item of another crate. `block.rs` holds only
  `BlockStateNumber` of `core`. `text.rs` holds a glob of `text` and an alias of the text type of
  `item`. `item.rs` holds a glob of `item`. `lib.rs` re-exports `Direction`, `GlobalPos`,
  `SwingAnimationKind` and `ColumnPos`. `entity.rs` and `section.rs` re-export five more types.
- `serverbound.rs` names these field files: `difficulty`, `hand`, `lp_vec3`, `player`, `pos` and
  the type `RecipeBookType` of `recipe`. It names no other file.
- Of the field files, only `clientbound.rs` names `advancement`, `byte_angle`, `chat`,
  `command_suggestion`, `game_event`, `minecart`, `player_list`, `teleport_flags` and `trade`.
  `chunk.rs` names `section`.
- `entity.rs` names `wire_lookup` and the type `HumanoidArm` of `player`. `recipe.rs` names one
  type of `entity.rs`. No field file names `clientbound`, `serverbound`, `chunk`, `section` or
  `light_codec`.
- `difficulty.rs` (9 lines) and `minecart.rs` (12 lines) each hold one type with derives only.
  One file holds each type in a field.
- No sibling file names `position_delta`, `entity_data_index` or `light_codec`. The crates
  `client_entity`, `client_world`, `replication` and `replication_codec` read them.
- The three types `QuickCraft*` of `item.rs` have no reader in a `src/` directory.
- `engine_mob` and `engine_physics` name only `Hand`, `SwingAnimationKind` and three types of
  `entity.rs`. `chat_client` names only `CommandSuggestion` and re-exported text items. The
  closure of each names no packet list.
- The closures of `engine_bus`, `engine_column_streams`, `engine_shared`, `inventory_client`,
  `inventory_server_sync`, `replication` and `replication_codec` name `clientbound` and no item
  of `serverbound`. No closure names `serverbound` without `clientbound`.
- Each production reader of `chunk`, `section` and `light_codec` also names `clientbound`.
- The stand-alone tree of `chat_client` holds 137 crates, with `recipe`, `command_tree`,
  `container_click` and `chunk`. The stand-alone tree of `engine_mob` holds 200 crates, with the
  same four.
- The test tree has 37 files, and 19 of them call a function of `tests/it/common` or of
  `tests/it/item/harness.rs`. The harness names `WireLookup`. Five of the 19 files also name a
  packet list, and two more name only a packet list and `common`.
- No packet file builds a type of a field file with a struct literal.
- In the tree of `chat_client`, the only path to `recipe` and to `container_click` goes through
  `protocol_game`. `command_tree` has two other paths.
  The canonical crate `mcrs_minecraft_fixtures` is a dev-dependency of `protocol`, so it can
  take no helper that names `protocol`.
- `crates/profiles.json` has one row with the root crate `protocol_game`.

### `nbt`

`test.rs` left `src/`. The crate has 20 entries.

- Eight files hold the tag tree and its binary form: `nbt_tag`, `nbt`, `encoding`,
  `nbt_read_helper`, `write_adaptor`, `tag_id`, `error` and `budget`. They name two items of the
  other files: the read flag of `binary_read_guard.rs` and the four array names of
  `nbt_array.rs`.
- Nine files hold the serde format: `deserializer`, `serializer`, `depth_serializer`,
  `tag_deserializer`, `tag_serializer`, `nbt_array`, `nbt_flag`, `optional_flag` and
  `nbt_compress`.
- `wire.rs` holds two things. The first is the `Encode` and `Decode` impls of the two tag types
  and `split_wire`, which use only the binary form. The second is `encode_wire`, `decode_wire`,
  `read_wire` and `WireDeserializer`, which use the serde format.
- `nbt_compress.rs` is the only file that uses `flate2`.
- `deserializer.rs` is the only file of the serde format that uses crate-private items of the
  tag tree: four reader methods, one function of `nbt_tag.rs` and three functions of
  `budget.rs`. It calls 11 methods of the binary reader. Three of the four array names are
  crate-private.
- No file of the serde format builds a type of the tag tree with a struct literal.
- The serde impl of the tag type reads a thread-local flag. The two deserializers set the flag.
  `item_hover.rs` of `text` reads a tag inside an `untagged` enum. Serde reads such a value from
  a buffer of its own, and that buffer carries no value of the deserializer. Thus a name that
  the deserializer answers does not reach that read.
- `snbt`, `nbt_path`, `lang` and `creative_report` name only the two tag types and `MAX_DEPTH` in
  `src/`. `snbt` names two serde functions in a test module only. The closure of each of the
  four holds no crate that names an item of the serde format.
- The stand-alone tree of `snbt` holds 25 crates, with `flate2`. The only path to `flate2` goes
  through `nbt`. The stand-alone tree of `creative_report` holds 28 crates, with `flate2`.
- `text` names `from_tag`, `decode_wire`, `encode_wire`, `split_wire`, `nbt_flag` and
  `optional_flag`. `protocol` and `network` hold `text`.
- The manifest of `entity_attribute` names `nbt`. No source file of that crate names it.
- Of the eight test files, `compound_keys`, `equality` and `merge` name no item of the serde
  format.
- The tag tree files hold about 139 functions outside trait impls, and 87 of them are public.

### `anvil`

`fixture.rs` left `src/`, and the feature `bench-helpers` ended. The crate has 24 files and the
directory `src/fixtures/vanilla` with four data files.

| Set | Files |
|---|---|
| The region file | `region`, `record_write`, `record_payload`, `record_compression`, `record_method`, `method_recovery`, `region_layout`, `region_record`, `sector_record`, `placed_record`, `directory_entry`, `held_header`, `synchronous_writes`, `unforced`, `written_batch` |
| The chunk model | `chunk`, `palette`, `record`, `retrogen`, `structures`, `ticks`, `write` |
| The join | `chunk_read`: a chunk and the method recovery of its record |

- `lib.rs` holds the two error types of the crate in 130 lines. One enum holds the errors of
  both sets.
- The region file uses `flate2`, `lz4-java-wrc`, `mcrs_atomic_file` and the file system. No file
  of it names `nbt`: `read_nbt` gives the bytes of a record. The chunk model uses `nbt`, `serde`,
  `codec`, `chunk`, `block_key` and `structure_piece`.
- One edge joins the sets: `RegionFile::read_chunk` calls the chunk parser. It tries each
  compression method until the parser accepts the result. No file of the chunk model names an
  item of the region file.
- Exactly one sibling file, `record_write.rs`, names each of `written_batch`, `region_record`
  and `synchronous_writes`.
- `region_disk` (5 files, in `crates/engine/world`) names both sets. It also holds
  `stored_column.rs` and `column_ticks.rs`: the column and the ticks that the store gives to the
  engine. These two files name four types of the chunk model and no item of the region file.
- `engine_columns`, `engine_block` and `engine_column_streams` name only `StoredColumn`,
  `StoredSection`, `ColumnTicks` and `StoredTick` of `region_disk`. `engine_columns` also names
  four types of the chunk model. Only `engine_cells` and `engine_server` name the disk items of
  `region_disk`.
- The stand-alone trees of `engine_columns` (225 crates), `engine_block` (339) and
  `engine_column_streams` (226) hold `region_disk` and `lz4-java-wrc`, and they do not hold
  `engine_cells`. `anvil` is the only crate that names `lz4-java-wrc`.
- Four crates other than `region_disk` build a stored column type with a struct literal.
- `docs/spec/persistence.md` says that the server neither reads nor writes the entity records
  and the point records of a dimension.
- `tests/it/fixture.rs` (297 lines) builds chunk records and region files, and reads a chunk
  through `read_chunk`. Ten of the 13 test files use it. `compression.rs`, `external_file.rs`
  and `slots.rs` name only region items, but each reads a real chunk through the fixture.

## Determination

Superseded (2027-01-02): the repository no longer holds `SparseVolume`. No production code called
it, and a public item without a production use goes. Git keeps the code for a bot world or a viewer.
The text below is the earlier decision.

The maintainer decided open question 2: `SparseVolume` stays. It is the one writable store of
paletted sections with absent sections. `BoxVolume` is dense, and `Snapshot` is read-only. A bot
world, a viewer and a test host need this store, so it is a library type. It moves to
`volume_paletted`.

The maintainer delegated the design decisions of `protocol_game`, `nbt` and `anvil` to the
author of the second text. The author decided these points.

1. Open question 3: the NBT form of a text component stays in `text`. The serde impl of a text
   component is its JSON form and its NBT form at the same time, and the packets of layer 2
   carry the NBT form. `network` is not the witness of `nbt`. The cut of `nbt` has four other
   witnesses. Pull request #707 waits for step 9, because that step moves public items out of
   `nbt`.
2. Open question 4: no store of entity records or of point records is planned. The persistence
   specification says that the server reads neither. A region file crate with such a store as
   its witness is an invented witness. The witness is on the other side: three engine crates
   build the chunk model without the region file, after the stored column leaves `region_disk`.
3. Open question 7: no first cut that leaves a line of the allow file. One step closes
   `protocol_game`.
4. No crate re-exports an item of another crate. The umbrella `protocol_game` ends, and no crate
   replaces it.
5. The read flag of the tag type stays a thread-local value. The crate of the tag type owns it
   and shows one guard type. The other choice is one crate for the tag tree and both
   deserializers, and that cut runs between a read half and a write half.
6. The three types `QuickCraft*` move to `container_click`. That crate owns the encoding of a
   click, and no `src/` directory of another crate reads the types.
7. The tests of `protocol_game` that call a shared helper stay in one test tree, in
   `protocol_clientbound`. The item component tests are in that set. They follow `WireLookup`
   when the RFD of `item` moves it.
8. `region_file` is accepted with exactly 15 entries. Determination 9 of RFD 14 asks for the
   three placements on the crate of today, with or without a cut. No second cut of the region
   file has a witness. A sixteenth file reopens this RFD.
9. Pull request #707 publishes `nbt_serde` together with `nbt`, because `text` depends on it.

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
| `protocol_game` | 29 | `protocol_field`, `protocol_clientbound`, `protocol_serverbound`; `protocol_game` ends | 11, 13, 4 |
| `nbt` | 20 | `nbt` (the tag tree), `nbt_serde` | 11, 11 |
| `anvil` | 25 | `anvil` (the chunk model and the stored column), `region_file` | 11, 15 |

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

**Superseded**: `sparse.rs` and `SparseVolume` are deleted, because nothing in production used them.
The row `sparse` in the table of the sets and the text about `sparse.rs` describe the earlier code.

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

### `protocol_game`: three crates

The first text made one crate for the packets and one crate for 25 field files. That design
does not close the line. The second text cuts the packets by direction. A packet list is the
only reason that a field file has for most of its readers, and no packet list names the other
one.

| Crate | Layer and directory | Files | Entries |
|---|---|---|---|
| `protocol_field` | 4, `crates/data/protocol` | `entity`, `entity_data_index`, `wire_lookup`, `hand`, `lp_vec3`, `byte_angle`, `position_delta`, `player`, `command_suggestion`, `recipe_book_type`, `lib.rs` | 11 |
| `protocol_clientbound` | 4, `crates/data/protocol` | `clientbound`, `table`, `chunk`, `section`, `light_codec`, `recipe`, `advancement`, `trade`, `chat`, `player_list`, `game_event`, `teleport_flags`, `lib.rs` | 13 |
| `protocol_serverbound` | 4, `crates/data/protocol` | `serverbound`, `pos`, `table`, `lib.rs` | 4 |

Each packet crate depends on `protocol_field`. No edge joins the two packet crates. The crate
`protocol_game` ends. Each crate uses `std`, because the codec traits of `wire` write to
`std::io::Write`.

The rule of placement is the rule of the readers.

- A field file that only one direction names lives in the crate of that direction.
- A field file that both directions name lives in `protocol_field`: `hand`, `lp_vec3`, `player`.
- A field file that a crate without a packet list reads lives in `protocol_field`: `entity` and
  `command_suggestion`. `wire_lookup` follows `entity`, its one reader.
- `RecipeBookType` leaves `recipe.rs` for `recipe_book_type.rs`, because `serverbound.rs` names
  it and names no other item of `recipe.rs`.
- Each half of `table.rs` goes to the crate of its direction.
- The chunk codec (`chunk`, `section`, `light_codec`) stays with `clientbound`. Each of its
  readers also reads the packets, so a crate for it has no witness.

Three files break the rule of the readers: `byte_angle`, `position_delta` and
`entity_data_index`. Each production reader of them also names `clientbound`. They live in
`protocol_field` by a second rule: the files of one concept stay in one crate, and that crate is
the lowest one that a reader of the concept needs. `byte_angle` and `position_delta` are the
motion encodings beside `lp_vec3`. `entity_data_index` holds the indexes of the metadata of
`entity.rs`, and no crate below `protocol_field` holds them. With the rule of the readers alone,
`protocol_clientbound` has 16 entries. Thus the second rule carries the count, and open question
8 asks the maintainer for it.

Placement, before the cut:

| Item | Today | After | Reason |
|---|---|---|---|
| `BlockStateNumber` | `block.rs`, a re-export | each user names `core` | no foreign re-export |
| the glob of `text` and the alias `Text` | `text.rs` | each user names `text` and `item` | no foreign re-export |
| the glob of `item` | `item.rs` | each user names `item` | no foreign re-export |
| `Direction`, `GlobalPos`, `SwingAnimationKind`, `ColumnPos` | `lib.rs` | each user names the owner crate | no foreign re-export |
| five types | `entity.rs`, `section.rs` | each user names the owner crate | no foreign re-export |
| `Difficulty` | `difficulty.rs` | `serverbound.rs` | determination 21 of RFD 14 |
| `MinecartStep` | `minecart.rs` | `clientbound.rs` | determination 21 of RFD 14 |
| `QuickCraftKind`, `QuickCraftStage`, `QuickCraftButton` | `item.rs` | `container_click` | determination 6 of the second text |

The files `block.rs`, `text.rs`, `item.rs`, `difficulty.rs` and `minecart.rs` end. The crate has
24 entries after the placement.

**Superseded in part.** `BlockStateNumber` is in `mcrs_minecraft_wire`, behind the feature
`voxel`. Each user names `wire`, not `core`. [RFD 23](0023-core-numeric-voxel-interfaces.md)
gives the reason.

| Pair | Witness | State |
|---|---|---|
| `protocol_field`, `protocol_clientbound` | `engine_mob`, `engine_physics` and `chat_client` build the fields without the packets | names measured before the cut; tree predicted |
| `protocol_field`, `protocol_serverbound` | the same three crates | names measured before the cut; tree predicted |
| `protocol_clientbound`, `protocol_serverbound` | `engine_column_streams`, `inventory_client`, `replication` and `engine_bus` build the clientbound packets without the serverbound packets | names measured before the cut; tree predicted |

The check after the cut is the stand-alone tree of each witness. The tree of `chat_client` holds
no packet crate, no `recipe` and no `container_click`. The tree of `engine_column_streams` holds
no `protocol_serverbound` and no `container_click`.

The row of `crates/profiles.json` with the root crate `protocol_game` becomes three rows, one
for each new crate, with the same refused costs.

The tests follow determination 7. The 19 files that call a helper cannot be cut by crate:
`mcrs_minecraft_fixtures` cannot take a helper that names `protocol`, a fixtures crate above
`protocol_field` makes a dev-dependency cycle for that crate, and a crate for four functions is
a crate for one helper.

| Test files | Crate | Reason |
|---|---|---|
| `entity/lp_vec3.rs` | `protocol_field` | it reads one field type and no helper |
| the serverbound half of `codec/packet_tables.rs` | `protocol_serverbound` | it reads one table and no helper |
| each other file, with `common`, the harness, the fixture files and the bench `frame` | `protocol_clientbound` | the one crate whose test tree can read each item |

`protocol_clientbound` gets a dev-dependency on `protocol_serverbound`. No cycle results, because
no packet crate depends on the other. `protocol_field` and `protocol_serverbound` get no
dev-dependency on another protocol crate. `world/column_pos_wire.rs` moves to the crate that
holds the codec impl of `ColumnPos`.

The estimate for `shallow-module`: the files of `protocol_field` hold 14 functions outside trait
impls, and 8 are public. The files of `protocol_clientbound` hold 36, and 21 are public. The
lint counts no codec impl. The author did not run the lint on the new crates.

### `nbt`: two crates

The cause of the count is that the crate holds two things: the tag tree with its binary form,
and the serde format. The first text found no witness. `snbt` names two serde functions, but
only in a test module, and a name script that reads that module as production code hides the
witness. Four crates build the tag tree without the serde format.

| Crate | Layer and directory | Files | Entries |
|---|---|---|---|
| `nbt` | 2, `crates/wire` | `nbt_tag`, `nbt`, `encoding`, `nbt_read_helper`, `write_adaptor`, `tag_id`, `error`, `budget`, `binary_read_guard`, `wire`, `lib.rs` | 11 |
| `nbt_serde` | 2, `crates/wire` | `deserializer`, `serializer`, `depth_serializer`, `tag_deserializer`, `tag_serializer`, `nbt_array`, `nbt_flag`, `optional_flag`, `wire`, `nbt_compress`, `lib.rs` | 11 |

`nbt_serde` depends on `nbt`. `nbt` keeps the serde impls of its own types, because only the
crate of a type can hold them. Each crate uses `std`: the binary form reads `std::io::Read` and
`Seek`.

| Pair | Witness | State |
|---|---|---|
| `nbt`, `nbt_serde` | `snbt`, `nbt_path`, `lang` and `creative_report` build the tag tree without the serde format | names measured before the cut; tree predicted |

`nbt_serde` also passes the own-dependency test: `nbt` loses `flate2`. After the cut, the
stand-alone tree of `snbt` holds no `nbt_serde` and no `flate2`. In the trees of `snbt` and
`creative_report` of today, the only path to `flate2` goes through `nbt`.

The gzip functions go to `nbt_serde`. Two of the four functions call the serde format, and each
of their seven readers builds the serde format today. The first text refused a crate for these
functions. This text makes no such crate.

`wire.rs` becomes two files. The codec impls of the two tag types and `split_wire` stay in
`nbt`. `encode_wire`, `decode_wire`, `read_wire` and `WireDeserializer` go to `nbt_serde`.

The boundary changes these items of `nbt`.

| Item | Change | Reason |
|---|---|---|
| The four array names of `nbt_array.rs` | move to `nbt_tag.rs`; the three crate-private names become public | the serde impl of the tag type and the two deserializers name them |
| `BinaryReadGuard` | superseded by RFD 91: the guard and `reading_binary` are deleted | a tag read keeps the width of the format, so no deserializer holds a guard |
| `read_root_kind`, `read_entry_kind`, `read_string_length` of the reader | become public | the stream deserializer reads a tag kind and a length |
| `read_list_header` of `nbt_tag.rs` | becomes public | the stream deserializer reads the header of a list |
| `read_array_length` of the reader | becomes public and takes the element kind | `value_charge` then stays private |
| The probe for a wrapped list element in `deserializer.rs` | moves to `nbt_tag.rs` as a function of the binary form, and is public | the saved point and the rewind of the budget then stay private |
| `deserialize_root` | stays crate-private | only the codec impls of `nbt` call it |
| `rest_after` of `wire.rs` | becomes public beside `split_wire` in step 9 | the codec impls of `nbt` and `read_wire` of `nbt_serde` read it, and `nbt` is the lowest crate that sees both |

No other item becomes public. A need for one more public item stops step 8.

The read flag stays, by determination 5 of the second text. The tag type reads a number from
JSON with the narrow kind, and from NBT with the exact kind. Serde gives a buffered field no
value of the deserializer, so the tag type cannot learn the format from its argument. The flag is
a thread-local counter, and one named guard type sets it.

The estimate for `shallow-module`: the files of `nbt` hold about 145 functions outside trait
impls after step 8, and about 92 are public. The lint reports the crate when the code outside
it calls 73 or more of them. The crate of today is not reported. The cut adds the calls of the
stream deserializer (11 reader methods) and of the two serializers to the count. The author did
not run the lint. Step 9 runs it, and a finding stops the step.

The tests: `compound_keys.rs`, `equality.rs` and `merge.rs` stay in `nbt`. The other five files
read the serde format and move to `nbt_serde`. `nbt` gets no dev-dependency on `nbt_serde`. The
test module of `snbt` gets a dev-dependency on `nbt_serde`.

The manifest of `entity_attribute` loses the line `nbt`, which no source file uses.

### `anvil`: two crates, after a move in `region_disk`

The two sets are two abstractions: a region file is a container of compressed records, and the
chunk model is the meaning of one record. The first text found no witness, because each user of
the chunk model is above `region_disk`. The cause is in `region_disk`. That crate holds the
stored column, which is data of layer 4, beside the disk code. Three engine crates take
`region_disk` only for the stored column, and they pay for the region file.

| Crate | Layer and directory | Files | Entries |
|---|---|---|---|
| `anvil` | 4, `crates/data/storage` | `chunk`, `palette`, `record`, `retrogen`, `structures`, `ticks`, `write`, `chunk_error`, `stored_column`, `column_ticks`, `lib.rs` | 11 |
| `region_file` | 4, `crates/data/storage` | `region`, `record_write`, `record_payload`, `record_compression`, `record_method`, `method_recovery`, `region_layout`, `sector_record`, `placed_record`, `directory_entry`, `held_header`, `unforced`, `record_read`, `region_error`, `lib.rs` | 15 |

No edge joins the two crates. `region_disk` depends on both. Each crate uses `std`: `region_file`
for the file system, and `anvil` for the reader of `nbt`.

- **The stored column.** `stored_column.rs` and `column_ticks.rs` move from `region_disk` to
  `anvil`. Each dependency of the two files is a crate of layer 4: `chunk`, `heightmap`,
  `scheduled_tick`, `block_entity`, `block_key` and `nbt`. `anvil` gets three of them as new
  dependencies, and `block_entity` brings `item` into its tree. Each user of `anvil` holds these
  crates today.
- **No third crate.** A crate of its own for the stored column has no witness: no crate builds
  the chunk model without the stored column.
- **The constructors.** Each of the four stored column types gets a constructor, because four
  other crates build them with a struct literal.
- **The parser.** `RegionFile` reads a record through a parser that the caller passes as
  `impl Fn`. The method recovery stays in the region file and calls that parser. `ChunkRead`
  becomes the generic result `RecordRead` of `region_file`: the parsed value and the method
  recovery. The parser gets the bytes of one record after decompression. `region_disk` passes
  the chunk parser. `read_nbt` stays as it is, and `region_file` has no dependency on `nbt`.
- **The errors.** The error types leave `lib.rs` as three types. `region_error.rs` holds
  `RegionError`, which is the path of the file and a `RegionErrorKind`. `RegionErrorKind` holds
  the errors of the container, with one variant for the error of the parser. `chunk_error.rs`
  holds `ChunkError`, the errors of the chunk model. The path belongs to the file, not to each
  variant. `WrongPosition` and `Nbt` are errors of the chunk model, because `region_file` holds
  no `nbt`.
- **Placement.** `WrittenBatch`, `RegionRecord` and `SynchronousWrites` move into
  `record_write.rs`, their one namer (determination 9 of RFD 14). The directory
  `src/fixtures/vanilla` moves to `tests/fixtures/vanilla`, and `tools/fixtures.json` gets the
  new path. The re-export of `ChunkStatus` ends in `anvil` and in `region_disk`. The re-exports
  of `RecordCompression` and `SynchronousWrites` end in `region_disk`.

`region_file` has exactly 15 entries, and the three placements carry that count. Determination
8 of the second text accepts it.

| Pair | Witness | State |
|---|---|---|
| `anvil`, `region_file` | `engine_columns`, `engine_block` and `engine_column_streams` build the chunk model and the stored column without the region file | predicted: each names only stored column types of `region_disk` today |

`region_file` also has dependencies of its own: `lz4-java-wrc` and `mcrs_atomic_file`. After the
cut, the stand-alone trees of the three witnesses hold no `region_disk`, no `region_file` and no
`lz4-java-wrc`. `vanilla_worldgen` is no witness, because its tree holds `engine_cells`.

The tests: each of the 13 test files and the bench `decode_region` stays in `anvil`. Each file
that names a region item reads a real chunk through the fixture, so each reads both crates.
`anvil` gets a dev-dependency on `region_file`. `region_file` gets no dev-dependency on `anvil`,
so no cycle results. The fixture passes the chunk parser to the region file, as `region_disk`
does.

The estimate for `shallow-module`: the files of `region_file` hold 57 functions outside trait
impls, and `region_disk` calls about 10 of them. The files of the chunk model hold 42, and 17
are public.

### The profiles

The request for this RFD names two users that the table of RFD 26 does not hold: the save editor
and the example `status_ping`. This RFD uses neither as a witness. It proposes two rows for the
decision of the maintainer.

| Profile | It builds | It refuses |
|---|---|---|
| Save editor | `save`, `anvil`, `region_file`, `world_preset` | Bevy, `tokio`, `network`, each protocol packet crate, the declaration list `game_registries` |
| Status ping | layers 1 to 3 | Bevy, each crate of layer 4 and higher |

The row "Save editor" keeps the cut of `world_preset` true after it merges. The row "Status
ping" keeps a boundary of today true. Neither row changes a result of this RFD.

### The directories after

| Directory | Today | After |
|---|---|---|
| `crates/data/world` | 15 | 12: five crates leave, `environment_attribute` and `world_preset` come |
| `crates/data/storage` | new | 8: `chunk`, `volume`, `heightmap`, `anvil`, `save`, `volume_paletted`, `scheduled_tick`, `region_file` |
| `crates/data/registry` | 13 | 14: `registry_fixtures` |
| `crates/data/item` | 13 | 14: `item_registries` |
| `crates/data/variant` | 13 | 14: `variant_file` |
| `crates/data/protocol` | 2 | 4: `command_tree` and the three protocol crates; `protocol_game` leaves |
| `crates/wire` | 13 | 14: `nbt_serde` |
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
Steps 1 to 7 and step 9 of the first text are done. Step 9 was the placement of `fixture.rs` of
`anvil`. The steps of the second text follow. They replace steps 8 and 10 of the first text. The
order is the count "Above" of the second measurement: `nbt`, then `protocol_game`, then `anvil`.

Each step also updates `docs/crates.md`, the lists of `xtask/src/checks.rs` that name a changed
crate, and the `sources` of `docs-site` that name a moved file. Each step runs `deslop-please`
on each new crate. A finding `shallow-module` or `module-cycle` stops the step, and the
implementer reports it to the author of this RFD.

8. **`nbt`, the boundary inside the crate.** One crate: `nbt`. No manifest of a user changes.
   Apply the table of items of section "`nbt`: two crates": move the four array names to
   `nbt_tag.rs`, move the probe for a wrapped list element to `nbt_tag.rs`, change
   `read_array_length`, and make the listed items public. Split `wire.rs` into the binary half
   and the serde half; the second file gets the name `wire_serde.rs` until step 9. Entries:
   20 to 21. Check: no file of the tag tree names a file of the serde format; `budget.rs` shows
   no new item. Conflict: #707 (the manifest of `nbt`), step 9.
9. **`nbt`, the cut.** A hub step; it runs alone. Make `nbt_serde` in `crates/wire` from the ten
   files of the serde format, and name `wire_serde.rs` there `wire.rs`. Move `flate2` to its
   manifest. Move five test files. Add `nbt_serde` to each of about 30 manifests whose crate
   names an item of the serde format, and remove `nbt` from a manifest whose crate then names no
   tag item. Remove `nbt` from the manifest of `entity_attribute`. Entries: 21 to 11 and 11.
   Check: the stand-alone trees of `snbt`, `nbt_path`, `lang` and `creative_report` hold no
   `mcrs_minecraft_nbt_serde` and no `flate2`. Update three files of `docs-site`. Remove the
   allow line. Conflict: #707; each later step, through the manifests of `protocol_game`, `anvil`
   and `region_disk`.
10. **`protocol_game`, the re-exports and the placement.** A hub step; it runs alone. Apply the
    placement table of section "`protocol_game`: three crates". `container_click` takes the three
    `QuickCraft*` types. About 30 user crates change their imports, and some manifests get
    `text`, `item`, `core` or `mcrs_voxel`. Entries: 29 to 24. No crate is made. Check: a search
    for `pub use mcrs_` in the `src/` of `protocol_game` gives no line. The allow line stays.
    Conflict: step 11.
11. **`protocol_game`, the cut.** A hub step; it runs alone. Make `protocol_field`,
    `protocol_clientbound` and `protocol_serverbound` in `crates/data/protocol`. Move
    `RecipeBookType` to its file, and split `table.rs`. Move the tests by the test table, and the
    helpers with them. Remove `protocol_game`. Update the 39 manifests, the row of
    `crates/profiles.json` and the four files of `docs-site`, of which one is `status.yml`.
    Entries: 24 to 11, 13 and 4. Check the three pairs; print the stand-alone trees of
    `chat_client`, `engine_mob` and `engine_column_streams`. Remove the allow line. Conflict:
    step 10.
12. **`anvil`, placement.** Crates: `anvil`, `region_disk` and the users of the three
    re-exports (`engine_columns`, `engine_server`, `engine_cells`, `vanilla_worldgen`, the example
    `worldgen_preview`, the tests of `server`). Move the three types into `record_write.rs`.
    Move the error types to `region_error.rs` (`RegionError` and `RegionErrorKind`) and
    `chunk_error.rs` (`ChunkError`), as three types. The path belongs to the file, not to each
    variant, and `WrongPosition` and `Nbt` go to `ChunkError` because `region_file` holds no
    `nbt`. Move `src/fixtures/vanilla` to `tests/fixtures/vanilla` and change the four paths of
    `tools/fixtures.json`. End the three re-exports. Entries: 25 to 23. The allow line stays.
    Conflict: steps 13 and 14.
13. **The stored column.** Crates: `anvil`, `region_disk`, `engine_columns`, `engine_block`,
    `engine_column_streams`, `engine_cells`, `vanilla_worldgen`. Move `stored_column.rs` and
    `column_ticks.rs` to `anvil`. Add the constructors and replace each struct literal outside
    `anvil`. Remove `region_disk` from the manifest of each crate that then names no item of it.
    Entries of `anvil`: 23 to 25; of `region_disk`: 5 to 3. Check: the stand-alone trees of
    `engine_columns`, `engine_block` and `engine_column_streams` hold no
    `mcrs_minecraft_region_disk`. They still hold `lz4-java-wrc`, through `anvil`. Update four
    files of `docs-site`. Conflict: steps 12 and 14.
14. **`anvil`, the cut.** Crates: `anvil`, `region_file` (new, in `crates/data/storage`),
    `region_disk`, `engine_server`, the example `worldgen_preview`. Change `RegionFile` to take
    the parser, and make `RecordRead`. Move the 14 files of the region file. Change the fixture
    of the tests to pass the chunk parser; no test file moves. Entries: 25 to 11 and 15. Check: the
    stand-alone trees of the three witnesses hold no `mcrs_minecraft_region_file` and no
    `lz4-java-wrc`; the tree of `region_file` holds no `mcrs_minecraft_anvil` and no
    `mcrs_minecraft_nbt`. Update two files of
    `docs-site`. Remove the allow line. Conflict: steps 12 and 13.

Steps 8 to 14 run in sequence. Step 12 changes no file of step 8, so the two can run at the same
time. No other two steps run together.

## Options not chosen

- **A crate for the gzip functions of `nbt`.** One file of four functions. Step 2 of RFD 26
  rejects it. The functions go to `nbt_serde` with the format that two of them call.
- **The tag tree of `nbt` with `bedrock_protocol_game` as the witness.** A library that no crate
  uses spares no build.
- **"No cut of `nbt` has a witness."** The first text said this. `snbt` names the serde format
  only in a test module. The second text reverses the result.
- **A name that the deserializer answers, in place of the read flag of `nbt`.** The first text
  proposed it. Serde reads a value of an `untagged` enum from its own buffer, and the name does
  not reach that read. A long of NBT then can become an int.
- **The stream deserializer of `nbt` in the lower crate.** It keeps the reader methods private.
  But `serializer.rs` writes through the tag serializer, and the two deserializers share the
  array access. The cut then runs between a read half and a write half, which is no boundary.
- **The NBT form of a text component above `text`.** It needs a second model of a text
  component, and `protocol` reads the NBT form in layer 2.
- **A crate `region_file` with a store of entity records as the witness.** No such store is
  planned. It is an invented witness.
- **A crate `stored_column`.** No crate builds the chunk model without the stored column, so the
  pair has no witness.
- **`protocol_game` as packets above one crate of 25 field files.** The first text chose it. It
  leaves a crate above the limit.
- **A crate for the chunk codec of `protocol_game`.** Each reader of the codec reads the
  clientbound packets.
- **An umbrella `protocol_game` that re-exports the three crates.** A crate does not re-export
  an item of another crate, and a user of the umbrella pays for both directions.
- **A fixtures crate for the four functions of `tests/it/common`.** It is a crate for one
  helper.
- **The harness of the item tests in `registry_fixtures`.** The harness names `WireLookup`, so
  `registry_fixtures` then depends on `protocol_field`, and 29 crates get that crate in their
  test trees.
- **The region tests of `anvil` in `region_file` with a parser of their own.** Each of them
  reads a real chunk today. A new parser changes what the tests prove.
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
2. `volume`: does `SparseVolume` stay? Decided: it stays. Superseded: it is removed (section
   "Determination").
3. `nbt`: does the NBT form of a text component leave `text`? Does #707 wait? Decided by the
   author, determination 1 of the second text: it stays, and #707 waits for step 9.
4. `anvil`: is a store of entity records or of point records planned? Decided by the author,
   determination 2 of the second text: no. The witness is on the side of the chunk model.
5. The profile rows "Save editor" and "Status ping": accepted or refused?
6. `environment`: `world_clock_plugin.rs` adds a system below layer 5. Which engine crate takes
   it? Decided: `engine_registries`. This crate adds the plugin today. `WorldClockSystems` moves
   with the plugin. A user imports them from `engine_registries`, and `environment` keeps no
   re-export.
7. `protocol_field` stays above the limit after step 8. Is a first cut that does not close the
   line accepted? Decided by the author, determination 3 of the second text: no. Steps 10 and 11
   close the crate.
8. `protocol_field`: do `byte_angle`, `position_delta` and `entity_data_index` live with their
   concept in `protocol_field` (proposed), or with their readers in `protocol_clientbound`? The
   second choice gives that crate 16 entries, and then the chunk codec needs a design of its
   own. No crate below `protocol_field` holds the indexes of `entity_data_index`.

Open questions 5 and 8 wait for the maintainer. Question 8 blocks step 11 only.

## What would reopen this

- A stand-alone tree after a step holds a crate that the pair table says it does not hold.
- A glob import that the script did not read gives a witness a use of the other part.
- A new user of a clock type alone, or of a region file alone.
- A finding `shallow-module` on `nbt` after step 9. The estimate of this RFD is not a
  measurement.
- A crate that takes `region_disk` for a disk item and that `engine_columns`, `engine_block` or
  `engine_column_streams` depends on. Then the pair of `anvil` and `region_file` has no witness.
- A serverbound packet that names an item of a clientbound file.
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

2026-12-10: second text, for `protocol_game`, `nbt` and `anvil`. The author measured the facts at
commit `3c895b1f8`. The maintainer delegated the design decisions, and the author answered open
questions 3, 4 and 7. Steps 8 to 14 replace steps 8 and 10 of the first text. The first text said
that `nbt` and `anvil` have no cut with a witness. The second text reverses both results:
`snbt`, `nbt_path`, `lang` and `creative_report` are the witnesses of `nbt`, and three engine
crates are the witnesses of `anvil` after the stored column leaves `region_disk`. Open question
8 is new, and determinations 5 to 9 of the second text record the other decisions.
