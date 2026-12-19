# RFD 15: Split the command crate into graph, syntax and parse

- Authors: andreypfau
- State: discussion
- Labels: crate, command
- Amended by: RFD 63 (determination 18: the list reader moves to `mcrs_command_reader` in layer 2)

This RFD splits `mcrs_command` into three crates in layer 4 (`rules`): `mcrs_command_graph`,
`mcrs_command_syntax` and `mcrs_command`. Before the split, the parse operations move off the
type `Graph`. Read this RFD before you change the command graph, the string reader, the parser or
a caller of `Graph`.

The maintainer determined points 12 to 20 on 2026-12-06. They split the syntax crate into `mcrs_command_syntax`
and `mcrs_command_reader`. Section "Redesign of the syntax crate" holds that design.

The maintainer approved the direction of the design. This includes the three crates, the
receiver of the parse operations, the name of the syntax crate and the order of the work. Section
"Determination" lists these points. The text marks each other detail as "proposed". The author
read the facts on the branch `deslop` at commit `83cd776d5`. No build and no test ran for this
RFD, so the compiler did not check the signatures in this text.

## Problem

`src/` of `mcrs_command` holds 20 entries. The crate rule of RFD 14 allows 15. The baseline
`.deslop-please.allow` holds the line `wide-directory crates/rules/command/mcrs_command/src/`, and
RFD 14 allows no such line.

The crate holds three things: the command graph, the text that an argument reads, and the parser
that joins the two. A user cannot take one of them alone. A crate that registers commands
compiles the parser and the executor, but it calls neither.

The cause is the type `Graph`. Three files hold an `impl Graph` block: `graph.rs` (storage),
`usage.rs` (usage text) and `parse.rs` (`check`, `parse`, `level`, `suggest`, `value`). An
inherent `impl` block must be in the crate of its type. Thus the parser and the suggestion walk
are locked into the crate of the graph. `exec.rs` already has the other shape: `execute` and
`resume` are free functions, and `Chain::copy_from` takes the graph as an argument.

A second fault is in `argument.rs`. It holds two traits. `Argument` uses the reader and the errors
only. `ArgumentSet` takes a `ContextView` in its `suggest`, and `ContextView` holds `NodeId`. So
one file holds a syntax item and a parse item.

This RFD uses these terms:

- The **graph crate** is `mcrs_command_graph`. A **graph file** is a file that goes to it.
- The **syntax crate** is `mcrs_command_syntax`. A **syntax file** is a file that goes to it.
- The **parse crate** is `mcrs_command` after the split. A **parse file** is a file that stays
  in it. RFD 14 calls this part the remainder.
- The **command graph** is the value of type `Graph`: the nodes and their edges.

## What is known

Each fact comes from the command in its row, run at the root of the repository at `83cd776d5`.

| Fact | Value | Command |
|-|-|-|
| entries of `src/` | 20: 19 modules and `lib.rs` | `ls crates/rules/command/mcrs_command/src \| wc -l` |
| baseline lines of the crate | 2: `wide-directory` (line 139), `shallow-module mcrs_command` (line 64) | `grep -n 'mcrs_command\b' .deslop-please.allow` |
| crates with a direct, normal dependency | 6 | `grep -l 'mcrs_command.workspace' crates/*/*/*/Cargo.toml`, then the section of each line |
| crates with a dev-dependency only | 1: `mcrs_minecraft_server` | the same command |
| dependencies of the crate | none; dev-dependency `mcrs_test_alloc` | `crates/rules/command/mcrs_command/Cargo.toml` |
| crates in `crates/rules/command` | 5 | `ls crates/rules/command \| wc -l` |
| integration tests | 21 in 5 modules; `reader.rs` holds 8 | `grep -c '#\[test\]' crates/rules/command/mcrs_command/tests/it/*.rs` |

**The import graph of the files.** The author read the `use` lines of each file with
`grep -n 'crate::\|super::' crates/rules/command/mcrs_command/src/*.rs`. The edges are:

```
graph files   node_id, node_kind, requirement, fork_mode, contains    no import
              node -> node_id, node_kind
              graph -> node, node_id, requirement
              argument_handle, build_error -> node_id
              graph_builder -> argument_handle, build_error, fork_mode, graph, node, node_id, node_kind
              usage -> graph, node, node_id, node_kind, requirement
syntax files  span    no import
              error -> span
              suggest -> span
              reader -> error, span
parse files   context_view -> node_id, span
              argument -> context_view, error, reader, span, suggest
              parse -> argument, argument_handle, contains, context_view, error, graph,
                       node_id, node_kind, reader, requirement, span, suggest
              exec -> context_view, graph, node, node_id, parse, span
```

No graph file imports a syntax file, and no syntax file imports a graph file. They meet only in
the parse files. `contains.rs` has one reader today, `parse.rs`, in `Graph::value`.

**The module cycle that the crate map reported does not exist.** The map reported the cycle
`argument -> context_view -> node -> argument`. The check matched variant names as types:

- `context_view.rs` imports `node_id` and `span` only. It names the enum variant `Entry::Node`.
- `node.rs` imports `node_id` and `node_kind` only. It names the variant `NodeKind::Argument`
  and has a method `argument()`.

The imports are the same at commit `db6b4dbad`, the commit of the map
(`git show db6b4dbad:crates/rules/command/mcrs_command/src/node.rs`). RFD 14, determination 6,
records this finding.

**Items with `pub(crate)` visibility.** Only graph files use `NodeId(pub(crate) u32)`, the fields
of `Node`, `Graph::nodes`, `Graph::usable`, `Node::root` and the fields of `ArgumentHandle`.
`parse.rs` and `exec.rs` read a node through its public methods. Only parse files use `Entry`,
`contexts`, `ParseResult::entries`, `ParseResult::command_context`, `ContextView::span`,
`ContextView::suggestion_parent` and `SuggestionParent::root`. `Node::is_literal` has one caller,
`parse.rs:210`. The command:
`grep -nE 'usable|NodeId\(|Node::root|is_literal|\.(kind|parent|children|requirement|command|redirect|modifier|forks|nodes)\b' crates/rules/command/mcrs_command/src/{parse,exec,context_view,argument}.rs`.
Its hits are calls of public methods, such as `kind()` and `children()`, and fields of the own
types of these files. None is a `pub(crate)` item of a graph file. `src/` holds no `pub(super)`
and no `pub(in ..)` item (`grep -rn 'pub(super)\|pub(in' crates/rules/command/mcrs_command/src`).

**What each user imports.** The command collects the `mcrs_command::` paths of the `src/` of a
crate, with the multi-line `use` lists:

```
find <crate>/src -name '*.rs' -print0 | xargs -0 perl -0777 -ne \
  'while(/mcrs_command::(\{[^}]*\}|[A-Za-z_]+)/g){$x=$1;$x=~s/[{}\s]//g;print "$_\n" for split /,/,$x}' \
  | sort -u
```

An inherent method needs no import. So the author also searched the users for calls of the
`Graph` methods that this RFD removes. The command finds 30 calls in 9 files:

```
grep -rlE 'mcrs_command' crates --include='*.rs' | xargs perl -0777 -ne \
  'while(/\b(graph|tree)\s*\.\s*(parse|check|suggest|value)\(/g){print "$ARGV $2\n"}'
```

The count is a lower bound: it finds only a receiver with the name `graph` or `tree`. 13 calls
are `parse`, 9 are `check`, 4 are `suggest` and 4 are `value`. Four of the 9 files are production
code: `parse_line.rs`, `answer_suggestion.rs` and `context.rs` of
`mcrs_minecraft_command_engine`, and `command_input.rs` of `mcrs_minecraft_chat_client`.
`mcrs_minecraft_command` and `mcrs_minecraft_vanilla_command` call none of the four methods.

No text in `docs/`, `docs-site/src/` or `.agents/` names one of the four methods
(`grep -rnE 'Graph::(parse|check|suggest|value)' docs docs-site/src .agents`). Only
`docs/command-dimensions.md` names an item of the crate, `mcrs_command::resume`, and that item
stays in the parse crate.

## Determination

The maintainer decided these points.

1. **The crate splits into three crates:** `mcrs_command_graph`, `mcrs_command_syntax` and
   `mcrs_command`. RFD 14, determination 6, also records this.
2. **The parse operations become methods of the parse types that take the graph:**
   `ParseScratch::parse(graph, ..)`, `ParseResult::command(graph)` and
   `ParseResult::suggest(graph, ..)`. `Graph::argument(handle)` replaces `Graph::value`. It is
   the only new public item.
3. **The syntax crate has the name `mcrs_command_syntax`.**
4. **The work has four steps in this order.** First this RFD, then the refactor in place that
   takes the parse off `impl Graph`. Then the files move into the crates. The cut of
   `command_coordinate` of the crate map comes last.
5. **The meaning test compares a part against the remainder, the parse crate.** It does not
   compare a part against a sibling part. The graph crate and the syntax crate each pass with
   `mcrs_minecraft_command` and `mcrs_minecraft_vanilla_command`. This settles open question 1.
6. **`exec.rs` stays one file.** The parse crate has room for a split, and the count does not need
   it. This settles open question 3.
7. **The lint runs after steps 2 and 3.** Each step records the result of `deslop-please` in
   section "Status", including the line `shallow-module mcrs_command`. A finding on a new crate
   is a question to the maintainer. This settles open question 2.

8. **Each pair of parts needs a witness.** A witness is a crate that builds one part and does not
   build the other part, through its normal dependencies. One side is enough for a pair.
   `mcrs_minecraft_command` is the witness of the graph crate against the parse crate and of the
   syntax crate against the parse crate. The witness of the syntax crate against the graph crate
   is the crate `mcrs_minecraft_command_coordinate`. That crate must not name
   `mcrs_minecraft_command`, because `mcrs_minecraft_command` names the graph crate. Section
   "Status" gives the proof of this witness.
9. **Public surface of the graph crate.** `GraphBuilder::redirect(node, target, modifier)` sets
   the redirect of a node and its optional modifier in one call. The modifier is a pair of the
   handler and the `ForkMode`. `GraphBuilder::modifies` and
   `BuildError::ModifierWithoutRedirect` are removed. A modifier has no meaning without a
   redirect, so the builder cannot hold that state.
10. **Public surface of the syntax crate.**
    - `Reader::read_number::<T, E>()` reads a number of each type `T` that has the trait
      `Number`. The trait `Number` is public. This read replaces `read_int`, `read_long`,
      `read_float` and `read_double`, which differed only in data. The trait holds that data: the
      limits, the error for a missing number, the error for an invalid number and the test for a
      finite value.
    - `BoolArgument::read` replaces `Reader::read_bool`. The argument owns the words and the
      errors of its value.
    - `Reader::read` and `Reader::span_from` are `pub(crate)`. `Reader::peek_nth` is removed.
      `Reader::remaining` gives the same look ahead.
    - `Reader::read_string` stays a method of `Reader`. `LibraryError` holds a `StringSpan`. A
      read on `StringSpan` returns a `SyntaxError`. Then the two types know each other in a
      circle, and the lint reports the circle as a `tangle`.
    - No trait, no wrapper and no forwarder is added to change a count of the lint.
    - `eq_ignore_case` is not an item of the syntax crate. The entity search of
      `mcrs_minecraft_command_argument_vanilla` is its one user, and the comparison lives there.
11. **The coordinate crate takes values, not the command source.** The resolve functions take
    the position, the look and the anchor position as values. The implementation of `ErrorText`
    for the coordinates error stays above the coordinate crate. The details below are proposed
    by the author and are on the branch.
    - `Coordinates::position(origin, anchor, look)`, `RotationValue::resolve(origin)` and
      `ColumnCoordinates::block(origin)` are the signatures. A caller reads the values from its
      `Source`. `Source::look` is a new function that gives the look.
    - `Vec3Argument` implements `Argument<S>` for each source type `S`, as the other coordinate
      arguments do.
    - `CoordinatesError::translation_key` is a new function that gives the translation key of
      an error. The argument set of `mcrs_minecraft_command_argument_vanilla` makes the text
      component from the key. The error is `non_exhaustive`, so a match in another crate needs
      a wildcard arm with a text of its own. The other choice removes that attribute and
      keeps the keys above.
    - Thus `mcrs_minecraft_command_coordinate` names `mcrs_command_syntax`,
      `mcrs_minecraft_core`, `mcrs_minecraft_numeric` and `glam`. It names neither
      `mcrs_minecraft_command` nor `mcrs_minecraft_text`.

The maintainer approved the direction of determinations 1 to 11. The state is `discussion`
because the review pass of RFD 1 has not run and the maintainer has not published the RFD.

**Determinations 12 to 20.** The maintainer decided them on 2026-12-06. They answer the
finding on the syntax crate that section "Status" records. Section "Redesign of the syntax
crate" gives the facts, the counts and the plan.

12. **The syntax crate is not a deep module. No design that keeps the name rule and the
    witnesses makes it one.** It is the set of
    instructions that the specifications use: "next is", "skip", "read a string". The depth of
    the command family is in the argument crates and in the parse crate, and they pass the lint.
    The design makes the shared part narrow: a short list of things, and a short list of
    functions for each thing.
13. **The syntax crate splits into two crates along a seam that the code shows.**
    - `mcrs_command_syntax` keeps the report of a read: `Span`, `StringSpan`, `SEPARATOR`,
      `LibraryError`, `ErrorKind`, `SyntaxError` and the suggestion types.
    - `mcrs_command_reader` is new. It holds the reader of an argument: `Reader`, `StringValue`,
      `Number`, `Argument`, the library arguments and `is_whitespace`. It depends on
      `mcrs_command_syntax`.
    - A parser and a chat screen use a report. Only the author of a grammar uses a reader.
    - This point supersedes the number of crates in determination 1.
14. **`ArgumentSet::check` takes the input and the start, and returns the end.** The signature
    is `check(&self, input: &str, start: usize, source: &S) -> Result<usize, SyntaxError<Self::Error>>`.
    The parse crate then names no item of the reader crate. `mcrs_command` is the witness of the
    pair of the syntax crate and the reader crate. `check_compound` of `mcrs_minecraft_snbt`
    crosses its boundary in the same way.
15. **A library argument reads its token.** `StringArgument::read` reads an unquoted string or a
    string. `NumberArgument::read` reads a number. `BoolArgument::read` stays. `Reader` loses
    `read_unquoted`, `read_string` and `read_number`. The body of each read moves into the
    function of its argument, as `BoolArgument::read` holds its body today. A function that only
    calls a read of `Reader` is a forwarder, and the lint then puts that read on the list of
    `Reader`. This point extends the rule of determination 10 for `bool` to each token. It
    supersedes the first and the fourth bullet of determination 10.
16. **`Reader` has one function for each cursor step.** The public functions are `at`, `peek`,
    `accept`, `expect`, `read_while`, `skip_whitespace` and `set_cursor`, and the accessors
    `cursor` and `input`. `accept(c)` skips `c` when next is `c`, and tells the caller. `new`,
    `peek_is`, `at_end`, `remaining` and `skip` go: `peek` and `accept` give each of them. The
    2 calls of `remaining` in `bounds.rs` read the input from the cursor. This point supersedes
    the third bullet of determination 10, which keeps `remaining`.
    - Trials 3 and 4 of section "Status" made the same moves in one crate and did not clear the
      finding. Here the list reader removes about half of the calls first, and the cut of
      determination 13 makes each list short. No trait, wrapper or forwarder is added.
17. **`recycle` becomes `Suggestion::recycle`.** It takes a buffer of suggestions and gives a
    buffer of suggestions. `select.rs` of `mcrs_minecraft_vanilla_command` keeps a private
    function for its own buffers, which hold no suggestion. The buffers of
    `answer_suggestion.rs` and of `command_input.rs` hold `Suggestion` values.
18. **The list grammar gets one reader, in its one user crate.** The private module
    `pair_list.rs` of `mcrs_minecraft_command_argument_vanilla` reads a list of `name=value`
    pairs in brackets. The property list of a block, the property list of a tag, the options of
    a selector and the second read of a property list use it. No grammar enters the syntax
    crate or the reader crate. This point settles option 4 of section "Status" without a second
    RFD.
19. **`is_whitespace` keeps two copies.** The reader crate owns the copy of the command text.
    `mcrs_minecraft_snbt` keeps its copy: it is in layer 2 and cannot name a crate of layer 4.
    No crate is made for one function.
20. **The tests pin the list grammar before the move.** Section "Parity plan of the list
    grammar" gives the rows. One row fails at this commit, so a `fix` commit comes before the
    `refactor` commit.

## Proposal

### Crate map

The three crates are in `crates/rules/command/`, in layer 4. That directory goes from 5 to 7
crates, and to 8 with `mcrs_minecraft_command_coordinate`. Each crate is `#![no_std]` with `alloc`. No crate has
a dependency outside the three, as today.

| Crate | Entries of `src/` | Files | Depends on |
|-|-|-|-|
| `mcrs_command_graph` | 12 | `lib`, `node_id`, `node_kind`, `node`, `requirement`, `fork_mode`, `graph`, `graph_builder`, `argument_handle`, `contains`, `build_error`, `usage` | none |
| `mcrs_command_syntax` | 6 | `lib`, `span`, `error`, `reader`, `suggest`, `argument` | none |
| `mcrs_command` | 5 | `lib`, `argument_set`, `context_view`, `parse`, `exec` | `mcrs_command_graph`, `mcrs_command_syntax` |

- The graph crate holds the command graph. It holds the nodes, the typed argument handles, the
  builder with its checks, and the usage text. It is generic over the argument set, the
  requirement and the handler. It reads no text.
- The syntax crate is the interface for the author of an argument. It holds the string
  reader, the syntax errors, the suggestion list, the trait `Argument` and the built-in
  arguments. It knows no node.
- The parse crate parses text against a command graph. It gives suggestions for a
  parse, and runs the stages of a parse.

`usage.rs` goes to the graph crate. Its `impl Graph` block walks the graph with `Requirement` and
writes to a `String`, and it uses no syntax file. `contains.rs` goes to the graph crate with
`argument_handle.rs`, because `Graph::argument` uses the two. They are the typed argument
mechanism of the graph.

### The meaning test of RFD 14

RFD 14, item 2 of the rule, asks for an own dependency or an own user for each part. No part has
a dependency, so each part needs an own user. A user names the part in its manifest and does not
name the parse crate. The table gives the direct, normal users after the cut. It
comes from the import command of section "What is known".

| User | `mcrs_command_graph` | `mcrs_command_syntax` | `mcrs_command` |
|-|-|-|-|
| `mcrs_minecraft_command` | `Graph`, `NodeId`, `NodeKind`, `Requirement` | `ErrorKind`, `LibraryError`, `Reader`, `Span`, `StringSpan`, `StringValue`, `SuggestionBuilder`, `SuggestionList`, `SuggestionText`, `SyntaxError`, `starts_with_ignore_case` | no |
| `mcrs_minecraft_vanilla_command` | `ArgumentHandle`, `BuildError`, `NodeId` | `BoolArgument`, `DoubleArgument`, `FloatArgument`, `IntegerArgument`, `StringArgument`, `recycle` | no |
| `mcrs_minecraft_command_argument` | `NodeId` (`time.rs`) | `Argument`, `LibraryError`, `Reader`, `SEPARATOR`, `Span`, `StringArgument`, `StringValue`, `SuggestionBuilder`, `SuggestionText`, `SyntaxError`, `starts_with_ignore_case` | `ContextView` (`time.rs`) |
| `mcrs_minecraft_command_argument_vanilla` | `BuildError`, `Contains`, `Graph`, `GraphBuilder`, `NodeId` | `Argument`, the built-in arguments, the reader, the errors, the suggestions | `ArgumentSet`, `ContextView` |
| `mcrs_minecraft_chat_client` | `Node`, `NodeId`, `NodeKind`, `Presence`, `UsageDepth` | `Span`, `Suggestion`, `SuggestionBuilder`, `SuggestionList`, `SuggestionText`, `is_whitespace`, `recycle`, `starts_with_ignore_case` | `ArgumentSet`, `ParseResult`, `ParseScratch`, `SuggestionParent` |
| `mcrs_minecraft_command_engine` | `ArgumentHandle`, `BuildError`, `Contains`, `ForkMode`, `Graph`, `GraphBuilder`, `NodeId` | `Argument`, `Suggestion`, `SuggestionList`, `recycle`, and `Reader` after change 2 | `ArgumentSet`, `Chain`, `End`, `Executor`, `Failure`, `Limits`, `ParseScratch`, `Resume`, `SourceLists`, `Stage`, `resume` |

The result of the test for each part:

| Part | Test | Own user |
|-|-|-|
| `mcrs_command_graph` | own user | `mcrs_minecraft_command`, `mcrs_minecraft_vanilla_command` |
| `mcrs_command_syntax` | own user | `mcrs_minecraft_command`, `mcrs_minecraft_vanilla_command`; also the crate `command_coordinate` of the map |
| `mcrs_command` (parse crate, the remainder) | not tested | `mcrs_minecraft_command_engine`, `mcrs_minecraft_chat_client`, `mcrs_minecraft_command_argument_vanilla`, `mcrs_minecraft_command_argument` |

`mcrs_minecraft_command` writes the command graph to a packet. `mcrs_minecraft_vanilla_command`
registers commands. Neither parses a line. So neither names the parse crate in its manifest after
the cut.

No crate takes the graph crate without the syntax crate today. The two parts share no edge, and
each is a named abstraction.

The crate map that RFD 14, determination 4, approves cuts the crate `command_coordinate` out of
`mcrs_minecraft_command_argument`. The map drops the prefix `mcrs_minecraft_` from the name. The
crate takes 13 files: `align`, `block_floor`, `block_pos_argument`, `column_pos_argument`,
`coordinate_reader`, `coordinates`, `coordinates_error`, `rotation_argument`, `rotation_toward`,
`rotation_value`, `swizzle_argument`, `vec3_argument` and `world_coordinate`. These files import
only `Argument`, `LibraryError`, `Reader`, `SEPARATOR`, `SuggestionBuilder`, `SuggestionText` and
`SyntaxError` from `mcrs_command`. The command is the import command above, run on each of the 13
files. Thus that crate is a user of the syntax crate alone. Open question 1 asks how RFD 14 reads
a cut into three parts.

`mcrs_minecraft_server` names the crate as a dev-dependency only, in 7 test files. RFD 14 does not
count a dev-dependency.

### Public names of each crate

Each crate keeps its modules private and re-exports its public names at the root. Each item has
one public path. `mcrs_command` re-exports nothing from the other two crates.

| Crate | Public names |
|-|-|
| `mcrs_command_graph` | `Graph`, `GraphBuilder`, `Node`, `NodeId`, `NodeKind`, `Requirement`, `ForkMode`, `ArgumentHandle`, `Contains`, `BuildError`, `Presence`, `UsageDepth` |
| `mcrs_command_syntax` | `Argument`, `BoolArgument`, `DoubleArgument`, `FloatArgument`, `IntegerArgument`, `LongArgument`, `NumberArgument`, `StringArgument`, `ErrorKind`, `LibraryError`, `SyntaxError`, `Number`, `Reader`, `SEPARATOR`, `StringValue`, `is_whitespace`, `Span`, `StringSpan`, `Suggestion`, `SuggestionBuilder`, `SuggestionList`, `SuggestionText`, `eq_ignore_case`, `recycle`, `starts_with_ignore_case` |
| `mcrs_command` | `ArgumentSet`, `ContextView`, `SuggestionParent`, `ParseResult`, `ParseScratch`, `Chain`, `End`, `Executor`, `Failure`, `Limits`, `Resume`, `SourceLists`, `Stage`, `execute`, `resume` |

New public items: `Graph::argument`, and the items of determinations 9 and 10. No item becomes
public because of the cut: the section "What
is known" shows that each `pub(crate)` item has readers on one side only.

Removed public items: `Graph::parse`, `Graph::check`, `Graph::suggest` and `Graph::value`.

Proposed descriptions in `Cargo.toml`, which `docs/crates.md` reads:

- `mcrs_command_graph`: "A command graph with typed argument handles, its builder and its usage
  text, generic over the arguments, the requirement and the handler".
- `mcrs_command_syntax`: "The string reader, the syntax errors, the suggestion list and the
  built-in arguments of a command line".
- `mcrs_command`: "Parses a command line against a command graph, gives suggestions and runs the
  stages of a parse, without allocation on the parse".

### Code changes

Each change is proposed in its detail. The receivers of change 1 and the method of change 2 are
the determination.

1. **Move the parse off `Graph`.** The receiver becomes the type whose state the operation uses,
   as in `Chain::copy_from`.
   - `Graph::parse(input, start, source, scratch)` becomes
     `ParseScratch::parse(&mut self, graph, input, start, source) -> ParseResult`.
   - `level` becomes a private function of `parse.rs`.
   - `Graph::check(parse)` becomes
     `ParseResult::command(&self, graph) -> Result<(ContextView, &H), SyntaxError<E>>`.
   - `Graph::suggest(parse, source, out)` becomes `ParseResult::suggest(&self, graph, source, out)`.
2. **Split the argument read.** `Graph::value` does two jobs: a typed lookup and a read of text.
   - The lookup stays in the graph crate, in `graph.rs`:
     `Graph::argument<T>(&self, handle: ArgumentHandle<T>) -> Option<&T> where A: Contains<T>`.
   - The caller reads the text: `Argument::parse` on `Reader::at(input, span.start)`.
3. **Split `argument.rs`.** `ArgumentSet` moves to `argument_set.rs` in the parse crate.
   `Argument`, `Number` and the built-in arguments stay in `argument.rs`, in the syntax crate.
4. **Delete `Node::is_literal`.** Its one caller in `parse.rs` uses
   `matches!(node.kind(), NodeKind::Literal(_))`.
5. **Tests.** `tests/it/reader.rs` (8 tests) moves to `mcrs_command_syntax`, with a new
   `tests/it/main.rs`. `parse.rs`, `suggest.rs`, `exec.rs`, `alloc_free.rs` and the fixture of
   `main.rs` stay in `mcrs_command`, with the dev-dependency `mcrs_test_alloc`. The graph crate
   gets no new test, because the parse tests cover the builder.

### Caller impact

| Caller | Kind | What changes |
|-|-|-|
| `mcrs_minecraft_command_engine` | normal | `parse_line.rs` (`parse`, `check`), `answer_suggestion.rs` (`parse`, `suggest`) and `context.rs` (`value`) change their calls. The manifest names the three crates. |
| `mcrs_minecraft_chat_client` | normal | `command_input.rs` changes 2 `parse` calls and 1 `check` call. The manifest names the three crates. |
| `mcrs_minecraft_command_argument_vanilla` | normal | The manifest names the three crates. `tests/it/tree.rs` changes 2 `parse` calls, 1 `check` call and 1 `suggest` call. |
| `mcrs_minecraft_command_argument` | normal | The manifest names the three crates, because of `time.rs`. |
| `mcrs_minecraft_command` | normal | The manifest names the graph crate and the syntax crate. |
| `mcrs_minecraft_vanilla_command` | normal | The manifest names the graph crate and the syntax crate. |
| `mcrs_minecraft_server` | dev | The tests name the three crates as dev-dependencies. No call changes. |
| `mcrs_command` | tests | `parse.rs`, `exec.rs`, `suggest.rs` and `alloc_free.rs` change their calls. |

Each change of a user is in its imports, its manifest and the calls of section "What is known".
No behaviour changes. The total of compiled code does not change.

## Migration

Each step is one pull request.

1. **This RFD.** It names the crates, their layer, the crate map and the order. A new crate needs
   a published RFD before its code.
2. **Refactor in place** (`refactor`). Apply changes 1 to 4 and change each call site. Delete the
   four `Graph` methods in the same pull request, with no alias. No file moves to another crate.
   - Change 3 adds `argument_set.rs`, so `src/` holds 21 entries until step 3. The baseline line
     `wide-directory` has the directory path as its key and no count, so the line stays valid.
   - Checks: `cargo nextest run` for `mcrs_command` and each changed user, with the test
     `alloc_free` green. The receivers change and the buffers stay the same. The debt check of
     `cargo run -p xtask -- commit` passes, or the pull request reports the finding that moved.
3. **Move the files into the crates** (`refactor`).
   - Create `mcrs_command_graph` and `mcrs_command_syntax`. Move each file with `git mv`.
   - Add two lines to `[workspace.dependencies]` of the root `Cargo.toml`. The glob
     `crates/rules/command/*` of `members` already covers the two directories.
   - Change the manifests and the imports of the six users and the dev-dependencies of
     `mcrs_minecraft_server`.
   - Apply change 5.
   - Remove the line `wide-directory crates/rules/command/mcrs_command/src/`.
   - Run `cargo run -p xtask -- crate-map` to write `docs/crates.md`. Do not edit that file by
     hand.
   - Change the crate overview pages of `docs-site/` (English and Russian), which name
     `mcrs_command`.
   - Checks: `cargo run -p xtask -- commit` passes, `cargo nextest run --workspace` passes, and
     `grep -c '^wide-directory' .deslop-please.allow` is 1 less than before.
4. **The cut of `mcrs_minecraft_command_coordinate`** (group D of RFD 14). It names
   `mcrs_command_syntax` in place of `mcrs_command`. It is in the same crate group as step 3, so
   step 3 goes first. Determination 11 gives the changes that the cut needs.

Step 2 reverses one part of commit `cf20f1f4f`, which made `check` a method of `Graph`.

## Redesign of the syntax crate

This section gives the reasons of determinations 12 to 20. The author read the
facts at commit `d327920ab`. No build and no test ran. `deslop-please` 0.2.0 ran once, on the
tree of that commit. Each count "on paper" comes from `grep` and from the rules of the lint.

### The rule of the lint

`src/lint/shallow.rs` reports a crate when three conditions hold together:

- the crate shows more than 7 functions;
- one list is longer than 7: the things that the crate shows, or the shown functions of one thing;
- the crate does not hide more functions than it shows.

The lint does not count a function of a trait `impl` block, an accessor or a forwarder. Thus
`Reader::cursor` and `Reader::input` are not in a count. A free function is on the list of each
type of the crate that it uses.

At `d327920ab` the lint reports `mcrs_command_syntax`: 41 of 58 functions shown, 17 hidden, 12
things, and 14 functions of `Reader`.

### What the code shows

- **The specifications use the reader as their vocabulary.** A step of `argument-block.md` reads
  "If next is `]`, or the reader is at the end". An implementer writes one reader call for each
  step. The reader is an instruction set, and an instruction set hides nothing.
- **The argument crates are the grammar modules.** They read the world through small traits
  (`BlockLookup`, `TimeLookup`, `VanillaLookup`), and the lint reports none of them. A semantic
  check sits between two reads: an unknown property fails before a later list that is not closed.
- **The crate has two groups of users.** The parse crate and `mcrs_minecraft_chat_client` use
  spans, errors and suggestions. `parse.rs` uses `Reader` only to hold a position: 5 calls. The
  chat client imports no reader item.
- **The part without the reader is also too wide.** Without `Reader` the crate shows 27
  functions of 11 things and hides at most 17. Thus a move of the reader alone clears nothing.

Calls of `Reader` in `src/` outside the syntax crate, from `grep -rcE '\b(reader|r)\.<name>\('`:

| Function | Calls | Largest users |
|-|-|-|
| `cursor` | 64 | `block_predicate.rs` 15, `options.rs` 10, `coordinate_reader.rs` 8 |
| `peek_is` | 37 | `block_predicate.rs` 15, `coordinate_reader.rs` 8 |
| `skip` | 29 | `block_predicate.rs` 12 |
| `skip_whitespace` | 28 | `block_predicate.rs` 14, `options.rs` 5, `option_map.rs` 5 |
| `input` | 24 | `block_predicate.rs` 7 |
| `at_end` | 23 | `block_predicate.rs` 9, `coordinate_reader.rs` 5 |
| `set_cursor` | 19 | `block_predicate.rs` 9 |
| `read_unquoted` | 9 | `keyword.rs` 3, `options.rs` 3 |
| `read_string` | 9 | `block_predicate.rs` 6 |
| `read_number` | 8 | `coordinate_reader.rs` 4 |
| `peek`, `expect` | 3 each | `read_selector.rs`, `option_map.rs` |
| `remaining` | 2 | `bounds.rs` |
| `read_while` | 2 | `identifier.rs`, `nbt_path_argument.rs` |

### The crates after the redesign

The two crates are in `crates/rules/command/`, in layer 4. Each is `#![no_std]` with `alloc`.
The directory then holds 9 crates.

| Crate | Files of `src/` | Depends on |
|-|-|-|
| `mcrs_command_syntax` | `lib`, `span`, `error`, `suggest` | none |
| `mcrs_command_reader` | `lib`, `reader`, `number`, `argument` | `mcrs_command_syntax` |

`StringSpan` stays in `mcrs_command_syntax`, because `LibraryError` holds it. `StringValue`
moves with `reader.rs`.

Which crate calls what:

| User | `mcrs_command_syntax` | `mcrs_command_reader` |
|-|-|-|
| `mcrs_command` | `Span`, `SyntaxError`, `LibraryError`, `SEPARATOR`, `Suggestion`, `SuggestionBuilder`, `starts_with_ignore_case` | no; dev-dependency for the library arguments in its tests |
| `mcrs_minecraft_command` | errors, spans, suggestions | `Reader` in `identifier.rs`, `StringValue` |
| `mcrs_minecraft_command_coordinate` | `LibraryError`, `SEPARATOR`, `Span`, `SuggestionBuilder`, `SuggestionText`, `SyntaxError` | `Argument`, `Reader`, `NumberArgument` |
| `mcrs_minecraft_command_argument` | errors, spans, suggestions | `Argument`, `Reader`, `StringArgument`, `NumberArgument`, `StringValue` |
| `mcrs_minecraft_command_argument_vanilla` | errors, spans, suggestions | `Argument`, `Reader`, the library arguments, `StringValue` |
| `mcrs_minecraft_command_engine` | `Suggestion`, `SuggestionList` | `Argument`, `Reader` in `context.rs` |
| `mcrs_minecraft_chat_client` | spans, suggestions | `is_whitespace` in `normalize.rs` |
| `mcrs_minecraft_vanilla_command` | no | the library arguments |

**An author outside the repository** has two ways to add an argument. The author implements
`ArgumentSet::check` on the input and a position, with a parser of the author's choice. Or the
author implements `Argument` with `Reader` and the library arguments, as the argument crates do.

### The meaning test of RFD 14

The command family then has four parts. RFD 14, determination 15, asks for a witness for each
pair. One side is enough.

| Pair | Witness | Builds | Does not build |
|-|-|-|-|
| syntax, reader | `mcrs_command` | syntax | reader |
| syntax, graph | `mcrs_minecraft_command_coordinate` | syntax | graph |
| syntax, parse | `mcrs_minecraft_command_coordinate`, `mcrs_minecraft_command` | syntax | parse |
| reader, graph | `mcrs_minecraft_command_coordinate` | reader | graph |
| reader, parse | `mcrs_minecraft_command_coordinate`, `mcrs_minecraft_command` | reader | parse |
| graph, parse | `mcrs_minecraft_command` | graph | parse |

The rows without the reader crate are true at `d327920ab`. The command
`cargo tree -i mcrs_command_graph -e normal --prefix none` does not print
`mcrs_minecraft_command_coordinate`. The same command with `-i mcrs_command` prints neither
`mcrs_minecraft_command_coordinate` nor `mcrs_minecraft_command`. The rows with the reader crate
are on paper. The check after the cut: `cargo tree -i mcrs_command_reader -e normal --prefix none`
prints `mcrs_minecraft_command_coordinate` and does not print the line of `mcrs_command`.

`mcrs_command` names `Reader` in `parse.rs` and `argument_set.rs` only
(`grep -rn Reader crates/rules/command/mcrs_command/src`). Determination 14 removes these uses.

### Public surface and counts

All counts in this table are on paper. The lint prints only the first 7 names of a list, also
with `--json`. So the author did not verify the list of each thing. The rows of the things
that stay give 29 functions at `d327920ab`, and the lint gives 27 (41 less 14). The author did
not check whether a call from the tests of another crate counts as shown.

| Crate | Thing | Shown functions |
|-|-|-|
| `mcrs_command_syntax` | `Span` | `new`, `is_empty`, `contains`, `text` |
| | `SyntaxError` | `library`, `argument`, `map_into` |
| | `SuggestionText` | `new`, `concat`, `chars`, `starts_with` |
| | `Suggestion` | `new`, `recycle` |
| | `SuggestionBuilder` | `new`, `remaining`, `at`, `suggest`, `suggest_matching` |
| | `SuggestionList` | `build`, `iter` |
| | `starts_with_ignore_case` | itself |
| `mcrs_command_reader` | `Reader` | `at`, `peek`, `accept`, `expect`, `read_while`, `skip_whitespace`, `set_cursor` |
| | `StringValue` | `new`, `as_unescaped`, `chars`, `is_empty`, `len` |
| | `StringArgument` | `read` |
| | `NumberArgument` | `read`, `limits` |
| | `BoolArgument` | `read`, `suggest` |
| | `is_whitespace` | itself |

| Crate | Shown | Hidden | Things | Longest list | Result |
|-|-|-|-|-|-|
| `mcrs_command_syntax` at `d327920ab` (lint) | 41 | 17 | 12 | `Reader` 14 | reported |
| `mcrs_command_syntax` after | 21 | about 4 | 7 | 5 | no finding |
| `mcrs_command_reader` after | 18 | about 8 | 6 | `Reader` 7 | no finding |

Neither crate hides more than it shows. Each passes because no list is longer than 7. Two
lists are full: the things of the syntax crate, and the functions of `Reader`. An eighth entry
on one of them is a reason to open this design again, not a reason for a baseline line.

About 120 calls change: 37 of `peek_is`, 29 of `skip`, 23 of `at_end`, 26 token reads, 2 of
`remaining` and 1 of `new`. The list reader of determination 18 goes first. It replaces three
loops of `block_predicate.rs` and `options.rs`, which hold about 60 of these calls. A call of
`at_end` becomes a test of `peek`. A pair of `peek_is` and `skip` becomes one call of `accept`.

### Parity plan of the list grammar

The files hold five readers of a list with brackets:

| Reader | File | Rule |
|-|-|-|
| property list of a block | `block/block_predicate.rs`, `block_list` and `block_entry` | ARG-BLK-004 |
| property list of a tag | `block/block_predicate.rs`, `tag_list` | ARG-BLK-006 |
| second read of a property list | `block/block_predicate.rs`, `entries` | ARG-BLK-009, ARG-BLK-010 |
| options of a selector | `entity/options.rs`, `read_options` | ARG-ENT-004 |
| score map and advancement map | `entity/option_map.rs`, `read_map` | ARG-ENT-006 |

`read_map` stays as it is. Its grammar differs: braces, an optional `,` and the errors of
CMD-RD-011. The four other readers have one grammar in the specifications. They differ only in
the position of two errors and in the checks of the caller.

| Behaviour | Block | Tag | Selector | Decided by |
|-|-|-|-|-|
| whitespace after `,` and then `]` | the read of a name starts; `property.unknown` with the empty name at the `]` | the read of a name starts; `property.novalue` with the empty name at the `]` | the steps give `options.unknown` with the empty key at the `]`; the code accepts the list | ARG-BLK-004 step 7, ARG-BLK-006 step 5, ARG-ENT-004 step 2 |
| no `=` after the name | `property.novalue` at the cursor, after the name and the whitespace | `property.novalue` at the name start | `options.valueless` at the key start | ARG-BLK-004 step 3.4, ARG-BLK-006 step 3.3, ARG-ENT-004 step 2.3 |
| end of input after a value | `property.unclosed` at the end | `property.unclosed` at the value start | `options.unterminated` at the end | ARG-BLK-004 step 4, ARG-BLK-006 step 4, ARG-ENT-004 step 3 |

**The shape of `pair_list.rs`.** The reader owns the brackets, the whitespace, the `=`, the `,`
and the order of the steps. It gives the caller each position that a rule names: the name start,
the cursor after the name and the whitespace, the value start, and the cursor after the value
and the whitespace. The caller reads the value, makes each error and sets each suggestion stage.
Thus the three positions of the table stay with the callers. `entries` drives the same reader
and stops at the first step that fails.

**Rows to add before the move.** Each row goes into the table test that exists in
`tests/it/block.rs` or `tests/it/entity.rs`. The column "At `d327920ab`" is the result that the
author read from the code; no test ran.

| Text | Expected result | Rule | At `d327920ab` |
|-|-|-|-|
| `oak_stairs[facing ]` | `property.novalue` at the `]` | ARG-BLK-004 | pass |
| `oak_stairs[facing=north ` | `property.unclosed` at the end | ARG-BLK-004 | pass |
| `oak_stairs[facing=north,` | `property.unclosed` at the end | ARG-BLK-004 | pass |
| `oak_stairs[ ]` | an empty list | ARG-BLK-004 | pass |
| `#logs[axis ]` | `property.novalue` at `axis` | ARG-BLK-006 | pass |
| `#logs[axis=y ]` | accepted | ARG-BLK-006 | pass |
| `@e[type]` | `options.valueless` at `type` | ARG-ENT-004 | pass |
| `@e[type ]` | `options.valueless` at `type` | ARG-ENT-004 | pass |
| `@e[type=cow ` | `options.unterminated` at the end | ARG-ENT-004 | pass |
| `@e[type=cow,` | `options.unterminated` at the end | ARG-ENT-004 | pass |
| `@e[type=cow ]` | accepted | ARG-ENT-004 | pass |
| `@e[ ]` | no option | ARG-ENT-004 | pass |
| `@e[type=cow, ]` | `options.unknown` with the empty key at the `]` | ARG-ENT-004, steps | **fail**: the code accepts the list |
| suggestions of `oak_stairs[facing=north, ` | the property names, and no `]` | ARG-BLK-014 | pass |
| suggestions of `#logs[axis=y, ` | the property names, and no `]` | ARG-BLK-014 | pass |
| suggestions of `@e[type=cow, ` | the option keys with `=` | ARG-ENT-011 | pass |

These rows are pinned today: `[facing=north, ]`, `[,]`, `[facing]`, `[facing=north`,
`[facing=north;]` for a block; `[axis=y, ]`, `[axis]`, `[axis=y`, `[axis=y `, `[axis=y,` and `[`
for a tag; `@e[type=cow,]`, `@e[type=cow`, `@e[type=cow x]` and `@e[,type=cow]` for a selector.

**Questions to the author of the specification.**

1. ARG-ENT-004 has no row for `@e[type=cow, ]`. Its steps repeat step 2 after a `,` and skip no
   whitespace before the test for `]`. Thus they give `argument.entity.options.unknown` with the
   empty key. `read_options` skips whitespace first and accepts the list. Run the experiment
   `kill @e[type=cow, ]` and add the row. If the game accepts the list, the steps of ARG-ENT-004
   change, and the list reader takes this one difference as a parameter.
2. ARG-ENT-011 names the states "after `[`" and "after a `,`". It does not say which state
   holds when whitespace follows the `,` or the `[`, and the read stops at an empty key.
3. CMD-TEXT-002 and SNBT-TOK-002 name one whitespace set. No question: the two copies of
   `is_whitespace` agree with them.

### Migration of the redesign

Each step is one commit on the branch of this RFD. Steps 1 to 3 change
`mcrs_minecraft_command_argument_vanilla` only.

1. `test(command)`: add the rows of the parity plan that pass.
2. `fix(command)`: make `read_options` follow ARG-ENT-004 after a `,`, with its row. This step
   waits for the answer to question 1.
3. `refactor(command)`: add `pair_list.rs`. `block_list`, `tag_list`, `read_options` and
   `entries` use it. The three loops go in the same commit.
4. `refactor(command)`: change `ArgumentSet::check` to determination 14. `parse.rs` reads the
   end of an argument from the returned position.
5. `refactor(command)`: move the token reads to the library arguments (determination 15).
6. `refactor(command)`: add `Reader::accept` and remove `new`, `peek_is`, `at_end`, `remaining`
   and `skip` (determination 16). Each call changes in this commit, with no alias.
7. `refactor(command)`: make `recycle` a function of `Suggestion` (determination 17).
8. `refactor(command)`: create `mcrs_command_reader`. Move `reader.rs`, `number.rs` and
   `argument.rs` with `git mv`, and `tests/it/reader.rs` with them. Change the manifests and
   the imports. Run `cargo run -p xtask -- crate-map`.

Checks after step 8:

- `deslop-please` reports no finding on the two crates, and section "Status" records its output.
- `cargo tree -i mcrs_command_reader -e normal --prefix none` does not print `mcrs_command`.
- `cargo nextest run` passes for each changed crate, with the allocation tests of
  `mcrs_command`, `mcrs_minecraft_command_argument_vanilla` and `chat_input::chat_keys`.

The finding on the syntax crate stays until step 8. No baseline line is added for it.

## Options not chosen

- **Two crates: `mcrs_command_graph` (12) and `mcrs_command` (10, syntax and parse).** Both
  crates end below 15. But `mcrs_minecraft_command` and `mcrs_minecraft_vanilla_command` then
  compile the parser and the executor, and they call neither. The crate `command_coordinate`
  also compiles them.
- **Free functions `parse`, `command` and `suggest`** beside `execute` and `resume`. The parse
  state belongs to `ParseScratch` and `ParseResult`, which already hold `command_context` and
  `suggestion_parent_at`. A method on them keeps the operation with its state.
- **An extension trait on `Graph`.** It keeps `Graph` as the front of the parser and adds one
  import at each call site.
- **The cut of the crate map, which put `usage` in a top part away from `Graph`.** The
  `impl Graph` block of `usage.rs` must be in the crate of `Graph`.
- **Keep `Graph::value` as a free function in the parse crate.** It has one production caller,
  `context.rs` of `mcrs_minecraft_command_engine`. The lookup and the read are two jobs, and the
  graph crate owns only the lookup.
- **The name `mcrs_command_argument`.** It is too near to `mcrs_minecraft_command_argument`, an
  existing crate. **The name `mcrs_command_reader`.** It names one file of six.

- **The syntax crate owns the grammar of each argument, and `Reader` is private.** This option
  is the one design that makes the crate hide more than it shows. It fails four tests.
  - The argument crates are the grammar modules today, and the lint reports none of them. The
    option moves their read code into one crate. That reverses the crate map of RFD 14,
    determination 4. `mcrs_minecraft_command_registry` then builds the grammar of the
    coordinates and of the selectors, and it uses neither.
  - A partial move clears nothing. A cursor function stays shown until its last caller moves.
    On paper, the syntax crate with the coordinate crate, the argument crate and
    `identifier.rs` shows about 60 functions and hides about 43.
  - The grammar of `@`, `~`, `^` and `#` is specific to the game, and a crate `mcrs_*` cannot
    hold it. In a crate `mcrs_minecraft_*`, the generic parse crate names a game crate.
  - An author outside the repository cannot write a grammar when `Reader` is private.
- **Token grammars in the syntax crate: one function for each mark and each token of the
  game.** Each such function is `accept` with a game name. On paper the crate then shows about
  as many functions as it hides, and the name rule fails as above.
- **A cursor crate in layer 1 that `mcrs_minecraft_snbt` and `mcrs_minecraft_nbt_path` share.**
  The witness exists only after a new reader in two crates of another group. The reader of
  `mcrs_minecraft_snbt` is generic over its builder and records errors, so it is not the same
  cursor. The rest of the syntax crate still shows more than 7 things.
- **No shared reader: each argument crate scans the text with `str` and positions.** Four
  crates then hold the same position arithmetic. That is a second copy four times.
- **The list grammar in the syntax crate, or in a crate of its own.** One crate uses the list
  grammar. A grammar that one crate uses lives in that crate.
- **A crate of suggestions beside a crate of errors.** No production crate builds one without
  the other, so the cut has no witness.
- **A crate for `is_whitespace`.** One function is not an abstraction.
- **One crate with the reader narrowed, as trials 3 and 4 of section "Status".** The crate still
  shows 12 things. The cut of determination 13 is what makes each list short.

## Open questions

1. Settled by determination 5: the meaning test compares a part against the parse crate.
2. Settled by determination 7: the lint runs after the steps, and the result goes into this RFD.
3. Settled by determination 6: `exec.rs` stays one file.
4. Settled by determination 12: the maintainer accepts two narrow crates in place of one deep
   crate.
5. Settled by determination 13: the new crate has the name `mcrs_command_reader`. The section
   "Options not chosen" rejects this name for the whole syntax crate. It now names the one
   abstraction of the crate.
6. Settled by determination 17: `select.rs` keeps its private one-line function. It serves
   buffers of `EntityView` lifetimes, and those buffers hold no `Suggestion`.
7. The three questions to the author of the specification, in section "Parity plan of the list
   grammar". Question 1 blocks step 2 of section "Migration of the redesign".

## What would reopen this

- A change needs an import between a graph file and a syntax file. Then the two parts are not
  separate, and the two-crate option returns.
- The cut of `command_coordinate` does not happen, and RFD 14 reads open question 1 with the
  sibling part. Then the syntax crate has no own user, and the design changes.
- The test `alloc_free` fails after change 1. Then the receivers of determination 2 need a new
  look.
- The lint reports a finding on a new crate that needs a public item to clear it.
- After step 8 of section "Migration of the redesign", the lint reports one of the two crates.
  Then a count on paper is wrong, and the design stops for the maintainer.
- A grammar needs an eighth function of `Reader`, or the syntax crate needs an eighth thing.
- The game accepts `@e[type=cow, ]`. Then the three lists do not share one grammar.
- A second crate needs the list grammar. Then `pair_list.rs` moves to the reader crate.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it before
the maintainer makes the determination. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 14: The crate rule and the sub-group directories of a layer, determinations 1 to 4 and 6.
  Not merged into this branch.
- `deslop-please` 0.2.0: the lints `wide-directory` and `shallow-module`.
- Commit `cf20f1f4f`: the commit that made `check` a method of `Graph`.

## Status

2026-12-06: step 2 and step 3 of section "Migration" ran on the branch `deslop-rfd-command`. The
state of the work is a stop for the maintainer.

**The lint after step 2.** `deslop-please` reports the same findings as before. The line
`wide-directory crates/rules/command/mcrs_command/src/` and the line
`shallow-module mcrs_command` stay valid.

**The lint after step 3.** The line `wide-directory` of the crate and the line
`shallow-module mcrs_command` are fixed, and the commit deletes both. The lint reports two new
findings, one on each new crate. No line for them is in the baseline:

- `shallow-module`: `mcrs_command_graph` shows 15 of its 25 functions. `GraphBuilder` shows 8 of
  them.
- `shallow-module`: `mcrs_command_syntax` shows 45 of its 63 functions. `Reader` shows 18 of them.

Each finding is a question to the maintainer. A public item does not clear them. RFD 36 settles
the finding of `mcrs_command_graph`: `GraphBuilder::freeze` takes the order of the root.

**The meaning test after step 3.** The command reads the normal dependencies of each user
transitively in `cargo metadata`, and looks for `mcrs_command`:

| User | Pulls in `mcrs_command` |
|-|-|
| `mcrs_minecraft_command` | no |
| `mcrs_minecraft_vanilla_command` | yes |

`mcrs_minecraft_vanilla_command` names the graph crate and the syntax crate only in its manifest.
But it depends on `mcrs_minecraft_command_engine`, `mcrs_minecraft_command_argument` and
`mcrs_minecraft_command_argument_vanilla`, and each of them names `mcrs_command`. So the user
builds the parser. `mcrs_minecraft_command` is the one user of the graph crate and of the syntax
crate that builds without the parse crate.

2026-12-06, later: the public surface of determinations 9 and 10 is on the branch.

**The lint after the public surface.** `deslop-please` reports no finding on the graph crate.
`GraphBuilder` shows 7 functions. The finding on the syntax crate stays: the crate shows 42 of
its 59 functions. The lint gives two causes, and each one alone keeps the finding.

- The crate shows 13 things, and the lint allows 7. The things are `Reader`, `StringValue`,
  `Span`, `SyntaxError`, `BoolArgument`, `SuggestionBuilder`, `SuggestionText`, `SuggestionList`,
  `Suggestion`, `eq_ignore_case`, `starts_with_ignore_case`, `recycle` and `is_whitespace`.
- `Reader` shows 14 functions, and the lint allows 7: `at`, `new`, `at_end`, `peek`, `peek_is`,
  `remaining`, `set_cursor`, `read` (through `skip`), `read_while`, `read_unquoted`,
  `skip_whitespace`, `expect`, `read_number` and `read_string`.

Seven types of the crate show a function, so the six other things cannot stay. The syntax crate
holds two groups that share only `Span`: the reader with its errors and arguments, and the
suggestions. This is a question to the maintainer. No line for the finding is in the baseline.

**The pair witness of the syntax crate against the graph crate.** No crate of the workspace
builds the syntax crate without the graph crate today. `mcrs_minecraft_command` is the lowest
user and names the two crates. Each other user depends on it. The command reads the normal
dependencies of each workspace member transitively in `cargo metadata`.

Five of the 13 files of `command_coordinate` import `mcrs_minecraft_command`:

| File | Item | Use |
|-|-|-|
| `coordinates.rs`, `rotation_value.rs`, `column_pos_argument.rs` | `Source` | reads the position, the rotation and the anchor position of the source to resolve a value |
| `vec3_argument.rs` | `Source` | names it as the source type of `Argument`, and does not read it |
| `coordinates_error.rs` | `ErrorText` | gives the translated text of `CoordinatesError` |

`Source` and `ErrorText` are items of `mcrs_minecraft_command`. No crate below owns them, and
they are not syntax items: `Source` holds the command level, and `ErrorText` returns a text
component. `mcrs_minecraft_command` names the graph crate in `packet.rs` and `permission.rs`
only. This is a question to the maintainer.

2026-12-06, third entry: step 4 of section "Migration" ran on the branch. The state of the work
is a stop for the maintainer, because the finding on the syntax crate stays.

**The pair witness of the syntax crate against the graph crate.** The witness is real.
`mcrs_minecraft_command_coordinate` holds the 13 files of the crate map and their two test
files. No file of the 13 imports one of the 7 other files of
`mcrs_minecraft_command_argument`, and no other file imports one of the 13. The proof is the
inverse dependency tree, with normal dependencies only:

| Command | `mcrs_minecraft_command_coordinate` in the output |
|-|-|
| `cargo tree -i mcrs_command_syntax -e normal --prefix none` | yes |
| `cargo tree -i mcrs_command_graph -e normal --prefix none` | no |
| `cargo tree -i mcrs_command -e normal --prefix none` | no |

The cut of the coordinate crate has its own witness. `mcrs_minecraft_command_registry` builds
`mcrs_minecraft_command_argument` and does not build the coordinate crate. The same command
with `-i mcrs_minecraft_command_coordinate` does not print `mcrs_minecraft_command_registry`.

The coordinate crate uses `std`. `mcrs_minecraft_core` enables the feature `std` of `glam`, and
the floor of a block position needs the float functions of `std`.

**The lint after step 4.** `deslop-please` reports no finding on the coordinate crate. The line
`wide-directory crates/rules/command/mcrs_minecraft_command_argument/src/` is fixed, and the
commit deletes it. That `src/` holds 8 entries.

**The trials on the surface of the syntax crate.** The lint reports a crate when three
conditions hold: it shows more than 7 functions, one of its lists is longer than 7, and it does
not hide more functions than it shows. A list is the things that the crate shows, or the shown
functions of one thing. Each number below comes from `deslop-please`, unless the row says "on
paper". The lint reads the source without the compiler, so a call of a removed function gives a
wrong count. The trees of trials 0 and 1 pass `cargo check --workspace --all-targets`. On the
trees of trials 2 and 3, `cargo check --workspace` reports one error and stops: the system
`chat_input::chat_keys` of `mcrs_minecraft_client_gui` allocates at 16 sites, and its
expectation states 15. The private copy of `recycle` in `mcrs_minecraft_chat_client` is the
cause. The check did not reach the crates that it had not started, and the tests of trials 2
and 3 were not built.

| Trial | Change | Things | `Reader` | Shown of all | Kept |
|-|-|-|-|-|-|
| 0 | the state after determination 10 | 13 | 14 | 42 of 59 | - |
| 1 | `eq_ignore_case` moves to its one user | 12 | 14 | 41 of 58 | yes |
| 2 | `recycle` and `is_whitespace` become private copies in their users; `Suggestion::new` becomes a struct literal | 9 | 14 | 38 of 56 | no |
| 3 | trial 2, and `Reader::new` becomes `Reader::at(input, 0)`, and `peek_is` and `at_end` become calls of `peek` | 9 | 11 | 35 of 53 | no |
| 4 | trial 3, and `read_string` becomes a function of `StringValue` | 9 | 10 | on paper | no |
| 5 | a cut of the syntax crate into a reader crate and a suggestion crate | - | - | on paper | no |

- **Trial 2 is not kept.** A private copy in each user breaks the rule against a second copy.
  `recycle` has users in three crates, and 7 of its 13 calls work on buffers that hold no
  suggestion (`select.rs` of `mcrs_minecraft_vanilla_command`). `mcrs_minecraft_snbt` holds a
  private function equal to `is_whitespace`. `docs/crates.md` names no crate that owns one of
  the two functions. `Suggestion` is `non_exhaustive`, and a struct literal removes that
  attribute from a public type. A new home of `recycle` must keep the count of allocation sites
  of `chat_input::chat_keys`.
- **Trial 3 is not kept.** It changes 77 call sites outside the tests, and the finding stays.
- **Trial 4 makes no circle.** `LibraryError` holds a `StringSpan`, and `StringSpan` names
  neither `StringValue` nor `SyntaxError`. The earlier circle came from a read on `StringSpan`.
- **Trial 5 has no witness.** `mcrs_command`, `mcrs_minecraft_command` and
  `mcrs_minecraft_command_coordinate` are the lowest users of the syntax crate. Each of them
  names the reader and a suggestion type. Each other user depends on one of the three. So no
  crate builds one side without the other side, and RFD 14, determination 14, does not allow the
  cut. The cut also leaves the list of `Reader` as it is.

**The finding that stays.** After the trials that change no meaning, two lists are too long, and
the crate hides 18 functions and shows 35.

- The crate shows 9 things: `Reader`, `StringValue`, `Span`, `SyntaxError`, `BoolArgument`,
  `SuggestionBuilder`, `SuggestionText`, `SuggestionList` and `starts_with_ignore_case`.
  - `BoolArgument::read` and `BoolArgument::suggest` each have one user. The user of the read
    can call `Argument::parse` and `SyntaxError::map_into`. That needs a new
    `From<Infallible>` for `EntityError`, as `ArgumentError` has one. The user of `suggest` can
    hold its one line, and then the words `true` and `false` are in two crates. With the two
    changes the crate shows 8 things. The author did not make them, because their one purpose
    is the count.
  - `starts_with_ignore_case` is the match rule of 4 calls of `suggest_matching`, and 2 other
    functions call it. `suggest_matching` takes a rule of the shape `fn(&str, &str) -> bool`.
    `text_matches` and `identifier_matches` of `mcrs_minecraft_command` have the same shape.
    A method of `SuggestionText` does not have that shape, so each of the 4 calls then needs a
    closure.
- `Reader` shows 10 functions: `at`, `peek`, `remaining`, `set_cursor`, `read` (through
  `skip`), `read_while`, `read_unquoted`, `skip_whitespace`, `expect` and `read_number`.
  - A number has no type of the crate that can own `read_number`. A function of the trait
    `Number` or of `NumberArgument` adds a thing.
  - `skip_whitespace` has 43 calls. Without it, each call names `is_whitespace`, which is then
    a thing.
  - Three more changes give 7 functions on paper: `at`, `peek`, `read`, `read_while`,
    `skip_whitespace`, `expect` and `read_number`. `read_unquoted` becomes a function of
    `StringValue` (13 calls). `remaining` goes, and its 2 calls in `bounds.rs` read the input
    from the cursor. `set_cursor` goes: 21 of its 26 calls return to a saved cursor, and a saved
    copy of the reader does that. The 5 other calls jump forward and build a new reader with
    `Reader::at`.
  - The sum of trials 3 and 4 and these changes is about 137 call sites outside the tests. Each
    call site gets longer, and no function of the crate does more work.

The reader is a set of small operations on a cursor. Each user of the crate is a parser that
calls them one character at a time. The crate has little to hide. The changes above move
functions between types and move text to the call sites. The list of things stays at 8 or 9.

**Options for the maintainer.** No option is on the branch. No line for the finding is in the
baseline.

1. **A suggestion buffer that the syntax crate owns.** One type holds the vector between two
   inputs and gives the builder and the sorted list. It hides `recycle`, `Suggestion::new`,
   `SuggestionBuilder::new` and `SuggestionList::build`. The entity selection keeps its own
   buffers. `recycle` and `Suggestion` are no longer things, and the new type is a thing, so the
   list gets one shorter. It does not change the list of `Reader`.
2. **A canonical crate for `is_whitespace`.** `mcrs_minecraft_snbt` and the chat input use the
   same rule. A crate of layer 1 owns it, and that crate needs an RFD.
3. **Token reads on the value types.** `StringValue` reads a quoted and an unquoted string, and
   one trait reads a `bool` and each number. `Reader` keeps the cursor operations. The trait
   is a new thing, so the list of things does not get shorter. The finding stays.
4. **Grammar in the syntax crate.** The block predicate and the entity options of
   `mcrs_minecraft_command_argument_vanilla` read the same lists of `name=value` pairs in
   brackets, with the same return of the cursor on an error. The syntax crate takes that
   grammar, and its users call fewer cursor operations. Then the crate can hide more than it
   shows. This option needs a specification of the grammar and its own RFD.
5. **One crate for the syntax and the parse.** It removes the witness of determination 8 and
   reverses determination 1. The author does not propose it.

Option 4 is the one option that changes what the crate hides. Options 1 and 2 shorten the list
of things, and they are correct with or without option 4.

2026-12-06, fourth entry: the redesign of the syntax crate is written as determinations 12 to
20. No code changed.

- `deslop-please mcrs_command_syntax --lang rust` at `d327920ab` reports the finding of the
  third entry: 41 of 58 functions shown, 12 things, 14 functions of `Reader`.
- Option 4 of the third entry is not taken. The list grammar has one user crate and stays
  there, with one reader in place of three loops (determination 18).
- Options 1 and 2 of the third entry are not taken. `Suggestion::recycle` replaces the
  suggestion buffer, and `is_whitespace` keeps its two copies.
- Option 3 of the third entry is taken in part: the library arguments read the tokens. It
  clears the finding only with the cut of determination 13.

2026-12-06, fifth entry: the maintainer determined points 12 to 20. The coordinator accepted two
crates and the name `mcrs_command_reader`. The specification answers questions 1 and 2 of
section "Parity plan of the list grammar": ARG-ENT-004 and ARG-ENT-011 give the rows for
whitespace after a `,` and after the `[`.

- `recycle` has one owner. Open question 6 asks where that owner is, because `select.rs` needs the
  function for buffers that hold no suggestion.
- The work follows the steps of section "Migration of the redesign", with the rows of the parity
  plan first and the `fix` commit before the `refactor` commits.

2026-12-06, sixth entry: steps 1 to 6 and 8 of section "Migration of the redesign" ran on the
branch `deslop-rfd-command`. Step 7 did not run. `recycle` is still a function of the syntax crate.

- `deslop-please mcrs_command_reader` reports no finding.
- `deslop-please mcrs_command_syntax` reports one finding: 19 of 25 functions shown, 8 things.
  The eighth thing is `recycle`. `Suggestion::recycle` removes it, but `select.rs` of
  `mcrs_minecraft_vanilla_command` then has no function for its buffers of `EntityView`.
- `deslop-please mcrs_minecraft_command_argument_vanilla` reports the tangle of `read_options`
  with 8 things in place of 7. `OptionPairs` is the new member: `read_options` builds it and its
  `value` calls `read_value`.
- `cargo tree -i mcrs_command_reader -e normal --prefix none` does not print `mcrs_command`.

2026-12-06, seventh entry: step 7 of section "Migration of the redesign" ran, and the selector
reader lost its two cycles.

- `Suggestion::recycle` replaces the function `recycle` of the syntax crate. `select.rs` of
  `mcrs_minecraft_vanilla_command` holds a private function for its buffers of `EntityView`, and
  that crate no longer depends on the syntax crate.
- `deslop-please mcrs_command_syntax` reports no finding.
- The reader of the selector options has two layers. `visit_options` reads a list and reports
  each list option. `read_options` calls it for the rule of the repeated type tag. No function of
  the lower layer calls `read_options`.
- The option reader fills `Criteria`, a record without behaviour. `EntityArgument` builds the
  `Selector` from that record. Thus no part of the reader names `Selector`, and the search of
  `Selector` can read the options again without a cycle.
- `deslop-please mcrs_minecraft_command_argument_vanilla` reports no finding. The baseline lost
  the `tangle` line of `read_options` and the `module-cycle` line of `options` and `type_option`.
- The run of `deslop-please --lang rust --target x86_64-unknown-linux-gnu` on the workspace
  reports no finding outside the baseline.
