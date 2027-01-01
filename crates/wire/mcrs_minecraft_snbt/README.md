# mcrs_minecraft_snbt

Reads and writes stringified NBT (SNBT), the text form of NBT, as Minecraft: Java
Edition does. The crate is `no_std`, needs `alloc` and has no features.

The crate is at version 0.x. The API has no stability promise and can change in any
release.

## Example

```rust
use mcrs_minecraft_snbt::{parse_compound, write_compound};

let compound = parse_compound("{count:3}").unwrap();

let count = compound.get("count").and_then(|count| count.as_number());

assert_eq!(count.map(|count| count.to_i32()), Some(3));
assert_eq!(write_compound(&compound), "{count:3}");
```

## License

Licensed under either of Apache License, Version 2.0 (`LICENSE-APACHE`) or the MIT
license (`LICENSE-MIT`) at your option.
