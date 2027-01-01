# mcrs_minecraft_nbt_path

NBT paths such as `Inventory[0].id`: parse a path from text, then select, get or
create, and set values on NBT tags. The crate is `no_std`, needs `alloc` and has no
features.

The crate is at version 0.x. The API has no stability promise and can change in any
release.

## Example

```rust
use mcrs_minecraft_nbt_path::NbtPath;
use mcrs_minecraft_snbt::parse_tag;

let mut root = parse_tag("{pos:{x:1}}").unwrap();
let path: NbtPath = "pos.x".parse().unwrap();

path.set(&mut root, &parse_tag("7").unwrap()).unwrap();

assert_eq!(root, parse_tag("{pos:{x:7}}").unwrap());
```

## Limits

A path does not make a tree deeper than 512 levels.

## License

Licensed under either of Apache License, Version 2.0 (`LICENSE-APACHE`) or the MIT
license (`LICENSE-MIT`) at your option.
