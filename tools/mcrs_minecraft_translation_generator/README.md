# mcrs_minecraft_translation_generator

Writes the remap tables and the Rust tables of the protocol translation hops from the stored
schemas of `assets/mcrs/protocol_translation`.

```sh
cargo run -p mcrs_minecraft_translation_generator
```

The generated tables of the core crate hold the tags that the short update tags packet keeps.
The generator joins `core_tags.json` of each protocol in `manifest/client_tags.json` with that
file.

The generator reads `assets/mcrs/protocol_translation` and `assets/minecraft/version.json`,
and needs no network. It writes `assets/mcrs/protocol_translation/remap.bin`, the file
`generated/tables.rs` of the crate `mcrs_minecraft_protocol_translation_core`, the file
`generated/registry_ids.rs` of the crate `mcrs_minecraft_protocol_layout`, and the file `generated/tables.rs` of each hop crate
`mcrs_minecraft_protocol_translation_77N`. `registry_ids.rs` holds the named registry ids of each
version once. The `tables.rs` of a hop also holds `ITEM_PACKETS`, the ids of the packets that
carry item stacks. It writes `generated/packet_ids.rs` of the crates `mcrs_minecraft_protocol_clientbound` and `mcrs_minecraft_protocol_serverbound`: the id constants and the name tables of each version, one direction in each crate. It also writes `generated/option_forms.rs` of the crate `mcrs_minecraft_particle` and
`generated/command_arguments.rs` of the crate `mcrs_minecraft_command_tree`: the option form of
each particle type and the property form of each command argument type, keyed by the ids of each
version. The particle forms come from `data/option_forms.json` of the particle crate, keyed by
name. The argument forms of the native version come from `ArgumentForm::of_key`. The forms of the
older versions are a table of the generator, keyed by name. `registry_ids.rs` also holds, for each version, the ids of the blocks whose block entity type is new in that version. A subset that a specification chooses is code in the hop crate, and the generator does not read it. Run it after `mcrs_minecraft_update translation` and after a change of a
manifest file. The output holds no clock value, so a second
run writes the same bytes.
