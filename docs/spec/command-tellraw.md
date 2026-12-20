# The command `tellraw`

Version: see `assets/minecraft/version.json`.

This document states the command `tellraw`: the tree, the text argument, the resolve step of a
text and the packets. The resolve step is the step that `text-component.md`, sections 8 and 9,
leaves to a document for commands. It does not prescribe an architecture.

## 0. Conventions

- **Tree**, **literal**, **argument**, **source**, **error**: as `command-parser.md` defines them.
- **Text**: a text component of `text-component.md`.
- **Display name**: as `command-say.md`, CMD-SAY-006, states it.
- **Unresolved content**: as `text-component.md`, section 0.1, defines it. The content kinds
  are `score` (TXT-CNT-006), `selector` (TXT-CNT-007) and `nbt` (TXT-CNT-008, TXT-CNT-009).
- **Recipient**: the player that gets one resolved text.
- **Depth**: the depth of a text in the tree of a text. The root has the depth 0. A child in
  `extra` has the depth of its parent plus 1.
- Provenance labels: `registry.md`, section 0.3. ID prefix: `TELLRAW`. The experiments are in
  section 4. A step name in a provenance line names a step of the trace of its experiment.

## 1. Scope

The sources of this document are the server console, a player, and an entity through
`execute`. Other users of the resolve step, for example a sign, a book and a bossbar, are out
of scope. The team decoration of a display name is out of scope.

---

## 2. The command

### TELLRAW-001: Tree

```
tellraw                                          gamemasters; restricted
└── targets   minecraft:entity, players, many    (not executable)
    └── message   minecraft:component            executable
```

- **Behavior:** a player below the level `gamemasters` gets no `tellraw` subtree. A line
  `tellraw …` from such a player fails with `command.unknown.command`
  (`command-say.md`, CMD-SAY-002).

Provenance: `black_box_confirmed` (TELLRAW-E1: the trees of `join-chatgmprobe` and
`join-chatplainprobe`; `tellraw-plain-denied`). Kind: wire. Confidence: high.

### TELLRAW-002: Targets

- **Behavior:** the argument `targets` is a player argument, with the errors of
  `command-msg.md`, MSG-002. `tellraw @e "x"` fails with `argument.player.entities`, and
  `tellraw @a[name=nobody] "x"` fails with `argument.entity.notfound.player`.

Provenance: `black_box_confirmed` (TELLRAW-E1: `tellraw-gm-entities`, `tellraw-gm-no-target`,
`tellraw-console`). Kind: client agreement. Confidence: high.

### TELLRAW-003: The text argument

- **Behavior:** the argument `message` reads one SNBT tag (`snbt.md`, section 2). Then it reads
  a text from that tag, with the saved form of `text-component.md`, section 3.
  - A syntax error of the SNBT fails the parse with the error of `snbt.md`, section 4. Example:
    `tellraw @s {` fails with `argument.literal.incorrect` and the argument `"`.
  - A tag that is not a valid text fails the parse with `argument.component.invalid`. The one
    argument of the error is a text that states the cause. Examples: `tellraw @s {color:1}` and
    `tellraw @s 1b`.
  - A line that ends after the targets fails with `command.unknown.command`.
- **Postconditions:** a string, a compound and a list are valid texts. JSON with quoted keys is
  valid SNBT, so `{"text":"a","bold":true}` is valid.
- **Edge cases:** the text of the argument of `argument.component.invalid` is of the kind
  unspecified.

Provenance: `source_suggested_black_box_confirmed` (TELLRAW-E1: `tellraw-gm-string`,
`tellraw-gm-compound`, `tellraw-gm-json-compound`, `tellraw-gm-list`,
`tellraw-gm-invalid-field`, `tellraw-gm-not-text`, `tellraw-gm-bad-snbt`,
`tellraw-gm-no-message`). Kind: client agreement; unspecified for the text of the cause.
Confidence: high.

### TELLRAW-004: The run

- **Behavior:** for each target, in the order of the search:
  1. The command resolves the text (section 3), with the target as the recipient.
  2. The target gets one `system_chat` packet with the resolved text and the overlay flag
     false.
- **Postconditions:**
  - Each recipient gets its own resolved text. A `score` content with the name `*` thus shows
    the score of each recipient (TELLRAW-RES-002).
  - The command sends no feedback and no admin broadcast (`commands-packet.md`,
    CMDP-EXEC-004).
  - The result is the number of targets. The success flag is true.
  - An error of the resolve step (TELLRAW-RES-002) fails the command. The targets before the
    error keep their packets.

Provenance: `source_suggested_black_box_confirmed` (TELLRAW-E1: `tellraw-gm-selector-all`,
`tellraw-gm-score-star`, `tellraw-console`: `tellraw @a "counted"` with four players stores 4
and 1). The rule for an error after the first target is `design`.
Kind: semantic. Confidence: high.

---

## 3. The resolve step

### TELLRAW-RES-001: The walk

- **Inputs:** a text, the source of the command, the recipient.
- **Behavior:** the resolve step makes a new text. For a text at the depth `d`:
  1. When `d` is larger than 100, the result is a copy of the text and of all its children,
     with no change.
  2. Otherwise the content of the text is resolved:
     - a `score`, `selector` or `nbt` content: TELLRAW-RES-002 to TELLRAW-RES-004;
     - a `translatable` content: the key and the fallback stay. Each argument that is a text is
       resolved at the depth `d + 1`;
     - an `object` content with a `fallback`: the fallback is resolved at the depth `d + 1`,
       and the content keeps the resolved fallback;
     - another content stays as it is.
  3. Each child is resolved at the depth `d + 1`, and is added to the result in order.
  4. The style stays. When the style has a hover event `show_text`, its text is resolved at
     the depth `d + 1`. Other events stay.
- **Postconditions:** a `selector` content at the depth 100 is resolved. A `selector` content
  at the depth 101 reaches the client unresolved.
- **Edge cases:** `{type:"object",object:"atlas",sprite:"item/diamond",fallback:{selector:"@s"}}`
  reaches the client as the atlas object. Its fallback is resolved: the selector `@s` finds the
  source of the command (TELLRAW-RES-003), and the fallback becomes its name. `{player:"P",fallback:{score:{name:"@s",objective:"o"}}}` keeps the player object, and
  its fallback becomes the score. An object with no fallback stays as it is.

Provenance: `source_suggested_black_box_confirmed` (TELLRAW-E2: `depth-100`, `depth-101`,
`hover-show-text`; TELLRAW-E1: `tellraw-gm-translate-args`; TELLRAW-E3:
`object-fallback-selector`, `object-player-fallback-score`, `object-no-fallback`). Kind:
semantic. Confidence: high.

### TELLRAW-RES-002: `score`

- **Behavior:**
  1. The score holder comes from the field `name`:
     - When `name` is `*`, the holder is the recipient.
     - When `name` is a valid entity selector, the command finds the entities for the source
       (`argument-entity.md`, ARG-ENT-013). Two or more entities fail the command with
       `argument.entity.toomany`. One entity is the holder. With no entity, the holder is the
       name text itself.
     - Otherwise the holder is the name text.
  2. When the objective exists and the holder has a score in it, the result is the score in
     the first number format of this list that exists:
     1. the number format of the score of the holder;
     2. the number format of the objective;
     3. the plain number, as a text with no style.

     Otherwise the result is an empty text.
- **Postconditions:** when the objective or the score does not exist, the result is an empty
  text, and the command does not fail. Only the selector of step 1 can fail the command.

Provenance: `source_suggested_black_box_confirmed` (TELLRAW-E1: `tellraw-gm-score-star`,
`tellraw-gm-score-self`, `tellraw-gm-score-many`, `tellraw-gm-score-no-entity`,
`tellraw-gm-score-missing-objective`, `tellraw-gm-score-missing-score`; TELLRAW-E2:
`score-number-format`, `score-own-format`, `score-objective-format`, `score-no-format`). In
`score-own-format`, the holder has the format `fixed "F"` and the objective has a red `styled`
format. The reply is `F`. Without the format of the holder, the reply is a red `5`. Without both
formats, the reply is a plain `5`. Kind: semantic. Confidence: high.

### TELLRAW-RES-003: `selector`

- **Behavior:** the command finds the entities of the selector for the source
  (`argument-entity.md`, ARG-ENT-013). The result is the list of their display names in the
  order of the search:
  - no entity: an empty text;
  - one entity: its display name;
  - two or more: an empty text whose children are the display names, with the separator
    between two of them.
- **Postconditions:** the separator is the `separator` of the content, resolved at the depth
  `d + 1`. With no `separator`, it is the text `, ` in the colour `gray`.
- **Edge cases:** from the server console, `@s` finds no entity, so the result is an empty
  text.

Provenance: `source_suggested_black_box_confirmed` (TELLRAW-E1: `tellraw-gm-selector-all`,
`tellraw-gm-selector-many`, `tellraw-gm-selector-none`, `tellraw-console`; TELLRAW-E2:
`selector-default-separator`). Kind: semantic. Confidence: high.

### TELLRAW-RES-004: `nbt`

- **Behavior:**
  1. The resolve step for one recipient counts the `nbt` contents that it resolves. The count
     starts at 0 for each recipient. When the count is more than 65536, the result is an empty
     text, and the count does not change. Otherwise the count increases by 1. Thus 65537 `nbt`
     contents resolve for each recipient.
  2. The source of the content gives the tags:
     - `entity`: the entities that the selector finds for the source. Each tag is the entity
       data of `command-data.md`, CMD-DATA-002, so it has no key `id`, and the data of a
       player has `SelectedItem`.
     - `block`: the position is relative to the source. When the position is loaded in the source
       dimension and has a block entity, the tag is the block entity data of `command-data.md`,
       CMD-DATA-003. It has the keys `id`, `x`, `y`, `z` and `components`. An unloaded position,
       or a position with no block entity, gives no tag and no error.
     - `storage`: the command storage with that identifier, when it exists.
  3. The NBT path (`loot-functions.md`, section 6) selects elements in each tag, in order. A
     path that fails for a tag selects nothing in that tag.
  4. Without `interpret`, the **element text** of each element is its text form: a root `""`
     with the parts of the element as its children (`snbt.md`, SNBT-PRINT-004 to
     SNBT-PRINT-006). With `plain` true, the text form has the same tree with no style
     (SNBT-PRINT-005).
  5. With `interpret` true, each element is read as a text with the saved form of
     `text-component.md`, section 3. Let `d` be the depth of the `nbt` content. The element
     text is that text, resolved at the depth `d + 1`. An element that is not a valid text gives
     no element text.
  6. With no element text, the result is an empty text. Otherwise the first element text is the
     result. Each later element text adds two children after the children of the first, in
     order: the separator and then that element text. A later element text keeps its own
     children inside it.
- **Postconditions:** the separator is the `separator` of the content, resolved at the depth
  `d + 1`. With no `separator`, it is the text `, ` with no style.

Provenance: `source_suggested_black_box_confirmed` (TELLRAW-E1: `tellraw-gm-nbt-compound`,
`tellraw-gm-nbt-list`, `tellraw-gm-nbt-list-separator`, `tellraw-gm-nbt-interpret`,
`tellraw-gm-nbt-interpret-fail`, `tellraw-gm-nbt-missing`, `tellraw-gm-nbt-entity`;
TELLRAW-E2: `nbt-plain`, `nbt-interpret-list`, `nbt-entity-many`). The limit of step 1 is
`design`: it keeps the value of the reference, and no command line can reach it. The tree of
step 6 is in the step `tellraw-gm-nbt-list`. The reply is the first part, an empty text with the
child `1`. Its next children are `, `, the second part, `, ` and the third part. Kind: semantic.
Confidence: high.

---

## 4. Experiments

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| TELLRAW-E1 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/chat_commands.json`. The steps `tellraw-*` send the lines of the rules from a player at the level `gamemasters`, from a player who is not an operator, and from the console. The step `prepare` sets the scores and the storage. | The trace `tools/mcrs_minecraft_probe/traces/chat_commands.json` holds the trees, the errors, the texts that each player gets and the stored results. | TELLRAW-001 to TELLRAW-004, TELLRAW-RES-001 to TELLRAW-RES-004 |
| TELLRAW-E2 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/tellraw_limits.json`. It sends a selector inside 100 and 101 levels of `extra`, a `show_text` hover with a selector, `nbt` contents with `plain`, with `interpret` on a list, and on two entities, a selector of two markers, and a score with the number format of the holder, of the objective and with no format. | The trace `tools/mcrs_minecraft_probe/traces/tellraw_limits.json` holds the texts. | TELLRAW-RES-001 to TELLRAW-RES-004 |
| TELLRAW-E3 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/text_contents.json`. The steps `object-*` send `object` contents with a `selector` fallback, with a `score` fallback and with no fallback. | The trace `tools/mcrs_minecraft_probe/traces/text_contents.json` holds the texts that the player gets. | TELLRAW-RES-001 |

---

## Intentional deviations

None.

## Unresolved

None.
