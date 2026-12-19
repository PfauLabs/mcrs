# RFD 63: Command grammars in the wire layer

- Authors: andreypfau
- State: published
- Labels: text, command, crates, layers
- Amends: RFD 55, section "No crate for the entity selector". RFD 15, determination 18, for
  the home of the list grammar `pair_list`.

This RFD moves the grammars of the entity selector, of the coordinates and of the command line
from layer 4 to layer 2. Then the text decoder of layer 2 can parse the four strings of rule
TXT-SAV-017. Read this RFD before you change the text decoder or the selector parse. Also read it
before you change a crate that this RFD moves.

Terms:

- **The text decoder** is the code of `mcrs_minecraft_text` that makes a `Text` from the JSON
  form, the NBT form or the wire form.
- **A program** is a process that gets a text, for example a server, a proxy, a client or a bot.
- **The command reader** is the crate `mcrs_command_reader`.

The maintainer decided these points on 2026-12-19:

- The text decoder does the parse of TXT-SAV-017. No later step and no layer above does it.
- `mcrs_command_syntax`, `mcrs_command_reader`, `mcrs_minecraft_command_coordinate` and
  `mcrs_minecraft_game_mode` move to layer 2 as whole crates.
- A new layer 2 crate `mcrs_minecraft_selector` holds the parse of a selector. The selection of
  entities stays in layer 4. The permission check of a selector leaves the parse. The command
  argument does it.
- The range type of the data pack moves to `mcrs_minecraft_selector` in layer 2, with the name
  `NumericRange`. `mcrs_minecraft_entity_type_key` and
  `mcrs_minecraft_static_registry` move to layer 2 for the check of `type=`.
- The work has three pull requests, in the order of section "Migration".

The text marks each other choice as "proposed". The agent made these choices:

- the directories;
- the home of `NumericRange` and of the resource location token;
- the home of `pair_list`, and no move of `by_name`;
- the public surface of the selector crate and the split of the error type.

Nothing of this RFD is built.

## Problem

Rule TXT-SAV-017 of `docs/spec/text-component.md` comes with pull request #1335. The rule says
that the text decoder parses four strings:

| Field | Grammar | Specification |
|---|---|---|
| `selector` of a `selector` content | the entity selector | `argument-entity.md` |
| `nbt` of an `nbt` content | the NBT path | none yet, open question Q2 of `text-component.md` |
| `entity` of an `nbt` source | the entity selector | `argument-entity.md` |
| `block` of an `nbt` source | the block position | `argument-coordinates.md` |

A string that does not parse makes its content kind or its source not valid. The decoder then
takes the next valid content kind or source. The last row of the table of the rule names "each
other reader of the saved form, of NBT or of the wire form". That row applies to each program
that decodes a text: a proxy, a client, a save viewer or a bot. Such a program refuses the text.

The text crate `mcrs_minecraft_text` is in layer 2. Only the NBT path grammar is in layer 2
today. The selector grammar and the coordinate grammar are in layer 4. Layer 2 cannot depend on
layer 4. A dependency of the text crate on the crates of those grammars also makes a cycle.
`mcrs_minecraft_command_argument_vanilla` and `mcrs_minecraft_command` depend on the text crate
for the text of their errors.

## What is known

Each statement says how it is known. The author read the code at commit `6145177c9e`.

- `TextContent::EntityNames { selector }` and `TextContent::Nbt { nbt, source }` hold two of the
  strings as raw strings. `DataSource` holds `entity` and `block` as raw strings. Read in
  `crates/wire/mcrs_minecraft_text/src/text.rs` and `data_source.rs`.
- Without `type`, the visitor of `Text` tries `TextContent::read` for each content kind of
  `TYPES`. The first kind that reads wins. With `type`, an error of that kind is the error of the
  text. Read in `text.rs`.
- `DataSource` is an untagged enum. Serde tries `Entity`, `Block` and `Storage` in this order,
  and the first variant that reads wins. Read in `data_source.rs`.
- Each decode of a `Text` goes through that visitor: the JSON form, the NBT form and the wire
  form. `Decode for Text` calls `decode_wire` of `mcrs_minecraft_nbt_serde`. Read in `text.rs`.
- `RawText` keeps the bytes of a text and checks only the tag kind. It does not decode the
  fields. `RawText::to_text` decodes through the visitor. Read in `raw_text.rs`.
- The constructors of a text in code take a string and do not parse it. Read in `text.rs`.
- The selector parse uses items outside its module:
  - `read_identifier`, `SpannedIdentifier` and `ResourceError` of `mcrs_minecraft_command`;
  - `by_name` of `mcrs_minecraft_command_argument`, at one call;
  - the private module `pair_list.rs`;
  - the range type of `mcrs_minecraft_value_provider`, `EntityType`, `GameMode`,
    `check_compound` of `mcrs_minecraft_snbt`, and `uuid`.

  Read in `crates/rules/command/mcrs_minecraft_command_argument_vanilla/src/entity/`.
- The parse of a selector reads no registry. `select` and `suggest` use `Lookup`, and the parse
  does not. The parse checks `can_use_selectors` of the command level through `Source`. That
  check is the only use of `Source` in the parse. Read in `entity_argument.rs` and `selector.rs`.
- The parse consumes `@` before the permission check. The error does not move the cursor back,
  so the reader stops after `@`. Read in `entity_argument.rs` and `state.rs`.
- `Selector::select` is an inherent public method. `mcrs_minecraft_vanilla_command` calls it in
  `select.rs`, and two test files call it. It reads the option list again from the input of the
  `Selector`, with the visitor `visit_options`. Read in `selector.rs` and `options.rs`.
- `suggest` runs the parse and reads the parse state: the stop cursor, the next element, the
  option keys that stay available, and the prefixes of `gamemode` and `type`. Read in
  `entity_argument.rs` and `state.rs`.
- `EntityError` holds the parse errors and the errors of the argument: `SelectorNotAllowed`,
  `PlayerTooMany`, `EntityTooMany` and `PlayerEntities`. It also holds `Resource`. Its text comes
  from `ErrorText` of `mcrs_minecraft_command`. `From<EntityError> for ArgumentError` changes
  `EntityError::Resource` into `ArgumentError::Resource`. Read in `entity/error.rs` and
  `src/error.rs`.
- `pair_list.rs` uses only the command reader and `mcrs_command_syntax`. The selector parse and
  the block argument use it. Read in the code.
- `bounds.rs` of `mcrs_minecraft_value_provider` uses `std`, `serde`, `mcrs_minecraft_codec`
  and `java_double` of `mcrs_minecraft_snbt`. `java_double` writes the bounds into the error
  text of swapped bounds. 16 files use the range type. They are in 5 crates of layer 4 and in
  the argument crate. Read with `grep -rln NumericRange crates`.
- `mcrs_minecraft_codec`, `mcrs_minecraft_snbt`, `mcrs_minecraft_game_mode` and
  `mcrs_minecraft_entity_type_key` use `std`. Read in each `lib.rs`.
- The block position parse is `BlockPosArgument`. It is generic over the source of a command.
  Read in `crates/rules/command/mcrs_minecraft_command_coordinate/src/`.
- The stand-alone tree of each moved crate holds only crates of layers 1 and 2. The author
  measured it with the command of RFD 51, section "The checks":
  `cargo tree -p <crate> -e normal --prefix none --config 'resolver.feature-unification="selected"'`.

  | Crate | `mcrs` crates in its stand-alone tree |
  |---|---|
  | `mcrs_command_syntax` | none |
  | `mcrs_command_reader` | `mcrs_command_syntax` |
  | `mcrs_minecraft_command_coordinate` | the reader, syntax, `core`, `trig`, `resource`, `resource_id`, `wire`, `wire_macros`, `voxel` |
  | `mcrs_minecraft_game_mode` | `wire`, `wire_macros` |
  | `mcrs_minecraft_static_registry` | `resource`, `resource_id` |
  | `mcrs_minecraft_entity_type_key` | `static_registry`, `resource`, `resource_id`, `wire`, `wire_macros` |

  `mcrs_minecraft_game_mode` has an optional `bevy` feature that is off by default. CLAUDE.md
  permits such a feature below layer 5.
- The stand-alone tree of the text crate holds 41 packages. With the new dependencies of this
  RFD, it holds 60 packages of today, and the new crate `mcrs_minecraft_selector` makes 61. The
  author measured it with the same command. These are the 19 packages of today that are new in
  the tree:
  - `mcrs_command_reader`, `mcrs_command_syntax`, `mcrs_minecraft_command_coordinate`;
  - `mcrs_minecraft_core`, `mcrs_minecraft_trig`, `mcrs_voxel`;
  - `mcrs_minecraft_entity_type_key`, `mcrs_minecraft_static_registry`,
    `mcrs_minecraft_game_mode`;
  - `mcrs_minecraft_nbt_path`, `mcrs_minecraft_snbt`;
  - `derive_more`, `derive_more-impl`, `glam`, `libm`, `phf`, `phf_shared`, `siphasher` and
    `unicode_names2`.
- `crates/wire` holds 15 entries. The lint `wide-directory` refuses a directory with more than
  15 entries (RFD 51, section "The checks"). Read with `ls crates/wire`.
- The workspace finds each crate by a glob of its directory in `Cargo.toml`. Each user names a
  crate by its name. No file of the moved crates holds a relative path out of the crate. The key
  generator finds the directory of a key crate with `cargo metadata`. Read in `Cargo.toml` and
  in `tools/mcrs_minecraft_keys_generator/src/crate_dirs.rs`.
- Files outside the moved crates name their paths. These are `.gitattributes`,
  `tools/fixtures.json`, `tools/mcrs_minecraft_update/src/fixtures.rs`, `docs/spec/snbt.md`,
  `.agents/rules/codec.md` and pages of `docs-site/`. Read with `grep -rn` of each old path.

## Decision

### The parse sits in the text decoder

The maintainer decided it. The text decoder parses the four strings while it decodes a text. Each
program that decodes a text uses the text decoder, so each one gets the same result.

- `TextContent::read` parses `selector` of the `selector` kind and `nbt` of the `nbt` kind. An
  error makes that kind not valid. Without `type`, the visitor then takes the next kind, as
  TXT-SAV-005 says. With `type`, the error is the error of the text, as for each other error of
  a field of that kind today.
- `DataSource` parses `entity` and `block` with a `deserialize_with` function on each field. An
  error makes that variant not valid, and serde takes the next variant. Thus
  `{nbt:"v",block:"~ ~",storage:"mcrs:tc"}` gives the storage source.
- The parse checks that the grammar reads the whole string.
- Proposed: `RawText` does not parse. It does not decode a text, so the last row of TXT-SAV-017
  does not apply to it. A program that passes the bytes through also passes a text with a bad
  string. The next program that decodes the text refuses it.
- Proposed: the text keeps the raw string. The parse is a check, and the text stores no parsed
  value. The resolve step of the server parses the string again.
- Proposed: the constructors of a text in code stay as they are. They do not check the string.
  The code that builds such a text owns its strings.

### The crate map

The maintainer decided the moves and the new selector crate. The directories are proposed.

| Crate | Layer before | Layer after | Directory after |
|---|---|---|---|
| `mcrs_command_syntax` | 4, rules | 2, wire | `crates/wire/command/mcrs_command_syntax` |
| `mcrs_command_reader` | 4, rules | 2, wire | `crates/wire/command/mcrs_command_reader` |
| `mcrs_minecraft_command_coordinate` | 4, rules | 2, wire | `crates/wire/command/mcrs_minecraft_command_coordinate` |
| `mcrs_minecraft_selector` (new) | none | 2, wire | `crates/wire/command/mcrs_minecraft_selector` |
| `mcrs_minecraft_game_mode` | 4, data | 2, wire | `crates/wire/core/mcrs_minecraft_game_mode` |
| `mcrs_minecraft_static_registry` | 4, data | 2, wire | `crates/wire/registry/mcrs_minecraft_static_registry` |
| `mcrs_minecraft_entity_type_key` | 4, data | 2, wire | `crates/wire/registry/mcrs_minecraft_entity_type_key` |
| `mcrs_minecraft_nbt` | 2, wire | 2, wire | `crates/wire/nbt/mcrs_minecraft_nbt` |
| `mcrs_minecraft_nbt_serde` | 2, wire | 2, wire | `crates/wire/nbt/mcrs_minecraft_nbt_serde` |
| `mcrs_minecraft_nbt_path` | 2, wire | 2, wire | `crates/wire/nbt/mcrs_minecraft_nbt_path` |
| `mcrs_minecraft_snbt` | 2, wire | 2, wire | `crates/wire/nbt/mcrs_minecraft_snbt` |

Proposed: the directory `crates/wire/nbt`. RFD 14 planned it for `nbt`, `nbt_path` and `snbt`.
This RFD adds `nbt_serde`, which RFD 14 did not list. The move frees the entries that the new
directories `command` and `registry` need. `crates/wire` then holds 14 entries: 15, less 4 NBT
crates, plus `nbt`, `command` and `registry`. `crates/wire/core` holds 5 crates.

The text crate gets four normal dependencies: `mcrs_minecraft_selector`,
`mcrs_minecraft_command_coordinate`, `mcrs_minecraft_nbt_path` and the command reader. None of
them depends on the text crate, so no cycle forms.

### The selector crate

`mcrs_minecraft_selector` parses a selector string into a `Selector` value. It has no Bevy, no
tokio and no registry. Proposed: it uses `std`, because `mcrs_minecraft_codec` and
`mcrs_minecraft_snbt` use `std`.

Proposed, the parts that move from `mcrs_minecraft_command_argument_vanilla/src/entity/`:

- The grammar: `option_key.rs`, `options.rs`, `invertible.rs`, `list_option.rs` and `state.rs`.
- The parsed value: `Selector`, `Target`, `SelectorKind`, the criteria and the tables `KINDS`,
  `SORTS` and `KEYS`.
- The parse: the body of `read_selector` without the permission check.

Proposed, the parts that stay in the argument crate:

- `EntityArgument`, with its check of one entity and of players only, its suggestions and the
  permission check.
- `Candidate`, `EntityBounds` and the test of a candidate against the criteria.
- `select`. Rust permits an inherent method only in the crate of its type. Thus `select` and the
  test of a candidate become functions of the argument crate. `select.rs` of
  `mcrs_minecraft_vanilla_command` and the two test files call the function.

Proposed, the public surface of the selector crate. It is a commitment to users of layer 2.

- A parse function that takes the reader and a parse state, and returns a `Selector` or a
  `SyntaxError<SelectorError>`.
- The parse state. It is public, and a caller can make an empty one. It holds the stop cursor, the
  next element, the option keys that stay available and the prefixes of `gamemode` and `type`.
  `suggest` of the argument reads it. The argument also makes one with the stop at the start for
  the permission error.
- `Selector` with read access to its target and its criteria. The option list stays a visitor
  that reads the options again from the input, as today.
- `SelectorError`, an enum of the errors of the parse only.
- The tables of the kinds, the sort orders and the option keys, with their names and the keys of
  their tooltips.

Proposed, no move of `by_name`. It is a lookup of four lines in a slice, and the selector parse
calls it once. The selector crate finds the sort order in `SORTS` with `Iterator::find`.

Proposed, the split of the error type:

- `SelectorError` holds the errors of the grammar, with `Nbt(SnbtError)` and `IdInvalid`.
- `EntityError` of the argument crate holds `Selector(SelectorError)`, the four errors of the
  argument and `Resource(ResourceError)`.
- `From<EntityError> for ArgumentError` changes `Selector(SelectorError::IdInvalid)` into
  `ArgumentError::Resource(ResourceError::IdInvalid)`, as it does with `Resource` today.
- `ErrorText` stays in `mcrs_minecraft_command`. Its implementation for `EntityError` gives the
  text of the inner `SelectorError`. The orphan rule permits it, because `EntityError` is a type
  of the argument crate.

Thus each error value and each error text of a command stays the same.

### The permission check

The maintainer decided that the check leaves the parse. Proposed: the argument does the check
before it calls the parse, in the same order as today.

1. The argument consumes `@` at the cursor.
2. When the level cannot use selectors, the argument returns `SelectorNotAllowed` at the start.
   The reader stops after `@`, as today.
3. Otherwise, the argument moves the cursor back to the start and calls the parse.

When the input does not start with `@`, the argument calls the parse at once. A name or a UUID
needs no permission, as today.

`suggest` does the same check. On the permission error, it uses a parse state with the stop at
the start and the next element "a name or a selector". Thus the error, the cursor and the
suggestions do not change.

A text has no command level. The text decoder parses each selector as if the level can use
selectors. TXT-SAV-017 asks for the grammar only.

### The small items

Proposed, a home in layer 2 or layer 1 for each small item that the selector parse uses:

| Item | Home before | Home after |
|---|---|---|
| the range type and its codec, `bounds.rs`, as `NumericRange` in `numeric_range.rs` | `mcrs_minecraft_value_provider`, layer 4 | `mcrs_minecraft_selector`, layer 2 |
| the list grammar `pair_list.rs` | `mcrs_minecraft_command_argument_vanilla`, private | the command reader, layer 2, public |
| the character set of a resource location, and the read of the longest resource location at the start of a string | `mcrs_minecraft_command`, layer 4 | `mcrs_minecraft_resource`, layer 1 |

The reasons:

- `bounds.rs` uses codec, serde and `java_double` of snbt. Codec is below snbt, so codec cannot
  hold the range type. The selector crate already uses snbt for `nbt=` and uses the range type.
  Five crates of layer 4 then depend on the selector crate for a range of numbers.
- `java_double`, `java_float` and `write_java_number` stay in snbt. The two first functions call
  the third. A move to `mcrs_minecraft_numeric` gives snbt a dependency for one item, and
  `mcrs_minecraft_vanilla_command` a dependency on snbt for one item.
- The old name of the range type is the name of a class of the game. The new name is
  `NumericRange`. `NumberRange` is already a type of the command tree and of the loot conditions.
- `pair_list.rs` uses only the command reader and the syntax crate. The selector crate and the
  block argument use it, so it can no longer be private to one crate. This amends determination
  18 of RFD 15.
- `mcrs_minecraft_resource` owns the resource location. The read function takes a string and
  returns the resource location and its length. It needs no command reader.
  `read_identifier` of `mcrs_minecraft_command` and the selector parse each call it.

The users of each item change their import in the same pull request. No re-export of an old path
stays.

### Users of the moved crates

A move to a lower layer does not break a user. The users of the moved crates stay in their layers.
21 crates use `static_registry`, about 45 crates use `entity_type_key`, and about 60 crates use
`game_mode`. Read in the `Cargo.toml` of each crate. A crate name does not change, so a user
changes no line.

## RFD 51 reasons

The maintainer named two reasons of RFD 51. This section gives the evidence.

**The cut keeps the direction of the layers.** Conditions 1 and 3 of "The layer test" name Bevy
and tokio. Those conditions do not separate layer 4 from layer 2. Thus the evidence is the layer
rule itself: the stand-alone tree of each moved crate holds only crates of layers 1 and 2.
Section "What is known" gives the trees of the six whole crates. For the selector parse:

- No file of the set names an item outside the set, after the moves of section "The small items".
  The permission check leaves the parse.
- The entry point is the parse function. The text decoder calls it without the rest of the
  argument crate.
- No crate of layer 2 owns the concept of a selector. The set holds one model: the grammar of a
  selector and its parsed value. It is more than one helper.

**Several crates share a contract.** Two crates that exist before the cut use the selector
grammar. `mcrs_minecraft_command_argument_vanilla` uses it from pull request (a). The text decoder
of `mcrs_minecraft_text` is a planned user (RFD 51, "A planned user"), and pull request (b) of
section "Migration" adds the use. The grammar holds its invariants without the code of its users.
The same string gives the same result and the same error in each user. The coordinate grammar
and the command reader have the same two users, and the command reader has ten more.

RFD 55 said "no selector crate". It named this condition to reopen that choice: "A production
crate or a profile row that takes the entity selector without the argument set." The text crate
is such a crate.

## Migration

The maintainer decided the order. Pull request (a) starts after the open pull requests that change
the command crates land.

1. **(a) `refactor`: move the crates and split the selector parse.** No behaviour changes.
   - Move the directories of the crate map. Change the paths and the member globs in the root
     `Cargo.toml`.
   - Change each path literal of a moved crate outside the crate. Section "What is known" lists
     the files.
   - Change section "Layers" of `AGENTS.md`. Layer 2 then also holds the command line grammars
     of a text, the game modes and the entity type table.
   - Create `mcrs_minecraft_selector`, and move the grammar into it.
   - Move `bounds.rs`, `pair_list.rs` and the resource location read to their homes.
   - Move the permission check into the argument.
   - Change each import. Delete each old path in this pull request. No re-export stays.
   - Run `cargo run -p xtask -- crate-map` and the layer check. Only the generator changes
     `docs/crates.md`.
2. **(b) `fix`: apply TXT-SAV-017 in the text decoder.** This step starts after #1335 merges.
   The parse of the `nbt` string also waits for the answer to open question Q2. Add the parse to
   `TextContent::read` and to `DataSource`. The tests use the examples of TXT-SAV-017.
   When #707 has merged, add the moved crates and the selector crate to its publish set, before
   the text crate.
3. **(c) `feat`: `tellraw` and the `nbt` content.** Resolve the `nbt` content with the styled
   text of a tag of SNBT-PRINT-004 to SNBT-PRINT-006 (`snbt.md`). The styled printer makes a
   `Text`, and the text crate depends on `mcrs_minecraft_snbt`. Thus the printer cannot live in
   `mcrs_minecraft_snbt`. Proposed: it lives in the text crate.

## Options not chosen

- **A grammar as a type parameter, or a `DeserializeSeed` with an empty host.** The text type
  takes a parse function from the layer above. A user of layer 2 alone gets the empty host, and
  that host accepts each string. Thus a proxy or a client lets through the strings that the rule
  refuses. CLAUDE.md also says that an empty host is not a reason for a trait.
- **A pass over the NBT tag in layer 4 before the text decoder.** The pass repeats the schema of
  a text: the content kinds, their order and the sources. It also misses the JSON form and each
  program below layer 4.
- **A check only in the command argument, the item argument and the sign.** It breaks the last
  row of the table of TXT-SAV-017.
- **Move all of `mcrs_minecraft_command_argument_vanilla` to layer 2.** The crate uses the block
  registry, loot and the command tree. Those crates are in layer 4.
- **Keep the permission check in the parse with a level argument.** The text decoder then gives a
  level that it does not have. The check belongs to a command source.
- **Move `by_name` to the command reader.** That makes a lookup of four lines a public item of
  layer 2 for one call.

## What would reopen this

- A program of layer 2 that must accept a string that does not parse. Then TXT-SAV-017 changes
  first, and the check moves to a layer above.
- A selector grammar that needs a registry at parse time, for example a check of a tag of entity
  types. Then the selector crate leaves layer 2, or the check moves to `select`.
- A measured cost of the 20 new packages in a user of the text crate alone that the maintainer
  does not accept.
- A grammar crate of this RFD that needs `Text`.

## Open questions

1. **Q2 of `text-component.md`.** Which specification owns the grammar of an NBT path? Pull
   request (b) parses the `nbt` string only after the answer. The code of the grammar is already
   in layer 2, in `mcrs_minecraft_nbt_path`.

## Objections

The review pass of RFD 1 ran on the first text. Its findings changed the text. These objections
stay:

- The text crate gets 20 more packages, and a published text crate carries them. Pull request
  #707 publishes the text crate and eight other crates. With this RFD, that set also needs the
  moved crates and the selector crate, published before the text crate. Pull request (b) adds
  them to the publish set, in the order of their dependencies. It stands. TXT-SAV-017 asks each program to parse, and the grammars are the cost
  of the parse.
- The parse runs on each decode of a `selector` content or an `nbt` content, also when no step
  resolves it. It stands. The agent assumes that those content kinds are rare in the texts of the
  wire. Nobody measured it.
- The resolve step parses the string a second time. It stands until a measurement shows a cost.
  A stored parsed value makes the text type hold a borrowed form of a grammar.

## References

- RFD 1: Requests for Discussion.
- RFD 2: Mission, principles and values.
- RFD 14: The crate rule and the sub-group directories of a layer.
- RFD 15: The command crates, determination 18.
- RFD 51: Crate boundaries by capability, sections "The reasons that are allowed", "A planned
  user", "The layer test" and "The checks".
- RFD 55: Command arguments by capability.
- `docs/spec/text-component.md`, TXT-SAV-005, TXT-SAV-007 and TXT-SAV-017 (pull request #1335).
- `docs/spec/argument-entity.md`, `docs/spec/argument-coordinates.md`, `docs/spec/snbt.md`.
