---
paths:
  - "crates/wire/core/mcrs_minecraft_codec/**"
  - "crates/data/block/mcrs_minecraft_block_entity/**"
  - "crates/**/mcrs_minecraft_*registr*/**"
  - "crates/wire/mcrs_minecraft_nbt/**"
  - "crates/wire/mcrs_minecraft_snbt/**"
  - "crates/wire/mcrs_minecraft_nbt_path/**"
  - "crates/data/registry/mcrs_minecraft_datapack/**"
  - "crates/data/registry/mcrs_minecraft_pack_file/**"
  - "crates/data/worldgen/mcrs_minecraft_biome_file/**"
  - "crates/data/registry/mcrs_minecraft_model_file/**"
  - "crates/wire/mcrs_minecraft_text/**"
  - "crates/wire/mcrs_minecraft_text_flatten/**"
  - "crates/data/variant/mcrs_minecraft_loot/**"
  - "crates/data/world/mcrs_minecraft_environment/**"
  - "crates/data/world/mcrs_minecraft_environment_attribute/**"
  - "crates/data/world/mcrs_minecraft_dimension/**"
  - "crates/data/world/mcrs_minecraft_dimension_environment/**"
  - "crates/data/item/mcrs_minecraft_item_predicate/**"
  - "crates/data/variant/mcrs_minecraft_predicate/**"
  - "crates/data/block/mcrs_minecraft_block_predicate/**"
  - "crates/data/worldgen/mcrs_minecraft_value_provider/**"
  - "crates/data/item/mcrs_minecraft_enchantment/**"
  - "crates/rules/entity/mcrs_minecraft_damage/**"
  - "crates/**/mcrs_minecraft_worldgen*/**"
  - "crates/wire/mcrs_minecraft_protocol/**"
  - "crates/data/protocol/mcrs_minecraft_protocol_field/**"
  - "crates/data/protocol/mcrs_minecraft_protocol_clientbound/**"
  - "crates/data/protocol/mcrs_minecraft_protocol_serverbound/**"
  - "crates/wire/mcrs_minecraft_wire/**"
  - "crates/data/storage/mcrs_minecraft_save/**"
  - "crates/data/storage/mcrs_minecraft_anvil/**"
  - "crates/data/world/mcrs_atomic_file/**"
  - "crates/data/world/mcrs_minecraft_structure_piece/**"
---

# Serde is the codec

The game describes each data shape once, and that one description drives the data pack JSON,
the NBT in the save and the network buffer. Serde plays that role here. A type with
`Serialize` / `Deserialize` reads from `serde_json`, writes through `mcrs_minecraft_nbt`, and
crosses the wire without a second parser.

- **A value that is either a bare scalar or a full object** is a hand-written `Deserialize` plus
  a symmetric `Serialize`, so the two shapes round-trip unchanged. `TimeMarker` in
  `crates/data/world/mcrs_minecraft_environment/src/time_marker.rs` is the model in this repository.
- **A value whose type depends on a sibling is still typed.** When a map key chooses the type of
  its value (a timeline keyframe is parsed into the type of the attribute that is its key), use
  `DeserializeSeed`: a `MapAccess` visitor reads the key, resolves what it selects, and calls
  `next_value_seed` with it. "The type is only known at runtime" is a reason for a seed, never a
  reason to keep `serde_json::Value`.
- **Raw retention does not buy round-trip fidelity.** Make the codec symmetric and test it; do
  not keep bytes as a substitute. A transport frame with a symmetric typed codec, such as
  `WireStack` of `mcrs_minecraft_item_stack_wire`, is not raw retention.
- **A typed view of stored data drops the keys that it does not model.** A save and a player can
  hold such keys. Keep the stored compound as the truth and derive the view from it, as
  `SavedBlockEntity` does.
- **A check at the entry of external data proves the whole decode.** A check of the id alone is not
  sufficient.
- **A shared type goes to the lowest crate that needs it,** not beside its first user.
- **The reader of a file of the save lives in `mcrs_minecraft_save`,** also when an example is its
  first user. `read_forced_columns` is the model.
- An unknown field in a data pack file is ignored. A missing or malformed known field is a loud
  error at load. Do not put `deny_unknown_fields` on a type read from a data pack.
