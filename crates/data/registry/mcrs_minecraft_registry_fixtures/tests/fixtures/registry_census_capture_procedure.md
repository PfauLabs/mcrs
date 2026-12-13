# Capture of `registry_census.bin`

The file holds the entries of the registries whose numeric ids cross the wire, in id order,
and the attributes with their limits. The test `it/game_registries/census.rs` reads it. It
pins the entity types, the items that the mobs of the shipped structures carry, the villager
types and professions, and the attributes. It also checks that the `cat_variant` and
`cat_sound_variant` assets, sorted by id, are in the registration order of the game.

## Recapture

```sh
cargo run -p mcrs_minecraft_update -- recapture registry_census
```

The task `dumpRegistryCensus` of `tools/vanilla-oracle` writes the file. No server or client
starts. A run is deterministic.

## Registries

The position of an entry in its list is the id that the wire carries for it.

| Registry | Entries |
| --- | --- |
| `minecraft:entity_type` | 161 |
| `minecraft:item` | 1658 |
| `minecraft:villager_type` | 7 |
| `minecraft:villager_profession` | 15 |
| `minecraft:attribute` | 40 |
| `minecraft:cat_variant` | 11 |
| `minecraft:cat_sound_variant` | 2 |

The two cat registries are data registries. The capture loads them from the data pack, so
the entries are sorted by id, as a server registers them.

## Binary layout

Little-endian. `f64` is the IEEE 754 value. `str` is a `u32` byte length, then UTF-8 bytes.

```
magic            8 bytes, ASCII "MCREGCE0"
format_version   u32   1
world_version    u32   data version of the game

registry_count   u32
repeated registry_count times:
  registry_id    str
  entry_count    u32
  entry_ids      str * entry_count   in id order

attribute_count  u32
repeated attribute_count times, in attribute id order:
  id             str
  default        f64
  min            f64
  max            f64
  syncable       u8    1 when the client syncs the attribute
```

The file ends after the last attribute.
