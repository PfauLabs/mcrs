# RFD 20: A builder for `Registries`, and resolution in the resource crate

- Authors: andreypfau
- State: discussion
- Labels: registries, crate, builder, text

This RFD gives the design that RFD 14, determination 12, asks for. The type `Registries` gets one
builder. The builder is the one owner of the invariants of that type. The data pack load and the
network receive become two inputs of that builder, and each input gets its own crate. The crate
`mcrs_minecraft_registries` ends at 15 `src/` entries with no line of `wide-directory`.

The first step moves the resolution traits out of `mcrs_minecraft_registries`. After that step
the crate no longer names `mcrs_minecraft_text`.

Read this RFD before you change a constructor of `Registries`. Read it before you add a crate
that reads registry entries from a new source. Read it before you move a trait of `refs.rs` or
`wire.rs`.

Section "Determination" lists what the maintainer decided. The text marks each other detail as
"proposed". The author read the facts on the branch `deslop` at commit `ac73fb02f`. No build and
no test ran. Each fact comes from the source text, from `grep`, from `cargo metadata` and from
`cargo tree`.

## Problem

`mcrs_minecraft_registries` holds 17 entries in `src/`. The limit of RFD 14 is 15. Three defects
are behind the number.

**The type has three constructors in three files, and no file owns its invariants.**
`Registries::load` and `Registries::reload` are in `load.rs`. `Registries::receive` is in
`receive.rs`. Each one fills crate-private tables. The checks are spread over `load.rs`,
`receive.rs`, `tag_file.rs`, `registry.rs` and `tags.rs`. Two invariants have no check at all
(section "The invariants today").

**A sibling crate cannot hold a constructor.** A loader in a second crate needs these items, and
each item that they name: `Table`, `Kind`, `Erased`, `Codec`, `Names::new`, `TagTable::new`,
`Registries::new`, `Registries::insert`, `Registries::table_mut`. Then two crates keep the
invariants of one value. That is a second owner. So the two constructors stay in the crate, and
the crate stays over the limit.

**The crate names a layer 2 type that it does not use.** `src/text.rs` holds the impls of
`Resolve` and `FromWire` for `Text`, `Style` and `ClickEvent`. The orphan rule puts them there:
the traits are in layer 4, and `mcrs_minecraft_text` is in layer 2. So each crate above
`mcrs_minecraft_registries` builds the text tree. A crate such as `mcrs_minecraft_biome` or
`mcrs_minecraft_chunk` names no text type.

## What is known

All counts come from the commands of the table. `<inverse>` is
`cargo tree -i <crate> -e normal --prefix none | cut -d' ' -f1 | sort -u`, less the crate itself.
The run sets `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` to an empty value, because the lint driver
was not built. A row marked "simulation" comes from a script. The script reads the edges that
`cargo tree --workspace -e normal --prefix depth` prints, applies the moves of this RFD and
computes the closure again. A simulation is a prediction. Each migration step repeats its check
on the real graph.

### The graph

| Fact | How it is known |
|-|-|
| 138 crates are above `mcrs_minecraft_registries`. 149 are above `mcrs_minecraft_text`. 140 are above `mcrs_minecraft_datapack`. | `<inverse>` |
| Each crate above `mcrs_minecraft_registries` is also above `mcrs_minecraft_text`. | `comm -23` of the two lists gives 0 lines |
| `mcrs_minecraft_resource` is in `crates/base/vocab` (layer 1). It is `#![no_std]` with `alloc`. Its normal dependencies are `equivalent`, `serde`, `thiserror` and the optional `bevy_ecs`. It has no `mcrs` dependency. | `Cargo.toml`, `src/lib.rs`, `cargo metadata --no-deps` |
| `mcrs_minecraft_text` and `mcrs_minecraft_core` depend on `mcrs_minecraft_resource` today. | `cargo metadata --no-deps` |
| `mcrs_minecraft_registries` names `mcrs_minecraft_text` in one file, `src/text.rs:1`. The derive crate emits no path of the text crate. | `grep -rn mcrs_minecraft_text` over both `src/` trees |
| `src/text.rs` holds three impls of `Resolve` (`:83`, `:104`, `:130`) and three uses of `wire_as_named!` (`:151` to `:153`). Each use is an impl of `FromWire`. | the file |
| `FromWire`, `WireNames`, `BlockStates` and `WireId` are in `src/wire.rs`. The trait `FromWire` names `ResolveError`, `Resolver` and `Namer`, and no item of `mcrs_minecraft_wire`. | the file |
| `impl FromWire for Id<R>` has `WireId<R>` as its wire form (`wire.rs:94`). `Id` is a type of `mcrs_minecraft_resource`. | the file |
| The codec of `WireId` is one `VarInt` (`mcrs_minecraft_static_registry/src/registry_id.rs:6`). `mcrs_minecraft_wire` has the feature `resource` and the file `src/impls/resource.rs` for the codecs of the resource types. | the files |
| `ResolveError` has four crate-private items: `MissingRef`, `missing`, `missing_ref` and `json`. `registries.rs`, `load.rs` and `declaration.rs` use them. | `grep` |
| Without the edge from `mcrs_minecraft_registries` to `mcrs_minecraft_text`, 113 crates are above the text crate. 36 crates lose it: `mcrs_minecraft_registries` and 35 crates above it. | simulation |
| Without the edge from `mcrs_minecraft_registries` to `mcrs_minecraft_datapack`, and with the load crate of this RFD, 51 crates are above the data pack crate. 90 crates lose it, and with it `fancy-regex`. `serde_path_to_error` follows the JSON reader, because only `json.rs` of the data pack crate uses it. | simulation; `<inverse>` gives 141 workspace crates for `fancy-regex` today; `grep` |

The 35 crates of the text row are 25 crates of `crates/data`, 5 of `crates/rules`, 3 of
`crates/render` and 2 of `tools`. Examples: `biome`, `block`, `chunk`, `anvil`, `dimension`,
`entity`, `noise`, `collision_table`, `falling_block`, `light_engine`, `mesh`, `render`.

### The constructors and their callers

| Fact | How it is known |
|-|-|
| `Registries::load` and `Registries::receive` each have one production caller: `mcrs_minecraft_game_registries/src/registry_load.rs`. | `grep` over the `src/` of each workspace crate, without test modules |
| `Registries::reload` and `Registries::origin` have no production caller. Tests call them. `Registries::known_packs` has one: `mcrs_minecraft_engine_server/src/configuration.rs:110`. `Registries::stack` has no caller outside its crate. | `grep` |
| `load_registries` of `mcrs_minecraft_game_registries` has four callers: `mcrs_minecraft_engine_registries/src/registry_load_plugin.rs:12`, `mcrs_minecraft_client/src/local_server.rs`, and the examples `loot_validate` and `worldgen_preview`. `load_received` has one: `mcrs_minecraft_client_world/src/registries.rs`. | `grep` |
| `NetworkSnapshot` has one user, `mcrs_minecraft_engine_registries`. `Received` and `ReceivedTags` have one production user, `mcrs_minecraft_client_world`. | `grep` for the qualified paths |
| `mcrs_minecraft_client_world` depends on `mcrs_minecraft_engine_registries`. | `Cargo.toml:36` |
| `TagEntry` of `tag_file.rs` has two users outside the crate: `mcrs_minecraft_block` and `mcrs_minecraft_block_support`. | `grep` |
| `RegistryAdditions` holds a `PackFiles` of the data pack crate. `mcrs_minecraft_loot_condition` and `mcrs_minecraft_loot_table` use only its field `declarations`. `mcrs_minecraft_worldgen_builtin` uses the field `files` and `insert_entry`. | `declaration.rs:293`; the three files `add_*.rs` |
| The loop `stages` (`load.rs:126`) is the one body that all three constructors share. It takes the declarations and a closure. The closure gives the names, the tags and the value sources of one registry. | the file |
| `.deslop-please.allow` holds the line `wide-directory crates/data/registry/mcrs_minecraft_registries/src/`. | line 103 of the file |

### The invariants today

| Invariant | Where it is kept today |
|-|-|
| A registry key is declared one time. A registry path is declared one time. A fixed name list has no name two times. | `check`, `load.rs:99` |
| A fixed registry is in the stage `Static`. | `Declaration::in_stage`, `declaration.rs:243` |
| An entry name occurs one time in its registry. | Three places: `check` for a fixed list; the map `Files::entries` of the loader (`load.rs:296`); the set `seen` of the receive (`receive.rs:60`). `Names::new` does not check it. |
| A registry holds at most 65,536 entries and at most 65,536 tags. | `Names::new` (`registry.rs:34`), `TagTable::new` (`tags.rs:26`) |
| The id of an entry is its position: the fixed names, then the names of the input in the order of the input. | `Names::new`; the order comes from `entry_file_order` in the loader and from the sent order in the receive |
| A data registry holds one value for each name. | By construction in two files: one source for each name in each fill, and one value for each source in `DataDeclaration::decode` (`declaration.rs:139`). `Registry::new` does not check it. |
| A member of a tag is the id of an entry of its registry. | The receive drops a member out of range (`receive.rs:110`). The loader finds each member by name. `TagTable::new` does not check it. |
| A tag name occurs one time in its registry. | Not kept. `TagTable::new` lets the later tag take the name (`tags.rs:38`). |
| A reference in a value resolves to an entry of the same stage or of an earlier stage. | The stage loop and `decode` (`load.rs:134`, `:184`), with `impl Resolver for Registries` (`registries.rs:177`) |
| A registry that is declared as not empty holds an entry. A validator of a declaration accepts the registry. | `validate` (`load.rs:249`). The parameter `received: bool` turns both off for a registry that the network does not carry. |
| The order of the registries is the order of the declarations. | The end of `stages` (`load.rs:174`) |
| The origin of an entry is an index into the pack stack of its stage. | Not kept. `Registries::origin` returns `None` for an index out of range. |
| A reload keeps each table below the stage `Reloadable`. A tag keeps its number in a reload. | `read` (`load.rs:320`); `number` (`tag_file.rs:463`) |

### The rules that the store breaks today

These facts matter for the size of the proposal. They are not part of it.

- `Registries` holds `Arc<Vec<Table>>`, `Arc<Names>`, `Arc<TagTable>` and two `Arc<PackStack>`.
- A table holds its values as `Arc<dyn Any + Send + Sync>` and its declaration as
  `Arc<dyn Codec>`. A validator is a `Box<dyn Fn>`.
- A typed value of a built-in pack crosses `PackFiles` as `Box<dyn Any + Send + Sync>`.
- Two public signatures name such a type: `load` takes `Arc<PackStack>`, and `receive` takes
  `Option<&dyn Fn(&str) -> Result<Vec<u8>, ReadError>>`.

Section "Ownership, locks, dispatch and allocation" of `AGENTS.md` forbids each of these in new
code of layers 1 to 5.

## Determination

The maintainer decided these points.

1. **`Registries` gets a builder that keeps its invariants, in its own RFD.**
   `mcrs_minecraft_registries` gets no cut before that RFD. This is RFD 14, determination 12.
2. **No exception exists.** The crate ends with no line of `wide-directory`. This is RFD 14,
   determination 3.
3. **The load and the receive do not become free functions that open the internals of the
   crate.** `Registries` has one owner of its invariants.
4. **Step 1 moves four items to `mcrs_minecraft_resource`:** `Resolve`, `Resolver`, `Namer` and
   `ResolveError`. The impls for `Text`, `Style` and `ClickEvent` go to the files of those types
   in `mcrs_minecraft_text`.

The second determination of 2026-12-06 settles open questions 1, 2, 3 and 5. It defers open
question 4.

5. **Determinations 3 and 4 stand.**
6. **The builder comes first.** The redesign of the store (`Arc`, `dyn Codec`, `dyn Any`) is later
   work, in its own RFD. The builder adds no new use of these, and no public signature of the
   builder names one. This settles open question 2.
7. **`FromWire`, `WireNames`, `BlockStates` and `WireId` go to `mcrs_minecraft_wire`.** They are
   a concept of the wire layer, and that crate is in the wire layer.
   - `mcrs_minecraft_resource` is base vocabulary. It has no wire concept, and it gets none.
   - `Resolve`, `Resolver`, `Namer` and `ResolveError` go to `mcrs_minecraft_resource`, as
     determination 4 says.
   - `mcrs_minecraft_text` may depend on `mcrs_minecraft_wire`: it does today. The wire crate
     depends on `mcrs_minecraft_resource` and on no other crate of this workspace but its own
     macro crate and `mcrs_voxel`. So the move makes no cycle.

   This settles open question 3.
8. **A tag that the input gives two times keeps the behaviour of today.** The later tag takes the
   name. A refactor keeps behaviour, so `build` adds no check for it. This settles open
   question 5.
9. **The source of the declaration list belongs to RFD 19.** This RFD needs only that
   `mcrs_minecraft_game_registries` names no input crate. This settles open question 1.
   Open question 4 waits for migration step 5.

10. **Steps 2 and 3 are one commit, and step 4 follows it.** No commit brings
    `mcrs_minecraft_registries` above 15 entries, as the lint counts them. The loader leaves the
    crate in the commit that adds the builder. So the builder needs no public internals, and step 4
    is a commit of its own. This settles open question 6.

The third determination, of 2026-12-07, supersedes determination 4 and the second bullet of
determination 7.

11. **The ids and their resolution get their own crate, `mcrs_minecraft_resource_id`.** The
    crate holds `Id`, `TagId`, `NarrowError`, `Resolve`, `Resolver`, `Namer`, `ResolveError` and
    `MissingRef`. `mcrs_minecraft_resource` keeps the names: the resource location, the resource
    key, the tag key and the registry key, with `Registered` and `RegistryValue`.
    - `mcrs_minecraft_resource` held two abstractions, the names and the ids. 133 crates depended
      on it directly, and 60 of them use no id item. This is the strict meaning of the crate
      rule of RFD 14: a user of the names reads the ids also.
    - After the split, the manifests give 128 direct users of
      `mcrs_minecraft_resource` beside the new crate, and 73 direct users of
      `mcrs_minecraft_resource_id`. 68 crates use the two. A crate that calls the macro
      `static_registry` is a user of the ids, because the macro names `Id`.
    - The closure is larger: `mcrs_minecraft_wire`, `mcrs_minecraft_codec` and
      `mcrs_minecraft_text` depend on the new crate. So 205 of the 209 other crates in the
      closure of `mcrs_minecraft_resource` build it. `mcrs_minecraft_chunk`,
      `mcrs_minecraft_keys`, `mcrs_minecraft_resource_pack` and `mcrs_minecraft_sound_key` build
      the names without the ids.
    - The lint `shallow-module` showed the same defect. The crate showed 21 functions of 12
      things and hid 18. Each of the two crates shows at most 7 things.
    - `mcrs_minecraft_resource_id` is in layer 1, in the same directory. It depends on
      `mcrs_minecraft_resource` and on no other crate of this workspace. It is `no_std` with
      `alloc`.
    - `mcrs_minecraft_resource` does not depend on `mcrs_minecraft_resource_id`, and it does not
      re-export an item of it. Each item has one public path.
    - The feature `resource` of `mcrs_minecraft_wire` adds the dependency on
      `mcrs_minecraft_resource_id`. So the wire crate depends on two crates of the base layer,
      and the move makes no cycle.
    - The impls for `Text`, `Style` and `ClickEvent` stay in `mcrs_minecraft_text`, as
      determination 4 says.

The author proposes the rest of this RFD.

## Proposal

### Step 1: resolution in the resource crate

`mcrs_minecraft_resource` is the correct home for the four items of determination 4.
Determination 11 supersedes this section: the home is `mcrs_minecraft_resource_id`.

- It is in layer 1, below `mcrs_minecraft_text` and `mcrs_minecraft_core`, and both depend on it
  today. No new edge is necessary.
- The four items need `alloc` only: `String`, `Box`, `Vec` and `BTreeMap`. The crate has `alloc`.
  `core::error::Error` replaces `std::error::Error`.
- The items are vocabulary about ids. `Id`, `TagId`, `ResourceKeyBuf`, `TagKeyBuf` and
  `Registered` are in the crate today.

**Determination 4 alone does not remove the edge.** `src/text.rs` also holds three impls of
`FromWire`. While `FromWire` is in `mcrs_minecraft_registries`, those impls must stay there, and
the crate must name the text crate. So the step has two halves. Determination 7 settles the
second half.

*First half: resolution, in `mcrs_minecraft_resource`.*

- `Resolve`, `Resolver` and `Namer` move to `id.rs` of `mcrs_minecraft_resource`, the file of
  `Id` and `TagId`. Section "The lint findings of step 1" gives the reason.
- The impls of `Resolve` for `Id<R>`, `Option`, `Vec`, `BTreeMap`, `[T; N]` and `Box` move with
  the trait.
- `ResolveError` moves to a new file `resolve_error.rs` of `mcrs_minecraft_resource`.
- `Bounded` is a type of `mcrs_minecraft_wire`. So the impls of `Resolve` and `FromWire` for it go
  to `bounded.rs` of that crate. The impls for `CompactList` go to `codec.rs` and `wire.rs` of
  `mcrs_minecraft_core`.
- The impls for `IdSet` and `Ref` stay in `mcrs_minecraft_registries`, the crate of those types.
- The three impls of `Resolve` in `src/text.rs` move to `text.rs`, `style.rs` and
  `click_event.rs` of the text crate. The impl for `Style` becomes generic over the text
  parameter of that type. The two `TextMap` adapters move to `text_types.rs`, beside `TextMap`.
- `MissingRef` becomes a public struct of `resolve_error.rs`, with `ResolveError::missing` and
  `ResolveError::missing_ref`. The absent reference is then data that a caller can match on.
- `ResolveError::json` names `JsonError` of the data pack crate. It becomes a private function of
  `declaration.rs`, written with `ResolveError::new` and `ResolveError::at`.

*Second half: wire names, in `mcrs_minecraft_wire`, under its feature `resource`.*

- `FromWire`, `WireNames` and `BlockStates` move to a new file `from_wire.rs`. The macro
  `wire_as_named!` moves with them. It names `Resolve` and `ResolveError` through a hidden path
  of the wire crate.
- The impls of `FromWire` for `Id<R>`, `Option`, `Vec`, `[T; N]` and `Box`
  move with the trait.
- `WireId` moves to a new file `wire_id.rs`, with its `Encode` and `Decode` impls and the impl of
  `From<Id<R>>`.
- `encode_registry_id` and `decode_registry_id` move to a new file `registry_id.rs`. The codec of
  `WireId` calls them, and `mcrs_minecraft_static_registry` depends on the wire crate, so they
  cannot stay there. `mcrs_minecraft_static_registry` re-exports both names.
- The macro `resolve_as_is!` stays in `mcrs_minecraft_registries`. It writes an impl of `Resolve`
  and an impl of `FromWire`, and that crate re-exports both traits. Each user of the macro is
  above that crate.
- The impls for `IdSet` and `Ref`, the marker `Wire`, `WireSet` and the holder codec stay in
  `wire.rs` of `mcrs_minecraft_registries`.
- The text crate calls `mcrs_minecraft_wire::wire_as_named!` for its three types. The macro
  accepts more than one type parameter, because the impl for `Style` has two.
- The manifests of `mcrs_minecraft_text`, `mcrs_minecraft_core` and `mcrs_minecraft_registries`
  enable the feature `resource` of `mcrs_minecraft_wire`.

*Paths.* `mcrs_minecraft_registries` re-exports each moved name from `lib.rs`, as it re-exports
`StaticEntry` today (`lib.rs:32`). This includes `wire_as_named!`. The derive macros keep the
paths that they emit. So no crate above `mcrs_minecraft_registries` changes in this step.

*Result.* `src/text.rs` is deleted, and the manifest drops `mcrs_minecraft_text`.
`mcrs_minecraft_registries` holds 16 entries. `mcrs_minecraft_resource` holds 7 and
`mcrs_minecraft_wire` holds 15. The text crate gains no entry and no dependency but the feature
`resource` of the wire crate. A crate that depends on `mcrs_minecraft_registries` and on
nothing else that depends on the text crate builds without the text tree.

### The lint findings of step 1

The first build of step 1 followed the first text of this section. The lint gave three new
findings. The maintainer permits no allow line and no expectation. So the shape of the step
changed. Each count below comes from a run of `deslop-please` 0.2.0 on the changed tree.

*What the two rules measure.*

- A thing is a type or a trait with each item that is written for it, or a free function. An
  impl block belongs to its type, in each file. A thing knows a second thing when its code names
  an item of the second thing.
- `tangle` reports things that know each other in a circle. It reports the circle when its code
  is in more than one module, or when the circle has more than 7 things. The code of a circle is
  the home module of each member and the module of each reference that closes the circle. So the
  move of an impl block to a different file does not remove a `tangle`.
- `module-cycle` reports sibling modules that name items of each other in a circle.

**Finding 1: `tangle` of `Id`, `Resolver`, `Namer` and the helper `unnamed`, in `id.rs` and
`resolve.rs`.**

- `Resolver` gives an `Id`, and `Namer` takes an `Id`. The impl of `Resolve` for `Id` calls both.
  The signature of `Resolve` fixes the bound on `Resolver` and on `Namer`. So the circle is a
  property of the model, not of the files.
- Before step 1 the circle crossed a crate boundary, and the lint does not report that.
- Chosen: the id, the two lookups and the trait are one concept, and they are in one file.
  `id.rs` holds `Id`, `TagId`, `Resolver`, `Namer`, `Resolve` and the impls of `Resolve`. The
  helper `unnamed` is gone; the impl makes the error in place. The circle has 3 things in 1
  module, so the lint reports nothing.
- `ResolveError` and `MissingRef` are in `resolve_error.rs`. That file names no id. `id.rs` uses
  it, and it uses no item of `id.rs`.
- The impls of `Resolve` for `Option`, `Vec`, `BTreeMap`, `[T; N]` and `Box` are in `id.rs`, with
  the trait. The rule does not force this. A file above `id.rs` can hold them. They stay with the
  trait because a file of impls has no primary item.
- Rejected: the impl for `Id` in `id.rs`, with `Resolve`, `Resolver` and `Namer` in `resolve.rs`.
  Measured: the `tangle` stays, and a `module-cycle` of `id` and `resolve` is new.
- Rejected: `Resolver` and `Namer` in `id.rs`, with `Resolve` in `resolve.rs`. The impl for `Id`
  names `Resolve`, and `Resolve` names `Resolver`. So the two files make a `module-cycle`. This
  follows from the rule; no run measured it.
- Rejected: a `Resolver` that returns a bare number. `Resolver` then does not name `Id`, and the
  circle is gone. But the caller loses the registry type of the id. That is the same circle in
  disguise.
- Rejected: a crate for the three traits. `mcrs_minecraft_resource` cannot depend on a crate that
  names `Id`, so the impl for `Id` has no home.

**Findings 2 and 3: `module-cycle` of `style`, `text` and `text_node`, and `tangle` of `Style`,
`Text`, `TextNode` and two visitors.**

- `Style`, the hover type and `TextNode` take the text type as a parameter. They do not name
  `Text`. `Text` is the one type that closes the tree, and `text.rs` is the one file that names
  both. This is the design of the text crate before step 1.
- The impl of `Resolve` for `Style<I, Text<I>>` in `style.rs` named `Text`. That one impl made
  both findings.
- Chosen: the impl is generic, as the type is. `Style<I, T>` implements `Resolve` for each `T`
  that implements `Resolve`. Its named form is `Style<I::Named, T::Named>`. The impl of
  `FromWire` is generic in the same way. `style.rs` does not name `Text`. Measured: both findings
  are gone.
- The cost: the impl makes one copy of a hover text before it resolves the text. `Resolve` takes
  the named form by value, and `Style::map` lends it. This is on the load path only, and the
  adapter for the hover item makes the same copy today.
- Rejected: the impl in `text.rs`, the file that closes the tree. Measured: the `module-cycle` is
  gone, and the `tangle` stays, because the method belongs to `Style` and names `Text`.
- Rejected: one leaf file for the three impls of the text crate. The `tangle` stays for the same
  reason, and determination 4 puts each impl in the file of its type.
- Rejected: one file for `Style`, `Text` and `TextNode`. It removes the parameter that keeps the
  style below the text, and the crate holds no such file today.

*Net result of step 1 against the allow file.* Two lines are removed: the `module-cycle` of
`refs`, `registry`, `tags` and `wire` in `mcrs_minecraft_registries`, and the `wide-directory`
line of that crate. No line is added.

**The `wide-directory` line ends in step 1, not in step 4.** The directory holds 16 entries after
step 1. The lint counts 15: it reads the crate without the feature `bevy`, so it does not count
`bevy.rs`. The limit of the lint is 15. So the lint counts one entry less than this RFD does, in
each step. Section "Migration" and determination 10 give the consequence for step 2.

### The builder

Superseded in part (2027-01-02): `RegistriesBuilder::reload` and `previous` no longer exist, and
`origins` takes no stage. No production code reloads the registries. The design of
the command `/reload` decides the reload again. Where this RFD describes a reload, it describes
the deleted code.

The builder is one type and one trait. Both are in `mcrs_minecraft_registries`.

```rust
pub struct RegistriesBuilder { .. }

impl RegistriesBuilder {
    pub fn new(declarations: Vec<Declaration>) -> Result<Self, Diagnostics>;
    pub fn reload(previous: &Registries) -> Self;
    pub fn declarations(&self) -> &[Declaration];
    pub fn previous(&self) -> Option<&Registries>;
    pub fn build<'s>(
        self,
        input: impl RegistryInput<'s>,
    ) -> Result<(Registries, Diagnostics), Diagnostics>;
}

pub trait RegistryInput<'s> {
    const COVERAGE: Coverage;

    fn entries(&mut self, declaration: &Declaration) -> Vec<Entry<'s>>;

    fn tags(&mut self, declaration: &Declaration, entries: EntryTable<'_>) -> TagFill {
        TagFill::default()
    }

    fn origins(&self, stage: Stage) -> Vec<Origin> {
        Vec::new()
    }
}
```

**What the builder takes.** `RegistriesBuilder::new` takes the declaration list. The host makes
the list. `new` checks the list, so a defective list fails before the first file is read. An
input reads `declarations()` to learn which registries exist: the loader makes its `ContentPaths`
from it. The loader reads `previous()` before the build. A tag file with an absent member fails
the first load, and it does not fail a reload (`load.rs:340`).

**How `build` works.** `build` is the stage loop of today, and it calls the input. For each
declaration it asks for the entries. It numbers them. Then it asks for the tags, and it gives the
input a view of the numbered entries. When a stage has all its tables, `build` decodes the values
of that stage and resolves their references. Then it applies the validators. In a reload,
`build` does not ask for the entries of a registry that it keeps.

**Why a trait and not `add_entry` methods.** A builder with `add_registry`, `add_entry` and
`add_tag` has states that are wrong: a tag before its entries, a registry that is filled two
times, a registry that is not filled. Each such state needs one more check. With the trait,
`build` makes each call in the correct order, so those states do not exist. The trait follows the
rule "How a kernel reads the world" of `AGENTS.md`: one aspect, one required method, default
bodies that return empty, and an `impl` parameter for one call. `stages` has this shape today
with a closure.

**The data of the trait.**

| Item | Content |
|-|-|
| `Entry<'s>` | The name of an entry, the index of its origin, and one of three: a `Source`; nothing, for a registry without values; or the message of the input that says why the source is absent |
| `Source<'s>` | The form of one value: the JSON bytes of a pack file, the NBT tag that the network sent, the JSON bytes of a known pack, or a `Typed` value. It is the enum of `declaration.rs:15`, made public. |
| `Typed` | One named type that holds a typed value of a built-in pack. `Typed::new::<N>(value)` is generic. No public signature names `dyn Any`. |
| `EntryTable<'_>` | A view of the numbered entries of one registry: the count, the number of a name, the name of a number |
| `TagFill` | The tags as names with their member numbers, the findings of the input, and the absent members |
| `Coverage` | `Full`: the input carries each declared registry. `Synced`: the input carries only the registries that a declaration marks as synced. It replaces `received: bool`. |
| `Origin` | The id of a pack, and whether the pack is a known pack. It replaces `PackIndex` into an `Arc<PackStack>`. |

The declaration gains two accessors for an input: `Declaration::content`, which returns `Fixed`,
`Names` or `Data`, and `Declaration::synced`.

**Origins.** The model owns the type `Origin`. An input gives one list of origins for each stage
group, and each entry holds an index into that list. `Registries::origin` returns `&Origin`.
`Registries::stack` ends, because it has no user outside the crate. `Registries::known_packs`
ends: the list of known packs is a fact of the pack stack, and the load returns that stack to its
caller. `mcrs_minecraft_engine_registries` keeps it for `configuration.rs`.

### The invariants of `build`

Each row has one owner after this RFD. An input cannot break a row, because an input cannot make
a table.

| # | Invariant | Owner |
|-|-|-|
| 1 | A registry key, a registry path and a fixed name are each declared one time | `RegistriesBuilder::new` |
| 2 | A fixed registry is in the stage `Static` | `Declaration::in_stage`, as today |
| 3 | An entry name occurs one time in its registry | `build`. The map of the loader and the set of the receive are no longer checks. |
| 4 | At most 65,536 entries and 65,536 tags in a registry | `build` |
| 5 | The id of an entry is its position: fixed names first, then the order of the input | `build`. The input owns only its order. |
| 6 | A data registry that the input carries holds one value for each name. An entry with a message in place of its source is a finding with that message. | `build` |
| 7 | A member of a tag is below the entry count of its registry | `build` |
| 8 | The later tag of one name takes the name, as today | `build`. The build adds no check (determination 8). |
| 9 | A reference resolves in the same stage or in an earlier stage | `build` |
| 10 | The rule "not empty" and each validator hold, by the `Coverage` of the input | `build` |
| 11 | The order of the registries is the order of the declarations | `build` |
| 12 | The origin index of an entry is in the origin list of its stage | `build`. This check is new. |
| 13 | A reload keeps each table below `Reloadable`, and a tag keeps its number | `build`. The function `number` moves from the tag reader into the builder. |

Three behaviours stay with the inputs, because they are rules of a source and not of the type.

- The loader owns the order of the entry files.
- The loader owns the resolution of a tag file into its members.
- The receive drops a sent tag member that is out of range.

### Two inputs

**The data pack load.** The loader is a private type that implements `RegistryInput` with
`Coverage::Full`. `entries` gives the routed files of one registry in file order. `tags` reads
the tag files, resolves them against the `EntryTable`, and returns the member numbers with its
findings. `origins` gives one `Origin` for each pack of the stack. The public function is
`load(builder, stack, files)`. It makes the input and calls `builder.build`.

**The network receive.** The receiver is a private type that implements `RegistryInput` with
`Coverage::Synced`. `entries` gives the sent names in the sent order. The source of a name is the
sent tag, or the bytes of the known pack, or a message. The two messages of today stay: the read
error of the known pack, and "no known pack is negotiated" (`receive.rs:71`). `tags` gives the
sent member numbers. `origins` keeps its default. The public function is `receive(builder,
received, known)`. `known` is an `impl Fn`, and it names no type of the data pack crate.

**Both are free functions, and neither opens the crate.** Each one calls two public items:
`RegistryInput` and `RegistriesBuilder::build`. Neither names `Table`, `Kind`, `Codec`, `Names`
or `TagTable`. A third source, such as a snapshot file or a proxy cache, is a third
implementation of the trait in a third crate.

**The declaration list.** `mcrs_minecraft_game_registries` keeps the function `declarations`.
Its two functions `load_registries` and `load_received` end. Each caller makes the list, makes
the builder and calls the input crate that it needs. Thus the crate of the list names neither
input crate.

- The body of `load_registries` that is not about the list moves to the load crate as
  `load_packs(source, builder, additions)`. It reads the root packs, selects the stack, reads the
  files that `ContentPaths` needs, and calls `load`. So no caller copies it.
- `declarations` returns `RegistryLoadError` today. That type moves to the load crate. So
  `declarations` gets its own error, `DeclarationError`, in `mcrs_minecraft_game_registries`. A
  caller converts it. This RFD does not decide who gives the list to the engine plugin and to
`mcrs_minecraft_client_world`. RFD 19 owns it, as determination 9 says.

### Crate map

| Crate | Layer and directory | Content | Entries |
|-|-|-|-|
| `mcrs_minecraft_resource` | 1, `crates/base/vocab` | adds `resolve_error.rs`, the resolution traits in `id.rs`, and a path-first order of `ResourceLocation` | 7 |
| `mcrs_minecraft_wire` | 2, `crates/wire` | adds `from_wire.rs`, `wire_id.rs` and `registry_id.rs` | 15 |
| `mcrs_minecraft_registries` | 4, `crates/data/registry` | the store, the declarations, the diagnostics, the builder, the network snapshot | 14 |
| `mcrs_minecraft_registry_load` (new) | 4, `crates/data/registry` | the data pack input | 6 |
| `mcrs_minecraft_registry_receive` (new) | 4, `crates/data/registry` | the network input | 2 |

`crates/data/registry` holds 11 crates today and 13 after. Both new crates use `std`, because
`mcrs_minecraft_registries` and `mcrs_minecraft_datapack` do.

**`mcrs_minecraft_registries`, 14 entries:** `bevy.rs`, `builder.rs`, `declaration.rs`,
`diagnostics.rs`, `lib.rs`, `network.rs`, `origin.rs`, `refs.rs`, `registries.rs`,
`registry.rs`, `source.rs`, `tag_entry.rs`, `tags.rs`, `wire.rs`.

- `builder.rs` is `load.rs` without the file reader. It holds `RegistriesBuilder`, the trait and
  the types that only it names.
- `source.rs` holds `Source` and `Typed`. `declaration.rs` and `builder.rs` name them, so RFD 14,
  determination 9, gives them a file.
- `origin.rs` holds `Origin`. `registries.rs` and `builder.rs` name it.
- `tag_entry.rs` holds `TagEntry`. `mcrs_minecraft_block` uses that type, so it cannot follow the
  tag reader into the load crate.
- `text.rs`, `content_paths.rs`, `tag_file.rs`, `receive.rs` and `order.rs` are gone.
- `order.rs` holds two functions. `entry_file_order` has one user, the loader, and moves with it.
  `identifier_order` has two users after the cut, in two crates. It becomes a method of
  `ResourceLocation`, in the crate of that type.

**`mcrs_minecraft_registry_load`, 6 entries:** `lib.rs`, `content_paths.rs`, `load.rs`,
`load_error.rs`, `registry_additions.rs`, `tag_file.rs`.

- `load.rs` holds `load`, `load_packs`, the input type, the file routing and
  `entry_file_order`.
- `registry_additions.rs` holds `RegistryAdditions` and `insert_entry`. Both name `PackFiles`.
- `load_error.rs` holds `RegistryLoadError`, which leaves `mcrs_minecraft_game_registries`.
- The crate has the feature `bevy` for the one resource `RegistryAdditions`. The feature is off
  by default.
- Dependencies: `mcrs_minecraft_registries`, `mcrs_minecraft_datapack`,
  `mcrs_minecraft_resource`, `serde`.

**`mcrs_minecraft_registry_receive`, 2 entries:** `lib.rs`, `receive.rs`.

- `receive.rs` holds `Received`, `ReceivedTags`, `receive` and the input type.
- Dependencies: `mcrs_minecraft_registries`, `mcrs_minecraft_nbt`, `mcrs_minecraft_resource`.

### Fit with RFD 14

The cut has three parts. Determination 15 asks for a witness for each pair. Determination 13
lets an upper part pass when a production crate takes the lower part without it. Each row below
is a simulation of the graph after migration step 4.

| Pair | Witness | Count |
|-|-|-|
| The model without the load crate and without the receive crate | `mcrs_minecraft_biome`, `mcrs_minecraft_block`, `mcrs_minecraft_item` | 114 crates |
| The load crate without the receive crate | `mcrs_minecraft_engine_registries`, `mcrs_minecraft_engine_server`, `mcrs_minecraft_worldgen_builtin`, `mcrs_minecraft_server` | 17 crates, 15 of them outside `examples/` |
| The receive crate without the load crate | none: `mcrs_minecraft_client_world` depends on `mcrs_minecraft_engine_registries` | 0 |

One side of a pair is enough (determination 14). Each new crate has a production user: the load
crate has `mcrs_minecraft_engine_registries`, and the receive crate has
`mcrs_minecraft_client_world`.

**The pair of the two inputs has no witness while one crate calls both.** Today
`mcrs_minecraft_game_registries` calls `load` and `receive`. With that edge, the simulation finds
0 crates on each side. Migration step 4 removes the edge, and it is the step that removes the
line of `wide-directory`.

The serde support of a registry value is the attribute `#[data_value(registry = R)]` of
`mcrs_minecraft_data_value` (RFD 78).

### Items that become public

| Item of today | After |
|-|-|
| `Table`, `Kind`, `Erased`, `Codec`, `Names`, `TagTable`, `Registries::new`, `insert`, `table`, `table_mut`, `tables`, `Stage::ALL`, `MAX_ENTRIES` | stay `pub(crate)` |
| `Report`, `Filled`, `Diagnostic::entry`, `Diagnostics::with_report` | stay `pub(crate)`; only `builder.rs` uses them |
| `Declaration.kind` | the accessors `Declaration::content` and `Declaration::synced` |
| `Declaration.names` | stays private. `build` puts the fixed names first. An input reads them through `EntryTable`. |
| `Source` | public, with `Typed` in place of the boxed value |
| the lookups of `Names` that the tag reader uses | the view `EntryTable` |
| the previous `TagTable` that `number` reads | not public. The numbering is in `build`. |
| `pack_id` | ends. A diagnostic reads the id from `Origin`. |
| `entry_path` | a public function of `mcrs_minecraft_datapack`, the crate that owns the pack layout |
| `MissingRef`, `ResolveError::missing`, `ResolveError::missing_ref` | public in `mcrs_minecraft_resource` |

New public items of `mcrs_minecraft_registries`: `RegistriesBuilder`, `RegistryInput`, `Entry`,
`Source`, `Typed`, `EntryTable`, `TagFill`, `Coverage`, `Origin`, and the enum that
`Declaration::content` returns. That is 10 types and 2 accessors.

Public items that leave it: `Registries::load`, `reload`, `receive`, `stack` and `known_packs`,
and the moved `ContentPaths`, `Received`, `ReceivedTags`, `RegistryAdditions` and `insert_entry`.

### What this RFD does not change

The store keeps its `Arc`, `dyn Codec` and `dyn Any` (section "The rules that the store breaks
today"). The builder adds no such use, and no public signature of the builder names one. The two
public signatures that name one today end with `load` and `receive`. This RFD asks for no
allowance for the store. Its design is a defect that a separate RFD corrects (determination 6).

## Migration

Each step is one pull request. Each step deletes the path that it replaces.

1. **Step 1.** The moves of section "Step 1". Check: `<inverse>` of `mcrs_minecraft_text` does not
   list `mcrs_minecraft_registries`. The crate holds 16 entries after this step. The lint counts
   15, and the line of `wide-directory` is deleted in this step.
2. **The builder.** `RegistriesBuilder`, `RegistryInput`, `Origin` and the other types of
   section "The builder" are new. The numbering of tags moves into `build`.
   - This step is not a `refactor`. It adds invariant 12, and it changes three accessors.
   - The tests that call `origin`, `stack` or `known_packs` change with it:
     `data_pack_stack.rs` and `loaded_registries.rs` of `mcrs_minecraft_game_registries`,
     `timeline_pipeline.rs` and `loaded_registries.rs` of `mcrs_minecraft_engine_registries`, and
     `configuration_registries.rs` of `mcrs_minecraft_server`. Each other test stays as it is.
   - The step adds `builder.rs`, `source.rs` and `origin.rs` to the crate. Alone it brings the
     crate to 19 entries, and the lint counts 18. So the step lands in one commit with step 3.
3. **The load crate.** `mcrs_minecraft_registry_load` takes the files of section "Crate map".
   `add_loot_conditions` and `add_loot_tables` take `&mut Vec<Declaration>`. The four callers of
   `load_registries` make the builder and call `load_packs`. `load_registries` is deleted. The
   tests of the loader move with it.
   - Steps 2 and 3 are one commit. The load crate needs the trait of step 2, and the builder
     needs the loader out of the crate. In that commit `load.rs`, `content_paths.rs`,
     `tag_file.rs` and `order.rs` leave the crate. `builder.rs`, `source.rs`, `origin.rs` and
     `tag_entry.rs` enter it. `receive.rs` stays, and it implements the trait.
   - The crate holds 16 entries after the commit. The lint counts 15.
4. **The receive crate.** `mcrs_minecraft_registry_receive` takes `receive.rs`.
   `mcrs_minecraft_client_world` makes the builder and calls `receive`. `load_received` is
   deleted. Check: the three rows of section "Fit with RFD 14" on the real graph. The crate holds
   15 entries. The lint counts 14. The line of `wide-directory` was deleted in step 1.
5. **The model without the data pack crate.** After step 4 the model names two things of
   `mcrs_minecraft_datapack`: the JSON reader (`read_json`, `JsonError`) and the pack diagnostic
   (`PackDiagnostic`, `Level`). This step removes both names and the dependency. Check:
   `<inverse>` of `mcrs_minecraft_datapack` gives 51 crates. Open question 4 blocks this step
   only. The count of 15 does not depend on it.

Step 1 goes first: steps 1 and 2 both change `declaration.rs`, `registries.rs` and `load.rs`.
Step 1 can run beside the work of RFD 18.

The feature `test-support` of `mcrs_minecraft_game_registries` calls both constructors from
`src/test_registries.rs`. RFD 14, determination 19, moves that file out of `src/`. Until then the
feature reaches the two input crates through optional dependencies.

## Implementation of steps 2 to 4

Steps 2 to 4 are implemented. This section lists each place where the code differs from the text
above. The text above stays as the record of the design.

- `Registries::stack` and `known_packs` do not exist. `Loaded.stack` holds the pack stack. The new
  resource `SelectedPacks` in `mcrs_minecraft_engine_registries` serves `start_configuration`.
- `Origin` keeps one field, `known: bool`.
- `Typed` is in `mcrs_minecraft_datapack`.
- `mcrs_minecraft_registry_receive` depends on `mcrs_minecraft_datapack`, because it uses
  `ReadError`.
- `mcrs_minecraft_engine_registries` has the function `load_registries(source, additions)`. It
  makes the builder and calls `load_packs`.
- `receive` takes `known: Option<impl Fn>`.
- `mcrs_minecraft_client_world` has the error type `ReceiveError`.
- The test-support loaders are in `mcrs_minecraft_game_registries`.
- The receive tests are in the receive crate.
- The loot functions `add_*` still take `&mut RegistryAdditions`. So `mcrs_minecraft_loot_condition`
  and `mcrs_minecraft_loot_table` depend on the load crate. This is an open point for RFD 19.
  Registration by owner removes that dependency.
- The `tangle` line of `declaration` and `registries` is smaller than before, but it stays. The
  line is replaced by its own subset in `.deslop-please.allow`.

The witness table of section "Fit with RFD 14" has these entry counts after step 4.

| Crate | Entries | Lint count |
|-|-|-|
| `mcrs_minecraft_registry_load` | 7 | 7 |
| `mcrs_minecraft_registry_receive` | 2 | 2 |
| `mcrs_minecraft_registries` | 15 | 14 |

## Options not chosen

- **Free functions in a sibling crate, with the internals public.** About 40 items become
  public, and two crates keep the invariants of one value. Determination 3 rules it out.
- **A builder with `add_registry`, `add_entry`, `add_tag`, `set_origin` and `finish`.** It keeps
  the invariants. But it adds the wrong states that section "The builder" lists, and one check
  for each. The trait has no such state.
- **One crate for both inputs.** It passes against the model. But a server then builds the
  receive, and a client that has no local server builds the tag reader. The pair of the inputs
  has a witness, so the rule gives two crates.
- **A crate for `network.rs`.** `mcrs_minecraft_engine_registries` is its one user, and
  `mcrs_minecraft_worldgen_builtin` is a witness against the load crate. So the cut passes. It is
  not chosen, for three reasons. `NetworkSnapshot` builds no table. The cut removes no dependency
  from a user. The cut makes three more items public: the synced registries in order, the encode
  of one entry, and the kind of a registry.
- **`TagEntry` in the load crate.** `mcrs_minecraft_block` would then build the loader and the
  data pack crate.
- **New import paths for the moved traits in each user.** 87 crates name
  `mcrs_minecraft_registries` directly. The re-export changes none of them. Superseded: each user
  now imports `Resolve`, `Resolver`, `ResolveError` and `Namer` from `mcrs_minecraft_resource_id`,
  and `FromWire` and `WireNames` from `mcrs_minecraft_wire`, because a second path was a shim.
- **Deletion of `reload`.** It has no production caller. It stays, as `RegistriesBuilder::reload`,
  because this RFD moves constructors and removes none. Superseded: it is deleted (section "The
  builder").

## Settled questions

1. **Who gives the declaration list to the engine plugin and to `mcrs_minecraft_client_world`?**
   Settled by RFD 19 (determination 9).
2. **Does the redesign of the store come before the builder?** No. The builder comes first, with
   no new use of `Arc`, `dyn` and `Any` (determination 6).
3. **The home of `FromWire`, `WireNames`, `BlockStates` and `WireId`.** The existing crate
   `mcrs_minecraft_wire` (determination 7). No new crate is necessary.
5. **A tag that the input gives two times.** The later tag takes the name, as today
   (determination 8).
6. **The size of the crate between step 2 and step 4.** Steps 2 and 3 are one commit
   (determination 10).

## Open questions

4. **The shape of step 5.** Deferred to step 5. Two parts are open.
   - The JSON reader. The model decodes the JSON bytes of an entry, because only the declaration
     knows the value type. `read_json` is in the data pack crate. Which lower crate holds it?
   - The pack diagnostic. `Diagnostic::Pack` is a variant of a public enum, and
     `Diagnostic::level` returns a type of the data pack crate. Proposed: the load crate returns
     its own diagnostic that holds a pack diagnostic or a registry diagnostic, and `level` moves
     to it.

## What would reopen this

- The check of step 1 lists `mcrs_minecraft_registries` above `mcrs_minecraft_text`. Then a
  seventh impl or a macro path holds the edge, and step 1 is not complete.
- An input needs a crate-private item that section "Items that become public" does not list.
  Then the trait is too small, and the count of 10 types is wrong.
- The check of step 4 finds no production crate with the load crate and without the receive
  crate. Then the two inputs are one crate.
- A new file brings `mcrs_minecraft_registries` to 16 entries. The crate has no headroom. The cut
  of `network.rs` in section "Options not chosen" is the next one, and it has its witnesses.
- A measurement shows that the calls through `RegistryInput` slow the load. The trait is generic
  and adds no dynamic call, so the author expects no change.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it before
the maintainer makes the determination. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 14: The crate rule and the sub-group directories of a layer, determinations 3, 9 and 12 to
  19. `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 16: Generated registry identities for the loot key crate.
- RFD 18 (registry identities) and RFD 19 (registration by owner). Not written at the time of
  this RFD.
- `AGENTS.md`, sections "Layers", "The one rule that outranks the rest" and "Ownership, locks,
  dispatch and allocation".
- `crates/data/registry/mcrs_minecraft_registries/src/`: `load.rs`, `receive.rs`,
  `declaration.rs`, `registries.rs`, `refs.rs`, `wire.rs`, `text.rs`.
