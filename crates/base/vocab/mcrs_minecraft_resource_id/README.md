# mcrs_minecraft_resource_id

Dense numeric ids of registry entries and tags, with the traits that resolve a
name to an id and an id back to a name. You implement the traits for your
registries. The crate is `no_std`, needs `alloc` and has no features.

The crate is at version 0.x. The API has no stability promise and can change in any
release.

## Example

```rust
use mcrs_minecraft_resource_id::Id;

struct Block;

let id = Id::<Block>::checked(5, 100).unwrap();

assert_eq!(id.index(), 5);
assert_eq!(id.narrow(), Ok(5u8));
assert!(Id::<Block>::checked(100, 100).is_none());
```

## Limits

An id is a 16-bit number.

## License

Licensed under either of Apache License, Version 2.0 (`LICENSE-APACHE`) or the MIT
license (`LICENSE-MIT`) at your option.
