# The `environmentattribute` command: `get`

| Field | Value |
|-------|-------|
| Argument types | `minecraft:resource`, `minecraft:vec3` |

Version: see `assets/minecraft/version.json`. Source of the argument type names:
`assets/mcrs/reports/registries.json`, registry `minecraft:command_argument_type`.

This document states the tree of `environmentattribute`, the form `get`, and the text of its
output. The command shows the value of one environment attribute at a position, and the value
after each layer that makes it (`environment-attributes.md`, ENVA-LAYER-009). It does not
prescribe an architecture.

## 0. Conventions

- **Node**, **source**, **error**: as `command-parser.md` defines them.
- **Result**, **display name**: as `command-execute.md`, section 0, defines them.
- **Attribute**, **layer**, **modifier**, **argument**, **default**, **sanitize**,
  **spatially interpolated**: as `environment-attributes.md`, section 0.1, defines them.
- **Trace**: the list of rows and the final value of ENVA-LAYER-009.
- **Row**: one element of a trace.
- **Identifier text**: the namespace, a colon and the path. The text is always complete, also for
  the namespace `minecraft`.
- **Fixed text** of a number `x`: the text of `x` as a decimal number with exactly 4 digits after
  the point, rounded to nearest with ties away from zero on the exact decimal value of `x`. The
  point is always `.`, whatever the locale. A float is first widened to a double. `-0.0` gives
  `-0.0000`. A NaN gives `NaN`. An infinity gives `Infinity` or `-Infinity`.
- **Double text**: as `command-attribute.md`, section 0, defines it.
- **Float text**: the text of a float that follows the rules of the double text, with the
  shortest digits that read back as the same float.
- **Value text**: the text of one value of an attribute (CMD-ENVATTR-004 and CMD-ENVATTR-005).
- Provenance labels: `registry.md`, section 0.3. ID prefix: `CMD-ENVATTR`.

These are fixed texts for a test:

| Number | Fixed text |
|--------|------------|
| float 0.5 | `0.5000` |
| float 192.33 | `192.3300` |
| float 1024 | `1024.0000` |
| float -8 | `-8.0000` |
| float 0.00004 | `0.0000` |
| float 0.00005 | `0.0001` |

---

### CMD-ENVATTR-001: Tree

```
environmentattribute                                 require command_level gamemasters
└── <attribute: minecraft:resource>                  registry minecraft:environment_attribute
    └── get                                          executable
        └── <pos: minecraft:vec3>                    executable
```

The permission is PERM-LEVEL-001, level `gamemasters`. The argument `<attribute>` follows
ARG-RES-008. A name that is not an entry of the registry gives `argument.resource.not_found`, with
the identifier and `minecraft:environment_attribute`. The parser and the suggestions of
`<attribute>` are those of ARG-RES-008. The tags of the registry are not suggested.
`<pos>` follows ARG-COORD-003 with the flag `center` set.

Provenance: `source_suggested`. Kind: semantic; the node names and the permission are wire.
Confidence: high. Experiment: CMD-ENVATTR-E1.

### CMD-ENVATTR-002: Execution

- **Inputs:** the source, an attribute, and a position `p` of three doubles.
- **Behavior:**
  1. Without `<pos>`, `p` is the position of the source. With `<pos>`, `p` is its value.
  2. Take the trace of the attribute at `p` in the dimension of the source (ENVA-LAYER-009).
     The trace has no disabled row.
  3. Send the lines of CMD-ENVATTR-003, in order. Each line is a plain literal text with no
     translation key. Each line goes only to the source, with the broadcast flag clear
     (`commands-packet.md`, CMDP-EXEC-004).
- **Postconditions:** the result is 1. The command does not change the world, a clock or a
  weather. Two runs in one tick with the same arguments give the same lines.
- **Edge cases:** a `Biome` row uses the biome that ENVA-LAYER-003 gives for the block of `p`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CMD-ENVATTR-E2.

### CMD-ENVATTR-003: The lines

- **Behavior:** the output has one first line, and then one line for each row of the trace in
  its order. The row list can be empty (ENVA-LAYER-009, item 7).
  1. The first line is the identifier text of the attribute, then ` = `, then the value text of
     the final value of the trace.
  2. The line of a row is the concatenation of these parts, in this order:
     - two spaces;
     - the index of the row, then `. `, when the index is 0 or more, and nothing when the row is
       the base value;
     - the kind of the row;
     - a space, then the modifier text, when the row has a modifier text;
     - ` -> `;
     - the value text of the value of the row.
  3. The row of the base value has no index and no modifier text. Its kind is `Base value`. Its
     line is `  Base value -> ` and the value text of the base value. The base value of a trace
     includes each dimension entry that precedes all other layers (ENVA-LAYER-009, item 1).
  4. The kind of a row is `Constant`, `Biome`, `Timeline` or `Time-based` (ENVA-LAYER-009,
     item 3).
- **Postconditions:** the index of a row counts the layers after the dimension
  entries of the base value, from 0. A line has no space at its end. The text has no color and no style.
- **Edge cases:**
  - An attribute with no layer gives one line, the first line. Its value text is the default.
  - A non-positional attribute has no `Biome` row (ENVA-LAYER-009, item 5, and ENVA-LAYER-003).

Example. The trace of an attribute with a dimension entry `override(0.5)`, then a biome
`minecraft:plains` with no entry, then a track `multiply` that has the sampled argument 0.25 gives
these lines. The attribute is `minecraft:visual/star_brightness`.

```
minecraft:visual/star_brightness = 0.1250
  Base value -> 0.5000
  0. Biome minecraft:plains -> 0.5000
  1. Timeline multiply(0.2500) -> 0.1250
```

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CMD-ENVATTR-E2.

### CMD-ENVATTR-004: Modifier text and value text of scalars

- **Behavior:** the modifier text of a row:
  1. A `Constant` row and a `Timeline` row give the operation, `(`, the value text of the
     argument, and `)`. For a `Timeline` row the argument is the sample of the track at the
     current time of its clock, with the easing applied (ENVA-TL-005).
  2. A `Biome` row gives the identifier text of the biome of `p`. When that biome has an entry for
     the attribute, the text then has a space and the operation and the argument as in item 1.
     The biome of `p` is the biome of the block of `p` (ENVA-LAYER-003). An attribute that is
     spatially interpolated has a value after the biome layer from ENVA-LAYER-004. The biome in
     the modifier text is still the biome of the block of `p`.
  3. A `Time-based` row has no modifier text. A row of the base value has none.
  4. The operation is the name of the modifier, with no namespace. These are the names:
     `override`, `alpha_blend`, `add`, `subtract`, `multiply`, `blend_to_gray`, `minimum`,
     `maximum`, `and`, `nand`, `or`, `nor`, `xor`, `xnor`, `append`, `overlay`.
- **Behavior:** the value text of a value, by type (ENVA-TYPE-001):
  1. A float, an angle and a float argument give the fixed text.
  2. An `rgb_color` gives `(`, the fixed texts of red, green and blue separated by `, `, and `)`.
  3. An `argb_color` gives `(`, the fixed texts of red, green, blue and alpha separated by `, `,
     and `)`.
  4. A pair of a float and an alpha, an argument of the modifier `alpha_blend`, gives `(`, the
     fixed text of the float, `, alpha=`, the fixed text of the alpha, and `)`.
  5. A boolean gives `true` or `false`. An integer gives its decimal digits with `-` for a
     negative number.
  6. A list gives the value texts of its items, in order, separated by `; `. An empty list gives
     `none`.
  7. A `tri_state` gives `TRUE`, `FALSE` or `DEFAULT`. A `moon_phase` gives the serialized name
     in capital letters, for example `FULL_MOON`. An `activity` gives the path of its identifier,
     with no namespace, for example `idle`.
  8. The argument of `blend_to_gray` gives `(brightness=`, the float text of the brightness,
     `, factor=`, the float text of the factor, and `)`.
- **Postconditions:** the text of an argument of another modifier is the value text of its
  type.
- **Notes:** the game prints the argument of `blend_to_gray` as a record text that starts with
  the name of a type of the game code. Item 8 does not copy that name.

Provenance: `source_suggested`. Kind: semantic; item 8 is `design`, because the text has no
observer other than a reader. Confidence: medium. Experiment: CMD-ENVATTR-E3.

### CMD-ENVATTR-005: Value text of composite values

- **Behavior:** the value text of a value of these types:
  1. **Ambient particle** (an element of the attribute `ambient_particles`): the identifier text
     of the particle type, `, `, and the probability as a float text.
  2. **Ambient sounds**: the parts below, in this order, separated by `; `. A part is present only
     when its value is present. When no part is present, the text is `none`.
     - `loop: ` and the identifier text of the sound event;
     - `mood: `, the identifier text of the sound event, ` (delay: `, the tick delay, `, search: `,
       the block search extent, `, offset: `, the sound position offset as a double text, and `)`;
     - for each addition, in order: `addition: `, the identifier text of the sound event,
       ` (chance: `, the tick chance as a double text, and `)`.
  3. **Background music**: the parts `default`, `creative` and `underwater`, in this order,
     separated by `; `. A part is present only when its music is present. A part is the label,
     `: `, the identifier text of the sound event, ` (delay: `, the minimum delay, `-`, the
     maximum delay, `, replace: `, `true` or `false`, and `)`. When no part is present, the text
     is `none`.
  4. **Bed rule**: `sleep: `, the serialized name of the sleep condition (`always`, `when_dark`
     or `never`), `, set spawn: `, the serialized name of the spawn condition, `, destroy on use: `, `true` or `false`, `, destroy on leave: `, `true` or
     `false`. When the rule has an error message, the text then has `, error: ` and the plain
     string of that message in the language of the server.
  5. **Mob spawn settings**: `no spawns` when no category is defined. Else, for each defined
     category in the order of the settings, the name of the category, `: [`, the entries separated
     by `, `, and `]`, with the categories separated by `; `. An entry is the spawner text, ` x`, its
     weight, ` (`, its share, and `%)`. The share is `round(100 · weight / total)` in float
     arithmetic with rounding half up, where `total` is the sum of the weights of the category.
     The share is 0 when the total is 0. Then, for each spawn cost, in the order of the settings,
     `; cost/`, the identifier text of the entity type, `: energy `, the energy budget as a double
     text, `, charge `, and the charge as a double text.
- **Postconditions:** the spawner text of an entry is the identifier text of its entity
  type, `*(`, the least value of its count, `-`, the greatest value of its count, `) (`, the
  identifier text of the type of its count provider, and `)`. A count is an integer. Its text is
  its decimal digits.
- **Edge cases:** a category that is defined and has no entry gives `<name>: []`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CMD-ENVATTR-E4.

## 1. Messages

The command has no translation key. The lines are plain texts, and the failure of `<attribute>`
has the key below.

| Key | Arguments | Rule |
|-----|-----------|------|
| `argument.resource.not_found` | identifier, `minecraft:environment_attribute` | CMD-ENVATTR-001 |

## 2. Unresolved

None.

## 3. Experiments

Each experiment runs on the vanilla server of the game version of this document, with the
default data pack and a world in the overworld.

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| CMD-ENVATTR-E1 | Run `dumpReports` (`tools/vanilla-oracle`). Read the node `environmentattribute` in `commands.json`. Run `environmentattribute minecraft:nope get`. | The nodes, the parser, the level `gamemasters` and the center flag of `vec3` agree with the tree. The last command gives `argument.resource.not_found`. | CMD-ENVATTR-001 |
| CMD-ENVATTR-E2 | At the origin, run `environmentattribute minecraft:visual/sky_color get`, with and without a position, in a plains biome and in a swamp biome. Run `environmentattribute minecraft:gameplay/can_start_raid get`. Run each command twice in one tick. | Each output has the shape of CMD-ENVATTR-003. The raid attribute gives one line. The two runs give the same lines. The result is 1. | CMD-ENVATTR-002, CMD-ENVATTR-003 |
| CMD-ENVATTR-E3 | Run `get` for one attribute of each type: float, rgb, argb, boolean, integer, tri_state, moon_phase, activity. Read the lines of the dimension entry and of the track rows. | The texts agree with CMD-ENVATTR-004. | CMD-ENVATTR-004 |
| CMD-ENVATTR-E4 | Run `get` for the ambient sounds, the background music, the bed rule, the ambient particles and the mob spawn settings, in a biome that sets each one. | The texts agree with CMD-ENVATTR-005. | CMD-ENVATTR-005 |
