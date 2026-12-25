# RFD 78: One held value for typed data

- Authors: andreypfau
- State: published
- Labels: codec, architecture, crate

This RFD states how a decoder keeps a value before its type is known. Read it before you write a
`Deserialize` that looks at one field before it reads the others.

## Terms

- **Held value**: a value that a decoder keeps in memory until its type is known.
- **Tag field**: the field that selects the type of the value, for example `type` or `action`.
- **Rest**: the fields of a map that no declared field of a struct takes.

## Problem

A decoder holds a value for three reasons. A tag field selects the type of the value, the form of
the value selects the type, or two types share the fields of one map.

The repository had several holders, and each one lost a fact:

- `NbtTag` has no `null` and no boolean. A JSON value that went through it failed on a `null` that
  the game accepts.
- The private buffer of serde keeps no format. A value that is read from it always reports JSON.
  The number tags of NBT then follow the rules of JSON.
- The shared buffer of this repository stored its format beside the value. Each reader had to pass
  the format on, and a reader that forgot it changed the result without an error.

A data pack file was also read twice. The first read was strict, and a second read without `null`
values ran after a failure.

## Determination

The owner of the repository accepted these rules.

1. **`DataValue` is the one held value.** It is in `mcrs_minecraft_data_value`, in the Wire layer.
   It holds a JSON tree or an `NbtTag`, and the variant is the format. The trees are private.
2. **The first type with a rule holds the value. The types below it borrow the value.** Only that
   capture calls `is_human_readable`, and the value then knows its format. A type inside a held
   value reads through `DataValueRef` and makes no copy.
3. **One place states the rule for `null` (REG-FLD-011).** A struct drops a field with the value
   `null`. A map, a list, a scalar and the root refuse `null`.
4. **The JSON tree keeps `i64`, `u64` and `f64` apart.** A whole number reads as an integer
   (REG-FLD-007). A repeated key keeps the position of its first occurrence and takes its last
   value, at each depth (REG-ENTRY-008). The NBT reader uses the same function for this.
5. **The rules for NBT numbers come only from `NumberTag`.** `TagDeserializer` and the held value
   both read a number through it. One table test compares a held tag with the direct read of the
   same bytes.
6. **The attribute macro `data_value` reads the attributes of serde.** It supports `tag`,
   `untagged` and `flatten`. `#[data_value(registry = R)]` selects a variant by an entry of a
   registry. `#[data_value(refuse_null)]` makes a struct refuse a field with the value `null`, where
   the game does.
7. **A flattened struct takes the fields that it declares. A flattened enum takes the rest.** A
   struct with `deny_unknown_fields` and a flattened enum does not compile. An enum before another
   flattened field also does not compile, because it takes the entries of that field. In these
   two places, a flattened field must be a struct with `data_value`. Each flattened field inside
   that struct must obey the same rule. The attribute refuses `default` on a struct.
8. **A decoder can choose by hand where the choice has a rule.** It implements `ReadHeld`. `Held`
   gives the kind of the value and reads the value as many times as the choice needs.
   `DataValueRef` gives `kind`, `get`, `entries` and `items` where the code needs the tree.
9. **A recursive type recurses on `DataValueRef`.** A text reads its children, its arguments and its
   hover event in this way. A hostile depth then costs no copy at each level.
10. **A data pack file is held one time and decoded one time.** `pack.mcmeta` looks at the null
    sections before the decode, because there a null section is malformed.
11. **The read of an enum compiles one time, in the crate of the enum.** The attribute writes
    `ReadHeld::read_root`, which does not depend on the deserializer. A generic enum compiles one
    time for each set of its types. A struct streams, so its read depends on the deserializer.
12. **A held value reads an NBT number through `NumberTag`.** `TagDeserializer` there compiles each
    nested type again. Without rules 11 and 12, `mcrs_minecraft_worldgen_builtin` compiled 69,678
    items in place of 8,771, and `rustc` used 1.3 GB in place of 0.5 GB.
13. **The lint `mcrs::serde_buffer` refuses the private buffer of serde.** It finds each type whose
    `Deserialize` names that buffer. It has no list of exceptions. It does not check tests and the
    crates in `tools/`, because they read only their own files.
14. **A file of a resource pack is held at its root.** `ObjectOnly` holds the file, so
    RPL-DEF-003 of `docs/spec/resource-pack-layers.md` applies to each value in it. Rules 3 and 4
    are the same for a data pack.

`DataValue::read` gives a value of a type. `DataValue::into_deserializer` returns
`impl Deserializer`, so its type is not public.

## Rejected options

- **One own node tree for the two formats.** The tree must copy each rule for NBT numbers and
  arrays. `NbtTag` and `NumberTag` already state them.
- **A public tree.** Each user then matches on the format, and the rules leave their one place.
- **A format answer inside the value.** A reserved key or a marker can be data of a player.
- **An override of the private content method of serde.** Library code must not depend on a method
  that serde can change in a patch release.
- **Two reads of one value in place of `flatten`.** Each part ignores the fields of the other part,
  so no part can refuse an unknown field. The value is also copied for each read.
- **A lint with a list of exceptions.** The list grows, and each entry hides one lost format.
- **The name `dispatch`.** It names one use of the crate. Most users hold a value and do not select
  a variant by a registry.

## What is not known

One difference from REG-ENTRY-003 is known. The capture reads each value of the file, also the value
of a field that the schema does not name. A number out of the range of `f64`, such as `1e400`, fails
the file there. A string with an invalid surrogate escape, such as `"\ud800"`, also fails the file.
The JSON parser reports these errors before the value reaches the capture.

## Measurements

The first version of this design held a value again at each nested type with a rule. The cost was the
depth times the size of the value. The load of the registries then used 19% more instructions than
before the change. Rule 2 removes these copies.

This is the load of the registries of the shipped data pack, with the files in memory. The numbers
are instructions for each load, from the difference between a run of 25 loads and a run of 5 loads.

| Version | Instructions |
|---|---|
| Before | 0.489 G |
| A copy at each nested type | 0.582 G |
| One hold and borrowed reads | 0.474 G |

The files on disk take 80% to 88% of the time of a real load. This change does not touch that part.

These are the medians of a release build for a text with nested hover events in NBT, with a string
of 1 KB at the bottom. The first version of the design gave them.

| Depth of the text | Before | After |
|---|---|---|
| 50 | 413 to 453 us | 40 to 42 us |
| 100 | 1657 to 1740 us | 83 to 84 us |
| 200 | 6650 to 6660 us | 166 us |

## What reopens this decision

- A measurement that shows the hold as a significant part of the start of the server, or of the
  decode of a packet.
- A third data format that is neither JSON nor NBT.

This RFD belongs to issue #1112.
