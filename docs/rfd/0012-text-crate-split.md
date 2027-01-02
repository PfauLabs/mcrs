# RFD 12: Split the text crate with open recursion

- Authors: andreypfau
- State: published
- Labels: crate, text
- Amended by: RFD 21 (determinations 1, 3, 7 and 9), RFD 52 (the open recursion of determinations 2 and 8, in discussion)
- Superseded in part by: RFD 92 (the trait `IntoText`)

This RFD splits `mcrs_minecraft_text` into three crates in layer 2 (`wire`). The text node, its
content and its events stop naming each other. A type parameter carries the recursion instead.
Read this RFD before you change a text type or add a crate that reads text.

The maintainer approved the three crates, the open recursion and the cut between content and
events. After the objections review, the maintainer also decided five answers to it. Section
"Determination" lists these points. The text marks each other detail as "proposed". Those
details come from the author and from counts on the branch `deslop` at commit `a0250e7e6`. The
code at commit `ccf021aac` is the same, because the commits after `a0250e7e6` change only this
RFD.

## Problem

`mcrs_minecraft_text` holds 23 files in one flat `src/`. Its modules form one cycle. A text
holds content and a style. The content and the style hold events and arguments, and these hold
a text again. Each module names the concrete `Text`, so no module can move out alone.

`deslop-please` reports three findings for the crate. `.deslop-please.allow` accepts them today:

| Line | Finding | Size |
|---|---|---|
| 188 | `module-cycle` | 7 modules: `hover_event`, `into_text`, `style`, `text`, `text_content`, `text_inner`, `translate_arg` |
| 235 | `tangle` | 19 items, from `HoverEvent` to `translate_arg::number` |
| 315 | `wide-directory` | `crates/wire/mcrs_minecraft_text/src/`, 23 files |

RFD 5, determination 12, says: "A dependency or a natural boundary of meaning forces a split. No
crate exists for a topic alone. 15 entries is the default threshold of `deslop-please`, not a
rule of the project." The skill `rust-style` says: "Split a crate only when a dependency forces
the split: a part that needs a heavy dependency makes every user of the other parts pay for it.
Do not split by topic alone."

## What is known

Each number is a measurement on commit `a0250e7e6`. A one-line command follows each number that
one command gives. A script over the `use` trees of each Rust file gives the counts of imported
items. These counts are marked "by script".

- 38 packages depend on the crate: 37 crates and the example `inventory_minigame`.
  `rg -l -g 'Cargo.toml' '^mcrs_minecraft_text\b' crates tools examples | grep -v '/mcrs_minecraft_text/' | wc -l`
- 154 Rust files name a path in the crate.
  `rg -l -t rust 'mcrs_minecraft_text::' crates tools examples -g '!crates/wire/mcrs_minecraft_text/**' | wc -l`
- `mcrs_minecraft_protocol_game::text` re-exports the crate with `pub use mcrs_minecraft_text::*`.
  38 files use that path. 15 of them, in 3 crates, import an item that moves:
  `mcrs_minecraft_client_world`, `mcrs_minecraft_chat_client` and `mcrs_minecraft_server`.
  `rg -l -t rust 'protocol_game::text::' crates tools examples | wc -l` gives the 38. The 15 are
  by script.
- About 50 lines in 9 crates name a type whose parameters change. 4 of these lines do not
  change (see below), so about 46 lines change. The command is
  `rg -n 'ResolvedStyle<|\bStyle<|HoverEvent<|TranslateArg<|TextContent<|ResolvedStyle::default|\bStyle::default' -t rust crates tools examples`,
  without the text crate itself and without the unrelated `TextContent` of
  `mcrs_minecraft_bedrock_protocol_game`. The split per kind:
  - `ResolvedStyle<`: 23 lines in `mcrs_minecraft_text_flatten` and `mcrs_minecraft_text_bedrock`.
  - `TranslateArg<`: 16 lines in 6 crates.
  - `Style<`: 5 lines in `mcrs_minecraft_registries` and the alias `chat_type::Style` of
    `mcrs_minecraft_game_registries`.
  - `Style::default` and `ResolvedStyle::default`: 4 lines. These lines compile unchanged.
    Inference fixes `I` and `T` from the context, and a default type parameter does not take
    part in inference. The skeleton below confirms this.
  - `HoverEvent<`: 1 line, the alias `Hover` of `mcrs_minecraft_font`.
  - `TextContent<`: 1 line.
- Only three files of the crate need `mcrs_minecraft_wire` or `serde_json`: `text.rs`,
  `raw_text.rs` and `wire.rs`. `hover_event.rs` and `into_text.rs` use `uuid`. `color.rs` uses
  `thiserror`.
- No file that stays in `mcrs_minecraft_text` uses a crate-private helper of a file that moves.
  Only `TextContent::map` crosses the cut.
  `grep -n "discriminator\|tagged_compound" text.rs text_inner.rs style.rs into_text.rs` gives
  nothing.
- By script: no crate in the workspace imports only items of the content crate or of the event
  crate. Each user of these items also uses an item that stays in `mcrs_minecraft_text`.
- By script: 38 files in 16 crates import an item that moves through `mcrs_minecraft_text`. 19
  files in 9 crates import an item of the content crate.
- `TextInner` is public, and no crate outside names it.
- `mcrs_minecraft_core`, `mcrs_minecraft_nbt` and `mcrs_minecraft_profile` need `std`.
- A skeleton of the generic shape compiles and round-trips a text through JSON. It is not in
  the repository. It has three crates with `TextContent<T>`, `TranslateArg<T>`, `ContentField`,
  `HoverEvent<I, T>`, `Style<I, T>`, `ResolvedStyle<'a, I, T>`, `TextNode<I, T>` and `Text<I>`.
  It uses rustc 1.100.1 and serde 1.0.229. It covers these points:
  - the orphan rule for `From<Text<I>> for TranslateArg<Text<I>>`, an impl that determination 6
    now removes;
  - the coherence of the `From` impls;
  - the recursion through `Box`, and `Send + Sync` of `Text`;
  - the derive bounds, and the `Into` bound of `AddAssign`.

  The skeleton uses the bound `T: DeserializeOwned + From<String>`. It does not cover the
  hand-written node visitor of `text_inner.rs` or `TextContent::read` through `from_tag`. It
  does not cover the bounds of `TextSerde` or `flatten` with `deny_unknown_fields`. Migration
  steps 2 and 3 test these.
- `deslop-please` 0.2.0 attaches an `impl` block to its self type only when both are in the same
  package (`src/treesitter/resolve/symbols.rs`, lines 432 to 437). Cargo keeps the crates in
  order, so a circle of types across crates can close only through such an `impl`. The tool
  does not report that circle.
- `deslop-please` 0.2.0 reports "ok" on a one-crate skeleton with the open recursion and without
  `impl From<Text<I>> for TranslateArg<Text<I>>`. With that impl, it reports a `tangle` of 7
  items across 4 modules (objection 1). That skeleton has no hand-written node visitor.
- 39 expressions in 12 files of 5 crates use `impl From<Text<I>> for TranslateArg<I>`, through
  `.into()` or `From`. The split:
  - 18 in the library code of `mcrs_minecraft_vanilla_command`: `attribute.rs` (5), `damage.rs`
    (1), `data.rs` (2), `world/forceload.rs` (4), `world/gamerule.rs` (2), `world/tick.rs` (4).
  - 8 in the tests of `mcrs_minecraft_text_flatten`: `flatten.rs` and `plain_text.rs`.
  - 8 in `mcrs_minecraft_text_bedrock/tests/it/main.rs`.
  - 3 in the tests of `mcrs_minecraft_server`: `mob/dead_targets.rs` and `command/commands.rs`.
  - 1 in the tests of `mcrs_minecraft_font/src/text.rs`.
  - 1 in the tests of `mcrs_minecraft_vanilla_command/src/world/tick.rs`.

  The method: remove the impl, run
  `cargo check --workspace --all-targets --keep-going --message-format short`, and count the
  errors `E0277` that name `From<...Text...>`. A crate that fails hides its dependents. So the
  author changed the sites of `mcrs_minecraft_vanilla_command` for the check only, and ran the
  check again. The check covers the host target and the default features only.
- `mcrs_minecraft_protocol_game/src/text.rs` holds two lines: `pub use mcrs_minecraft_text::*`
  and `pub type Text = mcrs_minecraft_item::Text<mcrs_minecraft_registries::Named>`. The alias
  shadows the `Text` of the glob. 25 of the 38 files that use `protocol_game::text::` import this
  alias, in 6 crates. The other 13 files import only items of the glob. `lib.rs:47` re-exports
  the alias as `mcrs_minecraft_protocol_game::Text`. No file uses that path, also not through a
  braced or a glob import:
  `rg -U -l -t rust 'mcrs_minecraft_protocol_game::(\{[^}]*\bText\b|Text\b|\*)' crates tools examples xtask`
  gives nothing.
  `rg -U -l -t rust 'protocol_game::text::(\{[^}]*\bText\b|Text\b)' crates tools examples | wc -l`
  gives the 25. Inside the crate, `entity.rs` imports `crate::text::Text`. `clientbound.rs` and
  `command_suggestion.rs` import `crate::text::RawText`, an item of the glob.
- 29 files import an item of the glob other than the alias, through
  `protocol_game::text::`. They are in 7 crates, and 4 of them are tests of
  `mcrs_minecraft_protocol_game`. All 29 are in `crates`.
  `rg -l -t rust 'protocol_game::text::' crates tools examples xtask | xargs rg -l -U --pcre2 'protocol_game::text::(\{[^}]*\b(?!Text\b)[A-Za-z_]+|(?!Text\b)[A-Za-z_]+)' | wc -l`
  gives the 29. 4 of the 7 crates do not depend on `mcrs_minecraft_text`:
  `mcrs_minecraft_chat_client`, `mcrs_minecraft_client_world`,
  `mcrs_minecraft_inventory_client` and `mcrs_minecraft_inventory_server`.
- The check of `xtask` compares `.deslop-please.allow` with a new run of `deslop-please` on the
  target `x86_64-unknown-linux-gnu` (`xtask/src/debt.rs`). A difference fails the check. A line
  that changes is not a growth, because the check counts the findings of each kind.
- The second review pass applied steps 2, 3, 4 and 5 to the three text crates in a scratch copy
  of commit `ccf021aac`. It did not change the callers. It used the hand-written node visitor,
  `Add` without `add_child` and `TextContent::map` with `ContentField`. These are the results:
  - After step 2, `cargo check -p mcrs_minecraft_text --all-targets` passes. `deslop-please`
    still reports the two findings, but they change: a `module-cycle` of 5 modules and a
    `tangle` of 11 items. `hover_event` still uses `map_text` and `Text`.
  - After step 3, the check passes, and `cargo nextest run -p mcrs_minecraft_text` passes 3
    tests. `deslop-please mcrs_minecraft_text` reports only `wide-directory`, on the host target
    and on `x86_64-unknown-linux-gnu`.
  - After step 5, the three crates build, and `deslop-please` reports "ok" for each of them.
  - The unit test in `style.rs` names `Style` without parameters, so it must name `T`. When it
    names `Text`, `deslop-please` reports no new finding. The help of the tool says that it
    reads one configuration and skips code behind a `cfg` that is off.
  - The second pass built no caller at any step. It did not build step 4 alone. It ran step 5
    on the host target only.

## Determination

The maintainer decided these points.

1. **The crate splits into three crates in layer 2:** `mcrs_minecraft_text_content`,
   `mcrs_minecraft_text_event` and `mcrs_minecraft_text`.
2. **The recursion is open.** Content, translation arguments, hover events and the style take
   the child text as a type parameter. They do not name `Text`.
3. **The cut between content and events is a cut of meaning.** Both crates have the same
   dependencies, so no dependency forces this cut. `rust-style` forbids a split by topic alone.
   RFD 5, determination 12, allows a split at a natural boundary of meaning. The maintainer
   allows this cut for this RFD only. It is not a precedent for other crates.
4. **`mcrs_minecraft_text` does not re-export the items that move.**
5. **Each migration step is one commit.**

The maintainer decided these points after the objections review.

6. **`impl From<Text<I>> for TranslateArg<Text<I>>` ends.** A caller constructs the variant
   directly: `TranslateArg::Text(text)`. This removes the tie from `TranslateArg` to `Text`
   (objections 1 and 2). The conversions from `i32`, `i64`, `f32` and `String` stay.
7. **The crate splits into three crates, as determination 1 says.** The cut of meaning of
   determination 3 stands. The review found that no user builds less with the cut today, because
   each user of a moved item also uses `mcrs_minecraft_text` (objection 7). The maintainer
   accepts this cost. The second condition of "What would reopen this" gives the threshold.
8. **`Style` and `ResolvedStyle` get no default for `T`.** The skeleton of the review confirms
   that a default `T = Text<I>` makes `style` use `text`, and that edge closes a cycle
   (objection 6). This closes open question 3.
9. **`is_allowed_chat_character` lives in `mcrs_minecraft_text_event`.** The function moves to a
   lower crate only when a crate below needs it. This closes open question 1.
10. **Step 3a removes `pub use mcrs_minecraft_text::*` from `mcrs_minecraft_protocol_game::text`.**
    The `Text` alias stays at that one path. Each other item has one public path, the path of
    its own crate (objection 8). This closes open question 2.

## Proposal

### Crate map

**Superseded in part** by [RFD 92](0092-wire-codecs.md), section "The style of a text": `IntoText` and
the file `into_text` go away.

| Crate | Files | Public items | Dependencies |
|---|---|---|---|
| `mcrs_minecraft_text_content` | 7: `lib`, `text_content`, `translate_arg`, `data_source`, `scoreboard_value_content`, `object_info`, `discriminator` | `TextContent<T>`, `TranslateArg<T>`, `ContentField`, `DataSource`, `ScoreboardValueContent`, `ObjectInfo` | `core`, `nbt`, `profile`, `resource`, `serde` |
| `mcrs_minecraft_text_event` | 8: `lib`, `text_types`, `click_event`, `hover_event`, `dialog_ref`, `item_hover`, `tagged_compound`, `chat_character` | `TextTypes`, `TextSerde`, `TextMap`, `Value`, `Serde`, `ClickEvent<I>`, `HoverEvent<I, T>`, `DialogRef`, `ItemHover`, `is_allowed_chat_character` | `core`, `nbt`, `profile`, `resource`, `serde`, `uuid` |
| `mcrs_minecraft_text` | 10: `lib`, `text`, `text_node`, `into_text`, `style`, `declared_style`, `glyph_font`, `color`, `raw_text`, `wire` | `Text<I = ItemHover>`, `TextNode<I, T>`, `IntoText`, `Style<I, T>`, `ResolvedStyle<'a, I, T>`, `Color` and the module `color`, `RawText`, `GlyphFont`, `DeclaredStyle` | the two crates above, `core`, `nbt`, `resource`, `wire`, `serde`, `serde_json`, `thiserror`, `uuid` |

The crate names use the prefix `mcrs_minecraft_`, because each shape follows the game's text
format. `Value` and `Serde` stay public, because `Value` is a supertrait of `TextTypes` and
`Serde` is a supertrait of `TextSerde`.

Each new crate needs `std`, because `mcrs_minecraft_nbt`, `mcrs_minecraft_core` and
`mcrs_minecraft_profile` need it. The commit that adds the crate names this reason.

The dependency graph has no cycle. The content crate and the event crate do not depend on each
other. `mcrs_minecraft_text` depends on both.

### How the recursion is expressed

A type parameter `T` stands for the child text. The type parameter `I: TextTypes` stays for
items, entities and dialogs.

- `TextNode<I, T>` holds `content: TextContent<T>`, `extra: Vec<T>` and `style: Style<I, T>`.
  It replaces `TextInner`.
- `Text<I>` is `Text<I>(Box<TextNode<I, Text<I>>>)`. `Text<I>` keeps its `Deref` and `DerefMut`
  to the node. This line closes the recursion. It is the only place that does.
- `TranslateArg<T>` and `TextContent<T>` deserialize with
  `T: serde::de::DeserializeOwned + From<String>`. `Deserialize<'de>` is not sufficient:
  `TextContent::read` and the node visitor call `from_tag` on a compound that they own, so no
  lifetime `'de` reaches `T`. The content crate does not depend on the event crate, so it names
  `serde::de::DeserializeOwned`, not the supertrait `Serde`. `From<i32>`, `From<i64>`,
  `From<f32>` and `From<String>` stay generic in the content crate. No `From<Text<I>>` exists
  for `TranslateArg` (determination 6).
- `TextContent<T>::map<U, E>` takes a closure `FnMut(ContentField, &T) -> Result<U, E>`. The
  closure maps one child. `ContentField` names the field of that child:
  `With(usize)`, `Separator` or `Fallback`.
- `HoverEvent::map` and `Style::map` take `&M` with `M: TextMap<A, B>` for the items, and a
  closure for each child.
- `Text::map` gives the closure `|field, child| child.map(map)`. It adds the field to the error
  path through `TextMap::at`. The free function `map_text` ends.
- Proposed: one private function in `text.rs` converts a `ContentField` to a step of the error
  path. `With(n)` gives `at(at_index(error, n), "with")`, as `text_content.rs:234` does today.
  `Separator` and `Fallback` give `at(error, "separator")` and `at(error, "fallback")`.
- The codec of `TextNode<I, T>` is generic over `T`. Today `text_inner.rs` names the concrete
  text in three places: the field `extra: Vec<Text<I>>` (line 25), the helper
  `Siblings<I>(Vec<Text<I>>)` (line 51) and the local `with: Option<Vec<TranslateArg<I>>>`
  (line 71). These become `Vec<T>`, `Siblings<T>(Vec<T>)` and `Option<Vec<TranslateArg<T>>>`.
  `Serialize`, the hand-written `Deserialize` and `collapse_to_string` of `TextNode` take
  `T` with the bounds above. `text_node.rs` then names no item of `text.rs`.

**Superseded in part** by [RFD 92](0092-wire-codecs.md), section "The style of a text": `IntoText` and
the file `into_text` go away. `From` makes a text from a string.

The module `into_text` uses `text`, and `text` stops using `into_text`. Three changes do this.
`Add` and `AddAssign` on `Text` bind `T: Into<Text<I>>`, not `T: IntoText<I>`. The blanket
implementation of `IntoText` covers each `T: Into<Text<I>>`, so the accepted types do not
change. `Add` pushes `rhs.into()` to `extra` directly. It does not call
`IntoText::add_child`, as `text.rs:165` does today. `From<String>`, `From<&'static str>` and
`From<Cow<'static, str>>` for `Text` move from `into_text.rs` to `text.rs`.

### Public API changes

**Superseded in part** by [RFD 92](0092-wire-codecs.md), section "The style of a text": the crate does
not export `IntoText`.

- `TextContent<I>` becomes `TextContent<T>`. `TextContent::map` becomes public.
- `TranslateArg<I>` becomes `TranslateArg<T>`. A caller writes `TranslateArg<Text>`, not
  `TranslateArg<ItemHover>`.
- `impl From<Text<I>> for TranslateArg<I>` ends. A caller writes `TranslateArg::Text(text)`, not
  `text.into()` or `TranslateArg::from(text)`.
- `ContentField` is new and public.
- `HoverEvent<I>` becomes `HoverEvent<I, T>`. `HoverEvent::map` takes the child closure.
- `Style<I>` becomes `Style<I, T>`. `ResolvedStyle<'a, I>` becomes `ResolvedStyle<'a, I, T>`.
  Neither has a default for `T`. A parameter with a default cannot come before a parameter
  without one, so both also lose the default `I = ItemHover`.
- `TextInner` ends. `TextNode<I, T>` is new and public.
- `Text<I = ItemHover>`, `ClickEvent<I = ItemHover>` and `IntoText<I = ItemHover>` keep their
  signatures.
- The items of the content crate and the event crate change their path. The old path in
  `mcrs_minecraft_text` ends.

### Caller impact

- About 50 lines in 9 crates change a type. Section "What is known" lists them.
- 39 expressions in 12 files of 5 crates change from `.into()` or `From` to
  `TranslateArg::Text(..)`. Section "What is known" lists them.
- The files that import a moved item change the import, by script. 38 files in 16 crates import
  such an item through `mcrs_minecraft_text`. 15 files in 3 crates import one through
  `mcrs_minecraft_protocol_game::text`.
- Each crate that imports a moved item adds the new crate to its `Cargo.toml`.

## Migration

Each step is one commit. Proposed: each commit builds and passes the tests. The maintainer is a
code owner, so a step may touch more than one crate group.

1. This RFD.
Each step runs `cargo run -p xtask -- lint-baseline` and commits `.deslop-please.allow` and
`.lint-expectations` with the code. The check of `xtask` fails when the files differ from the
code.

2. In place: `TextContent<T>`, `TranslateArg<T>` and `ContentField`. Remove
   `impl From<Text<I>> for TranslateArg<I>`. Update the callers, including the 39 expressions
   that use that impl. The lines `module-cycle` and `tangle` change to 5 modules and 11 items.
3. In place: `HoverEvent<I, T>`, `Style<I, T>`, `ResolvedStyle<'a, I, T>`, `TextNode<I, T>` with
   its generic codec, the `Into` bounds, `Add` without `add_child`, and the removal of
   `map_text`. Update the callers. The new baseline has no line `module-cycle` and no line
   `tangle` for the crate. Step 3 is the first step where both
   findings can clear. Step 2 removes the tie from `TranslateArg` to `Text`. Step 3 removes the
   ties from `text` to `into_text` and from `text_node` to `text`. If the tool still reports one
   of them, stop and report the finding to the maintainer.

   Step 3a: in `mcrs_minecraft_protocol_game`, remove `pub use mcrs_minecraft_text::*`
   from `text.rs` and `pub use text::Text` from `lib.rs`. The alias stays at one path,
   `mcrs_minecraft_protocol_game::text::Text`, and the 25 files keep their import of it. Each
   other item that a file imports through the glob comes from `mcrs_minecraft_text`. This
   changes 29 files in 7 crates and the 2 files of `crate::text::RawText` in
   `mcrs_minecraft_protocol_game`. Add `mcrs_minecraft_text` to the `Cargo.toml` of the 4 crates
   that do not depend on it (section "What is known"). Steps 4 and 5 then rewrite the imports
   of one path only.
4. Move the content files to `mcrs_minecraft_text_content`. Add the crate to
   `[workspace.dependencies]`, to `NO_BEVY_PACKAGES` in `xtask/src/checks.rs` and to
   `docs/crates.md`. Update the imports of the callers. Add the crate to the `Cargo.toml` of each
   caller. State the reason for `std` in the commit message.
5. Move the event files to `mcrs_minecraft_text_event` with the same additions and the same
   caller updates. The new baseline has no line `wide-directory` for the crate.

## Options not chosen

- **A flat list of nodes with ids.** A text is a vector of nodes, and a child is an index. This
  removes the recursion from the types. It allows an id that points at no node. `Deref` from
  `Text` to its node ends. The codec of the text format is nested, so a hand-written codec must
  convert between the two shapes.
- **Keep the crate and accept the findings.** This costs nothing now. The cycle stays, and each
  new text type joins it.
- **The open recursion in one crate.** The review adds this option (objection 3). Without the
  impl of determination 6, the one-crate layout has no `module-cycle` and no `tangle`. Only
  `wide-directory` stays. This option adds no crate and changes no `Cargo.toml` and no import.
  The maintainer keeps three crates (determination 7).
- **Two crates: the text crate and one crate for content and events.** The author adds this
  option as the nearest alternative. It has no cut of meaning, so it obeys `rust-style`. The
  maintainer chose the cut in determination 3.

## What would reopen this

- Step 2 or step 3 does not compile with the bounds of section "How the recursion is
  expressed", and the fix needs `Text` inside the content crate or the event crate.
- The cut between content and events costs more than it separates. The threshold, proposed by
  the author: after step 5, more than 10 packages depend on both new crates. Today 7 crates
  name items of both (objection 7, by a word match; the second pass confirms 7 by script). The
  second pass expects 6 packages after step 5 (objection 15). The command is
  `rg -l -g 'Cargo.toml' '^mcrs_minecraft_text_content\b' crates tools examples | xargs rg -l '^mcrs_minecraft_text_event\b' | wc -l`,
  without the three text crates.
- `deslop-please` reports a new cycle in one of the three crates. The tool cannot see a tie
  across crates (section "What is known"). So a review of each change to `mcrs_minecraft_text`
  also checks this: no `impl` in `mcrs_minecraft_text` for a type of the two new crates names
  `Text`. Today no file that stays holds an `impl` for a moved type. After step 5, this command
  gives 0 (the second pass ran it on its scratch copy):
  `rg -l '^impl.*for (TextContent|TranslateArg|HoverEvent|ClickEvent|DataSource|ScoreboardValueContent|ObjectInfo|ItemHover|DialogRef)\b' crates/wire/mcrs_minecraft_text/src | wc -l`.

## Objections

A second agent wrote this section. It did not write the rest of the RFD, and it read no game
code. It built the skeleton of section "What is known" in two layouts. The first layout is one
crate, as after step 3. The second layout is three crates, as after step 5. It ran
`deslop-please` 0.2.0 on both. Paths with the crate `mtext` are paths in the skeleton. Each
objection gives its evidence and a proposed answer. "Owner" marks an objection that only the
maintainer can close. The author of the RFD wrote each line "Answer:" after the maintainer
decided determinations 6 to 10.

1. **Step 3 does not remove `tangle`.** Owner. In the one-crate layout, `deslop-please` reports
   "7 things know each other in a circle, across 4 modules": `Text`, `TextNode`, `TextContent`,
   `TranslateArg` and three codec helpers. The tie that closes the circle is "`TranslateArg`
   knows `Text`" at `impl From<Text<I>> for TranslateArg<Text<I>>`. Without this impl, the
   report is "deslop-please: ok". Where the impl lives in the crate has no effect, because the
   tool folds an `impl` block into its self type. Proposed: choose one of these answers.
   - Remove the impl. A caller writes `TranslateArg::Text(text)`. Nobody counted the call
     sites. In the 3 lines after each call of `translate_args`, 43 lines hold `.into()`, and
     some of them convert a `Text`.
   - Replace it with a marker trait `ChildText` in the content crate,
     `impl<T: ChildText> From<T> for TranslateArg<T>`, and `impl ChildText for Text<I>` in
     `text.rs`. The skeleton compiles in both layouts, `.into()` keeps working, and the report
     is "ok". The cost is one more public trait.
   - Keep the impl, and move the removal of the line `tangle` from step 3 to step 4.

   Answer: the maintainer chose the first answer (determination 6). 39 expressions in 12 files of
   5 crates use the impl. Section "What is known" lists them. Step 2 removes the impl and
   changes these expressions to `TranslateArg::Text(..)`.

2. **The split hides the tie of objection 1. It does not remove it.** In the three-crate layout
   the report is "ok", because the tool does not attach an `impl` to a type of another package
   (section "What is known"). `TranslateArg` still converts from `Text` through an impl in a
   downstream crate. Two statements of this RFD are therefore wrong. The self-review of the
   author said that "the open recursion alone removes two of the three findings". It removes
   only `module-cycle`. The third condition of "What would reopen this" cannot detect a tie across
   crates. Proposed: say this in "What would reopen this", and apply objection 1 whatever the
   layout.

   Answer: accepted. Determination 6 removes the impl, so the tie ends and is not only hidden.
   The open recursion removes `module-cycle`. The removal of the impl, the generic node codec
   and `Add` without `add_child` remove `tangle`. The third condition of "What would reopen this"
   now says that the tool cannot see a tie across crates, and adds a check for it.

3. **An option is missing: the open recursion in one crate.** Owner, because it reopens
   determination 1. With the first or the second answer of objection 1, the one-crate layout
   has no `module-cycle` and no `tangle`. Only `wide-directory` stays. RFD 5, determination
   12, says that 15 entries is not a rule of the project. This option adds no crate. It changes no
   `Cargo.toml`, none of the 38 imports through `mcrs_minecraft_text` and none of the 15
   imports through `mcrs_minecraft_protocol_game::text`. Open question 2 then becomes
   independent of this RFD. Proposed: add the option to "Options not chosen" with this cost,
   or choose it.

   Answer: the maintainer keeps three crates (determination 7). "Options not chosen" now lists
   the one-crate option with its cost.

4. **The node codec is not specified as generic over `T`.** The node visitor names the concrete
   text: `text_inner.rs:25` (`extra: Vec<Text<I>>`), `text_inner.rs:51` (`Siblings`) and
   `text_inner.rs:71` (`with: Option<Vec<TranslateArg<I>>>`). If the `Deserialize` of
   `TextNode` keeps these names, `TextNode` knows `Text` and `Text` knows `TextNode`, in the
   modules `text` and `text_node`. By the rule of objection 1, that is a `tangle` in step 3
   and after step 5. Nobody built this case. Also,
   `Add for Text` calls `IntoText::add_child` today (`text.rs:165`). A new `Add` that keeps this
   call keeps the edge from `text` to `into_text`. Proposed: state in "How the recursion is
   expressed" that `Serialize`, `Deserialize` and `collapse_to_string` of `TextNode<I, T>` are
   generic over `T`, and that `Add` pushes to `extra` directly.

   Answer: accepted. "How the recursion is expressed" now lists the three names of the node
   codec and their generic form, and says that `Add` pushes to `extra` directly. Migration
   step 3 includes both. No skeleton builds the generic node visitor, so step 3 runs
   `deslop-please` before it removes the line `tangle`.

5. **The serde bound needs `DeserializeOwned`, not `Deserialize<'de>`.** The current code
   needs it through `TextSerde`, whose supertrait `Serde` includes `DeserializeOwned`.
   `TextContent::read` (`text_content.rs:125`) has no lifetime `'de`. It calls `from_tag` on a
   cloned compound, and the node visitor calls `from_tag` on the content keys too
   (`text_inner.rs:100`). The skeleton uses `T: DeserializeOwned + From<String>`, and nobody
   built the variant with `Deserialize<'de>`. The content crate does not depend on the event crate,
   so it cannot use `Serde` and names `serde::de::DeserializeOwned`. Proposed: correct the
   bound in "How the recursion is expressed".

   Answer: accepted. The bound is now `T: serde::de::DeserializeOwned + From<String>`, with the
   reason.

6. **A default `T = Text<I>` re-creates the cycle. The claim of the designer holds.** Owner,
   because it closes open question 3. In the three-crate skeleton,
   `Style<I: TextTypes = ItemHover, T = Text<I>>` gives "3 modules in `mtext` use each other in
   a circle", with the skeleton note "`style.rs:9:1`: `style` uses `text` by 1 item: Text", and a
   `tangle` of 6 things across 3 modules. Without the default, the report is "ok". The edge
   from `text` to `style` exists today: `Text::map` uses `Style::map` at `text.rs:132`. So
   each edge from `style` to `text` closes a cycle. The default keeps the 23 lines of
   `ResolvedStyle<` and the 5 lines of `Style<`. It keeps none of the 4 lines of `default()`,
   because these compile unchanged without it. Proposed: no default. A caller writes
   `ResolvedStyle<'a, I, Text<I>>`. An alias in `text.rs` avoids the cycle, but it gives one
   type a second name.

   Answer: the maintainer chose no default (determination 8). Open question 3 is closed. No
   alias is added.

7. **The cut between content and events lets no user pay less.** Owner, because determination
   3 is the maintainer's. Each user of a moved item also uses an item that stays in
   `mcrs_minecraft_text`, and that crate depends on both new crates. So each user builds all
   three crates. A rough word match on `HEAD` counts the crates that name moved items. 7 crates
   name items of both new crates. 3 crates name content items only. 9 crates name event items
   only. Step 2 changes
   `TranslateArg<ItemHover>` to `TranslateArg<Text>`, so the count moves. The second condition
   of "What would reopen this" has no threshold, so nobody can say when it is met. Proposed:
   give it a number, or remove it and rest the cut on determination 3 alone.

   Answer: the maintainer keeps the cut and accepts that no user builds less today
   (determination 7). The second condition of "What would reopen this" now has a threshold and
   a command. The author proposes the number 10.

8. **The glob in `mcrs_minecraft_protocol_game::text` does more than re-export.** Owner,
   because it closes open question 2. The module also defines
   `pub type Text = mcrs_minecraft_item::Text<mcrs_minecraft_registries::Named>`, which shadows
   the `Text` of the glob. 25 files use this alias through `protocol_game::text::`. `lib.rs:47`
   re-exports the alias again as `mcrs_minecraft_protocol_game::Text`, and a search finds no
   file that uses that path. `rust-style` asks for one public path per item. Proposed: remove
   the glob in its own commit before step 4, so that steps 4 and 5 rewrite one import path.
   Keep the alias at one path.

   Answer: the maintainer decided it (determination 10). Migration step 3a removes the glob and the unused re-export in `lib.rs`. The alias stays at
   `mcrs_minecraft_protocol_game::text::Text`, and its 25 files keep that import. Open question
   2 is closed.

9. **`ContentField` is a second name for a step of the error path.** `TextMap::at` takes a
   `&'static str` and `TextMap::at_index` takes an index. The content crate cannot call
   `TextMap`, because `TextMap` is in the event crate. So `Text::map` converts
   `ContentField::With(n)` to `at(at_index(error, n), "with")`. It stands. Proposed: one
   function in `text.rs` does this conversion.

   Answer: accepted, proposed by the author. "How the recursion is expressed" now names one
   private function in `text.rs` for this conversion. Step 2 adds it.

10. **The new crates get no codec test of their own.** Only `color.rs` and `style.rs` hold unit
    tests, and both stay in `mcrs_minecraft_text`. A test of the content codec needs a concrete
    child text, which is in a downstream crate. A unit test in `src/` of the content crate
    cannot use `mcrs_minecraft_text`: through a dev-dependency, that test builds two copies of
    the content types. It stands.
    Proposed: the codec tests of the content and event shapes go in
    `mcrs_minecraft_text/tests/it`.

    Answer: it stands. No test moves, because the moved files hold no tests. The two new crates
    hold no tests. `mcrs_minecraft_text` has no `tests/it` today. Proposed: a new codec test of
    a content or event shape goes in a new `mcrs_minecraft_text/tests/it`.

These points were checked and hold:

- `std`: `mcrs_minecraft_core`, `mcrs_minecraft_nbt` and `mcrs_minecraft_profile` have no
  `#![no_std]`, so the new crates cannot build for a target without `std`.
- `Send`, `Sync`, the orphan rule and the coherence of the `From` impls: the skeleton
  compiles.
- `TextInner` has no user outside the crate.

Nobody measured the compile time. Today the content and event code is generic over `I`, so
downstream crates already instantiate it. The split adds one crate level to the chain of the
build.

### Second pass

A third agent wrote this subsection after the revision of 2026-12-05. It did not write the RFD
or the first objections, and it read no game code. It built the scratch copy of section "What is
known".

It removed the `From` impl on a scratch copy and ran
`cargo check --workspace --all-targets --keep-going`. This gave 36 of the 39 expressions. The 3
expressions in the tests of `mcrs_minecraft_server` are hidden behind
`mcrs_minecraft_vanilla_command`. The compile log of the author, after the author changed
`mcrs_minecraft_vanilla_command`, lists these 3. A search of the code after each call of
`translate_args` in the dependents of `mcrs_minecraft_vanilla_command` finds no other expression.

The command of the RFD gives the 50 lines in 9 crates. A script of the second pass gives the 38
files in 16 crates, the 19 files in 9 crates and the 15 files in 3 crates.

Each answer of objections 1 to 10 resolves its objection. The step 3 shape gives no
`module-cycle` and no `tangle`, so the answers to objections 1, 2 and 4 hold. Each item that the
RFD ends has a step that deletes it. Step 2 deletes the `From` impl. Step 3 deletes `TextInner`
and `map_text`. Step 3a deletes the glob and the re-export in `lib.rs`. Steps 4 and 5 delete the
old paths.

The objections that follow are new. The second pass corrected the text for objections 11 to 14.
Objection 15 stands. No objection blocks the implementation.

11. **The migration edits `.deslop-please.allow` by hand, but the check of `xtask` needs the
    measured file.** Step 2 changes the two lines (section "What is known"), and step 2 did not
    say so. A step that keeps the old lines fails the check.

    Answer: corrected. Each step runs `cargo run -p xtask -- lint-baseline` and commits the two
    baseline files.

12. **Step 3a is not complete.** 4 crates import an item of the glob and do not depend on
    `mcrs_minecraft_text`. 2 files in `mcrs_minecraft_protocol_game` use
    `crate::text::RawText`, which the glob gives. Without these changes, step 3a does not build.

    Answer: corrected. Step 3a names the 29 files in 7 crates, the 2 files and the 4
    `Cargo.toml` files.

13. **The order of the error path for `ContentField::With` was reversed.** `TextMap::at` and
    `TextMap::at_index` add a step in front of the path. Today the code gives `with[n]`. The old
    text gave `[n]with`.

    Answer: corrected in "How the recursion is expressed" and in objection 9.

14. **The command of the third condition of "What would reopen this" cannot run after step
    3.** It named `text_inner.rs`, which step 3 deletes. Also, `rg -c` prints nothing when no
    line matches, so it does not give 0.

    Answer: corrected. The command now searches the directory and counts with `wc -l`.

15. **The threshold of the second condition counts imports, not cost.** The second pass
    expects 6 packages that depend on both new crates after step 5. It started from the 7 of
    today, by script, and applied the import changes of steps 2 and 3 by hand.
    `mcrs_minecraft_font` joins, because its test changes to `TranslateArg::Text`.
    `mcrs_minecraft_item_tooltip` and `mcrs_minecraft_vanilla_command` leave, because
    `TranslateArg<ItemHover>` becomes `TranslateArg<Text>`. So the threshold 10 is not met.

    But the count does not measure what the cut separates. Today no package uses one new crate
    without `mcrs_minecraft_text`. Owner, optional: a second number can count the packages that
    depend on one new crate and not on `mcrs_minecraft_text`. It stands. It does not block,
    because determination 7 accepts this cost.

## Open questions

1. Closed by determination 9: `is_allowed_chat_character` lives in `mcrs_minecraft_text_event`.
2. Closed by determination 10: step 3a removes the glob and keeps the `Text` alias at one path.
3. Closed by determination 8: `Style` and `ResolvedStyle` get no default for `T`.

## Status

2026-12-05: this revision changes the proposal after the objections review. RFD 1 says that a change to the
proposal after the review pass needs a new pass. A second agent that did not write this RFD
reads it again. All open questions are closed.

2026-12-05: the second review pass is done (section "Objections", subsection "Second pass").
The second pass corrected the migration, the error path and one command. No objection blocks,
so the state stays published and the implementation can start with step 2.

2026-12-06: RFD 14, determination 7, fails determinations 3 and 7 of this RFD. RFD 21
(`docs/rfd/0021-text-crate-placement.md`) holds the new design. It proposes to replace
determinations 1 and 9, the crate map and migration steps 4 and 5. Steps 2 and 3 are built.
Determinations 2, 4, 5, 6, 8 and 10 stand, and RFD 21 runs step 3a.

2026-12-13: RFD 52 (`docs/rfd/0052-text-model.md`) is in discussion. It proposes to replace
determination 2, determination 8 and the section "How the recursion is expressed", except its
error path steps. In RFD 52 the grammar types name `Text` directly, and the parameter `T` ends.
RFD 52 keeps determinations 4, 5, 6 and 10. The stated reason of determination 6 ends, because
`TranslateArg` names `Text` directly. The maintainer decided to land RFD 52 with its
implementation in one pull request, so the code of that pull request already follows RFD 52. The
replacement takes effect when the maintainer publishes RFD 52.
