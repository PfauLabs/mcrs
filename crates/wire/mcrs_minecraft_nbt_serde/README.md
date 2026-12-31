# mcrs_minecraft_nbt_serde

A serde format for NBT. It reads a value from bytes, from a stream, from a gzip
file or from a `Tag`, and it writes a value to bytes, to a gzip file or to a `Tag`.
The crate needs `std` and has no features. The example needs `serde` with the
`derive` feature.

The crate is at version 0.x. The API has no stability promise and can change in any
release.

## Example

```rust
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt_serde::{from_network, write_network};
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Player<'a> {
    name: &'a str,
    health: f32,
}

let player = Player {
    name: "Alex",
    health: 20.0,
};
let mut bytes = Vec::new();
write_network(&player, &mut bytes).unwrap();

let mut budget = Budget::default();
let read: Player = from_network(&mut bytes.as_slice(), &mut budget).unwrap();

assert_eq!(read, player);
```

## Limits

- Depth: a value nests at most 512 levels.
- Budget: each read takes a `Budget` of `mcrs_minecraft_nbt`.
- Size: a write of more than 2 GiB is an error. `from_stream` and `from_gzip` take a
  limit for the number of bytes; `DEFAULT_INFLATE_LIMIT` is 100 MiB.
- The writer can call `Serialize` more than one time for one value. Each call must
  give the same data.
- `List` keeps the bytes of a list and decodes each element two times: one time as a
  check, and one time in `iter`. It suits small elements. Do not use it for whole chunk
  sections.

## License

Licensed under either of Apache License, Version 2.0 (`LICENSE-APACHE`) or the MIT
license (`LICENSE-MIT`) at your option.
