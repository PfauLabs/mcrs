# RFD 15: Split the command crate into graph, syntax and parse

- Authors: andreypfau
- State: discussion
- Labels: crate, command

This RFD splits `mcrs_command` into three crates in layer 4 (`rules`): `mcrs_command_graph`,
`mcrs_command_syntax` and `mcrs_command`. Before the split, the parse operations move off the
type `Graph`. Read this RFD before you change the command graph, the string reader, the parser or
a caller of `Graph`.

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
   is the crate `command_coordinate`. That crate must not name `mcrs_minecraft_command`, because
   `mcrs_minecraft_command` names the graph crate. Section "Status" gives the state of this
   witness.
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

The maintainer approved this direction. The state is `discussion` because the review pass of RFD
1 has not run and the maintainer has not published the RFD.

## Proposal

### Crate map

The three crates are in `crates/rules/command/`, in layer 4. That directory goes from 5 to 7
crates, and to 8 with `command_coordinate`. Each crate is `#![no_std]` with `alloc`. No crate has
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
4. **The cut of `command_coordinate`** (group D of RFD 14). It names `mcrs_command_syntax` in
   place of `mcrs_command`. It is in the same crate group as step 3, so step 3 goes first.

Step 2 reverses one part of commit `cf20f1f4f`, which made `check` a method of `Graph`.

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

## Open questions

1. Settled by determination 5: the meaning test compares a part against the parse crate.
2. Settled by determination 7: the lint runs after the steps, and the result goes into this RFD.
3. Settled by determination 6: `exec.rs` stays one file.

## What would reopen this

- A change needs an import between a graph file and a syntax file. Then the two parts are not
  separate, and the two-crate option returns.
- The cut of `command_coordinate` does not happen, and RFD 14 reads open question 1 with the
  sibling part. Then the syntax crate has no own user, and the design changes.
- The test `alloc_free` fails after change 1. Then the receivers of determination 2 need a new
  look.
- The lint reports a finding on a new crate that needs a public item to clear it.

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

Each finding is a question to the maintainer. A public item does not clear them.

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
