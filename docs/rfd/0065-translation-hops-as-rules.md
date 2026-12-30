# RFD 65: Hops as rules over a shared engine

- Authors: andreypfau
- State: published
- Labels: protocol, translation, crates, refactor
- Supersedes: RFD 59, determination "One crate for each hop", for the engine part. RFD 61,
  section "Options not chosen", the rule that a hop crate depends only on a newer hop crate.
- Amends: RFD 62, Amendment 3, point 54: the content of `mcrs_minecraft_protocol_translation_rules`.
- Amended by: Amendment 1 of this RFD (the wire facts of each protocol version move to
  `mcrs_minecraft_protocol_layout`). Amendment 2 of this RFD (the hooks that hop 777 needs in
  step 4, and the command tree and the scratch buffers of step 4b). Amendment 3 of this RFD (the
  crate of the modifier arithmetic). Amendment 4 of this RFD (the generated tables of step 5).
  Amendments 5 to 12 of this RFD (one engine crate, no runtime completeness gate, a hop as a
  static table, the state of a hop, the scope of the engine, entity data, data versus rule, and
  one description of a packet). Amendment 13 of this RFD (the engine walks the leaves of a
  layout). Amendment 15 of this RFD (one NBT rule table for each hop). RFD 85 (a plan for a whole route, derived from the rules of its hops).

This RFD moves the mechanisms that the translation hops share out of the hop crates into two
engine crates. After the work, a hop crate holds only its rules, a thin dispatch and a table of
hooks. No hop crate depends on another hop crate. Read this RFD before you add a hop, or before
you move code between a hop crate and an engine crate.

Terms:

- **A hop** is the translation between two adjacent protocols, for example 777 to 776. Each hop
  is one crate `mcrs_minecraft_protocol_translation_77N`.
- **The engine** is the code that two or more hops run: the walks over item stacks, texts, NBT,
  chunks, entity data, particles and commands.
- **A walk** reads a body or a value through the field editor of RFD 62 and calls the rules of a
  hop at fixed points.
- **A hook** is a `fn` pointer that a hop gives to a walk.
- **A hook table** is a `static` of hooks of one hop, in the form of `StackRules`.

The maintainer decided these points on 2026-12-20:

1. The work happens as a series of `refactor` changes that change no behaviour. The goal is
   `cargo run -p xtask -- lint` with no finding outside the baseline.
2. No hop depends on another hop. Each hop depends only on the engine.
3. The engine is two crates, by the direction of their dependencies:
   `mcrs_minecraft_protocol_translation_rules` depends on
   `mcrs_minecraft_protocol_translation_stack`, and the stack crate depends on the core and on
   `mcrs_minecraft_item_shape`.
4. A hop is its rules, a thin dispatch and a `static` hook table of `fn` pointers. It has no
   `dyn` and no trait.
5. The packet layout constants stay in the hop code. Amendment 1 narrows this point: a wire fact
   that a shared walk reads lives in `mcrs_minecraft_protocol_layout`. The generator emits only what existing data
   gives.
6. The generator emits `registry_ids` once for each version, in the core beside `core::ids`. It
   names the engine types, not the types of hop 776.
7. The arithmetic of the environment attribute modifiers moves to a new `no_std` crate below
   `mcrs_minecraft_environment_attribute`, after a ruling of the specification author.
8. Hop 777 also moves onto the engine. The same step removes the allocations on the warm paths
   that no test covers, and extends the allocation tests.
9. The order of the steps is the order of section "Migration".

The text marks each other choice as "proposed". The agent made these choices:

- the number of this RFD (63 was taken when the work started);
- the directory of the stack crate;
- the text hook of `StackRules`;
- the module map of the stack crate and the names of its items;
- the home of the allocation tests of the stack crate.

## Problem

Six hop crates exist, 772 to 777. Each one re-states the same mechanisms with its own rules
mixed in. Hop 776 is the engine of 772 to 775 in fact, and 775, 774 and 773 also serve as
libraries. Hop 777 cannot use 776, because RFD 61 lets a hop use only a newer hop. So 777 holds a
second copy of each mechanism.

The cost shows in three places:

- **Coupling.** A hop crate makes items public only for another hop. RFD 51 names this a signal
  for a merge, so the engine is in the wrong crate.
- **Copies.** A fix to a mechanism must go into each copy. The hover callback of RFD 62,
  Amendment 3, went into six crates.
- **Wire facts by coincidence.** Some walks of 776 carry facts of the 776 or 777 wire. An older hop
  uses them, and they are correct only while the older versions keep the same values. Examples:
  the serializer table of the entity data walk, the fixed sizes of two particle options, the
  argument ids of the command walk and the fixed tail of a merchant offer.

## What is known

Measurements on branch `version_1.21.8` at commit `96f2810f09`. The commands run in
`crates/data/protocol/`.

| Fact | Value | Command |
|---|---|---|
| hand-written lines in `src/` of 772, 773, 774, 775, 776, 777 | 2895, 2799, 2503, 2404, 4785, 3199 (sum 18 585) | `cat mcrs_minecraft_protocol_translation_77N/src/*.rs \| wc -l` |
| entries in `src/` of the same hops | 16, 18, 12, 15, 14, 8 | `ls mcrs_minecraft_protocol_translation_77N/src \| wc -l` |
| `use` lines of another hop in `src/` of 772 to 777 | 16, 15, 13, 13, 0, 0 | `grep -h mcrs_minecraft_protocol_translation_77 …/src/*.rs \| wc -l` |
| `pub use` lines in `lib.rs` of 776 | 26 | `grep -c '^pub use' …_776/src/lib.rs` |
| generated lines in `generated/tables.rs` of all hops | 23 497 | `cat …_77*/generated/tables.rs \| wc -l` |
| of them, the lines of `registry_ids` | 18 883 | `awk '/pub mod registry_ids/,0'` over each file |
| copies of the item packet dispatch `items.rs` | 4 (772 to 775), 108 or 109 lines each | `grep -c "" …_77[2-5]/src/items.rs` |
| entries in `crates/data/protocol/` | 15 | `ls crates/data/protocol \| wc -l` |

A read of the hops at function level gives these estimates. The error is about 10 %.

- About 12 % of the hand-written lines are layout: head sizes, option sizes, serializer tables
  and dispatch arms that only rename a packet id.
- About 39 % are mechanism: a walk that is the same in each hop, modulo data. About 5800 of these
  lines can move to an engine of about 2500 lines.
- About 42 % are rules of a specification. The hop keeps them.
- `registry_ids` of each hop holds the ids of two versions. So each of the versions 773 to 777
  is emitted twice, about 9400 lines.
- 776 exports 21 items to 772 to 775. 775 exports 6, 774 exports 1 and 773 exports 2.
- No data source holds the packet field layout of a version. The reports of the game hold names
  and registries only. The two layout tables of `mcrs_minecraft_protocol_layout` are
  hand-written and cover about 72 of about 250 packets.

## Determination

### The engine crates

**`mcrs_minecraft_protocol_translation_stack`** (layer 4, `#![no_std]` with `alloc`). It holds
the walks over item stacks:

| Module (proposed) | What it holds |
|---|---|
| `splice` | `Stacks`, `StackForm`, `StackSplice`, `splice_stack`, `splice_required` |
| `stack_rules` | the hook table `StackRules` and its hook types, `TagForm`, `AdvancementPosition` |
| `slot_display` | the slot display walk of the protocols from 775, and the walk of the protocols up to 774 |
| `item_packets` | the walks of the item packets: advancements, equipment, container content, merchant offers, recipes, the recipe book and a recipe display, and the dispatch of these packets by the packet ids of a hop |
| `default_patch` | the default patch of a target: `DefaultPatch`, `DefaultValue`, `Defaults`, `RemovedDefault`, `RemovedItems` |

The saved NBT walks of 772 and 773 stay in the hops. They share only two small types, and each
branch of the walks differs between the hops (section "What would reopen this", point 2).
(Superseded by Amendment 15.)

- **Reason.** Row "Several crates share a contract" of RFD 51. Five hop crates that exist use
  the walk. The walk keeps its invariants without the code of a hop: the lazy splice, the counts
  of the default patch and no allocation on a warm path.
- **Reason against a merge into the rules crate.** The rules crate has 8 entries, and step 3
  gives it 6 more. The stack walks add 5 or 6. A merge thus gives more than 15 entries, and RFD
  51, section "The signals for a merge", then asks for a new cut by capability.
- **Directory (proposed).** `crates/data/stack/`, beside `mcrs_minecraft_item_shape`.
  `crates/data/protocol/` holds 15 entries, and a 16th fails the check `wide-directory`.
  `crates/data/stack/` holds 8 crates of the item stack. The crate walks item stacks over their
  shapes, so it fits there by concept.

**`mcrs_minecraft_protocol_translation_rules`** (layer 4, `#![no_std]` with `alloc`). It keeps
the modules of RFD 62, Amendment 3, point 54, with the walks over text and hovers. Step 3 adds
the walks over chunk sections, block entity data, entity data and particles, the command tree,
`award_stats`, a sound holder and the claims of a container click. A walk that reads a wire fact
of one version takes the table of that version as an argument (Amendment 1).

- **The NBT key walks stay in the hops.** The walks of 772 to 776 differ in each branch: the
  count of a degraded sound, the walk of a list, the hint of a preferred form and the retained
  lock of 773. A hook table for them needs a hook for nearly each branch (section "What would
  reopen this", point 2). (Superseded by Amendment 15.)
- **`award_stats` has two forms.** The form of 773 checks the round trip and remaps the custom
  stats. The form of 775 merges duplicate entries and keeps the custom stats. The rules crate
  holds each form as one function. The form of 776 stays in hop 776.

- **Reason.** Row "Several crates share a contract" of RFD 51, as in point 54: the six hop crates
  use the moved items. The witness of row 1 of point 54 also holds. The top crate with no hop
  feature compiles neither engine crate.
- **Direction.** The walks over entity data and particles call a stack walk. So the rules crate
  depends on the stack crate, and never the reverse.

**The core** stays as RFD 62, Amendment 3, leaves it. It gets `registry_ids` (point 6).

### The hook table

A hop gives its rules to a walk in a `static` of `fn` pointers. `StackRules` is the model:

```rust
pub struct StackRules {
    pub stack: StackWalk,
    pub template: StackWalk,
    pub required: RequiredWalk,
    pub slot_display: SlotDisplayWalk,
    pub component: fn(&Remaps, u32) -> Option<u32>,
    pub tags: TagForm,
    pub advancement: AdvancementPosition,
    pub text: TextWalk,
}
```

- A field is a `fn` pointer, an enum that names a form, or a `&'static` table. A walk that takes
  a closure for one call takes `impl FnOnce`.
- **The text hook (proposed).** Before this RFD, the field `hovers` held a `&'static Hovers` of
  the rules crate. The stack crate cannot name `Hovers`, because the rules crate depends on the
  stack crate. The field `text: TextWalk` replaces it. `TextWalk` is
  `for<'a> fn(&mut Editor<'a, '_>, &Part<'a, ()>) -> Result<u64, TranslateError>`. Each hop sets
  it to the `text` method of its own `Hovers`. `StackSplice::text` takes the same walk as an
  `impl FnOnce`. The walk and its result do not change.
- A hop keeps the hooks of a walk in the module that calls the walk. A hop does not get a
  separate `rules.rs`, because most walks of step 3 take one hook or one `fn` pointer.
- **The item packet table.** `StackRules` gets the field `items: ItemPackets`, the packet ids of
  the item packets in the source and in the target protocol. One walk of the stack crate
  dispatches these packets for each hop from 772 to 776. The four copies of `items.rs` go away.

### What stays in each hop

- the rules of the specification of the hop (`docs/spec/translation-77N.md`);
- the dispatch of `hop.rs`, `clientbound.rs`, `configuration.rs`, `chunk.rs` and
  `serverbound.rs`, which calls the rules of the hop;
- the hook tables, for example `RULES_776`;
- the adapter `Splice` of the item shape walker, with the special components of the hop;
- the entry points of each stack walk of the hop (`down`, `template_down`, `up`, `required`),
  because each one names the shape tables and the default patch of the hop;
- the packet layout constants that only the hop reads (point 5 and Amendment 1);
- `data.rs` with the generated tables of the hop.

The items of a hop are `pub(crate)`, except the entry points of the top crate and the items that
the integration tests of the same crate use. No item of a hop is `pub` for another hop.

### The other points

- **The generator (point 6).** `tools/mcrs_minecraft_translation_generator` writes the
  default patch rows and the removed defaults with `use mcrs_minecraft_protocol_translation_stack`.
  Later it writes `registry_ids` once per version into the core, and the hops import it from
  there.
- **The modifier arithmetic (point 7).** The new crate holds the operation enum and the
  arithmetic on plain `f32`, `bool`, `[f32; 3]`, `[f32; 4]` and slices. Hop 773 and
  `mcrs_minecraft_environment_attribute` use it. The fold over NBT layers stays in hop 773. The
  two copies of today differ in five points, for example the sign of a zero in `minimum` and
  `maximum`. The specification author rules on these points first.
- **Hop 777 (point 8).** Hop 777 drops its second stack walk, its third particle walk, its second
  entity data walk and its third command walk. It uses the engine.

## Migration

1. This RFD.
2. The stack walks move to the stack crate. Hops 772 to 776 import them from there. The old paths
   are deleted, with no re-export.
3. The other walks move to the rules crate, and hops 772 to 776 run on the engine. The cross-hop
   dependencies end here.
   - 3b. The wire facts of each version move to `mcrs_minecraft_protocol_layout` (Amendment 1).
4. Hop 777 moves onto the engine, and the uncovered allocations go away: a `Vec` for each required
   stack in the stack walk of 777, two `Vec` values for each chunk in the biome resample of 777,
   and the `Vec` of `award_stats` of 775.
   - 4b. The command tree of 777 moves onto the shared walk (Amendment 2, point 7). The biome
     cache of 777 and the entries of `award_stats_round_trip` use buffers of the session.
5. The generator emits `registry_ids` once per version in the core.
6. The modifier arithmetic moves, after the ruling of the specification.

After step 2, hops 772 to 775 still depend on newer hops for the walks of step 3. The rule "no
hop depends on another hop" holds after step 3. Each step is one or more `refactor` commits.

## Gates

Each step passes these gates before its commit:

- `cargo run -p xtask -- commit`.
- `cargo nextest run -p <crate>` for each crate whose logic changed. A pure move needs only
  `cargo check --tests --all-features` for the touched crates.
- The allocation tests stay green. The cases of the top crate (`tests/it/allocation.rs`, a chain
  case for each hop) run after each step.
- The allocation cases of a warm container slot and of a warm trade list with a required
  component run through the entry points of hop 776. So they live in the tests of hop 776
  (proposed), beside the cases of a chunk, entity data and a chat. The stack crate has no
  dev-dependency on a hop.
- Step 4 adds an allocation case for each allocation that it removes.
- A live smoke test after steps 3 and 4: a client of the oldest compiled protocol joins the
  server, opens a container and reads a chat message.

## Options not chosen

- **One engine crate.** The stack walks and the other walks in one crate give more than 15
  entries. RFD 51 then asks for a cut by capability, and the direction of the calls (a walk of
  entity data calls a stack walk) gives the cut.
- **A trait for the rules of a hop.** The rules of CLAUDE.md forbid `dyn`. A trait for a generic
  bound has one implementation for each hop and adds no value beside the cut. The `static` table
  of `fn` pointers exists already in `StackRules` and keeps the code monomorphic.
- **A layout JSON for each hop.** No data source gives the field layout of a packet, so a
  specification author must write about 600 lines of JSON for about 900 lines of constants. The
  constants do not change after a hop ships. That is the step with the lowest return.
- **Hop 776 as a library.** This is the state before this RFD. 777 cannot use it, the hops make
  items public for each other, and the walks carry wire facts of 776 and 777.
- **The stack crate in `crates/data/protocol/`.** The directory then has 16 entries.

## What would reopen this

- A hop below 772. If 772 stays the last hop, the copies stop growing, and the return of this
  work is the removal of the copies that exist.
- A walk whose hook table needs a hook for nearly each field. Then the hop and the walk are one
  concept, and the walk belongs in the hop.
- A measurement that shows that a call through a hook costs more on a warm path than the inline
  code.

## Objections

The agent wrote these objections. A review pass by a second agent has not run.

- **Each user takes the two engine crates together.** RFD 51 names this a signal for a merge.
  The split stands on the row "Several crates share a contract", on the direction of the calls
  and on the limit of 15 entries. It stands.
- **The text hook exists only for the cut.** RFD 51 names an abstraction that has no value beside
  the cut a signal for a merge. The hook replaces one field of a table that exists, with the same
  call. The alternative is a stack crate that depends on the rules crate, against point 3. It
  stands.
- **The item packet walks carry layout constants.** The advancement position, the merchant tail
  and the flag of more equipment are facts of the wire. Point 5 keeps the layout in the hops. The
  walks keep these constants because each hop from 772 to 776 has the same values. A hop with a
  different value gets a hook. It stands.
- **The stack walks have no allocation test in the stack crate.** The cases run through hop 776,
  so a change to the stack crate needs a run of the tests of hop 776. The alternative is a test
  hook table in the stack crate that copies part of hop 776. It stands until a test hop exists.

## Amendment 1

The maintainer decided on 2026-12-20 that the wire facts of one protocol version get one home.
The agent proposes the form of the tables, their names and their modules. Each point that says
"proposed" waits for a ruling.

### Problem

After step 3, the facts about the wire of one version have no home.

- Each hop holds the option forms of the particles of its source version in `particle.rs`. Thus
  the table of hop 773 describes 774, and the table of hop 774 describes 775. The two tables
  differ in a few lines.
- The entity data walk of the rules crate holds the serializer table of 775. The table is also
  correct for 776 and 777, by coincidence. Hop 777 holds a copy of the table of 778.
- `serializer_774` is in the rules crate, which is not specific to a version.
- The head size of the packet of level particles is in the rules crate.

### Determination

1. **Home.** The wire facts of a version live in `mcrs_minecraft_protocol_layout`, in the module
   `layout_77N` of that version. A table set holds the facts that a shared walk reads: the
   option form of each particle type, the entity data serializer table and the head sizes.
2. **Use.** A hop names the tables of the versions that its walks read. A shared walk of the
   rules crate takes the table as an argument. Today each walk reads the source version. A rule
   that compares the source form with the target form names the table of the target too.
3. **The particle table (proposed).** `ParticleTable` holds a row for each particle type with
   options. A row holds the particle type id of that version and a `ParticleOptions`. A particle
   type with no row has no options. `ParticleOptions` names the form: a block state, an item
   stack, a fixed size, a var-int, a vibration or a trail. The tables of 773 to 778 exist. No walk
   reads the options of 772.
4. **The keys (proposed).** The ids in the particle table are literal numbers. The named ids are
   generated into each hop, and step 5 moves them into the core. The layout crate depends on
   neither. An agent writes the rows with a script over `registries.json` of the version, and
   checks them against the hops.
5. **Entity data (proposed).** `EntityDataValue` and `IdValue` move to the layout crate.
   `ENTITY_DATA_775` holds the 43 serializers of 775. `ENTITY_DATA_776` and `ENTITY_DATA_777` name
   the same table, because the lists are equal. `ENTITY_DATA_778` holds the 44 serializers of 778.
   Hops 772 and 773 map a serializer id to the numbering of 775, and then read `ENTITY_DATA_775`.
6. **`serializer_774`.** It moves to `layout_774` with no change. It is not the table of one
   version: it gives the 774 id of each serializer id of 775.
7. **Head sizes (proposed).** `LEVEL_PARTICLES_HEAD_773` to `LEVEL_PARTICLES_HEAD_776` give the
   head size of the packet of level particles. In 777 and 778 the particle comes first, so these
   versions have no head size. The other constants of the shared walks stay in the walks: the
   position size of `add_entity`, the tail of a merchant offer, the advancement position and the
   argument ids of the command walk of 772 to 776. A later step moves each one when a version has
   a different value. The argument ids of 778 are different, so `COMMAND_ARGUMENTS_778` in
   `layout_778` gives the property form of each parser id of 778 (Amendment 2, point 7).
8. **Rules stay in the hop.** A particle rule of a specification stays in the hop, in the module
   that holds the rule. Examples are the removed options in 772, the removed geyser options in
   775 and the poplar leaves in 776. Hops 773 and 774 have no particle rule, so their
   `particle.rs` goes.
9. **Hop 777.** Hop 777 reads the particle table and the entity data table of 778 in its own
   walks. Step 4 moves these walks onto the engine.

### Direction

The rules crate and the hops depend on the layout crate. The layout crate has no normal
dependency on a translation crate. Its integration tests have a dev-dependency on the core and on
hop 776. Cargo permits this cycle, because it exists only for the tests, and it exists before
this amendment.

### RFD 51

The layout crate holds "the byte layout of each packet of a protocol schema". A particle option
form, a serializer table and a head size are a byte layout of packets of one schema. Thus the
facts fit the capability of the crate. The row "Several crates share a contract" holds: the rules
crate and the hops 772 to 777 read the tables.

### Objections

- **Two lists of entity data in one crate.** `layout_772` and `layout_778` describe the entity
  data values as `Layout`. The serializer tables of this amendment describe the same lists for
  the walks. `Layout` has no form for a block state, a profile or a particle, so a walk cannot
  read it. Amendment 4 resolves this objection for 778.
- **Literal ids.** The rows copy ids that the generator derives. A change of a registry thus
  needs a change of a row. Amendment 4 resolves this objection.

## Amendment 2

Step 4 moves hop 777 onto the engine. The walks of 777 differ from the engine in a few points.
This amendment records each point, and the hook or the parameter that keeps the behaviour of
777. The agent proposes the names. Each name waits for a ruling.

### Determination

1. **Tags of a slot display.** `TagForm::KeptHolderSet` keeps the holder set of a tag display
   and maps each item id in it. Hops 772 to 775 read a tag name, and hop 776 changes the holder
   set to a composite display. Hop 777 keeps the form of 778.
2. **Position of an advancement.** `AdvancementPosition::KeptAfterRequirements` reads the
   position after the requirements and does not move it. Source and target of hop 777 have the
   same layout.
3. **Biomes of a chunk section.** `map_sections_with` takes the walk of the biome container of
   each section as a closure. `map_sections` calls it with `copy_biomes`. Hop 777 gives the
   resample of its specification. The caller gives the output buffer, and hop 777 gives the
   scratch buffer of the session. The resample unpacks a biome container of 778 through
   `WireContainer::unpack` of `mcrs_minecraft_chunk`. That function reads the packed words
   from the input bytes and allocates no `Vec`. Thus a chunk of 777 with no hashed seed
   allocates nothing.
4. **Statistics.** `award_stats_merged` takes a scratch buffer of the caller and a hook that
   maps a custom statistic. Hops 774 and 775 keep the id. Hop 776 gives its remap of the custom
   statistics and its substitution of one statistic. Thus the walk of 776 goes, and no hop
   allocates a `Vec` for this packet. `award_stats_round_trip` of 772 and 773 also writes its
   entries into the scratch buffer of the session, in the order of the input, with no merge.
   Hop 777 keeps its own walk, because it edits the entries in place and keeps their order.
5. **Unknown particle type.** The particle walk of 777 returns a malformed error for a particle
   id that has no particle type of 778. The walks of 772 to 776 do not check this. Hop 777 keeps
   the check in the closure that it gives to `map_particle_with`.
6. **Error kind.** The engine reports a negative item id or a negative component id in a
   hashed stack, and a bad item id in a merchant cost, as a malformed body. The walks of 777
   reported a malformed stack. Only the text of the error changes. The frame fails in both cases.
7. **The command tree.** Hop 777 runs `command_nodes` of the rules crate, and its own walk goes.
   The walk takes `NodeChecks`, a parser hook and a suggestions hook. Hops 772 to 776 give
   `NodeChecks::Lenient` and `suggestion_name`, which reads a suggestion as a name. Hop 777 gives
   `NodeChecks::Strict`. A strict walk reports a malformed body for a negative count, a node kind
   3, a name that is not UTF-8, and bytes after the index of the root. It reads suggestions only
   on an argument node, and it clears the flag bits that 777 does not define. The parser hook of
   777 reads the properties through `argument_value` and `COMMAND_ARGUMENTS_778`. It writes the
   canonical byte of a range flag, an entity flag and a bool, and the full name of a registry. The
   suggestions hook of 777 reads the id of 778 and writes the name of 777. Two differences
   remain, and only malformed input shows them:
   - A var-int with more bytes than its value needs stays as it is. The walk of 777 wrote it again
     in its short form.
   - In one node, an id with no mapping now fails before malformed suggestions. The walk of 777
     reported the malformed body. The frame fails in both cases.
8. **Block entities (proposed, waits for a ruling).** Hop 777 has no walk of block entities,
   so it has nothing to move.

### The biome cache

The biome resample of 777 reads `fiddles`, a `FiddleCache` in `SessionState` of the core crate.
`FiddleCache::begin` resizes the buffers of the cache only on the first chunk of the session.
Thus a warm chunk with a hashed seed allocates nothing, and a warm packet of chunk biomes also
allocates nothing.

## Amendment 3

Step 6 moves the modifier arithmetic (point 7). The specification author ruled on the five points
in `environment-attributes.md` and in `translation-773.md`, TR773-CFG-009. This amendment names the
crate and its content.

### Determination

**`mcrs_minecraft_environment_modifier`** (layer 4, `#![no_std]`, no `alloc`). The directory is
`crates/data/world/`, beside `mcrs_minecraft_environment_attribute`. The directory then holds 13
entries. No crate in `docs/crates.md` holds this contract with no registry and no NBT.

| Module | What it holds |
|---|---|
| `operation` | the enum `Operation` of the 16 modifier ids, its name, its read from a name, and the arithmetic of each modifier on `f32`, `i32`, `bool`, `[f32; 3]` and `[f32; 4]` (ENVA-MOD-002 to ENVA-MOD-007) |
| `blend` | the modifiers that take no `Operation` value: the float `alpha_blend`, the colour `alpha_blend`, the `argb_color` `multiply` and `blend_to_gray` |
| `bounds` | `Bounds`, the range of an attribute: the range check on read, the unit check of an argument and sanitize (ENVA-TYPE-004, ENVA-MOD-001) |
| `number` | `Number`, a numeric tag as a plain value, and its read as a float, an integer and a boolean (ENVA-MAP-002, items 1, 3 and 6) |
| `color` | a channel from a byte and a byte from a channel, the channels of a packed colour, and the hex forms of ENVA-TYPE-002 and ENVA-TYPE-003 |

- **Dependencies.** `mcrs_minecraft_numeric` for `lerp`, `min_f32` and `max_f32`, and
  `mcrs_minecraft_wire` for `Hex`. No registry, no NBT and no `std` item.
- **Direction.** `mcrs_minecraft_environment_attribute` and hop 773 depend on the new crate. The
  new crate depends on no environment crate and on no translation crate.
- **What stays on each side.** Each side matches its own tags to the plain values of the new
  crate. The server crate keeps `AttributeValue`, `Argument`, the read of a value and the
  structured values. Hop 773 keeps the read of an entry of a body and the fold over the layers of
  TR773-CFG-009. `append` and `overlay` stay on each side, because each side owns the list type.
- **`Operation` moves.** The enum leaves `mcrs_minecraft_environment_attribute`, with no re-export.
  The orphan rule then forbids `FromStr` and the inherent methods that name `AttributeValue`. The
  server crate gives these as `ArgumentKind::of`, `Argument::apply` and `Argument::interpolate`.
  Each user of `Operation` imports it from the new crate.
- **RFD 51.** Row "Several crates share a contract": the server crate and hop 773 apply the same
  arithmetic. The cut also keeps `mcrs_minecraft_registries` and the `std` items of the server
  crate out of hop 773.

### Objections

- **The crate is small.** RFD 51 names a crate with one user a signal for a merge. The crate has
  two users, and a merge into either one gives the other a dependency that it must not have. It
  stands.

## Amendment 4

Step 5 generates the tables that the data of `assets/mcrs/protocol_translation/` gives. The
maintainer decided points 5 and 6 on 2026-12-20. This amendment records how step 5 applies them.

### Determination

1. **`registry_ids` in the core.** The generator writes `registry_ids` once, into
   `generated/registry_ids.rs` of the core. The file holds one module `vNNN` for each version.
   `data.rs` includes it as `registry_ids`, beside `ids`. The core `src/` gets no new entry. Each
   hop imports the ids from the core. No hop re-exports them. Each module `vNNN` also holds
   `keys`, which gives the keys of a `NameTable` of that version. The saved stack walks of hops
   772 and 773 use it, so the two hops do not repeat one lookup.
   A later change moved the file to the layout crate, so that `Layouts` reads the keys itself.
2. **The particle tables.** The generator writes `PARTICLES_773` to `PARTICLES_778` into
   `generated/particles.rs` of the layout crate. The input is a hand-written table in the
   generator: the name of each particle type with options, its option form and the first version
   that has it. The generator reads the id of each name from `registries.json` of each version. A
   name that a version does not have fails the run. A table that is equal to the table of the
   version before it names that table.
3. **The command argument tables.** The generator writes one command argument table for each
   protocol, in the same way. `Layouts::command_arguments` names the table of a protocol. The count
   of a table is the count of `minecraft:command_argument_type` of that protocol.
4. **Why the generator resolves the names.** The alternative keys the hand rows by the named ids
   of `registry_ids`. The layout crate then depends on the core, which is a translation crate.
   The layout crate must have no normal dependency on a translation crate (Amendment 1,
   "Direction"). A second copy of the particle ids in the layout crate breaks point 1. Thus the
   option forms move from `layout_77N` into the generator, and the tables that the walks read stay
   in the layout crate.
5. **Entity data.** The serializer tables stay hand-written. No file of the data gives the
   serializers. `EntityDataValue` gets the form `Bool`, so that a table keeps the check of a bool.
   `Layout` gets the form `EntityData(EntityDataTable)`. The walker reads the serializer id and
   walks the value of that id in the table. `layout_778` then describes the entity data of 778
   with `ENTITY_DATA_778`, and its second list goes. `layout_772` keeps its `Layout` list, because
   no walk reads a serializer table of 772.
6. **Item packets.** The generator writes `ITEM_PACKETS` of type `ItemPackets` into each hop from
   772 to 777. Each id is a named packet id of the two versions in the `packet_ids` module of the clientbound and serverbound crates, so the ids stay
   in one place.
7. **Source-only lists.** The generator writes a source-only list when the list is exactly the
   keys of one or more registries of the source version that the target version does not have.
   These lists are the source-only components and types of 773, the source-only attributes and
   test environments of 774, the source-only attributes of 776, and the source-only components and
   attributes of 777. Each other hand list is a subset that a rule of the specification selects.
   It stays in the hop.

### Objections

- **The option forms leave `layout_77N`.** Amendment 1, point 1, puts the wire facts of a version
  in the layout crate. The generated tables are in the layout crate, but the hand input is in
  the generator. The alternative costs a dependency or a copy of the ids. It stands.

## Amendment 5

The maintainer decided on 2026-12-20, after a review of the built code, that the two engine
crates merge. This amendment replaces point 3 of the determination, section "The engine crates"
(the stack crate, its table of modules and its directory), and the paragraph "Direction" of the
rules crate.

### Determination

1. **One engine crate.** `mcrs_minecraft_protocol_translation_stack` merges into
   `mcrs_minecraft_protocol_translation_rules`. The stack crate goes. No re-export of the old
   path stays.
2. **Modules.** The crate splits by what a walk reads: `stack`, `text`, `chunk`, `commands`,
   `particles` and `entity_data`. A module `dispatch` holds the skeleton of Amendment 7. The
   rules `src/` stays flat.
3. **Graph.** The hops depend on the rules crate. The rules crate depends on the core, on
   `mcrs_minecraft_protocol_layout` and on `mcrs_minecraft_item_shape`. No hop depends on
   another hop.

### Reason

The cut rested on one import: the particle walk of the rules crate uses `Stacks`. No user takes
one of the two crates without the other. RFD 2, "Independent capabilities, cohesive
implementation", asks for one cohesive crate here. RFD 51 needs a reason for a cut, and the
reason does not exist.

## Amendment 6

The maintainer decided on 2026-12-20 that a hop has one way to be "not ready". This amendment
replaces each runtime gate of completeness: the function `complete()`, the constant
`HOP_COMPLETE`, and `with_incomplete_routes` and `admit_incomplete`. It also replaces the server
setting `incomplete_translation` that RFD 59, section "Features", states.

### Determination

1. **Removal.** The code removes `complete()`, `HOP_COMPLETE`, `with_incomplete_routes` and
   `admit_incomplete`.
2. **The feature is the gate.** A hop that is not finished is not in the default build. Its cargo
   feature `oldest-77N` is off.
3. **A default feature means complete.** A hop in a default feature has a rule for each packet
   of its manifest.
4. **The generator checks.** The generator checks completeness when it builds the tables. It
   fails the generation when a hop in a default feature has a packet with no rule.

### Reason

RFD 2, "One way to do one thing". A feature and a runtime flag said the same fact in two places.

## Amendment 7

The maintainer decided on 2026-12-20 that a hop is data and the engine owns the skeleton. This
amendment replaces section "The hook table" in the part that gives each hop its own dispatch, and
the list in section "What stays in each hop". It also replaces the sentence of the introduction
that a hop holds "a thin dispatch".

### Determination

1. **A hop is a static table.** A hop declares `static HOP: Hop<S>`, where `S` is the state type
   of the hop (Amendment 8). The table holds:
   - the profile of the hop;
   - the session packets;
   - the rows of text packets: `(phase, source id, target id, TextPacket)`;
   - the hover rules that the text rewrite of the hop applies;
   - the stack specification: the down shapes, the up shapes, the defaults and the hooks;
   - the subset lists that the specification chooses (Amendment 11);
   - the hooks: `(phase, source packet id, fn)`, only for a packet whose layout or content
     changes.
2. **The engine owns the skeleton.** The rules crate holds `down`, `up`, `session_down`,
   `login_down`, the item packets, the text rewrite, the registry data and the tags. A hop
   writes none of these.
3. **Fixed order for each packet.** The engine runs the hook of the hop for that
   `(phase, id)`, if one exists. Then it runs the shared walks. A packet with no hook is only
   renumbered by name through its `Plan`.
4. **At most one hook for each `(phase, id)`.** A second row for the same key is an error when
   the table is built.
5. **Hooks are `fn` pointers.** The skeleton uses no trait and no `dyn`.

### Corrections after the move of hops 777 and 776

The move of the first two hops showed four facts that points 1 to 3 do not state. These
points complete them.

6. **Two directions.** A clientbound id and a serverbound id can be equal. The table holds
   one set of hooks for the down direction and one set for the up direction.
7. **The hook signature.** A hook is `fn(&mut Ctx<S>, Frame) -> Result<Handled, TranslateError>`.
   The enum `Handled` has three values. The value `Done` tells that the hook wrote the packet or
   dropped it. The value `Unchanged` tells that the hook owns the rewrite and found no change, so
   the engine passes the frame. The value `Pass` tells that the engine continues with the next
   step. A hook that only reads the packet returns `Pass`. Examples are the dimension facts of the login and the
   entity removals.
8. **A phase hook.** Some rules apply to each packet of a phase. Hop 777 releases its held
   registry data before each configuration packet. Hop 774 forgets the last interaction
   before each play packet that is not `interact`. Each set of hooks holds at most one phase hook for each phase. The engine
   runs it before the packet hook. When the phase hook wrote records and no later step writes
   the packet, the engine copies the renumbered packet after the records.
9. **The order for each packet.** The engine runs these steps in this order, and stops at the
   first step that writes:
   1. the phase hook of the direction, if one exists;
   2. the packet hook for `(phase, id)`, if one exists;
   3. in the down direction, the item packet walk of the play phase;
   4. in the down direction, the text row for `(phase, id)`;
   5. the renumber by name through the `Plan`. A packet with no target id is a counted drop.
   A text row, an item packet and a hook of one hop do not share a key, so the order of steps
   3 and 4 does not change a result.
10. **The login phase.** The login phase has no `Plan`. The rewrite of the login disconnect is
    a text row with the phase `Login`. The engine has no separate login step.
11. **One down function.** The chain sends a session packet to the writer copy. The writer copy
    runs the same steps as the queue copy. So `session_down` and `down` are one function of
    the engine.

## Amendment 8

The maintainer decided on 2026-12-20 that the state of a hop belongs to the hop. This amendment
replaces the rule that the hops share one `SessionState` for the facts that only one hop reads.

### Determination

1. **State leaves the core.** State that only one hop reads leaves `SessionState` of the core.
   Examples are the NPCs, the player rotation, the anger, the world clock and the interact-at
   fact, and the fields of hops 773, 776 and 777.
2. **The hop declares `S`.** A hook takes `&mut Ctx<S>` (Amendment 7, point 7). `Ctx` lends the
   context of the hop, the shared session, the state of the hop and the records.
3. **The chain holds one field for each compiled hop.** `mcrs_minecraft_protocol_translation`
   holds one state field for each hop that the build compiles. It dispatches on its enum `Hop`
   with a `match`.
4. **The core stays shared.** The core keeps only the facts that two or more hops read. It
   names no hop.

## Amendment 9

The maintainer decided on 2026-12-20 how a reviewer decides where an item lives. This amendment
adds a rule. It replaces no point.

### Determination

An item of the engine has two or more hops as users. An item with one hop as its user lives in
that hop. A reviewer checks this for each item that a change adds to the engine, and for each
item that a change leaves with one user.

## Amendment 10

The maintainer decided on 2026-12-20 that entity data has one representation. This amendment
replaces point 5 of Amendment 1 and point 5 of Amendment 4 in the part that keeps two models, and
it replaces the walk of 772 that reads the entity data by another path.

### Determination

1. **One table for each version.** The entity data of every version, 772 included, uses the
   serializer table `EntityDataTable`.
2. **No second list.** A `Layout` list of the entity data values does not exist beside the
   table. `layout_772` also reads the table of its version.

## Amendment 11

The maintainer decided on 2026-12-20 which lists are generated and which are written by hand.
This amendment replaces point 7 of Amendment 4 for the lists that it leaves in the hop.

### Determination

1. **Derived lists are generated.** A list that registries derive is generated. Examples are the
   keys of a source-only registry and the entries that exist in one version only.
2. **A chosen subset is a row of the hop table.** A subset that the specification chooses is a
   row of the table of Amendment 7, in code next to the hooks. Examples are source-only
   registries, tag registries and the entries with no counterpart.
3. **The generator does not read the choice.** The generator emits no subset that a rule of a
   specification selects.

## Amendment 12

The maintainer decided on 2026-12-20 that `mcrs_minecraft_protocol_layout` is the only
description of a packet field, and that tests follow the code that they test. This amendment
replaces the objection "Two lists of entity data in one crate" of Amendment 1 and the walks of
the rules crate that read fields without the layout.

### Determination

1. **One description.** The layout crate is the only place that describes the fields of a
   packet. The engine holds no second model of a packet.
2. **The walker gets a visitor.** `Walker` calls a visitor at the leaves of the kinds Text,
   Stack, Id and EntityData. `Layout` gets a distinct form `Layout::Text`.
3. **The field walks use it.** The field walks of the engine go through the walker. They cover
   the hover text of packets, the player info, the player chat, the command nodes and the entity
   data values. They edit through the `Editor` of the core.
4. **Versions 773 to 777 are differences from 778.** A table of one of these versions describes
   only the packets that a hop edits, as a difference from the table of 778.
5. **No hole on an edited packet.** An `Undescribed` field on a packet that a hop edits is
   filled.
6. **Tests follow the code.** An engine function has its test in the engine crate. A hop tests
   its table rows and its hooks, in one table-driven test where the cases differ only in data.
   No crate holds a shared test harness.

### Reason

RFD 2, "One model at the boundary". Two descriptions of one packet differ over time.

## Amendment 13

The maintainer decided on 2026-12-20 that the engine does the generic work of a packet from its
layout. This amendment completes Amendment 12. It replaces points 1, 9 and 10 of Amendment 7 in
the part that gives a hop rows of text packets. It replaces the hooks that only remap ids or only
rewrite text.

### Problem

After the move to static tables, the source of the hops grew. Each hop holds about 25 text rows
whose source and target name the same packet. The text form is a fact of the packet, not of the
hop. About 10 packets have a hook in each of the six hops. Most of these hooks only remap a
registry id or rewrite a text. This work is the same in each hop.

### Determination

1. **Leaves name their content.** `Layout` gets three leaf forms:
   - `Layout::Text(TextForm)`: a text. `TextForm` is `Component` (NBT), `Json` (a string) or
     `Dialog` (the NBT of a dialog).
   - `Layout::Id(IdKind)`: a var-int id of a registry or of a block state.
   - `Layout::IdHolder(IdKind, &Layout)`: a holder. The value 0 comes before the inline form. A
     value N greater than 0 is the id N - 1.
   `IdKind` names one remap of the engine: block, block state, item, entity type, sound event,
   particle type, menu and mob effect.
2. **The visitor.** The layout crate holds the trait `Visit`. `Walker` calls it at each leaf of
   the forms Text, Id, IdHolder, Stack, Template and EntityData. The visitor reads the leaf and
   gives back the rest of the input, or it tells the walker to read the leaf. A closure
   `FnMut(u16)` is the one empty host. It only sees the data components of a stack.
3. **Packet names.** The generator writes the packet names of each version into the layout
   crate, in id order. `Layouts::packet` finds the layout of a packet from its table and its id.
4. **Differences from 778.** A table of a version from 773 to 777 has a base. A packet that the
   table does not describe has the layout of the base.
5. **The hop names its source layouts.** `Hop` gets the field `layouts`: the table of the source
   version of the hop. A hop that has not moved has no table, and the engine does not walk its
   packets.
6. **The order for each packet.** The engine runs these steps in this order, and stops at the
   first step that writes:
   1. the phase hook of the direction, if one exists;
   2. the packet hook for `(phase, id)`, if one exists;
   3. in the down direction, the item packet walk of the play phase;
   4. in the down direction, the layout walk, if the layout of the packet has a leaf that the
      engine edits;
   5. in the down direction, the text row for `(phase, id)`, until the last hop moves;
   6. the renumber by name through the `Plan`. A packet with no target id is a counted drop.
7. **The layout walk.** The engine takes the target id from the `Plan` before it writes. The
   login phase keeps the id. The engine edits each leaf through the `Editor` of the core:
   - a Text leaf with the hovers of the hop;
   - an Id leaf and an IdHolder leaf with the remap of its kind. A sound event that has no
     target id becomes a direct sound;
   - a Stack leaf and a Template leaf with the stack walks of the hop.
   A tail that no specification describes is `Layout::Rest`, and the engine copies it. When no leaf changes, the engine copies the renumbered packet. It counts the degraded texts
   only when a leaf changes. An EntityData leaf in a walked packet is an error, until a step
   moves the entity data rules of the hops onto the engine.
8. **A hook stays only for a rule.** A hop keeps a hook where the layout differs between the
   two versions, or where a rule of a specification asks for custom work. A hook that only
   reads state returns `Handled::Pass`, and the layout walk then edits the packet.
9. **Text rows go.** A hop that moved has no text row. `TextRow` and `TextPacket` are deleted in
   the change that moves the last hop.

### Reason

RFD 2, "One model at the boundary". A text row and a hook that only remaps an id are a second
description of a packet. The layout already holds the position of each id and each text.

## Amendment 14

The maintainer decided on 2026-12-20 that a domain fact lives in the thematic crate of its domain.
This amendment replaces point 1 of Amendment 1 in the part that puts the option forms of
particles and the entity data serializer tables in the layout crate. It replaces points 3, 5 and
7 of Amendment 1 and points 2, 3 and 5 of Amendment 4 in the same part. It replaces the place
that Amendment 4 gives to the generated tables of particles and command arguments.

### Problem

The layout crate and the hops hold facts that belong to other domains. A particle option form, a
serializer id list and a command argument form are not facts of a packet. The game uses them
outside the translation. A hop also holds constants, id lists and field names that one thematic
crate should hold. A second copy of a fact breaks the rule "One way to do one thing".

### Determination

1. **Thematic homes.** A domain fact is a constant, a table, an id list, a field name or a
   formula. It lives in the thematic crate of its domain, not in the translation layer:

   | Domain | Crate |
   | --- | --- |
   | Entity data | `mcrs_minecraft_protocol_field`, `mcrs_minecraft_entity` |
   | Particles | `mcrs_minecraft_particle` |
   | Commands | `mcrs_minecraft_command_tree` |
   | Registry keys | the `*_key` crates, `mcrs_minecraft_registry_catalog` |
   | Packet tables | `mcrs_minecraft_protocol` |
   | Packet flags, ids and heads | `mcrs_minecraft_protocol_clientbound`, `mcrs_minecraft_protocol_serverbound` |
   | Text and dialog | `mcrs_minecraft_text`, `mcrs_minecraft_item` |
   | Chunks and positions | `mcrs_voxel`, `mcrs_minecraft_chunk` |
   | Item prototypes | `mcrs_minecraft_item_table` |
   | Environment | `mcrs_minecraft_environment*`, `mcrs_minecraft_dimension_environment` |
   | Clock | `mcrs_minecraft_environment` |

2. **History beside the present.** A fact of one version lives in the same thematic crate as the
   native fact. It is a table for each version, next to the native table. `mcrs_minecraft_item_shape`
   is the precedent: it holds `SHAPES_773` to `SHAPES_777` beside the native table.
3. **Generated history.** The generator of the thematic crate emits the tables of that crate. For
   keys, this is `mcrs_minecraft_keys_generator`. The translation generator emits a table into
   the thematic crate when the input of the table is a translation input.
4. **Many dependencies.** A translation crate may depend on many thematic crates. This is not a
   cost to avoid. The rule of Amendment 4, point 4, that the layout crate has no dependency on
   the core stays. The tables leave the layout crate, so the dependency has no use.
5. **What stays in translation.** These parts stay:
   - the engine: `Editor`, `Records`, `Remap`, `Plan`, the hop table, the walk and the dispatch;
   - the hop routing and the session state;
   - the rules that a specification chose: substitutions, hover rules, emulations and
     degradations.
6. **The layout crate.** `mcrs_minecraft_protocol_layout` stays the home of the description of
   packet fields for each version (Amendments 12 and 13). The tables of entity data serializers,
   the option forms of particles and the argument forms of commands leave it for their thematic
   crates. A layout references these tables.
7. **A missing reader or version parameter.** A thematic crate may lack a borrowed reader or a
   version parameter. The crate gets it. Translation holds no copy (CLAUDE.md, "Working
   discipline").

### What it replaces

- Amendment 1, point 1: the layout crate is no longer the home of the particle table and the
  serializer table. It stays the home of the head sizes only while a head size is a fact of one
  packet layout.
- Amendment 1, points 3, 5 and 7: `ParticleTable`, `ParticleOptions`, `ENTITY_DATA_775` to
  `ENTITY_DATA_778` and `COMMAND_ARGUMENTS_778` move to the crates of point 1. `EntityDataValue`
  and `IdValue` move with the serializer tables.
- Amendment 4, points 2 and 3: the generator writes `PARTICLES_773` to `PARTICLES_778` and
  `COMMAND_ARGUMENTS_778` into `mcrs_minecraft_particle` and `mcrs_minecraft_command_tree`, not
  into the layout crate.
- Amendment 4, point 5: the serializer tables and the form `Layout::EntityData(EntityDataTable)`
  take their table from the entity data crates. The layout of 778 references the table.
- Amendment 1, "RFD 51": the crate row of the layout crate no longer covers these tables.

Amendments 1 and 4 stand for the other points. Amendments 12 and 13 stand.

### Reason

RFD 51, "Several crates share a contract", and the rule "One way to do one thing". A fact of the
game has one home, and a version of the fact sits beside it. Then a user of the particle crate or
the command crate reads the history without the translation layer.

## Amendment 15

One NBT rule table serves each hop. This amendment replaces the paragraph on the saved NBT walks of
772 and 773, and the bullet "The NBT key walks stay in the hops", both in section "The engine
crates".

### Problem

Each hop had its own walks over NBT, and a second list said what a walk reacts to. The list went
out of step with the walk. A walk up and a walk down did not remove a refused value in the same way.
A value had one path on the wire and another path in NBT.

### Determination

1. **A reaction is data.** The reactions of a hop to NBT are the value rows, the field rows and the
   settings of its `NbtRules` table. Hop 776 builds a second table with the same constructor for
   registry bodies.
2. **The walks are shared.** The walk of a saved value follows its shape. The text walk and the
   body walk of the rules crate take the table and the direction. A hop gives its differences to
   these walks as data and `fn` pointers.
3. **One policy for a refusal.** A value conversion returns its loss or a refusal. The walk removes
   a refused value with its smallest holder and counts 1, in both directions.
4. **One source for the filter.** The filter that skips a decode reads the table that the walk
   reads. No list repeats a row.
5. **Registry bodies.** A rule for one registry body can stay a plain function of the hop.

### Reason

RFD 2, "One way to do one thing". The rows make the walks of the hops equal in each branch, so the
condition of section "What would reopen this", point 2, does not apply to these walks.

## References

- RFD 51: Crate boundaries by capability.
- RFD 59: Versions and protocol compatibility.
- RFD 61: One pass-through cursor for the translation rules.
- RFD 62: Field edits for the translation rules.
