# mcrs_minecraft_resource

Resource locations such as `minecraft:stone`, resource keys, tag keys, registry
keys and the set of enabled feature flags. The crate is `no_std` and needs `alloc`.

The crate is at version 0.x. The API has no stability promise and can change in any
release.

## Example

```rust
use mcrs_minecraft_resource::ResourceLocation;

let location = ResourceLocation::read("stone").unwrap();

assert_eq!(location.namespace(), "minecraft");
assert_eq!(location.path(), "stone");
assert!(ResourceLocation::read("Not Valid").is_err());
```

## Features

All features are off by default.

- `bevy`: adds Bevy ECS derives to the types.

## License

Licensed under either of Apache License, Version 2.0 (`LICENSE-APACHE`) or the MIT
license (`LICENSE-MIT`) at your option.
