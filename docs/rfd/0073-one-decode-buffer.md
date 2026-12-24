# RFD 73: One decode buffer for typed data

- Authors: andreypfau
- State: published
- Labels: codec, architecture, crate

This RFD states how a decoder keeps a value whose type a sibling field selects. Read it before you
write a `Deserialize` that looks at one field before it reads the others.

## Terms

- **Buffer**: a value that keeps the input of a decoder until its type is known.
- **Tag field**: the field that selects the type of the value, for example `type` or `action`.
- **Raw NBT**: a value that has no shape in this repository, for example `custom_data`.

## Problem

Two buffers existed.

- The tagged enums of the registries used `Buffered`, which keeps each value of JSON and of NBT.
- Texts, dialogs, environment attributes, timelines and loot conditions used `NbtTag`.

NBT has no `null`. A JSON value that went through `NbtTag` thus failed on a `null` that the game
accepts, or it lost the difference between an absent field and a `null` field. The numbers of JSON
also became NBT numbers of one width.

`Buffered` was in the registry crate, but it does not use a registry. A text is in the Wire layer,
so it could not use `Buffered`.

## Determination

1. **`mcrs_minecraft_dispatch` is the one home of the buffer.** It is in the Wire layer. It has the
   buffer, the read of a tagged enum and the write of a tagged enum. `mcrs_minecraft_dispatch_derive`
   has the attribute macro `dispatch`.
2. **A decoder of typed data buffers in `Buffered`, never in `NbtTag`.** The rule covers a data pack
   file, a synced registry entry and a text.
3. **`NbtTag` is for raw NBT.** There, a `null` is an error (REG-FLD-011).
4. **The registry crate keeps no re-export.** Each user names the crate of the buffer.
5. **A `null` in a field of a JSON struct reads as an absent field (REG-FLD-011).** The buffer
   drops the entry when it reads a struct, and it keeps the entry when it reads a map.
6. **A type that serde would buffer itself uses the `buffered` attribute.** The rule covers an
   untagged enum, an internally tagged enum and a struct with a flattened field. The buffer of serde
   keeps a `null` entry, so the decoder reads `Buffered` and decodes the chosen form from it.
7. **An adapter of a value of several forms keeps the form of its source.** The form is JSON or
   NBT. The adapter gives a map or a sequence to `MapFormDeserializer` or `SeqFormDeserializer`,
   and a scalar to `BufferedDeserializer`. The deserializers of serde always report JSON.

## Rejected options

- **Skip `null` in the read of `NbtTag`.** Raw NBT must refuse a `null`.
- **Put the buffer into `mcrs_minecraft_nbt_serde`.** The tagged read needs the names of resources.
  The NBT format does not.
- **Use `serde_json::Value`.** It loses the widths and the arrays of NBT.

This RFD is step 1 of issue #1112.
