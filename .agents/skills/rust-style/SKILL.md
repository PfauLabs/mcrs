---
name: rust-style
description: The Rust style of mcrs - the Google Rust Style Guide plus the rules where mcrs differs - panics, ownership, comments, traits, files and crates, types, canonical homes and the review checklist. Load before writing new Rust, cutting a crate or a module, naming a public item, or reviewing a Rust diff. Triggers - rust style, style review, crate boundary, module layout, naming, bool parameter, magic value, glob import, extension trait, trait, comment.
---

# Rust style for mcrs

Follow the [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html).
This file lists only where mcrs differs from it or adds to it. `AGENTS.md` wins on a conflict.

These rules are constraints on a design, not targets. "Architecture before metrics" of
`AGENTS.md` applies to each of them. Fewer files, fewer lines or fewer findings is not a goal.

## Errors and panics

- Library code never panics. No `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!` or
  out-of-bounds indexing outside tests. The rule "Prefer `expect` over `unwrap`" of the guide,
  and its panic for a violated invariant, do not apply to library code.
- Shape the data so that an internal invariant needs no panicking operation.
- Counters use `checked_*` and return an error, or `wrapping_*` for ids that wrap by design.
  Never use a bare `+=` that can overflow.
- Tests and developer-only binaries may panic.
- Every `assert!` and `debug_assert!` gets a message that says why the condition holds.

## Ownership and dispatch

- No `Rc`, `Arc`, locks or interior mutability, and no `dyn` or `Any`, as `AGENTS.md` says.
  The exceptions of the guide for shared ownership and for `dyn Trait` do not apply.
- A callback is a `fn` pointer or a `SystemId`.

## Comments and documentation

- No comments and no doc comments outside `examples/`: no `//`, `/* */`, `///` or `//!`. The
  `comments` check of `xtask` rejects them. The documentation rules of the guide, and its inline
  comment on a `bool` argument, do not apply.
- The one allowed comment is `// SAFETY:` on each `unsafe` block or impl, also in tests.
- A reason that the code cannot show goes where "Code that reads without help" of RFD 2 says.
- Add an `#[expect]` only where a published rule allows it.

## Traits

- A trait that a crate defines has a reason of RFD 51: a generic bound that two types of
  production code implement, or one type of production code and a planned user. A `Self` type in
  another crate is also a reason. An impl for a test type does not count.
- An extension trait is only for a type of another crate. It ends in `Ext`.
- Without a reason, the methods are an inherent impl.

## Files and crates

- Crate boundaries follow RFD 51. The Chromium rule "Prefer small crates" of the guide does not
  apply.
- `src/` is flat, as RFD 51 says. The advice of the guide to cut a crate that needs
  subdirectories does not apply.
- A 16th entry gets the redesign of RFD 51. Never answer it with a subdirectory, a module
  behind `cfg`, a merge of files or a cut only for the count.
- A file holds code that a reader follows together, and has the name of its concept. RFD 51,
  section "Inside a crate", replaces "primary item" of the guide.
- A file over the limit of `long-file` divides by concept. Do not split a flat `match` only to
  meet a number.
- One public path per item. Either the modules are private and each item is re-exported at the
  root, or the modules are public and nothing is re-exported. Prefer the first form.
- A lower crate never depends on a higher one for a helper. Move the helper to the crate that
  owns its concept.
- A new crate gets `[lints] workspace = true`, `[lib] doctest = false`, an entry in
  `[workspace.dependencies]`, and `#![no_std]` with `alloc`, or a commit message that names the
  dependency that needs `std`. A crate without Bevy goes in `NO_BEVY_PACKAGES` in
  `xtask/src/checks.rs`.

## Imports

- The Bevy preludes (`bevy_ecs::prelude::*`, `bevy::prelude::*`) are allowed. Do not define a
  prelude of our own.

## Types and names

- A `bool` parameter that does not say what `true` means is an enum, or two named functions.
- No magic values: no `Option<Result<T, ()>>`, no `Option<Option<T>>`, no `char` or `u8` codes,
  and no `bool` field that picks a variant. Give the states names.
- A tuple inside a table row, a `Vec` or an `Option` on a packet is a struct.
- A public error is short plain English. Translated `Text` is rendered elsewhere.
- A layer-5 engine is generic over the set that the application supplies, with no default that
  names vanilla.
- No single-letter names except trivial closures and loop indices.
- A type does not reuse the name of a type that its users import from another crate.

## Macros

- A macro is acceptable only for long repeated `From` or trait impls. A macro never takes a
  function body as `tt`.

## Canonical homes

Search these crates before you write a helper. One line: need, crate, item.

- Math (`lerp`, floor division, clamp): `mcrs_minecraft_numeric`; `lerp`, `floor_div`, `clamp_f32`.
- Default check for serde: `mcrs_minecraft_codec`; `is_default`.
- Directions and axes: `mcrs_minecraft_core`; `Direction`, `Axis`.
- Block, section, local and column positions: `mcrs_voxel`; `BlockPos`, `SectionPos`, `LocalPos`, `ColumnPos`. The chunk position type is `ColumnPos`.
- Resource location parsing: `mcrs_minecraft_resource`; `ResourceLocation::read`.
- Var-int: `mcrs_minecraft_wire`; `VarInt`.
- Random sources: `mcrs_minecraft_random`; `Random`.
- Atomic file write: `mcrs_atomic_file`; `write_atomic`.

## Review checklist

Run the checklist on `git diff origin/main...HEAD`. Report each finding as
`path:line — rule — change`, ranked by impact:

1. Project rules: panics, overflow, allocation on hot paths, `Arc`/`dyn`, layering, comments
   outside `examples/`.
2. Architecture before metrics: an abstraction, a file or a crate whose only reason is a rule
   or a lint, or a change that lowers a finding and keeps the problem.
3. Crate boundaries: a new crate or a cut without a reason of RFD 51, a subdirectory in `src/`,
   an evasion of the count.
4. Traits: a trait without a reason of RFD 51, an extension trait for a type of the crate.
5. Files: code in non-leaf modules, a file that holds unrelated concepts, two public paths.
6. The rules above that differ from the guide, then the guide itself.
