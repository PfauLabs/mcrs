# RFD 72: A crate that reads MiniMessage into a `Text`

- Authors: dsudomoin
- State: discussion
- Labels: crate, text

This RFD adds the crate `mcrs_minecraft_text_minimessage` to the wire layer. It reads a string in
the format [MiniMessage](https://docs.papermc.io/adventure/minimessage/format/) into a `Text`. Read
it before you change the reader, its limits or its fixture.

The issue is #1500. The maintainer decided the points of section "Determination" there, on
2026-12-23 and 2026-12-24. Section "Proposed details" and the formula in section "The depth rule"
are choices of the author. The maintainer rules on them in the review of this pull request.

## Terms

- **Markup**: the MiniMessage string, for example `<red>Hello</red>`.
- **Arg**: a name and a value that the caller gives. The value replaces the tag with that name.
- **Level**: the depth of a `Text`. The root is level 1. A `Text` that another `Text` holds is one
  level deeper, in each place that can hold one: a child in `extra`, a hover text, an argument of
  `lang`, a separator, a fallback or the name of an entity in a hover.
- **Styled runs**: the pieces of a text in order, each with its content and its final style. The
  content is a plain string, a key, a sprite, or a translation with its arguments. A hover text and
  an argument are lists of runs themselves.
- **Adventure**: the Java library that defines MiniMessage. It has the MIT license.

## Problem

An operator writes texts in a config file: a title, a menu, the name of an NPC. mcrs reads such a
text only as JSON. Server operators write MiniMessage. So each project on mcrs needs its own
parser, and #1500 lists seven Rust projects that each have one. Each of them builds its own text
type, so none of them gives a `mcrs_minecraft_text::Text`.

## What is known

The first six rows were run for this RFD, on `mcrs_minecraft_text` at commit `f8fb518ba` and on the
published jars of Adventure. The pull request of this RFD has the programs, without the one that
prints the runs: that one comes with the code. The last row is from #1500.

| Fact | How it is known |
|---|---|
| Our JSON codec reads a `Text` of 64 levels and refuses 65, when the deepest text is a plain string. The result is the same for `extra`, for a hover and for an argument of `lang`. | nest a `Text`, write it with `to_string`, read it with `parse` |
| On a stack of 2 MB, a `Text` of 300 levels encodes, and a `Text` of 8000 levels overflows the stack and aborts the process. | the same program, debug build |
| 100 coloured letters inside a hover of 2000 bytes are 207,921 bytes of JSON with the hover on each letter, and 5,169 bytes with the hover once on a parent. | the same program |
| Adventure 4.26.1 and 5.2.0 give the same styled runs for 313 fixed templates and 60,000 random ones. | a Java program that prints the runs, run with each version |
| The two versions differ for a click value that is not valid. 5.2.0 leaves `<click:change_page:0>` and `<click:open_url:'foo bar'>` in the text. 4.26.1 reads them. | the same method, with these two strings |
| 217 crates under `crates/` have `mcrs_minecraft_text` in their normal dependency tree. | the first command of RFD 51, section "The checks" |
| The lobby of the author opens at most 13 tags in one line of its config. | #1500 |

The author has a private crate that reads MiniMessage. Its tag scanner and its colour arithmetic
follow the source of Adventure. No code of that crate comes into mcrs, and this RFD does not
describe its structure.

## Determination

The maintainer decided these points in #1500.

1. **mcrs has a crate for this, in `wire`, beside `mcrs_minecraft_text_flatten`.** The reason in
   the terms of RFD 51 is "a user takes a capability without the rest". The witness is
   `mcrs_minecraft_protocol_translation_769`: it builds with the text and does not read markup.
2. **The lobby of the author is the user.** It is a server on mcrs, and its code is private. RFD 51
   asks for a link to the code of a project outside the repository. The maintainer ruled that this
   project counts without one. The lobby calls `read_trusted` for the texts of its config. It does
   not call `read_untrusted`, because it reads no markup from players. That function is for other
   users of the library.
3. **There are two functions, one for a trusted author and one for a player.** Section "The API"
   has them, with the rules for args and the constant `Style::EMPTY`.
4. **The result has at most 32 levels.** Section "The depth rule" has the details.
5. **A hover is in the result once**, on a parent node, and not on each piece.
6. **The reader returns no error.** A tag that it does not read stays in the text as written.
7. **Time and size are linear in the length of the markup**, also for hostile input. Tests check
   both.
8. **`sprite` is in the first version.**
9. **The fixture comes from a current release of Adventure 5.** It is 5.2.0, the newest release on
   2026-12-24.
10. **The code is our own.** Adventure is a reference for behaviour and ideas. The colour
    arithmetic is written from the formula, and the fixture checks the rounding. This pull request
    adds Adventure to `docs/clean-room.md` for this crate. There is no specification: the fixture
    and section "Differences from Adventure" take its place.

## The API

```rust
pub fn read_trusted<'a, I: TextTypes>(
    markup: &str,
    args: impl IntoIterator<Item = Arg<'a, I>>,
) -> Text<I>;

pub fn read_untrusted<I: TextTypes>(markup: &str, allow: &[Allow]) -> Text<I>;

pub enum Allow { Color, Decoration, Gradient, Rainbow, Sprite }

pub fn arg<'a, I: TextTypes>(
    name: impl Into<Cow<'a, str>>,
    value: impl Into<ArgValue<'a, I>>,
) -> Arg<'a, I>;

pub enum ArgValue<'a, I: TextTypes = ItemHover> {
    Plain(Cow<'a, str>),
    Text(Cow<'a, Text<I>>),
    Style(Cow<'a, Style<I>>),
}
```

`ArgValue` has `From` for `&str`, `&String`, `String`, the integers, `Text<I>`, `&Text<I>`,
`Style<I>` and `&Style<I>`. `Arg` is opaque, and `arg` makes it.

```rust
const ACCENT: Style<ItemHover> = Style {
    color: Some(Color::rgb(0xfb, 0x8b, 0x00)),
    ..Style::EMPTY
};

let title: Text = read_trusted(&config.title, []);
let header: Text = read_trusted(
    &config.header,
    [arg("player", &player.name), arg("online", online), arg("accent", &ACCENT)],
);
let body: Text = read_untrusted(typed, &[Allow::Color, Allow::Decoration]);
```

### Args

- **A value is never read as markup.** A player with the name `<red>` stays `<red>`.
- **`Plain` and `Text` are inserted.** They take no children, so `</player>` stays in the text.
- **`Style` applies to the content of the tag.** So a project can define `<accent>`.
- **A name matches the whole tag.** `arg("key", ..)` replaces `<key>` and leaves `<key:key.jump>`
  alone. `arg("online:lobby", ..)` replaces `<online:lobby>`.
- **An arg wins over a standard tag.** When two args have one name, the first one wins.
- **An arg is not replaced inside the argument of another tag.** In
  `<click:run_command:'/msg <player>'>` the command keeps `<player>`. The text of
  `hover:show_text` is markup, so args work there.

The lobby has a tag `<online:KIND:VERSION>` that takes any value today. Its config uses two of
them. The lobby gives these two by name, and it gives them also when no server is up. Without the
arg, a player sees the raw tag.

### The tags of the first version

`read_untrusted` reads only `reset` and the tags of the values in `allow`. No value of `Allow`
grants the last row, so a player never gets a click or a hover.

| Tags | Granted by |
|---|---|
| a colour name, `#rrggbb`, `color` | `Allow::Color` |
| `bold`, `italic`, `underlined`, `strikethrough`, `obfuscated`, and each of them with `!` | `Allow::Decoration` |
| `gradient` | `Allow::Gradient` |
| `rainbow` | `Allow::Rainbow` |
| `sprite` | `Allow::Sprite` |
| `reset` | always |
| `click`, `hover:show_text`, `insert`, `font`, `key`, `lang`, `newline` | `read_trusted` only |

The short names of Adventure, such as `b` and `c`, work too.

`read_untrusted` limits tags and nothing else. A `§` colour code stays in the text, and the client
draws it as formatting (`docs/spec/client-font.md`, FONT-WID-001). A caller that must keep colours
out removes `§` first. A chat line cannot hold it: the server refuses such a line.

### `Style::EMPTY`

`mcrs_minecraft_text` gets one constant, `Style::EMPTY`, a style with no field set. `Default` for
`Style` returns it. A project needs it to declare a style as a `const`, because
`Style::default()` is not a `const fn`. The example above compiles against the type of today.

## The depth rule

The limit is on the levels of the result, not on the number of open tags. People do not close
colour tags, and a gradient by hand opens one tag for each letter. A limit on open tags would show
raw tags in such a line.

The limit is 32 because our JSON codec reads 64 levels. A text at the limit of the codec fails when
someone puts it inside another text. The limit of 32 leaves room for that.

A tag or an inserted text that would pass the limit stays in the text as written. The text around it
is read as before.

The maintainer set the limit and named three places that count as a level: `extra`, a hover and an
argument of `lang`. The author adds the other places of section "Terms", and proposes this formula,
so that two readers of this RFD refuse the same tag. `p` is the level of the pieces at the place of
the tag. It is 2 at the start of a markup.

| Tag | Inside it | Read when |
|---|---|---|
| a colour, a decoration, `gradient`, `rainbow`, `newline` | `p` does not change | always |
| `reset` | `p` is again the level at the start of the markup | always |
| `key`, `lang` without arguments | `p` does not change; the tag is open until its closing tag | always |
| `sprite`, a `Plain` arg | no content | always |
| `click`, `insert`, `font` | pieces at `p + 1` | `p + 1 <= 32` |
| `hover:show_text` | pieces at `p + 1`, the hover text is a markup that starts at `p + 2` | `p + 2 <= 32` |
| `lang` with arguments | as `lang` without them; each argument is a markup that starts at `p + 2` | `p + 2 <= 32` |
| a `Text` arg of `d` levels | no content | `p + d - 1 <= 32` |
| a `Text` arg of `d` levels in a `gradient` or a `rainbow` | the letters are one level deeper | `p + d <= 32` |
| a `Style` arg with a colour, a shadow or decorations only | `p` does not change | always |
| a `Style` arg with a click, an insertion, a font or a hover; the text or the entity name in the hover has `d` levels, or 0 without one | pieces at `p + 1` | `p + 1 <= 32` and `p + d <= 32` |

- The formula keeps a level for the pieces also when there is only one. So a result can have fewer
  levels than the formula counts, and never more. 30 open `click` tags pass, and 29 open hovers.
- The limit of a nested markup stops at the innermost tag. The outer hover is read, and the tag that
  passes the limit stays in the hover text.
- The reader stops the count of the levels of an arg at the limit, and it copies no arg that it
  refuses. So the reader does not recurse deeper than the limit. The drop of a very deep `Text` is
  up to the caller who made it.

## Proposed details

These are the choices of the author. Each one waits for the ruling of the maintainer.

1. **`click`, `insert`, `font` and those fields of a `Style` arg follow the rule for a hover.**
   Their values can be long too, so each value is in the result once, on a parent node. Thus each
   open tag of this kind takes a level. The cost is that a line with 30 links that nobody closes
   shows the next tag raw. The colour and the decorations of a `Style` arg go on each piece, so
   `<accent>` with a colour takes no level.
2. **A tag that stays in the text opens nothing.** Its closing tag closes the nearest open tag with
   that name, or it stays in the text too. Adventure does this for each tag that it does not read.
   The rule is the same for each reason: the limit, a wrong value, an unknown tag or `allow`. The
   cost is in tags that Adventure reads and we do not. In `<hover:show_text:a>x<hover:show_item:b>y`
   the first `</hover>` closes the outer hover. The other way is a mark for each such tag, and it
   adds state for a case that a correct config does not have.
3. **The name of an arg ignores the case of ASCII letters before the first `:`.** `<Player>` finds
   `player`, as in Adventure. The rest of the tag must be equal to the name. A `Style` arg with
   the name `mark:big` closes with `</mark>` and with `</mark:big>`, as `<color:red>` does.
4. **A click value that our codec refuses stays in the text.** Adventure 5.2.0 does this for a page
   below 1 and for an address that is not valid. We do it for each value that the codec refuses. Two
   cases differ: a command with a line break, and an empty `open_url`. Without the rule, one mistake
   in a config makes a packet that the reader on the other side refuses.
5. **The arguments of `lang` are markup**, as in Adventure. So args work there.
6. **The templates of the fixture are written for the fixture.** None comes from the config of the
   lobby, because that config is private.
7. **Only the program that writes the fixture names the classes of Adventure.** It has to call them.
   `docs/clean-room.md` gets this line in the paragraph about Adventure.

## Differences from Adventure

The middle column was observed on 5.2.0.

| Case | Adventure 5.2.0 | This crate |
|---|---|---|
| A `§` and a formatting character, such as `§c` | throws | stays in the text |
| Two values with one name | the last one wins | the first one wins |
| The name of a value | the name of the tag, without arguments | can hold arguments, such as `online:lobby` |
| A `click` value that only our codec refuses: a command with a line break, an empty `open_url` | reads it | the tag stays in the text (proposed detail 4) |
| The closing tag of a tag that Adventure reads and we do not | closes that tag | closes the nearest open tag with that name (proposed detail 2) |
| More than 32 levels | reads 100 open hovers, one inside the other | the tag stays in the text |
| The shape of the tree | a node for each hover that is open | not equal, only the styled runs are |
| `hover:show_item`, `hover:show_entity`, `click:custom`, `click:open_file`, `selector`, `score`, `nbt`, `lang_or`, `transition`, `pride`, `shadow`, `head` | reads them | stay in the text until a user needs one |

Two behaviours are equal and can surprise. The fixture has both.

- An `open_url` that does not start with `http://` or `https://` gets `https://` in front. So
  `example.org` becomes `https://example.org`, and `mailto:a@b.c` becomes `https://mailto:a@b.c`.
- `gradient` and `rainbow` colour the letters of an inserted `Text` too, where it has no colour of
  its own.

## The fixture and the tests

The fixture is a JSON file of templates and the styled runs that Adventure 5.2.0 gives for them. A
small Java program under `tools/` writes it. The program pins the version and calls the public API
of Adventure. A test reads each template and compares the runs. An update of Adventure is a change
of the version, of the file and of the version in this RFD.

These cases are not in the fixture, because Adventure has no answer or a different one. Each one
has a test:

- the rows of "Differences from Adventure";
- each row of the formula in "The depth rule", at the last level that passes and one deeper;
- a result reads back from its own JSON;
- `read_untrusted` with an empty `allow` keeps each tag except `reset`;
- the time to read grows linearly for unclosed tags, unclosed quotes and nested gradients, and for
  many open tags before many closing tags that match none of them;
- the size of the result grows linearly for a gradient inside a long hover, and for a hover that
  goes on after an inner hover closes. An inserted value counts each time that the markup names it.

## Order of work

1. This pull request: the RFD and `docs/clean-room.md`. No code.
2. One pull request with the code: `Style::EMPTY`, the crate, the fixture, the Java program, an
   example that prints a text, `docs/crates.md` and the pages of the site. It moves this RFD to
   committed.

The agent that writes the code starts with a new context. It gets this RFD and the fixture, and not
the private crate of the author.

The only dependency of the crate is `mcrs_minecraft_text`. That crate uses `std`, so the new crate
does too.

A stored template and a `Text` written back to MiniMessage can come later, in the same crate.

## Options that we did not take

- **A module of `mcrs_minecraft_text`.** Each user of the text then builds a parser that most of
  them do not need.
- **A crate in the repository of the author.** It breaks when the text model changes, and a
  developer has to find it.
- **One of the parsers that exist.** Each one builds its own text type.
- **One function with a closure for the values.** This was the first proposal in #1500. One function
  that reads each tag lets a player write `<click:run_command:...>`. A closure is also longer than
  `arg("player", &player.name)` for a plain value.
- **A tag with arguments that nobody knows in advance, such as `<date:FORMAT>`.** The API does not
  support it. The one planned user does not need it.
- **An error for a broken tag.** A config with one mistake then shows no text at all. Adventure also
  keeps such a tag by default.
- **A limit of 64 levels, or a limit on open tags.** Section "The depth rule" has the reasons.
- **A port of the Adventure code with its MIT notice.** The maintainer wants our own code.

## Objections

A second agent read the first text with the instruction to find what is wrong with it. It found that
the rule for the closing tag of a refused tag did not agree with Adventure, and that two readers
could count the levels differently. Detail 2 and the formula are the answers. These are its
strongest objections to the proposal itself.

- **An operator does not learn of a mistake.** A tag with a typo reaches the players as raw text,
  and `read_trusted` tells nobody. It stands. Adventure does the same by default, and the raw tag is
  visible in the game. A function that also gives the tags that stayed can come later, without a
  change of these two.
- **`read_untrusted` has no user today.** RFD 51 asks for a user of a crate, and the lobby uses only
  the other function. It stands. The maintainer keeps it for other users of the library.
- **The fixture does not cover the rules that are our own.** It compares styled runs. Nothing
  outside mcrs confirms the levels and the refusals. It stands. The formula is exact for this
  reason, and each row of it has a test.
- **Nothing checks that the code is our own.** The author has a crate that follows the source of
  Adventure. It stands as a duty of the author. Section "Order of work" says how the code is
  written.

## What would reopen this

- A release of Adventure that gives different runs for a template of the fixture.
- A user with a real text that reaches 32 levels.
- A user that needs a tag with free arguments.
- A change of the depth that the JSON codec reads.
