# RFD 61: One pass-through cursor for the translation rules

- Authors: andreypfau
- State: published
- Labels: protocol, translation, refactor
- Superseded in part by: RFD 65 (the rule that a hop crate depends only on a newer hop crate)

This RFD gives one type, `Cursor`, in `mcrs_minecraft_protocol_translation_core`. A hop rule of
RFD 59 reads, copies, rewrites and drops the fields of a packet body through it. Read it before you
write or change a rule of a hop crate.

The maintainer decided on 2026-12-17 to adopt the cursor before the hop crates below 776 got code,
with no lint exception. The interface below is the agent's proposal, with the changes of Amendment
1, as built. RFD 62 replaces the positional part of this interface, and that part is built. The
code has no `Cursor` now. The field editor `Editor` of RFD 62 does the work of the cursor. This RFD
keeps the problem, the allocation rule, the error model and the record format. Read RFD 62 for the
code.

## Problem

A hop rule copies most fields of a body unchanged and changes a few. Before this work, two models
did that work, and each model existed in two copies.

- **Eager copy.** A rule took the input and the output buffer, and called one helper for each
  field. Each helper read the field and wrote it again. The hop crates 776 and 777 each held the
  same nine helpers.
- **Lazy splice.** A splice type kept a pending span of the source. It copied the span only when a
  rule changed a byte. The item stack walker drove it.

The hop crates also held two copies of a `rewrite` helper, and seven copies of the arithmetic for
"the bytes read since a position". A third hop crate would add a third copy of each.

## The cursor

`Cursor<'a, 'o>` borrows the input body and the output buffer of the chain. It has two position
types: `At`, a position in the input, and `Mark`, a position in the output.

The model is lazy. The bytes that a rule read and kept stay pending. A write first appends the
pending bytes to the output, then writes its own bytes. So a read is also a copy, and no copy
method exists.

The methods fall into these groups:

- **Reads.** `var_int`, `length` (a var-int that must not be negative), `array`, `bytes`, `string`,
  `nbt` and `nbt_strings`.
- **Input positions.** `at` gives the read position. `cut` drops the bytes read since a position.
  `seek` moves the read position to a suffix of the input. `rest` gives the unread input.
- **Writes.** `put` writes raw bytes. `put_encoded` writes a value with `Encode` of the wire crate.
  A rule never receives the raw output buffer.
- **Remaps.** `map_var_int` and `holder_set` read an id and write the id of the target schema.
  `trim_pattern_holder` reads a trim pattern holder and keeps it unchanged. `put_sound_holder` reads
  nothing: it writes the sound holder of an id that the rule gives.
- **Output positions.** `mark` takes an output position. `insert` moves bytes written after one
  mark to another mark. `set_var_int` replaces a var-int at a mark, in its new width. `discard`
  drops the output back to a mark. `remove_marker` and `written_since` serve the item stack splice.
  `written_since` gives the bytes written since a mark.
- **A second source.** `source` gives a cursor over another input that writes to the same output.
- **The item stack walk.** `stash` keeps an error of the walk, and `settle` returns it after the
  walk.

The free functions `read_var_int`, `read_array`, `take`, `read_i32` and `entry` read without an
output. `entry` maps one entry of a name table in the item stack walk.

`Records::rewrite` runs a rule over one packet body with a cursor. `Records::packet` gives its
closure a cursor over an empty input.

## Allocation

The cursor owns no buffer. It writes into the output buffer of the chain. A scratch buffer that is
not packet output is a plain byte vector, and a rule writes it with `Encode`.

`a_warm_chain_translates_without_allocating` in the top crate counts allocations after a warm-up,
and must count zero.

## Errors

The cursor returns `TranslateError` and decides no policy.

- A short body, a bad var-int or a bad NBT span gives `Malformed`.
- A source id without a target id gives `MissingMapping`.
- A position outside the input or the output gives `Internal`. A correct rule cannot cause it. The
  one exception is `written_since`: it gives an empty slice for a mark outside the output.

An error stops the packet. `Records` truncates the output to the start of the record. The chain
maps the error by direction, as RFD 59 says. The cursor does not know the direction.

No access panics: each slice access uses `get` or `split_at_checked`, and a bad offset is
`Internal`.

## What is built

This section describes the build of this RFD before RFD 62. The code of RFD 62 replaces it.

- `mcrs_minecraft_protocol_translation_core` held the cursor and its tests in `tests/it/cursor.rs`.
  The field editor and its tests in `tests/it/editor.rs` replace them.
- The rules of the hop crates 777, 776 and 775 used the cursor and `Records::rewrite`. The change
  deleted the eager helpers, the two `rewrite` helpers and the splice type of the core. Each rule
  now uses `Records::edit`.
- In each hop crate, a type `Splice` implements the sink of the item stack walker (`WireSink` of
  `mcrs_minecraft_item_shape`). The hop crate 776 also has `StackSplice`. These adapters now record
  edits on the field editor.

## Options not chosen

- **A copy module in one hop crate that the others use.** A hop crate depends on a newer hop crate
  only to use its rules, so 777 cannot use 776.
- **An eager cursor.** The item stack walker still needs the lazy splice, so two models would stay.
- **A typed value for each packet.** It costs a value type for each packet and each schema, and a
  full copy of the fields that no rule changes.
- **A trait for fields.** It has one implementation, so RFD 51 gives it no reason.
- **The old code with a lint exception.** The maintainer refused it on 2026-12-17.

## What would reopen this

- A rule that must continue a body after an error.
- The field editor of RFD 62 fails one of its gates. Then this interface stays.

## Objections

- The cursor is lazy, so a rule must know when the cursor copies the bytes that it read. A mark
  also moves when an insert happens before it. RFD 62 answers this with edits in input
  coordinates. It stands until RFD 62 is built.
- `written_since` gives an empty slice for a bad mark and no error. A rule that reads that slice
  cannot tell a bad mark from an empty write. It stands, because RFD 62 removes the method.
- The adapters of the item stack walker are a second layer of spans in each hop crate. It stands
  until RFD 62 removes them.

## Amendment 1

The agent changed the interface before the build. The maintainer merged the result.

1. `put_encoded` replaces the separate writes of a var-int and of an encoded value.
2. `Records::packet` gives its closure a cursor over an empty input.
3. The var-int writer is private to the cursor module.
4. The method that gave the bytes since a position goes away. No rule needs it.
5. `entry` is a free function, not a method.
6. `read_array` is public beside `read_var_int`, `take` and `read_i32`.
7. The cursor keeps `length`, `discard`, `remove_marker` and `written_since`.
8. A scratch buffer that is not packet output is a plain byte vector.

## References

- RFD 2: Mission, principles and values.
- RFD 51: Crate boundaries by capability.
- RFD 59: Versions and protocol compatibility.
- RFD 62: Field edits for the translation rules.

## Status

2026-12-20: RFD 65 supersedes the rule of section "Options not chosen" that a hop crate depends
only on a newer hop crate. No hop crate depends on another hop crate. The walks that two or more
hops share live in `mcrs_minecraft_protocol_translation_stack` and
`mcrs_minecraft_protocol_translation_rules`. Hop 777 then uses the same walks as the other hops.
