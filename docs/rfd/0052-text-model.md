# RFD 52: Text model with natural recursion

- Authors: andreypfau
- State: discussion
- Labels: crate, text

This RFD proposes a new model for the chat text of `mcrs_minecraft_text`. Only the types of the
text grammar recurse, and they name `Text` directly. The child type parameter `T` of RFD 12 ends,
and so do the codec helpers that the parameter kept apart. Read this RFD before you change a text
type or the reader of a text. Read it also before you add a type that holds a text in the text
crate.

The maintainer decided three points before this RFD:

- The child parameter `T` goes. No type, index or wrapper replaces it only to cut the type cycle.
- `hover_event` stays a field of `Style`, as TXT-STY-001 says.
- The payload parameter `I` stays for now.

On 2026-12-13 the maintainer decided a fourth point: this RFD and its implementation land in one
pull request. So the code on the branch of that pull request already follows this RFD. The
maintainer rules on each proposed line in the review of that pull request.

The text marks each other choice as "proposed". The author proposes it from the prototype, the
implementation and the counts in section "What is known". No determination is made yet.

## Problem

RFD 12 made the recursion open. `TextContent<T>`, `TranslateArg<T>`, `HoverEvent<I, T>`,
`Style<I, T>` and `TextNode<I, T>` take the child text as a parameter, and only
`Text<I>(Box<TextNode<I, Text<I>>>)` closes the tree. Each production use gives `T` one value,
`Text<I>`. So `T` has no user of its own. It exists only to cut a type cycle, so that the lint
`tangle` reports nothing.

The maintainer rejected that reason. A prototype then removed `T` and kept the rest of the code.
The lint reported a tangle of 17 items in `text.rs`. 7 of them are types: `Text`, `TextNode`,
`TextContent`, `TranslateArg`, `Style`, `HoverEvent` and `ResolvedStyle`. The other 10 are codec
helpers: one repr struct for each of four content kinds, three visitors, two hover helpers and a
number reader.

The tangle is not a defect of the lint. The grammar recurses, so its types must know each other.
The 10 helpers are a second shape of the same grammar, one for the codec, and the parameter `T`
hid it. `ResolvedStyle` is derived state of the flattener, not a part of the grammar. A design that
removes the accidental shape needs no cycle-cutting type, and the lint then passes.

## What is known

Each count below is a measurement unless the text says "estimated" or "by reading". The author
first built a prototype on a local branch from `main` at commit `3ce2a65d18`. That branch is not
in the repository. It has seven steps:

| Step | Change | `deslop-please` | Size of `Text` |
|-|-|-|-|
| 1 | Remove `T`; keep the rest | tangle of 17 | 8 B, by reading |
| 2 | Hold the node fields in `Text`, box only a nested text | tangle of 15 | not taken |
| 3 | Move `ResolvedStyle` and `GlyphFont` to `mcrs_minecraft_text_flatten`; delete `DeclaredStyle` | tangle of 14 | not taken |
| 4 | Read a text map in one pass of one visitor; delete the repr structs | ok | 376 B |
| 5 | Box the content and the style apart | ok | 40 B |
| 6 | Inline content and style; box the rare large parts | ok | 192 B |
| 7 | One box for the node; no inner box | ok | 8 B |

- The lint column comes from
  `deslop-please mcrs_minecraft_text --target x86_64-unknown-linux-gnu` on each step.
  `deslop-please` is version 0.2.0. On `main` at `7974bb833f` the same command gives "ok".
- The lint reports a tangle when its members are in more than one module. It also reports a
  tangle of more than 7 members (RFD 13, section "Corrections to the approved map", item 3). So
  all members must be in one module, and the limit is 7.
- Step 7 has 7 members. The tool prints "ok" for 7 members, so the author added a throwaway
  eighth type that holds a `Text`. The tool then reported "8 things know each other in a
  circle" and named `Text`, `TextNode`, `TextContent`, `TranslateArg`, `Style`, `HoverEvent`,
  `TextVisitor` and the throwaway type.
- On step 7 the author measured `Text` 8 B, `Option<Text>` 8 B and `TextNode` 376 B.
- Step 4 holds the node inline: `Text` 376 B, `TextContent` 168 B, `Style` 184 B,
  `HoverEvent` 56 B. Clippy `large_enum_variant` fires.
- Step 5 gives `Text` 40 B with two allocations for each text. The count of `mcrs::alloc_sites`
  goes up by one in 9 systems against step 4.
- Step 6 gives `Text` 192 B, `TextContent` 80 B, `Style` 88 B, `HoverEvent` 232 B. A plain
  literal allocates nothing. Clippy forced four boxes outside the text crate:
  `CommandFailure(pub Box<Text>)`, `Result<_, Box<Text>>` of the online login,
  `Dialog::Confirmation(Box<..>)` and `RecvOutcome::Event(Box<..>)` of the probe tool.
- `clippy.toml` sets no threshold for these lints. So the defaults apply: 128 B for
  `result_large_err`, and a difference of 200 B for `large_enum_variant`.
- Steps 4, 5 and 6 pass 264 targeted tests and `cargo run -p xtask -- test` with 4465 tests.

Commit `0ac9a91ee2` on the branch of the pull request implements step 7 as migration step 2. A
second commit on the same branch corrects the reader (section "One pass reads a text"). These
counts are measurements at the head of that branch:

- `deslop-please mcrs_minecraft_text --target x86_64-unknown-linux-gnu` gives "ok".
- `cargo nextest run -p mcrs_minecraft_text -p mcrs_minecraft_protocol_clientbound -p
  mcrs_minecraft_text_flatten` passes 131 tests.
- `cargo run -p xtask -- test` passes 4465 tests. It builds the changed crates and their
  dependents with the lint driver, so the counts of `mcrs::alloc_sites` below are checked.
- `src/` of the text crate has 12 entries. `text.rs` has 963 lines with its tests.
- Against `main`, the annotation `mcrs::alloc_sites` goes down by one in three systems: the game
  mode switcher of `mcrs_minecraft_gui_hud`, `forward_pending_inbound` of
  `mcrs_minecraft_engine_bridge` and the event loop of `mcrs_minecraft_network`. The cause is
  merged sites, not fewer allocations. All constructors of `Text` now share one `Box::new` in
  `with_content`, so the lint counts fewer sites in those systems. Each call allocates as much as
  on `main`.

Where texts live, by reading the prototype tree. Only the two counts with a command are
measurements on `main` at `7974bb833f`.

- An item stack holds its components as bytes. Its text is a tape over those bytes, not a tree.
- A packet carries a text in its encoded form, `RawText`. A broadcast is encoded once.
- No engine or vanilla system builds a `Text` on each tick. Each builder runs on an event: a
  disconnect, a join, a chat message, a command, a death.
- The client tooltip rebuilds its texts only when the hovered stack changes.
- `rg -c 'Option<(\w+::)*Text\b' -g '*.rs' -g '!crates/wire/mcrs_minecraft_text/**' crates`
  gives 32 matches in 22 files. A match is a field, a parameter or a return type, so 32 is an
  upper bound for the fields. 6 matches are in `mcrs_minecraft_block_entity` and name its own text
  enum. The command does not see an alias such as `NameText`. The client component of the synced entity data
  holds one `Option<NameText>` for each entity.
- `mcrs_minecraft_block_entity` has a second text model, an enum of a plain string and an NBT tag.

The specification fixes these facts:

- A text has one content, one style and an ordered list of children (TXT-MOD-001). It holds
  nothing more. So `TextNode` with `content`, `style` and `extra` is the text of the specification.
- `hover_event` is a style field (TXT-STY-001). An absent style field is not equal to a default.
- An argument is a string, a number, a boolean or a text that is not a plain text (TXT-CNT-003).
- When `type` is absent, the reader tries the content kinds in a fixed order. It takes the first
  kind whose fields are all valid (TXT-SAV-005). So `{text:5,translate:"t"}` is the translation
  `t`. A style field or `extra` with a wrong form is an error of the text (TXT-STY-001,
  TXT-SAV-007).
- A read drops the spelling (TXT-SAV-016). Two texts are equal when their contents, their styles
  and their children are equal (TXT-EQ-001). `"x"`, `{text:"x"}`, `["x"]` and
  `{type:"text",text:"x"}` give equal texts (TXT-EQ-002).

## Proposal

### Only the grammar recurses

Proposed: the recursive set of the text crate has exactly these seven members:

| Member | Role |
|-|-|
| `TextNode<I>` | The text of TXT-MOD-001: `content`, `style`, `extra`. |
| `Text<I>` | The owning handle of a node: `Text<I>(Box<TextNode<I>>)`. |
| `TextContent<I>` | The content kinds. Selector, `nbt` and object content hold a nested text. |
| `TranslateArg<I>` | An argument of a translation (TXT-CNT-003). |
| `Style<I>` | The style fields of TXT-STY-001, `hover_event` included. |
| `HoverEvent<I>` | `show_text`, `show_item` and `show_entity`. |
| `TextVisitor<I>` | The one visitor that reads a text. |

Each grammar type names `Text<I>` directly. No type, index or wrapper stands between them.
Seven is the limit of the lint, so the set has no margin.

### The node and the handle

Proposed: `TextNode` merges with no other type. It is not a wrapper. It is the text of the
specification, and `Text` is the handle that owns it on the heap. `main` already has this pair, and
no crate outside the text crate names the node. The handle does not cut the cycle, because
`Vec<Text>` recurses anyway. `Text` keeps `Deref` and `DerefMut` to the node, so field access and
the builders do not change.

Proposed: the node is the only box. A nested text in a separator, an object fallback, the value of
`show_text` or the name of `show_entity` is a `Text` or an `Option<Text>`. It is not an
`Option<Box<Text>>`, which is a second box for no gain. The one other box is the item payload of
`show_item`, which `main` already boxes.

The costs of this layout:

- `Text` is one pointer. `Option<Text>` is one pointer too, because the box gives a niche. A size
  test checks that `Text` has the size of `usize`. No test fixes the node size, because no rule
  asks for a node size.
- Each text allocates one node. A translation with n text arguments allocates 1 node, 1 vector
  and n nodes, and owned strings come on top. `Text::default()` allocates.
- The derived `PartialEq` of the node compares content, style and children, which is TXT-EQ-001
  term for term. The writer derives the string form at write time. So no form of a saved text is
  stored.

### One pass reads a text

Proposed: one visitor reads each form of a text and gives a `TranslateArg`. A string, a list and a
map give the variant `Text`. A number and a boolean give their variants. The deserializer of `Text`
refuses a number and a boolean, so an argument and a text share one reader.

A map is read in one pass:

- The style fields and `extra` are read straight into their typed values. An error in one of them
  is an error of the text (TXT-STY-001). A repeated key keeps its last value.
- Each key of a content kind of section 1.1 of the specification goes into one buffer, also
  `with`. Section "The buffer of a text map" gives the buffer value. A repeated key keeps its last
  value, as a repeated style key does. The reader skips each other key and does not read its value
  (TXT-SAV-006).
- After the last key, the visitor reads the content from the buffer, kind by kind, in the order
  of TXT-SAV-005. An error in a field rules out only the kind of that field. A wrong form in the
  buffer becomes an error only when a kind reads that field.

Another design reads each content key into a typed slot as the key arrives. That design cannot
give TXT-SAV-005, for two reasons:

- The kind is known only after the last key. `type` can come last, and without `type` the order of
  the kinds decides.
- One key has a different type in two kinds. `fallback` is a string in a translation and a text in
  an object. `separator` is lenient in `nbt` and strict in a selector (TXT-SAV-007). A failed typed
  read also consumes the value, and not each format can go on after a type error.

### The buffer of a text map

RFD 75 replaces the buffer of this section. A text now reads from `DataValueRef`. The results in
the table below stay.

Proposed: the buffer value is a small enum in `text.rs`. It is private to the crate.

```rust
enum Buffered {
    Null,
    Bool(bool),
    Tag(NbtTag),
    List(Vec<Buffered>),
    Map(Vec<(String, Buffered)>),
}
```

- `Null` and `Bool` keep the two JSON scalars that NBT does not have. `Tag` holds a string, a
  number or an NBT array, as `NbtTag` reads it. `List` and `Map` keep the other values without
  loss.
- The buffer accepts each form. A wrong form stays in the buffer as a mark. The mark becomes an
  error only when the chosen kind reads the field.
- `Buffered` is a deserializer over the error type of the input. It moves each string and each tag
  to the reader and does not copy them. It does not enter the NBT mode of `from_tag`, so each value
  keeps the rules of its input format.
- `tagged_compound` reads the map of a hover event and of a click event into a `Map`, because
  `action` can come last.

The buffer gives the result of the specification where `main` does not:

| Input | `main` | This reader | Rule |
|-------|--------|-------------|------|
| `{"selector":"@a","separator":{"translate":"k","with":[true]}}` | argument `1` | argument `true` | TXT-CNT-004 |
| `{"text":"ok","translate":null}` | error | literal `ok` | TXT-SAV-005 |
| `{"text":"a","with":5}` | error | literal `a` | TXT-SAV-007 |
| `{"text":"a","hover_event":{"action":"show_text","value":"v","junk":null}}` | error | literal `a` with a hover | TXT-SAV-006 |

The cost: each string, list and map in the buffer allocates once, as an NBT tag does on `main`.
`with` is new in the buffer. A translation with arguments adds 1 vector. Each list or map in an
argument adds 1 vector. This cost is on the decode of a text, and no rule names that path as a hot
path. Not measured. The buffer names no type of the grammar, so it does not join the tangle.

The error path of a map over a text does not change. `TextMap::at` and `TextMap::at_index` add
each step, so an error in the second argument of the third child reads `extra[2].with[1]`.

### What leaves the text crate

Proposed:

- `ResolvedStyle` and `GlyphFont` move to `mcrs_minecraft_text_flatten`. They are derived while a
  text is flattened, so they live beside the walk that builds them. The flattener and
  `mcrs_minecraft_font` are their users.
- `DeclaredStyle` is deleted. It has no caller.
- `ContentField` is deleted. It named the field of a child for the closure of `T`.

### The files of the crate

All seven members live in `text.rs`, because the lint wants the members of a tangle in one module.
So `style.rs`, `text_content.rs` and `hover_event.rs` end. Proposed:

- `Color`, `RgbColor`, `NamedColor` and `ColorError` live in `color.rs`, a private module. The
  crate root re-exports the four types, as today.
- `DataSource` and `ScoreboardValueContent` live in `data_source.rs`.
- The readers of the `uuid` forms and the readers of a field of the buffer live in `text.rs`.
  `text.rs` is their one caller, and RFD 51 says that a step of one caller lives with that
  caller. So `uuid_form.rs` ends. `tagged_compound` and `variant` read into the buffer, so they
  move into `text.rs`, and `tagged_compound.rs` ends. `click_event.rs` calls them.
- `src/` then has 11 entries. `text.rs` has 963 lines with its tests before the buffer. The buffer
  and the two readers add about 90 lines, estimated.

Each of the two kept files holds one concept that a reader follows on its own. A move of the two
files into `text.rs` only for a count of files would add about 440 lines to a file that holds the
members of the tangle.

This layout rests on the rules of RFD 51, section "Inside a crate". The maintainer decided only
the rule "`src/` is flat" there. The other rules are proposed, and the table of RFD 51 marks
determinations 9 and 21 of RFD 14 as "Proposed: Changed". If the maintainer rules otherwise on
those rows, the files of this section move by that ruling. The model of this RFD does not change.

## Options not chosen

The maintainer rejected the first two options by the rule of the first decision. The author
rejects the others for the reason given, with the measurement where one exists.

- **Keep the child parameter `T`.** It exists only to cut the cycle. This is the model of `main`.
- **An id into a private list (`EmbedId`).** A child is an id, and the root owns the list of nested
  texts. The id is an indirection that only cuts the cycle. By reading, derived equality would
  compare ids and need a comparison by hand to give TXT-EQ-001. Not measured.
- **A flat node table.** `Text(Box<[Node]>)` holds the nodes in preorder with the length of each
  subtree. Estimated, nothing built: a handle of 16 B, a node of about 176 B. Translation
  arguments, separators and fallbacks stay nested texts, so the gain is partial. `extra.push`
  becomes a splice that copies the array. `map` and the visitor become walks over indices.
  `DerefMut` reaches only the root. It saves allocations on a client decode path that no rule
  names.
- **A separate serde tree.** A repr struct for each content kind, with its own visitors, is a
  second shape of the grammar. Step 1 measures it: 10 of the 17 members are such helpers. Step 4
  deletes them and the lint passes.
- **Read the whole input into NBT tags first.** The reader would copy each text into a tag tree,
  then convert the tree. That is an intermediate form of the whole input and a second pass. Only
  the content keys and the map of an event need a buffer. An NBT tag also loses a JSON boolean
  and `null`. Not measured.
- **Hold the hover text as `RawText`.** `HoverEvent` would leave the cycle, but the change cuts the
  cycle and does nothing else. Equality compares decoded values, never a wire form (TXT-EQ-001).
  A map over a text must reach a `show_item` inside a `show_text` to resolve its item, so a stored
  wire form needs a decode inside each map.
- **Move `hover_event` out of `Style`.** TXT-STY-001 makes it a style field. The maintainer keeps it
  in `Style`.
- **Inline node, all inline (step 4).** `Text` is 376 B in each holder. Clippy
  `large_enum_variant` fires.
- **Inline node with the rare parts boxed (step 6).** `Text` is 192 B. Clippy forced four boxes in
  neighbour crates, each only for the lint, which RFD 2 forbids. A plain literal allocates nothing,
  but no rule names a path where that counts.
- **Two boxes, content and style apart (step 5).** `Text` is 40 B with two allocations for each
  text. `mcrs::alloc_sites` goes up in 9 systems.
- **A compact inline node.** Translation arguments as a boxed slice, insertion and font behind one
  box, `extra` as a vector. Estimated at 120 B, nothing built. A closer estimate of `Style` gives
  136 B, which is not below the 128 B of `result_large_err`. Only a boxed tail type for shadow
  colour, insertion and font brings it below. That type exists only for the size. An
  `Option<Text>` that is `None` then costs 120 B or more, against 8 B.
- **Boxes inside the one-box node.** Box the rare parts inside the node. The node drops to about
  190 B, estimated. No rule asks for a smaller node, and the boxes serve only the metric. `main`
  passes clippy with the one box of `show_item`.
- **A plain string or a rich node.** `enum Text { Plain(Cow<'static, str>), Rich(Box<TextNode>) }`.
  Estimated 24 B. A plain unstyled string allocates nothing. Its zero-allocation path reaches
  a minority of the builders. Outside the directories `tests/`, `main` has 202 calls of
  `Text::translate*` and 79 of `Text::text(`. The command is
  `rg -o 'Text::translate\w*\(' -g '*.rs' -g '!**/tests/**' crates | wc -l`, and the same
  command for `Text::text\(`. A translation never takes the plain form. The option needs a
  `PartialEq` by hand and loses `DerefMut`. The population that is mostly plain is the sign text
  of block entities, so the change of section "Out of scope" decides this option.
- **Raise the limit of `tangle`, or add an allow entry.** RFD 2 forbids a change to the
  configuration of a check and an allow entry.

## What would reopen this

- A heap profile of a loaded world shows text nodes above 1% of the heap. Then the boxes inside the
  node come back for a test.
- A prototype of the compact inline node has `size_of::<Text>() < 128` and no box in a neighbour
  crate. A counting allocator also shows text allocations on each tick after warm-up.
- The change of block entities lands, and a world with many signs is measured. The plain or rich
  form gives more than 40% fewer text allocations of block entities than this layout. Or plain
  leaves are more than half of the texts that a client decodes.
- A client decodes a chat or tooltip stream under a counting allocator. The flat node table
  removes 50% or more of the text allocations, and the decode is measurable in a frame. The
  threshold of 50% is proposed by the author.
- A new grammar type joins the recursion. The tangle then has 8 members. That goes to the
  maintainer. It does not get a cycle-cutting type.
- The specification adds a part to the text of TXT-MOD-001.

## Out of scope

Each item is a separate change with its own issue.

- **The second text model of block entities.** Its enum keeps `["x"]` and
  `{type:"text",text:"x"}` as rich. So they are not equal to the plain `"x"`, against TXT-EQ-002.
  The change deletes that enum. A measurement of signs chooses between two forms: the shared
  `Text`, or stored bytes that a reader decodes when it needs the text, as item stacks do. Today
  a sign holds empty strings and does not allocate. Under the shared `Text`, each line is a node
  on the heap.
- **The payload parameter `I`.** Its removal is a separate amendment of RFD 12.

## Supersedes

This RFD proposes to replace these parts. The maintainer decided to land this RFD with its
implementation in one pull request, so the code of that pull request already follows these
replacements. The replacements take effect when the maintainer publishes this RFD.

- RFD 12, determination 2, "The recursion is open". The grammar types name `Text` directly.
- RFD 12, determination 8, no default for `T` on `Style` and `ResolvedStyle`. It loses its
  subject: `T` ends, and `ResolvedStyle` moves to `mcrs_minecraft_text_flatten`.
- RFD 12, section "How the recursion is expressed". Its error path steps stay.
- RFD 21, the row of RFD 12 determination 2 in its table of states. The row says that the
  determination stands and is built.
- RFD 21, the row of RFD 12 determination 8 in its table of states. The row says "Stands. It is
  built." The determination loses its subject.
- RFD 21, determination 2, which says "`Color` moves into `style.rs`". `style.rs` ends, so
  `Color` goes back into `color.rs`, a private module. The rest of determination 2 stays: "The
  public module `color` ends", and the crate root re-exports `Color`, `RgbColor`, `NamedColor`
  and `ColorError`.
- RFD 21, section "The file moves", for the files that end: `style.rs`, `text_content.rs` and
  `hover_event.rs`. It also replaces three rows of that table: `data_source` and
  `scoreboard_value_content` into `text_content`, and `color` into `style`. `data_source.rs` and
  `color.rs` come back.
- RFD 21, determination 1, for the text crate only: readings A and B put `data_source` and
  `scoreboard_value_content` into `text_content`. This RFD does not apply them to those two files.

Determinations 4, 5, 6 and 10 of RFD 12 stand. Determination 6 is still true: no
`From<Text<I>>` exists for `TranslateArg`. Its stated reason ends: it removed the tie from
`TranslateArg` to `Text`, and `TranslateArg` now names `Text` directly. RFD 21, determination 4,
stands: the text crate stays one crate.

## Migration

1. This RFD.
2. The pull request of this RFD replaces the model and deletes the old one in the same change. It deletes
   `TextNode<I, T>`, the parameter `T` on each type, the repr structs and their visitors,
   `ContentField`, `DeclaredStyle`, and `style.rs`, `text_content.rs` and `hover_event.rs`. It
   moves `ResolvedStyle` and `GlyphFont` to `mcrs_minecraft_text_flatten`, and the types of
   `style.rs` that are not `Style` into `color.rs`.

The pull request touches these crates, by the prototype:

- `mcrs_minecraft_text` and `mcrs_minecraft_text_flatten`;
- `mcrs_minecraft_font`: imports `GlyphFont` from the flattener;
- `mcrs_minecraft_game_registries` and `mcrs_minecraft_item_tooltip`: `Style<I>` and
  `TranslateArg<I>` lose `T`;
- `mcrs_minecraft_command_context`, `mcrs_minecraft_vanilla_command`,
  `mcrs_minecraft_vanilla_server_state` and the tests of `mcrs_minecraft_server`: the same;
- `mcrs_minecraft_gui_hud`, `mcrs_minecraft_engine_bridge` and `mcrs_minecraft_network`: the count
  of `mcrs::alloc_sites` of one system each.

These tests guard the change:

- `every_vanilla_fixture_round_trips_through_json_nbt_and_the_wire` and the other cases of
  `tests/it/session/text.rs` in `mcrs_minecraft_protocol_clientbound`;
- `data_pack_text_checks_its_item_hover_at_load` in `mcrs_minecraft_registry_fixtures`;
- `a_chat_packet_forwards_its_text_without_allocating` in `mcrs_minecraft_protocol_clientbound`;
- `the_hovered_entry_shows_and_updates_its_item_tooltip_without_allocation` in `mcrs_minecraft_gui_container`;
- a size test in `mcrs_minecraft_text`: `Text` has the size of `usize`;
- `the_buffer_gives_the_result_of_the_specification` in `mcrs_minecraft_text`: the four inputs of
  section "The buffer of a text map", in JSON and in NBT.

Step 2 changes these parts of the public API:

- The parameter `T` ends on `TextNode`, `TextContent`, `TranslateArg`, `Style` and
  `HoverEvent`. `ContentField` and `DeclaredStyle` end.
- `ResolvedStyle` and `GlyphFont` move to `mcrs_minecraft_text_flatten`. `Style::resolve`
  becomes `ResolvedStyle::resolve`.
- `Text` derives `Debug`. It prints `Text(TextNode { .. })`, where `main` printed only the node.
- `TextNode` has no impl of `Serialize` or `Deserialize`. The derive with `remote = "Self"` gives
  it an inherent function `serialize`. The impl of `Serialize` for `Text` calls that function
  when the text has no plain string form. A node is read only as a part of a `Text`.
- `TextContent` has no impl of `Deserialize`. Its content is read only as a part of a text map.
- A repeated content key keeps its last value, as on `main`. Commit `0ac9a91ee2` kept the first
  value, and the second commit restores the last.
- A key that no content kind names is skipped. On `main` an unknown key with a `null` value is an
  error.
- The four inputs of section "The buffer of a text map" give the result of the specification.
- The error for a number read as a text names the number, as on `main`.

Commit `0ac9a91ee2` has the type `refactor`, but it changes the public API. The title of the
squash merge therefore does not use the type `refactor`.

If the maintainer publishes this RFD in the review, the merge also finishes step 2. Then the
merge sets the state to committed.

## Risks

- The tangle has no margin. The next grammar type that recurses fails the check. That goes to the
  maintainer, not to a cycle-cutting type.
- `Deref` and `DerefMut` to public node fields are an API commitment. A later move to the plain or
  rich form breaks callers.
- The second text model of block entities stays until its own change lands.

## Open questions

1. One visitor reads a text and an argument, and `Text::deserialize` refuses two of its results.
   A second visitor for arguments would be an eighth member of the tangle, above the limit of 7.
   The maintainer checks that the shared reader stands on its own merits and is not shaped by
   that limit.
2. The specification says nothing about a repeated key. The reader keeps the last value. The
   author of the specification confirms or corrects it.
3. Determination 6 of RFD 12 loses its stated reason. The maintainer keeps it without that reason
   or drops it in a separate change.
4. Four reasons in section "Options not chosen" are the author's. They are the reasons against
   the id into a private list, the separate serde tree, the read into NBT tags and the hover text
   as `RawText`. The maintainer confirms or corrects them.

## Objections

The review pass of RFD 1 read the text and commit `0ac9a91ee2` on 2026-12-13. A second reader
that did not write this RFD did the pass. These are its objections, each with its answer.

- The code landed before the determination. The answer: the maintainer decided to land this RFD
  with its implementation in one pull request. Section "What is known" describes the landed state.
- A repeated content key kept its first value, and a repeated style key kept its last value. The
  answer: the second commit keeps the last value for both.
- Commit `0ac9a91ee2` has the type `refactor` and changes the public API. The answer: section
  "Migration" lists the changes. The pushed commits stay as they are.
- Section "Supersedes" misquoted RFD 21 determination 2 and left out rows of RFD 21. The answer:
  the section quotes determination 2 and adds the rows. The notes of RFD 12 and RFD 21 follow.
- The file layout rests on proposed rules of RFD 51, and `uuid_form.rs` had one caller. The
  answer: section "The files of the crate" states the dependence, and the readers move into
  `text.rs`.
- JSON booleans in a buffered text become numbers, and an error in `with` is an error of the text.
  The answer: the buffer keeps a JSON boolean, and `with` goes into the buffer. Section "The
  buffer of a text map" gives the cost.
- An unknown key with a `null` value was an error. The answer: the reader skips an unknown key of
  a text map. The buffer keeps `null` in the map of an event and of `score`.
- The size test fixed the node size and assumed 64-bit pointers. The answer: the test checks only
  that `Text` has the size of `usize`.
- The drop of `mcrs::alloc_sites` is merged sites, "32 fields" is a count of matches, RFD 14 is
  superseded, and open question 1 was out of date. The answer: the text says so.
- A test of `Style` was in `color.rs`. The answer: it moved to `text.rs`.
- One visitor serves two types. The answer: open question 1.

The code review of the pull request found that `{"text":"ok","translate":null}` is an error, where
TXT-SAV-005 gives the literal `ok`. The answer: the buffer keeps `null` as a mark, and only the
chosen kind reads it. So the map gives the literal `ok`.

This text changed after the pass. RFD 1 asks for a new pass, and a second pass reads it before the
merge.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 2: Mission, principles and values, principle "Architecture before metrics".
- RFD 12: Split the text crate with open recursion. `docs/rfd/0012-text-crate-split.md`.
- RFD 13: Split the density crate along its hot and cold paths, for the rule of the lint
  `tangle`. `docs/rfd/0013-worldgen-density-crate-split.md`.
- RFD 14: The crate rule and the sub-group directories of a layer, determinations 7 and 9.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`. RFD 51 supersedes it.
- RFD 21: Close the text crate with file placement, without a cut.
  `docs/rfd/0021-text-crate-placement.md`.
- RFD 51: Crate boundaries by capability.
- `docs/spec/text-component.md`: TXT-MOD-001, TXT-STY-001, TXT-CNT-002, TXT-CNT-003,
  TXT-CNT-004, TXT-SAV-005, TXT-SAV-006, TXT-SAV-007, TXT-SAV-016, TXT-EQ-001 and TXT-EQ-002.

## Status

2026-12-13: the author proposes this RFD. The state is discussion.

2026-12-13: the maintainer decided to land this RFD with its implementation in one pull request.
Commit `0ac9a91ee2` implements migration step 2, and a second commit corrects the reader. The text
now describes that state and applies the objections of the review pass. The state stays
discussion. The maintainer rules on each proposed line in the review of the pull request, and
publishes this RFD at the merge if the maintainer so decides.
