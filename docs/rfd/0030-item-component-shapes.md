# RFD 30: Item components as shapes, with no closed sum of value types

- Authors: andreypfau
- State: prediscussion
- Labels: crate, item

This RFD gives a new model of an item component. A component value is data: a type id and bytes
that one shape describes. A shape is built from a small set of generic shape kinds. No crate
holds one Rust type for each component type. The crate `mcrs_minecraft_item_component` ends.
Read this RFD before you add a value type, a codec arm or a crate that holds an item stack.

The state is prediscussion. The maintainer gave the mandate: a design that needs a line of the
baseline, a lint exception or a rule change is wrong. The draft of RFD 28 kept the closed enum
`Builtin` and ended with 36 to 49 entries in one crate. This RFD takes the facts of that draft
and not its premise. Names in this RFD drop the prefix `mcrs_minecraft_`.

A spike gave a shape and a recorded sample to each of the 122 component types. Its facts broke
the count of kinds and the first two tests of section "What would refute this". This text has
the vocabulary that the facts need, and a test that follows from RFD 2. Section "Why the first
test did not fit" gives the reason for the change.

A walk then read and wrote each sample in each format with that vocabulary. Section "The walk"
gives its results, section "The decisions from the walk" gives three decisions, and section
"Verdict" states what the walk proves and what it does not.

## Problem

`item_component` has 78 entries in `src/`, and the limit of RFD 14 is 15. The crate holds one
Rust type for each of 44 component types and the enum `Builtin`, which is their closed sum. The
game version has 122 component types. A full model in this form has more than 150 files.

The draft of RFD 28 measured why no cut exists.

- Each codec names each value type. Each crate that holds a typed stack holds the sum.
- 26 of the remaining files have no reader outside the codecs. A crate for them has no
  witness.
- A value type whose concept another domain owns cannot move: the owner fails the layer, the
  count or the cost.

The cause is the premise. A value type exists for each component type, although no code reads
most of them. The codecs then repeat each type four times: wire read, wire write, saved read
and saved write.

## What is known

The author read the facts on the branch `deslop` at commit `a59a61f53`. A statement with a
command is a measurement. A statement about the new model is a design, and section "What is
unproven" lists each claim that no code confirms.

### The codecs repeat one small vocabulary

| Fact | Value | Source |
|---|---|---|
| Lines of the five files with one arm for each type | 4229 | `wc -l` of `wire_read`, `wire_write`, `saved`, `saved_form`, `skip_value` in `item_stack/src` |
| Lines of `item_component/src` | 2757 | the draft of RFD 28 |
| Component types | 122 | `registries.json`, STK-TYP-001 |
| Component types with a value type | 44 | `for_each_builtin.rs` |
| Component types that the patch holds as bytes today | 78 | `PatchEntry::UndecodedWire`, `PatchEntry::Undecoded` |
| Functions of the wire scan by shape | 12 | `shape_skip.rs` |
| Methods of the saved writer interface | 10 | the trait `SavedSink` in `saved_sink.rs` |
| Leaf kinds of the saved writer interface | 10 | the enum `Leaf` in `saved_sink.rs` |

Three facts follow from the files.

- **The wire scan is a shape interpreter already.** `skip_value.rs` finds the bounds of 78
  component types with 12 generic functions: a var-int, fixed bytes, a boolean, a string, an
  NBT, an optional value, a list, an entry or an inline value, an entry set, and a depth limit.
- **The saved writer is a shape walk already.** `saved_form.rs` writes each of the 44 value
  types through `SavedSink`. The interface has leaves, a record of fields, a list, two maps,
  a text and an NBT compound. One walk serves the saved form and the hash.
- **The saved reader is a function over a value tree.** `saved.rs` reads each type from
  `&NbtTag`. `bake.rs` of `item_table` reads a `BTreeMap` of `NbtTag` first. The rule "Serde is
  the codec" of `.agents/rules/codec.md` asks for `DeserializeSeed` in this case.

### The irregular forms of the 44 value types

The author read each method of `saved_form.rs` and each arm of `skip_value.rs`. The table gives
each form that is not a plain leaf, list or record.

| Form | Component types that use it |
|---|---|
| An int or a float with a range | `max_stack_size`, `max_damage`, `damage`, `repair_cost`, `ominous_bottle_amplifier`, `food`, `tool`, `instrument`, the two animations |
| A field that the writer omits when it has its default value | `tool`, `food`, `equippable`, `attack_range`, `piercing_weapon`, the two animations, `lodestone_tracker`, `fireworks`, `firework_explosion`, `container_loot`, the effect values, `attribute_modifiers`, `tooltip_display` |
| A list field that the writer omits when it is empty | `custom_model_data`, `potion_contents`, `firework_explosion`, `fireworks`, `tooltip_display` |
| A registry entry: a dense id on the wire, a name in the saved form | the 17 name tables of `name_table.rs` |
| A word of a fixed list: an index on the wire, a string in the saved form | `rarity`, the slot, the slot group, the operation, the dye colour, the firework shape, the swing kind |
| An entry or an inline value | `trim` (two times), `instrument`, `banner_patterns`, each sound |
| An entry set: a tag, one entry or a list of entries | `tool`, `equippable` |
| A map: a list of pairs on the wire, a map in the saved form | `enchantments`, `stored_enchantments`, `block_state`, `map_decorations` |
| A choice by a tag field | the display of an attribute modifier |
| A value that refers to its own shape | the hidden effect of an effect value |
| An item template | `container`, `bundle_contents`, `charged_projectiles` |
| A list of optional templates on the wire, a list of slot records in the saved form | `container` |
| An NBT compound with one typed key | `entity_data`, `bees`, and two types of the 78 |
| A position: one long on the wire, three ints in the saved form | `lodestone_tracker` |
| A set: a list whose order has no effect on equality, and a reader drops a second copy (STK-SHP-017) | `tooltip_display` |
| A value with a second accepted saved form | `profile` (STK-SHP-027) |

The 78 arms of the wire scan add three forms: a fixed count of items, a choice by a boolean,
and a choice by a var-int tag. Thus the two files need about 29 kinds. Three of them have one
user: the slot list, the position and the set. The second saved form of `profile` has no kind
yet. The spike corrected each number of this paragraph (section "The spike").

**The wire form is not a normal form.** Four facts of the code show it.

- A tag of an entry set is a name on the wire. `block_set` of `wire_read.rs` resolves it to a
  dense tag id through `NameIds`.
- The reader drops a second copy of an element of a set.
- `Container::new` drops the empty slots at the end.
- A var-int has more than one encoding, and the reader accepts each.

### What the pinned data gives

`cargo run -p mcrs_minecraft_update` writes the reports from the pinned game.

- `registries.json` gives the 122 names and type ids. It gives no shape.
- `assets/mcrs/item_definition` has 1686 files. Each file gives the default components of one
  item in the saved form. The files use 69 of the 122 component types. The command is a Python
  script that reads the key `components` of each file.
- `creative_tabs.json` adds one more type. Thus 52 component types have no sample in the
  pinned data. 11 of the 52 are in the 44 value types, and the tests of `item_stack` have
  fixtures for them. 41 types have no sample in the repository.
- No report describes the shape of a component type.

Thus a shape cannot be generated from the game. It is declared one time, as data. Section 8 of
`docs/spec/item-stack.md` (the rules `STK-SHP` and the table of STK-TYP-003) is that
declaration in prose today.

### What the specification says about equality

STK-PAT-007: two components are equal when their saved forms are equal as trees. The order of
the keys of a map has no effect. STK-EQ-005: two floats are equal when both are a NaN or their
bits are equal. For a type without a saved form, the wire forms decide. Thus the specification
defines equality by a format and not by a Rust type.

### The scratch build

The author built a scratch workspace of two crates outside the repository. It is not in a
commit. Rust 1.100.1, an Apple M4 Max, `--release`.

- The crate `shape` is `#![no_std]`. It has an enum of 7 shape kinds, a table of nodes in a
  `static`, the check of a value, the cursor, and the traits `Values`, `Typed` and `Holds`.
  Its entry set has dense ids only, and it does not normalise a value.
- One blanket implementation `impl<'a, V: Values, T: Typed<'a>> Holds<'a, T> for V` compiles
  beside `impl Holds<'a, MaxStackSize> for Rows` in the second crate. `Rows` stores the value
  and does not implement `Values`.
- A function with the bound `&'a impl Holds<'a, MaxStackSize>` takes a patch of bytes, a host
  of rows and the empty host.

The scratch program measured a tool value with 4 rules of 5 blocks each, 79 bytes on the wire.
Each number is the mean of 2 000 000 runs, and two runs of the program gave the range.

| Operation | Time |
|---|---|
| A typed decode into a struct with a `Vec` for each list, written for the scratch in the manner of `wire_read.rs` | 101 to 102 ns |
| The check by shape and one copy of the bytes | 72 to 74 ns |
| The check by shape alone | 53 to 59 ns |
| A read of the max stack size from a patch of two entries | 1.5 ns |
| A read of the float field after the list of rules | 48 to 59 ns |

The numbers are of the scratch code. The typed decode is an imitation, not the decoder of
`wire_read.rs`. No number is of the production code.

### The users

The author computed the normal dependency closure of each workspace crate from
`cargo metadata --format-version 1`, with the features of the workspace.

| Crate | Holds `item_component` | Holds `item_stack` | Holds `item_table` |
|---|---|---|---|
| `item`, `registry_catalog` | yes | no | no |
| `inventory_menu` | yes, for `EquippableSlot` in `worn_slot.rs` | no | no |
| `protocol_game`, `engine_world`, `inventory_file`, `inventory_client_view` | yes | yes | no |
| `enchantment` | yes, through `item`; its `src/` names no item crate | no | no |
| `item_tooltip`, `predicate`, `model`, `engine_inventory_click` | yes | yes | yes |

`grep` finds no `hash_stack`, `matches_hashed`, `HashedStack` or `HashScratch` in the `src/`
of `inventory_file` and of `item_table`.

The readers of a typed value are in the draft of RFD 28, section "The users by what they do
with a stack". This RFD uses that list.

### The spike

The specification author wrote `docs/spec/fixtures/item-component-shapes.json` and
`docs/spec/fixtures/item-component-samples.json` in commit
`073b7d3ba` of the branch `deslop-itemshape-spike`. Each of the 122 types has a shape and one sample from the game: the input, the
saved form in JSON and in NBT, the hash and the wire bytes. A check read the field `wire` of
each sample by its shape, to the last byte. No check read the other fields.

| Fact | Value |
|---|---|
| Kind names in the shape file | 31, and the reference `use` |
| Kinds that the first text did not have | `keyed_map`, `bounds` |
| Kinds with one user | 5: `bounds`, `long`, `position`, `set`, `slots` |
| Forms with one user and no kind in the file | 1: the property groups of `profile` |
| Predicate types that a value of `lock`, `can_place_on` or `can_break` can hold | 15, the registry `minecraft:data_component_predicate_type` |

The spike found these forms. The first text had none of them.

- **A map whose value shape depends on its key.** `lock`, `can_place_on` and `can_break` hold a
  map from a component type to a value of that type. They also hold a map from a predicate type
  to a predicate.
- **Bounds.** A value is an int or a map with `min` and `max`. The writer gives one bare int
  when `min` is equal to `max`. Thus `{"min":5,"max":5}` comes back as `5`, also in a predicate.
- **Property groups.** The input `x=1, textures=t, x=2` comes back as `x=1, x=2, textures=t` in
  each format (STK-SHP-025).
- **One node with two results.** The saved reader of `potion_contents` drops `hidden_effect` of
  a custom effect. The saved reader of `consumable` keeps it (STK-SHP-042).
- **A case that only the wire has.** The wire form of `jukebox_playable` can hold an inline song.
  The saved form has only the name of an entry.
- **Parameters of kinds of the first text:**
  - a choice with a boolean tag on the wire and no tag in the saved form (6 types);
  - a choice whose tag is a registry entry (`consumable`, `death_protection`);
  - a default that is the value of another field (the two sign types);
  - a list with a minimum, whose one element is written bare (`can_place_on`, `can_break`);
  - an NBT that the saved form writes as one SNBT string (`can_place_on`, `can_break`);
  - a word with stated ids (`rabbit/variant`, `tropical_fish/pattern`);
  - four ints of 4 bytes that the saved form writes as one Int Array tag (`profile`).

The author of this text read sections 8.1 to 8.4 of `item-stack.md` against the shape file of
commit `073b7d3ba`. The specification stated these reader forms, and that shape file did not
have them:

- one bare string for `potion_contents` (STK-SHP-041) and for `profile` (STK-SHP-024);
- a list of 3 numbers for a colour (STK-SHP-032);
- the map form of the properties of `profile` (STK-SHP-025);
- `show_icon` takes the value of `show_particles` when it is absent (STK-SHP-034);
- the range of the code units of a player name (STK-SHP-024).

The order of the keys of an NBT compound in a sample is not the order of the fields of its
shape. The sample of `lock` has `components`, `predicates`, `count`, `items`. STK-HSH-006 sorts
the keys for the hash, and STK-PAT-007 compares trees.

`item` has a serde decoder of the item predicate and of the 15 predicate types today, in
`component/predicate.rs`. `item_component_key` holds the keys of the predicate type registry.

### The walk

The walk is the crate `tools/mcrs_minecraft_item_shape_spike` on the branch
`deslop-itemshape-spike`, commit `f60e07f0b`. It is throwaway code. Its `src/` has 1890 lines,
and its one test has 416 lines. The specification author changed the shape file first, as the
first revision of this text asked. The last such commit is `8604d8378`.

The command is `cargo nextest run -p mcrs_minecraft_item_shape_spike --no-capture`. The author
of this text ran it at `f60e07f0b`, with `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` set to the
empty string, so the lint driver did not run. The samples file has 131 samples of the 122 component
types and one sample of each of the 15 predicate types.

| Column | Compare | Components | Predicates |
|---|---|---|---|
| `wire` | read the wire form, write it, read it again; the two values are equal, with each order kept | 122/122 | 15/15 |
| `json` | read the saved JSON and write it; equal as trees | 119/119 | 15/15 |
| `nbt` | read the saved NBT and write it; equal as trees | 119/119 | 15/15 |
| `w2j` | read the wire form and write the saved JSON | 119/119 | 15/15 |
| `j2w` | read the saved JSON, then compare with the value of the wire form; maps as sets | 117/117 | 15/15 |
| `n2w` | read the saved NBT, then compare with the value of the wire form; maps as sets | 119/119 | 15/15 |
| `input` | read the input, then compare with the value of the wire form | 122/122 | 15/15 |
| `hash` | read the wire form and hash the saved write | 119/119 | 15/15 |
| `bytes` | read the wire form and write it; equal byte for byte | 119/122 | 9/15 |

- A row is one type, and it holds each sample of that type. The 3 types with no saved form
  have only the columns `wire`, `input` and `bytes`. The 2 types with free NBT at the root
  have no column `j2w` (STK-SHP-065).
- The column `bytes` does not decide the result of the test. Each of its 9 failures passes the
  columns `wire`, `nbt` and `n2w`. Thus the written bytes hold an equal tree, and they differ
  from the sample only in the order of the keys of a compound. The 9 are `container_loot`,
  `lock`, `map_decorations` and 6 predicate samples.
- The walk refuses each of the 37 recorded wire forms with a word id out of its list (deviation
  D16 of `item-stack.md`). It refuses the one recorded saved form of an inline song.
- A table with 43 invented type names passes the columns `wire`, `json`, `nbt` and `hash`.
- The walk has one function for each format and each direction, with one arm for each kind.
  No function takes a component type or a path. A type id occurs in two places: the root
  lookup of a patch entry, and the root lookup of a key of a `KeyedMap`. `grep` finds no name
  of a component type in `src/`.

The walk added to the vocabulary of this text:

- a parameter of `Byte` with two words, for a number out of `0..255` on the wire: a decode
  error, or the nearest limit (STK-SHP-065);
- the rule of a default for a writer and for the wire (section "The decisions from the walk");
- an `EntryOrInline` with no inline node: its wire reader refuses the var-int 0.

The walk holds a value as a tree in memory. Its node list has the 31 kinds, a node for a
reference and a node for the root attribute `saved`. Neither of the two is a kind.

What the walk does not reach:

- The attribute `saved` with the word `none` has no invented case.
- The word `Clamp` of `Byte` has no invented case, and no recorded sample has a number out of
  `0..255`. Experiment E35 of `item-stack.md` shows the rule, and the walk does not run it.
- No invented case has an optional field with a default. Only the recorded samples of the two
  sign types reach the wire part of the default rule.
- The walk ran before experiment E38 of `item-stack.md`, so it has no sample of a stack that
  holds a component of a type with no saved form.

## Determination

No determination is made on this RFD. The mandate of the maintainer binds it: no line of the
baseline, no lint exception and no rule change.

## Proposal

### The principle

> **A component is a type id and a value. A value is bytes that the shape of its type
> describes. A shape is data. A Rust type exists only where code reads a value, and it lives in
> the crate of the domain that reads it.**

- The set of component types is closed by a generated table, not by an enum of value types.
- A stack holds a kind, a count and a patch of values. It names no value type. The template
  and the three raw variants of the patch become this one type. The frame stays for a crate
  that has no names: it is the wire bytes with their bounds.
- The four codecs are four walks of one shape. No codec has an arm for a component type.
- A reader states the typed values that it reads with `Holds<T>`.

### The shape

A shape is a node in a flat table. A node refers to another node by its index.

```rust
pub enum Shape {
    Unit,
    Bool,
    Byte(OutOfRange),
    Int { min: i32, max: i32 },
    FixedInt(IntForm),
    Long,
    Float(FloatRange),
    Double,
    String { max: u32, chars: CharRange },
    Name,
    Entry(NameTable),
    Word(&'static [Word]),
    Text,
    Nbt(NbtForm),
    Position,
    Bounds(Number),
    Optional(NodeId),
    List { item: NodeId, min: u32, max: u32, single: Single },
    Repeat { item: NodeId, count: u32, saved: ArrayForm },
    Record { fields: &'static [Field], bare: Option<u8> },
    Set { item: NodeId },
    Map { key: NodeId, value: NodeId },
    Multimap { item: NodeId, key: u8, max: u32 },
    KeyedMap { roots: Roots, max: u32 },
    EntryOrInline { table: NameTable, inline: Option<NodeId>, saved: InlineForm },
    EntrySet(NameTable),
    Choice { tag: Tag, cases: &'static [NodeId] },
    Stack,
    Slots { max: u32 },
    TypedNbt(NameTable),
    SavedNbt(NodeId),
}

pub struct Field {
    pub name: &'static str,
    pub shape: NodeId,
    pub default: Default,
    pub write: Write,
    pub held: Held,
}
```

The enum has 31 kinds: 16 leaves and 15 kinds that hold a node. The shape file of commit
`073b7d3ba` also had 31 names, and the two sets were different. `link` of that file is not a
kind: a node that refers to its own shape is a node index, as `use` is. `Multimap` was new.
The shape file that the walk reads has the kinds of this enum.

**A kind and an attribute.** A kind has a value form, a check or an equality of its own. An
attribute changes how one format writes or accepts a value, and nothing else. Thus `Bounds` is
a kind: its check refuses `min` larger than `max` (PRED-NUM-005). "One element is written
bare" is an attribute of `List`: the value is the same list.

The kinds that the first text did not have, or had with another rule:

| Kind | Wire form | Saved form | Value form and equality |
|---|---|---|---|
| `Long` | 8 bytes | a Long tag, a number | the 8 bytes |
| `Position` | one long of 8 bytes, with the low bits of each int | an Int Array tag of 3 ints, a list of 3 numbers | the 3 ints |
| `Bounds` | none: it occurs only below `SavedNbt` | one bare number when `min` is equal to `max`, else a map with the bounds that are present | two optional numbers, with `min` not larger than `max` |
| `Set` | a list | a list | each element occurs one time; the order has no effect on equality |
| `Multimap` | a list of records | a list of records | the records of one key are together; the order of the keys has no effect on equality |
| `KeyedMap` | a list of pairs: a key, then a value | a map from a type name to a value | the value of a key has the root that the table holds for that key |
| `Slots` | a list of optional stacks | a list of records with `slot` and `item` | the last slot is not empty |
| `SavedNbt` | the saved form of the node as one network NBT | the saved form of the node | the value form of the node |

The value form of a `Multimap` has the keys in the order of their first record. The records of
one key keep their order. The saved reader also accepts a map from the key to a list. Each
element of that list is the record without its key field.

`Roots` of a `KeyedMap` names a set of roots of the table. The sample of `can_place_on` shows
the two wire forms.

- `Component`: the keys are the 122 component types. The wire key is the type id. The value is
  in the wire form of its type.
- `Predicate`: the keys are of two registries, the predicate types and the component types.
  The wire key is one byte for the registry, then the id. The value is one network NBT. A
  predicate type has its root. A component type has a value that no test reads (PRED-ITM-006),
  and the sample has `{}` there.

**The attributes.** Each attribute is data of a closed form: a constant, a field index, or one
word of a list that names a format rule.

| Place | Attribute | Rule |
|---|---|---|
| A field | `default` | The value is a constant, or the value of another field of the same record. The reader of each format takes it when the field is absent. The writer of each format writes the absent form when the value is equal to it. Section "The decisions from the walk" gives the rule. |
| A field | `write` | `Always`: the saved writer writes the field also when its value is equal to the default. The word has no effect on the wire. |
| A field | `held` | `No`: each reader reads the field and drops it. The value holds the absent form, and each writer writes the absent form. |
| A record | `bare` | The saved reader also accepts one bare value of the field with this index. Each other field is then absent. The writer writes the record. |
| A root | `saved` | `None`: the type is not a saved type (STK-TYP-002). |
| `Byte` | `OutOfRange` | The wire form is a var-int. `Error`: the wire reader refuses a number out of `0..255`. `Clamp`: it takes the nearest limit, so 300 gives 255 and -1 gives 0. |
| `FixedInt` | `IntForm` | `Colour`: the saved reader also accepts a list of 3 numbers (STK-SHP-032). |
| `String` | `chars` | The saved reader refuses a code unit out of this range. |
| `Word` | the id of each word | The wire id of a word is data. It is the index of the word when the file gives a list. |
| `Nbt` | `NbtForm` | `Snbt`: the saved writer gives one SNBT string. The reader accepts a string and a compound in each form. |
| `List` | `single` | `Bare`: the saved writer gives a list of one element as that element. The reader accepts both. |
| `Repeat` | `ArrayForm` | `IntArray`: the saved form in NBT is one Int Array tag, and the hash node is an int array. |
| `EntryOrInline` | `InlineForm` | `WireOnly`: the saved form has no inline case. An inline value has no saved form, and STK-NET-009 applies. A node with no inline node has no inline case in each format. |
| `Choice` | `Tag` | The wire tag is a boolean, a var-int or a registry entry. The saved tag is a key with a word, a key with a registry entry, or `None`. With `None`, the tag gives an order of the cases, and the saved reader takes the first case of that order that accepts the value. On a map, the reader reads each key one time, by the shape of the field that the cases give that key. Section "The value" gives the rule. |

That is 3 attributes of a field, 1 of a record, 1 of a root and 9 parameters of kinds that
select a format rule. A limit, a range and a count are also parameters. They select no rule.
The earlier revision gave `Byte` no parameter. The walk showed that two readers of one range
do two different things with a number out of it. The range is `0..255` in both, so the range
selects no rule. The word `OutOfRange` selects it.

- A field of the kind `Optional` has no key when it has no value. A field with the default
  "the empty list" has no key when the list is empty. Thus the four states of `Presence` of the
  first text are `Optional`, `default` and `write`.
- `Entry` is a dense id on the wire and a name in the saved form. `NameTable` is a generated
  enum of `item_shape` with one variant for each registry that the shape file names. Section
  "The decisions of the name tables" gives its rules.
- `Stack` is one wire stack. It refers to the table again, so a container needs no Rust type
  that holds a template.
- A new component type adds data and no kind, unless it has a new form.

`ShapeTable` is a borrowed view: a slice of nodes, one root for each component type id and one
root for each predicate type id. The table of this game version is a `static`. A test or a
host can build another table.

**A walk does not know the component type.** The root lookup takes the type id and gives a
node. Each function below it takes a node, its parameters and the bytes. It takes no type id
and no path. Thus equal nodes give equal results below each root. A type that needs another
result has another node.

### The value

A value is in the value form. The value form is the wire form with ten differences. Each one
is the rule of a kind or of an attribute, not of a component type.

| Kind or attribute | Wire form | Value form |
|---|---|---|
| Each var-int | each encoding that the reader accepts | the shortest encoding |
| `EntrySet` | a tag is a name | a tag is a dense tag id |
| `Set` | a second copy of an element can occur | each element occurs one time |
| `Slots` | empty slots can end the list | the last slot is not empty |
| `Multimap` | the records of one key can be apart | the records of one key are together |
| `Position` | one long, which holds the low bits of each int | the 3 ints `x`, `y` and `z`, in this order, each in the form of an `Int` |
| `SavedNbt` | one network NBT | the value form of the node |
| A field with `held: No` | the field can have a value | the field has its absent form |
| `Byte` with `Clamp` | a var-int, also out of `0..255` | the byte |
| An optional field with a `default` | the Boolean `00`, or `01` and a value | the value; it is the default for `00` |

Step 5 adds one difference to the table. The value form of a `Text` is its tape, and not
its network NBT. Decision 1 of section "The decisions of step 5" gives the tape.

A saved position can hold an int that the wire long cannot (STK-SHP-039 gives `y` = 4096). The
value holds the 3 ints, so a saved form stays the same after a read. Each int is a var-int, by
the rule of `Int`. The wire writer refuses a position out of the range of STK-SHP-005.

The new errors have these names: `UnknownEntry` and `UnknownTag` of `ShapeError`, and
`UnknownWireEntry` and `UnknownWireTag` of `WireError`. They name the component type and the
name table.

A saved reader reads a value one time and cannot read a map again. Thus a `Choice` reads a map
by this rule:

- The candidate cases are the record cases. With a word tag, they are all the cases, in their
  order. With `None`, they are the cases in the order of the tag.
- The reader reads each key one time, by the shape of the field that the candidate cases give
  that key. The generator refuses a shape file where two candidate cases give one key two
  shapes.
- At the end of the map, the reader takes the case that the word tag names. With `None`, it
  takes the first case in the order whose fields fit: each necessary field is present, and no
  key is unknown to the case.
- When the shapes of each key agree, this rule gives the result of "the first case that accepts
  the value". The value writer of the generator and the `SavedSeed` of step 6 use this rule.

The value form is the format of this model, not of the game. It equals the wire form wherever
the two agree, so a read of such a part is a copy. Three kinds need a rule of their own:

- `Bounds` is two optionals in the order `min`, `max`. Each optional is one byte `00` or `01`,
  then the number when the byte is `01`. Reason: this is the form of an optional field on the
  wire, so the bounds need no form of their own.
- A number of `Bounds` with `Int` is a var-int, and with `Double` it is 8 bytes big-endian. A
  float is 4 bytes big-endian. Reason: these are the wire forms of the int, the double and the
  float, so a read of them is a copy.
- A `Byte` with `Clamp` is the clamped number as a var-int. Reason: these are the bytes of the
  wire form of that number, so the clamp changes the number and not the form.

A type with `SavedNbt` has no copy on the wire. Its wire read is the saved read from an NBT,
and its wire write is the saved write. Thus an unknown key and a pair of equal bounds do not
stay in a value. 6 types have this kind.

- **The check.** The wire check of the crate `item_shape` reads one wire value and gives its bounds or an error. It
  checks each word index, each boolean byte, each level that the shape gives and each limit
  that the wire reader applies. It does not check the range of an int or of a float. It needs
  no names. A frame is the result of the check. Section "The decisions of step 4" gives the
  rules.
- **The wire read** is a function of `item_shape`. It runs the check, writes the value form and
  resolves each tag name through `NameIds`. It gives an error for a tag without an id and
  for an entry id without a name, for each table, as `known_id` does today for 15 tables. The
  generator sets a flag on a root whose shape has no row of the table, no `Stack`, no
  `KeyedMap` and no node that names a table. For such a type the wire read is the check and
  one copy, when each var-int is in its shortest encoding.
- **The wire write** is a function of `item_shape`. It is one copy for a type with the flag. For
  each other type it writes each tag as its name, through `IdNames::tag_name`.
- A patch takes a value only from the wire read or the saved read. A typed write is a saved
  read. Thus a value in a patch is always in the value form, and no read validates.
- **Equality** follows STK-PAT-007. The generator sets a second flag on a root whose shape has
  no float, no map, no multimap, no keyed map, no set, no text, no NBT and no stack. Two values
  of such a type are equal when their bytes are equal. For each other type, `ValueView::same`
  walks the two values by the shape: a map, the keys of a multimap and a set without
  order, a float by STK-EQ-005, a free NBT by STK-EQ-006, a stack by its patch.
- **The exceptions of STK-PAT-007.** STK-SHP-017 is the kind `Set`. STK-SHP-027 states that the
  order of the property groups of a profile has no effect and that the form of the profile has
  an effect. The kind `Multimap` gives the first statement. The kind `Choice` gives the second,
  because the value holds the tag of its form. The 4 samples of `profile` pass the walk.
- **The hash of a value in a hash map** walks the same shape. It gives only the length of a
  map, of a multimap and of a set. It skips a float, a text, an NBT and a stack, as `Lore` and
  `Tool` skip a part today.

### The decisions from the walk

The walk left three questions. Each answer is a decision of this RFD, with its reason from
RFD 2. Section "The edits to the specification" lists the text that each answer changes.

**1. A default is one rule for the reader and the writer.** STK-SHP-065 states that a default
"states nothing about a writer". This RFD does not keep that sentence.

- A field has a default when the shape file gives it one: a constant, or `{"field": X}`.
- The reader of each format takes the default when the field is absent.
- The saved writer omits the field when its value is equal to the default. `write: Always`
  turns that off for one field.
- The wire writer writes the Boolean `00` for an optional field whose value is equal to its
  default. A field that is not optional has no absent form on the wire, so it is always
  written there.
- The value holds the value of the field, never the absent form.

Reasons:

- "One way to do one thing": with the sentence of STK-SHP-065, a default is two concepts. One
  is in the shape file. The other is a writer rule in the text of one type, as STK-SHP-071 is
  for the sign text. The walk has one function, `field_default`, for both.
- "Simple where people build": an author of a shape learns one attribute and one exception
  word. Without the rule, each field with a default needs a sentence about its writer.
- "A claim is something that somebody can check": the rule is in the shape file, so the walk
  checks it against each sample. 100 fields have a default, and 4 of them name another field.
  Each saved column of the matrix passes. A sample checks the writer of a field only when it
  holds that field at its default value, and the author did not count those fields.
- The rule is the wider idea that RFD 2 asks a specification to state when it offers itself.
  The writer of the sign text is then no exception, and Q12 of `item-stack.md` closes.

The rule is true only together with `write: Always`. The word has 9 users in the shape file:
`show_icon` of the three effect nodes, three fields of the sign text, `title` and `author` of
the written book, and `decal` of `trim`.

**2. The cause decides where an order is free, not a list of types.** STK-SHP-070 names the
maps whose entry order is the choice of the writer, and it names `lock` for the keys of a
compound. The walk found the same difference in `container_loot`, in `map_decorations` and in
6 predicate samples. The rule has two causes, and each one is a property of a kind.

- **A compound in a network NBT has no order.** That is true for each value whose wire form
  holds a network NBT: `SavedNbt`, `TypedNbt`, `Nbt`, `Text`, and the value of a `KeyedMap` of
  `Predicate`. A compare of such bytes is a compare of trees. The value of a `Text` holds its
  tape, and the tape has the fixed order of the `Serialize` of `Text` (decision 1 of section
  "The decisions of step 5").
- **A map of the kinds `Map`, `KeyedMap` and the patch of a `Stack` has the order that its
  writer chose.** Equality ignores that order. A value keeps the order that it has, so a wire
  form that is read and written again has the same order outside a network NBT.
- This model writes the keys of a compound in the order of the fields of the shape. It writes
  the entries of a map in the order of the value.

Reasons:

- "The game decides behaviour and data": the game gives two orders of the enchantments in two
  runs, so an order is not data here. RFD 2 does not carry over a result that depends on
  order or timing.
- "A claim is something that somebody can check": a list of types is true until the next type.
  A rule by kind is checked by the walk for each type that uses the kind.
- "Nothing in the design stands in the way of scale": one input gives one output in this
  model. The order of the fields is a fixed order.

**3. The saved writer of a stack skips a component of a type with no saved form.** It does not
refuse the stack.

- STK-NET-009 decides it. A stack from the wire must have a saved form, and the check ignores
  each patch entry of a type that is not a saved type. Thus such a stack has a saved form, and
  that form has no key for the entry. A writer that refuses contradicts the rule.
- "Vanilla by default": the three types are not saved types (STK-TYP-002), so no save file
  has them. A world that cannot be saved because one stack holds `creative_slot_lock` is a
  defect that a player sees.
- "Correctness in the types": the skip is not a silent wrong value, because the type has no
  saved form by its declaration. The saved write of one value of such a type is another call.
  It has no result, and it gives an error that the caller can match.
- The mechanism is the root attribute `saved`. The walk of a patch reads it at the root lookup
  and skips the entry. No function names one of the three types.
- The hash of such an entry is not decided here. Q4 of `item-stack.md` is open.

The walk does not show this decision. Its saved write gives an error for such a root.
Experiment E38 of `item-stack.md` records one such stack: a stack of `minecraft:use_remainder`
with an entry of `minecraft:creative_slot_lock`. Its saved form has no key for that entry.

**The word `Clamp` stays.** The maintainer decided it before step 4: RFD 2 asks for an exact
match of the protocol, and experiment E35 shows that the game clamps. `Byte` keeps the two
words of `OutOfRange`. The text below gives the question as it was.

**The question of the word `Clamp`.** Deviation D16 refuses a word id out of its
list, because no conforming writer produces one. The same reason applies to an amplifier out
of `0..255`: the saved reader keeps 8 bits, so no writer of this model gives 300. With a
second deviation, `Byte` has one rule, the word `OutOfRange` ends, and the sample becomes a
case of a decode error. Against it: experiment E35 shows that the game clamps, and RFD 2 asks for an
exact match of the protocol. The recommendation of the author is the deviation. The
maintainer decides, as RFD 2 states for a deliberate difference. Until then the vocabulary has
the two words.

### The decisions of step 4

Step 4 left questions about the check, about the generator and about two tests. Each of the
11 answers is a decision of this RFD. One rule decides the questions about levels: the check
does not count a level that the saved writer does not write. STK-TPL-009 counts the tree that the writer writes,
and STK-TPL-010 states that a stack with the NBT depth 512 is valid. Thus a count that is too
high refuses a valid stack. A count that is too low is safe, because the reader of the value
refuses the stack after the check.

One exception to the rule is open. The saved writer omits a field whose value is equal to its
default, for example an empty list. The check counts the level of that empty list or map,
because the table does not hold the value of a default. The step that gives the table the
default values removes the exception.

**1. A list with `single: Bare` and one element adds no level.** The saved writer writes that
list as its element, so the tree has no List tag (STK-TPL-009). A list with `Bare` and zero or
more than one element adds one level, as each other list does. A `Repeat` with `IntArray` adds
no level, because an array tag does not count. A record with `bare` adds one level, because the
writer always writes the record.

**2. The check does not check the range of an int or of a float.** `item-stack.md` states for
each table of section 8: "The reader of the wire form does not check the range, unless the rule
states a check." A value out of its range has no valid saved form, and STK-NET-009 refuses the
stack. That check needs the saved form, so it comes with the saved read by shape in step 6. The
typed read does it today for the 44 types. The check of step 4 applies only the rules of the
wire form: a word id of the list (STK-SHP-005), a boolean byte of `00` or `01`, a `Byte` with
`Error` and the length of a string. It also applies the `max` of a list, a multimap, a keyed
map and of slots. STK-SHP-073 of `item-stack.md` states which reader applies each `max`.
The `min` of a list and `chars` of a string are rules of the saved form, and the check does not
apply them.

**3. The check adds no level for a network NBT.** The kinds are `Text`, `Nbt`, `TypedNbt` and
`SavedNbt`. The NBT reader refuses one NBT that is deeper than 512 levels (TXT-NBT-005), and
the check keeps that limit.

- For `Text` and `SavedNbt`, the bytes can be deeper than the saved tree. The writer writes a
  plain text as one string, and it drops a key that the shape does not have. A count of the
  bytes can refuse a valid stack.
- For `Nbt` and `TypedNbt`, the bytes are the saved tree, and the sum is exact. That sum needs
  an NBT reader that starts at a level. `mcrs_minecraft_nbt` has no such reader. The wire read
  into the value form adds it, with the exact count for the other two kinds.
- Until then the typed read refuses such a stack, as it does today. A test states for each row
  of the boundary table of STK-TPL-010 which reader refuses it.

**4. `Unit` adds one level, and `SavedNbt` of `Unit` follows decision 3.** STK-SHP-009 states
that the saved form of a unit is the empty map, and STK-TPL-009 states that an empty Compound
tag counts. Thus the check refuses a `Unit` at a level above 512. The value of a removal entry
is the same empty map, and it has the same rule. The wire form of `intangible_projectile` is
one network NBT. Its saved read is the read of the node `Unit` from that NBT: a Compound tag
with each key ignored, and an error for each other tag (STK-SHP-009). That read comes with the
saved read by shape in step 6. The check of step 4 only bounds the NBT.

**5. The generator refuses a node that reaches itself with no level between.** Such a cycle is
possible in the shape file: `{"optional": {"use": "a"}}` as the node `a` is one. The check
would then recurse one time for each byte of the input, and STK-TPL-010 forbids a reader that
overflows its stack. An edge adds no level when it is the item of `optional`, of a list with
`single: bare`, of a `repeat` with `int_array`, the inline shape of `entry_or_inline`, a case
of `choice`, or the node of `saved_nbt`. The generator stops with the names of the nodes of the
cycle. The shape file of this game version has no such cycle: each recursion of it passes a
level.

**6. The check refuses a value of each type, also of a type with no typed model.** The 78
types that the patch holds as bytes had no check of their content before step 4. The rules of
the wire form apply to each type: STK-SHP-005 states its rule for "each list of names of
section 8". After step 8 the bytes are the value, and "no read validates" is true only when
each value passed the check. Thus the frame refuses 31 recorded reads of the reference: 29
with a word id out of its list (deviation D16) and 2 with an inline painting variant
(STK-SHP-062, deviation D14). The typed decoder of `protocol_game` still reads them as the
reference does. That decoder ends in step 8, and the test of the frame pins the 31 cases.

**7. The generator reads the shape file into one flat table.** A node of the file model holds
the index of each node below it, as the generated table does. No type of the model holds
itself, so no type needs a parameter to hide a cycle of types. The seed of a shape pushes its
node and gives the index.

**8. The generator gives equal nodes one index.** A node that is not a named node gets the
index of an equal node that exists. The table has 299 nodes in place of 549. This follows from
"equal nodes give equal results below each root".

**9. The generated file is formatted.** It has no `#[rustfmt::skip]`. `Field::new` takes the
name, the node and the default, and `written_always` and `not_held` set the two other
attributes. With the struct form of a field the formatted file had 3526 lines, more than the
limit of 2000 of `long-file`. It has 1408 lines now.

**10. Each function of the check that calls the check again is small.** STK-TPL-010 forbids a
reader that overflows its stack. The first check of step 4 read each kind in one function, and
a chain of block predicates overflowed a stack of 2 MiB in a debug build before it reached the
level 512. Each kind that holds a
node now has a function of its own, and the kinds that hold no node share one function that
does not call the check again. The test of the chains at the limit runs on the default stack
of a test thread.

**11. A chain of block predicates has 2 levels for each step.** The record of the block
predicate is one Compound tag, and its map `components` is a second one (STK-TPL-009). Thus a
chain of `minecraft:can_place_on` fits with 255 steps, and the check refuses 256. The test of
the frame before step 4 had 511 steps, which was the count of the calls of the old skip and
not a count of levels. The first check of step 4 refuses 511 steps also, when it has enough
stack. The specification decides, so the row of the test has 255.

**The limits of the shape file.** STK-SHP-073 and deviation D17 of `item-stack.md` state which
reader applies each `max` of the shape file. The reader of the wire form and the reader of the
saved form apply each `max` that no network NBT holds. No reader applies a `max` in a network
NBT: `predicates` of an item predicate and the value of `minecraft:debug_stick_state`.
Experiment E39 gives the samples.

### The decisions of the name tables

The implementer of step 4c stopped: the wire read cannot resolve each name. The author measured
these facts at commit `a9ec5a9ab`.

- The shape file names 35 registries: in `entry`, `entry_set`, `entry_or_inline`, `typed_nbt`,
  the `entry` tag of a `choice` and the `keys` of a `keyed_map`. 13 of them are in an
  `entry_set`, so their tags occur in a value.
- `NameTable` of `item_stack` has 15 registries and 2 tag tables, for blocks and for entity
  types. 20 registries have no table, for example `damage_type`, `jukebox_song`,
  `villager_type` and `cat_variant`. 11 registries of an `entry_set` have no tag table:
  `attribute`, `banner_pattern`, `damage_type`, `enchantment`, `item`, `jukebox_song`,
  `mob_effect`, `potion`, `trim_material`, `trim_pattern` and `villager_type`.
- Today the 78 byte types keep an entry id and a tag as bytes, so the reader accepts
  `#minecraft:is_fire` in `damage_resistant` with no check. A read that resolves each name
  through the tables of today refuses that value.
- `RegistryNames` of `item_registries` maps 14 registries through a hand list, and it holds two
  typed tag tables. `Registries` holds the names and the tags of each registry of
  `registry_catalog` and of the data pack. A data-pack registry that no plugin declares gets a
  declaration with names only. `Registries` finds a name by its key (`id_of`, `names_of`), and
  it gives the tags of a key only as an iterator (`tags_of`).
- Each production read and write of a wire stack uses `RegistryNames`, but one:
  `vanilla_item_entity` writes through `ItemTable`, which names only the items. The wire write
  names the type id of each typed patch entry through the host, so that write fails today with
  `UnregisteredType` for each stack with such an entry. The item entity then has no wire form.

The answers are 10 decisions of this RFD. Step 4c-0 makes them.

**1. Each read resolves each name, and each registry that the shape file names has a table.** A
table holds the entries and the tags of one registry. The wire read checks each entry id and
each tag in the same way for each table. Reason: STK-SHP-002 states for each registry that an id
that names no entry is an error in each format. One rule for each table is "one way to do one
thing" of RFD 2. The value form holds a dense id, and a dense id has a meaning only through a
table.

**2. The generator writes `NameTable` into `item_shape`.** The generator collects each registry
that the shape file names in the six places above. It always adds `item` and
`data_component_type`, because the frame of a stack and its patch name them. It writes
`name_table.rs` with three items:

- one variant for each registry, in the order of the key;
- the constant `NameTable::ALL`;
- the function `NameTable::registry`, which gives the key.

A variant is the path of the key in upper camel case, so `ComponentType` becomes
`DataComponentType`. The generator stops when a registry is not in `registries.json` and not in
the entries of `names.json`.

- Reason: the set is data of the shape file (section "Data-driven, not hardcoded" of
  `AGENTS.md`). A hand list gets out of date with the next shape file.
- `item_shape` owns the enum, because its shapes name the tables and its wire read resolves
  them. The key crate does not get it, for the reason of section "The crates" about `shapes.rs`.
- `Shape::Entry`, `Shape::EntrySet`, `Shape::TypedNbt`, `Shape::EntryOrInline` and
  `Tag::Entry` hold `NameTable` in place of the key string of step 4a. Reason: a host matches
  an enum, the compiler checks that match, and no read compares strings.

**3. A tag is an aspect of the table of its registry.** `BlockTag` and `EntityTypeTag` end.

```rust
pub trait NameIds {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16>;
    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> { None }
}

pub trait IdNames {
    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>>;
    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> { None }
    fn lists_tags(&self) -> bool { false }
    fn tag_members(&self, table: NameTable, id: u16) -> Option<&[u16]> { None }
}

pub struct NoNames;
```

- A reader needs `NameIds` and a writer needs `IdNames`. A bound names only the direction that
  the code uses, so a host of one direction cannot reach the other direction.
- `id` and `name` define the aspects, so they are required. The other methods have a default
  body that gives `None` or `false`. Reason: section "How a kernel reads the world" of `AGENTS.md`.
- A default refuses a tag and never accepts one. A host without tags thus gives an error, never
  a wrong value.
- `NoNames` is the one empty host, in `name_lookup.rs` of `item_shape`. The private `NoNames` of
  `item_model` ends.
- An error that names `BlockTag` or `EntityTypeTag` today names the table of the registry, with
  the variant `UnknownTag` beside `UnknownEntry`. That is true for `WireError` and `SavedError`
  of `item_stack`, and for `ShapeError` of `item_shape` in step 4c.

**4. The production host has no hand list.** `RegistryNames` finds the key of a table through
`NameTable::registry`, and it finds the names and the tags of that key in `Registries`.
`NAMED_REGISTRIES` and the two typed tag fields end. `Registries` gets `tag_id_of` and
`tag_name_of` beside `id_of` and `names_of`. The items stay with `ItemTable`, as today.

- Reason: `Registries` holds the names and the tags of each registry already. With only the
  iterator `tags_of`, each tag read is a linear search.
- A tag that a reload removes keeps its number and its name, and it has no members (`number`
  in `builder.rs` of `registries`). Thus a value with that dense id still writes the name, and
  it contains no entry (STK-SHP-031). A new read of the name gives an error. No question stays
  open.
- `vanilla_item_entity` takes `RegistryNames`, as `inventory_server_sync` does. That repairs
  the wire form of an item entity with a typed patch entry now. After step 4c the wire write
  also needs the name of each tag, and `ItemTable` has no tags.

**5. The test hosts read the two reports.** `mcrs_minecraft_item_stack_fixtures` gets the host
`ReportNames`, which a `LazyLock` builds one time.

- A static registry has the order of `protocol_id` in `registries.json`. A data-pack registry
  has the order of its entries in `names.json`. A tag id is the index of the tag in `names.json`.
  A registry without a key in its `tags` has no tag.
- Reason: STK-SHP-065 states that the wire form of each sample uses these numbers. The readers
  of `tools/mcrs_minecraft_reports` exist, so no reader is new.
- `Names` has a hand list. It has the numbers of the reports for 13 registries. For
  `map_decoration_type` and for the two tags it has invented numbers: `red_x` is 1 in `Names`
  and 26 in `registries.json`. Thus `Names` stays, as `IndexedNames` and `DenseNames` do. Each
  of the three gives numbers to small tests.

**6. The copy flag excludes each node that names a table.** Before this decision, a root with an
`Entry` and no row of section "The value" got the flag. A copy then skips the check of its id. A
count of the shape file by a script gives 64 of the 122 roots with the flag, in place of 96. The
generator gives the count that applies.

**7. The two flags are one root record.** `COMPONENTS` becomes an array of `Root`.

```rust
pub struct Root {
    pub node: NodeId,
    pub wire: WireRead,
    pub equality: Equality,
}

pub enum WireRead { Copy, Walk }

pub enum Equality { Bytes, Walk }
```

- The generator writes the flags in step 4c. A table that a test or a host builds by hand gives
  `Walk` for each flag. That value is correct for each root and only slower.
- `PREDICATES` stays an array of `NodeId`. A predicate value is never a patch entry, so no flag
  applies to it.
- Reason: a word at the use and not a `bool` (section "Rust style" of `AGENTS.md`). One array
  keeps a root and its flags together.

**8. The bare entry form reads each type.** Today `read_bare_value` refuses each of the 78 byte
types with `UnsupportedComponentType`, and the check of the frame accepts them. STK-NET-002
states that a reader must know the wire form of each component type. No deviation of
`item-stack.md` records the refusal.

- In step 4c the bare read reads a byte type through the wire read (the wire read of `item_shape`), as the read with a length
  prefix does. `UnsupportedComponentType` then has no source, and it ends.
- Two tests expect the refusal. In `tests/it/wire.rs` of `item_stack`, the row of type 60
  with the value `0a 00` then expects the error of the shape, or it moves to the reads when the
  shape accepts it. In `tests/it/item/reference/golden.rs` of `protocol_clientbound`, the sword
  with `creative_slot_lock` then reads, and the test expects that patch entry.
- The change brings the code to the specification. Step 4c is `feat`, and the specification
  needs no edit.

**9. An unknown tag or entry is an error for each registry.** STK-SHP-002 decides the entry ids
of each registry. STK-SHP-077 states that a tag or an entry that does not exist is an error in
each format, for each registry of an entry set.

- The wire read gives `UnknownTag` or `UnknownEntry` for such a name.
- The value form never holds a name. An entry set with a tag holds the dense tag id, as section
  "The value" states.
- The rule gates step 4c, not step 4c-0. Each table holds its tags, because STK-SHP-002 decides
  each entry id.

**10. The move of the trait is one pull request.** It changes the imports of about 50 files in 13
crates outside the crate group `item`. Reason: a move of a trait breaks each user at the same
time. A re-export in `item_stack` is a second path to one item. One pull request for each crate
group leaves the workspace broken between them. Outside `item`, the diff has only imports, the
renamed variant and the arms of the test hosts. This is an exception to the split rule of
`AGENTS.md`, and the owner can refuse it.

### The four codecs

| Codec | Form in this model |
|---|---|
| Wire check | the wire check of `item_shape`; a copy for a type with the flag |
| Wire read and write | `read_wire` and `write_wire` of `item_shape_codec`; a copy for a type with the flag |
| Saved write, to NBT or JSON | `impl Serialize for Saved<'_, L>` of `item_shape_codec`: a walk of the bytes by the shape |
| Saved read, from NBT, JSON or the command form | `impl DeserializeSeed for SavedSeed<'_, L>` of `item_shape_codec`: it writes the bytes of the value |
| Hash | the saved write into the hash serializer that `node_serializer.rs` has today |

The patch map uses the third rule of `.agents/rules/codec.md`: a `MapAccess` visitor reads the
component name, resolves its shape, and calls `next_value_seed`. `L` is `NameIds`.
The saved read gives an error at load for a missing field, a bad range or an unknown name.

### Typed access

```rust
pub trait Values {
    fn value(&self, component: ComponentType) -> Option<ValueRef<'_>>;
}

pub trait Typed<'a>: Sized {
    const TYPE: ComponentType;
    fn read(value: ValueRef<'a>) -> Option<Self>;
}

pub trait TypedWrite<'a>: Typed<'a> + Serialize {}

pub trait Holds<'a, T> {
    fn get(&'a self) -> Option<T>;
}

pub struct NoComponents;
```

- `ValueRef` is a cursor: the bytes, the node and the table. Its method `view` gives
  `Result<ValueView, ShapeError>`. The enum `ValueView` has one variant for each family of
  kinds: a leaf, an optional value, the elements of a list, a set, a multimap or the slots, the
  entries of a map or a keyed map, an entry, an entry set, a case of a choice, a stack, a free
  NBT and a typed NBT. That is 11 variants. A long, a position and bounds are leaves. An
  element of the slots is an optional stack. `Record::field` gives one field of a record by its
  index.
- A typed reader matches the variant that it expects and gives `None` for each other variant
  and for an error. Thus a typed reader that disagrees with the table gives `None`. It never
  gives a wrong value, and it never panics.
- An entry set gives a dense tag id or dense entry ids. No read resolves a name.
- A typed value is a view. `Damage` holds an `i32`. A view of a list holds a cursor and gives an
  iterator. No read allocates.
- A reader states its types: `stack: &'a (impl Holds<'a, MaxStackSize> + Holds<'a, Damage>)`.
- `StackWithTable` is the one host of `Values`. It gets `Holds<T>` for each `T`.
  `NoComponents` is the one empty host. No other type implements `Values` or `Holds`.
- A value that nests in another value is not a component type. Its reader is a `pub(crate)`
  inherent function that takes a `ValueRef`. It has no `Typed` implementation. `SwingAnimation`
  inside `AttackAnimation` is an example.
- `Values::value` gives the effective component of STK-PAT-002. The host with the prototype
  table is `StackWithTable` of `item_table`.
- A write goes through `TypedWrite` and `SavedSeed`: the typed value gives its saved form, and
  the seed writes the value form. Section "The decisions of step 7" gives the cursor and the
  write. The saved form of a value that holds a registry id carries the id as an integer, because
  a `Serialize` has no names. A write of such a value reads the entry by id.

### Five component types in this model

The declaration is in the notation of the shape file. The generator writes the nodes.

**A scalar: `max_stack_size`.**

```json
"minecraft:max_stack_size": { "int": { "min": 1, "max": 99 } }
```

The wire form is one var-int. The saved form and the hash are one int. No Rust type is in a
codec. `MaxStackSize(i32)` is a typed view in `item_stack`, because the stack rule STK-EQ-004
reads it.

**A list of records: `tool`.**

```json
"minecraft:tool": { "record": [
  { "name": "rules", "shape": { "list": { "item": { "record": [
    { "name": "blocks", "shape": { "entry_set": "block" } },
    { "name": "speed", "shape": { "optional": { "float": { "min": 0.0, "min_exclusive": true } } } },
    { "name": "correct_for_drops", "shape": { "optional": "bool" } } ] } } } },
  { "name": "default_mining_speed", "shape": { "float": "any" }, "default": 1.0 },
  { "name": "damage_per_block", "shape": { "int": { "min": 0 } }, "default": 1 },
  { "name": "can_destroy_blocks_in_creative", "shape": "bool", "default": true } ] }
```

The wire form writes each field. The saved form omits a field that has its default value, as
`saved_form.rs` does today. In the saved form the entry set is a tag name, one name or a list
of names. In the value form it is a dense tag id or a list of dense ids. The typed view of
`Tool` lives with the kernel that reads it. Today that is `loot_condition`.

**A holder of templates: `container`.**

```json
"minecraft:container": { "slots": { "max": 256 } }
```

`Slots` is a list of optional stacks on the wire. In the saved form it is a list of records
with `slot` and `item`, and an empty slot has no record. The wire read drops the empty slots at
the end, as `Container::new` does today. The walk of a stack calls the walk of the patch again,
with the depth limits of `nbt_level.rs`. The cursor gives each slot as a borrowed stack. No
type `Container` exists, so no value type holds a template.

**A value that the engine reads: `damage`.**

```json
"minecraft:damage": { "int": { "min": 0 } }
```

```rust
impl<'a> Typed<'a> for Damage {
    const TYPE: ComponentType = ComponentType::DAMAGE;

    fn read(value: ValueRef<'a>) -> Option<Self> {
        match value.view() {
            Ok(ValueView::Leaf(Leaf::Int(damage))) => Some(Self(damage)),
            _ => None,
        }
    }
}

impl<'a> TypedWrite<'a> for Damage {}
```

`Damage` is in `item_stack`, because section 7 of `item-stack.md` owns the four types of the
count and the damage. A system reads it with `stack.get()`.

**A text: `lore`.**

```json
"minecraft:lore": { "list": { "item": "text", "max": 256 } }
```

The wire form of a text is a network NBT. The value holds the tape of the text (decision 1 of
section "The decisions of step 5"). The saved write replays that tape into the serializer. The
saved read takes a text in each form that `text-component.md` accepts and writes the tape. The
tooltip is the one reader. It reads each line of `Lore` as one tape, and it gets a `Text` from a
line when the hovered stack changes. The tooltip does this through private functions over
`ValueRef`. `Lore` has no Rust type.

### The irregular types

Each type that the spike found irregular has a shape of the kinds and the attributes above.
No type has a function of its own.

| Type | Shape |
|---|---|
| `profile` | A `Choice` with a boolean wire tag and no saved tag. The order of the cases is the full profile, then the partial profile. The record of the partial profile has `bare` on `name`. `id` is a `Repeat` of 4 `FixedInt` with `IntArray`. `name` is a `String` with `chars`. `properties` is a `Multimap` with the key `name`. The record of a property has `bare` on `value`. |
| `potion_contents` | A `Record` with `bare` on `potion`. Its effect node is not the node of `consumable`: the field `hidden_effect` has `held: No`. |
| `jukebox_playable` | An `EntryOrInline` with `WireOnly`. |
| `lock` | A `SavedNbt` of the item predicate: an optional `EntrySet`, an optional `Bounds`, a `KeyedMap` of `Component` and a `KeyedMap` of `Predicate`. |
| `can_place_on`, `can_break` | A `List` with the minimum 1 and `Bare`. The block predicate has an `Nbt` with `Snbt`, the two keyed maps, and a `Map` from a string to a `Choice` with no saved tag. |
| `consumable`, `death_protection` | A `Choice` whose tag is an entry of the registry of consume effect types, with the key `type` in the saved form. |
| The two sign types | The `default` of the filtered lines is the field of the lines. |
| `rabbit/variant`, `tropical_fish/pattern` | A `Word` with stated ids. |
| `container_loot`, `lodestone_tracker`, `tooltip_display`, `container` | A `Long`, a `Position`, a `Set` and `Slots`. |

Three rows have a weak base, and this text does not hide that.

- `held: No` gives the rule of STK-SHP-042 for the wire. That paragraph has the provenance
  `design`, and U4 of `item-stack.md` is open.
- STK-SHP-069 states the inline song of `jukebox_playable` now, and the shape file has it.
  Q10 of `item-stack.md` is open: the reader of `painting/variant` refuses the inline case, and
  the reader of `jukebox_playable` reads it.
- The saved reader takes the map form of the properties in an order that the specification
  leaves open.

### The shapes of the predicate types

A value of `lock`, `can_place_on` or `can_break` holds predicates, and a predicate holds bounds.
The hash of a value comes from its saved form (STK-HSH-004). Thus a value that keeps
`{"min":5,"max":5}` has a hash that the client does not compute. A predicate as a free NBT is
not an answer.

- The shapes of the 15 predicate types are in `item-component-shapes.json`, in a section
  `predicates`. The specification author owns them. Section 3.3 of `predicates.md` is their
  prose.
- The generator reads the registry `minecraft:data_component_predicate_type` and applies the two
  checks of section "Where the set is closed" to that section.
- `shapes.rs` holds a second array of roots, with the index of the predicate type id.
  `item_shape` needs no new dependency: `item_component_key` holds those keys today.
- One description stays. The shape is the decoder of a predicate in each format.
- `predicate` has a baked form of an item predicate today, in `baked_item_predicate.rs`. It
  makes that form from a value through the cursor, one time at load. `loot_condition` and
  `loot_table` name the serde type of `item` today, and they read a value in the same way.
- The serde decoder of `item` ends in step 11 of the migration. `item` gets no new dependency,
  so it stays the witness of K.
- A predicate type is not a component type. The count of 122 and the patch do not change.

Each of the 15 predicate types has a shape and one sample now (STK-SHP-068). Each sample is a
value of `can_break`, and it passes each column of the walk. No predicate type added a kind.

### Where the set is closed

1. **The declaration.** `docs/spec/fixtures/item-component-shapes.json` is the machine form of
   section 8 of `item-stack.md`. The specification author owns it. An implementer never edits
   it without a rule of the specification.
2. **The generator.** `cargo run -p mcrs_minecraft_keys_generator` reads the declaration and
   `registries.json`. It stops when a registry entry has no shape, or a shape names no registry
   entry. It does the same for the predicate types. It reads each default component of the
   1686 item definitions through its shape and stops at the first error. Then it writes `shapes.rs`.
3. **The compiler.** The roots are an array of length `DataComponentType::COUNT`. A key file
   without its shape file does not compile.
4. **The tests.** The tests of `item_stack` with recorded bytes and recorded hashes stay. One
   test over a table reads each recorded stack, writes it and compares the bytes.

The compiler does not check a `match` on each value type, because no such `match` exists. A
codec has one arm for each shape kind, and the compiler checks that `match`.

### Where each typed view lives

| Typed view | Readers | Crate |
|---|---|---|
| `MaxStackSize`, `MaxDamage`, `Damage`, `Unbreakable` | `engine_inventory_click`, `vanilla_item_entity`, `vanilla_inventory`, `item_tooltip`, `item_model`, `loot_table` | `item_stack`: section 7 of `item-stack.md` |
| `Equippable`, with `EquippableSlot` and `SlotGroup` | `inventory_menu`, `engine_inventory_click`, `player_holders` | `item_equipment`, a new crate |
| `SwingAnimation`, `SwingKind`, `AttackAnimation`, `InteractAnimation`, `PiercingWeapon` | `vanilla_swing`, `vanilla_block_place` | `vanilla_swing`: the swing kernel `swing` is listed in `NO_STD_PACKAGES`, so it holds no stack crate |
| `Enchantments` | `vanilla_death`, `player_holders`, `loot_condition` | `enchantment`; each of the three holds it today |
| `AttributeModifiers`, `AttributeModifier`, `ModifierDisplay` | `item_tooltip`, `predicate`, `loot_table` | `item_equipment`, beside `SlotGroup` |
| `TooltipDisplay` | `item_tooltip` | a private type of `item_tooltip` |
| `CustomName`, `ItemName`, `Lore`, `Rarity`, the painting line | `item_tooltip` | no type: private functions over `ValueRef` in `item_tooltip` |
| `ItemModel` | `item_icon` | no type: a private function over `ValueRef` in `item_icon` |
| `DyedColor`, `Trim`, `BlockState`, `FireworkExplosion` | `item_model` | no type: private functions over `ValueRef` in `item_model` |
| `CustomModelData`, `PotionContents` | `item_model` | private views of `item_model` |
| `AttackRange` | `gui_hud` | a private type of `gui_hud`, until a kernel of `reach.md` reads it |
| `MapDecorations`, `ContainerLoot`, `Tool`, `Food`, `LodestoneTracker`, `CustomData`, `SuspiciousStewEffects`, `OminousBottleAmplifier`, `Instrument`, `Fireworks`, `BannerPatterns`, `Container` | none | no type: a reader that appears later adds its own view |
| `MapId` | `item_tooltip` | a newtype beside `MapSummary` in `item_tooltip`, read by a private function over `ValueRef` |
| `Profile` | `item_tooltip` | no builtin arm: private functions of `item_tooltip` read the shaped value |
| `EnchantmentGlintOverride`, `BundleContents`, `ChargedProjectiles`, `Bees` | `item_model` | no type: private functions of `item_model` over `ValueRef` |

- A view with one reader is a private type of that reader. It needs no crate and no witness.
- A value that a reader only tests for presence or reads as one scalar or one text gets no type.
  The reader calls a private function over `ValueRef`.
- `AttributeModifiers` has three readers: `item_tooltip`, `predicate` and `loot_table`. It lives in
  `item_equipment`, because its `slot` is a `SlotGroup`. The view is `Copy` and borrows the bytes
  of the stack. It holds no heap. Its entry holds `Id<Attribute>`, a `ResourceLocation<'a>`, an
  `f64`, a `ModifierOperation`, a `SlotGroup` and a display that holds a `TextTape<'a>`.
- `AttributeId(u16)` of `item_component` ends and `Id<Attribute>` replaces it. The
  `AttributeId(i32)` of `attribute_key` stays.
- `loot_table` is the one writer of `AttributeModifiers`. It writes through `TypedWrite`.
- A view with two or more readers lives in the existing crate of its domain. Only the
  equipment has no such crate.
- `item_tooltip` reads the enchantment map through the cursor. It prints a name for each dense
  id and needs no type of `enchantment`.
- The other component types have no reader and get no Rust type. A reader that arrives later
  writes one view in its own crate.
- `predicate` and `model` compare and read a value by its type id. They use the saved read and
  `ValueView::same`. The `match` of 44 arms in `component_holder.rs` goes away.

### The crates

| Crate | Layer | Entries | Files | Depends on |
|---|---|---|---|---|
| `item_component_key` | 4 | 13 | the 10 of today, `data_component_type_keys`, `data_component_type_flags`, `component_type` | as today |
| `item_shape` | 4 | 11 | `lib`, `shape`, `shapes` (generated), `shape_table`, `shape_error`, `name_table`, `name_lookup`, `wire_check`, `tape`, `value_ref`, `holds` | `item_component_key`, `wire`, `nbt`, `text`, `resource`, `serde` |
| `item_shape_codec` | 4 | 10 | `lib`, `value_reader`, `wire_writer`, `saved`, `saved_seed`, `written`, `lenient_value`, `number_seed`, `scalar`, `stack_key` | `item_shape`, `item_component_key`, `wire`, `nbt`, `nbt_serde`, `snbt`, `text`, `resource`, `serde` |
| `item_stack` | 4 | 15 | `lib`, `item_template`, `patch`, `patch_entry`, `patch_key`, `undecoded_wire_value`, `item_stack`, `prototype`, `prototypes`, `opaque_component`, `saved_error`, `damage`, `max_damage`, `max_stack_size`, `unbreakable` | `item_component_key`, `item_shape`, `resource`, `serde` |
| `item_stack_saved` | 4 | 8 | `lib`, `saved`, `saved_bytes`, `saved_key`, `tag_number`, `slot_stack`, `nbt_depth`, `nbt_bytes` | `item_stack`, `item_shape`, `nbt`, `nbt_serde` |
| `item_stack_wire` | 4 | 14 | `lib`, `wire`, `wire_error`, `wire_frame`, `wire_scan`, `wire_stack`, `wire_stack_with_length`, `var_int`, `prefixed_value`, `entries`, `nbt_level`, `check_saved_form`, `hashed_stack`, `hashed_component` | `item_stack_saved`, `item_shape`, `wire` |
| `item_stack_hash` | 4 | 8 | `lib`, `hash_stack`, `hash_scratch`, `hash_error`, `node_hash`, `node_serializer`, `array_serializer`, `unhashable` | `item_stack_wire`, `item_shape`, `nbt`, `nbt_serde` |
| `item_equipment` | 4 | 7 | `lib`, `equippable_slot`, `slot_group`, `equippable`, `attribute_modifiers`, `attribute_modifier`, `modifier_display` | `item_shape`, `item_component_key`, `attribute_key`, `resource`, `resource_id`, `serde` |
| `item_tooltip` | 4 | 15 | the 14 of today and `tooltip_display` | as today |
| `item_table` | 4 | 9 | the 7 of today, and `stack_with_table` and `stack_view` of `item_stack` | `item_stack_saved` |
| `swing` | 4 | 3 | the 3 of today | none |
| `enchantment` | 4 | 5 | the 4 of today and `enchantments` | `item_shape`, a new line of its manifest |
| `item_component` | | 0 | the crate ends | |

- `item_shape`, `item_stack` and `item_stack_hash` are `#![no_std]` with `alloc`.
  `item_stack_saved` and `item_stack_wire` use `std`: the NBT reader reads from
  `std::io::Cursor`, and `Encode` of `wire` writes to `std::io::Write`. `item_stack` has `serde`,
  because `Damage` and `MaxStackSize` implement `Serialize` for `TypedWrite`.
  `item_shape` has `serde` for `TextTape` and for the saved codecs. `serde` adds no crate to the
  build of `item_shape`, because `resource`, `wire` and `nbt` take it.
- `shapes.rs` is in `item_shape`, not in the key crate. `item` and `registry_catalog` take the
  key crate for its keys, and they must not get `wire` and `nbt`. Determination 10 of RFD 14 is
  about key files. A shape table is not a key file. The generator writes owner files outside
  key crates today.
- `item_shape` and `item_stack` have 15 entries after step 9. Until step 9 the frames stay
  in `item_stack`.
- Step 9 moves `wire_stack.rs`, `wire_stack_with_length.rs`, `hashed_stack.rs` and `WireError`
  to `item_stack_wire`. `kind.rs` stays in `item_stack`. `protocol_serverbound` holds
  `item_stack_wire` and no `item_stack_hash`.

**The counts of `shallow-module`.** The numbers are a design count from the lists of this RFD.
No lint ran. A crate fails when it shows more than 7 functions, one list is longer than 7, and
it hides no more functions than it shows.

| Crate | Shown | Hidden | Longest list | Result by design |
|---|---|---|---|---|
| `item_shape` | about 14: the lookups of `ShapeTable`, `NameTable::registry`, the wire check, `ValueRef::new` and `view`, the wire read and the wire write, `Saved::new`, `SavedSeed::new`, the 3 trait methods | about 70: the bounds and the skip of each kind, the read and the write of each kind, the walk of the saved form, the depth, the map compare | 4, the name traits | it passes |
| `item_stack` | 16 or fewer | 14 or more | `ItemStack`, 7 | it passes only because no list is longer than 7 |
| `item_stack_saved` | about 8 | about 16 | short | it passes |
| `item_stack_wire` | about 10 | about 27 | short | it passes |
| `item_stack_hash` | 2 | about 110 | 1 | it passes |
| `item_equipment` | 6 | 0 | 2 | it passes |

The hash of a value is an implementation of `Hash`, and its equality is `ValueView::same`. A function
in a trait implementation is not in the count, and an iterator of the cursor is a trait
implementation. The count of a list is the count of one `impl` block. The pull request of each
crate gives the full count of RFD 29.

The rows of the stack crates are design counts. Only the result is measured, with
`deslop-please` 0.2.0. With `exact` and `exact_option`, `item_stack` failed, because `ItemStack`
showed 8 functions. Step 9 makes the equality of two stacks the `PartialEq` of `ItemStack`.
`ItemStack` then shows 7 functions, and the crate passes. All five crates of step 9 pass.

### The pair table

The seven parts are K (`item_component_key`), S (`item_shape`), T (`item_stack`), V
(`item_stack_saved`), W (`item_stack_wire`), H (`item_stack_hash`) and E (`item_equipment`). The
edges are K below S, S below T and E, T below V, V below W, W below H. A move into `item_table`,
`swing` or `enchantment` is a move to the existing owner and needs no test (RFD 14).

| | S | T | V | W | H | E |
|---|---|---|---|---|---|---|
| K | `registry_catalog` | `registry_catalog` | `registry_catalog` | `registry_catalog` | `registry_catalog` | `registry_catalog` |
| S | | `item_shape` | `item_shape` | `item_shape` | `item_shape` | `item_shape` |
| T | | | `protocol_clientbound` | `protocol_clientbound` | `protocol_clientbound` | `inventory_menu` |
| V | | | | `inventory_file` | `inventory_file` | `inventory_menu` |
| W | | | | | `engine_registries` | `inventory_menu` |
| H | | | | | | `inventory_menu` |

How to read a witness:

- `item` holds `item_component` only for the registry keys. Its manifest also names
  `item_stack`, and no source file uses it. So `item` holds T, and it is not a witness.
- `inventory_menu` holds `item_component` today only for `EquippableSlot`, and it holds no
  stack crate. That is measured. After the move it holds E, S and K.
- `protocol_serverbound` names only `HashedStack` and `WireStackWithLength`. After step 9 it
  holds W, and through W it holds V, T, S and K. It holds no H. Frame decoding checks each value
  with `SHAPES`, so a frame crate without S is not possible.
- `registry_catalog` holds K and no other part. That is measured after step 9.
- `protocol_clientbound` holds T and no V, W or H. That is measured after step 9.
- `engine_registries` reads a wire stack, so it holds W. It holds no H. That is measured after
  step 9.
- `vanilla_swing` holds the views of the swing group. After group G1 of decision 9 of section
  "The decisions of step 7" it holds S and K. The kernel `swing` holds none of the stack crates,
  because it is listed in `NO_STD_PACKAGES` and `item_shape` needs std. The witness in the
  column T and the row S is `item_shape`, which holds S and none of the parts above it.
- `inventory_file` holds `item_stack` and not `item_table` today. It reads and writes the
  save, so it holds V. Its `src/` names no hash item. Both facts are measured.

Each witness is true only after the step of the migration that makes its part.

### The checks against `AGENTS.md`

- **No `dyn`, no `Any`.** A shape is an enum. A host is a generic parameter.
- **No `Arc`, no lock, no interior mutability.** The table is a `static` of plain data.
- **Dense ids.** A root has the index of its type id. A node has an index. A registry entry
  and a tag are dense ids in the value form. A name occurs only in the wire read, the wire
  write and the saved codec, each at an edge.
- **No allocation on a hot path.** A read lends bytes. A wire read writes into the one buffer
  of the patch. A patch is one buffer, not one `Vec` for each list of each value.
- **Library code never panics.** Each read gives `Option`. Each check gives `Result`.
- **Data-driven.** A new component type of a later version is one entry of the declaration.
  The set of name tables comes from the shape file, and the host reads each table from the
  registries of the data pack.
- **A shape is a `Serialize` and `Deserialize` implementation.** The saved codec is `Serialize`
  and `DeserializeSeed`. No function reads `serde_json::Value` or `NbtTag`.
- **Validate at load.** The check runs when a value enters a patch. A prototype enters at the
  bake.
- **Raw retention.** The rule forbids bytes as a substitute for a symmetric codec, and it names
  `WireStack` as a frame that is not raw retention. A value of this model is not the input
  bytes: the wire read writes it in the value form, and the saved codec is symmetric and has
  tests. This is the reading of the author. Section "What would refute this" names the other reading.

## Costs

- **Wire.** The scratch build gives 72 to 74 ns for the check and the copy, against 101 to 102
  ns for an imitation of the typed decode. The scratch does not write the value form. A type
  with an entry set or a set pays a second pass, and a wire write of such a type is a walk and
  one name lookup for each tag. Today the typed write does the same lookup.
- **A read of a scalar** is 1.5 ns in the scratch build, with a patch of two entries.
- **A read of a field after a list** scans the list: 48 to 59 ns for 4 rules. A typed struct
  gives that field in one load. A system that reads such a field for each entity in each tick
  stores its view in a component that it owns. No such system exists today.
- **A read of a text** decodes an NBT. The reader keeps the result. Today the decode runs one
  time at the wire read.
- **The saved codec** walks by the shape and matches a kind for each node. No number exists.
- **A type with `SavedNbt`** has no copy on the wire. Each wire read is a saved read, and each
  wire write is a saved write. 6 types pay this.
- **A typed value in a test** has no constructor. A test writes the saved text of the value.
  Each test of today that builds a `Builtin` changes its input and keeps its assertion.
- **The compiler** no longer names each component type in a `match`. The generator and the
  compiler check the table.

The method for the production numbers:

1. Add a bench to `item_stack` before the migration. It reads and writes each stack of
   `creative_tabs.json` on the wire and in the saved form, and it hashes each stack.
2. Run it at each step that replaces a codec. Count the allocations with a counting allocator.
3. Bench one click in `engine_inventory_click` before and after its move.
4. The maintainer sets the threshold of each number before the first run.

## Migration

Each step is one pull request or one series for one crate group. Each step deletes the old
path. A component type leaves the sum when its name leaves `for_each_builtin!`: the patch then
holds it as bytes, as it holds 78 types today.

1. **Done.** The specification author wrote the shape file for the 122 types and recorded one
   sample of each type: the input, the saved form, the hash and the wire bytes. The spike is
   commit `073b7d3ba`. Its check read only the wire bytes.
2. **Done: the walk, in the spike worktree.** Commit `f60e07f0b` of the branch
   `deslop-itemshape-spike`. It is throwaway code and it does not merge. Section "The walk"
   gives the matrix: each column that decides the test passes for the 122 component types and
   the 15 predicate types. Section "Verdict" states what that proves. The plan of the step was:
   - The specification author first changes the shape file as section "The changes to the shape
     file" lists.
   - The walk has one function for each kind and each format. No function takes a component
     type.
   - For each sample, it reads `input` through the saved read and reads `wire` through the wire
     read. The two values must be equal.
   - It writes the value in each format and compares the result with the sample. A binary wire
     form is compared byte for byte. A network NBT, the saved NBT and the saved JSON are compared
     as trees: the order of the keys of a map has no effect, and the order of a list has an
     effect. The hash is compared as a number.
   - It runs the same steps on a table with invented type names that uses each kind and each
     attribute.
   - It reports each sample that fails, each kind and attribute that it added, and its lines.

   One sample for each type does not reach each attribute value. The specification author added
   samples for these: bounds with two different limits, a list of one element and of two, a
   profile with three property names, the map form of the properties, a bare string, a colour
   as a list, and one value of each predicate type.

   The walk differs from the plan in one compare. The plan asked for a binary wire form byte
   for byte. The walk compares the values of two wire forms, and it compares the entries of a
   map as a set when one side comes from a saved form (STK-SHP-070). The column `bytes` shows
   the compare of the plan: 119 of 122 and 9 of 15, and each failure is the order of the keys
   of a compound in a network NBT. Decision 2 gives the reason.
3. **Part of step 4.** The generator owns each file of `item_component_key` and deletes a file
   that it does not write. Thus a hand-written file cannot move there. The flags of
   `data_component_type_flags.rs` are data: persistence is `saved: none`, `UNIT` is the kind
   `unit`, `NBT_WIRE` is the kind `nbt`, and `NESTED` is the kind `stack`. The shape file gets
   one more root attribute for the swap animation. In step 4 the generator writes the keys and
   the flags from the shape file, and the hand-written files end. The crate stays std in this
   step, because no `no_std` user reaches it.
4. The crate `item_shape`: the shape, the table, the generator step, the check and the cursor.
   `skip_value.rs` and `shape_skip.rs` end. A test compares the bounds of each recorded stack
   with the bounds of the typed decode. The crate reads the samples file in a test over a
   table, with the columns of the walk that its code reaches. The spike crate is not merged.
   The merged step has the shape, the table and the check. The wire read and write into the
   value form did not merge; step 4b adds them. The cursor, `ValueView`, `Typed`, `TypedWrite`, `Holds` and `Values` come in
   step 7, with their first readers. The read of the 1686 item definitions through their shapes (section
   "Where the set is closed", item 2) moves to step 6, because it needs the saved read.
4a. **The table gets its defaults and its word names.** Type `feat`, crate group `item`, about
    400 hand lines and the generated files.
    - Files: `shape.rs` of `item_shape`, and `shape_file.rs` and `shapes_file.rs` of
      `tools/mcrs_minecraft_keys_generator`. The generator writes the table, not
      `mcrs_minecraft_update`.
    - `FieldDefault::Constant` holds the value form of the default as bytes. The shape file has
      compound defaults: a record, a list of records and a choice with a word tag. Thus an enum
      of scalar constants does not hold each default. No default holds a registry entry, so the
      generator needs no dense id.
    - `Shape::Word` holds each word as a pair of its id and its name. Two word nodes have ids
      that are not `0..n`, so a list of names alone does not hold them. `Tag::Word` keeps its
      form.
    - The generator writes the default bytes through the value writer of the generator, not by
      hand. It refuses a default that the shape of its field does not accept.
    - The check stops to count the level of a field that the saved writer omits as its default.
      This closes the exception at the top of section "The decisions of step 4".
    - Checks: the check `long-file` of `deslop-please` passes for each generated file. When
      `shapes.rs` passes 2000 lines, the generator writes the defaults and the names into a
      second file of `item_shape`. That file is the 15th entry, so the crate table of this RFD
      then drops `holds` into `typed`.
    - Tests: the value writer of the generator writes the saved form of each sample that it
      accepts, and the result is the wire form of the sample. The table of the test names the
      types whose samples hold a field at its default. The check counts no level of an empty
      list at its default. The test that a field at its default in a sample reads back to the
      bytes of the table moves to step 4c, because step 4a has no reader.
    - Note: an `Optional` field with a constant default is `00` on the wire, and its value form
      has no Boolean. The check thus compares the default only for a field that is not
      optional. No field of the shape file has such a default now.
    - Note: the check still counts the level of a field with the default `{"field": X}`, and
      the level of a default in a var-int that is not the shortest encoding. Such a count can
      refuse a valid stack at the level limit.
    - Stop: a default whose value form depends on a registry, or a word list that the shape
      file does not give. Each is a question to the specification author.
4b. **The NBT reader that starts at a level.** Type `feat`, crate group `nbt`, about 150
    lines. Decision 3 needs it for the exact count of `Nbt` and `TypedNbt`.
    - Files: the reader of a network NBT in `mcrs_minecraft_nbt`. The reader takes the level of
      its first tag and refuses a tree whose last level is above 512 (TXT-NBT-005).
    - Tests: the rows of the boundary table of STK-TPL-010 that hold an NBT, at the start
      levels 0 and 511.
    - Stop: a change of the public reader of today. The new reader is a second entry point, and
      the reader of today calls it with the level 0.
4c-0a. **The tag lookups by key.** Type `feat`, crate group `registry`, about 60 lines. It can
    merge now.
    - Files: `registries.rs` of `mcrs_minecraft_registries` gets
      `Registries::tag_id_of(key, name) -> Option<u16>` and
      `Registries::tag_name_of(key, id) -> Option<&ResourceLocationBuf>`.
    - A tag that a reload removed has a name and no id (decision 4 of section "The decisions
      of the name tables").
    - Tests: one test over a table: a tag of a static registry, a tag of a data-pack registry,
      a tag that a reload removed, and a key with no registry.
    - Stop: a change of a lookup that exists.
4c-0b. **The generated name tables.** Type `feat`, crate group `item` and the imports of 13
    crates (decision 10 of that section). About 450 hand lines, the generated `name_table.rs`
    and the imports of about 50 files. It merges after 4c-0a.
    - Generator: `item_shapes.rs`, `shape_file.rs` and `shapes_file.rs` of
      `tools/mcrs_minecraft_keys_generator` write `name_table.rs` of `item_shape` (decision 2).
    - `item_shape`: `shape.rs` holds `NameTable` in the five places of decision 2.
      `name_lookup.rs` moves from `item_stack`, with the two tag methods and `NoNames`
      (decision 3). The crate gets the dependency `mcrs_minecraft_resource`.
    - `item_stack`: `name_table.rs` and `name_lookup.rs` end. The typed codec reads and writes
      a tag of a block or an entity type through the tag methods. `WireError` and `SavedError`
      get `UnknownTag`.
    - `item_registries`: `registry_names.rs` follows decision 4. `item_model`: its `NoNames`
      ends. `mcrs_minecraft_item_stack_fixtures`: `ReportNames` (decision 5). Each test host
      replaces its arms of `BlockTag` and `EntityTypeTag` with the tag methods.
    - Tests in `item_registries`: a test over `NameTable::ALL` with the registries of the
      server. `RegistryNames` names at least one entry of each table. For each registry with
      a tag in `names.json`, the name of a tag gives an id, and the id gives the name.
    - Tests in `client_world`: the same test over the registries that `load_registries`
      builds from a configuration of the mcrs server.
    - Test in the generator: a shape file with an invented registry stops the generator.
    - Stop: a table with no entry, or a tag registry with no tags, in the registries of the
      server or of the client. A read that resolves each name then refuses a valid stack, so
      this is a question to the owner. Stop also when no fixture gives the registries of the
      client.
    - Stop: a number of `ReportNames` that is different from the number in a wire sample.
4c-0c. **The host of the item entity.** Type `fix`, crate group `vanilla`, about 60 lines. It
    can merge now.
    - Files: `wire_stack.rs`, `publish_items.rs` and `spawn_motions.rs` of
      `vanilla_item_entity` write through `RegistryNames` over `CurrentRegistries` and
      `ItemTable`, as `inventory_server_sync` does. The crate gets the dependency
      `mcrs_minecraft_item_registries`.
    - Tests: the item entity of a stack with a typed patch entry, for example `damage`, gets a
      wire form. Today that write fails with `UnregisteredType`.
    - Stop: a system that writes a stack with no `CurrentRegistries`.
4c. **The wire read and write into the value form.** Type `feat`, crate group `item` and one
    test of `protocol_clientbound` (decision 8 of section "The decisions of the name tables").
    About 900 lines. It merges after 4c-0a, 4c-0b and 4c-0c, and after the answer to open question
    1 (decision 9 of section "The decisions of the name tables").
    - Files in `item_shape`: the wire read and the wire write of `ShapeTable`, each kind in a
      small function (decision 10 of step 4). The wire check is `wire_check` of `item_shape`.
    - The read writes the value form into a buffer that the caller owns. It applies the ten
      rules of section "The value" except `SavedNbt`. It checks each entry id and each tag of
      each table. The two flags of that section come from the generator in this step, as the
      root record of decision 7.
    - Production caller: the 78 types that the patch holds as `PatchEntry::UndecodedWire`.
      `wire_read.rs` reads them through the wire read, and `wire_write.rs` writes them through
      the wire write. The 44 types of `Builtin` keep the typed codec.
    - The bare entry form reads the 78 types, and `UnsupportedComponentType` ends (decision 8).
    - The 4 roots with `SavedNbt` among the 78 keep the check and the copy of their network NBT.
      Their value form needs the saved read by shape, which is step 6.
    - Tests: one table over the samples file. For each sample of the 78 types, the wire read
      and the wire write give the bytes of the sample. For each recorded stack, the frame of
      the check and the frame of the read have the same bounds. Each case of
      `item-component-wire-reads.json` gives its error. A tag that no table holds gives
      `UnknownTag` for each registry of the shape file (STK-SHP-077). A
      counting allocator shows zero allocations per read into a buffer with capacity.
    - Stop: a value form of a sample that the ten rules do not give. It is a question to the
      specification author, not a rule in the code.
5. **The saved write by shape.** Type `feat`, crate group `item`, about 700 lines.
   - Files: `Saved<'_, L>` in `item_shape`, a walk of the value bytes by the shape. It stays
     in `item_shape`. `saved_form.rs` and `hashed_stack.rs` of `item_stack` call it for
     an entry that the patch holds as bytes.
   - Behaviour: a stack with one of the 74 byte types that have a value form gets a saved form
     and a hash. Today `Fault::WireValueOnly` and `HashError::UndecodedComponent` refuse it. Those
     two errors end for these types.
   - `saved_form.rs` stays, as the saved write of the 44 types of `Builtin`. It is a part of the
     typed codec, which is the first of the three open old paths. It ends in step 8.
   - Tests: one table over the samples file for the 74 types, in the saved NBT, the saved JSON
     and the hash. One test over each recorded stack and each item definition: the typed write
     of today and the walk of the value bytes give the same tree. The test gets the value bytes
     through the wire write and the wire read, and no production code does that.
   - Bench: `benches/codecs.rs` of `item_stack` gets the row `saved_write_by_shape`. The row
     walks the value bytes of each recorded stack, and it prepares them outside the timed loop.
   - Stop: a difference between the two writers that no rule of `item-stack.md` decides.

6. **The saved read by shape.** Type `feat`, crate group `item`, about 900 lines.
   - Files: `SavedSeed<'_, L>` in `item_shape`. It stays in `item_shape`. It writes
     the value bytes and applies each range and each `min` of the saved form (decision 2 of
     step 4).
   - The 4 roots with `SavedNbt` among the byte types get their value form: the wire read is
     the saved read from the network NBT, and the wire write is the walk of step 5 into an NBT
     tree. The read of `intangible_projectile` follows decision 4.
   - The patch map of the saved read and the bake of `item_table` call the seed for a byte
     type, and `saved.rs` for a type of `Builtin`. `saved.rs` keeps only the 44 types, and it
     ends in step 8.
   - The read of the 1686 item definitions through their shapes (section "Where the set is
     closed", item 2) is a test of this step.
   - Tests: the samples file, read in each saved form, gives the bytes of the sample. The
     rows of STK-NET-009 refuse a value out of range.
   - Stop: a saved form that the seed reads and the typed read refuses, or the reverse.
7. **The cursor, the host and the views.** Type `feat` and `refactor`, crate group `item`. One
   commit for each line, in this order. Decision 8 of section "The decisions of step 7" gives
   the content of each commit. Decision 9 gives each group and the rule that a view lands in
   the commit where its type leaves the sum.
   - E1: the entity of `engine_item` holds a kind, a count and one patch component.
   - G0: the generator writes the constants of the fields of the named records.
   - H1: `StackWithTable` is the one host of `Values`.
   - G1 to G8: one commit for each group of component types. `item_equipment` starts in G4.
     `vanilla_swing` gets its views in G1 and `enchantment` in G5.
8. **S8.** The patch holds each value as bytes. `wire_read.rs`, `wire_write.rs`,
   `saved_form.rs`, the typed reads of `saved.rs`, `StackView::get`, `Prototype::get`,
   `Builtin`, `BuiltinKey`, `for_each_builtin!` and `ItemComponent` end. `PatchEntry` keeps
   three variants: `Value` holds the bytes of a type id, `Removal` holds a type id, and
   `Unknown` holds the bytes of a name that the static registry does not know. The patch
   sorts its entries by type id and puts the unknown names first. `PatchEntry::Custom` ends.
   `StackCommandsExt` sets, unsets and resets a value by its type id. In `item_table`, the
   test over `for_each_builtin!`, `BakedItems.skipped` and `SkippedType` end. `Kind`,
   `Count`, the patch and the template move to `item_stack`. `item_component` ends.
9. Cut `item_stack` into `item_stack` (15 entries), `item_stack_saved` (8), `item_stack_wire`
   (14) and `item_stack_hash` (8). `stack_with_table` and `stack_view` move to `item_table`.
   `ItemStack` compares with `==`; `exact` and `exact_option` end.
10. `predicate` and `model` read and compare by type id.
11. `predicate`, `loot_condition` and `loot_table` read an item predicate as a value, through
    the saved read and the cursor. The serde decoder of the 15 predicate types in `item` ends.
    - The step ends each reader outside `item`. The file `component/predicate.rs` of `item`
      stays, because `ProtoStack` still reads it. It ends with the first model of the stack
      (step 5 of #1114).
    - The step also covers the block predicate of `match_block` and of a location predicate,
      the mob effects predicate, and the maps `components` and `predicates` of an entity
      predicate. Each reads through a standalone root of the shape file (STK-SHP-065).
    - A file holds such a value unread, as an NBT tag. The bake runs the saved read with the
      names of the registries, and then reads the bytes through the cursor.
    - `location_predicate` drops its dependency on `item` and depends on `item_shape`.

Steps 4c, 5 and 6 change no behaviour for the 44 types. They add a wire check, a saved form
and a hash for the other 78 types, so they are not a `refactor`. At most three old paths are
open at one time: the typed codec, `StackView::get` and the decoder of the predicate types. The
typed codec is `wire_read.rs`, `wire_write.rs`, `saved_form.rs` and the typed reads of
`saved.rs`, and each of them ends in step 8.

### The decisions of the split of step 4

**1. The saved writer walks the value form, not the wire bytes.** Section "The four codecs"
defines the saved write as a walk of the value. A walk of the wire bytes repeats the ten rules of
section "The value" in the saved write, the hash, the equality and the saved read. Step 4c writes
the rules one time, in the wire read.

**2. The typed codec keeps its saved write and its saved read until step 8.** The wire codec of
`map_decorations` and `container_loot` calls the saved write and the saved read of today. A
saved write by shape for a type of `Builtin` needs the value bytes of that type. The only path
to them is the typed wire write, and for these two types that write is the saved write. Thus
`saved_form.rs` cannot end before the two types leave `Builtin`. They cannot leave it before
step 7: `component_holder.rs` of `predicate` tests their presence and their equality, and a
map needs the equality of section "The value", not a compare of bytes. In step 8 the seed and
the walk give the two types their wire codec, so no cycle remains.

**3. A default is value bytes.** Step 4a gives the reason.

**4. A word holds its id and its name.** Step 4a gives the reason.

**5. The thresholds.** The maintainer sets them (section "Costs", item 4). This RFD proposes
these, each against a row of the typed codec in the same run of `benches/codecs.rs`:

| Row | Threshold | Reason |
|---|---|---|
| Wire read, by shape (step 8) | at most the typed wire read | The scratch check and copy took 72 to 74 ns against 101 to 102 ns, so the value form has about 25 % of room |
| `saved_write_by_shape` (step 5) | at most 1.5 times the typed saved write | The walk matches a kind for each node, and no number exists. A larger cost blocks step 8, not step 5 |
| Hash (step 5, then step 8) | at most 1.25 times the hash of today | A click hashes each stack that it changes, so the hash is on the path of each click |
| Allocations | zero for each read of a value into a buffer with capacity, except a value with a `Text` (decision 1 of section "The decisions of step 5"); per stack, at most the typed codec | Section "Ownership" of `AGENTS.md` |

A miss of the allocation row stops a step. A miss of a time row goes to the maintainer with the
numbers, before step 8 starts.

### The decisions of step 5

**1. The stored form of the kind `Text` is the tape.** The entry reads the network NBT of a
text one time, with the decoder of `Text`. Then it records the events that the `Serialize` of
`Text` emits. That record is the tape, and the value holds it. An event of a scalar holds its
type and its bytes, so a `bool` stays a `bool`. A map and a list hold their length in bytes and
their count of entries. The walk replays the tape into the saved sink, the hash serializer and
the wire writer.

Reasons:

- NBT has no Boolean tag. The hash of a style flag, for example `bold`, needs the type `bool`.
  A walk of NBT bytes gives a Byte, and the hash is wrong.
- The tape is not a second text model. `Text` stays the only text model. The tape holds only
  the events of its `Serialize`.

The tape has these limits. The recorder refuses a tuple variant, a struct variant, each other
newtype variant and an integer of 128 bits.

- A struct is a map with string keys.
- A unit variant is a string.
- A newtype variant is recorded only for an NBT array tag.
- The recorder records with `is_human_readable` false, so a type that reads that flag records
  its binary form. Thus a replay of the tape gives the binary form also to a human-readable
  sink.
- The tape is also a `Deserializer`. It replays its events to a visitor, so `Text::deserialize`
  rebuilds a `Text` from a tape. For a human-readable sink, the walk rebuilds the `Text` and
  serializes that `Text` into the sink. This path allocates, and no tick writes a human-readable
  form.
- The tooltip of step 7 rebuilds a `Text` from the tape of a line of `Lore` in the same way.

`TextTape` becomes `pub` in group G6 of step 7, when the display of an attribute modifier holds it
(decision 5 of section "The decisions of step 7"). Its encoding, its recorder and its split stay private to
`item_shape`.

Effects:

- The wire write replays the tape into the NBT byte writer of `mcrs_minecraft_nbt_serde`. The
  byte writer writes the network NBT from the events into the output buffer, with no tag tree,
  so the wire write does not allocate. Its bytes are the bytes of the tag tree writer
  `encode_wire`, except for a map with a duplicate key. The tag tree keeps one entry for that
  key, and the byte writer writes each entry. The `Serialize` of `Text` writes no duplicate key.
  Thus a read and a write give the order of the `Serialize` of `Text`, as the typed codec does.
  `item_shape` gets the dependency `mcrs_minecraft_nbt_serde`.
- The entry decodes a `Text`, and the decode allocates. Thus a read of a value with a `Text`
  into a buffer with capacity allocates. The allocation row of decision 5 of section "The
  decisions of the split of step 4" states this exception.
- In the test of the samples of `item_shape`, the expected bytes of a sample with a `Text`
  value are the bytes of the typed write of the same value. The expected bytes of each other
  sample stay the bytes of the sample. Each sample stays in the test. This check is stronger:
  the entry normalizes a text, as the typed codec does.

The spike measured the allocations per stack over the 21 recorded stacks of
`benches/codecs.rs`. The typed codec is in brackets.

| Row | By shape | Typed |
|---|---|---|
| Entry and wire read | 4.33 | 4.38 |
| Wire write | 0.00 | 0.43 |
| Saved write | 14.43 | 16.38 |
| Hash | 1.00 | 1.00 |

The wire bytes of the 21 stacks are equal to the typed wire bytes.

### The decisions of step 6

**1. A `Choice` with an entry tag reads a map in each key order.** The rule of section "The
value" names the word tag and `None`. With an entry tag, two cases can give one key two shapes.
`minecraft:consumable` has such a key: `effects` of `apply_effects` is a list of effect records,
and `effects` of `remove_effects` is an entry set. The `SavedSeed` reads by this rule:

- When the tag is known, the seed reads each key by the field of the case that the tag names.
- Before the tag is known, the seed reads a key that has one shape in all the cases. This read
  streams, as for a word tag.
- Before the tag is known, a key with two shapes stops the stream. The seed reads that key and
  each remaining key into an `NbtTag` through `mcrs_minecraft_nbt_serde`. It finds the tag in
  these entries. Then it reads each buffered entry by the case of the tag, with
  `TagDeserializer`.

Reason: the typed read and the game read a map in each key order. A rule "the tag comes first"
and a check of the generator that refuses the shape would both refuse valid data.

Cost: the seed allocates only for a map that has a key with two shapes before its tag. A map with
the tag first, and a map whose keys before the tag have one shape, do not allocate.

**2. The saved read by shape accepts and refuses what the typed read accepts and refuses.** The
seed follows the typed read in these cases:

- A JSON number for a `bool`.
- A string for an item template. The string is the item, with the count 1 and an empty patch
  (STK-TPL-002).
- A repeated slot in a container. The later map wins. Each map counts for the limit of the list.
- A repeated element of a `Set`. The seed keeps one copy.
- A component type that is not a saved type, in a nested patch.
- A position has no range check.

A test of `item_stack` reads each of these inputs with the typed read and with the seed, and
compares the two results.

**3. A `Text`, an `Nbt` or a `TypedNbt` behind a bare list or a case of a `Choice` is an
error.** No shape of the shape file has such a node. The seed refuses the value with a
`ShapeError` and does not panic. A shape that needs such a node changes the seed first.

### The decisions of step 7

**1. The codecs and the cursor share one private walk in one crate.** `item_shape` holds the
wire check, the wire read, the wire write, `Saved`, `SavedSeed`, `ValueRef` and `ValueView`. The
codecs walk the value bytes through private functions, as the split walk of commit `57a49960e`
does. `ValueView::of` is a second reader of the same bytes, for the author of a view. A codec
calls the public `VarInt::decode` of `mcrs_minecraft_wire` and `split_wire` of
`mcrs_minecraft_nbt`. The crate has no private copy of either. No crate `item_value` exists.

**2. The cursor.** `ValueRef<'a>` holds the bytes, the place, the table and the component type.

- `ValueRef::new(table: &'a ShapeTable<'a>, component: ComponentType, bytes: &'a [u8]) ->
  Option<Self>` finds the root and reads no byte. A host of bytes calls it. The cursor holds the
  table by reference, so a step of the walk copies no table.
- `ValueView::of(value: ValueRef<'a>) -> Result<ValueView<'a>, ShapeError>` reads one level. The
  cursor does not know the view.
- `bytes` and `shape` are `pub(crate)`. A caller outside `item_shape` never sees the bytes or the
  shape of a value.
- `ValueView::same(left: ValueRef, right: ValueRef) -> bool` follows `Root::equality`. It compares
  the bytes, or it walks the two values by the equality of section "The value". A malformed value
  is not equal. A caller has no bytes to compare.

`ValueView<'a>` has 11 variants. The enum is exhaustive.

- `Leaf(Leaf<'a>)`.
- `Optional(Option<ValueRef<'a>>)`.
- `Elements(Elements<'a>)`.
- `Entries(Entries<'a>)`.
- `Record(Record<'a>)`.
- `Entry(EntryRef<'a>)`.
- `EntrySet(EntrySet<'a>)`.
- `Case { index: u32, value: ValueRef<'a> }`.
- `Stack(StackRef<'a>)`.
- `Nbt(&'a [u8])`.
- `TypedNbt { entry: i32, nbt: &'a [u8] }`.

`Leaf<'a>` is exhaustive. It has `Unit`, `Bool(bool)`, `Byte(u8)`, `Int(i32)`, `Long(i64)`,
`Float(f32)`, `Double(f64)`, `String(&'a str)`, `Name(&'a str)`, `Word(Word)`,
`Position { x: i32, y: i32, z: i32 }`, `Bounds(Bounds)` and `Text(TextTape<'a>)`. `Int` covers the var-int and the fixed int. `Leaf` holds values only.

- `Elements` gives the elements of `List`, `Repeat`, `Set`, `Multimap` and `Slots`. A slot is an
  optional stack.
- `Entries` gives a pair of an `EntryKey` and a value. `EntryKey` is `Value(ValueRef)`,
  `Component(ComponentType)` or `Predicate(u16)`.
- `Record` has `field(index: u8)` and `fields()`. `fields()` gives a `FieldRef` for each field.
  `FieldRef` has `index()`, `value()` and `is_default()`. `is_default` compares the bytes of the
  value with the bytes of the default of the field.
- `EntryRef` is `Id(i32)` or `Inline(ValueRef)`. `EntrySet` is `Tag(i32)` or `Ids(Ids)`.
- `StackRef` has `item()`, `count()`, `values()` and `removals()`.
- Each iterator gives `Result<_, ShapeError>`. The cursor reads through `SavedNbt` and through
  an optional field with a default.
- A `SavedNbt` node is only a component root. The generator must refuse a `SavedNbt` node below
  a component root. The generator does not check this rule yet.

**3. The typed write.** No public writer exists. The crate has no public `ValueWriter`, `Header`,
`Close` or `Mark`. `TypedWrite<'a>` is `Typed<'a> + Serialize` and has no method. A call
`stack.set_typed(Damage(7), names, prototypes)` takes the saved form of the value from the tape of
`item_shape`, and not from NBT. `SavedSeed` reads that form and writes the value form into the
patch. The seed applies each range and each rule of the canonical form, so the patch needs no
second check. A compound write, such as the `Lore` of a plugin, takes the same path. It allocates
and it uses string keys. It is not on a hot path.

The reader of the seed has a private mode for an entry. `SavedSeed::new` reads an entry by name
with the name traits of the caller, and the saved rules do not change. `set_typed` reads an entry
by id. The by-id mode takes an integer, checks the range of `u16` and refuses a string. A view
that writes a registry id, such as `Enchantments`, serializes the id as an integer. The `names`
argument of `set_typed` has no use in the by-id mode.

This path is unproven. No measure exists, and no write has run through it. Step H1 of decision 8
tests the write of a scalar and of a unit through `StackWithTable` first. If one of them
fails, the step goes to the maintainer.

**4. The public surface.** One table gives what a user of `item_shape` sees.

| Public | Not public |
|---|---|
| The wire check, the wire read and the wire write | `ValueWriter`, `Header`, `Close`, `Mark` |
| `Saved` and `SavedSeed`, with `Saved::new` and `SavedSeed::new` | `ValueRef::bytes` and `ValueRef::shape` |
| `ValueRef::new`, `ValueView::of` and `ValueView::same` | `ShapeTable::root` and its slices |
| `ValueView` and its parts, `Leaf` and `Bounds` | The walk of the codecs |
| `TextTape` | The encoding, the recorder and the split of the tape |
| `Values`, `Typed`, `TypedWrite`, `Holds` and `NoComponents` | |

`Saved::new` and `SavedSeed::new` replace the wrappers `ShapeTable::saved` and
`ShapeTable::saved_seed`. A view of a component type uses `Holds`, `Typed`,
`ValueView::of`, `ValueView`, `Leaf` and `FieldRef::is_default`. A view that has a write adds `TypedWrite`. The
author of a view has no second check to pass. `TextTape` becomes `pub` in group G6, when the first
view needs it.

**5. The tape.** `TextTape<'a>` becomes `pub` in group G6. It implements `Serialize` and `Deserializer`, with the
error `ShapeError`. The display of an attribute modifier and the tooltip need both. `item_shape` depends on `serde` for it.
`serde` adds no crate to its build, because `resource`, `wire` and `nbt` take it. The encoding,
the recorder and the split of the tape stay private. The file `tape.rs`
absorbs `tape_reader.rs`.

**6. The traits.** `Values`, `Holds` and `NoComponents` keep their form, and `NoComponents`
implements `Values`. `Typed<'a>` has `TYPE` and `read`. `TypedWrite<'a>: Typed<'a>` adds no method
(decision 3). Step 7 implements `TypedWrite` for the types that production code writes:
`Damage`, `MaxStackSize`, `Enchantments` and `AttributeModifiers`. Their callers are
`modifier.rs`, `set_attribute.rs` and `work_stack.rs` of `loot_table`. A type with no writer in
production gets no `TypedWrite`. `read` matches `ValueView::of(value)` against `Ok(ValueView::Leaf(Leaf::Int(damage)))`.

A view names a field by a constant, and never by a number. The shape file names each record
field. Step G0 makes the generator write one `u8` constant for each field of
each named record in `shapes.rs`. The name of the constant is the name of the shared shape and the
name of the field, such as `SWING_ANIMATION_TYPE`. The shape file does not name the cases of a
choice. A `u32` constant for a case lands in the group commit that first needs it, and that commit
settles its name. Each crate with views
has one table test. The test reads each view from the samples file of its `TYPE`.

**7. One crate, no split in step 7.** `item_shape` keeps the schema and the value engine. It has
15 entries in `src/`: `lib`, `shape`, `shapes`, `shape_table`, `shape_error`, `name_table`,
`name_lookup`, `wire_check`, `tape`, `value_ref`, `value_reader`, `wire_writer`, `saved`,
`saved_seed` and `holds`.

- `value_ref.rs` holds `ValueRef` and `ValueView` with its parts: `Elements`,
  `Entries`, `EntryKey`, `Record`, `Fields`, `FieldRef`, `EntryRef`, `EntrySet`, `Ids`,
  `StackRef`, `Leaf` and `Bounds`. The view knows the cursor and the cursor does not know the view.
  They share one file because the view reads through the private steps of the cursor, and the
  crate has no entry for a second file before step 9. `leaf.rs` ends.
- `tape.rs` holds `TextTape`.
- `holds.rs` holds `Values`, `NoComponents`, `Typed`, `TypedWrite` and `Holds`. The blanket
  implementation `impl<H: Values, T: Typed> Holds<T> for H` names all of them in one signature,
  so they are one file (determinations 9 and 17 of RFD 14).
- The frames (`WireStack`, `WireStackWithLength`), `HashedStack`, `Kind` and `WireError` stay in
  `item_stack`.

The cut between the frames and the value engine moves to step 9, after step 8 removes
`BuiltinKey`. Before that, the frames depend on `BuiltinKey`, and no cut has a lower crate that a
production crate builds alone (determination 16 of RFD 14). The earlier text cut the frames
down in step 7, and it named a crate `item_value`. That crate is not made.

The cursor uses no type named `Items` or `Key`. `Items` is a `pub` type of `mcrs_minecraft_item`,
and each reader imports it. `Key` is a `pub` type of `mcrs_minecraft_chat_client`, which
`client_gui` imports. The names `EntryRef` and `ValueView` replace `Holder` and `View`.

Two options are not chosen. Option A cuts the codecs into a crate above the view crate. It leaves
the writer without a user outside the codecs, and it keeps the double dispatch of the hash, which
measured 1.28 to 1.30 times the typed hash against a target of 1.25. Option C adds generated
views to a cut. It adds about 122 public types for each game version, and it gives two types for
one concept, such as the view and `EquippableSlot`.

**8. The migration of step 7.** Each step keeps the tests green.

| Step | Content |
|---|---|
| 0 | The gate. Run `hash_by_shape` and `saved_write_by_shape` at commit `57a49960e` against the typed rows of `benches/codecs.rs`, and record the command. If the private walk is also over 1.25 times the typed hash, no candidate here fixes it. The result goes to the maintainer with the option to store the hash when a value enters the patch. |
| 1 | Keep C1, commit `57a49960e`. |
| 2 | Keep the cursor of C2, commit `2ee01fc46`: `ValueRef`, `ValueView` and `PartialEq`. If step 0 favours it, a follow-up commit returns `saved.rs` and `wire_writer.rs` to the split walk. This is not verified: the functions of the split walk now take a `ShapeTable`, not slices. |
| 3 | The note of this RFD. It replaces decisions 1, 3, 4 and 7 and the tables of the crates and the pairs. |
| 4 | Tidy `item_shape`. Move `Leaf` and `Bounds` into `value_ref.rs`. Delete `ShapeTable::saved` and `ShapeTable::saved_seed`, and make `Saved::new` and `SavedSeed::new` public. Behaviour does not change. |
| 5 | Revert the bridge. The four view files of `item_stack` (`max_stack_size`, `max_damage`, `damage`, `unbreakable`) end, with their `Holds` use, the edit of `insert_stack.rs` in `vanilla_inventory`, its manifest line for `item_shape` and the test `typed_view.rs`. The only host of that test was a test type, and it is not a witness. `holds.rs` and its exports stay. |
| E1 | `refactor(engine_item)`. The entity holds `Kind`, `Count` and one patch component. These files end: `row`, `row_mask`, `cells`, `column`, `item_columns`, `item_components`, `component_state`, `effective`, `removed`, `undecoded` and `stack_rows`. `Stacks` builds a `StackWithTable` for an entity from the kind, the count, the patch and the table. The raw readers of `vanilla_swing`, `vanilla_block_place`, `vanilla_death` and `player_holders`, and the readers of `Stacks::get` in `engine_inventory_click`, `vanilla_item_entity` and `client_gui`, move to it. `draw_gate` watches the patch component. The commit message gives the bench `sync_menus` of `vanilla_inventory_persistence` before and after. `engine_item` goes from 33 to about 23 entries. |
| G0 | `feat(keys_generator)`. The generator writes one `u8` constant for each field of each named record in `shapes.rs`. The shared shape and the field name it. The cases of a choice get no constant in G0. The check `long-file` must pass. |
| H1 | `feat(item_stack, predicate)`. `StackWithTable` implements `Values`: a patch entry, a removal and the bytes of the prototype. The normal form drops a byte entry that equals the prototype, through `ValueView::same`. A byte removal is keyed by `ComponentType`. `set` for a `T: TypedWrite` goes through `SavedSeed` and gives a `Result`. `ExactComponent` of `predicate` holds the value bytes for a type outside the sum. `has` and `has_equal` go through `Values`. One table test reads the samples file through this host. Stop if `StackView::get` and `Values::value` disagree on the presence of a component. H1 follows E1 and the revert. |
| G1 to G8 | One commit for each group of decision 9, in order. Run the tests of `item`, `predicate` and the reader crates after each one. |
| S8 | Step 8 of the migration as written. Compare the line count with 6986. |

Step 9 of the migration makes the cut between the frames and the value engine. E1, G0 and the
text of this RFD are independent, and they run in parallel.

**9. The groups, and the rule of landing.** A view lands in the commit where its type leaves the
sum. One commit of a group does four things for each of its types:

- The name of the type leaves `for_each_builtin!`.
- The view lands in the crate of its readers.
- The readers move from `StackView::get` to the view.
- The arms of the type leave `wire_read.rs`, `wire_write.rs`, `saved_form.rs`, `saved.rs` and
  `component_holder.rs`, and its file leaves `item_component`.

No view lands before its commit, and no view waits after it. A view with no reader in its commit
does not exist.

| Group | Types | Views and their crate | Readers | Notes |
|---|---|---|---|---|
| G1 | `AttackAnimation`, `InteractAnimation`, `PiercingWeapon` | 3 files in `vanilla_swing`: `attack_animation`, `interact_animation`, `piercing_weapon`, with the read of `SwingAnimation` and `SwingKind` private to them | `vanilla_swing`, `vanilla_block_place` | `SwingAnimation` and `SwingKind` nest in the first two. The views implement `Typed`, and the values `SwingAnimation` and `SwingKind` stay in `swing`. No `TypedWrite`. The witness `cargo tree -p swing` shows no `item_shape`, no `item_stack` and no `item_component`; `vanilla_block_place` reads `InteractAnimation` from `vanilla_swing`. |
| G2 | `Damage`, `MaxDamage`, `Unbreakable` | 3 files of `item_stack` | `engine_inventory_click`, `vanilla_item_entity`, `vanilla_inventory`, `item_tooltip`, `item_model`, `loot_table` | `TypedWrite` for `Damage`. The commit runs the benches `codecs` and `sync_menus`. |
| G3 | `MaxStackSize` | 1 file of `item_stack` | the readers of G2 and `Count::capacity` | `Count::capacity` takes the view. The 22 fixtures that call `ItemTable::leak` build the table through the bake. `item_stack` goes from 49 to 53 entries in G2 and G3, and this stays allowed until step 9. |
| G4 | `Equippable`, with `EquippableSlot` and `SlotGroup` | `item_equipment`, a new crate | `inventory_menu`, `engine_inventory_click`, `player_holders`, `entity_view` | |
| G5 | `Enchantments`, `StoredEnchantments` | `Enchantments` and `EnchantmentLevel` in `enchantment` | `vanilla_death`, `player_holders`, `loot_condition`, `loot_table`, `predicate`, `item_model` | `TypedWrite` for `Enchantments`, written by id. `Enchantments` loses `Component` and `EntityForm`. `EnchantmentId` ends and `Id<Enchantment>` replaces it. `StoredEnchantments` has no type, because no reader exists. `item_tooltip` reads the map through the cursor and needs no type of `enchantment`. |
| G6 | `AttributeModifiers` with `AttributeModifier` and `ModifierDisplay`; then `CustomName`, `ItemName`, `Lore`, `Rarity`, `TooltipDisplay`, the painting line | the first three in `item_equipment`; `TooltipDisplay` a private type of `item_tooltip`; the others no type | `item_tooltip`, `predicate`, `loot_table` | G6a moves the attribute types. G6b moves the text and display types. `TextTape` becomes `pub`. `AttributeId(u16)` ends. `loot_table` writes `AttributeModifiers` through `TypedWrite`. The view holds no heap, and the allocation test of `predicate` still passes. |
| G7 | `ItemModel`; `CustomModelData`, `Trim`, `BlockState`, `DyedColor`, `PotionContents`, `FireworkExplosion`; `AttackRange` | `ItemModel`, `DyedColor`, `Trim`, `BlockState` and `FireworkExplosion`: no type. `CustomModelData` and `PotionContents`: private views of `item_model`. `AttackRange`: a private type of `gui_hud`. | `item_icon`, `item_model`, `gui_hud` | G7a moves the six types of `item_model`. G7b moves `ItemModel` into `item_icon` and `AttackRange` into `gui_hud`. `FireworkExplosion` stays in the nesting of `Fireworks`. The reader of `AttackRange` is the crosshair, and it stays private to `gui_hud` until a kernel of `reach.md` reads it. |
| G8 | G8a: `MapDecorations`, `ContainerLoot`, `Tool`, `Food`, `LodestoneTracker`, `CustomData`, `SuspiciousStewEffects`, `OminousBottleAmplifier`, `Instrument`, `Fireworks`, `BannerPatterns`, `Container`. G8b: `MapId`, `Profile`. G8c: `EnchantmentGlintOverride`, `BundleContents`, `ChargedProjectiles`, `Bees`. `RepairCost` stays until step 8. | G8a: no type. G8b: `MapId` is a newtype beside `MapSummary` in `item_tooltip`, and `Profile` is read by private functions of `item_tooltip`. G8c: private functions and views of `item_model`. | `item_tooltip`, `item_model` | A type with no reader gets no Rust type. `Tool` has no reader, because the `Tool` of `loot_condition` is the tool stack of a loot context. `map_decorations` and `container_loot` read and write through the seed and the walk, as the other roots with `SavedNbt` do. `item_model` walks the child stacks of `BundleContents` and `ChargedProjectiles` through a second source of `StackWithTable` in `item_stack`. G8c deletes the line of `item_component` in `.deslop-please.allow` when `src/` holds at most 15 entries. |

- A view with one reader is a private type of that reader. A view with two or more readers lives
  in the existing crate of its domain. Only the equipment has no such crate.
- `predicate` and `loot_table` read through `Values`, and they compare through `ValueView::same`. Steps 10 and 11 of the migration finish this work.
- `registry_fixtures` builds a stack through the bake, from G3.
- Step 8 deletes `StackView::get` and `Prototype::get` in the commit that moves the last reader.
- G6 changes tests by these rulings:
  - A row of `item_stack` that expects a typed error variant for `CustomName`, `Rarity`,
    `PaintingVariant` or `Lore` expects the error of the shape path. The row must still fail.
  - The test of a list of 257 lines of `Lore` keeps its write and hash halves. A route of the
    public API must refuse the list. The node has the maximum 256 (STK-SHP-013).
  - A test of `engine_inventory_click` that sets `Rarity` or `Lore` sets a type that stays in the
    sum.
  - An unknown attribute id in `type` and an unknown component id in `hidden_components` are
    decode errors, as STK-SHP-016 and the registry table of `item-stack.md` state.
  - The saved form of `hidden_components` drops a repeated element. A display with `type` `default`
    and a `value` is accepted, because `value` is not read for the other types (STK-SHP-016).
- G8 changes tests by these rulings:
  - A row of `item_stack` that expects a typed error variant for one of the 18 types expects the
    error of the shape path. The row must still fail.
  - Rows of the wire range, of the depth, of the list limits, of `same_components` and of the
    recorded bytes and hashes of `map_decorations` and `container_loot` keep their results.
  - The patch of a stack orders its entries by component type id. The wire bytes of a stack with
    two entries may change their order, and the test checks the length and a reread.
- G7 changes tests by these rulings:
  - A row of `item_stack` that expects a typed error variant for one of the eight types expects the
    error of the shape path. The row must still fail.
  - A test that holds an `Identifier` through `ItemModel` holds it through a type that stays in the sum.
  - A row of the shape tables pins `BlockState`, `CustomModelData`, `FireworkExplosion` and the depth of a
    hidden effect of `PotionContents` before the move, and keeps its result after it.

### The lines of `.deslop-please.allow` of the item chain

Eight lines of the file are `wide-directory` lines of the item chain. The table gives the
entries of today and the step that removes each line.

| Directory | Entries | The step that removes the line |
|---|---|---|
| `item_component/src/` | 74 | Step 8 of this RFD (S8): the crate ends |
| `item_stack/src/` | 49 | Done. Step 9 of this RFD removed the line: the cut into four crates of 15, 8, 14 and 8 entries, and two files to `item_table`. It has 53 entries after G3 and more after S8 |
| `item/src/component/` | 27 | Step 11 of this RFD ends the decoder of the predicate types. No section gives the count after it |
| `item/src/` | 17 | No step of this RFD states a count. RFD 46: step 5 of #1114 removes it, after step 11 of this RFD |
| `predicate/src/` | 35 | Step 6 of RFD 44, after its steps 2, 3 and 5. Its step 5 waits for step 11 of this RFD |
| `loot_condition/src/` | 41 | No design. Determination 7 of RFD 44. RFD 46 names the works that the loot kernel RFD waits for |
| `loot_table/src/` | 18 | No design. Determination 7 of RFD 44. RFD 46 names the works that the loot kernel RFD waits for |
| `engine_item/src/` | 33 | E1 of this RFD takes it to about 23 entries, and the line stays. No other step removes it. RFD 46 gives a cut into four crates |

Steps 4a and 4b are merged. The shortest path is 4c-0a and 4c-0c in parallel, then 4c-0b,
then 4c, 5, 6, 7, 8, 9, 10 and 11, then steps 5 and 6 of RFD 44. Step 4c removes 2 lines for certain and the line of `item/src/component/` if step
11 leaves 15 entries or fewer. With RFD 44 it removes 1 more line. The other 4
lines need a design that no RFD has. RFD 46 plans them; no step that can run now removes one.

RFD 44 waits for step 11 of this RFD, not for step 7: its steps 5 and 6 and the line of
`predicate` wait for step 11, and its step 2 merges before step 8 starts. Step 7 is only a
conflict of its step 1. The split of step 4 keeps the numbers 5 to 11, so each of those
references stays correct.

### The changes to the shape file

The specification author made these changes before the walk, in the commits up to
`8604d8378`. The shape file that the walk reads has each of them.

- Add the section `predicates` with a shape for each of the 15 predicate types. In a
  `keyed_map` with two registries, the value of a predicate type gets that shape in place of
  a free NBT. The parameter `keys` stays.
- `profile`: give `properties` the kind `multimap` with the key `name`; give the record of the
  partial profile `bare` on `name` and the record of a property `bare` on `value`; give `name`
  its range of code units; give the choice its order of cases.
- The node `uuid`: add the Int Array form to its `repeat`.
- `potion_contents`: add `bare` on `potion`, and a second effect node whose `hidden_effect` is
  not held.
- The two effect nodes: the default of `show_icon` is the field `show_particles`.
- Each colour: add the colour form to its `fixed_int`.
- `jukebox_playable`: add the inline shape and mark it wire only (STK-SHP-069).
- Each choice with a boolean tag: state that the saved form has no tag, and the order of the
  cases.
- Remove `link`; use `use`.

### The edits to the specification

The specification author makes these edits to `docs/spec/item-stack.md` and to the fixtures.
An implementer does not make them.

| Rule | Edit | Gates |
|---|---|---|
| STK-SHP-065 | Replace the sentence that a default "states nothing about a writer" with the rule of decision 1. State `write: always` as its one exception. | step 5 |
| STK-SHP-071 and Q12 | The writer of the sign text is a case of the default rule. Remove the words "exception to STK-SHP-001" when the rule covers them, and close Q12. | step 5 |
| STK-SHP-070 | State the two causes of decision 2 in place of the sentence about `lock`: each compound in a network NBT, and each map of the wire form. Name `container_loot`, `map_decorations` and the value of an entry of `predicates` as examples. | step 4c |
| STK-TYP-002, section 6.1 | State decision 3: the saved writer of a stack skips a patch entry of a type that is not a saved type. Record one sample of a stack with such an entry: its wire form and its saved form. | step 5 |
| STK-SHP-020, STK-SHP-030 | Done: STK-SHP-077 states that a tag that does not exist is an error in each format, for an entry set of each registry. Section "The decisions of the name tables", decision 9. | step 4c |
| STK-SHP-034, STK-SHP-065 | Add one sample with the amplifier 300 on the wire and one with -1 to `item-component-samples.json`, with the value that the reader gives. The file `item-component-wire-reads.json` holds only cases that expect a decode error. If the maintainer takes the deviation, the two cases go to that file, and `{"byte": {"wire": "clamp"}}` leaves the shape file. | step 4c |
| the samples | List each field with a default that no sample holds at its default value, and add a sample for each. A sample that fails gives the field `write: always`. | step 5 |
| the shape file | No change for decisions 1 to 3. The file has each attribute that they use. | |

The walk also needs three invented cases, which the implementer of step 4 writes: a root with
`saved: none`, a `Byte` with `Clamp`, and an optional field with a default.

This RFD does not cut `engine_item` into crates; RFD 46 does. The first step of that work is
done before the typed views: the stack entity holds `Kind`, `Count` and one `Patch` component, and
the per-type row store ends. No per-type ECS component exists for an item component. A reader
gets a typed view through `StackWithTable`. Whether a live stack in a holder is an entity or a
value stays open (open question 1 of RFD 8).

## The changes to RFD 8

RFD 8 is in prediscussion. This RFD changes five of its statements.

| Statement of RFD 8 | Change |
|---|---|
| `item_component` owns each value type, the patch and the template. | The crate ends. `item_stack` owns the patch and the stack. A typed view lives with its reader. |
| `StackView` has `get<T: ItemComponent>`. | `Values` gives a value by its type id, and `Holds<T>` gives a typed view. `StackView` keeps the kind and the count. |
| Each codec crate implements its trait for each value type. | Each codec is one walk by the shape. `item_shape` owns the wire walk, `item_stack_saved` the saved walk and `item_stack_hash` the hash. |
| A value type holds a template (`Container`, `BundleContents`, `ChargedProjectiles`). | The kinds `Stack` and `Slots` hold a stack as bytes. No cycle of types exists. |
| A stack is in normal form (STK-PAT-005). | No change of the rule. `item_table` makes the normal form, because it has the prototypes. It compares a patch entry with the prototype value through `ValueView::same`. |

## Options not chosen

- **The closed sum with family crates (the draft of RFD 28).** Refused by the mandate. It leaves
  36 to 49 entries.
- **A patch of encoded values with a decode at each read.** The draft of RFD 28 refused it for
  three reasons. This RFD answers each one. No owner of the decoded value: `Holds::get` gives a
  view that borrows the bytes, and the scratch build compiles it. Validation at use: the check
  runs when the value enters the patch. An allocation at a read: a view of a list is an
  iterator.
- **A value as data with a schema.** The draft refused it with the codec rule. In this RFD the
  saved codec is a `Serialize` and a `DeserializeSeed` implementation, which the rule asks for.
- **A value as a tree of nodes in memory.** It needs one allocation for each list and each
  string. It stays as the fallback of section "What would refute this".
- **A typed view through `serde::Deserialize` of the cursor.** A derived struct matches field
  names as strings, and a tick loop has no string lookup.
- **A shape file that the server reads at start.** The decode of a packet has no context
  argument, so the table would be a global with a lock.
- **A shape table that a person writes as a Rust `static`.** Node indexes are not readable, and
  no step checks the table against the reports.
- **One shared crate for each typed view.** A view with one reader needs no crate.
- **NBT bytes as the stored form of a `Text`.** NBT has no Boolean tag, so the hash of a style
  flag is wrong.
- **A streaming normalizer of a text.** It is a second model of the decoder of `Text`.
- **A tape for a subset of texts, with NBT bytes as the fallback.** It gives one kind two stored
  forms, and the first option refuses NBT bytes.

## Risks

- **The irregular forms.** The saved reader accepts more forms than the writer gives. The walk
  reads each form that a sample has. The author did not read each rule of section 8 against
  the shape file, so a reader form with no sample can be absent from it.
- **The samples.** 131 samples for 122 types do not show each case of each choice, each limit
  or each form that a reader accepts. The table of invented types covers each kind and each
  attribute but the three that section "The walk" names.
- **Text in the value.** The production value holds the tape of a text, and the `Serialize` of
  `Text` gives its order. A change of that `Serialize` changes the value, the saved form, the
  hash and the wire bytes together.
- **The map order.** A value keeps the order of its entries, and equality ignores it. The tests
  of `item_stack` with recorded bytes show whether the typed decode of today changes an order.
- **The tests.** `tests/it` of `item_stack` has 3512 lines, and many tests build typed values.
  Their inputs change form. No assertion gets weaker.
- **`profile`.** Its shape uses `Multimap`, `bare`, `chars` and a choice with no saved tag. No
  other type uses `Multimap`. Its 4 samples pass each column, and one invented type uses
  `Multimap`.
- **The value form below `SavedNbt`.** A value of such a type is not the NBT that the wire had.
  A proxy that passes a frame keeps the bytes. A server writes the keys of a compound in the
  order of the fields. A client reads a compound as a map, so the order has no effect.
- **Custom components.** `CustomComponent` of today encodes a type of a host as bytes. This RFD
  does not design its shape.

## What is unproven

The walk proves the vocabulary and the four codecs over a value that is a tree in memory.
Section "Verdict" lists what it proves. These claims have no code yet.

- **The value as bytes.** The walk holds a tree with one allocation for each list and each
  string. No code writes the value form into one buffer, and no code reads a field from it.
- **The cursor.** `ValueRef`, `ValueView` with 11 variants, `Typed` and `Holds` over a real patch.
  The scratch build compiled the traits for one scalar.
- **The two flags of a root**: the copy on the wire and the equality of bytes.
- **The serde form of the saved codec.** The walk reads and writes a tree of its own. No code
  is a `Serialize` or a `DeserializeSeed` implementation by shape, and no code hashes through
  the serializer of `node_serializer.rs`.
- **The cost of the production code.** Only the scratch numbers exist.
- **The count of lines.** The walk has 1890 lines for the declaration reader and the four
  codecs. It has no check, no cursor, no typed view and no serde form. It is an estimate
  against 6986, not a result.
- **The seam of `engine_item`.**
- That the client gets the names of each table and the tags of each registry of an entry set
  from the mcrs server. Step 4c-0b tests it, and it stops when one is absent.
- **The counts of `shallow-module`** of each crate. They are design counts with no margin for
  `item_shape` and `item_stack`.
- **Each witness of the pair table** after the migration. Three of the four are measured for
  the crates of today.
- That `predicate`, `loot_condition` and `loot_table` can read an item predicate as a value
  through the cursor, with no second decoder. The walk shows only that the shape decodes it.
- That the generated file can live in `item_shape` by the rules of the generator.
- **The three gaps of the walk**: an invented case for `saved: none`, a case for `Clamp`, and
  an invented case for an optional field with a default.
- **Decision 3.** Experiment E38 of `item-stack.md` records the sample: a stack with an entry of
  `minecraft:creative_slot_lock`. This RFD shows no run of the saved writer by shape on it.
- **Decision 1 for each field.** Experiments E32, E37 and E38 of `item-stack.md` give a sample
  at the default for each of the 100 fields with a default. This RFD shows no run of the saved
  writer by shape on them.
- The value of a component type key in a keyed map of predicates. The samples have only `{}`.
- The wire form of `potion_contents` with a hidden effect (U4 of `item-stack.md`).

## What would refute this

The shape model is wrong when it is a second sum of the component types. RFD 2 gives the
measure. Items are material that people build with, so each concept is a cost to each builder.
A developer holds one model of a crate. A claim is something that somebody can check. Each
test below is a check.

- **A walk needs the component type.** A function of a walk below the root lookup takes a type
  id or a path, or one node gives two results below two roots. The walk of step 2 did not fire
  this test: its functions have no such parameter. The test stays for the production walk.
- **A parameter selects code.** A parameter of a kind or an attribute is not a number, a name,
  a node, a field index or a word that names a format rule. A parameter with one word for each
  type that uses it is such a selector.
- **A kind has no case with an invented name.** The walk of step 2 runs on a table of type
  names that the game does not have. A kind or an attribute that has no case in that table
  holds the rule of one type. Each of the 31 kinds has a case. Three attribute values have
  none: `saved: none`, `Clamp`, and the default of an optional field. An invented case for
  each one must pass before step 4 merges, or the attribute value leaves the vocabulary.
- **A sample fails.** The walk does not give one recorded sample in one format. Step 2 states
  the compare of each format. No shape that passes the three tests above gives the sample. No
  sample failed in the walk of step 2. The test stays for each new sample and for the
  production walk, which runs the same samples file.
- **A reader pays for a kind that it does not use.** `ValueView` has 11 variants. A reader of a
  value sees them and not the 31 kinds. A kind that needs a variant for one type refutes this
  RFD. Each reader that matches `ValueView` then holds that type in mind.
- **More code.** After step 8, count the lines of `item_shape`, `item_stack`, `item_stack_saved`
  and `item_stack_hash`, without the generated table. They replace 6986 lines: the five files
  with one arm for each type (4229) and `item_component/src` (2757). A larger count refutes
  this RFD. The walk of step 2 has 1890 lines without a cursor, a check and a serde form.
  That number is an estimate and not a result.
- **The value as bytes costs more than a tree.** Step 4 writes the value form and the cursor.
  When a kind cannot be read from one buffer without an allocation or a second table, the
  value becomes a tree of nodes. The shape, the codecs by walk and the crate table stay.
- The maintainer reads the rule of raw retention against a value in an encoded form. Then the
  value becomes a tree of nodes. The shape, the codecs by walk and the crate table stay.
- The bench of the production code is over the threshold for the wire read, the saved read or
  a click.
- The full count of `shallow-module` fails for `item_shape` or `item_stack`, and no real cut
  exists.
- A system must read, in each tick, a field that follows a list, and it has no place for its
  own component.
- `inventory_file` needs the hash. Then V and H have no witness and are one crate of 13
  entries.
- A reader of an item predicate cannot read it as a value. Then two decoders of a predicate
  stay, and the value "One way to do one thing" of RFD 2 fails.

## Verdict

**The vocabulary and the four codecs are proven. The value as bytes and the cost are not.** The
design is proven enough to start the migration, with one gate.

What the walk proves:

- 31 kinds and the attributes of section "The shape" give each of the 122 component types and
  each of the 15 predicate types. That is true for the wire read and write, the saved read and
  write in JSON and in NBT, and the hash.
- One description serves each format. No codec has an arm for a component type, and no
  function below the root lookup takes a type id.
- The predicate types need no kind of their own.
- The first and the fourth test of section "What would refute this" did not fire. The third
  test is open for three attribute values, and it fired for no kind.
- The second test did not fire. Each parameter of the walk is a number, a name, a node, a
  field index or a word of a closed list, and no list has one word for each type. Five words
  have one user in the shape file: `Clamp`, `WireOnly`, `IntArray`, `Bare` of a list and
  `held: No`. Each of them but `Clamp` has an invented case.

What the walk does not prove is in section "What is unproven". The largest part is the
principle "a value is bytes". The walk holds a tree, which is the fallback of section "Options
not chosen". Thus the walk proves the shape model for both value forms. It proves neither the
read nor the cost of the byte form.

Why that is enough to start:

- The steps that come first do not depend on the open part. They are true for a value as bytes
  and for a value as a tree.
- "Simplicity that can grow": the fallback is a change of the value and of the cursor. The
  shape, the walks, the generator and the crate table stay.
- "Momentum": the part that gives most of the result is the end of one arm for each type in
  four codecs. The walk shows that part.

The first code steps, in this order:

1. **Done: the bench**, in `item_stack`, with the fixtures crate
   `tools/fixtures/mcrs_minecraft_item_stack_fixtures`. It is step 1 of the method of section "Costs". It
   changes no behaviour. The maintainer sets the thresholds before the next run.
2. **Step 4**, with step 3 in it: the new crate `item_shape`, the generator step in
   `mcrs_minecraft_update` that writes the keys and the flags of `item_component_key`, and the
   end of `skip_value.rs` and `shape_skip.rs` in `item_stack`. It is the first step of the new
   model. This RFD is published before its pull request, because it adds a crate.

The first migration step is step 4. The bench is not a migration step: it gives the numbers
that the later steps compare.

No one step proves the value as bytes. Each step gives a part, and each part is a gate.

| Step | What it measures | Test that it can fire |
|---|---|---|
| 4 | the value form in one buffer, the check, the cursor; the bench of the wire read; the count of `shallow-module` and the lines of `item_shape` | the value as bytes, the bench, `shallow-module` |
| 5 and 6 | the saved walk as `Serialize` and `DeserializeSeed`; the bench of the saved read and of the hash | the bench, more code |
| 7 | the typed views over a real patch; the bench of a click | a reader pays for a kind, the bench |

When a test fires, the value becomes a tree before the next step. The last exit is before
step 8. Step 8 deletes the typed codecs, so no step after it has a way back.

Before step 4 merges: the three invented cases pass. The maintainer decided the word `Clamp`:
it stays. Before step 5 starts: the specification has the edits of decisions 1 and 3.

## Why the first test did not fit

The first text had this test: "The shape enum needs more than 32 kinds, or more than 5 kinds
have one user. Then the vocabulary is a sum of component types under another name." The spike
gave 31 kinds and 6 forms with one user, so the second half fired. The test was wrong for three
reasons.

- **It counted users, and the defect is knowledge of a type.** A sum of component types is code
  that knows which type it reads. `Long`, `Position`, `Set`, `Slots` and `Bounds` do not know.
  Each one is a general form of data that has one user in this game version. The count of users
  changes with a game version, and the form does not.
- **It passed the real defect.** The effect node gives one result below `consumable` and
  another below `potion_contents`. A function for that type has no kind, so the count stays
  the same. The same is true of a parameter with one word for each type. Thus the test "the
  rule names no component type" is necessary and not sufficient. The tests of this text ask
  what a walk knows and what a parameter can be.
- **It measured the wrong surface.** The cost of RFD 2 is the concepts that a builder holds. A
  reader holds `ValueView`, with 11 variants. An author of a shape holds the kinds that the shape
  uses. Neither holds a kind with one user, unless that user is the type in hand. The limit of
  32 had no source, and this text has no limit on the count of kinds.

The first text also had "byte for byte" for each format. The order of the keys of an NBT
compound in a sample is not the order of the fields, so that compare fails for a correct
value. Step 2 states the compare of each format.

## References

- The draft of RFD 28, branch `deslop-itemcomp-rfd`, commit `4d836e75c`.
- RFD 8: Item stack model. `docs/rfd/0008-item-stack-model.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
- RFD 26: The cut criteria for a crate that has no witness.
- RFD 29, section "The method of the counts".
- `AGENTS.md`, sections "Layers", "Data-driven, not hardcoded" and "Ownership, locks, dispatch
  and allocation". `.agents/rules/codec.md`.
- `docs/spec/item-stack.md`: STK-PAT-007, STK-EQ-005, STK-EQ-006, STK-TYP-001 to STK-TYP-004,
  STK-NET-009, section 8 with STK-SHP-065 to STK-SHP-072, deviation D16, experiment E35.
- The walk: `tools/mcrs_minecraft_item_shape_spike`, branch `deslop-itemshape-spike`, commit
  `f60e07f0b`.

## Status

2026-12-07: first text. The author read the codecs at commit `a59a61f53`, built a scratch
workspace for the read aspect and wrote the model. No determination exists. The review pass of
RFD 1 did not run on this text.

2026-12-07: revised with the facts of the spike on the branch `deslop-itemshape-spike`. The
vocabulary has 31 kinds and the attributes of section "The shape". The tests of section "What
would refute this" changed, and section "Why the first test did not fit" gives the reason. Step
1 of the migration is done. The walk of step 2 is the proof, and no code of it exists.

2026-12-07: final text of the prediscussion, after the walk at commit `f60e07f0b`. Step 2 of
the migration is done. The vocabulary has the word `OutOfRange` of `Byte` and the default rule
for the reader and the writer. Section "The decisions from the walk" answers three questions,
and section "Verdict" states what is proven. No determination exists. The maintainer
publishes.

2026-12-09: section "The decisions of step 4" added, with the code of step 4. It answers the
questions about levels, ranges, the unit, a cycle in the shape file and the types with no typed
model. The sentence on the check in section "The value" follows decision 2.

2026-12-10: section "The decisions of the name tables" added, after the stop of the implementer
of step 4c. Each registry that the shape file names gets a generated table with its tags, and
the steps 4c-0a, 4c-0b and 4c-0c come before 4c. Open question 1 about the tags of 11 registries
goes to the specification author, and it gates step 4c.

2026-12-10: the lead accepts decision 10 of section "The decisions of the name tables". Step
4c-0b changes the imports of 13 crates outside `item` in one pull request, because a re-export
is a second path. Step 4c-0a is done: `Registries` has `tag_id_of` and `tag_name_of`.

2026-12-10: decision 9 follows STK-SHP-077. An unknown tag or entry is an error for each
registry, in the wire form and in the saved form, and the value form never holds a name.

2026-12-10: step 4c is done. A position in the value form is 3 var-ints, `x`, `y` and `z`, and
the names of the new errors are accepted. Each root keeps `WireRead::Walk` and
`Equality::Walk`. The `Copy` roots of decision 6 in `keys_generator` are a separate later item.

2026-12-10: section "The decisions of step 5" added. The lead accepts the tape as the stored
form of the kind `Text`, and section "Options not chosen" gives the three options that the lead
refused.

2026-12-10: decision 1 of step 5 amended. The wire write replays the tape into the NBT byte
writer, and a human-readable sink gets a `Text` that the tape deserializer rebuilds.

2026-12-10: section "The decisions of step 7" added. The cursor, the writer and the codec crate
`item_shape_codec` have their names, the commits C1 to C7 and the reader series. The codecs move
out of `ShapeTable`, `TextTape` is `pub`, and `item_shape` gets `serde`. The lead accepts the
crate map.

2026-12-10: decisions 2, 3, 4 and 7 of step 7 amended. `ValueView` and its parts move into
`value_ref.rs`, and `item_shape` has 14 entries. `ValueRef::new` takes the table by reference.
`FieldRef::is_default` replaces `Record::is_default`. `Saved::new` takes the component type. The
wire write walks once. `Header::Entry(id)` writes `id + 1`.

2026-12-10: replaced decisions 1, 3, 4 and 7 of step 7, the table of the crates and the table of
the pairs. The earlier text put the codecs in a crate `item_shape_codec` above the view crate, and
it gave them the public `ValueWriter`, `Header`, `Close` and `Mark`. The owner chose the cut
between the frame and the value engine, with the crates `item_shape` and `item_value`. The
commits `983b0630f` and `c72298c18` stay as history.

2026-12-10: decisions 1, 4, 7 and 8 of step 7 amended again, with the crates table, the table of
the pairs and the migration rows. The crate `item_value` is not made. `item_shape` keeps 15 entries
and holds the wire check, the codecs, the cursor and the typed traits. The frames, `HashedStack`
and `WireError` stay in `item_stack`. The cut between the frames and the value engine moves to
step 9, after step 8 removes `BuiltinKey`.
