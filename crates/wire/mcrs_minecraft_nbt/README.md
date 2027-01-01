# mcrs_minecraft_nbt

The NBT of Minecraft: Java Edition. A read checks the bytes one time and then lends
them: `NetworkTag`, `EncodedTag` and `TagView` do not copy the input. `Tag` and
`Compound` are an owned tree for code that edits. The crate is `no_std` and needs
`alloc`.

The crate is at version 0.x. The API has no stability promise and can change in any
release.

## Example

```rust
use mcrs_minecraft_nbt::{Budget, Compound, Content, Index, TagView};

let mut compound = Compound::new();
compound.insert("answer", 42);
let mut bytes = Vec::new();
compound.write_network(&mut bytes).unwrap();

let mut index = Index::default();
let mut budget = Budget::default();
let (_, view) = TagView::read(&mut bytes.as_slice(), &mut budget, &mut index).unwrap();
let answer = view.as_compound().and_then(|root| root.get("answer"));

assert!(matches!(answer.map(TagView::content), Some(Content::Int(42))));
```

`Index` is a buffer of the caller. Use one value for many reads.

## Skip a value

`EncodedTag::read_payload` is also the skip. It moves the input to the end of the
value and allocates nothing. `level` is the number of lists and compounds around the
value, so it is 1 for a value of the root compound.

```rust
use mcrs_minecraft_nbt::{Budget, EncodedTag, Kind, ReadError};

let mut input: &[u8] = &[0, 2, b'h', b'i', 7];
EncodedTag::read_payload(&mut input, Kind::String, 1, &mut Budget::unlimited()).unwrap();
assert_eq!(input, [7]);

let mut cut: &[u8] = &[0, 2, b'h'];
let result = EncodedTag::read_payload(&mut cut, Kind::String, 1, &mut Budget::unlimited());
assert_eq!(result, Err(ReadError::UnexpectedEnd));
assert_eq!(cut, [0, 2, b'h']);
```

An error does not move the input. When the input is the start of a longer NBT, a
caller can get more bytes after `UnexpectedEnd` and read the same value again.

## Arrays of a known length

`as_chunks` of `BigEndian` gives the elements as a slice of big-endian bytes. A
conversion of that slice checks the length.

```rust
use mcrs_minecraft_nbt::IntArray;

let position = IntArray::from(vec![3, -5]);
let position = <[[u8; 4]; 2]>::try_from(position.view().as_chunks())
    .ok()
    .map(|elements| elements.map(i32::from_be_bytes));

assert_eq!(position, Some([3, -5]));
```

## Features

All features are off by default.

- `serde`: adds `Serialize` and `Deserialize` to `Tag` and `Compound`.
- `wire`: adds `Encode` and `Decode` of `mcrs_minecraft_wire`, and the conversions
  of the errors to its error.

## Limits

- Depth: a value nests at most 512 levels (`MAX_DEPTH`).
- Budget: a read counts bytes and tags against a `Budget`. `Budget::default` is
  33554432 bytes and 262144 tags. `Budget::unlimited` does not limit the read.
  `Decode` of `Tag`, `Compound` and `NetworkTag` uses no budget. To read untrusted
  bytes, call `NetworkTag::read` or `TagView::read` with a budget.
- Size: a write of more than 2 GiB gives `WriteError::TooLarge`.
- Strings: a string or a key has at most 65535 bytes of modified UTF-8. A read that
  keeps or decodes a text also refuses a text whose written form is longer.
- `get(i)` of a list of strings, arrays or lists goes through the elements before
  `i`. Use `iter` to read all elements.

## License

Licensed under either of Apache License, Version 2.0 (`LICENSE-APACHE`) or the MIT
license (`LICENSE-MIT`) at your option.
