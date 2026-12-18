---
name: rust-style
description: The Rust style of mcrs - where it differs from the Google Rust Style Guide - counters, traits, public paths, new crates, types, macros and canonical homes. Load when writing new Rust, cutting a crate, naming a public item, or reviewing a Rust diff. Triggers - rust style, style review, new crate, naming, bool parameter, magic value, extension trait, trait.
---

# Rust style for mcrs

Follow the [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html),
except where this file or `AGENTS.md` says otherwise. `AGENTS.md` wins on a conflict.

## Errors

- Library code returns `Option` or `Result`. `assert!` and `debug_assert!` appear only in
  tests, or behind an invariant that cannot fail; each gets a message that says why it holds.
- Counters use `checked_*` and return an error, or `wrapping_*` for ids that wrap by design.
  Never use a bare `+=` that can overflow.

## Traits

- An extension trait is only for a type of another crate. It ends in `Ext`.

## Files and crates

- One public path per item. Either the modules are private and each item is re-exported at the
  root, or the modules are public and nothing is re-exported. Prefer the first form.
- A new crate gets `[lints] workspace = true`, `[lib] doctest = false`, an entry in
  `[workspace.dependencies]`, and `#![no_std]` with `alloc`, or a commit message that names the
  dependency that needs `std`. A crate under `crates/{base,wire,network,data,rules}` is in
  the no-Bevy check without an edit. A crate elsewhere that must stay free of Bevy goes in
  `NO_BEVY_OUTSIDE_LAYERS` in `xtask/src/checks.rs`.

## Types and names

- A `bool` parameter that does not say what `true` means is an enum, or two named functions.
- No magic values: no `Option<Result<T, ()>>`, no `Option<Option<T>>`, no `char` or `u8` codes,
  and no `bool` field that picks a variant. Give the states names.
- A returned tuple that is not a pair by nature is a struct. A tuple inside a table row, a
  `Vec` or an `Option` on a packet is a struct.

## Macros

- A macro is acceptable only for long repeated `From` or trait impls. A macro never takes a
  function body as `tt`.

## Canonical homes

Search these crates before you write a helper.

- Math (`lerp`, floor division, clamp): `mcrs_minecraft_numeric`; `lerp`, `Divisor` (with `floor_div` and `floor_mod`), `clamp_f32`.
- Default check for serde: `mcrs_minecraft_codec`; `is_default`.
- Directions and axes: `mcrs_minecraft_core`; `Direction`, `Axis`.
- Block, section, local and column positions: `mcrs_voxel`; `BlockPos`, `SectionPos`, `LocalPos`, `ColumnPos`. The chunk position type is `ColumnPos`.
- Resource location parsing: `mcrs_minecraft_resource`; `ResourceLocation::read`.
- Var-int: `mcrs_minecraft_wire`; `VarInt`.
- Random sources: `mcrs_minecraft_random`; `Random`.
- Atomic file write: `mcrs_atomic_file`; `write_atomic`.
