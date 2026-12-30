# RFD 18: Registry identities apart from registry value types

- Authors: andreypfau
- State: committed
- Labels: registries, crate, keys

This RFD applies the design of RFD 16 to each data registry of the workspace. The key generator
writes an empty identity type for each data registry. A value type implements `RegistryValue` and
never `Registered`. The generated key files move to key crates, as RFD 14, determination 10, asks.
Read this RFD before you add a data registry, change the owner table of the key generator, or
split a crate that owns a registry value.

The maintainer has made one determination on this RFD: the name table of a static registry
with no ordinal reader. Section "Determination" gives it, and lists the
determinations of RFD 14 and RFD 16 that bind this RFD. The owner delegated the seven open
questions to the coordinator. Section "Settled questions" gives each answer. The text marks
each other detail as "proposed". The author read the facts on the branch `deslop` at commit
`ac73fb02f`. No build and no test ran for the proposal. The pull request of determination 1 ran
the checks of the workspace.

## Problem

**The identity of a data registry is its value type.**

`Registered` is the trait of a registry identity. It gives the type parameter of `Id`, `TagId`,
`ResourceKey`, `ResourceKeyBuf` and `RegistryKey`. For 52 data registries, the generator writes
`impl Registered` for a type that the owner crate defines by hand. In most cases that type is the
loaded value. An example is `impl Registered for crate::damage_type::DamageType` in
`registry_keys.rs` of `mcrs_minecraft_entity`.

This has three results.

1. **A crate that holds only an id pays for the value.** `mcrs_minecraft_item` names
   `M::Id<WolfVariant>` and `M::Set<DamageType>`. So it depends on `mcrs_minecraft_entity`, and
   each crate above `item` builds the entity type data, the spawn data and the villager data.
2. **The key files live beside the value.** A crate with one large value type collects the key
   files of the small registries of its domain. `mcrs_minecraft_entity` holds 23 generated files
   in 38 entries. `mcrs_minecraft_item` holds 18 in 37.
3. **A person writes an identity by hand when the value sits too high.** Nine of the 52 types are
   empty. A person wrote each one in a crate below the real value type. RFD 16 removed six such
   types from the loot crate. The same defect is in `biome`, `dimension`, `entity`, `item` and
   `game_registries`.

The layer rule of `AGENTS.md` says: "A user takes any prefix and pays for nothing above it." An
id is the prefix. The value is above it.

The model already separates the two. `RegistryValue` has the associated type `Registry`, and
`Registry<V: RegistryValue>` returns `Id<V::Registry>`. A blanket impl makes each identity its
own value, and that impl is the only reason why the two are one type.

## What is known

Each fact comes from the source text or from the command in the table. The commands ran at commit
`ac73fb02f` with `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` set to empty, because a new worktree has
no lint driver.

| Fact | Value | How it is known |
|-|-|-|
| rows of the owner table | 136: 76 `Enum`, 2 `NoStdEnum`, 52 `Defined`, 6 `Marker` | `tools/mcrs_minecraft_update/src/owners.rs` |
| `impl Registered` in generated `registry_keys.rs` files | 136 | `grep -rn -A1 'impl.*Registered' --include=registry_keys.rs crates`; one impl is on two lines |
| crates that own a `Defined` row | 16 | `owners.rs` |
| `Defined` types that are empty and have no value | 9 | the definition of each type |
| `Defined` types whose loaded value is a second type | 11 | the 13 explicit `impl RegistryValue` and one macro |
| `Defined` types that are also the loaded value | 32 | the rest |
| explicit `impl RegistryValue` outside tests | 13, and one macro for 7 variant files | `grep -rn 'RegistryValue for' crates` |
| hand-written `impl Registered` outside tests | 1, on a `static_registry!` enum | `mcrs_game_rule.rs` of `mcrs_minecraft_game_rule` |
| generated key files and tag files, without `registry_keys.rs` | 151 in 33 crates | `ls` of each owner crate |
| of these, files with no reader outside generated code | 44 | `grep` for the module name of each file in each Rust file |
| crates above `mcrs_minecraft_entity` | 91 | `cargo tree -i mcrs_minecraft_entity -e normal --prefix none` |
| crates above `mcrs_minecraft_item` | 88 | the same command |
| crates above `mcrs_minecraft_registry_catalog` | 47 | the same command |
| workspace crates in the tree of the catalog | 48 | `cargo tree --workspace -e normal --prefix depth` |
| workspace crates in the tree of `mcrs_minecraft_item_key` | 13 | the same command |
| workspace crates in the tree of `mcrs_minecraft_static_registry` | 4 | the same command |

More facts from the source text:

- `Registered` and `RegistryValue` are in `registry_key.rs` of `mcrs_minecraft_resource`. The
  blanket impl is `impl<T: Registered> RegistryValue for T`.
- `DataRegistryValue` of `mcrs_minecraft_registries` needs `RegistryValue` and `Resolve`. It does
  not need `Registered`. `Registries::registry` needs only `V: RegistryValue`.
- A key crate names `mcrs_minecraft_registries` only for the path of the macro
  `static_registry!`. The macro is defined in `mcrs_minecraft_static_registry`, and `registries`
  exports it again.
- The catalog reads only `ENTRIES` of a key enum and the constants of `registry_keys.rs`. Its
  manifest names 22 owner crates for these items.
- Seven crates write their own `STATIC_REGISTRIES` list: `anvil`, `game_registries` and five
  `worldgen_*` crates. `mcrs_minecraft_worldgen_builtin` reads six of the lists. The catalog is
  not above these crates and does not read them.
- The identities of `villager_trade`, `trade_set` and `enchantment_provider` in
  `mcrs_minecraft_game_registries` have no reader outside generated files.
- Two owner crates write an impl on a generated enum. `mcrs_minecraft_item_component` has an
  inherent impl on the enum of `data_component_type`. `mcrs_minecraft_entity_attribute`
  implements its own trait `Tolerant` for `Attribute`.
- The one value type of `mcrs_minecraft_potion` has no reader outside its crate.

**The use scan.** A script read each `src/` tree and each path that starts with a workspace crate
name. It dropped test modules, `tests/` and `harness/`. It marked a use as "key only" when the
path names a generated key module, or names a `Defined` type only as the parameter of an id type.
It took its edges from `cargo tree --workspace -e normal --prefix depth`, rewrote them by the
proposal of this RFD and computed each tree again. With no rewrite, its counts are equal to
those of `cargo tree -i` for seven crates. Each number that this RFD calls "predicted" comes from
this scan. The scan reads the macro `registry_key_component!` of `item` by a special rule, and it
sees no other macro. It does not see a call of a method on a key enum.

| Prediction of the scan | Today | After |
|-|-|-|
| crates above `mcrs_minecraft_entity` | 91 | 70 |
| crates above `mcrs_minecraft_biome` | 98 | 74 |
| crates above `mcrs_minecraft_dimension` | 91 | 62 |
| crates above `mcrs_minecraft_block_transformer` | 89 | 47 |
| crates above `mcrs_minecraft_decorated_pot_pattern` | 89 | 47 |
| owner crates in the manifest of the catalog that are not key crates | 18 | 2: `item_component`, `potion` |

For each reader that section "The key crates" names as a witness, `grep` showed each use of the
owner crate. Each use is a key module or the parameter of an id type. The one reader without
this check is `item` for `decorated_pot_pattern`, which names the type in a macro.

## Determination

These determinations of other RFDs bind this RFD. The answers of section "Settled questions"
follow from them.

- RFD 14, determination 8: the meaning test reads the full normal dependency tree.
- RFD 14, determination 10: generated key files live in `<domain>_key` crates, and
  `mcrs_minecraft_registry_catalog` is the reader of each key crate.
- RFD 14, determination 11: the generator writes no file and no item without a reader.
- RFD 14, determination 13: a cut has a meaning when a production crate takes the lower part
  without the upper part.
- RFD 14, determinations 14 and 15: each pair of parts needs a witness, and one side is enough.
- RFD 14, determination 16: an own dependency of the upper part counts only when a crate takes
  the lower part alone.
- RFD 16, determination 2: the key generator writes the empty registry identities into
  `registry_keys.rs`.

The maintainer has made one determination on this RFD.

1. **A static registry with no ordinal reader has no key enum.** An ordinal reader is production
   code that needs the protocol id of an entry at compile time: it encodes the enum, matches on
   it, or indexes a dense table by it. The identity of a registry with no such reader is an empty
   enum in `registry_keys.rs`. The catalog lists the registry as `Names::Reported`. The load reads
   its names from `assets/mcrs/reports/registries.json`, in the order of the protocol ids. The
   owner row has the value type `Reported`. The generator writes a `ResourceKey` constant only
   for a name prefix that has a reader, and the table `NAMED_ENTRIES` of the generator lists
   these prefixes. `minecraft:sound_event` is the first such registry, and the only one today.

The reasons for determination 1:

- **The entry list is data.** The list of `minecraft:sound_event` has more than 2000 names. It
  comes from the game report. `AGENTS.md` says that data which ships as JSON is read from the
  asset. As a key enum, the list was one source file above the length limit of the lint, and the
  owner allows no exception to the lint.
- **No ordinal reader exists.** The built-in biome data names only music and ambient sound
  events, and it writes each one as text. Each other production site holds `Id<SoundEvent>`, and the load makes that id
  from a name. No packet encodes the enum.
- **One source stays.** The registry has no enum, so no discriminant can disagree with the
  report. The load refuses a report with a protocol id that is outside the entry count or used
  twice.
- **The wire does not change.** The names keep the order of the protocol ids. The registry
  keeps its place in the catalog. Thus each network id is equal to the id before the change.

The cost of determination 1: the load reads and parses a second report file, and the client
binary holds that report (about 550 KB).

Determination 1 does not apply to `minecraft:item` or `minecraft:block`. Production code matches
on these enums and encodes them, so each one has ordinal readers. The file `item_keys.rs` has
1689 lines today. It meets the length limit after about 310 more entries. That case needs its
own decision.

Each other detail of this RFD is proposed.

## Proposal

### The model

Proposed:

1. **An identity is a generated type.** It is the key enum of a static registry, or an empty enum
   that the generator writes for a data registry. Only an identity implements `Registered`.
2. **A value type implements `RegistryValue`.** Its crate writes
   `impl RegistryValue for <Value> { type Registry = <identity>; }`. A value type never implements
   `Registered`.
3. **The blanket impl goes.** After items 1 and 2, the blanket impl is a second way to get a
   registry value: it makes each identity a value. An identity has no instance, so that value
   cannot exist. The last pull request of the migration deletes the impl.
4. **The owner table has no `Defined` rows.** A row is `Enum`, `NoStdEnum` or `Marker`. The last
   pull request deletes the variant `Defined`.
5. **The identity takes the name that the id sites use today.** The one exception is a name that
   the clean-room rule forbids (section "Settled questions", question 4). The value type keeps its
   name.
   Thus an id site changes only its import path, and a value site does not change. Two crates can
   then have a type of one name. The workspace has this case today: the identity of
   `worldgen/structure` in `entity` and its value in `worldgen_structure`.
6. **A registry with no reader of its identity gets no identity.** The rows of `villager_trade`,
   `trade_set` and `enchantment_provider` leave the owner table. Their two hand-written files go.
   Today the generator sends a registry with no owner to `mcrs_minecraft_keys` and writes its
   constants there. So the generator also changes: it writes no file for a data registry with no
   owner row.

The three classes of the 52 types change in different ways.

| Class | Count | Change |
|-|-|-|
| The type is also the loaded value | 32 | The row becomes `Marker`. The value crate adds the explicit `impl RegistryValue`. |
| The type has fields, and a second type is the loaded value | 11 | The row becomes `Marker`. The type stays as a plain struct. The explicit impl of the second type changes its path. |
| The type is empty | 9 | The row becomes `Marker`, or leaves the table by item 6. The hand-written type goes. |

### The generator

Proposed changes to `tools/mcrs_minecraft_update`:

- The field `krate` of an owner row names a key crate. The generator writes each file of the
  `src/` of a key crate, with `lib.rs`, as it does for `mcrs_minecraft_keys` today.
- The generator writes `mcrs_minecraft_static_registry::static_registry!` and not the path through
  `mcrs_minecraft_registries`. A key crate then depends only on `mcrs_minecraft_resource` and
  `mcrs_minecraft_static_registry`. Its tree goes from 13 workspace crates to 5.
- An owner row of each kind states which constant files it needs: the keys, the tags, both or
  none. The default is none. Thus the 44 files with no reader go. They include the tag files of
  two static registries. RFD 16, determination 7, did the same for
  the loot tables of blocks and entities.
- The catalog names the key crate of each static registry. Its manifest lists key crates only.

### The key crates

Proposed rule: **a key crate exists when a production crate reads its keys and does not build
the value crate.** This is determination 13 of RFD 14 for the cut of an owner crate into its keys
and its value. The catalog is such a reader for each static registry that it lists. One domain
gets one key crate. A domain that is over the count is cut along pair witnesses.

"Entries" is the `src/` count: `lib.rs`, `registry_keys.rs` and the key files that have a reader.

| Key crate | Takes the files of | Key files | Entries | Reader that does not build the value crate |
|-|-|-|-|-|
| `mcrs_minecraft_block_key` | `block`, `block_predicate`, `block_transformer` | 7 | 9 | `anvil`, `dimension`; `item` for the transformer id |
| `mcrs_minecraft_entity_type_key` | `entity` | 2 | 4 | `command_argument_vanilla` |
| `mcrs_minecraft_mob_effect_key` | `entity` | 1 | 3 | `potion` |
| `mcrs_minecraft_entity_data_key` | `entity` | 12 | 14 | `item`, `predicate` |
| `mcrs_minecraft_worldgen_key` | `biome`; two identities of `dimension` and `entity` | 5 | 7 | `block_predicate`, `predicate` |
| `mcrs_minecraft_dimension_key` | `dimension` | 3 | 5 | `protocol_game`, `region_disk`, `model`, `item` |
| `mcrs_minecraft_sound_key` | `sound` | 1 | 3 | `block`; `worldgen_builtin` for the sound event keys |
| `mcrs_minecraft_decorated_pot_pattern_key` | `decorated_pot_pattern` | 0 | 2 | `item` |
| `mcrs_minecraft_item_component_key` | `item` | 8 | 10 | the catalog only |
| `mcrs_minecraft_enchantment_key` | `enchantment`; one identity of `item` | 6 | 8 | the catalog only |
| `mcrs_minecraft_recipe_key` | `recipe`; one identity of `item` | 4 | 6 | the catalog only |
| `mcrs_minecraft_environment_key` | `environment` | 3 | 5 | the catalog only |
| `mcrs_minecraft_particle_key` | `particle` | 2 | 4 | the catalog only |
| `mcrs_minecraft_predicate_key` | `predicate` | 3 | 5 | the catalog only |
| `mcrs_minecraft_value_provider_key` | `value_provider` | 3 | 5 | the catalog only |
| `mcrs_minecraft_chunk_key` | `chunk` | 1 | 3 | the catalog only |
| `mcrs_minecraft_game_rule_key` | `game_rule` | 1 | 3 | the catalog only |

That is 17 new crates: 7 with a production reader that `grep` confirmed, 1 with `item` as its
reader through a macro, and 9 with the catalog as the only reader. The catalog is a witness for
these 9 (section "Settled questions", question 1).

RFD 17 makes `mcrs_minecraft_attribute_key` from `mcrs_minecraft_entity_attribute`. That crate
also holds the two generated files of `minecraft:attribute`, `attribute_keys.rs` and
`registry_keys.rs`, and it has 15 entries. This RFD makes no `entity_attribute_key`. The owner row
of `minecraft:attribute` names `mcrs_minecraft_attribute_key`, and the crate stays at 15 entries.
That crate holds 12 hand-written files beside its generated files, as a value crate does. The
generator does not write its `lib.rs`, and its tree is larger than the tree of a key crate. The
generated files of the row stay in `mcrs_minecraft_entity_attribute` until the cut of RFD 17
lands.

RFD 17 keeps the generated keys of `minecraft:worldgen/structure_piece` in
`mcrs_minecraft_structure_piece`. This RFD keeps them there too. Only `worldgen_builtin` reads the
list of their keys, and the catalog does not. A `structure_piece_key` crate has a witness when the
catalog reads it in place of `worldgen_builtin`. The cut waits for that change.

Four key crates exist and stay: `mcrs_minecraft_item_key`, `mcrs_minecraft_menu_key`,
`mcrs_minecraft_loot` and `mcrs_minecraft_map_decoration`. Only their macro path changes.

**Where the 52 identities go.**

| Destination | Count | Registries |
|-|-|-|
| A key crate of the table | 35 | `entity` 14, `item` 8, `biome` 4, `dimension` 3, `environment` 2, and one each of `block_predicate`, `block_transformer`, `decorated_pot_pattern`, `sound` |
| `registry_keys.rs` of the value crate, as in RFD 16 | 14 | `game_registries` 5, `worldgen_feature` 3, `worldgen_surface` 2, and one each of `banner_pattern`, `noise`, `worldgen_density`, `worldgen_structure` |
| No identity | 3 | `villager_trade`, `trade_set`, `enchantment_provider` |

The 14 identities of the second row have no reader that does not build the value. A key crate
for them has no witness, so it fails the meaning test. Five of the seven crates write their own
list of static registries, and the catalog does not read them. Determination 13 of RFD 14 wins
for this row (section "Settled questions", question 2).

Six identities move to the domain of their value. The identities of `worldgen/carver`,
`worldgen/placed_feature`, `worldgen/structure` and `worldgen/noise_settings` are hand-written in
`biome`, `entity` and `dimension` today, because a low crate names their id. They go to
`mcrs_minecraft_worldgen_key`. The identities of `enchantment` and `recipe` leave `item` in the
same way.

### The entity family

One key crate for `mcrs_minecraft_entity` holds 22 key files and fails the count. Without the 7
files that have no reader, it holds 15 key files and 17 entries. It still fails.

The scan finds two pair witnesses. `command_argument_vanilla` names only the entity type keys.
`potion` names only the mob effect keys. No other crate reads one part of the family without the
rest: `item` names the variants, the damage type and the villager type in one component schema,
and `predicate` names the same set.

Proposed cut, with its pair witnesses:

| Pair | Witness |
|-|-|
| `entity_type_key` and `mob_effect_key` | `command_argument_vanilla` builds with the first and without the second |
| `entity_type_key` and `entity_data_key` | `command_argument_vanilla` |
| `mob_effect_key` and `entity_data_key` | `potion` |

`mcrs_minecraft_entity_data_key` holds the 12 variant identities with 7 key files, the damage
type with its keys and its tags, the villager type, the villager profession and the spawn
condition type. That is 12 key files and 14 entries.

A finer cut into a variant key crate, a damage type key crate and a villager key crate fails
today. No production crate builds with one of them and without the others. The cut of the value
crate `entity` can add such a witness: a value crate of one part holds its own keys and not the
keys of the other parts. The RFD of that cut decides it. The name `entity_data_key` stays
(section "Settled questions", question 3).

The name `mcrs_minecraft_entity_key` is taken by the simulation keys of an entity.

### The variant files

The seven variant files are the loaded values of the seven variant registries that have spawn
conditions. They are in `mcrs_minecraft_game_registries` today. Each one names the network form
of the variant and the spawn selector.

Proposed: the variant files are a crate of their own, above the crate of the variant forms and
above the crate of the spawn data. They are not a part of the variant crate.

The strict test decides this. `protocol_game` names the variant forms and is not above
`game_registries`: it is not in the list of
`cargo tree -i mcrs_minecraft_game_registries -e normal --prefix none`. So a production crate
takes the lower part without the upper part, as determination 13 asks. By determination 16, the
spawn data then counts as an own dependency of the upper part. If the files were in the variant
crate, `protocol_game` would build the spawn data and its biome dependencies. The readers of the
upper part are `entity_render` and `worldgen_generator`.

The cut is part of the RFD that cuts `entity`. This RFD fixes only its direction and the
identity that the files name.

### The static name table

Question: can the load read the names of the static registries from a generated report, so that
`mcrs_minecraft_registry_catalog` ends?

Proposed: no, with the one exception of determination 1. The catalog stays, and it reads key
crates only. A registry that the catalog lists as `Names::Reported` has no key enum, so the
first reason below does not apply to it: the report is its one source.

- **One source.** The discriminant of a key enum is the protocol id, and `ENTRIES` has the same
  order. The catalog reads `ENTRIES`, so the names and the enums agree by construction. A report
  read at load is a second source. The load then needs a check on each start, and a test must
  hold the order.
- **The cost goes without the change.** The catalog is wide today because the key enums live in
  value crates. After this RFD it names key crates, and two crates that this RFD does not change
  (`item_component` and `potion`, section "Settled questions", questions 5 and 6).
- **No load work.** The table is a `const`. A report needs a file and a parse before the first
  registry exists. A proxy that only relays registry data needs the names and no data pack.
- **The unread enums have a path already.** RFD 16, stage B, writes the names of a static
  registry with no typed reader into the catalog. That removes the enums that only the catalog
  reads, with no report.

This answer is not given because the catalog is a witness. Section "What would reopen this"
names the key crates that depend on the catalog as their only reader.

### Fit with RFD 14

- **Count.** Each key crate of this RFD has 14 entries or fewer. `mcrs_minecraft_attribute_key`
  of RFD 17 has 15 and takes the generated files of `minecraft:attribute` without a new entry.
  Each sub-group directory stays at 15 or fewer: `data/block` 5, `data/entity` 9, `data/item` 13,
  `data/variant` 13, `data/world` 13, `data/worldgen` 13. The numbers are the counts of today plus
  the new crates. `data/entity` counts `attribute_key` of RFD 17 once.
- **Meaning.** Each key crate is a lower part. Its witness is in the last column of the table of
  section "The key crates".
- **No exception.** This RFD adds no line to `.deslop-please.allow` and asks for none.

Measured `src/` counts after the migration:

| Crate | Today | After | Reason |
|-|-|-|-|
| `mcrs_minecraft_entity` | 38 | 15 | 23 generated files leave |
| `mcrs_minecraft_item` | 37 | 19, then 17 | 18 generated files leave; then the two hand-written identity files go |
| `mcrs_minecraft_game_registries` | 33 | 23 | 8 files with no reader and 2 hand-written identity files go |
| `mcrs_minecraft_block` | 9 | 3 | 6 generated files leave |

### The cuts that this RFD unblocks

Each cut below fails the strict test today. This RFD removes the cause that the cuts share. It
does not make the cuts. The RFD of each group confirms the witnesses with `cargo tree -i`.

| Cut | Why it fails today | What changes |
|-|-|-|
| `damage_type` out of `entity` | `item` names `M::Set<DamageType>`, so 88 crates hold all of `entity` | `item` names `entity_data_key` and builds no part of `entity` (predicted) |
| `entity_variant` out of `entity` | `item` names 12 variant ids | the same |
| `villager` out of `entity` | `item` names the villager type key | the same |
| `mob_spawn` out of `entity` | the identity of `worldgen/structure` and the type enum live beside the spawn data | the identity is in `worldgen_key`; `predicate` names it and builds no spawn data (predicted) |
| `item_registries` out of `game_registries` | the crate is the home of identities and key files that have no other home | 10 of its files go, and three identities with no reader go; the group RFD makes the cut |
| `item`, count | 18 generated files in 37 entries | 19 entries; the group RFD of `item` closes the rest |

## Migration

Proposed: one migration with one pull request per domain group. The two models work side by side
today, because stage A of RFD 16 is on this branch (commit `905660407`). So each pull request
builds alone.

1. **The generator.** Add the key crate target, the macro path and the constant files of a
   `Marker` row. Change the four key crates that exist. Remove the 44 files with no reader and
   the three rows of item 6 of section "The model".
2. **Entity.** `entity_type_key`, `mob_effect_key`, `entity_data_key`. The owner row of
   `minecraft:attribute` names `attribute_key` of RFD 17. `item`, `potion`, `predicate` and
   `command_argument_vanilla` name the key crates.
3. **Item.** `item_component_key`, `enchantment_key`, `recipe_key`,
   `decorated_pot_pattern_key`. The files `recipe.rs` and `enchantment.rs` of `item` go.
4. **Block and sound.** `block_key`, `sound_key`.
5. **World.** `dimension_key`, `environment_key`, `chunk_key`, `game_rule_key`.
6. **Worldgen.** `worldgen_key`, `value_provider_key`, and the `Marker` rows of the crates that
   keep their identity.
7. **The other registries.** `particle_key`, `predicate_key`, and the `Marker` rows of
   `banner_pattern` and `game_registries`.
8. **The end.** Delete `ValueType::Defined` and the blanket impl. Give each test marker an
   explicit `impl RegistryValue` where a test uses it as a value. Add the check of the model.

Each of the pull requests 2 to 7 does these steps:

1. Change the owner rows and run `cargo run -p mcrs_minecraft_update -- keys`. Never edit a
   generated file by hand.
2. Add `impl RegistryValue` to each value type of the group.
3. Change the import paths.
4. Run `cargo run -p xtask -- crate-map`.
5. Run `cargo nextest run` for each changed crate, and print `cargo tree -i` for each witness of
   the group in the pull request.

**The check of the model.** The check `registry-model` of `xtask` rejects each `impl Registered`
in a file that the generator did not write. It skips test code. It accepts an impl in the file
that defines the type with `static_registry!`; one such file exists. The triggers `commit`,
`push` and `lint` run it. The check is not a test,
because `AGENTS.md` allows no test that reads source text.
**Superseded** on 2026-12-29: `xtask` is removed, with this check and the crate map. The review
rejects a registry identity written by hand.

**Caller impact.** The change is one of import paths.

- 602 Rust files outside the owner crates name a generated key module or `registry_keys`. About
  440 of them name a crate whose files move. The largest groups: `block` 145 files, `entity` 123,
  `entity_attribute` 60, `dimension` 30, `item` 24, `biome` 20.
- An id site of one of the 49 identities changes its import, because the value type no longer
  implements `Registered`. This includes the 14 identities that stay in their value crate. A
  value site does not change.
- 32 value types get one explicit impl each. 9 impl sites and one macro that exist change their
  path.
- No `pub` item that a person writes is new. Removed `pub` items: 9 empty types and the blanket
  impl.
- A file that names the identity and the value of one registry imports one of them by its path.

## Status

The migration is complete. Each step of section "Migration" has its commits on the branch
`deslop-rfd18`:

| Step | Commits |
|-|-|
| 1. The generator | `ec6728510`, `0390a7c07`, `343810523` |
| 2. Entity | `29662618b` |
| 3. Item | `fcfca1b75` |
| 4. Block and sound | `d60ca20d3` |
| 5. World | `53bb51769` |
| 6. Worldgen | `c3d817bb8`, `35fb235db`, `e6a251608` |
| 7. The other registries | `c59181f52` |
| 8. The end | `f2bc8d29b` (the blanket impl), `3823645ce` (`ValueType::Defined`), `feat(xtask): reject a registry identity written by hand` (the check of the model) |

Each value type that a loader reads implements `RegistryValue`, and no value type implements
`Registered`. The check `registry-model` keeps it so.

## Options not chosen

- **Keep the identity on the value and move only the key files.** The key files name the value
  type as their parameter, so a key crate would depend on the value crate. No edge ends.
- **One key crate for all registries.** It has more than 100 files. It also makes each reader of
  one key a reader of all keys, which the pair test of RFD 14 refuses.
- **One key crate per registry.** That is 58 crates for the data registries alone. Most pairs
  have no witness.
- **A hand-written identity in a low crate, as today.** It is the defect of section "Problem",
  item 3. RFD 16 ended it for loot.
- **Keep the blanket impl.** It costs no code. But it lets a value type implement `Registered`
  again, and the compiler then accepts the old model. One way to do one thing.
- **A new name for each identity and the old name for the value.** Each id site then changes its
  type name, not only its import. The id sites are the larger set.
- **The static names of each registry from a report at load.** See section "The static name
  table". Determination 1 takes this option only for a registry with no ordinal reader.
- **A key enum of sound events in more than one file.** One enum is one macro call, so a cut
  needs more than one enum. The registry has no boundary for such a cut. A cut by the first
  part of the name gives two types for one registry.
- **The list of sound events behind a feature that is off by default.** The lint then does not
  read the file. That is an exception to the lint with another name.
- **The variant files inside the variant crate.** `protocol_game` then builds the spawn data. See
  section "The variant files".
- **A finer cut of the entity keys now.** It has no pair witness today.

## Settled questions

The owner delegated the open questions of the first draft to the coordinator. The coordinator
decided them by the layer rule of `AGENTS.md`: a user takes any prefix and pays for nothing above
it.

1. **A key crate that only the catalog reads.** The catalog is a witness. It is a production
   crate, and it builds each key crate without the value crate. So the 9 key crates with the
   catalog as their only reader stay in the table. Without `item_component_key`, `item` ends at 26
   entries and not at 19.
2. **An identity with no reader below its value.** Determination 13 of RFD 14 wins over the text
   of determination 10. An identity with no reader below its value stays in the generated
   `registry_keys.rs` of the value crate, and no key crate exists for it. This covers the 14
   identities of the second row of the table "Where the 52 identities go".
3. **The name of `mcrs_minecraft_entity_data_key`.** The name stays. A later RFD may cut the
   crate again, with the new value crates of the cut of `entity` as witnesses.
4. **The names of the identities.** The coordinator checked the names of the 52 `Defined` types,
   and so the 49 identities that remain, against the list of forbidden names that the `commit-msg`
   hook uses. One name matches: the type of `minecraft:worldgen/processor_list`. The identity of this
   registry is `ProcessorList`. The value type that has the old name in
   `mcrs_minecraft_worldgen_feature` gets the same new name in the pull request that adds its
   explicit `impl RegistryValue`. No other name matches. This RFD does not write the old name.
5. **The enum of `data_component_type`.** The pull request that meets this crate decides the
   change of its inherent impl. Until then, the crate keeps its one key file. An unread item goes,
   by determination 13.
6. **`mcrs_minecraft_potion`.** The pull request that meets this crate decides its value type.
   Until then, only its dependency changes, from `entity` to `mob_effect_key`. An unread item
   goes, by determination 13.
7. **The feature `registry` of `mcrs_minecraft_sound`.** The pull request that makes
   `sound_key` decides it. An unread item goes, by determination 13. That pull request keeps the
   feature: it gates the dependency of the value crate on `mcrs_minecraft_registries`. The
   feature does not hide the list of sound events, because determination 1 removes that list
   from the source.

## What would reopen this

- A derive or a trait bound needs a bound on an identity that an empty enum cannot meet.
- `cargo tree -i` after a pull request does not show a witness that the scan predicted. Then the
  key crate of that row merges into its neighbour, or its files stay in the value crate.
- The catalog ends, or the names of the static registries move into it. Then the nine key crates
  of settled question 1 have no reader, and their files go back or go away.
- Production code needs the protocol id of a sound event at compile time. Then
  `minecraft:sound_event` has an ordinal reader, and determination 1 no longer covers it.
- A consumer must build the static registries with no report file. Then the names of a
  `Reported` registry need a compiled form that is not one long source file.
- Code needs a value of an identity that this RFD removes. Then the registry gets a value type
  and a `Marker` row.
- A new snapshot adds a registry to `entity_data_key` and its key file has a reader. The crate
  then has 15 entries, and the next one needs the finer cut.
- The scan missed a method call on a key enum through a macro. Then a reader that this RFD calls
  "key only" builds the value, and its row loses that witness.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it before
the maintainer makes the determination. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 14: The crate rule and the sub-group directories of a layer, determinations 8, 10, 11 and
  13 to 16. `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 16: Generated registry identities for the loot key crate.
  `docs/rfd/0016-loot-registry-identities.md`.
- `docs/clean-room.md`.
- `crates/base/vocab/mcrs_minecraft_resource/src/registry_key.rs`.
- `tools/mcrs_minecraft_update/src/keys.rs` and `owners.rs`.
- `tools/mcrs_minecraft_update/README.md`.
