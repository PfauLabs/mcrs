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
  dense tag id through `NameLookup`.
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
`docs/spec/fixtures/item-component-samples.json` on the branch `deslop-itemshape-spike`, commit
`47612b326`. Each of the 122 types has a shape and one sample from the game: the input, the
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

The author of this text read sections 8.1 to 8.4 of `item-stack.md` against the shape file.
The specification states these reader forms, and the shape file does not have them:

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
    Byte,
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
    EntryOrInline { table: NameTable, inline: NodeId, saved: InlineForm },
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

The enum has 31 kinds: 16 leaves and 15 kinds that hold a node. The shape file of the spike
also has 31 names, and the two sets are different. `link` of the file is not a kind: a node
that refers to its own shape is a node index, as `use` is. `Multimap` is new.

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
| A field | `default` | The reader takes this value when the key is absent. The value is a constant, or the value of another field of the same record. |
| A field | `write` | `Omit`: the saved writer omits the field when its value is equal to the default. `Always`: it writes the field. |
| A field | `held` | `No`: each reader reads the field and drops it. The value holds the absent form, and each writer writes the absent form. |
| A record | `bare` | The saved reader also accepts one bare value of the field with this index. Each other field is then absent. The writer writes the record. |
| A root | `saved` | `None`: the type is not a saved type (STK-TYP-002). |
| `FixedInt` | `IntForm` | `Colour`: the saved reader also accepts a list of 3 numbers (STK-SHP-032). |
| `String` | `chars` | The saved reader refuses a code unit out of this range. |
| `Word` | the id of each word | The wire id of a word is data. It is the index of the word when the file gives a list. |
| `Nbt` | `NbtForm` | `Snbt`: the saved writer gives one SNBT string. The reader accepts a string and a compound in each form. |
| `List` | `single` | `Bare`: the saved writer gives a list of one element as that element. The reader accepts both. |
| `Repeat` | `ArrayForm` | `IntArray`: the saved form in NBT is one Int Array tag, and the hash node is an int array. |
| `EntryOrInline` | `InlineForm` | `WireOnly`: the saved form has no inline case. An inline value has no saved form, and STK-NET-009 applies. |
| `Choice` | `Tag` | The wire tag is a boolean, a var-int or a registry entry. The saved tag is a key with a word, a key with a registry entry, or `None`. With `None`, the tag gives an order of the cases, and the saved reader takes the first case of that order that accepts the value. |

That is 3 attributes of a field, 1 of a record, 1 of a root and 8 parameters of kinds that
select a format rule. A limit, a range and a count are also parameters. They select no rule.

- A field of the kind `Optional` has no key when it has no value. A field with the default
  "the empty list" has no key when the list is empty. Thus the four states of `Presence` of the
  first text are `Optional`, `default` and `write`.
- `Entry` is a dense id on the wire and a name in the saved form. `NameTable` is the enum of
  `item_stack` today.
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

A value is in the value form. The value form is the wire form with eight differences. Each one
is the rule of a kind or of an attribute, not of a component type.

| Kind or attribute | Wire form | Value form |
|---|---|---|
| Each var-int | each encoding that the reader accepts | the shortest encoding |
| `EntrySet` | a tag is a name | a tag is a dense tag id |
| `Set` | a second copy of an element can occur | each element occurs one time |
| `Slots` | empty slots can end the list | the last slot is not empty |
| `Multimap` | the records of one key can be apart | the records of one key are together |
| `Position` | one long, which holds the low bits of each int | the 3 ints |
| `SavedNbt` | one network NBT | the value form of the node |
| A field with `held: No` | the field can have a value | the field has its absent form |

A saved position can hold an int that the wire long cannot (STK-SHP-039 gives `y` = 4096). The
value holds the 3 ints, so a saved form stays the same after a read.

A type with `SavedNbt` has no copy on the wire. Its wire read is the saved read from an NBT,
and its wire write is the saved write. Thus an unknown key and a pair of equal bounds do not
stay in a value. 6 types have this kind.

- **The check.** `ShapeTable::check` reads one wire value and gives its bounds or an error. It
  checks each range, each word index, each boolean byte, each depth limit and each list limit.
  It needs no names. A frame is the result of the check.
- **The wire read** is `ShapeTable::read_wire`. It runs the check, writes the value form and
  resolves each tag name through `NameLookup`. It gives an error for a tag without an id and
  for an entry id without a name, as `known_id` does today. The generator sets a flag on a root
  whose shape has no row of the table, no `Stack` and no `KeyedMap`. For such a type the wire
  read is the check and one copy, when each var-int is in its shortest encoding.
- **The wire write** is `ShapeTable::write_wire`. It is one copy for a type with the flag. For
  each other type it writes each tag as its name.
- A patch takes a value only from the wire read, the saved read or `Typed::write`. Thus a value
  in a patch is always in the value form, and no read validates.
- **Equality** follows STK-PAT-007. The generator sets a second flag on a root whose shape has
  no float, no map, no multimap, no keyed map, no set, no text, no NBT and no stack. Two values
  of such a type are equal when their bytes are equal. For each other type, `PartialEq` of the
  cursor walks the two values by the shape: a map, the keys of a multimap and a set without
  order, a float by STK-EQ-005, a free NBT by STK-EQ-006, a stack by its patch.
- **The exceptions of STK-PAT-007.** STK-SHP-017 is the kind `Set`. STK-SHP-027 states that the
  order of the property groups of a profile has no effect and that the form of the profile has
  an effect. The kind `Multimap` gives the first statement. The kind `Choice` gives the second,
  because the value holds the tag of its form. No code confirms the shape of `profile`.
- **The hash of a value in a hash map** walks the same shape. It gives only the length of a
  map, of a multimap and of a set. It skips a float, a text, an NBT and a stack, as `Lore` and
  `Tool` skip a part today.

### The four codecs

| Codec | Form in this model |
|---|---|
| Wire read and write | `ShapeTable::read_wire` and `ShapeTable::write_wire`; a copy for a type with the flag |
| Saved write, to NBT or JSON | `impl Serialize for Saved<'_, L>`: a walk of the bytes by the shape |
| Saved read, from NBT, JSON or the command form | `impl DeserializeSeed for SavedSeed<'_, L>`: it writes the bytes of the value |
| Hash | the saved write into the hash serializer that `node_serializer.rs` has today |

The patch map uses the third rule of `.agents/rules/codec.md`: a `MapAccess` visitor reads the
component name, resolves its shape, and calls `next_value_seed`. `L` is `NameLookup`, as today.
The saved read gives an error at load for a missing field, a bad range or an unknown name.

### Typed access

```rust
pub trait Values {
    fn value(&self, component: ComponentType) -> Option<ValueRef<'_>>;
}

pub trait Typed<'a>: Sized {
    const TYPE: ComponentType;
    fn read(value: ValueRef<'a>) -> Option<Self>;
    fn write(&self, writer: &mut ValueWriter<'_>);
}

pub trait Holds<'a, T> {
    fn get(&'a self) -> Option<T>;
}

pub struct NoComponents;
```

- `ValueRef` is a cursor: the bytes, the node and the table. It has two methods. `view` gives
  the enum `View`, with one variant for each family of kinds: a leaf, an optional value, the
  items of a list, a set, a multimap or the slots, the entries of a map or a keyed map, an
  entry id, an inline value, an entry set, a case of a choice, a stack and an NBT. That is 10
  variants. A long, a position and bounds are leaves. An item of the slots is an optional
  stack. `field` gives one field of a record by its index.
- A typed reader matches the variant that it expects and gives `None` for each other variant.
  Thus a typed reader that disagrees with the table gives `None`. It never gives a wrong
  value, and it never panics.
- An entry set gives a dense tag id or dense entry ids. No read resolves a name.
- A typed value is a view. `Damage` holds an `i32`. A view of a list holds a cursor and gives an
  iterator. No read allocates.
- A reader states its types: `stack: &'a (impl Holds<'a, MaxStackSize> + Holds<'a, Damage>)`.
- A host of bytes implements `Values` and gets `Holds<T>` for each `T`. A host that stores `T`,
  such as a row of `engine_item`, implements `Holds<T>` itself. `NoComponents` is the one empty
  host.
- `Values::value` gives the effective component of STK-PAT-002. The host with the prototype
  table is `StackWithTable` of `item_table`.
- A write goes through `Typed::write`, and the patch runs the check on the result.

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
            View::Leaf(Leaf::Int(damage)) => Some(Self(damage)),
            _ => None,
        }
    }

    fn write(&self, writer: &mut ValueWriter<'_>) {
        writer.leaf(Leaf::Int(self.0));
    }
}
```

`Damage` is in `item_stack`, because section 7 of `item-stack.md` owns the four types of the
count and the damage. A system reads it with `stack.get()`.

**A text: `lore`.**

```json
"minecraft:lore": { "list": { "item": "text", "max": 256 } }
```

The wire form of a text is a network NBT. The saved write gives that NBT to the serializer. The
saved read takes a text in each form that `text-component.md` accepts and writes the NBT. The
tooltip is the one reader. Its view of `Lore` gives each line as the bytes of one NBT, and the
tooltip decodes a line into `Text` when the hovered stack changes. That view is a private type
of `item_tooltip`.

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
- No rule of `item-stack.md` states the inline song of `jukebox_playable`, and the shape file
  has no inline shape. That is a gap of the specification. This RFD does not state that shape.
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

No predicate type has a shape today, and 4 of the 15 occur in a sample. The vocabulary of this
text is final for the 122 component types only.

### Where the set is closed

1. **The declaration.** `docs/spec/fixtures/item-component-shapes.json` is the machine form of
   section 8 of `item-stack.md`. The specification author owns it. An implementer never edits
   it without a rule of the specification.
2. **The generator.** `cargo run -p mcrs_minecraft_update -- keys` reads the declaration and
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
| `MaxStackSize`, `MaxDamage`, `Damage`, `Unbreakable` | `engine_item`, `engine_inventory_click` | `item_stack`: section 7 of `item-stack.md` |
| `Equippable`, with `EquippableSlot` and `SlotGroup` | `inventory_menu`, `engine_inventory_click`, `player_holders` | `item_equipment`, a new crate |
| `SwingAnimation`, `SwingKind`, `AttackAnimation`, `InteractAnimation`, `PiercingWeapon` | `vanilla_swing`, `vanilla_block_place` | `swing`, the kernel of `arm-swing.md` |
| `Enchantments` | `vanilla_death`, `player_holders`, `loot_condition` | `enchantment`; each of the three holds it today |
| `CustomName`, `ItemName`, `Lore`, `Rarity`, `TooltipDisplay`, the attribute lines, the painting line | `item_tooltip` | private types of `item_tooltip` |
| `ItemModel` | `item_icon` | a private type of `item_icon` |
| `AttackRange` | `client_gui` | a private type of `client_gui`, until a kernel of `reach.md` reads it |
| `Tool` | `loot_condition` | a private type of `loot_condition`, until a block breaking kernel reads it |

- A view with one reader is a private type of that reader. It needs no crate and no witness.
- A view with two or more readers lives in the existing crate of its domain. Only the
  equipment has no such crate.
- `item_tooltip` reads the enchantment map through the cursor. It prints a name for each dense
  id and needs no type of `enchantment`.
- The other component types have no reader and get no Rust type. A reader that arrives later
  writes one view in its own crate.
- `predicate` and `model` compare and read a value by its type id. They use the saved read and
  `PartialEq` of the cursor. The `match` of 44 arms in `component_holder.rs` goes away.

### The crates

| Crate | Layer | Entries | Files | Depends on |
|---|---|---|---|---|
| `item_component_key` | 4 | 13 | the 10 of today, `data_component_type_keys`, `data_component_type_flags`, `component_type` | as today |
| `item_shape` | 4 | 14 | `lib`, `shape`, `name_table`, `name_lookup`, `leaf`, `shape_table`, `shapes` (generated), `value_ref`, `view`, `value_writer`, `values`, `typed`, `holds`, `shape_error` | `item_component_key`, `wire`, `nbt` |
| `item_stack` | 4 | 14 | `lib`, `kind`, `count`, `patch`, `item_stack`, `wire_stack`, `wire_stack_with_length`, `stack_view`, `hashed_stack`, `stack_error`, `max_stack_size`, `max_damage`, `damage`, `unbreakable` | `item_shape` |
| `item_stack_saved` | 4 | 6 | `lib`, `saved`, `saved_seed`, `saved_text`, `nbt_depth`, `saved_error` | `item_stack`, `serde`, `text` |
| `item_stack_hash` | 4 | 7 | `lib`, `hash_stack`, `node_hash`, `node_serializer`, `array_serializer`, `hash_scratch`, `hash_error` | `item_stack_saved` |
| `item_equipment` | 4 | 4 | `lib`, `equippable_slot`, `slot_group`, `equippable` | `item_shape` |
| `item_table` | 4 | 8 to 11 | the 8 of today, and `prototype`, `prototypes`, `stack_with_table` of `item_stack` | `item_stack_saved` |
| `swing` | 4 | 8 | the 3 of today and 5 views | `item_shape` |
| `enchantment` | 4 | 5 | the 4 of today and `enchantments` | `item_shape`, a new line of its manifest |
| `item_component` | | 0 | the crate ends | |

- `item_shape` and `item_stack` are `#![no_std]` with `alloc`. They have no `serde`.
- `shapes.rs` is in `item_shape`, not in the key crate. `item` and `registry_catalog` take the
  key crate for its keys, and they must not get `wire` and `nbt`. Determination 10 of RFD 14 is
  about key files. A shape table is not a key file. The generator writes owner files outside
  key crates today.
- `hashed_stack.rs` holds the data types `HashedStack` and `HashedComponent`, so a packet names
  no hash code.
- `item_shape` and `item_stack` have 14 entries each. One more file is the limit.
- `wire_stack.rs` and `wire_stack_with_length.rs` are the frames of today. A frame becomes a
  stack through `ShapeTable::read_wire`, in a crate that has the names.

**The counts of `shallow-module`.** The numbers are a design count from the lists of this RFD.
No lint ran. A crate fails when it shows more than 7 functions, one list is longer than 7, and
it hides no more functions than it shows.

| Crate | Shown | Hidden | Longest list | Result by design |
|---|---|---|---|---|
| `item_shape` | about 17: 4 of `ShapeTable`, 2 of `ValueRef`, 5 of `ValueWriter`, 6 trait methods | about 20: the var-int, the fixed bytes, the skip and the copy of each kind, the depth, the map compare | `ValueWriter`, 5 | it passes only because no list is longer than 7 |
| `item_stack` | about 20 | about 6 | `Patch`, at most 7 | it passes only because no list is longer than 7 |
| `item_stack_saved` | 2 | about 25 | 1 | it passes |
| `item_stack_hash` | 3 | about 30 | 1 | it passes |
| `item_equipment` | 4 | 0 | 2 | it passes |

The equality and the hash of a value are implementations of `PartialEq` and `Hash`. A function
in a trait implementation is not in the count, and an iterator of the cursor is a trait
implementation. The first two rows pass by one condition only. The pull request of each crate
gives the full count of RFD 29.

### The pair table

The six parts are K (`item_component_key`), S (`item_shape`), T (`item_stack`), V
(`item_stack_saved`), H (`item_stack_hash`) and E (`item_equipment`). The edges are K below S,
S below T and E, T below V, V below H. A move into `item_table`, `swing` or `enchantment` is a
move to the existing owner and needs no test (RFD 14).

| | S | T | V | H | E |
|---|---|---|---|---|---|
| K | `item` | `item` | `item` | `item` | `item` |
| S | | `inventory_menu` | `protocol_game` | `protocol_game` | `protocol_game` |
| T | | | `protocol_game` | `protocol_game` | `inventory_menu` |
| V | | | | `inventory_file` | `inventory_menu` |
| H | | | | | `inventory_menu` |

How to read a witness:

- `item` holds `item_component` today only for the registry keys, and it holds no stack crate.
  That is measured. After the move it holds K alone.
- `inventory_menu` holds `item_component` today only for `EquippableSlot`, and it holds no
  stack crate. That is measured. After the move it holds E, S and K.
- `protocol_game` holds `item_stack` and not `item_table` today. That is measured. Its packets
  name only the wire stack and the hashed stack. After the cut it holds T, S and K.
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
   sample of each type: the input, the saved form, the hash and the wire bytes. The spike is on
   the branch `deslop-itemshape-spike`, commit `47612b326`. Its check read only the wire bytes.
2. **The walk, in the spike worktree.** It is throwaway code and it does not merge. It is the
   proof of this RFD.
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
   One sample for each type does not reach each attribute value. The specification author adds
   samples for these: bounds with two different limits, a list of one element and of two, each
   case of each choice, a profile with three property names, the map form of the properties, a
   bare string, a colour as a list, and one value of each predicate type.
3. Move the registry files to `item_component_key` (move 1 of the draft of RFD 28).
4. The crate `item_shape`: the shape, the table, the generator step, the check and the cursor.
   `skip_value.rs` and `shape_skip.rs` end. A test compares the bounds of each recorded stack
   with the bounds of the typed decode.
5. The saved write by shape. A test compares it with `saved_form.rs` for each recorded stack and
   each item definition. `saved_form.rs` ends. The hash uses the new write.
6. The saved read by shape. `saved.rs` ends, and the bake of `item_table` reads through the
   seed.
7. The typed views and `Holds`. One series for each crate group moves its readers from
   `StackView::get` to a view. `item_equipment` starts here, and `swing` and `enchantment` get
   their views.
8. The patch holds each value as bytes. `wire_read.rs`, `wire_write.rs`, `Builtin`,
   `BuiltinKey`, `for_each_builtin!`, `ItemComponent`, `ItemTemplate` and the six variants of
   `PatchEntry` end. `item_component` ends.
9. Cut `item_stack` into `item_stack`, `item_stack_saved` and `item_stack_hash`.
10. `predicate` and `model` read and compare by type id.
11. `predicate`, `loot_condition` and `loot_table` read an item predicate as a value, through
    the saved read and the cursor. The serde decoder of the 15 predicate types in `item` ends.

Steps 5 and 6 change no behaviour for the 44 types. They add a saved form for the other 78
types, so they are not a `refactor`. At most three old paths are open at one time: the typed
codec, `StackView::get` and the decoder of the predicate types.

### The changes to the shape file

The specification author makes these changes before the walk. Each one needs a rule of the
specification.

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
- `jukebox_playable`: add the inline shape and mark it wire only. A rule of `item-stack.md`
  must state that shape first.
- Each choice with a boolean tag: state that the saved form has no tag, and the order of the
  cases.
- Remove `link`; use `use`.

This RFD does not cut `engine_item`. Its rows become the typed views that a plugin registers,
and one component holds the patch. That is the work of its own RFD, with open question 1 of
RFD 8.

## The changes to RFD 8

RFD 8 is in prediscussion. This RFD changes five of its statements.

| Statement of RFD 8 | Change |
|---|---|
| `item_component` owns each value type, the patch and the template. | The crate ends. `item_stack` owns the patch and the stack. A typed view lives with its reader. |
| `StackView` has `get<T: ItemComponent>`. | `Values` gives a value by its type id, and `Holds<T>` gives a typed view. `StackView` keeps the kind and the count. |
| Each codec crate implements its trait for each value type. | Each codec is one walk by the shape. `item_shape` owns the wire walk, `item_stack_saved` the saved walk and `item_stack_hash` the hash. |
| A value type holds a template (`Container`, `BundleContents`, `ChargedProjectiles`). | The kinds `Stack` and `Slots` hold a stack as bytes. No cycle of types exists. |
| A stack is in normal form (STK-PAT-005). | No change of the rule. `item_table` makes the normal form, because it has the prototypes. It compares a patch entry with the prototype value through `PartialEq` of the cursor. |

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

## Risks

- **The irregular forms.** The count of 31 kinds comes from the shape file and from sections 8.1
  to 8.4 of `item-stack.md`. The saved reader accepts more forms than the writer gives. The
  author did not read each rule of section 8 against the shape file, and no check read a saved
  form or a hash by its shape.
- **The predicate types.** They have no shape. A predicate can need a kind that the 122
  component types do not need.
- **One sample for each type.** A sample shows one value. It does not show each case of a
  choice or each form that a reader accepts.
- **Text in the value.** The wire NBT of a text and its saved form must agree byte for byte in
  each direction.
- **The map order.** The wire write keeps the order of the entries that it received. A test
  with recorded bytes shows whether a typed decode of today changes that order.
- **The tests.** `tests/it` of `item_stack` has 3512 lines, and many tests build typed values.
  Their inputs change form. No assertion gets weaker.
- **`profile`.** Its shape uses `Multimap`, `bare`, `chars` and a choice with no saved tag. No
  other type uses `Multimap`. No code confirms the shape.
- **The value form below `SavedNbt`.** A value of such a type is not the NBT that the wire had.
  A proxy that passes a frame keeps the bytes. A server writes the keys of a compound in the
  order of the fields. A client reads a compound as a map, so the order has no effect.
- **Custom components.** `CustomComponent` of today encodes a type of a host as bytes. This RFD
  does not design its shape.

## What is unproven

- The saved write and the saved read by shape, for any type. No code exists.
- That 31 kinds give each of the 122 types in four codecs. The spike confirms the wire read of
  one sample for each type, with a shape file that this text changes.
- That the same kinds give the 15 predicate types.
- The value form: the scratch build has no tag, no set and no shortest var-int. No code has a
  multimap, a field that is not held or a value below `SavedNbt`.
- The equality of `profile` by the kinds `Multimap` and `Choice`.
- That `predicate`, `loot_condition` and `loot_table` can read an item predicate as a value,
  with no second decoder.
- The value of a component type key in a keyed map of predicates. One sample has `{}`.
- The counts of `shallow-module`. They are design counts with no margin for two crates.
- Each witness of the pair table after the migration. Three of the four are measured for the
  crates of today.
- The cost of the production code. Only the scratch numbers exist.
- The seam of `engine_item`.
- That the generated file can live in `item_shape` by the rules of the generator.

## What would refute this

The shape model is wrong when it is a second sum of the component types. RFD 2 gives the
measure. Items are material that people build with, so each concept is a cost to each builder.
A developer holds one model of a crate. A claim is something that somebody can check. Each
test below is a check.

- **A walk needs the component type.** A function of a walk below the root lookup takes a type
  id or a path, or one node gives two results below two roots. The walk of step 2 shows it:
  its functions have no such parameter.
- **A parameter selects code.** A parameter of a kind or an attribute is not a number, a name,
  a node, a field index or a word that names a format rule. A parameter with one word for each
  type that uses it is such a selector.
- **A kind has no case with an invented name.** The walk of step 2 runs on a table of type
  names that the game does not have. A kind or an attribute that has no case in that table
  holds the rule of one type.
- **A sample fails.** The walk does not give one recorded sample in one format. Step 2 states
  the compare of each format. No shape that passes the three tests above gives the sample.
- **A reader pays for a kind that it does not use.** `View` has 10 variants. A reader of a
  value sees them and not the 31 kinds. A kind that needs a variant for one type refutes this
  RFD. Each reader that matches `View` then holds that type in mind.
- **More code.** After step 8, count the lines of `item_shape`, `item_stack`, `item_stack_saved`
  and `item_stack_hash`, without the generated table. They replace 6986 lines: the five files
  with one arm for each type (4229) and `item_component/src` (2757). A larger count refutes
  this RFD. The walk of step 2 gives the first estimate.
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
  reader holds `View`, with 10 variants. An author of a shape holds the kinds that the shape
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
  section 8.

## Status

2026-12-07: first text. The author read the codecs at commit `a59a61f53`, built a scratch
workspace for the read aspect and wrote the model. No determination exists. The review pass of
RFD 1 did not run on this text.

2026-12-07: revised with the facts of the spike on the branch `deslop-itemshape-spike`. The
vocabulary has 31 kinds and the attributes of section "The shape". The tests of section "What
would refute this" changed, and section "Why the first test did not fit" gives the reason. Step
1 of the migration is done. The walk of step 2 is the proof, and no code of it exists.
