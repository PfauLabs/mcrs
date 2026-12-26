# Loot arguments: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |
| Argument types | `minecraft:loot_table`, `minecraft:loot_predicate`, `minecraft:loot_modifier` (`commands-packet.md`, CMDP-ARG-001) |

This document states three argument types. Each reads a loot table, a loot predicate or a loot
modifier. Each takes the name of an entry of a registry, or a definition that the player writes
in the command line. It states the text that each accepts, the errors and their positions, the
check against the loot context, and the suggestions.

## 0. Conventions

### 0.1 Terms

- **Reader**, **cursor**, **source**, **error**, **suggestion**, **remaining input**: as
  `command-parser.md` defines them.
- **Identifier**: as `registry.md`, REG-ID-001, defines it.
- **SNBT value**: the one tag that the SNBT read gives (`snbt.md`, SNBT-GR-001).
- **Named entry**: an entry of the registry of the argument, which an identifier names.
- **Inline definition**: a definition that the player writes as an SNBT value. It has no
  identifier.
- **Key set**: an entry of the registry `minecraft:context_key_set` (`loot.md`, LOOT-CTX-011).
  Each node of these types carries one key set on the wire.
- **Validation problem**: a fault that `loot.md`, LOOT-CTX-013 and LOOT-CTX-014, call a fatal
  problem of the load (REG-ERR-001).
- **Data registry**: as `argument-resource.md`, section 0.1, defines it.

The registry and the key set of each argument:

| Argument | Registry | Value |
|----------|----------|-------|
| `minecraft:loot_table` | `minecraft:loot_table` | a loot table |
| `minecraft:loot_predicate` | `minecraft:predicate` | one loot condition |
| `minecraft:loot_modifier` | `minecraft:item_modifier` | one item modifier, or a list of them |

The registry names are the identifiers that the error `argument.resource_or_id.no_such_element`
carries. `loot-conditions.md`, `loot-functions.md`, `predicates.md` and `loot.md` state the
parts of each value.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds are those of `README.md`, section
"Semantics, not accidents".

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `ARG-LOOT` | the three loot arguments |

---

## 1. Reading

### ARG-LOOT-001: The two forms

- **Behavior:** the read skips whitespace at the cursor. Then it tries two forms, in this order.
  The first form that reads is the result.
  1. A named entry: read the longest run of identifier characters (`argument-resource.md`,
     ARG-RES-001). The run must not be empty, and it must be a valid identifier. Then the
     value is a name. ARG-LOOT-002 states what follows.
  2. An inline definition: read one SNBT value (`snbt.md`, SNBT-GR-001). ARG-LOOT-003 states
     what follows.
- **Postconditions:**
  - An identifier has priority. Each text that starts with an identifier character reads as a
    name, also `true`, `5` and `1.5`. An inline definition starts with `{`, `[`, `"` or `'`, or
    with a character that is not an identifier character and not `#`.
  - An empty run, or a run that is not a valid identifier, does not fail the first form. The read
    then tries the second form from the same cursor.
  - If both forms fail, the error is the error of the SNBT read (`snbt.md`). The first form has
    no error of its own.
  - There is no tag form. `#` is not an identifier character.
  - The text that follows the value stays for the next node.
- **Edge cases:**

| Text | Result |
|------|--------|
| `foo` | the name `minecraft:foo` |
| `foo:bar` | the name `foo:bar` |
| `012`, `true`, `1.5` | the names `minecraft:012`, `minecraft:true` and `minecraft:1.5` |
| `{}` | an inline definition: an empty compound |
| `[]` | an inline definition: an empty list |
| `"foo"` | an inline definition: a string |
| `Foo` | an inline definition: the string `Foo` |
| `#foo` | `snbt.parser.expected_unquoted_string` at the `#` |
| an empty text at the end of the command line | `snbt.parser.expected_unquoted_string` at the end |

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: as an
operator, send `execute if predicate true`, `execute if predicate Foo` and
`execute if predicate #foo`. The replies are `argument.resource_or_id.no_such_element` with
`minecraft:true` and `minecraft:predicate`, then `argument.resource_or_id.failed_to_parse`, then
an SNBT error at the `#`.

### ARG-LOOT-002: A named entry

- **Behavior:**
  1. Look up the identifier in the registry of the argument (section 0.1).
  2. If the registry has no entry with that identifier, fail with
     `argument.resource_or_id.no_such_element`, with the identifier and the identifier of the
     registry. The position is the cursor after the identifier.
  3. The value is the entry. ARG-LOOT-005 checks it.
- **Postconditions:** the key is the identifier of the entry, so a command that prints the name
  of the value prints that identifier. The error key differs from `argument.resource.not_found`
  of `argument-resource.md`.
- **Edge cases:** `execute if predicate minecraft:nope` fails with the identifier
  `minecraft:nope` and the registry `minecraft:predicate`, and the context ends after `nope`.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: as an
operator, send `loot give @s loot minecraft:nope`. The reply has
`argument.resource_or_id.no_such_element` with `minecraft:nope` and `minecraft:loot_table`.

### ARG-LOOT-003: An inline definition

- **Behavior:**
  1. Read the SNBT value (ARG-LOOT-001).
  2. Decode the SNBT value as one value of the registry of the argument. The decode uses the
     field rules of the data pack for that registry, with the SNBT value in place of the JSON
     value (`registry-fields.md`, the rules for the loot table REG-FLD-799, the loot condition
     REG-FLD-700 and the item modifier REG-FLD-741).
  3. If the decode fails, fail with `argument.resource_or_id.failed_to_parse`, with one text that
     describes the fault (ARG-LOOT-009). The position is the cursor after the SNBT value.
  4. The value has no identifier. ARG-LOOT-005 checks it.
- **Forms of the value:**

| Argument | The SNBT value is |
|----------|-------------------|
| `minecraft:loot_table` | a compound: a loot table, with `type`, `pools` and the other fields |
| `minecraft:loot_predicate` | a compound with the field `type`: one loot condition |
| `minecraft:loot_modifier` | a compound with the field `type`: one item modifier. Or a list of such compounds: their sequence |

- **Postconditions:**
  - The decode reads a tag where the data pack decode reads a JSON value. A string is a string
    tag, so each identifier in the value is a quoted string. A compound is a JSON object. A list
    is a JSON array.
  - A Boolean place accepts each numeric tag. The value is true when the number is not 0. Thus
    `true`, `false`, `1b` and `0` fill a Boolean place.
  - A string place needs a string tag.
  - A numeric tag fills a place for a number, as ARG-LOOT-008 states. REG-FLD-007 and
    REG-FLD-008 state the rules for JSON only.
  - A key in the value names an entry of a registry, as REG-REF-001 states. A key that names no
    entry fails the decode. A tag form is accepted where the data pack accepts it (REG-REF-002).
  - The inline definition is not stored. It lasts for one command.
  - A failed decode never makes a validation problem: ARG-LOOT-005 does not run.
- **Edge cases:**

| Argument | Text | Result |
|----------|------|--------|
| `loot_table` | `{}` | the empty table: no pools |
| `loot_table` | `[]` | `argument.resource_or_id.failed_to_parse` |
| `loot_predicate` | `{}` | `argument.resource_or_id.failed_to_parse`: `type` is missing |
| `loot_predicate` | `{type:"minecraft:random_chance",chance:1}` | the condition |
| `loot_modifier` | `[]` | the empty sequence |
| `loot_modifier` | `{type:"minecraft:set_count",count:5}` | the modifier |
| `loot_modifier` | `{function:"minecraft:set_count",count:5}` | `argument.resource_or_id.failed_to_parse`: `type` is missing |
| `loot_modifier` | `"foo"` | `argument.resource_or_id.failed_to_parse` |

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: as an
operator, send `execute if predicate {}`. The reply has `argument.resource_or_id.failed_to_parse`,
and its context ends after `}`. Then send
`execute if predicate {type:"minecraft:random_chance",chance:1}`. The reply is
`commands.execute.conditional.pass`.

### ARG-LOOT-008: A number tag at a number place

- **Inputs:** a tag of the type byte, short, int, long, float or double, at a place that takes a
  Boolean, an int, a long, a float or a double. The decode is a decode of a registry value from
  tags, for example an inline value of ARG-LOOT-003, a registry value of the network form, or a
  registry value in a saved file. An item component value inside it follows STK-SHP-002, and a
  text follows TXT-SAV-009 and TXT-SAV-010.
- **Behavior:**
  1. The place reads the value of the tag. The type of the tag does not matter. Thus `1b`, `1`,
     `1L`, `1.0f` and `1.0d` fill an int place in the same way.
  2. An int place and a long place cut the fraction of the value toward zero. Thus `5.7d` gives
     5, `-5.7d` gives -5 and `-0.5d` gives 0. A fraction is not a fault.
  3. A value that is outside the range of the place after the cut fails the decode
     (ARG-LOOT-DEV-001).
  4. A range that the rule of a field states applies after the cut. Thus `3.9d` fills a field
     with the range 0 to 3, and `-0.5d` also fills it.
  5. A float place takes the nearest float to the value. A double place takes the value. A value
     outside the range of a float gives an infinity with its sign, as REG-FLD-008 states.
  6. A Boolean place reads true when the value is not 0. Thus `0.5`, `0.0001d` and
     `4294967296L` read true, and `0`, `0b` and `0.0d` read false. The literals `true` and
     `false` are the tags `1b` and `0b`.
  7. A string, a list and a compound do not fill a place for a number. A string is never read as
     a number: `"1"` fails. A place that accepts a name of a registry entry reads the string as
     that name, and fails when the registry has no such entry.
- **Postconditions:**
  - The rules for JSON in REG-FLD-007 (a fraction fails) and REG-FLD-008 do not apply to a tag.
    The vanilla client decodes the same text with the cut, so it does not underline a fraction.
    The server must not reject a fraction that is in range.
  - A cut can give a value that a rule of the field refuses, for example a `period` of 0.5 for
    `time_check` gives 0. REG-FLD-715 then fails the decode.
- **Edge cases:**

| Place | Text | Result |
|-------|------|--------|
| float, `chance` of `random_chance` | `1`, `1b`, `1L`, `1.0f`, `1.5d` | the constant 1, 1, 1, 1 and 1.5 |
| float | `"1"`, `{}`, `[1]` | `argument.resource_or_id.failed_to_parse` |
| int, `count` of `set_count` | `5.7d`, `5L`, `5b` | 5 |
| int, `count` of `set_count` | `-5.7d` | -5 |
| int, `count` of `set_count` | `4294967301L`, `1.0e30d` | `argument.resource_or_id.failed_to_parse` |
| int with the range 0 to 3, `generation` of `set_book_cover` | `3.9d` | 3 |
| int with the range 0 to 3 | `5` | `argument.resource_or_id.failed_to_parse` |
| Boolean, `raining` of `weather_check` | `1`, `2b`, `0.5`, `-1` | true |
| Boolean | `0`, `0.0d`, `false` | false |
| Boolean | `"true"` | `argument.resource_or_id.failed_to_parse` |

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: as an
operator, send `execute if predicate` with `{type:"minecraft:random_chance",chance:<x>}` for each
number of the table. A reply that is not `argument.resource_or_id.failed_to_parse` shows that the
decode accepts the text. Run `loot spawn 0 100 0 loot` with a table whose entry has the modifier
`{type:"minecraft:set_count",count:<x>}`. The dropped stack has the count of the table, and the
text `-5.7d` gives an empty stack. Run `weather rain`, wait for rain to start, and send
`execute if predicate {type:"minecraft:weather_check",raining:<x>}`. The reply is
`Test passed` for each text of the table that reads true.

### ARG-LOOT-009: The text of a decode fault

- **Behavior:** the one argument of `argument.resource_or_id.failed_to_parse` is a text that
  names the place of the fault and its cause, for example a field that is missing, a value that
  has the wrong form, or a key that names no entry. The text is not empty.
- **Postconditions:**
  - The server sends the error to the player as a translatable text with that one argument. No
    client check depends on the wording of the argument, so the wording is unspecified. The
    text does not have to repeat the definition.
  - The vanilla client shows the text of its own decode. It shows the text as the line of the
    error under the input field, after the translation of the error, with the context text of
    the parse. It does not show the text in a tooltip.
  - The client shows this line only when the parse fails at the argument, the cursor is at the
    end of the command line and the list of suggestions is empty. An inline definition has no
    suggestion (ARG-LOOT-006).

Provenance: `source_suggested`. Kind: unspecified for the wording; client agreement for the
place of the text. Confidence: medium. Experiment: in the vanilla client, type
`/execute if predicate {}` with the cursor at the end. The line under the input field starts
with `Failed to parse structure:` and ends with the context text.

### ARG-LOOT-010: The size of an inline definition

- **Behavior:** the nesting of an inline definition has the limit of the SNBT read only
  (`snbt.md`, SNBT-LIM-001). The length has the limit of the command line only
  (`commands-packet.md`).
- **Postconditions:**
  - The limit of REG-FLD-010 for a data pack file does not apply. A definition with 129 or more
    nested conditions decodes, and the condition tests as its nesting states.
  - A definition that the SNBT read rejects for its depth fails with the error of that read.
    The decode does not start.
  - The decode and the evaluation of a definition within the limits must not exhaust the stack
    of the thread that runs the command.
- **Edge cases:** `inverted` nested 1, 20, 128, 129 and 255 times, around `random_chance` with
  `chance:1`, gives fail, pass, pass, fail and fail.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: as an
operator, send `execute if predicate` with the nested definition for each count of the edge
cases. Each reply is `Test passed` or `Test failed` as the edge cases state. SNBT-DEV-001 records
the reference behaviour for more than 512 levels.

---

## 2. The client

### ARG-LOOT-004: What the client reads

- **Behavior:** the vanilla client reads the three arguments with ARG-LOOT-001 to ARG-LOOT-003.
  - A named entry passes the existence check without a lookup, because the client does not
    hold a loot table, a predicate or an item modifier. `argument-resource.md`, ARG-RES-009,
    states this rule. The client never fails with `argument.resource_or_id.no_such_element`.
  - The client decodes an inline definition. It fails with
    `argument.resource_or_id.failed_to_parse` for a fault that the decode finds. Thus the
    client underlines such a text.
  - The client ignores the key set of the node. It never reports `argument.resource.validation_failed`
    (ARG-LOOT-005).
- **Postconditions:** the server must not accept a text that the client rejects. The server
  can reject a text that the client accepts: a name that is not an entry, and a definition that
  has a validation problem. The client then underlines nothing, and the reply of the server
  shows the error.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: in the
vanilla client, type `/execute if predicate minecraft:nope run say x`. The client does not
underline the text. Type `/execute if predicate {} run say x`. The client underlines the text at
the end of `{}`.

---

## 3. Checks when a command runs

### ARG-LOOT-005: The check against the key set

- **Inputs:** the value (ARG-LOOT-002 or ARG-LOOT-003), and the key set of the node.
- **Behavior:**
  1. Check each part of the value against the key set of the node, as `loot.md`, LOOT-CTX-013,
     states in its steps 1 and 2. The key set of the node takes the place of the type of the
     table.
  2. A table does not get the check of step 3 of LOOT-CTX-013. The field `type` of a named table
     and of an inline table does not change this check.
  3. If a validation problem occurs, fail with `argument.resource.validation_failed`, with no
     arguments and no position.
- **Postconditions:**
  - The check runs when the parser reads the argument, before the command runs. It runs for a
    named entry and for an inline definition. A player or the console sees the error even when
    the command line would stop earlier at runtime, for example when a condition of `execute`
    stops the chain.
  - Function loader only: a function file that holds such a command line is checked when the
    function loads. The load collects the values of the whole function, then checks them. A
    function with a validation problem fails to load (`command-execute.md`, CMD-EX-060). A
    command parser has no part in this load.
  - The client does not run the check (ARG-LOOT-004).
- **Edge cases:** `item modify block 0 0 0 container.0 {type:"minecraft:copy_name",source:"attacker"}`
  fails. The key set `command_modifier` has no attacking entity. With `source:"this"` the
  command reads without a validation error. `execute if predicate {type:"minecraft:entity_properties",entity:"attacker",predicate:{}}`
  also fails, because LOOT-CTX-013 refuses it (ARG-LOOT-DEV-002).

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. For the parts that LOOT-CTX-013
checks and the reference does not, the provenance is `design` (ARG-LOOT-DEV-002). Experiment: as an
operator, send `execute if entity @e[type=minecraft:pig,limit=1] run item modify block 0 0 0 container.0 {type:"minecraft:copy_name",source:"attacker"}`
in a world without a pig. The chain stops at `if entity`, and the reply is still
`argument.resource.validation_failed`. Send the same command with `source:"this"`. The reply has
no validation error.

---

## 4. Suggestions

### ARG-LOOT-006: Suggestions

- **Behavior:** the suggestions are the entries of the registry of the argument, with the
  filter of ARG-RES-002, and no tags and no prefix. An inline definition gets no suggestion.
  The source finds the registry as ARG-RES-007 and ARG-RES-009 state.
- **Postconditions:**
  - The client does not hold these registries, so it sends a suggestion request to the server
    (`commands-packet.md`, CMDP-SUG-001). The node has no suggestion type.
  - The server suggests from its own registries, including the reloadable registries.
  - A remaining input that starts with `{`, `[`, `"` or `'` matches no identifier. The result is
    empty.
- **Examples:** the text `chests/simple` for `loot_table` suggests `minecraft:chests/simple_dungeon`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: on a vanilla
server, as an operator, send a suggestion request with `/loot give @s loot chests/simple`. The
reply has `minecraft:chests/simple_dungeon`.

---

## 5. Wire

### ARG-LOOT-007: The property of the node

The node has the property that `commands-packet.md`, CMDP-ARG-001, states: the registry id of one
key set. The key set of the node decides the check of ARG-LOOT-005 only. The vanilla commands use
`command_predicate` for `execute if predicate`, `command_modifier` for the modifiers of `item`,
`chest` for `loot ... loot` and `fishing` for `loot ... fish`.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: decode the node
`execute if predicate <predicate>` of a captured `commands` packet. Its property is the id of
`minecraft:command_predicate` in the registry `minecraft:context_key_set`.

---

## 6. Errors

| Translation key | Arguments | When |
|-----------------|-----------|------|
| `argument.resource_or_id.no_such_element` | identifier, registry | a name is not an entry (ARG-LOOT-002) |
| `argument.resource_or_id.failed_to_parse` | one text | the decode of an inline definition fails (ARG-LOOT-003) |
| `argument.resource.validation_failed` | none | a validation problem (ARG-LOOT-005) |

The errors of the SNBT read (`snbt.md`) apply when both forms fail (ARG-LOOT-001).

Provenance: `source_suggested`. Kind: wire for the keys and their arguments. Confidence: medium.
Experiment: as an operator, send `execute if predicate minecraft:nope`, `execute if predicate {}`
and the command of ARG-LOOT-005. The replies have the three keys of the table, in this order.

---

## 7. Intentional deviations

### ARG-LOOT-DEV-001: A number outside the range of its place fails

- **Rule**: ARG-LOOT-008 and REG-FLD-012.
- **Reference**: a long tag at an int place keeps the lowest 32 bits, so `4294967301L` reads as 5.
  A float tag or a double tag outside the range of an int place or a long place reads as the
  nearest limit, so `3000000000.0d` reads as 2147483647 at an int place. A NaN reads as 0.
- **Reason**: a number that does not fit is a fault of the text. A silent change of the number
  changes the loot or the test that the command makes.
- **Visible to the client**: yes. The vanilla client accepts such a number and does not
  underline it. The server replies with `argument.resource_or_id.failed_to_parse`.
- **Bug reference**: none.
- **Test**: a differential test uses no tag with a number outside the range of its place.

### ARG-LOOT-DEV-002: A part that reads a parameter of the context is checked

- **Rule**: ARG-LOOT-005.
- **Reference**: the check finds a problem for an item modifier such as `copy_name` with
  `source:"attacker"` in the key set `command_modifier`. It finds no problem for each condition
  that reads a parameter that the key set does not allow. The condition `entity_properties` with
  `entity:"attacker"` and the condition `killed_by_player` read without an error, and the command
  runs with an absent parameter. LOOT-DEV-100 records the same difference for tables.
- **Reason**: a part that can never see its parameter is a fault of the text. mcrs reports it as
  `argument.resource.validation_failed`.
- **Visible to the client**: no. The client runs no check (ARG-LOOT-004).
- **Bug reference**: none.
- **Test**: a differential test uses no part that reads a parameter that the key set does not
  allow.
