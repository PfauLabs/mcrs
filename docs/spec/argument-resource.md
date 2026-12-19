# Identifier arguments: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |
| Argument types | `minecraft:resource_location`, `minecraft:dimension`, `minecraft:resource`, `minecraft:resource_or_tag` (`commands-packet.md`, CMDP-ARG-001) |

This document states four argument types that read an identifier. The first two are a plain
identifier and a dimension. The third reads an entry of a registry and checks it at parse time.
The fourth reads an entry or a tag of a registry and checks it at parse time.

## 0. Conventions

### 0.1 Terms

- **Reader**, **cursor**, **source**, **error**, **suggestion**, **remaining input**: as
  `command-parser.md` defines them.
- **Identifier**: as `registry.md`, REG-ID-001, defines it.
- **Identifier character**: `0` to `9`, `a` to `z`, `_`, `:`, `/`, `.` or `-`.
- **Registry**: the registry that the argument names in its properties.
- **Tag key**: an identifier with the prefix `#`, which names a tag of the registry.
- **Held registry**: a registry that a reader can read. For the server, each registry of the
  source is a held registry. For the client, a held registry is a built-in registry or a
  registry that the server synchronized.
- **Data registry**: a registry that the data pack loads, for example `minecraft:worldgen/structure`
  and `minecraft:loot_table`. `assets/mcrs/reports/datapack.json` lists them.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `ARG-RES` | the four identifier arguments |

---

## 1. Reading an identifier

### ARG-RES-001: Read an identifier

- **Behavior:** note the start.
  1. Read the longest run of identifier characters.
  2. If the run is a valid identifier (`registry.md`, REG-ID-001), the result is that
     identifier. The cursor stays after the run.
  3. Otherwise set the cursor back to the start, and fail with `argument.id.invalid`.
- **Edge cases:**

| Text at cursor | Result |
|----------------|--------|
| `stone` | `minecraft:stone` |
| `stoneX` | `minecraft:stone`, cursor before `X`: `X` is not an identifier character |
| `Stone` | `minecraft:` with an empty path: `S` is not an identifier character, so the run is empty |
| `a:b:c` | `argument.id.invalid` at the start |
| `:x` | `minecraft:x` |
| `stone[x]` | `minecraft:stone`, cursor before `[` |

  An empty run is the valid identifier `minecraft:` with an empty path. The next step of the
  parser then decides. For the identifier argument of `bossbar add`, the next step expects a
  separator. Thus `bossbar add abX "X"` fails with `command.expected.separator` before `X`, and
  `bossbar add Ab "X"` fails with `command.expected.separator` before `A`. The item argument
  checks the identifier against the item registry (`command-give.md`, CMD-GIVE-014).

Provenance: `source_suggested_black_box_confirmed`. Kind: client agreement. Confidence: high.
Experiment: the probe scenario `identifier_case.json`. As an operator, the steps send
`bossbar add abX "X"`, `bossbar add Ab "X"`, `bossbar add a:b:c "X"` and `bossbar add :x "X"`,
then `bossbar list`. The replies are `command.expected.separator` before `X`,
`command.expected.separator` before `A`, `argument.id.invalid` before `a`, and
`commands.bossbar.create.success`. The list has one bar, the bar of `:x`.

### ARG-RES-002: Suggest identifiers

- **Inputs:** a list of identifiers and an optional prefix `x`, for example `#`.
- **Behavior:** suggest each identifier that passes the filter of `command-parser.md`,
  CMD-SUG-008, for identifier candidates. With a prefix `x`, use the form of CMD-SUG-008 for
  identifiers with a prefix. The text of each suggestion is `x`, if given, and the full
  identifier `namespace:path`. CMD-SUG-006 sets the final order.
- **Edge cases:** `r` = `oak` suggests `minecraft:oak_log` and `minecraft:stripped_oak_log`.
  `r` = `#min` with the prefix `#` keeps `min`, and suggests every tag of the namespace
  `minecraft`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: on a vanilla
server, as an operator, send a suggestion request with `/locate structure vill`. The reply
includes every `minecraft:village_*` structure. The structure registry is not synchronized, so
the client gets this list from the server (ARG-RES-007).

---

## 2. The four types

### ARG-RES-003: `resource_location`

- **Read:** read an identifier (ARG-RES-001).
- **Suggest:** nothing, unless the node has a suggestion type.
- **Examples:** `foo`, `foo:bar`, `012`.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: in the
vanilla client, type `/bossbar add `. The client shows no suggestion for the identifier.

### ARG-RES-004: `dimension`

- **Read:** read an identifier.
- **Suggest:** the identifiers of the dimensions that the source knows, with ARG-RES-002. For
  the client, these are the dimensions that the server announced at login.
- **When a command runs:** the command looks up the dimension with that identifier. If none
  exists, it fails with `argument.dimension.invalid`, with the identifier.
- **Examples:** `minecraft:overworld`, `minecraft:the_nether`.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: as an
operator, send `execute in minecraft:nope run say x`. The reply has `argument.dimension.invalid`
with `minecraft:nope`. Then send `execute in the_nether run say x`: the command runs.

### ARG-RES-006: `resource_or_tag`

- **Properties:** the registry, an Identifier on the wire.
- **Read:**
  - If next is `#`: skip it and read an identifier. If the registry has no tag with that
    identifier, fail with `argument.resource_tag.not_found`, with the identifier and the
    registry identifier, at the cursor after the identifier. The result is the tag.
  - Otherwise read an identifier. If the registry has no entry with that identifier, fail with
    `argument.resource.not_found`, with the identifier and the registry identifier, at the
    cursor after the identifier. The result is the entry.
- **Postconditions:** the read needs the registry contents of the source. The client uses the
  registries that the server synchronized. The server uses its own registries. A client that
  holds no such registry skips the existence check (ARG-RES-009).
- **Suggest:** the tags of the registry with the prefix `#`, then the entries of the registry,
  with ARG-RES-002. The source finds the registry as ARG-RES-007 states.
- **Examples:** `foo`, `foo:bar`, `012`, `#skeletons`, `#minecraft:skeletons`.
- **Text of the value:** an entry prints as its identifier. A tag prints as `#` and its
  identifier.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: as an
operator, send `locate biome minecraft:nope`. The reply has `argument.resource.not_found` with
`minecraft:nope` and `minecraft:worldgen/biome`, and its context ends after `nope`.

### ARG-RES-007: The registry of the suggestions

- **Behavior:** the source looks up the registry that the argument names.
  - The client looks in its registries: the built-in registries and the registries that the
    server synchronized. When it finds the registry, it suggests from it with ARG-RES-002.
  - When the client does not find the registry, it suggests nothing itself. It sends a
    suggestion request with the command line up to its cursor to the server
    (`commands-packet.md`, CMDP-SUG-001). The reply of the server gives the suggestions
    (CMDP-SUG-002).
  - The server looks in the registries of the source, which include the reloadable registries,
    for example loot tables and predicates. When it does not find the registry, it suggests
    nothing. For a registry of feature-controlled elements, such as blocks, items and entity
    types, it suggests only the elements that the features of the level of the player enable.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: in the client,
type `/locate structure vill`. The client has no structure registry, so it sends a suggestion
request. Capture the serverbound packet, and read the suggestions of the reply. They include
every `minecraft:village_*` structure.

### ARG-RES-009: The existence check of a client without the registry

- **Inputs:** a read of `resource` or `resource_or_tag`, and the registry that the argument
  names.
- **Behavior:**
  - If the source holds the registry, the existence check is as ARG-RES-006 and ARG-RES-008
    state. For the client, this includes the tags that the server synchronized.
  - If the source is the client, the client does not hold the registry, and the registry is a
    data registry, the existence check passes. The client accepts each identifier and each tag
    key of that registry. It never fails with `argument.resource.not_found` or
    `argument.resource_tag.not_found`.
  - The server holds each registry that its source knows, so it always checks.
- **Postconditions:**
  - The identifier syntax stays checked (ARG-RES-001), so `argument.id.invalid` still applies.
  - The client does not underline `locate structure minecraft:nope`. The server checks the
    name when the command line arrives, and replies with `argument.resource.not_found`.
  - The rule applies to each argument that reads an entry or a tag of a registry. The loot
    arguments (`argument-loot.md`, ARG-LOOT-004) apply it for a named entry.
  - A registry that the client does not hold and that is not a data registry does not occur in
    a tree of the vanilla server. The result of such a tree is unspecified.
- **Edge cases:**

| Argument | Registry | Client text | Client result |
|----------|----------|-------------|---------------|
| `locate structure` | `minecraft:worldgen/structure`, not held | `minecraft:nope` | accepted |
| `locate structure` | `minecraft:worldgen/structure`, not held | `#minecraft:nope` | accepted |
| `locate biome` | `minecraft:worldgen/biome`, held | `minecraft:nope` | `argument.resource.not_found` |
| `locate biome` | `minecraft:worldgen/biome`, held | `#minecraft:nope` | `argument.resource_tag.not_found` |

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: with the
vanilla client on a vanilla server, type `/locate structure minecraft:nope` and
`/locate biome minecraft:nope`. The client underlines the second command line at `nope`, and
does not underline the first. Send the first command line. The reply is
`argument.resource.not_found` with `minecraft:nope` and `minecraft:worldgen/structure`.

### ARG-RES-008: `resource`

- **Properties:** the registry, an Identifier on the wire.
- **Read:**
  1. Read an identifier (ARG-RES-001).
  2. If the registry has no entry with that identifier, fail with `argument.resource.not_found`,
     with the identifier and the registry identifier. The error position is the cursor after
     the identifier.
  3. The value is the entry.
- **Postconditions:** the read needs the registry contents of the source. The client uses the
  registries that the server synchronized. The server uses its own registries. A client that
  holds no such registry skips the existence check (ARG-RES-009).
- **Suggest:** the entries of the registry, with ARG-RES-002, and no tags. The source finds the
  registry as ARG-RES-007 states. A node with its own suggestion source uses that source.
- **Text of the value:** the identifier of the entry.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: as an
operator, send `time of minecraft:nope query time`. The reply has `argument.resource.not_found`
with `minecraft:nope` and `minecraft:world_clock`.

---

## 3. Errors

| Translation key | Arguments |
|-----------------|-----------|
| `argument.id.invalid` | none |
| `argument.dimension.invalid` | identifier |
| `argument.resource.not_found` | identifier, registry |
| `argument.resource_tag.not_found` | identifier, registry |

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: as an operator, send
`bossbar add a:b:c "X"`, `execute in minecraft:nope run say x`, `locate biome minecraft:nope`
and `locate biome #minecraft:nope`. The replies have the four keys of the table, in this order.
