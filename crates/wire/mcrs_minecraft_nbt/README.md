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
