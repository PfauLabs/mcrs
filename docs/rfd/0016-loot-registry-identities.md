# RFD 16: Generated registry identities for the loot key crate

- Authors: andreypfau
- State: discussion
- Labels: loot, crate, keys

This RFD gives the new design of `mcrs_minecraft_loot` that RFD 14, determination 6, asks for. The
key generator writes the empty identity types of six loot registries. The hand-written fake value
types go. The crate ends at 15 `src/` entries with no line in `.deslop-please.allow`. Read this
RFD before you change `mcrs_minecraft_loot`, the owner table of the key generator, or a crate that
names a loot registry by type.

This RFD specifies stage A in full. The maintainer settled the three open questions. Section
"Settled questions" gives each answer. The RFD describes stage B,
which removes eight unread enums, as the next step with its preconditions. It does not specify
stage B.

The maintainer approved the direction. Section "Determination" lists what the maintainer decided.
The text marks each other detail as "proposed". The author read the facts on the branch `deslop`
at commit `83cd776d5`, and on the branch `deslop-loot` at commit `5fea927a0`. No build and no test
ran. Each fact comes from the source text and from `grep` over `crates/`, `tools/`, `xtask/` and
`examples/`.

## Problem

`mcrs_minecraft_loot` has 16 entries in `src/`, and the limit of RFD 14 is 15. The baseline has
the line `wide-directory crates/data/variant/mcrs_minecraft_loot/src/`. RFD 14 allows no
exception, and no cut of the crate passes its meaning test. So the crate needs a new design.

The crate holds three different things.

1. **Registry identities.** Six data pack registries need a type parameter for `ResourceKey`,
   `Id`, `TagKey`, `RegistryKey` and `RegistryValue::Registry`. The registries are `loot_table`,
   `context_int_provider`, `context_float_provider`, `predicate`, `item_modifier` and
   `slot_source`.
2. **Key lists.** The generator writes `registry_keys.rs`, the keys of four of the six
   registries, the enum `ContextKeySet`, and eight enums of static registries whose names end in
   `_type`.
3. **Fake value types.** A person wrote the six identities by hand, in two shapes:
   - `loot.rs` holds the structs `LootTable { context, random_sequence }`,
     `ContextIntProvider { kind }` and `ContextFloatProvider { kind }`.
   - `lib.rs` holds three empty enums in the inline modules `condition`, `function` and `slot`.
     This breaks the rule that `lib.rs` holds only `mod` lines.

No code constructs one of the three structs, and no code reads a field. The structs are
identities with dead fields. The dead fields are the only reason why `loot.rs` imports two
`*_type` enums and `ContextKeySet`.

The cause is in the generator. An owner row can name a value type (`ValueType::Defined`) or an
enum of static entries (`ValueType::Enum`). It cannot ask for an identity with no value. A loot
value type holds item data, so it sits above `mcrs_minecraft_item`. An item component and a block
entity name a loot table or a context provider, so the identity must sit below `item`. So a person
wrote a fake value type below `item`.

## What is known

All facts below come from the source text. No build ran.

| Fact | How it is known |
|-|-|
| `src/` holds `lib.rs`, `loot.rs` and 14 `*_keys.rs` files: 16 entries. | `ls` |
| No code constructs `LootTable`, `ContextIntProvider` or `ContextFloatProvider` of `loot.rs`, on both branches. The structs have no `Default` and no `Deserialize`, so no value of them can exist. | `grep` for a struct literal; the derives in `loot.rs` |
| The empty enum of the module `slot` has no reader outside the crate, on both branches. | `grep` |
| `ResourceKey`, `ResourceKeyBuf`, `TagKey`, `TagKeyBuf`, `RegistryKey`, `Id` and `TagId` hold `PhantomData<fn() -> T>` and implement `Clone`, `PartialEq`, `Eq` and `Debug` by hand, with no bound on `T`. Each of them except `RegistryKey` also implements `Hash` with no bound. The one derive with a bound is `Component` on `ResourceKeyBuf` under the feature `bevy`: it needs `Send + Sync + 'static`, and an empty enum meets it. `Registered` needs only `Sized + 'static`. `Registries::entries`, `tags` and `origin` need only `R: Registered`. | `crates/base/vocab/mcrs_minecraft_resource/src/` and `mcrs_minecraft_registries/src/registries.rs` |
| The empty enum of the module `condition` already fills each of these positions today. | `condition_baker.rs` and `condition_file.rs` of `mcrs_minecraft_loot_condition` |
| None of the six registries is a static registry with entries. The generator refuses `Defined` for such a registry, and all six rows are `Defined` today. | `generate` in `tools/mcrs_minecraft_update/src/keys.rs` |
| The generator writes `registry_keys.rs` of an owner crate from `Target::definitions`. `definition_text` writes one `RegistryKey` const and one `impl Registered` for each owned row. | `keys.rs` |
| The generator does not write `lib.rs` of an owner crate. Its check `undeclared` asks for a `pub mod` line for each generated `*_keys.rs` file. | `keys.rs` |
| The generator check `stale` deletes each `*_keys.rs` file that it did not write, in the `src/` of each workspace crate. | `stale` in `keys.rs`, `CrateDirs::read` |
| The only reader of each of the eight `*_type` enums is `mcrs_minecraft_registry_catalog`, which reads `ENTRIES`. On `deslop`, `SlotSourceType` has a second reader: a serde tag in `loot_table_file.rs` of `mcrs_minecraft_loot_table`, line 118. On `deslop-loot`, the catalog is the only reader. | `grep` for each enum, module and `RegistryKey` const |
| `docs/crates.md` is generated from the `description` of each manifest. | its header, `xtask/src/crate_map.rs` |
| A `NarrowError` of an `Id` holds `type_name::<R>()`. Its text names the module path of the identity. No test or fixture holds such a path for a loot identity. | `id.rs`; `grep` over all files |

## Determination

The maintainer decided these points in RFD 14, determination 6, and in the approval of the
direction of this RFD.

1. **The loot crate gets a new design, not an exception.**
2. **The key generator writes the empty registry identities into `registry_keys.rs`.**
3. **Stage A ends at 15 entries.** RFD 14 writes "adds 15 entries". The meaning is that the crate
   has 15 entries after stage A.
4. **A later stage removes the eight type enums that no code reads.**
5. **This design has an RFD of its own.**
6. **The identity of `minecraft:item_modifier` is named `NamedItemModifier`.**
7. **The generator writes no constant for a loot table under `blocks/` or `entities/`.** This
   change is separate from stage A. It removes the line `long-file` of `loot_table_keys.rs`.
8. **`ContextKeySet` stays in `mcrs_minecraft_loot`.**

Each other detail of this RFD is proposed.

## Proposal

### The generator change

Proposed: `ValueType` of `tools/mcrs_minecraft_update/src/keys.rs` gets a fourth variant.

```rust
pub enum ValueType {
    Defined(&'static str),
    Enum(&'static str),
    NoStdEnum(&'static str),
    Marker(&'static str),
}
```

For a `Marker(name)` row the generator does three things:

- `definition_text` writes `pub enum <name> {}` before the `RegistryKey` const of the row. The
  text goes into `Target::definitions`, so `registry_keys_file` does not change.
- The value path is `crate::registry_keys::<name>`. Each `*_keys.rs` and `*_tag_keys.rs` file of
  the registry uses this path.
- A static registry with entries cannot take `Marker`. The generator refuses it, as it refuses
  `Defined` today.

The enum is empty, so no value of the identity can exist. Its only use is as a type parameter.

Proposed test, in the test module of `keys.rs`:

- One owned registry with `Marker` gives a `registry_keys.rs` with the enum, the const and the
  `impl Registered`, and a key file that names `crate::registry_keys::<name>`.
- The table of `a_registry_is_an_enum_exactly_when_it_is_static_with_entries` gets one row:
  `Marker` on a static registry with entries is refused.

### The owner rows

Proposed: the six rows of `tools/mcrs_minecraft_update/src/owners.rs` change from `Defined` to
`Marker`.

| Registry | Today | After |
|-|-|-|
| `minecraft:loot_table` | `Defined("crate::loot::LootTable")` | `Marker("LootTable")` |
| `minecraft:context_int_provider` | `Defined("crate::loot::ContextIntProvider")` | `Marker("ContextIntProvider")` |
| `minecraft:context_float_provider` | `Defined("crate::loot::ContextFloatProvider")` | `Marker("ContextFloatProvider")` |
| `minecraft:predicate` | `Defined("crate::condition::LootCondition")` | `Marker("LootCondition")` |
| `minecraft:item_modifier` | the empty enum of the module `function` | `Marker("NamedItemModifier")` |
| `minecraft:slot_source` | `Defined("crate::slot::SlotSource")` | `Marker("SlotSource")` |

Five names stay. The identity of `minecraft:item_modifier` gets a new name. Its current name is a
class name of the game's code, and `docs/clean-room.md` does not allow such a name in code. The
new name is `NamedItemModifier`, as determination 6 states.

### The crate after stage A

`mcrs_minecraft_loot` stays in `crates/data/variant`. Its dependencies stay: `resource` and
`registries`. Its users stay.

| File | Content | Written by |
|-|-|-|
| `lib.rs` | 14 `pub mod` lines | hand |
| `registry_keys.rs` | the six identity enums, 15 `RegistryKey` consts, 15 `impl Registered` | generator |
| `loot_table_keys.rs`, `predicate_keys.rs`, `context_int_provider_keys.rs`, `context_float_provider_keys.rs` | keys, with the new value path | generator |
| `context_key_set_keys.rs` | the enum `ContextKeySet` | generator |
| the eight `*_type_keys.rs` files | the eight `*_type` enums | generator |

Count: 14 generated files and `lib.rs` make 15 entries. `loot.rs` and the three inline modules of
`lib.rs` go. The `src/` of `mcrs_minecraft_registry_catalog` does not change, because it lists
only static registries, and none of the six is static.

Proposed: the `description` of the manifest becomes "The identities and the keys of the loot
registries, and the context key set". `cargo run -p xtask -- crate-map` writes the row of
`docs/crates.md`.

### Fit with RFD 14

Stage A is not a cut, so the meaning test of RFD 14 has no part to test. The count test passes
with 15 entries and no headroom. One more file makes 16. Stage B gives the headroom.

### Import paths on `deslop`

The type names stay, except the name of determination 6. Only the module path changes:
`mcrs_minecraft_loot::loot::…`, `::condition::…` and `::function::…` become
`mcrs_minecraft_loot::registry_keys::…`.

| Crate | Sites |
|-|-|
| `mcrs_minecraft_item` | `component/nbt_wire.rs` 12, `component/common.rs` 21 and 22, `harness/encoding/nbt_wire.rs` 7 |
| `mcrs_minecraft_worldgen_structure_place` | `template_piece.rs` 31 and 53, `canvas.rs` 264 and 295 |
| `mcrs_minecraft_loot_table`, `src` | `loot_tables.rs` 4, `baker.rs` 7, `roll_error.rs` 3, `keyed_seed.rs` 1, `loot_table_file.rs` 20, `modifier_bake.rs` 9 and 66, `modifier_file.rs` 32 |
| `mcrs_minecraft_loot_table`, `tests/it` | `fixture.rs` 16, `item_modifiers.rs` 16, `loot_tables.rs` 400 |
| `mcrs_minecraft_loot_condition` | `int_provider_file.rs` 20, `float_provider_file.rs` 22, `provider_baker.rs` 3, `condition_baker.rs` 9, `condition_file.rs` 5 and 33 |

`modifier_bake.rs` line 66 changes only for the new name of determination 6.

New `pub` items that a person writes: none. Removed `pub` items: the three structs and their
fields, and the three inline modules.

### Fit with RFD 11

The branch `deslop-loot` holds the work of RFD 11 in progress. Stage A does not wait for it.

- The crate map of RFD 11 keeps the row of `mcrs_minecraft_loot`: layer data, no loot dependency,
  `resource` and `registries`. Only the column "Holds" changes, to the new `description`.
- RFD 11 names the identity of `minecraft:item_modifier` three times, as the parameter of `Id` of a
  named modifier. The three mentions take the name of determination 6.
- On `deslop-loot`, these sites change their module path:

  | Crate | Sites |
  |-|-|
  | `mcrs_minecraft_loot_expression` | `float_provider_file.rs` 29, `int_provider_file.rs` 29, `condition_file.rs` 29 |
  | `mcrs_minecraft_loot_table_file` | `item_modifier_file.rs` 17, `loot_table_file.rs` 17 |
  | `mcrs_minecraft_loot_table`, `src` | `roll_error.rs` 3, `roll.rs` 4, `baker.rs` 7 and 8 |
  | `mcrs_minecraft_loot_table`, `tests/it` | `fixture.rs` 13 |
  | `mcrs_minecraft_item` | the same four sites as on `deslop` |
  | `mcrs_minecraft_worldgen_structure_place` | the same four sites as on `deslop` |

  `baker.rs` also names the identity of `minecraft:item_modifier` on lines 562, 563, 581, 635 and
  815. These lines change only for the new name.
- The generator differs by two sets of lines between the branches. `owners.rs` on `deslop-loot`
  moves three rows to `mcrs_minecraft_predicate_keys`. `keys.rs` differs by 7 lines in
  `registry_keys_file`, but that difference is a lint commit of `deslop` that `deslop-loot` does
  not have yet. It is not loot work. Stage A does not touch `registry_keys_file`.
- The module `mcrs_minecraft_loot::predicate_keys` holds the keys of `minecraft:predicate`. The
  crate `mcrs_minecraft_predicate_keys` of `deslop-loot` holds the keys of the entity sub-predicate
  and statistic registries. The names are near-equal and the content is different. This RFD
  changes neither.

Proposed order: stage A reaches the main line first, because it is small. Then `deslop-loot`
changes the 18 paths of the table above and the name of determination 6 in its rebase. The other
order also works: then stage A changes the sites of `deslop-loot` instead of those of `deslop`.

### Stage B: the next step

This RFD does not determine stage B. It describes stage B so that a reader sees where stage A
leads.

Stage B changes the default of the generator for a static registry with no owner row. Today the
generator writes a module into `mcrs_minecraft_keys`. After stage B it writes the entry names into
a generated file `names.rs` of `mcrs_minecraft_registry_catalog`, and one line of
`STATIC_REGISTRIES` that points at it. It writes no module, no enum and no `RegistryKey`.

Then the eight rows of the `*_type` registries of loot leave `owners.rs`. The check `stale` deletes
the eight `*_type_keys.rs` files, and a person removes their eight `pub mod` lines. The crate then
has 7 entries.

Stage B has two preconditions:

1. **The loot file crates of RFD 11 reach the main line.** On `deslop`, `SlotSourceType` is a serde
   tag of `mcrs_minecraft_loot_table`. On `deslop-loot` that use is gone. Without this order,
   stage B changes a decode check in code that RFD 11 deletes.
2. **A verified reader list of `mcrs_minecraft_keys`.** The new default also applies to each
   static registry of `mcrs_minecraft_keys` that has no owner. So stage B rewrites that crate in
   the same run of the generator. A `grep` of module paths found readers outside the catalog for
   two modules. `command_argument_type` has readers in `mcrs_minecraft_command_tree` and
   `mcrs_minecraft_command_argument_vanilla`. `creative_mode_tab` has readers in
   `mcrs_minecraft_menu_geometry` and `mcrs_minecraft_creative_report`. The root location
   constants of the crate have readers in `mcrs_minecraft_client_world` and
   `mcrs_minecraft_vanilla_command`. This `grep` is not a complete reader list. Each module with a
   reader needs an owner row before stage B.

Stage B needs its own determination.

## Migration

Proposed: one commit.

1. Add `ValueType::Marker` and its test to `keys.rs`.
2. Change the six rows of `owners.rs` to `Marker`, with the names of section "The owner rows".
3. Run `cargo run -p mcrs_minecraft_update -- keys`. It rewrites `registry_keys.rs` and the four
   key files with values. Never edit them by hand.
4. Delete `loot.rs`, its `pub mod` line, and the three inline modules of `lib.rs`.
5. Change the import sites of section "Import paths on `deslop`".
6. Change the `description` of the manifest and run `cargo run -p xtask -- crate-map`.
7. Remove the line `wide-directory crates/data/variant/mcrs_minecraft_loot/src/` from
   `.deslop-please.allow`.
8. Run `cargo nextest run` for `mcrs_minecraft_update`, `mcrs_minecraft_loot_table`,
   `mcrs_minecraft_loot_condition`, `mcrs_minecraft_item` and
   `mcrs_minecraft_worldgen_structure_place`.

The work does not split into two commits. A commit with only the generator change has no row
that constructs `Marker` outside a test. The binary of `mcrs_minecraft_update` then reports the
variant as dead code, and the clippy check of `xtask` denies each warning. No build confirmed
this. A commit with only the
rows moves `impl Registered` to the new enums, so each old import path fails to compile.

A derive that needs a bound on the identity is still possible. The compiler finds it in this
commit. The facts of section "What is known" make it unlikely.

## Options not chosen

- **Put each identity into the `<registry>_keys.rs` file of its registry.** `item_modifier` and
  `slot_source` have no keys, so each gets a file with only the identity. The crate then has 17
  entries.
- **Keep the identities by hand in a file of their own.** The file replaces `loot.rs`, so the
  count stays at 16. Hand-written enums in `lib.rs` break the rule that `lib.rs` holds only `mod`
  lines.
- **Put each identity into the crate of its value type.** The value types sit above
  `mcrs_minecraft_item`, and `item` and `block_entity` need the identity below it. On
  `deslop-loot`, `mcrs_minecraft_loot_expression` and `mcrs_minecraft_loot_table_file` have 15
  entries each, and `crates/data/variant` holds 15 crates.
- **Keep the line of `.deslop-please.allow`.** RFD 14 allows no exception.

## Settled questions

1. **The name of the identity of `minecraft:item_modifier`.** The current name is a class name of
   the game's code. The name is `NamedItemModifier`, because an entry of the registry is a named
   item modifier, the term of RFD 11. The name `ItemModifier` is not free: on `deslop-loot`,
   `mcrs_minecraft_loot_modifier` has a public `ItemModifier`, and `mcrs_minecraft_loot_table`
   uses both crates.
2. **The line `long-file` of `loot_table_keys.rs`.** `.deslop-please.allow` has the line
   `long-file crates/data/variant/mcrs_minecraft_loot/src/loot_table_keys.rs`. The file is
   generated and has 2978 lines with 1473 constants. It is the only `long-file` line of a key file.
   Stage A does not remove it, and RFD 14 does not cover `long-file`.

   | Group | Constants | Lines |
   |-|-|-|
   | tables under `blocks/` | 1226 | 2452 |
   | tables under `entities/` | 110 | 220 |
   | other tables | 137 | 274 |

   Code names 23 distinct constants of the file. None of them is under `blocks/` or `entities/`.
   A `grep` over `crates/`, `tools/`, `xtask/` and `examples/` finds no code that names a constant
   of an entity table. A split by the first path segment does not help, because the `blocks/` part
   alone has 2452 lines, and the limit of `long-file` in `deslop-please` 0.2.0 is 2000 lines.

   The generator writes no constant for a table under `blocks/` or `entities/`. The file then has
   about 280 lines. For a block, code reaches the table through the field `loot` of the block
   definition in `mcrs_minecraft_block`, not by name. This change is separate from stage A.
3. **`ContextKeySet` stays in the data crate.** The data crate `mcrs_minecraft_loot_table_file`
   and the catalog read it, so the rules crate `mcrs_minecraft_loot_context` cannot own it. RFD 11
   puts the meaning of a key set, the parameters, in `mcrs_minecraft_loot_context`. The split of
   name and meaning is accepted.

## What would reopen this

- A file or a registry joins the crate before stage B. The crate then has 16 entries, and stage B
  becomes a precondition of that change.
- Code needs a value of one of the six identities. Then the registry gets a value type, and its
  owner row changes back to `Defined`.
- A derive or a trait bound needs a bound on an identity that an empty enum cannot meet.
- Stage B is refused. Then the eight unread enums stay as a known defect of the generator, and
  the crate stays at 15 entries with no headroom.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it before
the maintainer makes the determination. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 11: Loot model. Not merged into this branch.
- RFD 14: The crate rule and the sub-group directories of a layer, determination 6. Not merged
  into this branch.
- `docs/clean-room.md`.
- `tools/mcrs_minecraft_update/src/keys.rs` and `owners.rs`.
- `tools/mcrs_minecraft_update/README.md`.
