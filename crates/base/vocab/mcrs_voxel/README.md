# mcrs_voxel

Position types of a voxel world: blocks, 16-block sections, positions in a section,
columns and regions. The crate also has the block box, the block state id and a table
that a block state id indexes. The crate is `no_std` and needs `alloc`.

The crate is at version 0.x. The API has no stability promise and can change in any
release.

## Example

```rust
use mcrs_voxel::{BlockPos, ColumnPos, SectionPos};

let block = BlockPos::new(100, 64, -3);

assert_eq!(SectionPos::from(block), SectionPos::new(6, 4, -1));
assert_eq!(ColumnPos::from(block), ColumnPos::new(6, -1));
```

## Features

All features are off by default.

- `std`: uses the math functions of `std` in `glam`.
- `bevy`: adds Bevy ECS derives to the types.

## License

Licensed under either of Apache License, Version 2.0 (`LICENSE-APACHE`) or the MIT
license (`LICENSE-MIT`) at your option.
Code adapted from [valence](https://github.com/valence-rs/valence) keeps its own
MIT notice in `LICENSE-VALENCE-MIT`.
