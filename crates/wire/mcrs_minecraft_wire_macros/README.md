# mcrs_minecraft_wire_macros

Derive macros for the `Encode` and `Decode` traits of `mcrs_minecraft_wire`.
The code that they make names `mcrs_minecraft_wire`, so your crate depends on it.
`mcrs_minecraft_wire` re-exports the two macros. The crate has no features.

The crate is at version 0.x. The API has no stability promise and can change in any
release.

## Example

```rust
use mcrs_minecraft_wire::{Decode, Encode};

#[derive(Debug, PartialEq, Encode, Decode)]
struct Ping {
    time: i64,
}

let mut bytes = Vec::new();
Ping { time: 7 }.encode(&mut bytes).unwrap();

assert_eq!(Ping::decode(&mut bytes.as_slice()).unwrap(), Ping { time: 7 });
```

## License

Licensed under either of Apache License, Version 2.0 (`LICENSE-APACHE`) or the MIT
license (`LICENSE-MIT`) at your option.
Code adapted from [valence](https://github.com/valence-rs/valence) keeps its own
MIT notice in `LICENSE-VALENCE-MIT`.
