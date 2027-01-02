# RFD 21: Close the text crate with file placement, without a cut

- Authors: andreypfau
- State: published
- Labels: crate, text
- Superseded in part by: RFD 92 (the trait `IntoText`)

This RFD replaces the crate cut of RFD 12. `mcrs_minecraft_text` stays one crate. Nine small
files move into the file of the type that uses them, `color.rs` moves into `style.rs`, and `src/`
goes from 23 entries to 13. No
lint exception is necessary. Read this RFD before you move a file of the text crate, split the
text crate, or move the crates of `crates/wire`.

The author read the code on the branch `deslop` at commit `9ff37c970`. The author read RFD 14
with determinations 1 to 19. A scratch copy of that commit gave each lint result of this RFD.
The scratch copy is not in the repository.

## Problem

`src/` of `mcrs_minecraft_text` holds 23 entries. The crate rule of RFD 14 allows 15. The
baseline `.deslop-please.allow` holds the line `wide-directory crates/wire/mcrs_minecraft_text/src/`,
and RFD 14 allows no such line.

RFD 12 cut the crate into three crates: content, events and the text. RFD 14, determination 7,
fails that cut: no production crate builds with one part and without the others. So the crate
needs a new design.

One more piece of work waits for the text crate. Step 2 of RFD 14 moves the crates of
`crates/wire` into five sub-group directories. That step waits for the crates that RFD 12 adds.

## What is known

Each count is a measurement at commit `9ff37c970`. `<inverse X>` is this command, less `X`
itself:

```sh
CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER= \
  cargo tree -i X -e normal --prefix none | cut -d' ' -f1 | sort -u
```

A row marked "by script" comes from a script. The script reads the `use` trees of each Rust
file outside test code. It also reads the normal edges of `cargo metadata`.

### What RFD 12 already did

- Steps 2 and 3 of RFD 12 are in the branch. `TextContent<T>`, `TranslateArg<T>`,
  `HoverEvent<I, T>`, `Style<I, T>` and `TextNode<I, T>` take the child text as a parameter.
  `Text<I>` is the one type that closes the tree.
- Step 1 of RFD 20 put the impls of `Resolve` and `FromWire` into the files of their types.
- The baseline holds no `module-cycle` line and no `tangle` line for the crate. Only the
  `wide-directory` line stays.
  `deslop-please mcrs_minecraft_text --target x86_64-unknown-linux-gnu` reports 1 error.
- Step 3a of RFD 12 did not run. `mcrs_minecraft_protocol_game/src/text.rs` still holds
  `pub use mcrs_minecraft_text::*`.

### No vocabulary cut has a witness

| Fact | How it is known |
|-|-|
| 113 crates are above `mcrs_minecraft_text`. 34 of them depend on it directly. | `<inverse mcrs_minecraft_text>`; the same command with `--depth 1` |
| 30 of the 34 direct users name `Text` outside test code. | by script |
| The other 4 are `console`, `game_registries`, `protocol_game` and `server`. Each is above `mcrs_minecraft_item` or `mcrs_minecraft_protocol`, and both name `Text`. | by script |
| So each of the 113 crates pays for `Text`. | by script: 113 of 113 |
| The lowest crates that name `Text` are `command`, `instrument`, `protocol`, `text_bedrock`, `text_flatten` and `trim`. | by script |

The script also tested five groups of public items, each as a part. The groups are the colour
types, the content types, the style types, the event types and the traits of `text_types.rs`.
For each group, the number of crates that pay for the group and do not pay for `Text` is 0.

The reason is in the data, not in the module graph. A text node holds its content and its style.
The style holds a click event and a hover event. A hover event holds a text. So `Text` names
each vocabulary type, and the vocabulary cannot be an upper part. The vocabulary can be a lower
part only with a witness, and each user of a vocabulary type also holds a `Text`. The open
recursion of RFD 12 removed the edge from `style.rs` to `text.rs`. It did not give a user that
holds a style and no text.

### The one part that passes the strict test

`RawText` is a text in its network form, kept as bytes. `raw_text.rs` names `Text` in
`from_text` and `to_text`. No other file of the crate names `RawText`.

| Fact | How it is known |
|-|-|
| 13 production crates name `RawText` outside test code. `inventory_client` names it in a test only. | `grep -rlw RawText crates tools examples xtask`, sorted by crate |
| All 13 are above `mcrs_minecraft_protocol_game`, or are that crate. | by script |
| `mcrs_minecraft_protocol` is in the `<inverse>` list of none of the 13. It names `Text` in three packet files. | `<inverse>` of each of the 13 |
| 68 of the 113 crates are in the `<inverse>` list of none of the 13. | the union of the 13 lists |
| 3 of the 13 get `RawText` only through the glob of `mcrs_minecraft_protocol_game::text`. | by script |

So `RawText` is an upper part, and `mcrs_minecraft_protocol` is a witness of the lower part
alone (RFD 14, determination 13). The part has no dependency of its own. It is one file of 55
lines.

### The placement rule on this crate

RFD 14, determinations 9 and 17: a type that exactly one other file of its crate names lives in
that file. A name is a parameter or a result. A field or a body use is not a name.

In the table, "names" and "holds" list the other files of the crate. `lib.rs` is not counted.

| File | Lines | Item | Names it | Holds it in a field |
|-|-|-|-|-|
| `declared_style` | 9 | `DeclaredStyle` | `style`: result of `Style::declared` | none |
| `text_node` | 123 | `TextNode` | `text`: target of the `Deref` of `Text` | `text` |
| `translate_arg` | 114 | `TranslateArg` | `text`: parameter of `Text::translate_args` | `text_content` |
| `data_source` | 41 | `DataSource` | `text`: parameter of `Text::nbt` | `text_content` |
| `color` | 390 | `Color` and three more types | `into_text`: parameter of `IntoText::color` and `default_color` | `style` |
| `glyph_font` | 9 | `GlyphFont` | none | `style` |
| `scoreboard_value_content` | 9 | `ScoreboardValueContent` | none | `text_content` |
| `dialog_ref` | 10 | `DialogRef` | none | none. `item_hover` binds it as the associated type `Dialog`. |
| `object_info` | 86 | `ObjectInfo` | none | `text_content`, `glyph_font` |
| `chat_character` | 3 | the function `is_allowed_chat_character` | no type | `click_event` calls it |
| `wire` | 17 | the impls of `Encode` and `Decode` for `Text` | no item of its own | |
| `discriminator` | 21 | five private functions | no type | `data_source` and `object_info` call them |
| `tagged_compound` | 24 | two private functions | no type | `click_event` and `hover_event` call them |

The other files are `click_event`, `hover_event`, `style`, `text_content`, `text_types`,
`item_hover`, `into_text`, `raw_text` and `text`. No single file names the primary type of one
of them, so the rule moves none. `ClickEvent`, `HoverEvent`, `Style` and `TextContent` each have
one holder, and each has `impl` blocks and a codec of its own. `GlyphFont`,
`ScoreboardValueContent`, `DialogRef` and `DeclaredStyle` have derives only.

### Lint results on the scratch copy

Each row is a run of `deslop-please mcrs_minecraft_text --target x86_64-unknown-linux-gnu`.

| Layout | Entries | Result |
|-|-|-|
| Today | 23 | `wide-directory` |
| The letter of determinations 9 and 17: the first five rows of the table move into the file that names them | 18 | `wide-directory`, and a new `module-cycle` of 4 modules: `into_text`, `style`, `text`, `text_content` |
| Only `declared_style` and `text_node` move | 21 | `wide-directory` |
| The readings A to D, with `color.rs` kept | 14 | "ok" |
| The readings A to D, with `color.rs` kept, without `raw_text.rs`, and a crate `mcrs_minecraft_text_raw` with `lib.rs` and `raw_text.rs` | 13 and 2 | "ok" for both crates |
| The layout of section "Proposal": the readings A to D, with `color.rs` in `style.rs` (678 lines) | 13 | "ok" |

- The cycle of the second row has a cause in the data. `text_content.rs` holds `TranslateArg`
  and `DataSource` in fields, and `text.rs` uses `text_content.rs`. `style.rs` and the node
  codec use `Color`, and `into_text.rs` uses `Text`.
- The second row, the third row and the last row were not compiled. The lint reads the source
  text.
- The layout with `color.rs` kept was compiled.
  `cargo check -p mcrs_minecraft_text --all-targets` passes.
  `cargo nextest run -p mcrs_minecraft_text` passes 3 tests. `deslop-please` reports "ok" on the
  host target and on `x86_64-unknown-linux-gnu`.
  `cargo check -p mcrs_minecraft_text_flatten -p mcrs_minecraft_text_bedrock -p mcrs_minecraft_protocol --all-targets`
  passes with no change to a caller.
- The longest files of that layout are `text.rs` (447 lines) and `text_content.rs` (442 lines).
- The crate holds two `#[expect]` attributes today: one in `lib.rs` for JSON in tests, and one
  in `text.rs` for the name of `Text::text`. The layout adds none and removes none.
- The scratch copy with `mcrs_minecraft_text_raw` built the two crates only. It built no caller.

### The glob of step 3a, counted again

RFD 12 counted at commit `a0250e7e6`. The counts at `9ff37c970`:

- 40 files use the path `protocol_game::text::`. 27 of them import the alias `Text`.
- 31 files in 7 crates import another item through the glob. 4 of the 7 crates have no normal
  dependency on `mcrs_minecraft_text`: `chat_client`, `client_world`, `inventory_client` and
  `inventory_server`. `inventory_client` uses the glob in a test only.
- 2 files of `mcrs_minecraft_protocol_game` use `crate::text::RawText`.
- `lib.rs:47` of that crate re-exports the alias as `mcrs_minecraft_protocol_game::Text`. No
  file uses that path.

### The directory `crates/wire`

`crates/wire` holds 14 members: 13 crates and `bedrock/`. `ls crates/wire | wc -l` gives 14.
RFD 17 added `mcrs_minecraft_skin_textures`. This RFD adds no crate.

## Determination

The maintainer delegated the design decisions of this RFD to the coordinator. The coordinator
decided these points on 2026-12-06.

1. **The readings A, B, C and D of section "Proposal" are accepted.** They are determinations
   20 to 23 of RFD 14. Reading B also applies to existing code. A file that breaks it moves when
   a change next touches it. This RFD does not touch `landing_outcome.rs` of
   `mcrs_minecraft_falling_block`, and RFD 17 keeps its table.
2. **`Color` moves into `style.rs`.** This follows determination 9 of RFD 14 with no exception.
   The public module `color` ends. The crate root re-exports `Color`, `RgbColor`, `NamedColor`
   and `ColorError`. Three files in three crates change one import.
3. **No `RawText` crate.** The count closes without it. The type stays in `raw_text.rs`.
4. **The text crate stays one crate.** RFD 14, determination 7, fails the cut of RFD 12.
5. **Determinations 1, 3, 7 and 9 of RFD 12 are superseded.** The request for this RFD names
   them, and the coordinator confirms it. Determination 1 names the three crates of the failed
   cut. Determination 9 puts a function into one of them. So both end with the cut.

The state of each determination of RFD 12:

| Determination of RFD 12 | State |
|-|-|
| 1. Three crates in layer 2 | Superseded by this RFD. The crate stays one crate. |
| 2. The recursion is open | Stands. It is built. |
| 3. The cut between content and events | Superseded. RFD 14, determination 7. |
| 4. No re-export of the items that move | Stands. No item moves to another crate in this RFD. |
| 5. Each migration step is one commit | Stands. |
| 6. `From<Text<I>>` for `TranslateArg` ends | Stands. It is built. |
| 7. Three crates, after the objections review | Superseded. RFD 14, determination 7. |
| 8. No default for `T` on `Style` and `ResolvedStyle` | Stands. It is built. |
| 9. `is_allowed_chat_character` lives in `mcrs_minecraft_text_event` | Superseded. Section "Proposal" gives its file. |
| 10. Step 3a removes the glob | Stands. Step 2 of this RFD. |

This RFD also replaces three more parts of RFD 12: its crate map, its migration steps 4 and 5,
and the second and the third condition of its section "What would reopen this".

## Proposal

### One crate

`mcrs_minecraft_text` stays one crate with its name, its path in layer 2 and its dependencies.
No public item changes its path. `lib.rs` re-exports each item as today. The module `color` ends, and `lib.rs` re-exports its
four public types from `style.rs`.

### The file moves

| File that ends | Goes into | Basis |
|-|-|-|
| `declared_style` | `style` | Determination 9 of RFD 14. |
| `text_node` | `text` | Determination 9 of RFD 14, with reading D. |
| `translate_arg` | `text_content` | Reading A. |
| `data_source` | `text_content` | Reading A. |
| `glyph_font` | `style` | Reading B. |
| `scoreboard_value_content` | `text_content` | Reading B. |
| `dialog_ref` | `item_hover` | Reading B. |
| `chat_character` | `click_event` | Reading C. |
| `wire` | `text` | Reading C. |
| `color` | `style` | Determination 9 of RFD 14, with determination 2 of this RFD. |

The 13 entries that stay: `lib`, `click_event`, `discriminator`, `hover_event`,
`into_text`, `item_hover`, `object_info`, `raw_text`, `style`, `tagged_compound`, `text`,
`text_content`, `text_types`.

The four readings are additions to the placement rule. Determination 1 accepts them, and RFD 14
records them as determinations 20 to 23.

- **Reading A: the placement rule makes no lint finding.** The move into the file that names
  a type can make a `module-cycle`. Then the type moves into the one file that holds it in a
  field. `TranslateArg` and `DataSource` are fields of `TextContent`, so they go into
  `text_content.rs`. The type still leaves its own file, as determination 9 wants.
- **Reading A has no size bound.** `Color` has one holder, `style.rs`, and the file then has 678
  lines. The lint accepts that size, and determination 2 moves `Color` with no carve-out.
- **Reading B: a data type with one holder.** The reading applies to a type that has derives
  only: no `impl` block and no impl that a person wrote. Such a type is not a primary item.
  Such a type lives in its one holder when no file names it. A holder is a file that has the
  type in a field or binds it as an associated type. `GlyphFont` is one field of `ResolvedStyle`.
  `ScoreboardValueContent` is one field of `TextContent`. `DialogRef` is the dialog type of
  `ItemHover`. `ObjectInfo` has an `impl` block and two holders, so it keeps its file.
  `ClickEvent`, `HoverEvent`, `Style` and `TextContent` have impls, so they keep their files.
- **Reading C: a file holds a primary item.** `rust-style` names a file after its primary item.
  `wire.rs` holds no item, only two impls for `Text`, so the impls go into `text.rs`. RFD 20,
  determination 4, puts an impl into the file of its type. `chat_character.rs` holds one
  function of three lines, and one file of the crate calls it. The function goes into that
  file. This replaces determination 9 of RFD 12.
- **Reading D: the target of a `Deref` is a result.** `text.rs` names `TextNode` only as the
  `Target` of the `Deref` of `Text`, and `deref` returns that target. So determination 9 moves
  `TextNode` into `text.rs`. The associated type `Dialog` is different: no function of
  `item_hover.rs` returns it. So `DialogRef` needs reading B.
- `discriminator` and `tagged_compound` stay. Two files call each of them.

Reading B also reaches existing code. RFD 17 keeps `landing_outcome.rs` in
`mcrs_minecraft_falling_block`, because a field is not a name. `LandingOutcome` has derives
only, and `landing.rs` is its one holder. With reading B that file belongs in `landing.rs`. It
moves when a change next touches it. RFD 17 keeps its table, and this RFD does not touch the file.

### Why no cut

Section "What is known" shows that no vocabulary part has a witness. The cut of `RawText` passes
the strict test, and this RFD does not take it. The count closes without it. The part has no
dependency of its own. A user that takes the text crate alone builds 55 lines less and no
dependency less. RFD 14, determination 2, says that a part that only lowers the count is not a
crate.

The cut is not taken. If a later change gives the crate a sixteenth entry, the `RawText` crate is
the first cut to test.

### What a user gets

A user that takes `mcrs_minecraft_text` builds the same code as today. No manifest changes in
step 3. The three imports of `mcrs_minecraft_text::color::` become imports from the crate root. A reader finds each small type beside the type that holds it.

### The directory `crates/wire`

This RFD adds no crate to `crates/wire`. So step 2 of RFD 14 does not wait for a new text crate.
It waits only for step 3 of this RFD, so that one pull request at a time changes the text crate.

The table replaces the wire table of RFD 14. Names drop the prefix `mcrs_minecraft_`.

| Sub-group directory | Crates | Count |
|-|-|-|
| `crates/wire/nbt` | `nbt`, `nbt_path`, `snbt` | 3 |
| `crates/wire/text` | `text`, `text_flatten`, `lang` | 3 |
| `crates/wire/codec` | `wire`, `wire_macros` | 2 |
| `crates/wire/protocol` | `protocol`, `profile`, `skin_textures` | 3 |
| `crates/wire/core` | `core`, `fixtures` | 2 |
| `crates/wire/bedrock` (exists) | `bedrock_protocol`, `bedrock_wire`, `bedrock_wire_macros`, `text_bedrock` | 4 |

`crates/wire` then holds 6 directories and no crate. Each directory stays in layer 2. The
conditions "RFD 12 merged" of groups B and H in RFD 14 become "step 3 of RFD 21 merged".

## Migration

Each step is one pull request with one commit. Each commit builds and passes the tests. Each
step runs `cargo run -p xtask -- lint-baseline` and commits the baseline files with the code.

1. **This RFD.** It records the determinations, with the readings in RFD 14.
2. **The glob of `mcrs_minecraft_protocol_game::text`** (RFD 12, determination 10). Remove
   `pub use mcrs_minecraft_text::*` from `text.rs` and `pub use text::Text` from `lib.rs`. The
   alias `Text` stays at `mcrs_minecraft_protocol_game::text::Text`. Change the 31 files and
   the 2 files of `crate::text::RawText` to import from `mcrs_minecraft_text`. Add
   `mcrs_minecraft_text` to the manifests of `chat_client`, `client_world` and
   `inventory_server`, and to the dev-dependencies of `inventory_client`. This step does not
   depend on step 3.
3. **The file moves of section "Proposal".** A `refactor` pull request: it changes no behaviour
   and no public path. Check:
   - `ls crates/wire/mcrs_minecraft_text/src | wc -l` gives 13;
   - `deslop-please mcrs_minecraft_text --target x86_64-unknown-linux-gnu` reports "ok";
   - the baseline loses the line `wide-directory crates/wire/mcrs_minecraft_text/src/`, and
     `grep -c '^wide-directory' .deslop-please.allow` goes from 68 to 67;
   - the baseline gets no new line;
   - `cargo nextest run -p mcrs_minecraft_text` passes.
4. **The directories of `wire`** (RFD 14, step 2). Move the 13 crates into the five new
   directories with the edits and the checks that RFD 14 lists. In the root `Cargo.toml`, 14
   lines name a path `crates/wire/mcrs_`. `.agents/rules/codec.md` holds 7 such lines,
   `.gitattributes` 3, and `.deslop-please.allow` 2 after step 3. Two files of `wire` hold a
   path `../../../`: `mcrs_minecraft_core/src/version.rs` and
   `mcrs_minecraft_protocol/tests/it/main.rs`.

Steps 2 and 3 are one migration, and step 4 is one more. `AGENTS.md` allows three open
migrations.

If the maintainer chooses the `RawText` crate, it is a step between 3 and 4. It needs step 2
first, because three users get `RawText` only through the glob. The crate is
`mcrs_minecraft_text_raw` in layer 2 with the dependencies `mcrs_minecraft_text`,
`mcrs_minecraft_nbt` and `mcrs_minecraft_wire`. The 13 users change one import and one manifest
line. `mcrs_minecraft_text` does not re-export `RawText` (RFD 12, determination 4).
`crates/wire/text` then holds 4 crates.

## Options not chosen

- **The three crates of RFD 12.** No user builds one part without the others. RFD 14,
  determination 7, fails the cut.
- **A cut of the style from the tree, or of the colour from the rest.** Each of the 113 crates
  pays for `Text`, so no witness exists. A user that holds a style and no text does not exist,
  because a hover event holds a text.
- **The letter of the placement rule.** It gives 18 entries and a new `module-cycle` of 4
  modules. A new finding needs an allow line, and no allow line is permitted.
- **Sub-directories in `src/`.** A directory counts as one entry, so `content/` and `event/`
  give 15 or fewer. `rust-style` forbids a sub-directory in `src/`: "If you need `foo/mod.rs`,
  the crate is too big". A layout that the style rule forbids is an exception in another form.
- **The crate `mcrs_minecraft_text_raw` as a part of the proposal.** It passes the strict test
  with the witness `mcrs_minecraft_protocol`. It is one file with no dependency of its own, and
  the count closes without it. It stays the fallback of section "Why no cut".
- **`RawText` in `mcrs_minecraft_protocol_game`.** All 13 users are above that crate, so the
  move needs no new crate. But the type goes from layer 2 to layer 4, and a user of layers 1 to
  3 cannot take it. That crate also holds 29 entries today and has its own `wide-directory`
  line.
- **End `IntoText` and put its methods on `Text`.** The blanket impl covers each
  `T: Into<Text<I>>`, so the trait is a second name for that bound. The change removes one
  file. It also changes each call on a string literal in 12 crates, and the count does not need
  it.
- **A crate for `IntoText`.** It is an upper part, and 20 crates hold `Text` without it. It is
  one extension trait. A crate for one helper is not allowed.

**Superseded in part** by [RFD 92](0092-wire-codecs.md), section "The style of a text": the crate has
no `IntoText`, so the two options above about this trait do not apply.

## Open questions

None. The determinations settle the four questions of the proposal.

## What would reopen this

- A production crate uses `Style`, `Color` or `TextContent` and holds no `Text` in its normal
  tree. Then a vocabulary cut has a witness. The check is the script of section "What is
  known", or `<inverse>` of that crate.
- `deslop-please` reports a finding for the crate after step 3. Stop and report the finding to
  the maintainer. Do not add an allow line.
- The crate gets a sixteenth entry. Then the `RawText` crate is the first cut to test.
- A new version of the lint changes what a member is, or adds a limit that `text.rs` or
  `text_content.rs` passes.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it before
the maintainer makes the determination. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 12: Split the text crate with open recursion. `docs/rfd/0012-text-crate-split.md`. This
  RFD supersedes its determinations 1, 3, 7 and 9 and its migration steps 4 and 5.
- RFD 14: The crate rule and the sub-group directories of a layer, determinations 7, 9, 13 and
  17, and migration step 2. `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 17: The first batch of strict crate cuts, section "falling_block".
  `docs/rfd/0017-strict-cuts-batch-one.md`.
- RFD 20: The registries builder, step 1. `docs/rfd/0020-registries-builder.md`.
- `.agents/skills/rust-style/SKILL.md`, section "Crates and modules".
- `.deslop-please.allow`: the baseline of `wide-directory`.

## Status

2026-12-06: the author proposes this RFD. The state is discussion.

2026-12-06: the coordinator decides for the maintainer, who delegated the design decisions.
Determinations 1 to 5 settle open questions 1 to 4. The state is published. RFD 14 records the
four readings as determinations 20 to 23 and the rule on small crates as determination 24.

2026-12-13: RFD 52 (`docs/rfd/0052-text-model.md`) is in discussion. It proposes to replace the
rows of RFD 12 determinations 2 and 8 in the table of section "Determination". It also proposes
to replace "`Color` moves into `style.rs`" of determination 2: `style.rs` ends, so `Color` goes
back into `color.rs`, a private module. "The public module `color` ends" and the re-exports from
the crate root stay. In section "The file moves", `style.rs`, `text_content.rs` and
`hover_event.rs` end, and the rows `data_source`, `scoreboard_value_content` and `color` are
replaced. Determination 1 no longer applies readings A and B to those two files of the text
crate. The maintainer decided to land RFD 52 with its implementation in one pull request, so the
code of that pull request already follows RFD 52. The replacement takes effect when the
maintainer publishes RFD 52.
