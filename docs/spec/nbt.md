# Binary NBT: behavioural specification

This document states the binary form of NBT: the bytes of a tag, the two root forms, the limits,
the equality of tags and the conversion of numbers. It is the one home of these rules. Other
documents state which NBT a packet or a file holds.

These subjects have another home:

- the text form of NBT: `snbt.md`;
- the charge of a tag: `item-stack.md`, STK-SHP-076;
- the budget for the NBT of one serverbound packet: `nbt-quota.md`;
- the partial match of tags, and the operations of an NBT path: `loot-functions.md`, section 6;
- the layout of each save file: `persistence.md`.

## 0. Conventions

### 0.1 Terms

- **Tag**: one NBT value of one of the twelve kinds of NBT-TAG-001. A tag in a list or in a
  compound is also a tag.
- **Kind**: the type of a tag. The **kind byte** is the number of the kind, as one byte.
- **End**: the kind byte `00`. End is not a tag. It has no value.
- **Payload**: the bytes of the value of a tag, without the kind byte and without a name.
- **Root**: the outermost tag of an NBT.
- **Network NBT**: an NBT with a root that has no name (NBT-ROOT-001).
- **File NBT**: an NBT with a named Compound as its root (NBT-ROOT-003).
- **Entry**: one key of a Compound with its value.
- **Array**: a tag of the kind Byte Array, Int Array or Long Array. A List is not an array.
- **Numeric tag**: a tag of the kind Byte, Short, Int, Long, Float or Double. The first four kinds
  are the **integer tags**.
- **Wrapper**: a Compound with exactly one entry, whose key is the empty string.
- **Code unit**: one UTF-16 code unit. A character above U+FFFF has two code units, a **surrogate
  pair**. A **lone surrogate** is a surrogate that is not in a pair.
- **Text form**: a string as a sequence of Unicode characters. It cannot hold a lone surrogate.
- **Tree**: the tags of an NBT as values in memory.
- **Keeping read**: a read that gives a tree.
- **Typed read**, **typed write**: a read of an NBT into a data type of the user of the library,
  and a write from it. The interface is that of the public library serde. The source of a typed
  read, and the target of a typed write, is the bytes or a tree.
- **Skip**: a read that finds the end of a tag and gives no value.
- **Forward**: a copy of the bytes of a tag from an input to an output, with no tree between them.
- **Decode error**: the read of the whole NBT fails and gives no value.

A byte sequence in this document is hexadecimal. A `|` separates parts and is not a byte.

### 0.2 Provenance and artefacts

This document uses the labels of `registry.md`, section 0.3, and the kinds of `README.md`. The
rules with a confirmed label cite these artefacts:

- `docs/spec/fixtures/nbt-binary.json`: inputs, and the results that the game gives for them. It
  confirms each rule with a confirmed label, except NBT-DEP-001.
- `docs/spec/fixtures/nbt-depth.json`: the depth limit (NBT-DEP-001).

The section "Experiments" states how the game makes these files.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `NBT-TAG` | kinds and payloads |
| `NBT-ROOT` | the root forms and the end of the input |
| `NBT-LIST` | lists, arrays and wrappers |
| `NBT-CMP` | compounds and keys |
| `NBT-STR` | strings |
| `NBT-DEP` | the depth |
| `NBT-LIM` | the quota and the size of a List or a Compound |
| `NBT-SKIP` | the skip and the forward |
| `NBT-EQ` | equality and partial match |
| `NBT-NUM` | numbers and typed reads |
| `NBT-FILE` | compressed files |
| `NBT-DEV` | intentional deviations |

### 0.4 Observers

The vanilla client and the vanilla server read the bytes that a writer makes. A save file holds
the same bytes. A user of the library sees each tree, each error and each result of a typed read.

---

## 1. Tags

**NBT-TAG-001** (`source_suggested_black_box_confirmed`, wire, confidence high). A tag has one of
these kinds. Each number is big-endian and signed.

| Kind byte | Kind | Payload |
|-----------|------|---------|
| `01` | Byte | 1 byte |
| `02` | Short | 2 bytes |
| `03` | Int | 4 bytes |
| `04` | Long | 8 bytes |
| `05` | Float | 4 bytes, IEEE 754 binary32 |
| `06` | Double | 8 bytes, IEEE 754 binary64 |
| `07` | Byte Array | a 4-byte length, then 1 byte for each element |
| `08` | String | an unsigned 2-byte count of bytes, then the bytes of NBT-STR-001 |
| `09` | List | the kind byte of the elements, a 4-byte length, then the payload of each element |
| `0a` | Compound | the entries of NBT-CMP-001, then `00` |
| `0b` | Int Array | a 4-byte length, then 4 bytes for each element |
| `0c` | Long Array | a 4-byte length, then 8 bytes for each element |

These network NBT have one tag each:

| Bytes | Tag |
|-------|-----|
| `01 7f` | the Byte 127 |
| `02 0102` | the Short 258 |
| `03 01020304` | the Int 16909060 |
| `04 0102030405060708` | the Long 72623859790382856 |
| `05 3f800000` | the Float 1.0 |
| `06 3ff0000000000000` | the Double 1.0 |
| `07 00000002 01 ff` | the Byte Array `[B;1b,-1b]` |
| `08 0002 6869` | the String `hi` |
| `09 03 00000002 00000001 00000002` | the List `[1,2]` |
| `0a 01 0001 61 01 00` | the Compound `{a:1b}` |
| `0b 00000001 00000005` | the Int Array `[I;5]` |
| `0c 00000001 0000000000000005` | the Long Array `[L;5L]` |

**NBT-TAG-002** (`source_suggested_black_box_confirmed`, wire, confidence high). A kind byte above
`0c` is not valid. It is a decode error as the kind of a root and as the kind of an entry. Thus
`0d 00`, `ff 00` and `0a 0d 0001 61 00` are decode errors. NBT-LIST-002 states the result for a
List.

**NBT-TAG-003** (`source_suggested_black_box_confirmed`, wire, confidence high). End is valid in
three places only:

| Place | Meaning |
|-------|---------|
| the root of a network NBT | no NBT is present (NBT-ROOT-002) |
| the kind of an entry of a Compound | the end of the Compound; no name and no payload follow |
| the kind of the elements of a List with the length 0 | the List is empty (NBT-LIST-002) |

A tree never holds End as the value of a key or as an element.

**NBT-TAG-004** (`source_suggested_black_box_confirmed`, wire, confidence high). An input that ends
before the end of the root is a decode error. An input of 0 bytes is also a decode error. Thus
`03 0102` and `0a 01 0001 61 01` are decode errors.

## 2. Roots

**NBT-ROOT-001** (`source_suggested_black_box_confirmed`, wire, confidence high). A network NBT is
the kind byte of the root and then its payload. The root has no name. The root can have each of the
twelve kinds. A document of a packet can accept fewer kinds. For example, `0a 00` is the empty
Compound.

**NBT-ROOT-002** (`source_suggested_black_box_confirmed`, wire, confidence high). The one byte `00`
in the place of a network NBT states that no NBT is present. A reader of an optional network NBT
gives an absent value. The writer writes `00` for an absent value. In a place where the NBT is
necessary, the byte `00` is a decode error.

**NBT-ROOT-003** (`source_suggested_black_box_confirmed`, wire, confidence high). A file NBT is
`0a`, the name of the root in the form of a String payload, and the payload of a Compound.

- The writer writes the empty name. Thus the empty Compound is `0a 0000 00`.
- The reader accepts each name and ignores it. It does not examine the bytes of the name.
- A root of another kind is a decode error, and so is End.

| Bytes | Result | Bytes of a write of the result |
|-------|--------|--------------------------------|
| `0a 0005 68656c6c6f 01 0001 61 01 00` | `{a:1b}` | `0a 0000 01 0001 61 01 00` |
| `0a 0001 ff 00` | `{}` | `0a 0000 00` |
| `00` | decode error | |
| `03 0000 00000001` | decode error | |
| `0a 00` | decode error: the name is not complete | |

**NBT-ROOT-004** (`source_suggested_black_box_confirmed`, wire, confidence high). A read stops after
the last byte of the root. The bytes after it are not part of the NBT.

- The reader of a network NBT gives the position after the root to its caller. The next field of
  the packet starts there. After `0a 00 ff ff`, 2 bytes remain.
- The reader of a file NBT ignores the bytes after the root. Thus `0a 0000 00 ff ff` is the empty
  Compound.

## 3. Lists and arrays

**NBT-LIST-001** (`source_suggested_black_box_confirmed`, wire, confidence high). Each element of a
List has the kind that the List states. An element has no kind byte and no name. A tree can hold a
List with elements of different kinds. NBT-LIST-004 states the bytes of such a List.

**NBT-LIST-002** (`source_suggested_black_box_confirmed`, wire, confidence high). A List with the
length 0 is the empty List, whatever its kind byte is. A kind byte above `0c` is also accepted. The
empty List keeps no kind. The writer writes each empty List as `09 00 00000000`.

| Bytes | Result |
|-------|--------|
| `09 00 00000000` | `[]` |
| `09 03 00000000` | `[]` |
| `09 0d 00000000`, `09 ff 00000000` | `[]` |
| `09 00 00000001` | decode error: End has no payload |
| `09 0d 00000001 00` | decode error: the kind is not valid |

**NBT-LIST-003** (`source_suggested_black_box_confirmed`, wire, confidence high). The length of a
List or of an array is a number of elements. These lengths are decode errors:

- a negative length, whatever the kind of the elements is;
- a length with more elements than the input holds.

A length must not make the reader reserve memory for elements that the input cannot hold.

| Bytes | Result |
|-------|--------|
| `09 03 ffffffff`, `09 00 ffffffff`, `09 0d ffffffff` | decode error |
| `09 01 7fffffff 00` | decode error |
| `07 ffffffff`, `0b ffffffff`, `0c ffffffff` | decode error |
| `07 7fffffff 00`, `0c 7fffffff 00`, `07 00000010 00` | decode error |

**NBT-LIST-004** (`source_suggested_black_box_confirmed`, wire, confidence high). A List of a tree
has these bytes:

1. When each element has the same kind, and that kind is not Compound, the List has that kind. Each
   element has its own payload.
2. In each other List with one or more elements, the kind is Compound:
   - An element that is a Compound and not a wrapper has its own payload.
   - Each other element has the payload of a wrapper that holds the element.

Thus an element of the tree that is itself a wrapper gets a second wrapper. For example, a List with
the String `b` and the Compound `{t:"c"}` is
`09 0a 00000002 | 08 0000 0001 62 00 | 08 0001 74 0001 63 00`.

**NBT-LIST-005** (`source_suggested_black_box_confirmed`, wire, confidence high). A reader of a List
of the kind Compound replaces each wrapper with the value of its entry. It removes one wrapper from
each element, not more. The result does not depend on the kinds of the other elements.

| Bytes | Tree | Bytes of a write of the tree |
|-------|------|------------------------------|
| `09 0a 00000002 03 0000 00000001 00 03 0000 00000002 00` | `[1,2]` | `09 03 00000002 00000001 00000002` |
| `09 0a 00000001 0a 0000 03 0000 00000001 00 00` | `[{"":1}]` | the same bytes |
| `09 0a 00000001 0a 0000 00 00` | `[{}]` | `09 0a 00000001 00` |
| `09 0a 00000001 03 0000 00000001 03 0001 61 00000001 00` | `[{"":1,a:1}]` | the same bytes |
| `09 0a 00000002 00 00` | `[{},{}]` | the same bytes |

The count of the entries comes after NBT-CMP-002. Thus the element
`03 0000 00000001 03 0000 00000002 00` is a wrapper of the Int 2. A wrapper has a meaning only as an
element of a List. A root and a value of a key keep the form of a wrapper.

A typed read and a typed write also apply NBT-LIST-004 and this rule.

## 4. Compounds

**NBT-CMP-001** (`source_suggested_black_box_confirmed`, wire, confidence high). An entry of a
Compound has three parts: the kind byte of the value, the key in the form of a String payload, and
the payload of the value. The byte `00` in the place of a kind byte ends the Compound. A key can be
empty. Thus `0a 03 0000 00000001 00` is `{"":1}`.

**NBT-CMP-002** (`source_suggested_black_box_confirmed`, semantic, confidence high). When a Compound
has a key more than one time, the last value is the value of the key. The kinds of the values can be
different. The tree holds the key one time.

| Bytes | Tree |
|-------|------|
| `0a 03 0001 61 00000001 03 0001 61 00000002 00` | `{a:2}` |
| `0a 03 0001 61 00000001 08 0001 61 0001 78 00` | `{a:"x"}` |

An error in a value that a later value replaces is still a decode error of a keeping read.
NBT-CMP-003 states the exception for a typed read. Two keys are the same when their text forms are
equal (NBT-STR-004).

**NBT-CMP-003** (`design`, semantic, confidence high). A typed read takes the last value of a
repeated key, from bytes and from a tree. A typed read from bytes does not convert a value that a
later value of the same key replaces. It skips that value as NBT-SKIP-002 and NBT-SKIP-003 state:

- An error in the structure of that value is a decode error.
- A String or a key inside that value is not examined. Thus a String that is not valid is no error
  there.
- The kind of that value has no effect.

| Bytes | Keeping read | Typed read, `a` is a string |
|-------|--------------|-----------------------------|
| `0a 08 0001 61 0001 ff 08 0001 61 0001 78 00` | decode error | `x` |
| `0a 03 0001 61 00000001 08 0001 61 0001 78 00` | `{a:"x"}` | `x` |
| `0a 07 0001 61 ffffffff 08 0001 61 0001 78 00` | decode error | decode error |

These data types are exceptions. When a key of a field repeats in the bytes, their read gives an
error:

| Data type | Meaning |
|-----------|---------|
| a type with a flattened part | the fields of one field are entries of the outer Compound |
| an enum with an internal tag | one entry of the Compound holds the name of the variant, and the others hold its fields |
| an untagged enum | no entry holds the name of the variant; the read tries each variant |

A Compound inside a value of such a type can give the same error. Reason: the read of such a type
collects the entries before it knows their fields. A tree has each key one time, so a read of these
types from a tree never gives this error. A user who needs the last value reads a tree first.

A field can have two names, the **aliases**. When the two names are present, a typed read gives an
error, from bytes and from a tree. The two names are two keys, so neither of them is a repeated key.
When one of the names repeats alone, the last value applies. Entry NBT-DEV-001 records the reference.

**NBT-CMP-004** (`design`, unspecified, confidence high). A tree keeps the order of its keys. A
writer writes the entries in that order. A key that occurs again keeps its first position. The order
has no meaning: a reader must not depend on it, and NBT-EQ-001 ignores it. Reason: two writes of one
tree give the same bytes. A parity test must not compare the order with the reference.

## 5. Strings

**NBT-STR-001** (`source_suggested_black_box_confirmed`, wire, confidence high). The value of a
String and each key have the encoding "modified UTF-8". Each code unit is one group of bytes:

| Code unit | Bytes that the writer writes |
|-----------|------------------------------|
| `0001` to `007f` | `0xxxxxxx` |
| `0000`, and `0080` to `07ff` | `110xxxxx 10xxxxxx` |
| `0800` to `ffff` | `1110xxxx 10xxxxxx 10xxxxxx` |

Thus the writer writes U+0000 as `c0 80`. It writes a character above U+FFFF as the two groups of
its surrogate pair, 6 bytes. The count before the bytes is the number of bytes.

**NBT-STR-002** (`source_suggested_black_box_confirmed`, wire, confidence high). A reader selects a
group by its first byte. The `x` bits give the code unit. The reader accepts a form that is longer
than necessary. A later write gives the form of NBT-STR-001.

| Bytes of the string | Code units | Bytes of a write |
|---------------------|------------|------------------|
| `61 00 62` | `0061 0000 0062` | `61 c0 80 62` |
| `61 c0 80 62` | `0061 0000 0062` | `61 c0 80 62` |
| `c3 a9` | `00e9` | `c3 a9` |
| `e2 82 ac` | `20ac` | `e2 82 ac` |
| `ed a0 bd ed b8 80` | `d83d de00`: U+1F600 | `ed a0 bd ed b8 80` |
| `c1 a1`, `e0 81 a1` | `0061` | `61` |
| `c0 81` | `0001` | `01` |
| `e0 80 80` | `0000` | `c0 80` |

**NBT-STR-003** (`source_suggested_black_box_confirmed`, wire, confidence high). These bytes are a
decode error:

| Condition | Examples |
|-----------|----------|
| the first byte of a group is in the range `80` to `bf` | `80`, `bf` |
| the first byte of a group is in the range `f0` to `ff`; thus a 4-byte sequence of UTF-8 fails | `f0 9f 98 80`, `f0`, `ff` |
| the second or the third byte of a group is not in the range `80` to `bf` | `c3 41`, `e2 82 41` |
| the string ends inside a group | `c3`, `e2 82` |

The count of the string ends the string. A group must not continue into the bytes after the string.
Thus `0a 08 0001 61 0001 c3 01 0001 a9 01 00` is a decode error.

**NBT-STR-004** (`design`, deviation, confidence high). A reader accepts a lone surrogate. In the
text form, each lone surrogate becomes one U+FFFD. A write of that text form writes `ef bf bd`. A
forward keeps the bytes (NBT-SKIP-004). Entry NBT-DEV-002 records the reference.

| Bytes of the string | Text form |
|---------------------|-----------|
| `ed a0 80` | U+FFFD |
| `ed b0 80` | U+FFFD |
| `ed b0 80 ed a0 80` | U+FFFD U+FFFD |
| `61 ed a0 80 62` | `a`, U+FFFD, `b` |

U+FFFD has one code unit and 3 bytes, as a lone surrogate has. Thus the replacement does not change
the length of the string or the charge.

**NBT-STR-005** (`source_suggested_black_box_confirmed`, wire, confidence high). A string has at most
65535 bytes in the encoding of NBT-STR-001. A String of 65535 letters `a` is valid. A String of
21845 code units `30a2` is also valid.

**NBT-STR-006** (`design`, deviation, confidence high). A writer gives an error for a value or a key
of more than 65535 bytes, in a network NBT and in a file NBT. It does not shorten the string.
Entry NBT-DEV-003 records the reference.

**NBT-STR-007** (`design`, deviation, confidence high). A keeping read and a typed read give a decode
error for a string that has no valid write. This is a string of more than 65535 bytes in the encoding of
NBT-STR-001. The rule applies to a value and to a key, in a network NBT and in a file NBT.

The count of the string in the input is at most 65535. A write is longer than the input only for the
raw byte `00`, because the writer writes `c0 80` for it (NBT-STR-002). The other forms keep their length
or become shorter.

| String in the input | Bytes of a write | Read |
|---------------------|------------------|------|
| 32767 bytes `00` | 65534 | accepted |
| 32768 bytes `00` | 65536 | decode error |
| 40000 bytes `00` | 80000 | decode error |
| 65535 bytes `61` | 65535 | accepted |
| 65534 bytes `61`, then `00` | 65536 | decode error |

A skip and a forward do not examine the string (NBT-SKIP-003 and NBT-SKIP-004), so they accept it. Reason:
a value that a reader accepts must have a write. Without this rule, one such string makes the next save
or the next packet fail, far from its source. Entry NBT-DEV-007 records the reference.

## 6. Limits

**NBT-DEP-001** (`source_suggested_black_box_confirmed`, wire, confidence high). A List or a Compound
has a level. The root has the level 1. An element and a value of a key have the level of their
container plus 1.

- Only a List and a Compound count. An empty one counts too.
- An array, a String and a numeric tag have no level.
- A wrapper is a Compound of the bytes, thus it counts, also when the reader removes it.

A List or a Compound at the level 512 is valid. At the level 513 it is a decode error. The rule is
the same for a network NBT, for a file NBT, for a keeping read, for a typed read and for a skip.
STK-TPL-011 (`item-stack.md`) states examples.

**NBT-DEP-002** (`design`, wire, confidence high). A writer gives an error for a value with a List or
a Compound at the level 513. The wrappers of NBT-LIST-004 count. Reason: no reader accepts these
bytes.

**NBT-LIM-001** (`source_suggested_black_box_confirmed`, wire, confidence high). A network NBT can
have a quota. The quota limits the charge of STK-SHP-076. The document of the packet or of the
component states if a quota applies. The only value of the quota is 2097152.

- **Read:** a charge above the quota is a decode error. A charge equal to the quota is valid.
- **Write:** a writer must not write a network NBT with a charge above the quota of its place. It
  gives an error.
- The bytes give the charge: a wrapper has the charge of a Compound with one entry, and a repeated
  key has the charge that STK-SHP-076 states.

A file NBT has no quota. The write part has the label `design`. Reason: the receiver refuses these
bytes.

| Bytes | Charge |
|-------|--------|
| `00` | 0 |
| `08 0002 6869` | 40 |
| `0a 01 0001 61 01 00` | 123 |
| `0a 03 0001 61 00000001 03 0001 61 00000002 00` | 168 |
| `0a 03 0001 61 00000001 08 0001 61 0001 78 00` | 194 |
| the List of NBT-LIST-004 | 346 |
| `0a 07 0001 61 001fff76`, 2097014 bytes `00`, `00` | 2097152, valid |
| `0a 07 0001 61 001fff77`, 2097015 bytes `00`, `00` | 2097153, decode error |

**NBT-LIM-002** (`design`, deviation, confidence high). The payload of a List or of a Compound has at
most 2147483647 bytes. A longer payload is a decode error, also in a skip. The limit does not depend
on a quota or on a budget. Reason: a reader stores the length of a List or of a Compound in 31 bits.
An NBT in a packet cannot reach the limit. A file NBT within the default limit of NBT-FILE-002 cannot
reach it. Entry NBT-DEV-006 records the reference.

## 7. Skip and forward

**NBT-SKIP-001** (`design`, deviation, confidence high). A skip accepts each input that a keeping
read accepts. It stops at the same byte. A typed read skips the value of each key that its data type
does not have. Thus an unknown key with a valid value never makes the read fail. An empty List of an
unknown kind (NBT-LIST-002) is such a value. NBT-SKIP-002 states one exception at the quota.

**NBT-SKIP-002** (`design`, deviation, confidence high). A skip gives a decode error for each of
these inputs, as a keeping read does:

- a kind byte that is not valid (NBT-TAG-002, NBT-LIST-002);
- a List of End with a length above 0, and a List or an array with a negative length;
- a List or a Compound at the level 513;
- a List or a Compound with a payload above the limit of NBT-LIM-002;
- an input that ends inside the tag.

When a quota or a budget applies, a skip adds the charge of the tag that it skips. For
the quota, it counts a String or a key by its bytes: each byte that is not in the range `80` to `bf`
is one code unit. In a Compound that it skips, it can charge each entry as an entry with a new key.
Thus a skip can refuse an NBT with a repeated key that a keeping read accepts just below the quota.

**NBT-SKIP-003** (`source_suggested_black_box_confirmed`, wire, confidence high). A skip does not
examine the bytes of a String or of a key. Thus a String with the byte `ff` is not an error in a
value that the read skips. The same String is a decode error in a keeping read. A skip also does not
report a repeated key.

| Bytes of a file NBT | Keeping read | Skip of the root |
|---------------------|--------------|------------------|
| `0a 0000 08 0001 61 0001 ff 00` | decode error | accepted |
| `0a 0000 01 0001 ff 01 00` | decode error | accepted |
| `0a 0000 09 0001 61 0d 00000000 00` | accepted | accepted (NBT-SKIP-001) |
| `0a 0000 09 0001 61 03 ffffffff 00` | decode error | decode error (NBT-SKIP-002) |
| `0a 0000 09 0001 61 00 00000003 00` | decode error | decode error (NBT-SKIP-002) |
| `0a 0000 07 0001 61 ffffffff 00` | decode error | decode error (NBT-SKIP-002) |
| `0a 0000 07 0001 61 00000010 00` | decode error | decode error |

Entry NBT-DEV-004 records the reference for the rows with NBT-SKIP-001 and NBT-SKIP-002.

**NBT-SKIP-004** (`design`, wire, confidence high). A forward gives the same bytes that it reads. It
finds the end of the tag as a skip does. Thus these parts of the input stay:

- each lone surrogate and each long form of a string;
- each repeated key and the order of the keys;
- the kind of each empty List;
- each `-0.0`.

## 8. Equality

**NBT-EQ-001** (`source_suggested_black_box_confirmed`, semantic, confidence high). Two tags are
equal when they have the same kind and the same value:

- Two Compounds are equal when they have the same keys, and the values of each key are equal. The
  order of the keys has no effect.
- Two Lists are equal when they have the same length, and the elements at each index are equal.
- Two arrays are equal when they have the same kind, the same length and the same elements.
- Two Strings are equal when they have the same text form.
- Two Floats, or two Doubles, are equal when they have the same number. Each NaN is equal to each
  NaN. The zeros `0.0` and `-0.0` are equal, because a tag never holds `-0.0` (NBT-NUM-001).

This rule applies to a tag of free NBT in an item stack, for example in `custom_data` (STK-EQ-006 of
`item-stack.md`). It does not apply to a float field of a component. Such a field is not a tag, and
STK-EQ-005 states that its two zeros are not equal.

An array is never equal to a List. Two empty Lists are always equal, because an empty List has no
kind. These network NBT show the rule:

| Left | Right | Equal |
|------|-------|-------|
| `0a 01 0001 61 01 01 0001 62 02 00` | `0a 01 0001 62 02 01 0001 61 01 00` | yes |
| `09 03 00000002 00000001 00000002` | `09 03 00000002 00000002 00000001` | no |
| `01 01` | `03 00000001` | no |
| `0b 00000001 00000001` | `09 03 00000001 00000001` | no |
| `07 00000000` | `0b 00000000` | no |
| `09 03 00000000` | `09 08 00000000` | yes |
| `09 0a 00000001 03 0000 00000001 00` | `09 03 00000001 00000001` | yes |
| `05 7fc00000` | `05 7fc00001` | yes |
| `05 00000000` | `05 80000000` | yes (NBT-NUM-001) |

Equality of the bytes is not equality of the tags.

**NBT-EQ-002** (`source_suggested_black_box_confirmed`, semantic, confidence high). The partial match
of a tag with a pattern is the match of LOOT-MOD-049 (`loot-functions.md`). It compares with
NBT-EQ-001 each pair of tags that are not Compounds and not Lists.

| Tag | Pattern | Match |
|-----|---------|-------|
| `0a 01 0001 61 01 01 0001 62 02 00` | `0a 01 0001 61 01 00` | yes |
| `0a 01 0001 61 01 00` | `0a 01 0001 61 01 01 0001 62 02 00` | no |
| `09 03 00000002 00000001 00000002` | `09 03 00000002 00000002 00000001` | yes |
| `09 01 00000001 01` | `09 01 00000002 01 01` | no |
| `09 01 00000001 01` | `09 00 00000000` | no |
| `01 01` | `03 00000001` | no |

## 9. Numbers

**NBT-NUM-001** (`source_suggested_black_box_confirmed`, wire, confidence high). A Float tag or a
Double tag never holds `-0.0`. STK-SHP-083 (`item-stack.md`) states the rule. A reader and a typed
read give `+0.0` for `05 80000000` and for `06 8000000000000000`. A writer and a typed write write
`05 00000000` and `06 0000000000000000`.

The tag keeps each other value. A read and a write keep the bits of a NaN. Thus `05 7fc00001`,
`05 7f800001` and `06 7ff8000000000001` do not change. An infinity also does not change.

**NBT-NUM-002** (`design`, semantic, confidence high). A typed read gives the same result from the
bytes of an NBT and from the tree of that NBT. The exceptions are the repeated key of NBT-CMP-003 and
the skipped strings of NBT-CMP-003 and NBT-SKIP-003. The bytes have no tree when a string is not
valid. A typed write
to a tree gives the tree that a keeping read of the bytes of the same write gives.

**NBT-NUM-003** (`source_suggested_black_box_confirmed`, semantic, confidence high). A typed read of
a signed integer, a float or a boolean accepts each numeric tag. The kind can differ from the kind of
NBT-NUM-005. This is the **value conversion**:

| Field | From an integer tag | From a Float or a Double |
|-------|---------------------|--------------------------|
| 32 bits | the low 32 bits, signed | the value without its fraction, toward zero, then clamped to the range of 32 bits; a NaN gives 0 |
| 64 bits | the value | as for 32 bits, with the range of 64 bits |
| 16 bits, 8 bits | the low bits, signed | first the result for 32 bits, then its low bits, signed |
| binary32, binary64 | the nearest value | the nearest value; a value out of range gives an infinity; a NaN gives a NaN |
| boolean | true when the value is not 0 | true when the value is not 0; a NaN gives true |

A String is not a number: it is an error for each of these fields. These examples show the
conversion:

| Tag | 8 bits | 16 bits | 32 bits | 64 bits | boolean |
|-----|--------|---------|---------|---------|---------|
| `02 00c8`: 200 | -56 | 200 | 200 | 200 | true |
| `03 00000100`: 256 | 0 | 256 | 256 | 256 | true |
| `03 00009c40`: 40000 | 64 | -25536 | 40000 | 40000 | true |
| `04 0000000100000001` | 1 | 1 | 1 | 4294967297 | true |
| `05 bfc00000`: -1.5 | -1 | -1 | -1 | -1 | true |
| `05 3f000000`: 0.5 | 0 | 0 | 0 | 0 | true |
| `05 43960000`: 300 | 44 | 300 | 300 | 300 | true |
| `05 7fc00000`: NaN | 0 | 0 | 0 | 0 | true |
| `05 7f800000`: infinity | -1 | -1 | 2147483647 | 9223372036854775807 | true |

The Int 16777217 as binary32 is 16777216. The Double `1e30` as binary32 is `7149f2ca`.

The conversion gives no error for a number out of the range of the field. The user of the library
examines the range. When the rule of a key states a range, a number out of that range stays an
error:

- The user reads the key as a field of 32 bits or more, and compares the result with the range.
- The user must not read the key as a field of 8 or 16 bits. The Int 300 then gives 44, and the
  range `1..99` accepts it.

The rule of a key can also state another conversion. STK-SHP-087 (`item-stack.md`) names the numbers
of a stack that have a range. REG-FLD-012 (`registry-fields.md`) states the numbers of a registry
value. NBT-NUM-010 states the result of each group of fields. This paragraph and the list have the label
`design`.

**NBT-NUM-004** (`source_suggested_black_box_confirmed`, semantic, confidence high). Some keys of an
entity and of a block entity have another conversion, the **key conversion**. It is the conversion
of TRK-SUM-008 (`entity-tracking.md`) and of BES-KEY-003 (`block-entity-sync.md`). It differs from
the value conversion in two cases:

- A Float or a Double goes to an integer by its floor, and then the result is clamped to the range of
  the field.
- A boolean is true when the 8-bit result is not 0. Thus the Int 256 and the Double 0.5 give false.

| Tag | 8 bits | 16 bits | 32 bits |
|-----|--------|---------|---------|
| `05 bfc00000`: -1.5 | -2 | -2 | -2 |
| `05 43960000`: 300 | 127 | 300 | 300 |
| `05 7f800000`: infinity | 127 | 32767 | 2147483647 |

The library offers the two conversions. A typed read uses the value conversion when the data type
does not select the key conversion. The rule of a key states which conversion applies.

**NBT-NUM-005** (`source_suggested_black_box_confirmed`, wire, confidence high). A typed write uses
the kind of the same width: Byte, Short, Int and Long for 8, 16, 32 and 64 bits, Float for binary32
and Double for binary64. A boolean is the Byte 0 or 1. The writer never selects a smaller kind for a
small value.

**NBT-NUM-006** (`design`, semantic, confidence high). NBT has no unsigned kind. A typed write of an
unsigned integer writes the integer tag of the same width with the same bits. A typed read of an
unsigned integer of `w` bits takes the result of NBT-NUM-003 for a signed integer of `w` bits. It
gives the unsigned integer with the same bits. The result is the same from bytes and from a tree.

| Field | Value | Bytes | Value of a read |
|-------|-------|-------|-----------------|
| unsigned 8 bits | 200 | `01 c8` | 200 |
| unsigned 16 bits | 65535 | `02 ffff` | 65535 |
| unsigned 32 bits | 4294967295 | `03 ffffffff` | 4294967295 |
| unsigned 64 bits | 18446744073709551615 | `04 ffffffffffffffff` | 18446744073709551615 |

A read of the Byte `01 ff` as an unsigned 32-bit integer gives 4294967295. A read of the Int
`03 00009c40` as an unsigned 16-bit integer gives 40000. Reason: each value that a user writes comes
back unchanged.

**NBT-NUM-007** (`source_suggested_black_box_confirmed`, semantic, confidence high). A typed write of
a sequence of values writes a List. When the data type asks for an array, the typed write writes the
Byte Array, the Int Array or the Long Array. A typed read of a sequence of integers accepts a List
and each kind of array, whatever form the data type asks for. NBT-NUM-003 converts each element.

| Bytes | As a sequence of 32-bit integers |
|-------|----------------------------------|
| `09 03 00000002 00000001 00000102` | 1, 258 |
| `07 00000002 01 ff` | 1, -1 |
| `0b 00000002 00000001 00000102` | 1, 258 |
| `0c 00000001 0000000100000002` | 2 |
| `09 0a 00000002 01 0000 01 00 03 0000 00000002 00` | 1, 2 |
| `09 00 00000000`, `07 00000000` | no element |
| `09 0a 00000002 03 0000 00000001 00 08 0000 0001 62 00` | error: a String is not a number |
| `08 0001 61`, `03 00000001` | error: not a sequence |

**NBT-NUM-008** (`design`, semantic, confidence high). Some values have no NBT form. A typed write
gives these results:

- An absent value of a field has no entry in the Compound.
- An absent value as a root of a network NBT is `00` (NBT-ROOT-002).
- An absent value as an element of a List is an error.
- An integer of 128 bits is an error, also in a typed read.

A typed write never makes End in another place (NBT-TAG-003). Reason: each other result loses data
or gives bytes that no reader accepts.

**NBT-NUM-009** (`design`, semantic, confidence high). Characters, enums and the keys of a map have
these forms:

| Value | Typed write | Typed read |
|-------|-------------|------------|
| a character | a String | a String whose text form has exactly one character |
| an enum variant with no value | a String: the name of the variant | the same String |
| an enum variant with a value | an error | a Compound with exactly one key: the name of the variant. Its value is the value of the variant |
| a map key that is a string or an enum variant with no value | the key of the entry: the string or the name | the same key |
| each other map key | an error | an error |

- A character above U+FFFF is one character. Its String has the 6 bytes of NBT-STR-001.
- The value of a variant is a Compound for a variant with named fields. It is a List for a variant
  with two or more fields that have no names.
- A name that no variant has is an error.
- A type that holds only a string has the form of that string, also as a map key. An optional
  string that is present also has that form.
- A number, a boolean and a character are "each other map key".
- The row for a variant with a value applies to an enum that selects no other form. An enum with an
  internal tag and an untagged enum have the form that they select (NBT-CMP-003).

| Bytes | Data type | Value of a read |
|-------|-----------|-----------------|
| `08 0001 61` | a character | `a` |
| `08 0006 eda0bdedb880` | a character | U+1F600 |
| `08 0000`, `08 0002 6162`, `03 00000061` | a character | error |
| `08 0001 61` | an enum with the variant `a` with no value | `a` |
| `0a 03 0001 62 00000005 00` | an enum with the variant `b` with a 32-bit integer | `b` with 5 |
| `0a 00` | the same enum | error |
| `0a 03 0001 31 00000005 00` | a map with integer keys | error |

Reason: a character and a name have one obvious form. The text of a number as a key has more than one
spelling, so the user selects it. No NBT of the game has the form of a variant with a value, so its
write shows a mistake of the user.

**NBT-NUM-010** (`design`, semantic, confidence high). The reader of a number converts, and the type of
the field checks. The two steps have these owners:

- The **reader** applies NBT-NUM-003 and NBT-NUM-006 to each plain integer field. It never refuses a
  numeric tag because of its value. This applies to the bytes, to a tree and to a value that keeps
  a tree, such as the value of a registry entry that comes from NBT.
- The **type of the field** applies each check and each other conversion. It gets the number of the tag
  before the reader makes it narrower.

A plain integer type of 8, 16, 32 or 64 bits thus states "wrapped". A field with another result has a type
that names this result. Thus the bytes and the tree give one result (NBT-NUM-002). A reader of JSON has no
part in this rule: the number of a JSON file out of the range of its field stays an error (REG-FLD-007).

"Wrapped" is the value conversion. "Refused" is a decode error of the value that has the field. The
table gives the result of each group of fields for a number out of range:

| Group | Fields | Result | Rule | Owner |
|-------|--------|--------|------|-------|
| Registry value | each integer field of an inline value or of a synced value: loot, predicates, item modifiers, dimension types, world generation, timelines | refused; then the narrower range of the field | REG-FLD-012, ARG-LOOT-008, ARG-LOOT-DEV-001 | the type |
| Unsigned byte of a registry value | the flight duration of an item modifier | refused; a Byte gives its 8 bits | REG-FLD-012 | the type |
| Block entity | each numeric key that BES-KEY-003 does not name, also `x`, `y`, `z` and `LootTableSeed` | refused; the compound is a kept entry | SAVE-CHUNK-001, SAVE-DEV-021, REG-FLD-012 | the type |
| Block entity, client data | the keys of BES-KEY-003 | an integer tag is wrapped; a Float or a Double is clamped | BES-KEY-003, NBT-NUM-004 | the type |
| UUID | each of the four ints of a UUID, in a block entity and in a save file | wrapped | SAVE-CHUNK-001, SAVE-FILE-003 | the reader |
| Slot | `Slot` of a stack in a list | refused out of 0 to 255; a Byte gives its 8 bits | STK-SAV-010 | the type |
| Count | the count of a saved stack and of an item template | converted to 32 bits, then refused out of 1 to 99. The stack does not decode; SAVE-CHUNK-001 states the result for its block entity | STK-CNT-006, STK-TPL-002, STK-SHP-087 | the type |
| Item component with a limit | each number of the shape file with a limit | converted to 32 bits, then refused | STK-SHP-001, STK-SHP-087 | the type |
| Item component with no limit | each other number of the shape file | wrapped | STK-SHP-034, STK-SHP-087 | the reader |
| Status effect | the amplifier and the duration of a saved effect | wrapped; the amplifier has 8 bits | STK-SHP-034 | the reader |
| Save file | each integer key of `level.dat`, a saved data file, a column, a structure start, a player and the entities of a template, also `LootTableSeed` of a `minecraft:chest_minecart` | wrapped | SAVE-FILE-003 | the reader |
| Save file with a range | the keys that SAVE-FILE-003 names | converted to 32 bits, then clamped, replaced or refused | SAVE-FILE-003 | the type |
| Direction in a byte | `D` of a structure piece, `Facing` of a frame in a template | the low 8 bits, then the remainder | SAVE-COLUMN-003, SED-FRM-006 | the type |
| Key of a summoned entity | each key that `summon` or a spawn egg reads | an integer tag is wrapped; a Float or a Double is clamped | TRK-SUM-008, NBT-NUM-004 | the type |

A new field takes the result of its group. When a rule of the field states another result, the type of the
field applies that rule. A field must not depend on the form of its input.

These examples show one tag in each group:

| Field | Tag | Result |
|-------|-----|--------|
| the 32-bit limit of an item modifier | Long 4294967301 | refused |
| the 16-bit cooking time of a furnace | Int 40000 | refused; the compound is a kept entry |
| `Slot` | Int 257 | refused |
| `Slot` | Byte -1 | 255 |
| the count of a saved stack | Int 257 | refused |
| an element of a UUID | Long 4294967300 | 4 |
| the amplifier of a saved effect | Int 257 | 1 |
| `Fire` of a player | Int 40000 | -25536 |
| `D` of a structure piece | Int 129 | 3 |

Reason: the group decides the result, and the form of the input does not. A check in the reader of one
form makes that form differ from the other.

## 10. Files

**NBT-FILE-001** (`documentation`, wire, confidence high). A file NBT is in a file in one of these
forms:

| Form | Files |
|------|-------|
| gzip (RFC 1952) | `level.dat`, the player files, the saved data files and the structure templates |
| no compression | `servers.dat` and `hotbar.nbt` of the client |
| a record of a region file | the columns (`persistence.md`, SAVE-REGION-001 and SAVE-REGION-008) |

`persistence.md` states each file of a save. The bytes after the inflation are one file NBT.

**NBT-FILE-002** (`design`, semantic, confidence medium). The reader of a compressed file NBT has a
limit for the number of bytes after the inflation. The limit is an input of the read, with the
default 104857600.

- When the inflation gives more bytes than the limit, the read fails and gives no tree.
- The reader stops the inflation at the limit. It does not hold more bytes than the limit.
- A result with a size equal to the limit is valid.

Reason: a small file can inflate to more memory than the machine has. The reference has no limit for
most files, and 104857600 is the largest limit that it states for a file. Entry NBT-DEV-005 records
the reference.

---

## 11. Experiments

**E1.** Rules: each rule with a confirmed label, except NBT-DEP-001.

1. Run the task `dumpGolden` of `tools/vanilla-oracle` with `-Pgolden=nbt_binary` and
   `-PgoldenIn=docs/spec/fixtures/nbt-binary.json`.
2. Copy the output file back to that path.

Each group of the file holds inputs and the result of the game for each of them:

| Group | Action | Rules |
|-------|--------|-------|
| `network` | read a network NBT with a quota, count its charge, write the tag again | NBT-TAG, NBT-ROOT-001, NBT-ROOT-002, NBT-ROOT-004, NBT-LIST, NBT-CMP, NBT-STR-001 to NBT-STR-003, NBT-LIM-001, NBT-NUM-001 |
| `saved` | read a file NBT, write it again, then skip it | NBT-ROOT-003, NBT-ROOT-004, NBT-SKIP-003 |
| `numbers` | convert a numeric tag; the fields with `codec` hold the value conversion, the others the key conversion | NBT-NUM-003, NBT-NUM-004 |
| `sequences` | read a tag as six kinds of sequence, and write each result | NBT-NUM-005, NBT-NUM-007 |
| `comparisons` | compare two tags for equality, and match the left tag with the right one as the pattern | NBT-EQ-001, NBT-EQ-002 |
| `long_strings` | write a long String | NBT-STR-005 |
| `removals`, `sets` | use an NBT path | LOOT-MOD-051, LOOT-MOD-061 |
| `wire_strings`, `wire_string_writes` | read and write a String of a packet | LOGIN-TYPE-001 |
| `var_ints`, `var_longs` | read a VarInt or a VarLong | FRAME-013 |

E41 of `item-stack.md` is the experiment of NBT-DEP-001.

## 12. Intentional deviations

**NBT-DEV-001.**

- **Rule**: NBT-CMP-003.
- **Reference**: each read takes the last value of a repeated key.
- **Reason**: the three data types of that rule cannot know the last value without a second store of
  the entries. No vanilla writer writes a key two times. The rule of a field with two names states
  which name the reference takes.
- **Visible to the client**: no. The author of a crafted NBT sees an error.
- **Bug reference**: none.
- **Test**: no test compares it.

**NBT-DEV-002.**

- **Rule**: NBT-STR-004.
- **Reference**: a string keeps a lone surrogate. A write gives the same three bytes again. Two
  strings with different lone surrogates are different.
- **Reason**: a text of mcrs is Unicode text, and Unicode text has no lone surrogate.
- **Visible to the client**: yes, for a string with a lone surrogate that mcrs reads and writes
  again. The client draws U+FFFD in place of the glyph for the surrogate. Two keys with different
  lone surrogates become one key.
- **Bug reference**: none.
- **Test**: the test expects U+FFFD for the cases with a lone surrogate.

**NBT-DEV-003.**

- **Rule**: NBT-STR-006.
- **Reference**: the writer of a network NBT gives an error. The writer of a file NBT writes the
  empty string in place of the long string, and the save succeeds.
- **Reason**: the write must not lose data without a message (`README.md`, "Failed write").
- **Visible to the client**: no. The user of the library sees the error.
- **Bug reference**: none.
- **Test**: the test expects an error for the two cases with more than 65535 bytes.

**NBT-DEV-004.**

- **Rule**: NBT-SKIP-001 and NBT-SKIP-002.
- **Reference**: a skip accepts a negative length and a List of End with a length. It reads no
  element for them. It refuses an empty List of an unknown kind, which the keeping read accepts. It adds
  no charge.
- **Reason**: an NBT must have one meaning. The fields that a data type has must not decide if the
  bytes are valid. A skip without a charge lets a client pass the quota.
- **Visible to the client**: no. No vanilla writer writes such a List.
- **Bug reference**: none.
- **Test**: the test expects the result of the keeping read for these cases.

**NBT-DEV-005.**

- **Rule**: NBT-FILE-002.
- **Reference**: the reader of most files has no limit for the size after the inflation.
- **Reason**: a file of a few kilobytes can stop the process.
- **Visible to the client**: no. A file above the limit does not load.
- **Bug reference**: none.
- **Test**: no test compares it.

**NBT-DEV-006.**

- **Rule**: NBT-LIM-002.
- **Reference**: a List and a Compound have no limit for the bytes of the payload. The reader of a
  file accepts each size that its memory can hold. Provenance: `source_suggested`.
- **Reason**: a reader that stores the length in 31 bits uses less memory for each List and each
  Compound. No file of the game comes near the limit.
- **Visible to the client**: no. A file with such a payload does not load.
- **Bug reference**: none.
- **Test**: no test compares it, because the input has more than 2 GiB.

**NBT-DEV-007.**

- **Rule**: NBT-STR-007.
- **Reference**: the reader accepts the string. A write then has the result of NBT-DEV-003: an error in
  a network NBT, and the empty string in a file NBT. A chest with a `CustomName` of 40000 bytes `00`
  loads, and `data get block` shows the 40000 characters. The next save has the empty string. A name of 20000
  bytes `00` stays, and the save has 40000 bytes for it.
- **Reason**: the reference loses the string at the next save with only a line in the log.
- **Visible to the client**: no. No vanilla writer writes the raw byte `00` in a string. The sender of a
  crafted NBT gets a decode error.
- **Bug reference**: none.
- **Test**: the test expects a decode error for the rows of NBT-STR-007 with that result.
- **Experiment**: write the two names into two chests of a region file. Start the server, read each name with
  `data get block`, change a block of the column, stop the server and read the file.

## 13. Unresolved

None.
