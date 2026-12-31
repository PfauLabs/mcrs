# mcrs_minecraft_wire

The `Encode` and `Decode` traits of the Minecraft: Java Edition protocol, the
variable-length integers, and the codecs for primitives, strings, sequences
and maps. The crate is `no_std` and needs `alloc`.

The crate knows no game types. A crate that owns a type implements the traits
for it, usually with the derive macros that this crate re-exports.

Every codec returns `Error`. `Error::kind` gives an `ErrorKind` that a caller
can match on, and `Error::context` gives the fields that led to the error.

A `Sink` takes the bytes that an encoder writes.

The crate is at version 0.x. The API has no stability promise and can change in any
release.

## Example

```rust
use mcrs_minecraft_wire::{Decode, Encode, VarInt};

let mut bytes = Vec::new();
VarInt(300).encode(&mut bytes).unwrap();

assert_eq!(bytes, [0xac, 0x02]);
assert_eq!(VarInt::decode(&mut bytes.as_slice()).unwrap(), VarInt(300));
```

## Features

All features are off by default.

- `bytes`: makes `BytesMut` a sink.
- `glam`: adds the codecs of the vectors.
- `uuid`: adds the codecs of `Uuid`.
- `serde`: adds the serde traits to `Bounded`, `VarInt` and `VarLong`.
- `voxel`: adds the codecs of the voxel positions, and `BlockStateNumber`, the block
  state id as a packet carries it.
- `resource`: adds the codecs of resource locations and registry ids.
- `std`: turns on the `std` feature of `glam` and `mcrs_voxel` when they are present.

## Limits

`MAX_NESTING` is the largest nesting depth of a decoded value.

## License

Licensed under either of Apache License, Version 2.0 (`LICENSE-APACHE`) or the MIT
license (`LICENSE-MIT`) at your option.
Code adapted from [valence](https://github.com/valence-rs/valence) keeps its own
MIT notice in `LICENSE-VALENCE-MIT`.
