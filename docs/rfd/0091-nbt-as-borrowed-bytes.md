# RFD 91: NBT as borrowed bytes

- Authors: andreypfau
- State: published
- Labels: nbt, wire, api, performance, crates
- Amends: RFD 39, section "`nbt`: two crates" (the items that the cut made public, and the read
  flag). RFD 51, section "A feature or a crate", for the reason of the pair `nbt` and `nbt_serde`.
- Depends on: RFD 92, steps 1 to 7. Section "The contact with the wire crate" gives the reason.
- Specification: `docs/spec/nbt.md`. This RFD names its rules by their ids and does not repeat them.

This RFD designs a complete rewrite of `mcrs_minecraft_nbt` and `mcrs_minecraft_nbt_serde`. A read
checks the bytes one time and then lends them. An owned tree stays for code that edits. Read this RFD
before you change one of the two crates, or before you add a caller of them.

The owner gave these requirements:

- No code of these crates derives from a third-party project. The rewrite is original in structure.
- A read borrows its input and does not allocate.
- The two crates go to crates.io in 0.6.0, so their public API is a commitment.

The owner accepted this design on 2026-12-31, with these decisions:

- Steps 1 to 12 of section "Migration" come before 0.6.0. The names `Tag`, `Compound` and `Budget` are
  accepted.
- Steps 1 to 7 of RFD 92 merge before step 3. A loss of more than 5 percent in a benchmark stops a step.
- Equality and the hash of a compound do not depend on the order of its keys.
- The last value of a repeated key wins, also in a serde struct.
- A string follows the rules of the game for modified UTF-8 (NBT-STR-001 to NBT-STR-006).
- The budget of a packet stays. The quota of NBT-LIM-001 for one component comes in addition to it.
- An array adds no level to the depth, in each reader.
- `nbt_path` gets `remove` and a second parse for the path of a text.
- Section "The files" gives the layout of the two crates.

The author proposed each other choice, and the owner accepted it as a part of the design. A second agent
then raised 17 objections, accepted the answers in a second pass and raised nine points more. Section
"Objections" gives all answers. The owner did not review them yet.

The owner then required a design that is better than the public Rust libraries for NBT. A measurement
against 15 of them changed four parts of the design:

- The first pass can write an index into a buffer of the caller. Navigation needs this index.
- The tree has its own string type, which holds a short string in place.
- A write of a borrowed value is one copy. A write through serde allocates nothing.
- Section "The targets" gives a limit for each operation, and one rule for a step that misses it.

The aim is to be at least as fast as the fastest other library in each row. The prototype did not reach it in each
row. Section "The targets" names these rows and the reasons. A review of this amendment gave ten findings, and
section "Objections" has the answers. The owner did not review the amendment yet.

The owner then permitted one `unsafe` place in the two crates: the conversion of ASCII bytes to `str`. Section
"Strings" gives the rule.

The design must also keep each good property of the present code. Section "The conditions of each step" gives
these properties as conditions that a step can measure.

Nothing of this RFD is in the repository. A prototype outside it compiled the parts whose signatures were
in doubt. Section "Evidence" says what it showed.

## Terms

- **Encoded tag**: the kind and the payload of one NBT tag that passed the check of section "The borrowed
  view". The kind byte can be in another place than the payload.
- **Network tag**: an encoded tag whose kind byte is directly before its payload.
- **Index**: a list of the end of each container of an encoded tag, in a buffer of the caller.
- **Container**: a Compound, or a List whose elements have no fixed size.
- **View**: a value that reads an encoded tag in place with its index. Its type is `TagView`.
- **Tree**: the owned form, where each tag is a Rust value.
- **Network form**: the kind byte and the payload, with no name.
- **File form**: the kind byte of a Compound, a name, and the payload.
- **Wrapper**: a Compound with one entry whose name is empty (NBT-LIST-004, NBT-LIST-005).
- **Wrapper-shaped compound**: a Compound that a user wrote, with one or more entries that all have the empty
  key. After the merge of repeated keys it has one entry, so a reader sees a wrapper.
- **Budget**, **charge** and **decode unit**: as `docs/spec/nbt-quota.md` defines them.
- **Component quota**: the limit 2097152 of NBT-LIM-001 for one network NBT of a component.
- **Component charge**: the charge that the table of STK-SHP-076 gives. It is not the charge of the budget.
- **Unit**: one UTF-16 code unit.
- **Lone surrogate**: a unit of a surrogate pair without the other unit.

## Problem

- **Origin.** The first version of the crate was a near-copy of the crate `pumpkin-nbt` with the MIT
  license. The owner states this, and also that a part of it is still there. The owner wants none of it.
- **Owned reads.** `NbtTag::decode` makes a tree. It allocates for each string, each name and each
  array that is not empty, and for each list and compound that is not empty. A caller that reads one
  key pays for all of them.
- **No borrowed read.** The serde reader takes `impl Read + Seek`. It copies each string into a scratch
  buffer, so a type with a borrowed string cannot read from it.
- **Ambient state.** Two `thread_local!` cells change the result of a read. One holds the budget. The
  other tells `NbtTag` that a binary reader runs. A signature shows neither.
- **Three writers.** A tree writer, a serde writer to a tree and a serde writer to bytes each hold the
  rules of lists and wrappers.
- **An open surface.** `child_tags` is public, so a caller can store one key two times. The low-level
  reader, its charges and its rewind are public only because `nbt_serde` needs them.

An external proxy, `CertainLach/BungeeOxide`, is said to have criticised the crate. The text of that
criticism is not known, and this RFD does not guess it.

## What is known

The author read the code at commit `2a347c805c`. No test, build or benchmark of the repository was run.
`cargo metadata --no-deps` and a search of the sources gave the counts.

- 80 manifests name `nbt` and 51 name `nbt_serde`. In total, 85 packages name one of them.
- Of the crates under `crates/`, 61 have a normal dependency on `nbt` and 29 on `nbt_serde`.
- Four production crates hold `nbt` and not `nbt_serde` in their normal tree: `nbt_serde` itself,
  `snbt`, `nbt_path` and `creative_report`.

### The callers

A crate can be in more than one group. The two crates themselves are not in the counts. The search
finds names, so a call through a second name can be absent from a count.

| Group | Production crates | What they need |
|---|---|---|
| Skip, split or scan of network bytes | 9: `item_shape`, `item_shape_codec`, `text`, `protocol_layout`, the hops 769, 770, 772 and 775, `protocol_translation_rules` | the exact bytes of one tag, below a level, with no allocation |
| Budget of a decode unit | 8 | one budget for each packet and for each stack |
| Read of network bytes into a tree | 16 | mostly a tree that a rule edits, or a value that is read one time and dropped |
| Tree in code, state or files | 59, with about 1900 uses | block entities, saved items, player files, loot, commands |
| Edit of a tree in place | 37 | insert, replace, remove, merge |
| serde from bytes | 5: `anvil`, `save`, `item_shape_codec`, `worldgen_feature`, `worldgen_template_place` | a typed value from a file or a packet |
| serde from a tree | 15 | a typed value from a part of a tree |
| serde to bytes | 5: `anvil`, `save`, `text`, `item_shape_codec`, `worldgen_builtin` | a file or a network form in a buffer |
| serde to a tree | 12 | a typed value that becomes a part of a tree |
| gzip files | 3: `save`, `worldgen_feature`, `worldgen_builtin` | a whole file in memory |

Twenty more crates name the tree only in tests.

The item components already store free NBT as bytes (`item_shape`). That crate also has its own compare
of two encoded tags. The hops already scan the bytes first, and make a tree only when a rule must change
the value. The borrowed form is thus the shape that the hot callers already chose.

### What a proxy needs

The README, the manifests and the issues of BungeeOxide are the source. Its NBT code was not opened.

- It connects clients and servers from 1.0.0 to 26.4.1. It must thus read the network form and the file
  form, because old protocols send a name at the root. This is an inference from the version range.
- Its own NBT crate states "borrowing views" in its description. It does not depend on `serde`.
- Its issue 12 shows a copy of a list at each level of nesting: a small packet cost 160 ms.
- Its issue 3 shows a stack overflow of a parser with no depth limit. Its issue 9 asks for a limit on
  each inflate.

### The guarantees that must survive

| Guarantee | Source | Test today |
|---|---|---|
| A Compound or a List above level 512 is refused | NBT-DEP-001, NBT-DEP-002, `fixtures/nbt-depth.json` | `nbt_depth`, `split_wire_below` |
| The charge, and its time before the data | NBQ-CHG-001, NBQ-CHG-002 | `budget` |
| A declared length costs no memory before the data exists | NBQ-REF-001 | `declared_lengths` |
| Modified UTF-8 in strings | NBT-STR-001 to NBT-STR-006 | `encodings` in part |
| `-0.0` reads and writes as `+0.0`; other bits stay | NBT-NUM-001 | `negative_zero`, `positive_zero` |
| A NaN is equal to each NaN of its kind | NBT-EQ-001 | `equality` |
| A list with mixed kinds uses wrappers, and a reader removes them | NBT-LIST-004, NBT-LIST-005 | `tag_roundtrip`, `wire_bytes` |
| A repeated key keeps its first place and its last value | NBT-CMP-002, NBT-CMP-004 | `compound_keys` |
| A partial match | NBT-EQ-002 | `snbt` tests |
| A compound keeps the order of its keys in the tree and in the bytes | NBT-CMP-004 | `compound_keys` |
| A list of End with a length above 0 is an error | NBT-LIST-002 | `declared_lengths` |
| Each number kind reads from each other number kind in serde | NBT-NUM-003 | `tag_roundtrip` |
| A hop copies a string that it does not decode | NBT-SKIP-004 | the captures of the hops |

The two crates have 62 tests. The fixture `docs/spec/fixtures/nbt-binary.json` has the results of the game
for the rules of `nbt.md`.

### The behaviour that changes

| Subject | Today | After the rewrite | Step |
|---|---|---|---|
| `==` and `Hash` of a compound | they depend on the order of the keys | they do not (NBT-EQ-001) | 8 |
| A repeated key in a serde struct from bytes | an error | the last value (NBT-CMP-003) | 4 |
| A sequence of 4 bytes in a string | it is read | `MalformedString` (NBT-STR-003) | 3 to 5 |
| A long form of a character other than `C0 80` | an error | it is read (NBT-STR-002) | 3 to 5 |
| A lone surrogate in a string | an error | U+FFFD in decoded text (NBT-STR-004) | 3 to 5 |
| An empty List with an unknown element kind | an error | an empty List (NBT-LIST-002) | 3 to 5 |
| The name of the root of a file | it is decoded | it is ignored (NBT-ROOT-003) | 4 |
| An array in the serde reader over bytes | one level | no level (NBT-DEP-001) | 4 |
| A number out of range in a serde read | an error | it converts (NBT-NUM-003) | 4 |
| An unsigned number in a serde read | some reads fail | the same bits (NBT-NUM-006) | 4 |
| An array in the place of a list, or a list in the place of an array | some reads fail | it is read (NBT-NUM-007) | 4 |
| An absent root in a network write | an error | the byte `00` (NBT-NUM-008) | 6 |
| A network NBT of a component above 2097152 | no code refuses it | refused in a read and in a write | 10 |
| The path of an `nbt` text | not checked | checked (TXT-SAV-017) | 11 |
| Two components with the same keys in another order | not equal | equal (NBT-EQ-001) | 12 |
| Two components with a repeated key | the first value counts | the last value counts (NBT-CMP-002) | 12 |

A number that converts can hide an error of a user: the Int 300 gives 44 in an 8-bit field. NBT-NUM-003
gives the check of a range to the user. Step 4 thus looks at each user that expects the error today, for
example the count of a stack. Such a user reads a wider integer and checks its range.

NBT-NUM-010 is the list for this. It gives the result of each group of narrow fields: wrapped, clamped or
refused. The reader converts, for the bytes and for a tree. The type of the field makes each check. Step 4
applies the list in this order: first the types of the fields that refuse a number, then the conversion in
the reader of a tree.

## Design

The model has three parts: an encoded tag with its views, a tree, and one writer. The crates have no `dyn`, no
shared ownership and no ambient state. They have one `unsafe` block, in the function `ascii_str`.

### The borrowed view

A read checks one tag and takes it from the input. An encoded tag comes only from such a check or from a
part of a checked tag. One pass checks these facts:

- each kind byte is known, and the root is not End;
- each length is not negative, and its data is inside the input;
- a List with the length 0 is empty for each value of its kind byte (NBT-LIST-002);
- a List of End has the length 0;
- no level is above 512, counted from the level that the caller gives;
- the charge does not exceed the budget that the caller gives;
- no container has 2^31 bytes or more, because an index entry has 31 bits for the length.

After the pass, each other method trusts the bytes. An access to a view returns no error of structure.
The code still uses checked slices, because the lints deny a panic. A branch that the check makes
impossible ends the iteration.

The check is the skip of NBT-SKIP-001. It counts the levels of a skipped value and of a kept value in one
place. Thus the two give the same result. It does not examine a string, as NBT-SKIP-003 says.

`EncodedTag` holds the kind and the exact payload. It does not hold the name. Thus one type serves the
network form, the file form and a payload that has its kind in another place.

**The network tag.** Some callers need the kind byte and the payload as one slice. `RawText` and the split
of the component shapes are examples. `NetworkTag` holds that slice. `NetworkTag::read` does the same
check. `as_bytes` gives the slice, and `tag` gives the encoded tag. `Decode` and `Encode` of the wire crate
are on `NetworkTag`, because a packet holds the network form.

`RawText` keeps its `Cow<'a, [u8]>`. Three functions make one, and none of them takes unchecked bytes:

- `Decode` and `TryFrom<NetworkTag<'a>>` borrow a checked tag. They refuse a kind that is not a text.
- `RawText::from_text` takes a `&Text`, runs the writer itself and owns the result.

`to_text` reads the bytes again with a check, as today. A type that owns checked bytes would save that check.
An encoded `Compound` of section "The tree" is such a type.

**`==` on bytes.** `==` of `EncodedTag` and `NetworkTag` compares the bytes, because a packet compares whole
values. Thus two equal values (NBT-EQ-001) with another order of keys or another text form are not equal.
`same_value` compares the values. The borrowed views have no `==`.

**The index.** Without an index, an iterator must pass a value to find its end. A walk then passes a deep
value one time for each level above it. `Index` removes this cost. The caller owns it and uses it again for
the next tag. It is a `Vec` with one entry of 8 bytes for each container, in the order of the bytes:

| Part of the entry | Size | Use |
|---|---|---|
| the length of the payload | 31 bits | the end of the container in the bytes |
| no key repeats | 1 bit | section "Repeated keys" below |
| the number of entries for the containers inside | 32 bits | the next container in the index |

The first pass writes the entries, so there is no second pass. A value that is not a container gets no entry,
because its first bytes give its length. An empty List also gets none, for each value of its kind byte. One
function of `payload`, `extent`, makes this decision from the kind and the first 5 bytes. The pass and the
views both call it. Two copies of the rule that differ would shift the index for each container that follows.

**The memory of the index.** A container has at least one byte in its parent, and its entry has 8 bytes. Thus an
index has at most 8 times the bytes of the input. A packet of 8 MB could give 64 MB, so a budget must come first.
Each function that fills an index takes a `&mut Budget`. It compares the tags with the budget before it adds an
entry. A List adds the number of its elements to the tags before the first element, and not after the last. The
default budget thus limits the index to 262144 entries, which is 2 MB.

The bytes of a client get this budget in each place, the hops included. `Budget::unlimited()` is for a file, for
bytes that the server made, and for bytes that a read with a budget already accepted.

**The release.** Each pass that fills an index first releases a capacity above 64 KB. Thus one large tag does not
keep its memory after the next tag. An index of a full chunk needs less, so a steady state allocates nothing. An
index belongs to a worker, a system or a call, and never to a connection. The memory at rest thus grows with the
number of workers and not with the number of players. `Index` has no lock and no shared owner.

**Navigation needs an index.** `EncodedTag` and `NetworkTag` have only the operations that go forward one time:
the copy, the charge, the levels, the visit of the strings and the conversion to a tree. They have no `get`
and no iterator. `TagView<'i, 'a>` has these. `'i` is the index and `'a` is the input. A text with the
lifetime `'a` can thus live longer than the index.

`TagView::read` checks the input and fills the index in one pass. It returns the `NetworkTag` and the view. A
hop needs both: the view to find a field, and the bytes to copy the value when the field is absent. A second
pass would cost 1.9 µs on a large chunk, and the pair adds no function. `TagView::read_file` does this for the
file form. `TagView::of` makes the view of a tag that was read before, for example by `Decode`. It is one more
pass, so a caller that has the input uses `read`.

**A child is a view.** `CompoundView::entries` gives an `Entry` with the raw key and the value as a `TagView`.
`CompoundView::get` and the iterator of a list also give a `TagView`. `TagView::encoded` gives the encoded tag,
so a caller can copy a child or keep it without the index. The end of each child is one step.

**A walk does not allocate.** A skip of an array or of a list of numbers is one step. A recursion is at
most 512 levels deep.

**The cost of a walk.** A walk over all levels of one view is linear in the number of tags. The conversion to a
tree has a position that only moves forward, so it is linear without an index. The type does not make each
use linear. These three uses can still cost the depth times the size:

- A caller takes `encoded` of a child at each level and gives it to an operation that reads it all. Examples are
  `levels`, `charge`, `TagView::of` and a copy.
- serde copies a value into its own buffer for an `untagged` or `flatten` type. Section "serde" has the bound.
- The streaming writer moves a wrapper-shaped compound inside another one. Section "The writer" has the bound.

The design without an index has the bound "512 levels times the tags". The budget of 262144 tags permits
134 million steps for one packet. The prototype measured this attack with 262000 tags below 510 levels:

| Tags at the lowest level | No index | Index |
|---|---|---|
| empty strings | 53 ms | 0.7 to 1.9 ms |
| compounds with one key | 527 ms | 0.7 to 1.9 ms |
| 1.3 million compounds with one key in 7.8 MB, no budget | 2600 ms | 9.4 ms |

**Repeated keys.** `entries` gives each entry in the order of the bytes, repeats included. `get` gives the
last value for the key, as the tree does. Section "serde" gives the rule for a struct.

The pass has a const parameter that selects the bit "no key repeats". A view read builds the index without it,
and the pass then does no work for a key. A serde read builds the index with it, because a struct read needs it.
Step 4 adds the parameter together with that read, which is its only user. Until then the bit does not exist.

A clear bit means "unknown". It does not mean that a key repeats. Thus each reader is correct with each index.
`get` reads each entry of a compound when the bit is clear, and stops at the first hit when the bit is set. The
serde reader does its exact pass over the keys when the bit is clear.

The pass with the bit gives each key one of 128 places. The place comes from the length of the key and its last 4
bytes, with one multiplication. It sets the bit when no two keys have the same place and no key has a byte of
`80` or more. The second condition is necessary, because `61` and `C1 A1` are different bytes for one text.

**Arrays.** An array adds no level. A Byte array is `&[u8]`. An Int array and a Long array are
`BigEndian<'a, 4>` and `BigEndian<'a, 8>`. The type wraps `&'a [[u8; N]]`, which has an alignment of 1. The
function `as_chunks` of the standard library makes this slice in safe code. The type has `len`, `get`,
`iter` and the raw slice. An element becomes a number when the caller reads it.

**Lists.** `ListView` has the length and an iterator. The iterator removes each wrapper. The entry of a
wrapper can come two times with the empty key. NBT-LIST-005 then takes the last value, and so does the
iterator.

**Numbers.** A view gives `+0.0` for `-0.0`. The raw bytes keep their sign. `write_canonical` copies a tag
and changes each `-0.0`, for a caller that compares bytes. `Number` holds one numeric tag and has the two
conversions of `nbt.md`. `to_i32` is the value conversion (NBT-NUM-003). `floor_to_i32` is the key
conversion (NBT-NUM-004). `Number` replaces `NumberTag` of `nbt_serde` and `Number` of `nbt_path`.

**The compare.** The function `same_value` follows NBT-EQ-001 on two encoded tags. Equal bytes are equal
tags. Other bytes need a compare of the values, which has two stages:

1. Two positions move forward through both values and compare them entry by entry. The keys must be equal at
   each position. This stage uses no index and no memory. When it ends with no difference, the tags are equal.
2. At the first difference, the function fills an index for each side and compares the values from the root. A
   difference is not yet an answer, because the order of the keys can differ and a later entry can replace it.

The second stage compares in this way:

- For two compounds, it pushes the entries of both sides into one buffer and sorts them by key and place.
- It keeps the last entry of each key, compares each pair of values one time and gives the space back.
- A list compares by index, without wrappers.
- A malformed string is equal only to the same bytes.

The work is `n log n` compares of keys. The order of the keys is total:

1. Two keys that have a text form compare by that text, as `str` does. Thus `61` and `C1 A1` are one key.
2. A key with a text form is before a malformed key.
3. Two malformed keys compare by their raw bytes.

The two indexes and the buffer are one value `Compare`, and the caller owns it. The insert into an inventory
compares stacks in the tick, so it keeps one `Compare` and allocates nothing in a steady state.
`ItemStack::same_components` gets this parameter. `==` of `ItemStack` makes an empty `Compare`, which allocates
only in the second stage. Code of the tick calls `same_components`.
`Compare` releases a large capacity as an index does.

Two users of it are in the crate `item_stack`. `ItemStack` compares its patch entries in one function. That
function uses the compare of the shapes for a known component. It also calls `same_value` for the bytes of
`PatchEntry::Unknown`, so `item_stack` gets a direct dependency on `nbt`.

`ItemTemplate`, `Patch` and `PatchEntry` keep their derived `==`, which compares bytes.
They derive `Hash` over the same bytes, and equal values must have equal hashes.

**Files.** `read_file` takes the file form. It gives the name as raw bytes and does not examine them. The
caller ignores the bytes after the tag (NBT-ROOT-004). `read_file_optional` accepts the one byte `00` as an
absent tag. NBT-ROOT-003 refuses that byte in a file. Old protocols with a named root need it in a packet.

### Strings

`StrRef` holds the raw bytes of a string. The check of the tag does not look at them. The module `string`
has our own decoder for NBT-STR-001 to NBT-STR-004:

| Bytes | Result in `to_str` and `to_tag` |
|---|---|
| valid UTF-8 with no byte of `F0` or more, a raw `00` included | the same text, borrowed in `to_str` |
| a long form, for example `C0 80` or `C1 A1` | the character of the form |
| two surrogates of 3 bytes each that make a pair | one character |
| a lone surrogate of 3 bytes | U+FFFD |
| a first byte `80` to `BF` or `F0` to `FF`, a bad continuation byte, or an early end | `MalformedString` |

A borrow needs two facts: the bytes are valid UTF-8, and no byte is `F0` or more. The second test is
necessary because Rust accepts a sequence of 4 bytes. A string that needs a decode becomes one `String`.
A compare with a `&str` allocates nothing. Equal valid bytes are equal, and two different ASCII strings are not
equal. Only the other cases decode in place. A malformed string is equal to no text.

Most text outside ASCII is valid UTF-8, so the conversion reads it one time. It asks the standard library for the
first valid run of the bytes. When the run is the full string, the string borrows the run. If not, the conversion
copies the run, decodes the character that follows it, and asks for the next run. It checks no byte two times. A
string of more than 64 bytes gets the check of the full slice first, which skips ASCII faster.

A check of UTF-8 costs 2 to 7 ns for a short string, and a test for ASCII costs 1 to 2 ns. Thus no view converts
a string that the caller does not ask for, and the conversion tests for ASCII first.

**The one `unsafe` place.** The standard library has no stable safe way from tested ASCII bytes to a `&str`. The
second check costs about 4 ns for each string, and most strings are short ASCII. The estimate for the walk of
`compounds` is 1.8 to 1.9 times `na_nbt` in place of 2.8 to 2.9. For this reason the owner permits one `unsafe`
block. It is in this function of the module `string`:

```rust
pub(crate) fn ascii_str(bytes: &[u8]) -> Option<&str>;
```

These rules apply to it:

- The function tests the same slice with the function `ascii` of the same file and gives `None` for other bytes.
  It is a safe function, and no caller has a condition to keep.
- `ascii` tests a slice of at most 32 bytes with two loads that can overlap, and calls `is_ascii` for more bytes.
  `is_ascii` alone costs a loop with one step for each byte of a short string. A test puts a byte of `80` at each
  position of each length up to 40.
- The block contains only the call of `from_utf8_unchecked`. Its comment is
  `// SAFETY: ascii returned true for this slice, and each ASCII byte is valid UTF-8.`
- Each conversion of bytes to text in the two crates calls `ascii_str` first. `StrRef::to_str`, the tree and
  `TagString::as_str` do this. The serde reader gets its text from `to_str`.
- For `None`, the caller uses a check of the standard library or the decoder of this section. No stored flag and no earlier test
  replaces the test in the function.
- A second `unsafe` block needs a new decision of the owner. The review of each step searches for `unsafe`.

The function does not change a result. ASCII bytes have no byte of `F0` or more, so they always borrow.

The encoder writes the shortest form, NUL as `C0 80` and a character above U+FFFF as a surrogate pair. A
forward copies the raw bytes, so it keeps each long form and each lone surrogate (NBT-SKIP-004). A tree
cannot hold a lone surrogate. Thus a hop that edits a tree writes U+FFFD for it (NBT-DEV-002). A hop that
must keep the value copies the entry with `CompoundWriter::copy`.

Two keys with different lone surrogates become the same text. The last value then wins, in `get` and in
the tree. The reasons for a check that is not in the first pass are:

- The conversion must scan the bytes to get a `&str`. A check in the first pass makes a second scan.
- A hop keeps a string that it does not read. A strict first pass changes which packets pass.
- The conversion is one place, and its type shows the change from unknown bytes to text.

A server must not store a malformed string of one client and send it to another client. Section "The
component quota" gives the check that prevents this.

### The budget

`Budget` holds the bytes and the tags that are left. A read takes `&mut Budget` and subtracts. Two reads
of one decode unit use the same value. `Budget::unlimited()` is for a file and for bytes that a check
already accepted. It is a function, because a `&mut` of a constant changes only a copy. The two functions
that set a scope go away. No code uses a budget that its caller did not give.

The pass does not count for `Budget::unlimited()`, because that budget cannot fail. The value stays unlimited after
the read. A caller that needs the charge gives a budget with a limit.

For each other budget, the pass adds the charges and compares the two sums one time at its end. Only the indexed pass also compares the
tags before each entry, because the entry uses memory. The bytes stay for the end, because no memory depends on
them. A tag can be malformed and also above the budget. The
two passes can then report different errors, but both refuse the tag (NBQ-REF-002).

`Decode` of `mcrs_minecraft_wire` has no parameter for a budget. Its impl for `NetworkTag` and for the
stacks checks the structure and the depth, with no budget. This table gives each direction:

| Place | Memory of `Decode` | Who charges, and with which budget |
|---|---|---|
| A serverbound packet | none, because the packet borrows its bytes | the dispatcher, with a copy of the budget of the plugin |
| A second read of an accepted serverbound packet | the tree or the stack | nobody: `Budget::unlimited()` |
| A clientbound packet in the client | one copy of the bytes that passed the check | the client, with a new `Budget::default()` for each top-level stack |
| A stack in a hop | none | the hop, with a new `Budget::default()` for each top-level stack |
| An item cost or a profile in a hop | none | nobody: `Budget::unlimited()`, because the hop translates packets of our own server |
| Bytes that the server made | as the caller needs | nobody: `Budget::unlimited()` |

The client rule is entry 2 of section 7 of `nbt-quota.md`. `WireStack::read` and `scan_wire` of
`item_stack_wire` get a parameter `&mut Budget`, and the default inside that crate goes away. The client
gives the budget in four places: the local inventory, the entity reader, the entity fields of
`protocol_field` and the local server. The hops give it at each call of `scan_wire` and of the length
functions.

The walk through the shapes of the components also gets its budget from the caller. `WireCheck` is a `Copy` value
and holds no budget. The sink of the walk lends it: `WireSink::budget` returns an `Option<&mut Budget>`, and its
default is `None`. `CheckOnly` holds the `&mut Budget` of the caller and lends it. A sink with no budget reads with
`Budget::unlimited()`. The sinks of the hops use this default, because `scan_wire` already accepted the bytes. When
a sink drops a component, the walk checks the value with a `CheckOnly` that borrows the budget of that sink. A tag
above the budget gives `ShapeError::QuotaExceeded`.

Today two serverbound packets hold owned NBT. Both change, so that their decode allocates nothing.
`set_creative_mode_slot` borrows the bytes of its stack. The payload of `custom_click_action` becomes an
`Option<NetworkTag<'a>>`, in the configuration state and in the play state.

A borrowed packet cannot wait in a queue. `Outbox` of `mcrs_minecraft_inventory_predict` thus holds the slot
and the owned stack. It builds the packet when it sends it. The test support of
`mcrs_minecraft_client_local_server` also keeps the owned stack and not the packet.

The dispatcher applies the quota in this way:

1. It decodes the packet. The packet borrows its NBT.
2. It calls `Packet::charge_nbt` with a copy of the budget of the plugin.
3. An error of the charge refuses the packet, as NBQ-REF-002 says.

`charge_nbt` is a method of the trait `Packet` with an empty default. A macro generates each impl of
`Packet` from the packet table, so a type cannot override the method itself. The row of the table thus
gets an optional marker:

```rust
"custom_click_action" => ServerboundCustomClickAction<'a> [charge_nbt],
```

For a row with the marker, the macro writes the trait method, which calls the inherent method
`charge_held_nbt` of the type. The two names differ. With one name, a type without the inherent method
compiles, and the trait method calls itself with no end. With two names, that type does not compile.

`Visit::row` gets the packet, so that the dispatcher can call the trait method. The two macros of the packet
tables get the same marker.

A type that holds a `NetworkTag` and has no marker is the one mistake that the compiler does not find.
The test of the packet tables decodes a tag above the budget for each serverbound packet with NBT.

**The time of the charge.** NBQ-CHG-002 and NBQ-REF-001 ask for the charge before memory. The structure pass
reads the data first. A pass that fills an index also uses memory before the last compare. The purpose stays:
no memory comes from a declared length, and the tags limit the index. The specification author changes these
rules before step 3:

- NBQ-CHG-002: an index is the one memory of a structure pass. The pass compares the tags before each entry, and
  it can compare the bytes at the end.
- NBQ-REF-001: the memory of an index is an exception with a bound. A structure pass can find a quota error only
  at the end of the NBT.
- Entry 6 of section 7 of `nbt-quota.md`: a skip no longer repeats for each level.
- `nbt.md` gets a rule for a container of 2^31 bytes or more, which is a decode error.

The refusal of NBQ-REF-002 is the same for each of the two errors.

### The component quota

The budget sums over all the NBT of one packet. The component quota applies to one network NBT of one
component, and it starts at 0 for each. The two use different tables of charges, so no code shares a
constant between them. A refusal by one of them is sufficient.

`EncodedTag::component_charge_fits` says if the component charge is at most a quota. It walks the raw bytes,
so it counts each wrapper as a Compound tag. It decodes each unit of each string, so it also returns
`MalformedString` for a bad one.

**Repeated keys.** STK-SHP-076 charges the number 36 one time for each distinct key. NBT-SKIP-002 permits a
skip to charge it for each entry. The component codec does not use that permission. It keeps the bytes, so
it follows the charge of a keeping read exactly. No tag
has a charge above 64 for each byte of its payload. Thus an ASCII payload of at most 1/64 of the quota is
within the quota, and the method does not walk it. For each other payload, the method has three stages:

1. One walk charges each entry as a new key and counts the entries. The sum `S` is the largest possible
   charge. `R` is the largest possible number of repeats: the entries of each compound, less one. When `S`
   is within the quota, the answer is yes.
2. When `S - 36 × R` is above the quota, the answer is no.
3. Only between these limits, a second walk finds the repeats. For each compound, it pushes the keys into one
   buffer, sorts them by their text form and counts the equal neighbours.

The first two stages allocate nothing and are linear. A normal NBT never reaches stage 3. In stage 3, each
entry has a charge of at least 37 without the 36, so the buffer holds fewer than 56 700 keys. That is less
than 1 MB. The work is `n log n` compares of keys. The sums saturate.

The component codec, which is `item_shape` and `item_shape_codec`, applies the quota in three places:

1. The reader of the wire form refuses a network NBT with a charge above 2097152.
2. The writer of the wire form does the same check on the bytes that it wrote.
3. The reader of the saved form refuses the same values, in NBT and in JSON (deviation D17). It writes the
   wire form of the component into a buffer of the caller and uses the rule of the writer.

The third place is necessary. Without it, the server loads a stack from a file that it can never send. A
component with no network NBT skips the third place.

### The tree

A tree stays, because 37 production crates edit one. `Tag` is an enum of the twelve kinds. End is not a
kind of it: a place that can be empty holds `Option<Tag>`. `Tag` has 32 bytes.

The callers read a tree, look at few entries, and edit a small part. Thus a read does not make a node for each tag.
A container of a tree has one of two forms, and both forms are private:

- **Encoded.** One block holds the bytes of the container and the index of the containers inside it.
- **Owned.** A `Vec` holds one node for each entry or element.

A read makes one encoded container. A write copies its bytes. An edit makes a container owned only when the change
needs nodes, and a container inside it stays encoded. `List::get_mut` of an encoded list copies one element into a
list of edits, which stays in the order of the elements. The list of edits holds at most 32 elements. The next
`get_mut` of another element makes the list owned, so the time of many edits does not depend on their order.
`Compound::new` and the collect of entries give the owned form.

**The block.** A block is one `Box<[u8]>` with these parts:

1. A head of 20 bytes: the place of the payload and of the slots, the levels, the length of the payload and the number
   of the slots. One bit of the levels says that a text of the block is not equal to its UTF-8 bytes.
2. The slots of the containers inside it. A slot has the length of a payload and the number of slots below it. Both
   numbers are relative, so a part of the slots is valid in another block without a change. The table of a
   container is in front of the slots below it. 8 zero bytes follow the last slot.
3. The payload of the container, in the form that the writer gives.
4. Free bytes, for later edits.

The slots always start at byte 20, except in a block that a child took from its parent. Thus a lookup finds the first
slot with no load. The 8 zero bytes let a lookup read the first slot of each container, also of one with no slot.

A `CompoundRef` or a `ListRef` of an encoded container is the block and two offsets: the payload and the slots. It
does not hold the length of the container. The slot in front of its slots gives the length, and only a copy, a write or
a compare of the bytes reads it. The place of the lengths at the end of the head gives the same rule to the container
of the block.

The head lets a child take the block of its parent. The slots have no alignment, so all accesses are safe code. The type
is `Send + Sync`. It has no `Arc` and no interior mutability.

**The largest block.** The places in a block are 32-bit numbers. A read gives a fully owned tree when the head,
the slots and the payload have more than 2147483647 bytes together. An edit of a larger block makes its container
owned. The slots alone can pass this limit: a compound with no entry has one byte in the payload and at most 16 bytes in
the slots and the table. A read with more than 2147483647 slots gives `ReadError::TooLarge`. The two tests are done
one time for each read, and the owned tree is made in one pass.

**The spare block.** A read of a compound allocates one block. If the caller keeps each tree, glibc can give a new
block from fresh memory, and the first write of each page is slow. Thus an `Index` keeps one spare block between two reads:

- The first read of an `Index` makes no spare block, so a caller that reads one tree pays nothing.
- From the second read, a compound with a block of 4 KB to 1 MB takes the spare block, if its size is correct or
  at most one eighth too large. The read then allocates the spare block of the next read with the same size.
- A smaller block costs less than the exchange. A larger block would keep too much memory in the `Index`.
- A read with a block outside these limits first frees a spare block above 64 KB.

An `Index` thus holds the memory of at most one tree of this size. One smaller read, or the drop of the `Index`,
frees it.

**The tables.** A container can have a table in front of its slots. The first pass makes the table when it closes the
container. A table copies no key.

| Container | Table |
|---|---|
| a compound with about 8 entries or more | the tag table |
| a compound with 3 to 7 entries, 256 bytes or more and a container inside it | the tag table, with one group |
| a List of 8 compounds or more | the list table |

A container with more than 256 inner slots for each of its entries has no table. A table moves the inner slots, so
without this limit a read of nested containers costs the depth times the slots. A lookup in such a container goes
through its few entries.

The tag table has groups of 9 words. The first word of a group holds 8 tags of one byte, and the other 8 words hold one
entry each. An entry is the place of the key in the payload and the place of its first slot. The tag of a key comes from
its first byte, its last byte and its length, and it always has the values 129 to 255. A free place has the tag 128. The
last group has a free place at its end, so this place is also the end of the table.

A lookup compares the 8 tags of a group in one step. It then compares the length and the bytes of the key in the
payload. The time grows with the number of groups. A client can send keys with equal tags. Then a lookup compares each
key, which is the time of a compound with no table.

The list table has one word with the number of elements, and one entry for each element. `ListRef::get` reads one entry,
so its time does not grow with the index. `get(i)` of a list of numbers also has a constant time. An encoded list of
strings, arrays or lists has no table, so `get(i)` goes through the elements before `i`. A caller that needs all
elements uses `iter`. One bit of the first word says that no List of the read has a wrapper. Then
the element needs no test for a wrapper.

The highest bit of the first word says that a container has a table. No slot has this bit, because a slot counts at most
2147483647 slots. Thus one load tells if there is a table. The walk of a container does not use the table. It goes from
one entry to the next, because it reads each entry in any case. An edit that moves entries removes the table of that
compound only.

**What the read checks.** The first pass of the tree does the checks of the view and these checks:

- Each key and each String is valid modified UTF-8. A text that is not valid is an error of the read.
- A mask of 64 bits for each open compound marks a possible repeated key. The compound compares its keys only when
  the mask has a collision, and it does this one time.
- `-0.0` and a List with the length 0 and a kind have a byte that the writer does not give. The pass records the place
  of the byte, and the read sets it to 0 in the block.

Three inputs need another form: a repeated key, a List that NBT-LIST-004 writes in another way, and a text that the
writer changes, such as a lone surrogate. Such a read gives a fully owned tree with the rules of NBT-CMP-002,
NBT-LIST-005 and section "Strings". These inputs are not normal. Thus equal trees give equal results in both
forms, and a write of an encoded container never needs a second look at its bytes.

**The strings of the tree.** A text of an encoded container stays in modified UTF-8. Thus one NUL or one emoji costs
nothing for the rest of a chunk. `TextRef` is such a text or a text of a node. `as_str` gives a `Cow<str>`, and it
allocates only for a NUL or a character above U+FFFF. `==` with a `str` compares the bytes first. A lookup of a key with
such a character changes the key one time, and only after a search with no result.

`TagString` holds a key and the value of a String tag in an owned node. It has 24 bytes. A text of at most 23
bytes is in place. A longer text is a `Box<str>`. `==`, `Hash` and the order see only the text. They never see its form.
The bytes after the end of a short text have no meaning, and no compare and no hash reads them.

**The reads.** A read of a tree gives a `TagRef` by value, because an encoded tag has no `Tag` that a reference
can name. Its variants have the names of the variants of `Tag`, so a `match` changes only the name of the enum.
`ListRef` and `CompoundRef` hide the form of the container. A recursive reader takes a `TagRef<'_>`, and
`Tag::view` gives it. An array gives a `BigEndian` view with `iter`, and the tree also keeps arrays in big endian. A
native array was not faster in a read, and its write was 1 to 6 percent slower.

A view of bytes that a caller lends gives the enum `Content<'i, 'a>` with a `CompoundView` and a `ListView`. The crate
exports each type at its root, so the containers of the two families cannot have the same name. One enum for the two would add a form to each step of a view.

`get_list` and `get_compound` read a container of a known kind. They make no `TagRef` between, so a
path of three steps takes about 25 percent less time.

**The edits.** This table gives the form of a compound after each method:

| Method | An encoded compound |
|---|---|
| `insert` of a number or a short text | stays encoded. A value of the same size goes in its place. A new entry goes to the free bytes. In each other case, the bytes after the entry move. |
| `remove` | stays encoded, and the bytes after the entry move |
| `insert` of another value, `get_mut`, `iter_mut`, `retain`, `rename_keys` | becomes owned. A container inside it stays encoded. |
| `clear` | becomes the empty owned form |
| `shrink_to_fit` | drops the free bytes |

When a compound becomes owned and one child has more than half of its bytes, that child takes the block. It then copies
nothing and allocates nothing for the child. The compare uses the full block, so a small child does not keep a large
block. In a block of at most 512 bytes, the first child takes the block, whatever its size. An `insert` into a taken
block of at most 512 bytes makes the compound owned. The `Vec` of such a compound has room for 7 entries after an
`insert` and for 4 entries after each other edit.

`insert` and `remove` move at most 64 KB of bytes. Above that, the compound becomes owned. An `insert` with no free
bytes makes a new block with free bytes of 64 bytes and one eighth of the payload. A compound with a payload above
64 KB becomes owned in place of this copy. Thus many inserts copy the block only a few times.

A List has one form more. `List::get_mut` makes one element a node and keeps the block for the others. The write
then copies the bytes between the changed elements. `items_mut` makes each element a node. A caller uses it to add,
remove or sort elements.

`insert` returns the old value. `rename_keys` can repeat a key. The method then makes the keys unique one time at its
end. The place of the first key and the value of the last key stay. `merge` uses a list of its own and no recursion.

**A bulk build.** A tree from serde, `FromIterator` and `Extend` get many entries at one time. A search for each key is
quadratic, and a client can send such a compound. The function `unite_repeated_keys` of the module `tag` takes a
`Vec<(K, V)>`. It keeps the first place and the last value of each key in `n log n` compares. It is generic and public,
because the JSON object of `mcrs_minecraft_data_value` has the same rule. It compares each pair for at most 16 entries
and allocates nothing. Above that, it sorts one buffer of positions. When no key repeats, it returns the same `Vec`.
It replaces `fold_duplicate_keys`. `Extend` joins the old and the new entries with it, so the keys stay unique.

**The write.** An encoded container is one copy after one check of its levels. An owned container writes each node. A
long copy goes in parts of 2048 bytes. The string move of the processor is 15 times slower on Zen 4 when the target is
a few bytes after the source in its page, and the kind byte before the payload makes that distance.

**Negative zero.** A float tag never holds `-0.0` (NBT-NUM-001), but the variants of `Tag` are public. The
`From` impls for `f32` and `f64` give `+0.0`. A user can still write `Tag::Float(-0.0)`. Then `==` and `Hash`
treat it as `+0.0`, and each writer writes `+0.0`. Thus no user sees the difference in bytes.

**Depth.** `Tag::levels` and `Compound::levels` stay, because the reader of saved items checks a tree that a
caller gives it. They count wrappers and stop at 513. The head of a block has the levels as an upper bound for a child.
A writer near the limit of 512 counts them again.

`CompoundRef::is_deeper_than` tells whether a compound has more than a given number of levels. The head of a block
answers it without a walk when its value is not above that number. Otherwise the function counts the exact levels.
The reader of saved items uses it, because the levels of nearly each item are far below the limit.

**Equality.** `==` of two compounds does not depend on the order of the keys. A list keeps its order in a
compare. The compare has these steps:

1. Two encoded compounds with equal bytes are equal.
2. The compare goes through the two sides by position while the keys are equal.
3. At the first position with different keys, it sorts the remaining entries of the two sides by key and compares them.

The sort prevents a quadratic compare, because a player can send a large compound. It is the only case that allocates,
apart from the texts with a NUL or a character above U+FFFF. The form of a container and the form of a text never change
the result.

**The hash.** `Hash` of a compound must not depend on the order also. A generic `Hasher` can be neither
copied nor made, so the compound cannot hash each entry alone with it. A private hasher with a fixed
start hashes each entry to one `u64`. The compound adds these values with a wrapping add. It gives the sum
to the `Hasher` of the caller. Each NaN of a kind gives one value.

The private hasher has no secret key, so a client can prepare keys that collide. No map of the workspace
has a tag as its key today. The documentation tells a user not to use an untrusted tag as such a key.

**A value that rests.** A `Compound` that no code edits is one block. It has the bytes of its input, 8 bytes for each
container, the tables, the head and 8 zero bytes. Thus no type `TagBuf` is necessary.

**The test of the two forms.** A test makes random trees and applies the same edits to an encoded and an owned tree.
It compares the bytes, `==`, the hash and the lookups. Each function that counts levels or checks a list uses no
recursion, so a deep tree does not need more stack.

These details carry the speed of the tree, and each one is easy to lose:

- A store and the later load of a head or an entry have the same width. A wider load waits for the store.
- A compound becomes owned in one pass over its entries.
- `append` writes an entry in its final place, with no copy of a buffer.
- A lookup in order loads the kind, the length and the first byte of a key in one load, and compares the last two.
- The checks of the tree are a const parameter of the first pass, so the view does not pay them.

### The writer

The core of the writer has four public types. They write into a `Vec<u8>` of the caller:

| Type | Meaning |
|---|---|
| `ValueWriter<'b>` | the place for exactly one value; each method consumes it |
| `Written<'b>` | the proof that the value is complete; only a `ValueWriter`, a closed list or a closed compound gives it |
| `ListWriter<'b>` | an open list |
| `CompoundWriter<'b>` | an open compound |

An element and an entry are closures that get a `ValueWriter` and must return its `Written`:

```rust
write_network(out, |value| {
    value.compound(|entry| {
        entry.string("id", "minecraft:chest")?;
        entry.entry("Items", |value| value.list(|items| items.element(|value| value.int(1))))
    })
})
```

`list` and `compound` take a closure. `open_list` and `open_compound` return the open state, and `close`
turns it into the `Written`. The closures call the open form, so one implementation has all rules. serde
needs the open form, because its state for a sequence lives until `end`.

**Misuse does not compile.** The lifetime `'b` is invariant and new for each closure. Thus these mistakes
are type errors, and the prototype confirmed each of them:

- a container that is not closed, because the closure then has no `Written`;
- two values in one place, because the first one consumes the `ValueWriter`;
- a `Written` of another place, because its lifetime is different.

One mistake stays for the run time. serde writes a key and a value in two calls. `CompoundWriter::key` and
`CompoundWriter::value` serve them, and a wrong order gives `WriteError::KeyAndValue`. `entry` joins the two.

`CompoundWriter` also has one short method for each kind, for example `string` and `int`. `copy` writes an
`Entry` with its raw key. A key is `impl Into<Key>`, which is a `&str` or a raw `StrRef`. Thus a proxy copies
all entries except one, and a lone surrogate in a key survives.

**A failed write leaves no trace.** `element`, `entry`, `value`, `key` and the root functions each restore the
state from before the call. The state is the length of the buffer, the open key, the count, the kind and the
depth of the list, and the chain of records. Thus a closure can ignore an error and continue, and the
result is the same as without the failed call. A caller gives no count and cannot forget an end byte.

**Lists.** The kind of an element is known when its value opens, before its content. The writer uses this:

1. The first element gives the list its kind. Each next element of that kind is written directly.
2. The first element of another kind changes the kind of the list to Compound. The writer puts a record into the
   buffer at this place, before the element. It moves nothing.
3. In a list of the kind Compound, an element that is not a Compound gets its wrapper bytes before its content.
4. A wrapper-shaped compound shows its shape only at its end. The writer then moves that one element and adds
   the wrapper. It also adds 3 to each position of the chain that points into the element. This applies also
   in a list where each element is a Compound (NBT-LIST-004).
5. At the end of the root, one pass removes the records and adds the wrappers of the elements before each change.
   It runs only if a record exists.

**The records.** A record has 13 bytes: the position of the header of its list, the old kind, the number of the
elements before, and the position of the next record. The records form a chain in the order of the headers. The
root state holds only the first and the last position. Thus the writer allocates nothing for a mixed list, for each
number of such lists and for each depth. A limit does not exist, so no list is above it.

The order needs no sort. When a list opens, it notes the last record of the chain. All records before it have a
header before the list. All records that come later are inside the list or after it. When the list changes its
kind, it thus puts its record directly after the noted one. This is one step. A failed call takes its records out
of the chain, and the end of the buffer moves back over them.

A copied value can hold each byte sequence, also one that looks like a record. This has no effect. The pass finds a
record only through the chain, and it never searches the bytes for one.

**The last pass.** The chain gives the number of bytes that the wrappers need, which is 4 for each element before a
change. The pass moves the content from the first changed list to the end of the buffer by this number. It then
goes forward and writes each byte to its final place. The place of a write is never after the place of a read. The
pass walks the elements before each change, and it copies the rest in blocks. The recursion is at most 512 levels.

The buffer needs a capacity of the output and 13 bytes for each changed list. The first write can thus grow the
buffer of the caller. A write into a warm buffer allocates nothing, for each value.

The shape of a compound counts its entries before the merge of repeated keys. The rule is "one or more entries,
all with the empty key". It is the same for entries of closures, for `copy`, and for a value that `encoded`
copies.

**The bound.** A mixed list inside a mixed list costs one pass in total and not one for each level. The
prototype first moved the elements at once. A list of 400 KB inside 240 mixed lists then took 90 ms. With one
pass at the root it took about 1 ms, no more than with one level. Issue 12 of BungeeOxide is this defect. That
prototype had the records in a list outside the buffer. The chain in the buffer is not measured yet, and step 6
measures it.

A wrapper-shaped compound inside a wrapper-shaped compound in lists still moves for each level. The bound is
the depth times the bytes. No type of the workspace writes such a value. A tree can hold one, but its writer
moves nothing.

**The depth.** A late wrapper adds a level. `Written` carries the number of levels below the value. The writer
adds the wrapper to it and checks the limit again. Thus 512 lists are valid, and the same lists with a second
kind in the last one give `WriteError::TooDeep`.

**The cost.** The writer puts the kind, the length and the bytes of a key into the buffer in one step. A string
with no NUL and no character above U+FFFF is one copy, also outside ASCII. Another text goes into the output with
no temporary string. An open list or compound is a value on the stack, so it costs no allocation.
The prototype wrote 4096 compounds through serde with 0 allocations. The code of today needs 36879.

`EncodedTag::write` is one copy of the bytes. `ValueWriter::encoded` and `CompoundWriter::copy` are one pass and
one copy. The pass counts the levels of the value, because the writer refuses a level above 512 and a late wrapper
adds one. The levels could be in the index, but each entry then grows and each pass counts them. The simple form
costs 1.8 µs more on a chunk of 168 KB, where the whole hop takes 5.8 µs. The way through a tree takes 70 µs. A
hop that changes one entry copies the others and builds no tree.

**The arrays.** The elements of an Int array and of a Long array change their byte order in blocks of 64 on the
stack. One reservation comes first, and each block is one copy into the output. The compiler can use vector
instructions for a block, and the form serves a `Vec` and a `Sink`. A read makes one `Vec` with the exact capacity
from the slice of `BigEndian`. The code of today handles each element alone in both directions.

**The size of the output.** A position in a record has 32 bits, and NBT-LIM-002 permits at most 2147483647 bytes.
Each root function checks the length of its output one time, at its end. A longer output is `WriteError::TooLarge`.
The addition of a record checks its position, because it comes before the end. The tree writer counts the bytes
that it gives to a `Sink`.

**The tree writer** is a plain walk over the tree. It knows each length and each list kind before it writes,
so it moves nothing. It refuses a level above 512, because code can build such a tree. The walk gives its
bytes to a closure. `Tag::write` puts them into a `Vec<u8>`, and `Encode` puts them into the `Sink` of RFD 92
with no temporary buffer. The rule for the kind of a list and for a wrapper is one function of the module
`payload`. The tree writer and the streaming writer both call it.

The streaming writer takes a `Vec<u8>` and not a `Sink`, because a `Sink` cannot change bytes that it got
before. A serde value has the same limit. `Encode` of a text thus fills a temporary buffer first, as today. A
hot caller writes the text one time into its own buffer and sends a `RawText`.

**The roots.** `write_network` writes the network form. `write_network_optional` writes the byte `00` for an
absent value (NBT-ROOT-002). `write_file` writes the file form with a name. The files of the game have the
empty name (NBT-ROOT-003). The other names serve old protocols.

### serde

The tree reader takes a `Tag`, a `&'de Tag` or a `&'de Compound`. `NumberDeserializer` reads one `Number`. From bytes, it gives a string with `visit_borrowed_str` and an array with
`visit_borrowed_bytes`. A field of the type `&'de str` fails for a string that needs a decode, for example a
string with an emoji. The documentation tells a user to write `Cow<'de, str>` with `#[serde(borrow)]`.

**Two readers over bytes.** A read from bytes has no index and no separate structure check. The first reader goes
over the input one time. When it refuses the input, the exact reader starts again from the first byte.

- The first reader is for the good case. Its error has no size and no text. A failure, a value that a visitor does
  not read and a visitor that stops early set one flag. The flag sends the input to the exact reader.
- The exact reader gives the typed error, and it hides the repeat of a known field. It also reads the forms that the
  first reader does not know: an empty key and a list element inside a compound with an empty key.
- A read with a seed uses only the exact reader, because a failed read consumes the seed.

The first reader depends on these shapes. Each other shape was slower in a measurement:

- The result of a visitor passes through without an examination. An examination moves the value through the stack.
- `next_key`, `next_value` and `next_element` are always inline.
- A cold function takes the input by value and returns the rest. It never takes a reference to the position.
- A key that is a known field gives the static name of the field. A plain text for each key costs up to 80 percent
  more in a compound with short values. The key is a text and never an index, because an alias or a skipped field moves
  the index.

**Numbers.** `Number` has the only conversion of a number (NBT-NUM-010). The two readers over bytes and the reader of
a tree use `NumberDeserializer`, which calls `to_i32`, `to_i64`, `to_f32`, `to_f64` and `to_bool`. A field with a strict range checks it in its own type.

**The budget of a read.** An unlimited budget has no count, and it stays unlimited. Each other budget has the exact
charge. The reader compares it before a visitor gets a key, a string, an array or a list.

**False counts.** The lists of one input take their elements from one allowance. The allowance starts with the length
of the input. A valid input cannot exceed it, because each element has at least one byte. The first reader refuses a
list that exceeds it. The exact reader gives only the rest of the allowance as the size hint. This rule also applies to
an unlimited budget.

**A read in place.** `from_network_in_place` and `from_file_in_place` read into a value of the caller and keep its buffers. The derived type
must have the feature `deserialize_in_place` of `serde_derive`. Without the feature, serde makes a new value. After an
error the value is `T::default()`, so no old data stays.

**Result types with no allocation.** Four types let a derived struct read with no allocation:

- `Slot<T>` is an option for a read in place. An absent value keeps its buffers for the next read.
- `LongVec` is a `Vec<i64>` that a read in place fills from a long array.
- `Longs<'a>` holds the bytes of a long array as `BigEndian<'a, 8>`.
- `List<'a, T>` holds the bytes of a list. The read makes each element one time as a check. `iter` makes the
  elements again. The errors are the same as the errors of a `Vec<T>`. A struct takes the list type as a type parameter,
  because its element type must have the lifetime of the input.

`ArrayVisitor::visit_borrowed_array` gives a visitor the payload with the lifetime of the input. Its default body
calls `visit_array`. A read from a tree cannot make a `Longs` or a `List`, because a tree has no such bytes.

The chunk reader uses `List` for a palette and borrowed bytes for the longs and the light. One buffer for each chunk
holds the longs in the native order. The names of a palette go to the lookup from the input.

**An owned tree.** `from_tag` is one function. It takes a `TagRef` or a reference to a `Tag` or to a `Compound`, and a
target can borrow from the tree. No function takes the tree by value. The containers inside an encoded block have no
block of their own, so a reader by value has nothing to move out of them. It would only make a view, which
is a second way to do one thing. A text costs one allocation when the target is a `String`, and none when the
target is a `&str` or a `Cow<str>` that can borrow.

**The levels of a typed value.** `levels_of` writes the value into a buffer that the caller lends, and it counts
the levels of the bytes. It allocates nothing when the buffer is warm. The writer refuses a level above 512, so a
value that is too deep gives an error and no number.

**Repeated keys in a struct.** serde refuses a field that comes two times. The format thus hides the
repeat. `deserialize_struct` gets the static list of the known fields, and it works in this way:

1. The first reader gives the entries in the order of the bytes. A repeat gives the duplicate error of serde, and
   the exact reader starts.
2. The exact reader finds the last position of each known field in one pass over the keys.
3. It skips each earlier entry of a known field. It gives each unknown key, so that `deny_unknown_fields` still
   refuses it.

The first reader allocates nothing for this. A tree has no repeated key, so its reader has no such pass. The reader does not
examine a string in a value that a later value replaces.

In the bound, `T` is the number of tags of the input. `F` is the largest number of known fields of a struct.
The compares of keys are at most `2 × F × T`. The steps over values are at most `(F + 2) × T`, because the
index gives each end. `F` comes from our code, so the work is linear in the input.

This bound does not include the buffer of serde. An `untagged` type and a `flatten` field copy their value into
it. A nested type of this form copies its part again. For `D` nested values of such types, the copies are at most
`D × T`. The tries are a second factor. An `untagged` type with `V` variants that can each hold the type itself
tries up to `V^D` paths. Thus these rules apply:

- A type that is not recursive has a fixed `D` from our code, and its work stays linear.
- A recursive `untagged` type has at most one variant that can hold the type itself. Its bound is `V × D × T`, with
  `D` at most 512. A review of the 55 `untagged` attributes is a part of step 4.
- A type that a client can fill and that breaks this rule reads a `Tag` first, or it gets a written `Deserialize`.

These cases differ from the rule, because serde copies the entries into its own buffer or has its own
check. They still report a duplicate field:

- a struct with `flatten`;
- an enum with an internal tag, and an untagged enum;
- two aliases of one field that are both present.

The search finds 66 `flatten`, 55 `untagged` and 24 `tag` attributes in the crates, JSON types included. A
type that needs the last value there reads a `Tag` first and then uses `from_tag`.

NBT-CMP-003 names only the type with a flattened part. The specification author must add the other three
types to it and to NBT-DEV-001 in step 1.

**Two writers for serde.** The write has the same shape as the read: a fast pass and an exact writer.

- `fast_writer` writes into a `&mut [u8]` that it takes by value. It asks each value for its kind before the
  value, so the kind and the key are constants in the code of a derived type. It keeps them in registers with
  the fixed-size values and stores them as wide words. It does not grow the buffer, it has no text for an
  error, and it does not write a mixed list. For all these cases it returns one error of size zero.
- `exact_writer` serializes the value one time. It grows the buffer, wraps the elements of a mixed list and
  gives each error with its text. Its bytes and its errors are the definition of a correct write.

After an error of the fast pass, the exact writer writes the value again from the start. The two writers do
not import each other. Only `write` imports both.

**A value must be deterministic.** The writer can call `Serialize::serialize` of a value more than one time
for one write. Each call must give the same content. When a call gives another kind, the fast pass stops and
the exact writer writes the value. The fast pass also stops when an iterator gives more or fewer items than its
`size_hint`. Thus the output of such a value is always one complete NBT value or an error. When the first call
consumes the items of a value, the write contains only the items that remain.

**Two entries.** Each entry has the network form and the file form with the empty root name.

- `overwrite_network` and `overwrite_file` write over the bytes of a buffer that the caller lends. They return
  the written part. The buffer keeps its length between the calls, so a warm buffer needs no zero bytes. The
  exact writer grows a buffer that is too small.
- `write_network` and `write_file` append to a `Vec<u8>`. `size_walk` first adds the lengths of the value, then
  the entry adds that number of zero bytes, and then the fast pass writes. The bytes in front stay. An error
  leaves no part of the value.

The size of a text of at most 32 bytes is an upper bound: the walk adds half of its length and does not look
for characters above U+FFFF. With a search in each short text, an append of
`compounds` took 22.3 µs in place of 18.0 µs.

A write into a warm buffer allocates nothing in the two entries.

`to_tag` writes to bytes and reads a tree from them, so the tree gets the same rules for
lists (NBT-NUM-002). `to_tag` then fails for a string that is longer than a String tag allows. The second
serializer and the serializer that only counts levels go away. `EncodedTag::levels` gives the depth of
written bytes.

This table gives the form of each serde value. The tests over bytes of step 1 have one case for each row.

| serde value | Write | Read |
|---|---|---|
| `None`, unit, unit struct in a field | no entry (NBT-NUM-008) | an absent key is `None`; a present value is `Some` |
| the same as an element of a list, or as the root of a file or of `to_tag` | an error | |
| the same as the root of a network NBT | `00` | the caller uses `NetworkTag::read_optional` |
| signed number, float, boolean | the kind of the same width (NBT-NUM-005) | `Number` (NBT-NUM-003) |
| unsigned number | the same bits (NBT-NUM-006) | the same bits |
| number of 128 bits | an error | an error |
| `char` | a String | a String with one character |
| text | a String | a String |
| bytes | a Byte Array | an array or a List of numbers |
| sequence, tuple | a List | a List or an array (NBT-NUM-007) |
| an array newtype | its array | a List or an array (NBT-NUM-007) |
| map, struct | a Compound | a Compound |
| unit variant | a String | a String |
| newtype, tuple and struct variant | an error | a Compound with one entry |
| key: text, unit variant, a newtype or `Some` of them | the text | text |
| each other key | an error | an error |

`nbt.md` has no rule for `char`, for the variants and for the keys. The specification author adds one rule for
them in step 1. The rows give the behaviour of today, except the row for `char`.

One set of number rules serves both sources: the methods of `Number`. The two readers refuse different
values today, and that difference ends.

serde has no NBT array. `ByteArray`, `IntArray` and `LongArray` are newtypes. They mark their value with
the name of a newtype struct. JSON ignores the name and writes a plain list.

**The read flag goes away.** `Tag` reads each number with the width that the format gives, and it never
makes a number narrower. Today it does so for JSON, and the flag protects a buffered NBT value. JSON and a
buffered NBT value look equal to `Tag`, so no local test can separate them. A field that accepts free NBT
from JSON names a function of `mcrs_minecraft_data_value`. A type that buffers such a field uses `Held`
of the same crate, which records the format (RFD 78). The scan found three such types: `ClickEvent` and
`DialogRef` of `text`, and `ModifierKind` of the loot tables. The compiler does not find a fourth one, so
the step also searches the types that contain them.

**gzip.** The function that inflates takes a limit and a buffer of the caller. The constant
`DEFAULT_INFLATE_LIMIT` is 104857600 (NBT-FILE-002). The function stops when the output passes the limit. A
value can borrow from the buffer.

### Errors

An error is a small enum with `Copy` and `PartialEq`, and it holds no text. It holds the values that a caller
or the wire error needs:

```rust
pub enum ReadError {
    UnexpectedEnd, UnknownKind(u8), EndRoot, RootKind(Kind), NegativeLength(i32), EndList(i32), TooDeep, TooLarge,
    Budget, Text,
}
pub enum WriteError { TooLong { len: u32, max: u32 }, TooDeep, TooLarge, KeyAndValue, EndTag, Length }
pub struct MalformedString;
```

The error of `nbt_serde` adds a message, because serde gives each custom error only as text. It implements
`From` for the three errors. Under the feature `wire`, `nbt` implements `From` for the error of RFD 92, which
is also a value with no allocation:

| Error of `nbt` | Kind of the wire error |
|---|---|
| `UnexpectedEnd` | `UnexpectedEnd` |
| `TooDeep` in a read or in a write | `TooDeep { max: 512 }` |
| `NegativeLength(length)` | `NegativeLength(length)` |
| `UnknownKind(tag)` | `UnknownTag { ty: "NBT kind", tag }` |
| `TooLong { len, max }` | `TooLong { len, max }` |
| `MalformedString`, `Text` | `InvalidUtf8` |
| `EndRoot`, `RootKind`, `EndList`, `TooLarge`, `Budget`, `KeyAndValue`, `EndTag`, `Length` | `Invalid` with a static reason |

A caller that must know a quota error uses `ReadError`. `item_shape` then does not split a bad tag a second
time to find the cause.

### The public API

The signatures leave out `Debug`, `Clone` and similar derives. Each item has one path at the root of its
crate.

```rust
// mcrs_minecraft_nbt: no_std with alloc, one unsafe block
pub const MAX_DEPTH: u32;
pub const COMPONENT_QUOTA: u64;
#[repr(u8)] pub enum Kind { Byte = 1, Short, /* .. */ LongArray }
impl Kind { pub fn from_id(id: u8) -> Option<Self>; pub fn id(self) -> u8; }

pub struct Budget { pub bytes: u64, pub tags: u64 }
impl Budget { pub const fn unlimited() -> Self; }
impl Default for Budget;

pub struct NetworkTag<'a> { /* private */ }
impl<'a> NetworkTag<'a> {
    pub fn read(input: &mut &'a [u8], budget: &mut Budget) -> Result<Self, ReadError>;
    pub fn read_optional(input: &mut &'a [u8], budget: &mut Budget) -> Result<Option<Self>, ReadError>;
    pub fn read_below(input: &mut &'a [u8], level: u32, budget: &mut Budget) -> Result<Self, ReadError>;
    pub fn as_bytes(self) -> &'a [u8];
    pub fn tag(self) -> EncodedTag<'a>;
}

pub struct EncodedTag<'a> { /* private */ } impl<'a> EncodedTag<'a> {     pub fn read_payload(input: &mut &'a
[u8], kind: Kind, level: u32, budget: &mut Budget) -> Result<Self, ReadError>;     pub fn read_file(input: &mut
&'a [u8], budget: &mut Budget) -> Result<(StrRef<'a>, Self), ReadError>;     pub fn read_file_optional(input: &mut
&'a [u8], budget: &mut Budget) -> Result<Option<(StrRef<'a>, Self)>, ReadError>;     pub fn kind(self) -> Kind;
pub fn payload(self) -> &'a [u8];     pub fn as_str(self) -> Option<StrRef<'a>>;     pub fn as_number(self) ->
Option<Number>;     pub fn levels(self) -> u32;     pub fn charge(self, budget: &mut Budget) -> Result<(),
ReadError>;     pub fn component_charge_fits(self, quota: u64) -> Result<bool, MalformedString>;     pub fn
visit_strings(self, visit: impl FnMut(StringPlace, StrRef<'a>));     pub fn write(self, out: &mut Vec<u8>); // the
network form     pub fn write_canonical(self, out: &mut Vec<u8>);     }

pub struct Index { /* private */ } // Default; at most 64 KB and one spare block of at most 1 MB stay after the next pass
pub struct TagView<'i, 'a> { /* private */ }
impl<'i, 'a> TagView<'i, 'a> { // each function is one pass
    pub fn read(
        input: &mut &'a [u8], budget: &mut Budget, index: &'i mut Index) -> Result<(NetworkTag<'a>, Self), ReadError>;
    pub fn read_file(
        input: &mut &'a [u8], budget: &mut Budget, index: &'i mut Index) -> Result<(StrRef<'a>, Self), ReadError>;
    pub fn of(tag: EncodedTag<'a>, budget: &mut Budget, index: &'i mut Index) -> Result<Self, ReadError>;
    pub fn encoded(self) -> EncodedTag<'a>;
    pub fn content(self) -> Content<'i, 'a>;
    pub fn as_compound(self) -> Option<CompoundView<'i, 'a>>;
    pub fn as_list(self) -> Option<ListView<'i, 'a>>;
    pub fn as_str(self) -> Option<StrRef<'a>>;
    pub fn as_number(self) -> Option<Number>;
}
pub enum Content<'i, 'a> {
    Byte(i8), Short(i16), Int(i32), Long(i64), Float(f32), Double(f64),
    String(StrRef<'a>), List(ListView<'i, 'a>), Compound(CompoundView<'i, 'a>),
    ByteArray(&'a [u8]), IntArray(BigEndian<'a, 4>), LongArray(BigEndian<'a, 8>),
}
pub struct Entry<'i, 'a> { /* private */ }
impl<'i, 'a> Entry<'i, 'a> { pub fn key(self) -> StrRef<'a>; pub fn value(self) -> TagView<'i, 'a>; }
impl<'i, 'a> CompoundView<'i, 'a> {
    pub fn is_empty(self) -> bool;
    pub fn get(self, key: &str) -> Option<TagView<'i, 'a>>;
    pub fn entries(self) -> impl Iterator<Item = Entry<'i, 'a>>;
}
impl<'i, 'a> ListView<'i, 'a> {
    pub fn len(self) -> usize;
    pub fn is_empty(self) -> bool;
    pub fn iter(self) -> impl ExactSizeIterator<Item = TagView<'i, 'a>>;
}
pub struct Compare { /* private */ } // Default; two indexes and the buffer of the sort
pub fn same_value(left: EncodedTag<'_>, right: EncodedTag<'_>, compare: &mut Compare) -> bool;
impl<'a, const N: usize> BigEndian<'a, N> { // iter and get: i32 for N = 4, i64 for N = 8
    pub fn len(self) -> usize;
    pub fn is_empty(self) -> bool;
    pub fn as_chunks(self) -> &'a [[u8; N]];
}
pub enum StringPlace { Key, Value }
impl<'a> StrRef<'a> {
    pub fn as_bytes(self) -> &'a [u8];
    pub fn to_str(self) -> Result<Cow<'a, str>, MalformedString>;
    pub fn decode_into(self, text: &mut String) -> Result<(), MalformedString>; // appends
}
impl PartialEq<str> for StrRef<'_>;

pub enum Number { Byte(i8), Short(i16), Int(i32), Long(i64), Float(f32), Double(f64) }
impl Number {
    pub fn to_i32(self) -> i32; // and i8, i16, i64, f32, f64, bool: NBT-NUM-003
    pub fn floor_to_i32(self) -> i32; // and i8, i16, i64, bool: NBT-NUM-004
}

pub struct TagString { /* private */ } // From<&str>, From<String>, From<TagString> for String; Eq, Ord, Hash
impl TagString { pub fn as_str(&self) -> &str; } // Deref<Target = str>, AsRef<str>, Display, Serialize

pub enum Tag { Byte(i8), /* .. */ String(TagString), List(List), Compound(Compound), ByteArray(Box<[u8]>),
               IntArray(IntArray), LongArray(LongArray) } // the two arrays keep big endian; From<Vec<_>>, iter, len
impl Tag { // PartialEq without the order of keys, as Eq and Hash
    pub fn read(input: &mut &[u8], budget: &mut Budget, index: &mut Index) -> Result<Self, ReadError>; // network
    pub fn kind(&self) -> Kind;
    pub fn view(&self) -> TagRef<'_>;
    pub fn as_number(&self) -> Option<Number>;
    pub fn as_str(&self) -> Option<&str>;
    pub fn as_list(&self) -> Option<&List>;                 // and as_list_mut
    pub fn as_compound(&self) -> Option<&Compound>;         // and as_compound_mut
    pub fn matches(&self, actual: TagRef<'_>) -> bool;
    pub fn levels(&self) -> u32;
    pub fn heap_bytes(&self) -> usize;
    pub fn write(&self, out: &mut Vec<u8>) -> Result<(), WriteError>; // the network form
}
impl From<T> for Tag; // each number kind, bool, TagString, String, &str, Vec<Tag>, List, Compound, Number, the arrays

#[derive(Clone, Copy)]
pub enum TagRef<'t> { Byte(i8), /* .. */ String(TextRef<'t>), List(ListRef<'t>), Compound(CompoundRef<'t>),
                      ByteArray(&'t [u8]), IntArray(BigEndian<'t, 4>), LongArray(BigEndian<'t, 8>) }
impl TagRef<'_> { pub fn kind(self) -> Kind; pub fn as_number(self) -> Option<Number>; pub fn to_tag(self) -> Tag; pub fn write(self, out: &mut Vec<u8>) -> Result<(), WriteError>; } // PartialEq, Eq, From<&'t Tag>
impl<'t> TagRef<'t> { pub fn as_str(self) -> Option<TextRef<'t>>; pub fn as_list(self) -> Option<ListRef<'t>>; pub fn as_compound(self) -> Option<CompoundRef<'t>>; }
impl<'t> TextRef<'t> { pub fn as_str(self) -> Cow<'t, str>; } // PartialEq, PartialEq<str>, Eq, Hash, Display

impl IntArray { pub fn view(&self) -> BigEndian<'_, 4>; pub fn as_chunks_mut(&mut self) -> &mut [[u8; 4]]; } // and LongArray

impl List { // Default, Clone, PartialEq, Eq, Hash; From<Vec<Tag>>, FromIterator<Tag>
    pub fn view(&self) -> ListRef<'_>;
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn get(&self, index: usize) -> Option<TagRef<'_>>;
    pub fn get_compound(&self, index: usize) -> Option<CompoundRef<'_>>;
    pub fn iter(&self) -> impl ExactSizeIterator<Item = TagRef<'_>>;
    pub fn get_mut(&mut self, index: usize) -> Option<&mut Tag>;
    pub fn items_mut(&mut self) -> &mut Vec<Tag>;
    pub fn into_items(self) -> Vec<Tag>;
}
impl<'t> ListRef<'t>; // len, is_empty, get, get_compound and iter, by value and with the lifetime 't

impl Compound { // Default, Clone, PartialEq, Eq, Hash
    pub fn new() -> Self;
    pub fn view(&self) -> CompoundRef<'_>; // and From<&Compound> for CompoundRef
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn contains_key(&self, key: &str) -> bool;
    pub fn get(&self, key: &str) -> Option<TagRef<'_>>;
    pub fn get_list(&self, key: &str) -> Option<ListRef<'_>>;
    pub fn get_compound(&self, key: &str) -> Option<CompoundRef<'_>>;
    pub fn get_str(&self, key: &str) -> Option<Cow<'_, str>>;
    pub fn matches(&self, actual: CompoundRef<'_>) -> bool;
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (TextRef<'_>, TagRef<'_>)>;
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Tag>;
    pub fn iter_mut(&mut self) -> impl ExactSizeIterator<Item = (&str, &mut Tag)>;
    pub fn insert(&mut self, key: impl AsRef<str> + Into<TagString>, value: impl Into<Tag>) -> Option<Tag>;
    pub fn remove(&mut self, key: &str) -> Option<Tag>;
    pub fn retain(&mut self, keep: impl FnMut(&str, &mut Tag) -> bool);
    pub fn rename_keys(&mut self, rename: impl FnMut(&str, &mut Tag) -> Option<TagString>);
    pub fn merge(&mut self, source: &Compound);
    pub fn clear(&mut self);
    pub fn shrink_to_fit(&mut self);
    pub fn levels(&self) -> u32;
    pub fn heap_bytes(&self) -> usize;
    pub fn write_network(&self, out: &mut Vec<u8>) -> Result<(), WriteError>;
    pub fn write_file(&self, out: &mut Vec<u8>, name: &str) -> Result<(), WriteError>;
}
impl<'t> CompoundRef<'t>; // len, is_empty, contains_key, get, get_list, get_compound, get_str, iter, levels, is_deeper_than and to_compound, by value
impl<K: Into<TagString>> FromIterator<(K, Tag)> for Compound; // and Extend, IntoIterator
pub fn unite_repeated_keys<K: Ord, V>(entries: Vec<(K, V)>) -> Vec<(K, V)>;

pub fn write_network<E: From<WriteError>>(     out: &mut Vec<u8>, write: impl for<'e> FnOnce(ValueWriter<'e>) ->
Result<Written<'e>, E>) -> Result<(), E>; pub fn write_network_optional<E: From<WriteError>>(     out: &mut
Vec<u8>, write: impl for<'e> FnOnce(ValueWriter<'e>) -> Result<Option<Written<'e>>, E>) -> Result<(), E>; pub fn
write_file<E: From<WriteError>>(     out: &mut Vec<u8>, name: &str, fill: impl FnOnce(&mut CompoundWriter<'_>) ->
Result<(), E>) -> Result<(), E>;

pub enum Key<'k> { Text(&'k str), Raw(StrRef<'k>) } // From<&str>, From<StrRef> impl<'b> ValueWriter<'b> { // each
method consumes it     pub fn int(self, value: i32) -> Result<Written<'b>, WriteError>; // and one for each other
number kind     pub fn string(self, value: &str) -> Result<Written<'b>, WriteError>;     pub fn byte_array(self,
value: &[u8]) -> Result<Written<'b>, WriteError>; // and int_array, long_array     pub fn tag(self, value: &Tag)
-> Result<Written<'b>, WriteError>;     pub fn encoded(self, value: EncodedTag<'_>) -> Result<Written<'b>,
WriteError>;     pub fn open_list(self) -> Result<ListWriter<'b>, WriteError>;     pub fn open_compound(self) ->
Result<CompoundWriter<'b>, WriteError>;     pub fn list<E: From<WriteError>>(self, fill: impl FnOnce(&mut
ListWriter<'b>) -> Result<(), E>) -> Result<Written<'b>, E>;     pub fn compound<E: From<WriteError>>(self, fill:
impl FnOnce(&mut CompoundWriter<'b>) -> Result<(), E>) -> Result<Written<'b>, E>; } impl<'b> ListWriter<'b> {
pub fn element<E: From<WriteError>>(         &mut self, write: impl for<'e> FnOnce(ValueWriter<'e>) ->
Result<Written<'e>, E>) -> Result<(), E>;     pub fn close(self) -> Written<'b>; } impl<'b> CompoundWriter<'b> {
pub fn entry<'k, E: From<WriteError>>(         &mut self, key: impl Into<Key<'k>>, write: impl for<'e>
FnOnce(ValueWriter<'e>) -> Result<Written<'e>, E>) -> Result<(), E>;     pub fn copy(&mut self, entry: Entry<'_,
'_>) -> Result<(), WriteError>;     pub fn int<'k>(&mut self, key: impl Into<Key<'k>>, value: i32) -> Result<(),
WriteError>; // and one for each scalar and array     pub fn key<'k>(&mut self, key: impl Into<Key<'k>>) ->
Result<(), WriteError>;     pub fn value<E: From<WriteError>>( // None removes the key         &mut self, write:
impl for<'e> FnOnce(ValueWriter<'e>) -> Result<Option<Written<'e>>, E>) -> Result<(), E>;     pub fn close(self)
-> Result<Written<'b>, WriteError>; }

// mcrs_minecraft_nbt_serde pub const DEFAULT_INFLATE_LIMIT: usize; pub struct Deserializer<'i, 'de>; //
From<TagView<'i, 'de>>, From<TagRef<'de>>, From<Number> pub fn from_view<'de, T:
Deserialize<'de>>(tag: TagView<'_, 'de>) -> Result<T, Error>; pub fn from_file<'de, T: Deserialize<'de>>(input:
&'de [u8], budget: &mut Budget, index: &mut Index) -> Result<T, Error>; pub fn from_tag<'de, T: Deserialize<'de>>(tag:
impl Into<TagRef<'de>>) -> Result<T, Error>; pub fn from_compound<'de, T: Deserialize<'de>>(compound: impl Into<CompoundRef<'de>>) -> Result<T, Error>; pub
fn write_network<T: Serialize + ?Sized>(value: &T, out: &mut Vec<u8>) -> Result<(), Error>; pub fn write_file<T:
Serialize + ?Sized>(value: &T, out: &mut Vec<u8>) -> Result<(), Error>; // the empty name pub fn overwrite_network<'b, T: Serialize + ?Sized>(value: &T, buffer: &'b mut
Vec<u8>) -> Result<&'b [u8], Error>; pub fn overwrite_file<'b, T: Serialize + ?Sized>(value: &T, buffer: &'b mut
Vec<u8>) -> Result<&'b [u8], Error>; pub fn to_tag<T:
Serialize + ?Sized>(value: &T) -> Result<Tag, Error>; pub fn levels_of<T: Serialize + ?Sized>(value: &T, scratch:
&mut Vec<u8>) -> Result<u32, Error>; pub fn to_compound<T: Serialize + ?Sized>(value: &T) -> Result<Compound,
Error>; pub fn inflate(input: &[u8], limit: usize, out: &mut Vec<u8>) -> Result<(), Error>; pub fn
write_gzip_file<T: Serialize + ?Sized>(value: &T, out: &mut Vec<u8>) -> Result<(), Error>; ```

`from_file` takes a budget, as each other read of bytes does. A caller that reads a file passes
`Budget::unlimited()`.

`nbt_serde` also keeps `whole`, `nbt_flag` and the visitor of an array, and it adds the three array
newtypes. `nbt` publishes the names of the array newtypes, because the serde impl of `Tag` and the format
both use them.

A reader of a nested compound has a `CompoundRef`, and a caller that owns a `Compound` lends it with `view`. A path
operation changes one element of an array in place, so an array lends its chunks for a write.

`Tag`, `Compound` and `NetworkTag` implement `Encode` and `Decode`.
`Decode` of the two owned types has no budget, as a decode with no open scope has today. Its documentation
tells a user to read an untrusted tag with `NetworkTag::read` and a budget, and to call `Tag::from_encoded` after
that.

### The crates

The two crates stay two. The reason in RFD 51 was four crates that take `nbt` alone. The rewrite adds a
second reason: `nbt` alone holds no `serde` and no `flate2`. The cut also stops making internal items
public, because the format uses only the view, the tree and the writer.

| Crate | Dependencies | Features, off by default |
|---|---|---|
| `nbt` | none | `serde`: the impls of `Tag` and `Compound`. `wire`: the impls of `Encode` and `Decode`, and `From` for the error |
| `nbt_serde` | `nbt` with `serde`, `serde`, `flate2` | none |

`nbt` is `no_std` with `alloc`, also with the feature `wire`. `nbt_serde` stays with `std`, because it
depends on `flate2` for the files. `cesu8`, `bytes` and `thiserror` leave the manifest of `nbt`.

### The files

`nbt/src` has 15 files, which is the limit of the check `wide-directory`. A file imports only files of a
row above its own row.

| Files of `nbt/src` | Content |
|---|---|
| `kind`, `error`, `number` | `Kind`; the three errors; `Number` with its two conversions, and the identity of a float |
| `budget`, `string`, `big_endian` | `Budget`; `StrRef`, `TextRef`, `TagString`, `ascii_str`, the decoder and the encoder of a string; the slice of an Int array and of a Long array |
| `payload` | `extent`, which gives the end of a payload and says if it has an entry, the skip of a payload, the slots with the form of their tables, the block of an encoded container with the edits of its entries, and the rule for the kind of a list and for a wrapper |
| `check` | the first pass, `Index` and the two charges |
| `tag` | `Tag`, `TagRef`, `List`, `Compound`, `unite_repeated_keys`, the edits, the equality, the hash and the walk that writes a tree |
| `encoded_tag` | `EncodedTag` and `NetworkTag` with all their methods, and `StringPlace` |
| `view` | `TagView`, `Content`, `CompoundView`, `ListView`, `Entry`, a container in a block with the search of a key and of an element, `Compare` and `same_value` |
| `writer` | `ValueWriter`, `Written`, `ListWriter`, `CompoundWriter`, `Key` and the root functions |
| `wire` | the output of the writers, the checks of a length and of a level, and the conversions to the wire error |
| `serde` | the impls of `Tag`, `TagRef`, `ListRef`, `Compound` and `CompoundRef`, and the four names of the array forms |
| `lib` | `mod` lines and re-exports |

Three directions prevent a cycle. `writer` imports `tag`, `encoded_tag` and `view`, and none of them imports
`writer`. `tag` imports `view`,
because an encoded container lends a view. The function that makes a tree of an `EncodedTag` is thus `Tag::from_encoded`, and `encoded_tag` imports neither. `view` imports
`encoded_tag`, because a view holds an encoded tag. `encoded_tag` does not import `view`. Thus the function that
makes a view is `TagView::of`, and `same_value` is a function of `view`.



`nbt_serde/src` has 14 files.

| Files of `nbt_serde/src` | Content |
|---|---|
| `error` | the error of a read and the error of a write |
| `number` | the read of one number, `NumberDeserializer` with the conversion to the type that a visitor asks for, `nbt_flag` and `whole` |
| `nbt_array` | the kinds of an array, and the names by which a type asks for an array or for the bytes of a list |
| `single_pass` | the first reader, its error with no text and its skip |
| `exact` | the exact reader |
| `read` | the functions `from_*` for a packet, a file, a stream and a gzip file, and the choice between the two readers |
| `result_types` | `Slot`, `LongVec`, `Longs` and `List` |
| `tag_deserializer` | the reader of a tree |
| `fast_writer` | the fast pass of the write |
| `exact_writer` | the exact writer |
| `size_walk` | the serializer that only adds lengths |
| `probe` | the serializer that gives the kind of a value, and the error of size zero |
| `write` | the functions `write_*` and `overwrite_*`, the write of a gzip file and of a packet, `levels_of` and the write of a tree |
| `lib` | `mod` lines and re-exports |

`single_pass` and `exact` do not import each other, and only `read` imports both.

### The other wire crates

- **`mcrs_minecraft_wire`** gets no change from this RFD. It gives the traits, the sink and the error, and
  it knows no NBT. RFD 92 changes them and removes the ambient cell for nesting.
- **`mcrs_minecraft_snbt`** still parses to a tree and writes a tree. Its names change with the tree. The
  text `END` of an End tag goes away.
- **`mcrs_minecraft_nbt_path`** still selects in a tree and edits it. Its private use of `child_tags`
  becomes the methods of `Compound`. Its `Number` moves to `nbt`, because NBT-NUM-004 is a rule of NBT.

`nbt_path` gets these additions before 0.6.0:

- **`NbtPath::remove`** removes the selected tags from a tree and returns their number (LOOT-MOD-061). A
  container that becomes empty stays. A path that selects nothing gives 0.
- **`NbtPath::parse_text`** reads the path of a text with the two changes of TXT-SAV-018. The empty string is
  a path with no node, and one `.` can follow the last node. `FromStr` stays strict for a data pack.
- **A path with no node** selects the root (LOOT-MOD-048). Today it selects nothing, because the strict parse
  cannot make such a path. A get-or-create (LOOT-MOD-050) and `set` (LOOT-MOD-051) with no node fail and
  change nothing. `remove` with no node gives 0 and changes nothing.

The reader of a text calls `parse_text` for the field `nbt` and refuses a bad path, as TXT-SAV-017 says. An
absent `type` then selects the next content kind. The text keeps the string of the path, because `NbtPath`
has no `Display`. The parsers of `selector`, `entity` and `block` are not a part of this RFD.

`text` then depends on `nbt_path`, and through it on `snbt` and `unicode_names2`. This makes no cycle. The
insert into a list, the count of the matches and `Display` come later.

### The contact with the wire crate

RFD 92 rewrites the wire crate in the same release. Its steps 1 to 7 merge before step 3 of this RFD. Thus
the new types meet only the final traits, the final error and a wire crate with `no_std`. Steps 1 and 2
of this RFD do not depend on RFD 92. The input `&mut &'a [u8]` is the same in the two RFDs.

| Step of this RFD | Contact with RFD 92 |
|---|---|
| 3 | `NetworkTag` implements the final traits, and `ReadError` gets its map to the final error. |
| 4 | It deletes `read_wire`, which step 6 of RFD 92 gives the new error. |
| 6 | It deletes `encode_wire`, which step 5 of RFD 92 gives a sink. `write_network` takes its place, with a `Vec<u8>`. |
| 8 | It deletes the private adapter from `Sink` to `io::Write` and the `From` impl of the old error. RFD 92 proposes that its step 8 ends before this step. |

## The rewrite process

The rules here use the wall of `docs/clean-room.md` for our own old code.

1. `docs/spec/nbt.md` states the format, the strings, each limit and each guarantee of the table above. It is
   written and waits for its merge. A specification author adds the changes that this RFD names. The
   implementer does not decide a rule.
2. The behaviour tests move to the level of bytes: input bytes, then a value or an error. They name no
   item that a later step deletes, except in one helper of the test crate. A test of an order compares
   the bytes or `iter`, because `==` does not see an order after step 8.
3. The implementer of a step works from this RFD, from the specification and from the tests. The
   implementer does not open the old source file that the step replaces, also not in the history. The
   implementer can read each caller.
4. The brief names the files that are closed. The implementer deletes them unread when the last caller
   moves.
5. No person or agent opens the NBT code of Pumpkin, Valence or another project for this work.
6. The reviewer compares the new file with the deleted file, and with nothing else. The reviewer reports
   the same split into functions or the same private names, not the same constants.

The author of this RFD read the old files, so the author does not implement a step. The author of the
first prototype is the same, so its code is not in the repository and no step can use it. The prototype of the tree is
later code of this repository, and step 8 uses it.

## Migration

Each step is one pull request. Each step builds and passes its tests alone, and it deletes the old path
that it replaces. The lint counts do not rise.

| Step | Work | Deleted at the end | Before 0.6.0 |
|---|---|---|---|
| 1 | The merge of `nbt.md` with the changes of this RFD, the list of narrow typed fields with a decision for each, the tests over bytes from `nbt-binary.json` and from the serde table, and the benchmark with its first numbers | the tests that name internal items | yes |
| 2 | Exact widths in the serde read of a tag; `Held` for the three types that buffer | the read flag | yes |
| 2a | The generated inputs and the operations of section "The targets" in the benchmark of the repository, with the numbers of today on the pinned toolchain | nothing | yes |
| 3 | `EncodedTag`, `NetworkTag`, `Index` and `TagView`, `ascii_str`, with the attack of the deep walk as a benchmark input and a hop that changes one entry. The hops, `protocol_layout` and `text` use them. The callers of `Nbt` change | `WireNbt`, `WireString`, `split_wire_strings`, `Nbt` | yes |
| 4 | `Number`, and the serde reader over bytes with its two readers, `single_pass` and `exact`, and the result types. `anvil`, `save`, the templates and `item_shape_codec` use it | the reader over `Read + Seek`, `read_wire`, `NumberTag`, the second `Number`, the read half of the gzip functions | yes |
| 5 | The budget as an argument, the two borrowed packets with their queue, the marker `charge_nbt`, and each tree read through `Tag::from_encoded` | the low-level reader, the ambient budget, the default of `item_stack_wire`, the other `split_wire` functions, `positive_zero_in_place` | yes |
| 5a | The input `mixed` in the benchmark, with the numbers of the writer of today | nothing | yes |
| 6 | The writer, one serde writer, `levels_of` and the check of the output length. The present test of a warm write stays unchanged and counts 0 allocations | the two other serializers, the depth serializer, the array functions, the write half of the gzip functions | yes |
| 7 | On the tree of today: `TagRef`, `TextRef`, `ListRef`, `CompoundRef`, the type `List` and each method of section "The public API" in all crates that name a tree. The enum of the view gets the name `Content` | public `child_tags`, the `put` methods, the typed getters of a number and a text, `Vec<NbtTag>` in a variant, a `&NbtTag` from a lookup | yes |
| 8 | The two forms of a container, the tree checks of the first pass, the tables, `TagString`, the bulk build, and the equality without order; no End in a tree. The new names in all crates | the old tree, `TagRef::End`, `from_tag_ref`, `eq_unordered`, `fold_duplicate_keys`, `WriteAdaptor`, the id constants, three dependencies | yes |
| 9 | The features, `no_std`, the README files and the pages of `docs-site` | nothing | yes |
| 10 | The component quota in the two readers and the writer of `item_shape` and `item_shape_codec` | nothing | yes |
| 11 | `remove`, `parse_text` and the path with no node in `nbt_path`; the check of the path in `text` | nothing | yes |
| 12 | `same_value` and `Compare`; `item_shape` and the unknown components of `item_stack` compare with it | the compare in `item_shape` | yes |
| 13 | No work. An encoded `Compound` of step 8 owns the bytes of a value that rests | nothing | yes |
| 14 | Borrowed palette names and block entities in the read of a chunk | the owned copies in `anvil` | no |
| 15 | Packets that carry an encoded tag in place of an owned compound | the tree in the block entity packets | no |

**The callers of `Nbt`.** The type `Nbt` has two callers in production: the template reader of
`worldgen_feature` and the entity reader of `worldgen_template_place`. Each one writes a compound to bytes
and reads a value from them. In step 3 they use `from_compound`, which exists today.

The two gzip functions
of `nbt_serde` also use `Nbt`. In step 3 the read half uses `read_file` and `to_tag`, and the write half
writes the header itself until step 6. `mcrs_minecraft_probe` and the example `inventory_save_viewer` do not
name `Nbt`. They call the gzip function that reads, so they follow it in step 4. The tests that name `Nbt`
follow in step 3.

**The targets.** Steps 3, 4, 6 and 8 each have rows in section "The targets". The pull request of such a step gives
the two ratios of each of its rows. The rule for a miss is in that section. The rule of 5 percent against the step
before it also applies.

**The inputs.** Step 2a comes before step 3. It adds `compounds`, `longs`, `unicode`, a chunk of 12 KB and a chunk
of 168 KB to `nbt_serde/benches/nbt.rs`. A function of the benchmark generates each of them, so no file of a game
or of another project comes into the repository. The step measures the code of today again.

**The mixed input.** Step 5a adds `mixed` before step 6 changes the writer. It has 1024 texts, and the `extra` of
each one holds a string and a styled part. It also has one List of 4096 Ints and one String at its end.

**The callers and the index.** A hop, the region reader of `anvil` and the client reader do not own an index. The
worker or the system that runs them lends one. `RawText::to_text` and other cold calls make an index and drop it.
A packet type never holds an index, so no packet changes for it.

**The files.** Old files and new files are together in `nbt/src` from step 3 to step 8, and the limit of 15
applies in each step. The crate has 10 files today, and step 2 leaves 9. Step 3 adds six files, puts `kind`
in the place of `tag_id`, and deletes `nbt`. The result is 14. Step 4 adds `number`, step 5 deletes one file,
and step 6 adds `writer`. Step 8 ends at 15. The id constants stay in `kind` until step 8.

**The order.** Step 13 has no work of its own. Step 3 needs steps 1 to 7 of RFD 92. Step 5 needs step 4, because the serde reader is the last
user of the low-level reader.

**Steps 7 and 8.** Step 7 changes the callers and keeps the tree of today. Step 8 changes the tree and keeps the logic
of the callers. For this, step 7 must give these results on the tree of today:

1. `get` and `iter` give a `TagRef` by value. Each variant holds a reference to the node of today.
2. A function that only reads takes a `TagRef<'_>`, a `ListRef<'_>` or a `CompoundRef<'_>`. A `&NbtTag` stays only where
   the caller owns the tag.
3. A `match` on the result of a read names `TagRef`. A `match` on an owned or a mutable tag names `NbtTag`.
4. The variant `List` holds the type `List`, with a private `Vec`. An index `list[i]` becomes `list.get(i)`.
5. An array is behind `IntArray` or `LongArray`. No caller takes a `&[i64]` from a tree. It uses `iter`.
6. A text of a read is a `TextRef`. A caller that keeps it calls `as_str`.
7. `TagString` is in use, over a `String`. The type of an owned text thus does not change in step 8.
8. No caller reads `child_tags` or makes an `NbtCompound` with a field. `insert`, `FromIterator` and `Extend` replace it.
9. A write of a tree and a read of a tree go through the methods of the tree.

Then step 8 changes the inside of the types, and a tool renames `NbtTag` and `NbtCompound`. Its one change of
behaviour is the equality. These examples show the work of step 7:

| Today | After step 7 |
|---|---|
| `for (name, child) in &mut hover.child_tags` | `for (name, child) in hover.iter_mut()` |
| `nbt.child_tags.retain(\|(key, _)\| key != "Items")` | `nbt.retain(\|key, _\| key != "Items")` |
| `for (key, tag) in &root.child_tags { match tag { NbtTag::Int(v) => .. } }` | `for (key, tag) in root.iter() { match tag { TagRef::Int(v) => .. } }` |

About 68 crates name a tree outside its own crates, and 32 of them match on a List or a compound. Step 7 thus is the
large step, and it has this order. Each part is one pull request:

1. The types and the methods in `nbt`, with the old items beside them.
2. The wire crates and the hops.
3. The data crates and the rules crates.
4. The engine, the vanilla crates, the client and the tools. This part deletes the old items.

Step 8 has this order in one pull request: the first pass with the tree checks, the block with its reads, the edits, the
write, the equality and the hash, and then the rename. The random test comes with the block.

Step 10 needs step 6. Step 11 needs step 8. Step 12 needs step 10, because the quota also refuses a malformed
string before a compare. Steps 10 and 11 can run at the same time. Step 9 can merge at each point after
step 8.

Steps 1 to 12 come before 0.6.0. Steps 1 to 9 remove or rename public items. Steps 10 to 12 change what the
public readers refuse and which components are equal. Steps 14 and 15 only add to the two crates, so they can
follow in 0.6.x. They change public items of `anvil`, of `block_entity` and of the packet crates. Such a
change needs a new 0.x version if that crate is published by then.

### The conditions of each step

A step passes only when its conditions are true. Its pull request reports each number. "Vectorised" means that the
disassembly of the release build shows a vector instruction for the byte swap. The bytes of a stack frame come from
the same disassembly. An allocation count uses a warm buffer. The rows do not repeat a rule of another section.

| Step | Condition |
|---|---|
| 3 to 8 | A recursive function that builds or writes a tree handles each leaf kind in a separate function. Its frame has at most 400 bytes for each level in a read of a tree and 128 in a write of a tree. For each other recursive function, the pull request states the bytes. |
| 3 to 8 | `Tag::kind` is one load, with no jump table and no `unsafe`. |
| 3 | `TagView::read` checks the bytes and fills the index in one walk. |
| 3 | An index of a view read records nothing about the keys. `get` gives the last value for the key. |
| 4 | The const parameter of the pass selects the bit "no key repeats". Only the serde read sets it. |
| 3 | The first pass is one loop with one `match` on the kind byte for each tag. It has no recursion, except the one call for a container below level 16. |
| 3 | The first pass keeps the open containers in an array on the machine stack, and does not allocate for them. The array has 16 words, because the time to clear 512 words is more than the check of one long array. A container below level 16 goes through one call of the same loop with 512 words. |
| 3 | A List of Strings and a List of arrays have their own loops. |
| 3 | The entries of a compound have their own loop. Only a child List or compound leaves it. |
| 3 | A length of a key or a String below 256 comes from its low byte alone. The position of the next tag depends on this length, so each cycle of the load delays each later tag. A longer length goes through a cold call, which keeps the compiler from a merge of the two paths. |
| 3 | A read with an unlimited budget does not count the bytes and the tags. |
| 3 | The first pass makes the byte charge from the number of bytes that it read and a correction for Strings, arrays and Lists. |
| 3 | A List adds its number of elements to the tags before its first element. A test reads a List of empty compounds above the budget and shows that the index does not grow past the budget. |
| 3 | The pass counts the deepest level only for `levels`. |
| 3 | A hop scans first. It builds a tree only when a rule marks the value. A field that no rule changes keeps its original bytes. |
| 3 | A read of an Int array or a Long array makes one exact reservation and is vectorised. |
| 3 | An owned string costs at most one allocation, also when it needs a decode. |
| 3 | The test for a wrapper reads only the first key of an element when that key is not empty. |
| 4 | A numeric array reaches the visitor as one slice. The packed longs of a section go into one boxed slice of the exact size, in one vectorised pass. The light bytes are copied one time. |
| 4 | The text of a palette goes into one arena for each section, with no string for each name. This includes a text that needs a decode. |
| 4 | An ignored field, a key and the name of an enum variant allocate nothing when section "Strings" borrows their text. |
| 4 | The second read of a chunk, which reads only the version, runs only after an error. |
| 5 | The change of `-0.0` allocates nothing. Bytes with no float are copied in one step for each run. |
| 6 | A write of an Int array or a Long array makes one reservation and is vectorised. An array newtype of serde with a known length makes one reservation also. |
| 6 | The depth check of a saved stack does not count the levels of a value under 960 bytes, which is too short for the limit. |
| 6 | The writer of a text finds with one search of the bytes if it needs the form with a list. It does this before it builds a tree. |
| 6 | `to_tag` uses one temporary buffer. |
| 7 | Each result of the list in section "Steps 7 and 8" is true, and no crate outside `nbt` names a field of a tree. |
| 8 | `Tag` has at most 32 bytes. `heap_bytes` counts the full block of an encoded container and 0 for a text in place. |
| 8 | A read of a tree allocates one time when no key repeats. The index of the caller is warm. |
| 8 | A write of an encoded container has no loop over its entries. |
| 8 | A lookup of a key compares the length and the bytes, with no test for ASCII. A clone of an encoded container is one copy. |
| 8 | The checks and the tables of a tree are behind a const parameter, and the rows of step 3 do not change. |
| 8 | A test makes a compound with many keys that collide in the mask. The time of its read stays near `n log n`. |
| 8 | The check of an SNBT text builds no tree. The parser finds a repeated key before it makes a string for it. |
| 11 | A selection of a path gives references and clones nothing. A create operation makes a tag only when it is absent. A node with a name costs one scan. |

## Evidence

Each count uses `mcrs_test_alloc`. Each buffer of a caller is warm.

| Case | Allocations that pass |
|---|---|
| `NetworkTag::read` of each fixture, valid or not | 0 |
| `TagView::read` of each valid fixture, with a warm index | 0 |
| A walk over each entry and each array of a chunk, with plain strings | 0 |
| `CompoundView::get` with a present key and an absent key | 0 |
| serde read of a struct with borrowed fields | 0 |
| `write_network` for a list with one kind | 0 |
| `write_network` for a value with mixed lists and wrappers, for each number and depth of them | 0 |
| `levels_of` a typed value | 0 |
| `from_tag` for a text into a `String`; the tree has no block of its own for the text to move | 1 |
| `rename_keys` of a compound with at most 16 entries and short new keys | 0 |
| `unite_repeated_keys` of at most 16 entries, and of more entries | 0, and 1 |
| serde write of 4096 compounds with three fields | 0 |
| `to_tag` of 4096 compounds with three fields and short strings | 4098 at most |
| serde read of a struct with a repeated field, from bytes | 0 |
| `component_charge_fits` of each fixture, if stage 3 does not run | 0 |
| `component_charge_fits` with stage 3 | 1, and the growth of one buffer |
| `same_value` of two tags with the same bytes | 0 |
| `same_value` of two other tags with the same order of keys and no difference | 0 |
| `same_value` of two other tags, with a warm `Compare` | 0 |
| `Decode` of each serverbound packet with NBT | 0 |
| `==` of two compounds with the same order, and `Hash` | 0 |
| `Tag::write` into a buffer with capacity | 0 |
| A declared length of `i32::MAX` with no data, through each reader | 0 |
| A string that section "Strings" does not borrow | 1 for each `to_str` |

The fixture `nbt-binary.json` gives the expected result for the groups `network`, `saved`, `numbers`,
`sequences` and `comparisons`. A charge `c` of the group `network` is pinned by two calls:
`component_charge_fits(c)` is true and `component_charge_fits(c - 1)` is false.

A differential test writes random trees with the tree writer and with the streaming writer. The bytes must be
equal. The trees hold these values:

- mixed lists inside mixed lists;
- wrapper-shaped compounds, also with repeated empty keys, written and copied;
- copied values, and copied empty Lists with the kind bytes `83`, `8a` and `FF`;
- copied Byte arrays whose bytes are equal to a record of the same output.

A test of the index puts an empty List before a container in the same compound. The bytes of the two cases are
`09 00 00000000` and `09 ff 00000000`. The view of the container must give the same value as the tree.

The test of the writers also puts a failed element, entry and key before and after each good one,
and ignores the error.

The fixture `nbt-depth.json` runs through each reader: `read`, `read_file`, a serde read that keeps the deep
field, one that skips it, `from_tag`, `to_tag` and `Tag::write`. Its columns `network`, `saved` and
`saved_skipped` have the same result in each case. `levels` must give the column `deepest_level`.

A new benchmark, `nbt_serde/benches/nbt.rs`, runs with step 1 on the old code and after each step. It
measures the split, a read of one key, a full tree, a serde read and a serde write. Its inputs are a
chunk with full terrain, a stack in a hover event and a list with 512 levels. The later steps add these inputs:

- Step 4 adds a struct with a repeated field at each level.
- Step 6 adds two inputs of the writer. One is 512 nested lists whose second element has another kind.
  The other is the same value with wrapper-shaped compounds.
- Step 8 adds `==` and `Hash` of a compound with 4096 entries. The orders are the same, the reverse, and the
  same with a difference in the last entry.
- Step 10 adds a component just below the quota with a repeated key.
- Step 12 adds the compare of two components with 4096 entries in the reverse order.

Three benchmarks of today show the effect on a user: `decode_region` of `anvil`, `codecs` of
`item_stack_hash` and `route` of `protocol_translation`. The pull request of steps 3 to 8 records them
before and after. A median that is more than 5 percent slower stops the step until the cause is known.
RFD 92 uses the same threshold. `decode_region` also measures the pass over the keys of each struct.

### The targets

A target is a ratio of two times from the same run on the same machine. Thus it needs no particular machine. A
ratio also changes with the processor, but much less than a time. Each step has two limits:

1. **Against the split.** The time of a row is divided by the time of `split` at the base commit, which is the last
   commit before step 3. The run builds the base and the step. The base does not change, so a faster check does not
   make another row a miss. The table below gives this limit. For the index, a second limit is against `check`.
2. **Against the fastest other library.** The time of a row is divided by the time of the fastest other library for
   the same operation and input. The limit is 1.0 for each row. This limit is the aim of the design.

The benchmark is `nbt_serde/benches/nbt.rs`, and a row takes the best of five rounds. The build uses `opt-level` 3,
fat LTO, one codegen unit and the system allocator. The first limit uses the toolchain that the repository pins. All
sides of one run use one toolchain.

**The rule for a miss.** A row above one of its limits stops the step until the cause is known. The owner of the
design then changes the limit of that row or the design in this RFD, with the reason. No step merges with an open
miss.

**The comparison.** The numbers of the libraries come from a crate outside the workspace, which uses only their
public API. No one opened the source of a library for it. No library becomes a dependency of the workspace, also
not for a benchmark. A person runs the comparison by hand on the machine of the first limit, for each of the steps
3, 4, 6 and 8. The pull request gives the result, and the last run before 0.6.0 goes into this section. The
comparison did not run on that machine yet, so the second limit has numbers only from the M4 Max.

The inputs are these:

- `terrain`: a generated chunk of 24 sections, 168 KB;
- `chunk`: a small chunk, 12 KB;
- `compounds`: a list of 4096 compounds with three fields, 188 KB;
- `deep`: 512 levels, 2.6 KB;
- `longs`: one array of 65536 numbers;
- `unicode`: keys and strings outside ASCII, 20 KB;
- `mixed`: the mixed lists of step 5a.

"Today" is the base commit on the stand, a machine with an x86-64 EPYC processor. It is the best of five rounds.
"Today" of the first pass is `split`. "Today" of the deep field is `read_field`, a serde read. "Today" of the hop and
of the write back is `read_write`, because this code does at least that work.

| Operation | Row | Input | Today | Today / split | Target / split | Step |
|---|---|---|---|---|---|---|
| First pass, no index | `check` | terrain | 11.9 µs | 1.00 | 0.55 | 3 |
| | | chunk | 2.8 µs | 1.00 | 0.55 | 3 |
| | | compounds | 102 µs | 1.00 | 0.50 | 3 |
| | | deep | 3.0 µs | 1.00 | 0.75 | 3 |
| Read and walk, each string as text | `view_walk` | terrain | 199 µs | 16.62 | 3.6 | 3 |
| | | chunk | 28.2 µs | 10.10 | 2.1 | 3 |
| | | compounds | 1128 µs | 11.07 | 1.8 | 3 |
| | | deep | 18.3 µs | 6.13 | 2.3 | 3 |
| Read one deep field | `view_field` | terrain | 12.6 µs | 1.05 | 0.62 | 3 |
| | | chunk | 3.0 µs | 1.08 | 0.80 | 3 |
| Read and write back | `write_borrowed` | terrain | 227 µs | 19.03 | 0.80 | 3 |
| | | chunk | 33.3 µs | 11.96 | 0.67 | 3 |
| | | compounds | 1337 µs | 13.12 | 0.51 | 3 |
| A hop that changes one entry | `hop_one_entry` | terrain | 227 µs | 19.03 | 1.6 | 6 |
| | | chunk | 33.3 µs | 11.96 | 1.4 | 6 |
| serde read, borrowed strings | step 4 adds it | terrain | none | none | 2.8 | 4 |
| | | chunk | none | none | 2.7 | 4 |
| | | compounds | none | none | 2.6 | 4 |
| serde read, owned strings | `serde_read` | terrain | 489 µs | 40.89 | 4.8 | 4 |
| | | chunk | 44.8 µs | 16.08 | 3.1 | 4 |
| | | compounds | 622 µs | 6.11 | 3.7 | 4 |
| serde write | `serde_write` | terrain | 84.6 µs | 7.08 | 2.0 | 6 |
| | | chunk | 8.8 µs | 3.16 | 0.77 | 6 |
| | | compounds | 199 µs | 1.95 | 1.2 | 6 |
| | | mixed | step 5a | step 5a | not above today | 6 |

The index has a limit against `check` of the same run, for the row `index`: 1.05 on `terrain`, 1.2 on `chunk`, and
1.35 on `compounds` and `deep`. The tree of `longs` has a limit against `tree` of the base, which takes 64.5 µs:
0.27. Its split takes 14 ns, so a ratio to it has no meaning. The copy of a borrowed value has no row of its own.
Only the second limit covers it.

**The tree.** Step 8 has its own limits, because the design makes the time of a tree independent of its nodes. The first
limit is a ratio to the tree of today in the same run. The second limit is a ratio to `na_nbt`, the fastest tree. The
column "Reached" has the ratios of the prototype on a Zen 4 with x86-64-v3 and the system allocator. `item` is a stack of
197 bytes. "Read" includes the drop. "Ten edits" includes the write. A lookup has two or three steps.

| Operation | Limit to today: terrain, chunk, compounds, item | Limit to `na_nbt` | Reached: terrain, chunk, compounds, item |
|---|---|---|---|
| Read | 0.10, 0.11, 0.08, 0.21 | 1.0 | 0.26, 0.29, 0.36, 0.91 |
| Write | 0.17, 0.05, 0.02, 0.05 | 1.0 | 0.55, 0.10, 0.06, 0.18 |
| Clone and drop | 0.11, 0.02, 0.01, 0.15 | 1.0 | 0.12, 0.03, 0.02, 0.29 |
| Ten edits | 0.35, 0.50, 0.04, 0.95 | 1.0 | 0.87, 0.98, 0.12, **1.56** |
| Lookup with `get` | no limit | 1.0 | **1.24**, **1.08**, **2.05**, **1.62** |
| Lookup with `get_list` and `get_compound` | no limit | 1.0 | **1.04**, 0.85, **1.54**, **1.25** |

The bold numbers are misses. An encoded compound is parsed at each lookup, and the reads of memory depend on each
other. The miss is 1 to 13 ns for a path. A lookup of the tree of today takes 8 to 10 ns, and a path here takes 18 to
33 ns. One read of `chunk` saves the time of about 700 such paths. The ten edits of `item` make one compound owned and
put five new keys into a small one. The step merges with these misses only when the owner accepts them.

A block of more than 128 KB has a cost with the allocator of glibc. The allocator gets new pages for each block, and
the first touch of the pages takes longer than the read. A caller that holds many such trees pays this. The server uses
jemalloc on Linux, where the ratio of this case to `na_nbt` is 0.49. The row "Read" has no such effect.

The step also measures `deep`, `longs`, `mixed` and `unicode` against the tree of today, with the limit 1.0.

**The source of the first limit.** Most limits are the ratios of the prototype on an Apple M4 Max, with about 10
percent added. Four limits are lower, because the stand already shows a better ratio: `check` and the two tree rows of
`deep`, and the write back of `terrain`. Each limit is provisional until the pull request of its step has the row from
the stand. The limits of the serde rows are the least certain. Today is 41 times the split on `terrain` on the stand,
and it was 8 times the split on the M4 Max, with another chunk and another commit.

**The step 3 code on the stand.** The first code of step 3 has these ratios:

| Input | `check` / split | `index` / `check` | `view_walk` / split | `view_field` / split | `write_borrowed` / split |
|---|---|---|---|---|---|
| terrain | 0.65 | 1.96 | 3.8 | 1.28 | 0.90 |
| chunk | 0.62 | 1.82 | 3.3 | 1.17 | 0.73 |
| compounds | 0.59 | 1.85 | 3.5 | none | 0.62 |
| deep | 0.74 | 1.53 | 4.0 | none | 0.75 |

`index` checks and fills in one walk, so a second walk is not the cause. The cost follows the bytes of the keys:

- `unicode` has a ratio of 1.07. Its first key is not ASCII, so the code calculates no place after it.
- `deep` has no key. Its entries cost about 2.3 ns for each container, on the stand and in the
  prototype on the M4 Max.
- `compounds` costs 4.1 ns more for each key, and that includes its containers. The prototype needed 0.9 ns on the
  M4 Max.

That code calculates the place from each byte of the key, and each byte waits for the multiplication of the byte
before it. The prototype used the place of section "The borrowed view", which has one load and one multiplication.
Section "The conditions of each step" has the other differences as conditions of step 3. No profile confirms this
cause yet. The stand must measure the change.

**The evidence of the M4 Max.** The next table has times, and no step compares with it. "Prototype" is throwaway code
with no `unsafe`, measured with the pinned toolchain. "Best library" and "Today" come from the comparison, which used
a nightly compiler of 2026-12-25, because `simdnbt` does not build with the pinned one. That `chunk` came from a game
server.

The nine rows with `ascii_str` in the column "Prototype" have two numbers. The first is measured and has no
`unsafe`. The second is an estimate: it takes away 4 ns for each string that the row converts.

| Operation | Input | Best library | Today | Prototype |
|---|---|---|---|---|
| First pass, no index | terrain | `na_nbt` 1.67 µs | 3.88 µs | 1.86 µs |
| | chunk | `na_nbt` 0.50 µs | 1.37 µs | 0.70 µs |
| | compounds | `na_nbt` 28.8 µs | 79.7 µs | 34.5 µs |
| | deep | `na_nbt` 2.62 µs | 4.86 µs | 3.64 µs |
| First pass with the index | terrain | `na_nbt` 1.67 µs | none | 1.94 µs |
| | chunk | `na_nbt` 0.50 µs | none | 0.84 µs |
| | compounds | `na_nbt` 28.8 µs | none | 45.9 µs |
| | deep | `na_nbt` 2.62 µs | none | 4.81 µs |
| Read and walk, each string as text | terrain | `na_nbt` 10.0 µs | 57.5 µs | 15.6 µs; `ascii_str` 12.6 µs |
| | chunk | `na_nbt` 1.48 µs | 13.8 µs | 3.37 µs; `ascii_str` 2.6 µs |
| | compounds | `na_nbt` 64.5 µs | 884 µs | 190 µs; `ascii_str` 125 µs |
| | deep | `na_nbt` 6.60 µs | 44.3 µs | 9.98 µs |
| Read one deep field | terrain | `na_nbt` 1.67 µs | 17.0 µs | 2.15 µs |
| | chunk | `na_nbt` 0.52 µs | 4.06 µs | 1.00 µs |
| Write a borrowed value | terrain | `na_nbt` 4.81 µs | 19.6 µs | 2.16 µs |
| | chunk | `na_nbt` 0.27 µs | 3.77 µs | 0.14 µs |
| | compounds | `na_nbt` 5.39 µs | 193 µs | 2.34 µs |
| | deep | `na_nbt` 62 ns | 8.12 µs | 29 ns |
| Read and write back | terrain | `na_nbt` 6.47 µs | 69.7 µs | 3.88 µs |
| | chunk | `na_nbt` 0.75 µs | 17.3 µs | 0.82 µs |
| | compounds | `na_nbt` 34.4 µs | 1070 µs | 36.6 µs |
| A hop that changes one entry | terrain | not measured | 69.7 µs | 5.79 µs |
| | chunk | not measured | 17.3 µs | 1.74 µs |
| serde read, borrowed strings | terrain | `na_nbt` 7.98 µs | none | 11.6 µs; `ascii_str` 10.1 µs |
| | chunk | `na_nbt` 1.55 µs | none | 3.67 µs; `ascii_str` 3.4 µs |
| | compounds | `na_nbt` 78.2 µs | none | 205 to 216 µs; `ascii_str` 189 µs |
| serde read, owned strings | terrain | `na_nbt` 12.9 µs | 32.6 µs | 18.3 µs; `ascii_str` 16.8 µs |
| | chunk | `na_nbt` 1.90 µs | 5.07 µs | 4.18 µs; `ascii_str` 3.9 µs |
| | compounds | `na_nbt` 117 µs | 374 µs | 284 µs; `ascii_str` 268 µs |
| serde write | terrain | `nbtx` 4.60 µs | 53.0 µs | 7.20 µs |
| | chunk | `na_nbt` 0.43 µs | 7.75 µs | 0.94 µs |
| | compounds | `na_nbt` 32.9 µs | 800 µs | 86.1 µs |
| Read a tree | terrain | `na_nbt` 16.3 µs | 49.1 µs | 19.4 µs |
| | chunk | `na_nbt` 4.01 µs | 13.3 µs | 5.63 µs |
| | compounds | `na_nbt` 164 µs | 857 µs | 273 µs |
| | deep | `na_nbt` 17.8 µs | 38.4 µs | 26.1 µs |
| | longs | `na_nbt` 6.46 µs | 37.5 µs | 7.9 to 9.1 µs |
| | unicode | `na_nbt` 9.43 µs | 39.9 µs | 38.7 µs |
| Write a tree | terrain | `na_nbt` 5.65 µs | 19.6 µs | 8.48 µs |
| | chunk | `na_nbt` 0.97 µs | 3.77 µs | 1.68 µs |
| | compounds | `na_nbt` 38.8 µs | 193 µs | 96.2 µs |
| | deep | `azalea-nbt` 4.31 µs | 8.12 µs | 5.93 µs |

"Today" of the hop is a read to a tree and a write of it, because a hop over a tree does at least this.

The toolchain changes some rows. The newer compiler reads `compounds` through serde with borrowed strings in 185
to 188 µs, and the pinned one needs 205 to 216 µs. A single run of the serde rows moved by up to 20 percent on a
loaded machine. The numbers of the table are the best of repeated runs.

**Where the prototype was better.** On the M4 Max, a write of a borrowed value was 1.9 to 2.3 times as fast as
`na_nbt`. Read and write back was better on `terrain`. The first pass was better than each library except `na_nbt`,
with one exception: `soulshale-nbt` skips `deep` in 2.83 µs. Each row was better than the code of today.

**Where the prototype was behind `na_nbt`.** `na_nbt` has no limit for the depth and no budget, and it accepts invalid
UTF-8. Input with 100000 levels overflows its stack in a walk and in a read to a tree. The design keeps its
checks, and its one `unsafe` block removes only a check of ASCII bytes. No measurement shows that the design can
reach 1.0 with these checks. Each factor is a miss of the second limit until a step removes it or the owner accepts
it in this RFD. Those of the walk and of the serde read use the estimates:

| Operation | Factor to `na_nbt` | Reason |
|---|---|---|
| First pass, no index | 1.1 to 1.4 | the depth, the charge and checked slices |
| First pass with the index | 1.2 to 1.8 | the same, the entries and the bit for a repeated key |
| Read one deep field | 1.3 to 1.9 | the first pass |
| Read and walk | 1.3 to 1.9, estimate | a test for ASCII for each string; without text, `compounds` takes 86 µs |
| Read, write, clone and drop a tree | below 1.0 | a tree is one block, see the table of the tree |
| serde read | 1.3 to 2.4, estimate | the first pass, and a test for ASCII for each string |
| serde write | 1.5 to 2.6 | a check of the capacity for each write, and the rules for lists |

**Where the prototype was behind another library also.** These rows are not a win, and the design does not hide them:

- the walk of `compounds`: `simdnbt` 119 µs, which gives raw bytes and no text, near the estimate of 125 µs;
- the walk of `unicode`: `valence_nbt` 18.1 µs, the prototype 26 µs;
- the tree of `deep`: `azalea-nbt` 21.5 µs; the tree of `longs`: `soulshale-nbt` 6.7 µs;
- the tree of `unicode`: `simdnbt` 11.1 µs, which keeps raw bytes, and `azalea-nbt` 33 µs;
- the write of a tree: `azalea-nbt` 7.2 µs on `terrain`, 1.1 µs on `chunk` and 57 µs on `compounds`;
- the serde read of `chunk`: `fastnbt` 2.96 µs with borrowed strings and 3.48 µs with owned strings;
- the serde read of `compounds`: `quartz_nbt` 160 µs with borrowed strings, `fastnbt` 254 µs with owned strings;
- the serde write of `terrain` and `chunk`: `nbtx` 4.6 µs and 0.61 µs, and of `compounds` 81 µs.

The tree of `compounds` is equal to that of `azalea-nbt`, 273 µs with the same toolchain.

**The size of the index.** `terrain` needs 1152 bytes, `chunk` 1024, `deep` 4096 and `compounds` 32784.
`na_nbt` uses 55968 bytes for `terrain` and 62816 for `compounds`.

### The prototypes

**The first prototype.** A crate outside the repository, with no `unsafe` and with serde 1.0.228, compiled these
parts: the check, the views, the writer core, both serde directions, the two sources and the marker of the
packet table. It is deleted. It showed these facts:

- The serde state types hold the open writers with no `dyn` and no `unsafe`.
- 20 000 random trees gave the same bytes from the streaming writer and from a plain walk.
- The random trees held the values and the failed calls of the differential test above. The test failed when
  the records did not move with a wrapper-shaped compound.
- The four kinds of misuse did not compile: a container without `close`, two values in one place, and a
  `Written` that enters or leaves its closure.
- `09 8a 00000000` as the first element of a mixed list gave the right bytes.
- The levels 512 and 513, the late wrapper, the copy of a raw key, the repeated fields and the three stages of
  the component charge gave the results of this RFD.
- A `flatten`, an internal tag and a double alias reported a duplicate field.

**The second prototype.** A second crate, also with no `unsafe`, gave the numbers of section "The targets". It
had the first pass, the views with and without an index, the tree with three string types and the first writer.
Its serde reader used the index and the bit for a repeated key, with the exact pass when the bit is set.
Its walks and its written sizes agreed with those of the public libraries. It is deleted also.

## Alternatives

- **Change the present code file by file.** It keeps the split into functions of the old code. It then
  is a rename and not an original work.
- **Only a borrowed form, with no tree.** An edit in bytes moves the rest of the buffer and changes each
  length. 37 crates edit, most of them on paths with no time limit.
- **One buffer of bytes as the only owned form.** It has the same defect for an edit. It is right for a
  value that rests, and an encoded `Compound` is that case.
- **A tree with borrowed strings.** It removes the copies of the strings only. It allocates for each list
  and compound, and it gives a third form.
- **No index.** The first version of this design had none. A walk then costs the depth times the tags. One walk
  of `deep` takes 928 µs in place of 9.9 µs, and a hostile packet costs 0.5 s. One deep field of `terrain` takes
  5.4 µs in place of 2.0 µs.
- **An index only for a caller that reads many fields.** The views then exist two times, and the slow one is
  the simple one. A caller does not know that its input is hostile. One view with an index costs one argument.
- **An index of all tags.** It adds an entry for each number and string, and their first bytes already give
  their end.
- **The levels in the index.** A copy of one entry then needs no pass. It saves 1.8 µs for a chunk of 168 KB, and
  each indexed pass pays for it.
- **A second method that gives the bytes and no view.** A hop then does two passes, or the API has two reads.
  `TagView::read` gives both.
- **An index inside the encoded tag.** Each `Decode` then allocates, and a packet that nobody reads pays for it.
- **One index form for each reader.** With the bit, the instruction counts of the indexed pass are 1.65 to 1.85
  times the counts of the check on `terrain` and `compounds`, and 1.2 times without it. Without the bit, the
  prototype read `compounds` through serde in 266 µs, and in 185 µs with it. So neither form serves both.
- **A tree with `String`.** The read of `compounds` takes 507 µs and 20483 allocations.
- **`compact_str` for the tree.** It read `compounds` in 398 µs, our type in 266 µs. It also adds a dependency.
- **`smol_str` for the tree.** Its long strings have shared ownership, which the rules forbid.
- **A tree that keeps raw bytes.** It wins the row `unicode`. Each reader of the tree must then decode a string
  and handle a malformed one.
- **An output buffer with zeros at its end.** The write of a tree then takes 60 to 69 µs on `compounds`.
  It is slower on arrays and on `unicode`.
- **A check of the strings in the first pass.** Section "Strings" gives the reasons.
- **No `unsafe` at all.** Each short string then costs about 4 ns more, and the walk of `compounds` stays at 2.9
  times `na_nbt`. The first version had this rule, and the owner reversed it.
- **`from_utf8_unchecked` with no test in the same function.** It needs a promise that another place keeps, for
  example the first pass or a flag of `TagString`. A mistake there is then undefined behaviour.
- **The ASCII type of the standard library.** It makes the same conversion with no `unsafe` of ours. It needs an
  unstable feature, so a user of a stable compiler could not build the crate. When it is stable, it replaces the
  block in `ascii_str`.
- **A view with no first pass that returns an error at each step.** Each caller then handles an error at
  each access, and a caller can act on the first half of a bad value.
- **One pass for the check and the serde read.** It saves one walk, but it puts the depth, the lengths and
  the charge into the serde reader also. `decode_region` decides if this comes back.
- **A trait over the view and the tree.** Each function has one source today. A trait with no function
  that needs it breaks the rule of RFD 51.
- **An equality that depends on the order, with a second method that does not.** Each caller must then choose,
  and the wrong choice is silent.
- **A lookup by key with no sort.** It never allocates, but it is quadratic for a large compound in another
  order.
- **One charge for the budget and the component quota.** The two specifications give different tables. One
  of the two limits would then be wrong.
- **A budget inside the reader of `Decode`.** It changes the signature of each packet for two packets.
- **A list in the dispatcher of the packets that charge NBT.** A new packet can miss the list, and the list
  needs a type that hides the packet. The marker is in the row that each new packet needs already.
- **A separate serde writer.** It has the open states that serde needs, but it is a second copy of the rules
  for lists and wrappers.
- **A mark for a mixed list in the buffer.** A pass that searches for it can take a copied empty List for a mark. The
  chain of records has no search.
- **A list of records outside the buffer.** It allocates for the first mixed list. A few records in the root state
  move this cost to a larger number of lists, and the code then has two forms of storage. A list that the caller
  lends adds an argument to each root function.
- **A list that gets its wrappers at once.** Each level of mixed lists then moves the bytes again.
- **A list that knows its kind before the first element.** The caller must then say if a list is mixed. serde
  cannot say it.
- **A component charge that counts each entry as a new key.** NBT-SKIP-002 permits it. The server then
  refuses a component that the client can hold, and the two processes disagree at the limit.
- **One crate.** A proxy or `snbt` then builds `flate2` and the serde format, or a feature hides a
  whole format.
- **Another crate from crates.io.** It ends the work, but the owner wants the code of the project. It also
  has no quota of `nbt-quota.md`.

## Objections

A second agent, which did not write the design, raised objections 1 to 17. The author checked each one
against the code and accepted all of them, with the corrections in the table.

| # | Objection | Answer |
|---|---|---|
| 1 | The state of a serde sequence lives until `end`, and the kind of an element is not known before. A writer with closures only cannot carry it. | An open form is the core, and the closures call it. The brand of `Written` keeps misuse a compile error. Section "The writer" |
| 2 | `RawText` and the split of a component need the kind byte and the payload as one slice. | `NetworkTag` holds the slice. `RawText` keeps its `Cow`. |
| 3 | A child cannot become an encoded tag, and a proxy cannot copy a raw key. | A child is an `EncodedTag`, and `copy` and `Key::Raw` write the raw key. |
| 4 | A macro generates each impl of `Packet`, so a type cannot override `charge_nbt`. | A marker in the row of the packet table. |
| 5 | The budget of `Decode` for a stack is not stated, and a default is hidden. | The table of section "The budget". No default is hidden. |
| 6 | NBQ-CHG-002 and NBQ-REF-001 ask for the charge before the data. | The decode of the two packets borrows, so no memory comes before the charge. The section has the text for the specification. |
| 7 | A build of a compound from many entries is quadratic. | `unite_repeated_keys` in `tag`, also for `data_value`. |
| 8 | A serde reader without a forward position pays the depth times the tags. | One reader behind `&mut`. The pass over the keys and the test for a wrapper stay. |
| 9 | A list of compounds can also need wrappers, and a late wrapper adds a level. | Both are in section "The writer". |
| 10 | The cost of nested mixed lists has no bound. | The design changed: one pass at the root in place of one for each level. |
| 11 | The compare of components is quadratic and has other rules for order and repeats. | Step 12, before 0.6.0. |
| 12 | No writer of the file form with a name, and no optional read of a file without serde. | `write_file` and `read_file_optional`. |
| 13 | `Nbt` has more callers than the text said. | Correct, with one exception: `mcrs_minecraft_probe` calls only the gzip function. Section "Migration" |
| 14 | The reader of saved items needs the depth of a tree. | `Tag::levels` and `Compound::levels` stay. |
| 15 | The serde mapping is not stated. | The table of section "serde", with byte tests in step 1. |
| 16 | The API list is not complete, and `Extend` and `-0.0` are open. | The list, and two paragraphs of section "The tree". |
| 17 | The errors lose the values that the wire error needs. | The errors hold them. |

The second pass accepted this design and raised nine points. The author accepted them:

| # | Point | Answer |
|---|---|---|
| 1 | A copied empty List can hold the mark of a pending list, and the output is then wrong. | The pass finds a record only through a chain of positions, and not by its bytes. |
| 2 | An ignored error leaves the writer in a wrong state. | Each call restores its whole state. |
| 3 | The shape of a wrapper is not exact for repeated keys. | One or more entries, all with the empty key, also for a copy. |
| 4 | One name for the inherent method and the trait method can call itself with no end. | The inherent method is `charge_held_nbt`. |
| 5 | The queue of the client holds a packet that now borrows. | It holds the owned stack and builds the packet at the send. |
| 6 | Unknown components compare by bytes. | `ItemStack` uses `same_value`. The types with `Hash` keep the compare of bytes. |
| 7 | Nobody lists the fields that must keep a range error. | The list is an output of step 1. |
| 8 | `RawText` needs a safe way from a text. | `RawText::from_text` runs the writer. |
| 9 | The equality of the borrowed types is not stated. | They have none. |

A review of the amendment gave ten findings. The author checked each one and accepted them:

| # | Finding | Answer |
|---|---|---|
| 1 | The indexed pass uses memory before the last compare. | The specification changes. Section "The budget" |
| 2 | An index has no bound for client bytes. | A budget is a parameter of each function that fills one, and a pass releases a capacity above 64 KB. |
| 3 | Nobody can repeat the targets. | Step 2a adds generated inputs. A target is a ratio inside one run, so each machine can repeat it. |
| 4 | Three places say three things about a missed target. | One rule, in section "The targets". |
| 5 | A copy into the writer is not one copy. | One pass and one copy, with a row for a hop. |
| 6 | `same_value` allocates in the tick. | A stage with no index comes first, and the caller owns `Compare`. |
| 7 | Two places decide if a List has an entry. | `extent` in `payload`, with two test inputs. |
| 8 | The claim about the linear walk is too wide. | It is for one view, with three exceptions and a bound for `untagged`. |
| 9 | A hop needs the bytes and the view. | `TagView::read` gives both in one pass. |
| 10 | The order of malformed keys is not defined. | A total order, in "The compare". |

These objections stand:

- **A struct read walks the keys two times to serve an input that no good writer makes.** The owner chose the
  rule of the game. `decode_region` measures the cost.
- **The quota makes the reader of a saved stack write the wire form.** The rule is about the wire form, so a
  charge from the saved form would be an estimate.
- **The dispatcher walks a hostile packet to its end before the quota stops it.** The packet has at most
  8 388 608 bytes, and the walk is linear. The connection then closes, so a client pays one connection for
  one walk.
- **A short text of an owned tree costs an allocation when it becomes a `String`.** The tree of today moves it. The
  read of the tree saves more: `compounds` needs 4098 allocations in place of 36869. The two steps together need
  about 8200 in place of 36870.
- **The index adds a second lifetime and an argument to the API.** The price is visible at each caller that reads
  a field. It buys a linear walk inside a view.
- **The prototype was behind `na_nbt` in most reads.** Section "The targets" gives the factors. The checks and the
  checked slices are a cause, and the requirements keep both. The limit of 1.0 can thus stay a miss in some rows. The
  owner then decides for each row.
- **A number out of range converts with no error.** NBT-NUM-003 is the behaviour of the game. A user that
  wants an error must read a wider number, and the compiler does not remind the user of it.

## What reopens this decision

- `decode_region` or `codecs` is slower after step 4 or step 6, and the first pass is the cause.
- A row misses one of its two limits. The rule of section "The targets" then applies.
- The benchmark shows no gain of `ascii_str`. Then its `unsafe` block goes away.
- The standard library makes its ASCII type stable. Then `ascii_str` uses it, and the crates have no `unsafe`.
- A capture shows a packet that passes today and that the first pass refuses.
- The benchmark with nested wrapper-shaped compounds shows a value that a client can cause. Then the pass at
  the root also adds these wrappers.
- A map with an untrusted tag as its key becomes necessary. Then the private hasher needs a secret key.
- BungeeOxide or another user publishes a need that the API does not meet. The time for this is before
  0.6.0.
