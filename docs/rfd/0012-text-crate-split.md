# RFD 12: Split the text crate with open recursion

- Authors: andreypfau
- State: published
- Labels: crate, text

This RFD splits `mcrs_minecraft_text` into three crates in layer 2 (`wire`). The text node, its
content and its events stop naming each other. A type parameter carries the recursion instead.
Read this RFD before you change a text type or add a crate that reads text.

The maintainer approved the three crates, the open recursion and the cut between content and
events. Section "Determination" lists these points. The text marks each other detail as
"proposed". Those details come from the author and from counts on the branch `deslop` at commit
`a0250e7e6`.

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
- About 50 lines in 9 crates name a type whose parameters change. The command is
  `rg -n 'ResolvedStyle<|\bStyle<|HoverEvent<|TranslateArg<|TextContent<|ResolvedStyle::default|\bStyle::default' -t rust crates tools examples`,
  without the text crate itself and without the unrelated `TextContent` of
  `mcrs_minecraft_bedrock_protocol_game`. The split per kind:
  - `ResolvedStyle<`: 23 lines in `mcrs_minecraft_text_flatten` and `mcrs_minecraft_text_bedrock`.
  - `TranslateArg<`: 16 lines in 6 crates.
  - `Style<`: 5 lines in `mcrs_minecraft_registries` and the alias `chat_type::Style` of
    `mcrs_minecraft_game_registries`.
  - `Style::default` and `ResolvedStyle::default`: 4 lines.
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
- Assumption: the generic shape below compiles with the serde bounds it states. Nobody has built
  it yet. Migration steps 2 and 3 test it.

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

## Proposal

### Crate map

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
- `TranslateArg<T>` deserializes with `T: Deserialize + From<String>`. `From<i32>`, `From<i64>`,
  `From<f32>` and `From<String>` stay generic in the content crate. `From<Text<I>>` for
  `TranslateArg<Text<I>>` moves to `text.rs`.
- `TextContent<T>::map<U, E>` takes a closure `FnMut(ContentField, &T) -> Result<U, E>`. The
  closure maps one child. `ContentField` names the field of that child:
  `With(usize)`, `Separator` or `Fallback`.
- `HoverEvent::map` and `Style::map` take `&M` with `M: TextMap<A, B>` for the items, and a
  closure for each child.
- `Text::map` gives the closure `|field, child| child.map(map)`. It adds the field to the error
  path through `TextMap::at`. The free function `map_text` ends.

The module `into_text` uses `text`, and `text` stops using `into_text`. Two changes do this.
`Add` and `AddAssign` on `Text` bind `T: Into<Text<I>>`, not `T: IntoText<I>`. The blanket
implementation of `IntoText` covers each `T: Into<Text<I>>`, so the accepted types do not
change. `From<String>`, `From<&'static str>` and `From<Cow<'static, str>>` for `Text` move from
`into_text.rs` to `text.rs`.

### Public API changes

- `TextContent<I>` becomes `TextContent<T>`. `TextContent::map` becomes public.
- `TranslateArg<I>` becomes `TranslateArg<T>`. A caller writes `TranslateArg<Text>`, not
  `TranslateArg<ItemHover>`.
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
- The files that import a moved item change the import, by script. 38 files in 16 crates import
  such an item through `mcrs_minecraft_text`. 15 files in 3 crates import one through
  `mcrs_minecraft_protocol_game::text`.
- Each crate that imports a moved item adds the new crate to its `Cargo.toml`.

## Migration

Each step is one commit. Proposed: each commit builds and passes the tests. The maintainer is a
code owner, so a step may touch more than one crate group.

1. This RFD.
2. In place: `TextContent<T>`, `TranslateArg<T>` and `ContentField`. Update the callers.
3. In place: `HoverEvent<I, T>`, `Style<I, T>`, `ResolvedStyle<'a, I, T>`, `TextNode<I, T>`, the
   `Into` bounds and the removal of `map_text`. Update the callers. Remove the lines
   `module-cycle` and `tangle` from `.deslop-please.allow`.
4. Move the content files to `mcrs_minecraft_text_content`. Add the crate to
   `[workspace.dependencies]`, to `NO_BEVY_PACKAGES` in `xtask/src/checks.rs` and to
   `docs/crates.md`. Update the imports of the callers, including the files that use
   `mcrs_minecraft_protocol_game::text`. Add the crate to the `Cargo.toml` of each caller. State
   the reason for `std` in the commit message.
5. Move the event files to `mcrs_minecraft_text_event` with the same additions and the same
   caller updates. Remove the line `wide-directory` from `.deslop-please.allow`.

## Options not chosen

- **A flat list of nodes with ids.** A text is a vector of nodes, and a child is an index. This
  removes the recursion from the types. It allows an id that points at no node. `Deref` from
  `Text` to its node ends. The codec of the text format is nested, so a hand-written codec must
  convert between the two shapes.
- **Keep the crate and accept the findings.** This costs nothing now. The cycle stays, and each
  new text type joins it.
- **Two crates: the text crate and one crate for content and events.** The author adds this
  option as the nearest alternative. It has no cut of meaning, so it obeys `rust-style`. The
  maintainer chose the cut in determination 3.

## What would reopen this

- Step 2 or step 3 does not compile with the bounds of section "How the recursion is
  expressed", and the fix needs `Text` inside the content crate or the event crate.
- A crate needs `ItemHover` and the content types together, and the cut makes it depend on both
  new crates for each use.
- `deslop-please` reports a new cycle in one of the three crates.

## Objections

RFD 1 asks for a second agent that did not write the RFD. That pass did not happen. The
objections below come from the author's own review against `CLAUDE.md` and `rust-style`.

- **No caller takes the content crate or the event crate alone.** Section "What is known"
  measures this. So the cut does not let a user pay less today. It stands. Determination 3
  accepts the cut for its meaning, not for its cost.
- **The cut breaks "split only when a dependency forces the split".** The maintainer allows it
  for this RFD only. Determination 3 records that it is not a precedent.
- **Open `T` admits a child that is not text.** `TextContent<u32>` is a valid type. It stands.
  Only `Text<I>` closes the recursion, and the codec of the text format is on `Text<I>`.
- **`TextContent::map`, `ContentField` and `TextNode` become public, so the commitment grows.**
  `map` must cross a crate boundary, so it must be public. `TextInner` is public today and ends,
  so the count of public node types stays at one.
- **The change of `TranslateArg<ItemHover>` to `TranslateArg<Text>` touches 16 lines for no
  new behaviour.** It stands. The parameter of `TranslateArg` names its child after the change,
  so the old spelling has no meaning.
- **The re-export `mcrs_minecraft_protocol_game::text` is a second path to each item.** "One
  way to do one thing" forbids it. Determination 4 does not cover it. Open question 2 asks.
- **No default for `T` changes up to 27 lines that a default `T = Text<I>` would keep.** Rust
  accepts a default that names an earlier parameter, such as
  `ResolvedStyle<'a, I = ItemHover, T = Text<I>>`. The approved design gives no reason to
  drop it. Open question 3 asks.
- **The move adds two crates, but the open recursion alone removes two of the three
  findings.** Step 3 removes `module-cycle` and `tangle` before any move. Steps 4 and 5 remove
  only `wide-directory`. It stands. The maintainer chose the three crates.

## Open questions

1. Where does `is_allowed_chat_character` live? It checks one character of chat input and names
   no text type. The proposal puts it in the event crate. `mcrs_minecraft_core` is the other
   candidate. Its two callers are `mcrs_minecraft_chat_server` and
   `mcrs_minecraft_command_engine`.
2. What happens to `pub use mcrs_minecraft_text::*` in `mcrs_minecraft_protocol_game::text`?
   The 15 files that import a moved item through it change in steps 4 and 5, whatever the
   answer is. Proposed: remove the glob in its own commit after step 5, and point its other
   files at `mcrs_minecraft_text`.
3. Do `Style` and `ResolvedStyle` get the default `T = Text<I>`? The default keeps the 23 lines
   of `ResolvedStyle<'a, I>` unchanged. It can also keep the 4 lines of `default()`.
