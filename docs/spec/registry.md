# Registries and tags: behavioural specification

This document states what a server, a client, a data pack author or a save file
can observe of the registry and tag system. It does not prescribe an
architecture. Every rule is stated over data: files, keys, numeric ids, orderings,
errors and wire contents.

## 0. Conventions

### 0.1 Terms

- **Identifier**: a `namespace:path` string. Also called a key when it names an entry, and a tag id when it names a tag.
- **Registry**: a named, ordered set of entries. Each entry has a key and a numeric id. A registry is named by an identifier, for example `minecraft:worldgen/biome`.
- **Registry path**: the path part of a registry's identifier, for example `worldgen/biome`. Every registry at this version is in the `minecraft` namespace.
- **Static registry**: a registry whose entries are fixed by the game. A data pack cannot add, remove or reorder its entries. It can define tags for it.
- **Data-pack registry**: a registry whose entries are loaded from data packs.
- **Pack stack**: the enabled data packs in priority order. The first pack has the lowest priority and the last has the highest.
- **Winning file**: for a given resource path, the file in the highest-priority pack that provides that path and is not hidden by a filter (REG-PACK-004).
- **Tag**: a named, ordered list of entries of one registry, defined by tag files.
- **Stage**: a group of data-pack registries that load together (REG-SET-003).
- **Known pack**: a pack that both sides can identify by a `(namespace, id, version)` triple. When a pack is known to both sides, the server can leave out the data of the entries that pack supplied.
- **Registry data packet**: the configuration packet `minecraft:registry_data`.
- **Update tags packet**: `minecraft:update_tags`, sent in both the configuration and play states.

### 0.2 Byte order of strings

Every identifier is ASCII (REG-ID-001). "Lexicographic" in this document means
comparing strings byte by byte, where a proper prefix sorts before every
extension of it. The character order that matters is:

`-` (0x2D) < `.` (0x2E) < `/` (0x2F) < `0`–`9` < `_` (0x5F) < `a`–`z`

### 0.3 Provenance and confidence

- `black_box_confirmed`: shown by a game-produced artefact that is cited by path.
- `source_suggested_black_box_confirmed`: taken from the reference behaviour, and consistent with an artefact cited by path.
- `source_suggested`: taken from the reference behaviour, with no artefact yet. Confidence is at most medium, and a concrete experiment is attached.
- `documentation`: publicly documented player-facing behaviour.
- `design`: an mcrs choice where the documentation and the reference state nothing, or where mcrs selects a different behaviour. The rule states the reason.
- `unresolved`: not decided. It is collected in section 11.

### 0.4 Artefacts cited

- `data/minecraft/`: the game's built-in data pack, the `data/minecraft` tree of the client jar. The built-in feature packs are under `data/minecraft/datapacks/<id>/`, each with its own `pack.mcmeta`. `trade_rebalance` also has a `data/` tree; `minecart_improvements` and `redstone_experiments` contain only `pack.mcmeta` (REG-PACK-001 covers a pack without `data/`). The entry files of five registries are not available to the corpus (REG-ENTRY-007): `worldgen/biome`, `worldgen/noise`, `worldgen/density_function`, `worldgen/noise_settings` and `worldgen/template_pool`. For those registries, use `names.json` for entry names.
- The client jar: the game's own archive. It is cited only where the corpus leaves something out, by its internal path, for example `data/minecraft/worldgen/biome/plains.json`.
- `assets/mcrs/reports/registries.json`: the game's registry report. It lists every static registry, the numeric id of each entry, and the default entry where there is one.
- `assets/mcrs/reports/datapack.json`: the game's data pack structure report. For every registry it records `elements` (the registry is loaded from data packs), `tags` (it accepts tag files) and `stable`. For a data-pack registry, `stable: true` means it is reloadable (REG-SET-002). Every static registry is also marked `stable: true`; for them the flag carries no meaning here, since static registries have no entries to reload.
- `assets/mcrs/reports/packets.json`: the game's packet id report.
- `docs/spec/fixtures/registry/reconfiguration.jsonl`: what the vanilla client does after each later configuration phase. `tools/vanilla-server/experiments/reconfiguration/README.md` states its keys.
- `docs/spec/fixtures/registry/short-update-tags.json`: the tag names of the short update tags packet (REG-NET-013) for a server of release 26.4 with only the vanilla pack, per protocol and registry. For a protocol before 778, the names are those of the packet after the translation.
- `docs/spec/fixtures/registry/short-update-tags-scenes.jsonl`: what the vanilla client does with the short packet and with the full packet, and which forms of a set of entries the vanilla client and the vanilla server accept.
- `assets/mcrs/reports/names.json`: entry names and tag names per registry, listed from the client jar. Use it as test data only. It is not produced by the game.

### 0.5 ID prefixes

| Prefix | Subject |
|--------|---------|
| `REG-ID` | identifiers and their order |
| `REG-SET` | which registries exist, and how they are classified and staged |
| `REG-PACK` | data pack layout, the pack stack, overrides, filters |
| `REG-ENTRY` | entry files, keys, numeric ids |
| `REG-REF` | references between entries |
| `REG-ERR` | failure classification |
| `REG-TAG` | tag files, merging, resolution |
| `REG-NET` | what is sent to the client |
| `REG-RELOAD` | behaviour on `/reload` |
| `REG-SAVE` | what reaches disk |
| `REG-DEV` | intentional deviations |

### 0.6 Scope

In scope: which registries exist, how packs are stacked and filtered, how entry and
tag files become keys, numeric ids and tag members, how failures are classified and
reported, what the client receives, what a reload changes, and what reaches disk.

Out of scope, explicitly: the field schema of each individual registry. That covers
its fields, their types, defaults and numeric ranges, the NBT numeric type of each
field on the wire, and the exact shape of a registry's reduced network form
(REG-NET-005). This document states only the rules that are common to every registry
(REG-ENTRY-003) and which registries use a reduced network form. A per-registry
schema is a separate specification; none exists yet, and nothing here substitutes
for one.

### 0.7 Names that appear in this document

The document names data, never code. Names written in the game's own spelling are
allowed when they are data or protocol terms: NBT keys of the save (`DataVersion`,
`DataPacks`, `Enabled`, `Disabled`), protocol type names (`VarInt`), JSON field names
of pack files, packet names from `packets.json`, translation keys, and command-line
flags of the dedicated server (`--safeMode`).

---

## 1. Identifiers

### REG-ID-001: Identifier syntax (short form)

A namespace is a string over `[a-z0-9_.-]` and must not be exactly
`..`. A path is a string over `[a-z0-9_.-/]`. The textual form is
`namespace:path`, split at the first `:`. Where the text has no `:`, or the `:` is
its first character, the namespace is `minecraft`. A string with any other
character, including a second `:`, is not a valid identifier.

The following cases are decided:

| Text | Valid? | Identifier |
|------|--------|------------|
| `minecraft:` | yes | namespace `minecraft`, empty path |
| `:x` | yes | `minecraft:x` |
| `a:b:c` | no | the second `:` is not a path character |
| `.:x` | yes | namespace `.` |
| `..:x` | no | the namespace `..` is excluded |
| `t:a/./b`, `t:a/../b` | yes | `.` and `..` segments are ordinary path text and are not normalised |
| `t:A` | no | uppercase |

The identifier itself has no length limit. Where an identifier travels on the wire it
is a protocol string and so holds at most 32 767 characters (REG-NET-010).

Provenance: `documentation` for the character sets. `source_suggested` for the
table and the length rule. Confidence: medium. Experiment: in a pack, give an
enchantment `"exclusive_set": ":sharpness"` and another `"exclusive_set":
"a:b:c"`. The first loads as a reference to `minecraft:sharpness`; the second
fails the load as an invalid identifier.

### REG-ID-002: Total order of identifiers

- **Inputs:** two identifiers `a = (na, pa)` and `b = (nb, pb)`.
- **Behavior:** `a < b` if and only if `pa <lex pb`, or `pa = pb` and `na <lex nb`. The path is compared first and the namespace second. `<lex` is the byte order of §0.2.
- **Postconditions:** this is a strict total order on valid identifiers.
- **Edge cases:**

| a | b | Order | Reason |
|---|---|-------|--------|
| `z:a` | `a:b` | `z:a` first | paths `a` < `b`; the namespace is not consulted |
| `a:x` | `b:x` | `a:x` first | paths equal, so the namespaces decide |
| `m:a` | `m:a_b` | `m:a` first | prefix |
| `m:a/b` | `m:a_b` | `m:a/b` first | `/` < `_` |

- **Invariants:**
  - REG-ENTRY-004 applies this order to the file identifier of each entry, `(<R path>/<p>.json, namespace)`, not to the bare key `(p, namespace)`. The two orders differ when a path contains `-` or `.` (see the table there).
  - REG-ERR-002 orders the entries of an error report by this order applied to the bare entry key.
  - REG-TAG-007 uses this order applied to tag ids for its local tie-break.
- **Conformance tests:** a pack adds four damage type files, `a:b`, `z:a`, `a:a` and `b:a`, each missing its required `message_id`. The crash summary of the failed start (REG-ERR-002) lists them in the order `a:a`, `b:a`, `z:a`, `a:b`.

Provenance: `source_suggested`. Confidence: medium. Experiment: the conformance
test above, read from the crash summary of a vanilla dedicated server.

---

## 2. The set of registries

### REG-SET-001: Static registries and their numeric ids

- **Inputs:** none. This data is fixed by the game.
- **Relevant state:** `assets/mcrs/reports/registries.json`, which lists the static registries. For each one it gives the registry's own `protocol_id`, an `entries` map from key to `protocol_id`, and, where present, a `default` key.
- **Behavior:**
  - The static registries are exactly the registries in `registries.json`. They are also exactly the registries with `"elements": false` in `datapack.json`.
  - The numeric id of an entry of a static registry is the `protocol_id` given by the report. For each registry these ids form the gapless range `0..n-1`.
  - The numeric ids do not depend on the enabled data packs, on the enabled features, or on the session.
- **Postconditions:** a data pack's contents cannot change any static registry's entry set or numeric ids.
- **Edge cases:**
  - An entry that is gated behind a disabled feature keeps its id. The report lists all entries.
  - A file placed under `data/<ns>/<static registry path>/` is not read as an entry (REG-PACK-001).
  - The registries `dispense_behavior_type` and `command_suggestion_type` are static registries of this rule. DSP-DAT-002 of `dispenser.md` states the first one, and CMDP-ARG-002 of `commands-packet.md` states the second one.
- **Invariants:** these ids appear on the wire wherever a static registry entry is encoded by id, and in the update tags packet (REG-NET-008).
- **Conformance tests:**
  - **Initial state:** the report.
  - **Input:** look up `minecraft:block` → `minecraft:air`.
  - **Expected:** the id the report gives. The registry's `default` is `minecraft:air`.
  - **Further check:** for every registry, the sorted ids equal `0..n-1`.

Provenance: `black_box_confirmed` (`assets/mcrs/reports/registries.json`;
`assets/mcrs/reports/datapack.json`, where the registries with
`elements: false` are the same set). Confidence: high.

### REG-SET-002: Data-pack registries and their reloadability

- **Inputs:** `assets/mcrs/reports/datapack.json`.
- **Behavior:**
  - The data-pack registries are exactly the registries with `"elements": true`. The report lists them.
  - Every registry, static or data-pack, accepts tag files (`"tags": true`).
  - A data-pack registry with `"stable": true` is reloadable: `/reload` re-reads its entries (REG-RELOAD-001). They are 8: `advancement`, `context_float_provider`, `context_int_provider`, `item_modifier`, `loot_table`, `predicate`, `recipe`, `slot_source`.
  - The other data-pack registries are read only when the server starts.
- **Local rule: registries that the world generation plugin declares.** This implementation declares the static registries of world generation in the world generation plugin. The plugin also declares the values of the data-pack registries that only world generation reads. Without the plugin, these static registries are not declared, and these data-pack registries hold the names of their entries only. A declaration of a plugin replaces the declaration of the same key that the implementation makes. The game declares every registry.
- **Edge cases:**
  - `minecraft:dimension` is a data-pack registry. The game ships no files for it, and its default entries come from world presets (see `names.json`). A data pack may still add files under `data/<ns>/dimension/`.
  - The `others` section of the report (`function`, `structure`) describes pack content that is not a registry. It is out of scope.
- **Invariants:** a new registry in a future version shows up in the report. Classify registries from the report, not from a hand-written list.
- **Conformance tests:**
  - **Input:** count the `elements: true` registries in `datapack.json`.
  - **Expected:** the registries that the report lists, of which 8 have `stable: true`.

Provenance: `black_box_confirmed` (`assets/mcrs/reports/datapack.json`).
Confidence: high.

### REG-SET-003: Load stages and reference visibility

- **Inputs:** the classification from REG-SET-002.
- **Behavior:** registries load in four stages, in this order:

| Stage | Registries |
|-------|-----------|
| 0 | tags of all static registries (no entries) |
| 1 (world) | every `stable: false` data-pack registry except `minecraft:dimension` |
| 2 (dimension) | `minecraft:dimension` |
| 3 (reloadable) | every `stable: true` data-pack registry |

  - An entry in stage *k* can reference entries and tags of registries in stages 0..*k* (REG-REF-002).
  - Within one stage there is no ordering between files or between registries. An entry can reference an entry of the same stage that is defined in any file, in any registry of that stage, including its own registry.
  - Static registry tags (stage 0) are complete before stage 1 starts. A stage 1 entry that references a static tag sees that tag fully resolved.
- **Ordering constraints:**
  - Stage 0 comes before stage 1. Otherwise an entry that references an item or block tag would find the tag missing, and loading would fail.
  - Stage 1 comes before stage 2, because a dimension references a dimension type and the world generation registries.
  - Stage 2 comes before stage 3, because the reloadable registries can reference anything below them.
- **Postconditions:** a failure in any stage aborts the whole load (REG-ERR-001).
- **Edge cases:** a reference from a stage *k* entry to a registry of a later stage is not resolved at load time. A field that holds only a key keeps it unchecked; a field that takes a reference or an inline value accepts only the inline form. REG-REF-002 lists the vanilla fields of each kind.
- **Conformance tests:**
  - **Initial state:** a pack defines a damage type `t:a` whose fields are valid.
  - **Input:** a second stage 1 file, an enchantment, references `#t:my_damage_tag`, and `t:my_damage_tag` is defined in `tags/damage_type/`.
  - **Expected:** loading succeeds, whatever the alphabetical position of the files.
  - **Failing twin:** the same pack without `tags/damage_type/my_damage_tag.json`. Expected: startup fails, and the report names `minecraft:enchantment` and the tag `t:my_damage_tag`. Without this case, a loader that never checks same-stage references would also pass the first one.
- **Experiment:** use one data pack with an enchantment `t:e` whose `supported_items` is `#t:my_items`, an item tag defined only in the same pack. The server starts. Then remove the item tag file. The server refuses to start, and the report names `minecraft:enchantment/t:e` and the missing tag.

Provenance: `source_suggested`. Confidence: medium.

### REG-SET-004: Registries that must not be empty

- **Inputs:** the entry set of each data-pack registry after loading.
- **Behavior:** if any of these registries has zero entries, the load fails:
  - `wolf_variant`, `wolf_sound_variant`
  - `pig_variant`, `pig_sound_variant`
  - `frog_variant`
  - `cat_variant`, `cat_sound_variant`
  - `cow_variant`, `cow_sound_variant`
  - `chicken_variant`, `chicken_sound_variant`
  - `zombie_nautilus_variant`
  - `painting_variant`

  The client enforces the same rule when it loads the registries it receives (REG-NET-007).
- **Ordering constraints:** this check runs only after every registry of the stage has loaded without an entry, reference or tag error. When such an error exists, the report holds those errors and not the emptiness error.
- **Edge cases:** a data pack can only empty one of these by hiding every file with a filter (REG-PACK-004).
- **Experiment:** add a pack whose `pack.mcmeta` filter blocks `{"path": "^(tags/)?painting_variant/"}`. Expected: startup fails, and the report names `minecraft:painting_variant` as a registry that must be non-empty. A filter of only `^painting_variant/` leaves `tags/painting_variant/placeable.json` naming 47 absent required entries; the report then shows those unresolved keys instead (see the ordering constraint).

Provenance: `source_suggested`. Confidence: medium.

### REG-SET-005: Registry-wide validation (short form)

After every entry of the registry loads, two registries are checked as a whole:

- `minecraft:timeline`: one world clock cannot have the same time-marker id defined by two timelines.
- `minecraft:worldgen/biome`: a check on the in-chunk placement range of placed features. It belongs to the world generation specification.

A failure is a load failure (REG-ERR-001).

Provenance: `source_suggested`. Confidence: medium. Experiment: copy a vanilla
timeline under a new key in a data pack, so that two timelines declare the same
marker on the same clock. Expected: startup fails, and the error names the
marker and the clock.

---

## 3. Data packs

### REG-PACK-001: File layout

- **Inputs:** a data pack: a directory or a zip that holds a `pack.mcmeta` (REG-PACK-005). The pack's content files are under `data/`.
- **Behavior:**

| Content | Path inside the pack | Identity |
|---------|----------------------|----------|
| entry of data-pack registry R | `data/<ns>/<registry path of R>/<p>.json` | key `<ns>:<p>` |
| tag of any registry R | `data/<ns>/tags/<registry path of R>/<p>.json` | tag `#<ns>:<p>` |

  - `<p>` may contain `/`. Subdirectories become path segments.
  - The registry path can itself contain `/`, for example `worldgen/biome`. The registry's namespace is not part of the directory, whatever it is: a registry `m:things` reads `data/<ns>/things/` and `data/<ns>/tags/things/`. Two registries whose keys share a path, such as `minecraft:things` and `m:things`, would read the same files; this implementation refuses such a set of declarations at load.
  - Files that do not end in `.json` are ignored.
  - A file is ignored, with a log line, when the namespace directory name or the file's relative path is not a valid identifier (REG-ID-001). One example is an uppercase letter. The line names the namespace and the path. A directory pack logs it as an error and a zip pack as a warning; either way loading continues.
  - The `.json` test is case-sensitive. A file ending in `.JSON` is not read; its name is also not a valid identifier, so it is ignored with the log line above.
  - Files under the directory of a static registry (`data/<ns>/block/…`) are not entries. Directories that match no registry are ignored.
  - The tag directory is the registry path in the singular form that the registry has, for example `tags/block`, `tags/item`, `tags/worldgen/biome`. A plural directory such as `tags/blocks` is not read.
  - `data/<ns>/tags/function/` holds function tags. Functions are not a registry (REG-SET-002); function tags belong to the function subsystem and are out of scope here.
- **Edge cases:**
  - Two registries whose directories nest do not exist at this version.
  - `data/<ns>/structure/` holds structure templates. It is not the `worldgen/structure` registry.
  - A pack with no `data/` directory is valid. It contributes no entry and no tag, takes its place in the stack (REG-PACK-002) and, if it has a known-pack identity, is still offered (REG-NET-002). Fixtures: `data/minecraft/datapacks/minecart_improvements/` and `data/minecraft/datapacks/redstone_experiments/` hold only `pack.mcmeta`.
  - A file named exactly `.json` directly in a registry directory gives the key `<ns>:` with an empty path, which is a valid identifier (REG-ID-001).
  - In a zip pack, entry names are not normalised, so a name with a `..` segment keeps it in the key. A directory pack cannot produce such a name.
- **Conformance tests:**
  - `data/minecraft/loot_table/blocks/` holds entries keyed `minecraft:blocks/<name>`.
  - `data/minecraft/tags/block/mineable/` holds tags `#minecraft:mineable/<name>`.
  - `data/minecraft/worldgen/placed_feature/` is the registry `minecraft:worldgen/placed_feature`.

Provenance: `source_suggested_black_box_confirmed` (the vanilla data loads with
these paths, see REG-ENTRY-001). Confidence: high for the layout table. The log
lines, the `.JSON`, empty-path and zip `..` cases are `source_suggested`, confidence
medium. Experiment: a world pack directory with `data/t/damage_type/Bad.json` and
`data/t/damage_type/.json` (a copy of `arrow.json`), started once as a directory and
once zipped. Expected: `Bad.json` is skipped with a log line naming `t` and the path
(error level for the directory, warning for the zip), and `t:` appears in the
`minecraft:damage_type` registry data packet.

### REG-PACK-002: The pack stack

- **Inputs:** the `DataPacks` compound of `level.dat` (REG-SAVE-001), the available packs, the command line.
- **Relevant state:** the available packs:
  - `vanilla`: the built-in pack.
  - The built-in feature packs: their ids are the directory names under `data/minecraft/datapacks/`, which are `minecart_improvements`, `redstone_experiments` and `trade_rebalance`.
  - World packs: each directory or zip in the world's `datapacks/` folder, with the id `file/<file name>`. The file name is kept whole, so a directory `a` is `file/a` and a zip `a.zip` is `file/a.zip`. A directory is a pack only if it holds a `pack.mcmeta` file; any file whose name ends in `.zip` is a candidate and is dropped later if its `pack.mcmeta` is missing (REG-PACK-005). Other entries of the folder are ignored with an informational log line.
  - There are no other kinds. The game's dedicated server has exactly these three pack sources; only world packs lack a known-pack identity (REG-NET-002). No pack is required or pinned to a position, so nothing reorders the stack after it is built.
- **Behavior:**
  - The pack stack is the `Enabled` list in its stored order, after removing ids that are not available. Each removal is logged as a missing data pack.
  - A pack's format range (REG-PACK-005) plays no part in building the stack on a dedicated server. A pack whose range excludes the current data pack format (REG-PACK-005) is selected and loaded like any other.
  - Index 0 has the lowest priority.
  - An available pack is appended to the end of the stack, and the server logs that it was found, when all of these hold:
    - its id is in neither `Enabled` nor `Disabled`;
    - it is a world pack or `vanilla`, not a feature pack;
    - the features it requests are allowed.

    Packs that qualify are appended in ascending order of pack id.
  - A selected pack that requests a feature the world does not enable is removed from the stack, with a warning. A new pack that would be appended but requests such a feature is not appended, with an informational log line naming the missing features. When the world is being created, every feature is allowed.
  - Both feature checks apply only to packs not listed in `Disabled`.
  - If the stack ends up empty, it becomes `["vanilla"]`, with a log line.
  - With `--safeMode`, the stack is `["vanilla"]`.
  - Feature packs are enabled explicitly. A world created with a feature turned on enables the feature pack. When an existing world's `enabled_features` names a feature that no selected pack provides, every feature pack whose requested features are all in `enabled_features` is appended, with a log line.
  - The world's resulting enabled features are the union of the features requested by the packs in the stack and those already stored for the world.
- **Local rule: embedded packs.** This implementation lets a plugin ship a pack in its binary, under an id that the plugin gives. An embedded pack is available as a built-in pack and is enabled by default. In the stack, it is above `vanilla` and below every world pack, in the order that the plugins add the embedded packs. It has no known-pack identity, so its entries are always sent with their data (REG-ENTRY-006, REG-NET-005). Its files and built entries (REG-ENTRY-007) take part in override, filtering and ordering as the files of any other pack do. The game has no embedded packs.
- **Postconditions:**
  - The stack's order decides every override (REG-PACK-003) and every tag merge (REG-TAG-003).
  - The stack, its pack ids and each pack's known-pack identity are fixed for the server session as far as stage 1 and 2 registries are concerned (REG-RELOAD-001). A later `/datapack enable` or `disable` changes the selection recorded in `level.dat` and the stack used for the tags of every registry and for stage 3 entries (REG-RELOAD-001).
- **Conformance tests:**
  - **Initial state:** `Enabled: ["vanilla", "file/b"]`, and a new folder `a` appears.
  - **Expected:** the stack is `["vanilla", "file/b", "file/a"]`, and `file/a` overrides `file/b`.
  - **Second case:** `Enabled: ["vanilla", "file/a", "file/b"]`, with both packs defining `minecraft:damage_type/x.json`. Expected: `file/b`'s file wins.
  - **Zip case:** `Enabled: ["vanilla"]`, and the folder holds a directory `b` and a zip `a.zip`. Expected: the stack is `["vanilla", "file/a.zip", "file/b"]`.

Provenance: `source_suggested`. Confidence: medium. Experiment: start a world
with two world packs that each define `data/t/damage_type/x.json` with a
different `message_id`. Kill a player with `/damage` using `t:x`, and see which
death message prints. Then swap their order in `Enabled` and repeat.

### REG-PACK-003: Entry override

- **Inputs:** files at the same resource path in several packs of the stack.
- **Behavior:**
  - The entry with key K in registry R is decoded from the winning file for `data/<ns>/<R path>/<p>.json` and from no other file.
  - Fields are not merged across packs. An overriding file replaces the lower file completely.
  - The entry set of R is the union, over all packs, of the paths that are present and not hidden.
- **Postconditions:**
  - A data pack can add or replace entries. It cannot delete an entry except with a filter (REG-PACK-004).
  - The entry's source pack is the pack of the winning file. REG-NET-005 depends on this.
- **Edge cases:**
  - A higher-priority file that does not parse does not fall back to the lower file. The entry fails (REG-ERR-001).
  - Identical files in two packs still have exactly one source: the higher pack.
- **Conformance tests:**
  - **Fixture:** `data/minecraft/datapacks/trade_rebalance/data/minecraft/loot_table/chests/ancient_city.json` replaces `data/minecraft/loot_table/chests/ancient_city.json` when `trade_rebalance` sits above `vanilla`.
  - **Expected:** `minecraft:chests/ancient_city` has the contents of the feature pack's file only.
  - **Second fixture:** `villager_trade/librarian/2/book_emerald.json` exists in both.
- **Experiment:** enable `trade_rebalance` on a fresh world. Generate loot with `/loot spawn ~ ~ ~ loot minecraft:chests/ancient_city` many times. Only the pools of the feature pack's file appear.

Provenance: `source_suggested`. Confidence: medium.

### REG-PACK-004: Pack filters

- **Inputs:** an optional `filter` section in a pack's `pack.mcmeta`: `{"filter": {"block": [{"namespace": <regex>?, "path": <regex>?}, ...]}}`.
- **Relevant state:** the pack stack. The filter of pack P affects only packs below P.
- **Behavior:**
  - A missing `namespace` or `path` matches anything. A field with the value `null` is a missing field.
  - The patterns use the regular-expression syntax of the Java platform's standard library, with default flags. That syntax includes backreferences (`\1`), look-ahead and look-behind (`(?=…)`, `(?<=…)`), possessive quantifiers (`a*+`), atomic groups (`(?>…)`) and inline flags (`(?i)`). A conforming implementation accepts every pattern that syntax accepts and matches it the same way. A pattern it cannot evaluate faithfully must be treated as an invalid pattern (next rule), never matched approximately.
  - When any pattern of the section does not compile, or the `filter` section is malformed, the pack's whole filter is ignored: an error naming the pack is logged, the pack still loads, and it hides nothing. The section is read only when the stack's files are assembled, not when packs are discovered, so a broken filter never removes the pack from the available list. A malformed section includes `null`, a section without `block`, `block` with the value `null`, and a `null` in the list `block`.
  - A regex matches when it matches any substring. It is not anchored.
  - The path tested is the file path inside the namespace, including directories and the extension, for example `worldgen/biome/plains.json` or `tags/block/logs.json`.
  - A file at `(ns, path)` in a pack below P is hidden when both of these hold:
    - some block pattern's `namespace` matches `ns`;
    - some block pattern's `path` matches `path`.

    The two can be different patterns. For example, `[{"namespace":"a"},{"path":"x"}]` hides every file in every namespace, because the second pattern's namespace matches anything and the first pattern's path matches anything.
  - P's own files and the files of packs above P are never hidden by P's filter.
  - A hidden entry file does not exist for loading. If no visible file remains, the entry does not exist.
  - Hidden tag files contribute nothing to the tag (REG-TAG-003).
- **Edge cases:** a filter can empty a registry. That fails for the registries in REG-SET-004.
- **Conformance tests:**
  - **Initial state:** the stack is `[vanilla, file/a, file/b]`. `file/a` adds `data/t/damage_type/x.json` and `data/t/damage_type/y.json`. `file/b` has the filter `{"block":[{"namespace":"^t$","path":"^damage_type/x\\.json$"}]}` and ships its own `data/t/damage_type/z.json`.
  - **Expected:** `minecraft:damage_type` contains `t:y` and `t:z` but not `t:x`.
  - **Invalid pattern:** the same stack, with `file/b`'s filter `{"block":[{"path":"("}]}`. Expected: an error naming `file/b` is logged, and `minecraft:damage_type` contains `t:x`, `t:y` and `t:z`.
- **Experiment:** use a pack with filter `{"block":[{"path":"cat_variant/black"}]}`. The vanilla `cat_variant/all_black.json` is not hidden, because `cat_variant/black` does not occur in `cat_variant/all_black.json`. `cat_variant/black.json` is hidden. No vanilla tag names `minecraft:black` in `cat_variant` (there are no `cat_variant` tags at this version), so stage 1 loads. The advancement `minecraft:husbandry/complete_catalogue` names the cat variant `minecraft:black` in a criterion; that reference goes to an earlier stage, so the advancement fails to decode and startup fails, naming `minecraft:advancement` and `minecraft:husbandry/complete_catalogue` (REG-REF-002, REG-ERR-001). That is the first expected outcome. (`husbandry/whole_pack.json` also names `minecraft:black`, but as a wolf variant, which the filter does not touch.) Then add a second block entry `{"path":"advancement/husbandry/complete_catalogue"}` to the filter. The server starts; count the `minecraft:cat_variant` entries in a capture of the registry data packet: 10 instead of 11 (`names.json` lists 11). See OQ-07.
- **Experiment (dialect):** the stack `[vanilla, file/a, file/b]`; `file/a` adds `t:damage_type/arrow2.json` and `t:damage_type/x.json`; `file/b` has the filter `{"block":[{"namespace":"^t$","path":"^damage_type/(?!arrow)"}]}`. Expected: `t:arrow2` remains and `t:x` is hidden. A regex engine without look-ahead cannot express this filter.

Provenance: `source_suggested`, except the outcome of a malformed section and of a `null`
(`source_suggested_black_box_confirmed`, RPL-EXP-08 of `resource-pack-layers.md`, step 22, for both
pack types). Confidence: high for that part, medium for the others (low for the cross-pattern
case; see OQ-07).

### REG-PACK-005: `pack.mcmeta`

- **Inputs:** the `pack.mcmeta` file at the root of a pack, parsed as strict JSON (REG-ENTRY-002). Its root must be an object.
- **Relevant state:** the current data pack format. Its major is `data_major` and its minor is `data_minor` of `assets/minecraft/version.json`. This specification states no number for it.
- **Constants:** the last legacy format is 81 for a data pack and 64 for a resource pack (RPL-FMT-001 of `resource-pack-layers.md`). A range is legacy when the major of its lowest format is at or below the last legacy format. The other rules for the format fields are the same for both pack types.
- **Preconditions:** the pack was found as a directory holding `pack.mcmeta` or as a `.zip` file (REG-PACK-002).
- **Behavior:**
  - **`pack` section** (required):

| Field | Type | Required | Meaning |
|-------|------|----------|---------|
| `description` | text component | yes | shown in pack lists |
| `min_format` | integer `M`, or array `[M]` or `[M, m]` | with `max_format` | lowest supported format; a missing minor is 0 |
| `max_format` | same shapes | with `min_format` | highest supported format; a missing minor means every minor |
| `pack_format` | integer | for a legacy range | one major of the range; format rules 3 to 7 |
| `supported_formats` | integer, `[min, max]` or `{"min_inclusive", "max_inclusive"}` | for a legacy range, except with `pack_format` alone | the majors of the range; format rules 3 to 7 |

  - **Format rules of the `pack` section:**
    1. `min_format` and `max_format` must both be present or both be absent. `min_format` must not exceed `max_format`.
    2. At least one format field must be present. Each format field must have a type of the table, and a range must not have its bounds in reverse order.
    3. When `min_format` and `max_format` are absent, `supported_formats` states the range. When it is absent too, `pack_format` alone states the range. Such a range must not go above the last legacy format.
    4. When the range is not legacy, `supported_formats` must be absent. `pack_format` can be present.
    5. When `min_format` and `max_format` state a legacy range, `supported_formats` and `pack_format` must be present. When only `supported_formats` states the range, `pack_format` must be present.
    6. When `min_format` and `supported_formats` are both present, the lower bound of `supported_formats` must be the major of `min_format`. Its upper bound must be the major of `max_format` or the last legacy format.
    7. When `pack_format` is present with another format field, it must lie within the majors of the range, and it must be 15 or more. The lowest format of the range can be below 15. A pack with `pack_format` alone has no such minimum.
  - **Outcome of the `pack` section:**

| Situation | Outcome |
|-----------|---------|
| `pack.mcmeta` missing, directory pack | not a pack; informational log line, ignored |
| `pack.mcmeta` missing, zip pack | pack not available; warning naming the pack |
| not valid JSON, or root not an object | pack not available; warning naming the pack |
| valid JSON without `pack` | pack not available; warning naming the pack |
| `pack` present but its format fields break a format rule | pack available, with only its `description` read and its compatibility unknown; a warning is logged |
| `description` itself invalid | pack not available; warning naming the pack |

  - **A format field with the value `null`:** `min_format`, `max_format`, `pack_format`, `supported_formats` and `formats` with the value `null` are absent fields. The format rules then apply as for an absent field. A `null` inside an array is a value of a wrong type. A required field (`description`, `directory`), or the section `pack`, `overlays` or `features`, with the value `null` is malformed. The pack is then not available. The section `filter` with the value `null` is also malformed, but the pack stays available without a filter (REG-PACK-004).
  - **Compatibility:** formats compare by major, then minor. A pack whose `max_format` is below the current format is too old; one whose `min_format` is above it is too new; otherwise it is compatible. A dedicated server does not act on this: an incompatible pack is listed, appended and loaded like a compatible one (REG-PACK-002).
  - **`features` section** (optional): `{"enabled": [<feature id>...]}`, the features the pack requests (REG-PACK-002). A feature id the game does not know makes the pack unavailable, with a warning naming the pack. A malformed section has the same outcome. This includes `null`, a section without `enabled`, and `enabled` with the value `null`. An empty list `enabled` is valid.
  - **`filter` section** (optional): REG-PACK-004.
  - **`overlays` section** (optional): `{"entries": [{"directory": <name>, "min_format": …, "max_format": …}, ...]}`, where `<name>` has one or more characters of `[-_a-zA-Z0-9.]`. The empty name and the name `..` are not valid (REG-DEV-001). An entry can also have `formats`, with the type of `supported_formats`. Every entry whose range contains the current format is applied: its directory, at the pack root, is read as an additional root of the same pack, so its content files are under `<name>/data/`. Within the pack, the last applicable entry in the list has the highest priority. The earlier applicable entries follow in reverse list order, and the base `data/` tree is last. Metadata, including `filter`, is read only from the pack's own `pack.mcmeta`, never from an overlay.
  - **Format rules of the `overlays` section:** format rules 1, 2, 3 and 6 of the `pack` section apply to each entry, with `formats` in place of `supported_formats`. An entry has no `pack_format`, and that field is ignored. These rules apply to the list:
    1. When the range of one entry is legacy, each entry must have `formats`. This includes an entry whose own range is not legacy.
    2. When no entry has a legacy range, no entry can have `formats`.
    3. No format rule applies to an entry without `min_format`, `max_format` and `formats`.
  - **Outcome of the `overlays` section:**

| Situation | Outcome |
|-----------|---------|
| an entry without `min_format`, `max_format` and `formats`, but with a valid `directory` | only that entry is skipped, with a warning; the pack and the other entries stay |
| an entry breaks a format rule, also when its range does not contain the current format | pack not available; warning naming the pack |
| `directory` absent or not a valid name, also in an entry without a format field | pack not available; warning naming the pack |
| the section is malformed in another way | pack not available; warning naming the pack |

  - Fields that the game does not name are ignored, in every section (REG-ENTRY-003).
- **Ordering constraints:** `pack.mcmeta` is read when packs are discovered, before the stack is built; the `filter` section is read later, when the stack's files are assembled (REG-PACK-004).
- **Numeric semantics:** a format is a pair (major, minor) of non-negative integers; a bare integer `M` is `(M, 0)` as a minimum and `(M, every minor)` as a maximum.
- **Postconditions:** a pack that is not available cannot be in the stack. If `level.dat` lists it in `Enabled`, it is dropped as a missing pack (REG-PACK-002).
- **Edge cases:**
  - The built-in `vanilla` pack has no `pack.mcmeta` of its own; it behaves as one that declares the default features and no filter or overlays. Its format range is the current major, from minor 0 to every minor.
  - The overlay name `.` is valid. It reads the base tree of the pack again, so it changes no file.
  - The shipped feature packs declare the current data major, `data_major`, as `min_format` and as `max_format`. Each pack declares one feature (`data/minecraft/datapacks/*/pack.mcmeta`).
- **Invariants:** whether a pack is available depends only on its own `pack.mcmeta`, never on other packs or on the world.
- **Conformance tests:** `D` is `data_major` of `assets/minecraft/version.json`.
  - A world pack with `{"pack":{"description":"x","min_format":[100],"max_format":[110]}}` is available and loads, although it is too old.
  - A world pack with `{"pack":{"description":"x","min_format":[D,0]}}` (no `max_format`) is available, and a warning is logged.
  - A world pack with `{"pack":{"description":"x","min_format":D,"max_format":D},"features":{"enabled":["t:none"]}}` is not available.
  - A world pack with `{"pack":{"description":"x","min_format":14,"max_format":D,"supported_formats":[14,81],"pack_format":15}}` is compatible. With `"pack_format":14`, its compatibility is unknown.
  - A compatible world pack whose `overlays` lists `{"directory":"q","formats":[15,81]}` and `{"directory":"o","min_format":D,"max_format":D}` is not available. With `"formats":D` in the second entry, the pack is available and `o` is applied.
  - A world pack whose `overlays` lists `{"directory":"o","min_format":D,"max_format":D}`, and that ships `o/data/t/damage_type/x.json` and `data/t/damage_type/x.json`: the entry `t:x` is decoded from the overlay's file. With the `directory` `""` or `".."`, the pack is not available.

Provenance: `source_suggested`, except the shipped feature pack fields
(`black_box_confirmed`, `data/minecraft/datapacks/*/pack.mcmeta`), and the format rules, the
compatibility, the outcomes of the sections `pack` and `overlays`, and a malformed `features`
(`source_suggested_black_box_confirmed`, RPL-EXP-08 of `resource-pack-layers.md`), and the name `..`
(`design`, REG-DEV-001). Kind: semantic, and deviation for the name `..`.
Confidence: high for the confirmed parts, medium for the others. Experiment: the conformance
tests above on a vanilla dedicated server, checking the server log and, for the overlay case, the `message_id` of `t:x` in a
registry data packet captured with an empty negotiated set.

---

## 4. Entries

### REG-ENTRY-001: Key from file path

- **Inputs:** a winning file at `data/<ns>/<R path>/<p>.json`.
- **Behavior:** the entry key is `<ns>:<p>`. `<p>` keeps its `/` separators and loses the `.json` suffix.
- **Conformance tests (shipped data):**
  - `data/minecraft/advancement/adventure/arbalistic.json` names its parent as `minecraft:adventure/ol_betsy`, and `data/minecraft/advancement/adventure/ol_betsy.json` exists.
  - Enchantments in `data/minecraft/enchantment/` name `#minecraft:enchantable/armor`, which is the file `data/minecraft/tags/item/enchantable/armor.json`.
  - The enchantment's tag reference must resolve for vanilla to load (REG-REF-002). The advancement's `parent` is a plain identifier, not a checked reference: an advancement whose parent does not exist still loads as an entry, but it and every advancement below it are left out of the advancement tree, and an error listing them is logged. The load does not fail.

Provenance: `source_suggested_black_box_confirmed`. Confidence: high for the key
rule; medium for the missing-parent outcome, which is `source_suggested`.
Experiment: a pack with `advancement/t/orphan.json` whose `parent` is `t:none`
and `advancement/t/child.json` whose parent is `t:orphan`. Expected: the server
starts, an error naming both is logged, and a client's advancement screen shows
neither, even after `/advancement grant @s only t:child`.

### REG-ENTRY-002: JSON strictness (short form)

Entry files and tag files are parsed as strict JSON. Each of the following makes
the file malformed:

- comments;
- single-quoted strings;
- unquoted names;
- trailing commas;
- non-finite numbers (`NaN`, `Infinity`);
- unquoted values, and the literals `true`, `false`, `null` in any other case (`TRUE`);
- an unescaped control character (U+0000 to U+001F) inside a string;
- `;` between members, or `=` in place of `:`;
- any content after the top-level value.

Bytes and text:

- The file is decoded as UTF-8. A byte sequence that is not valid UTF-8 is replaced by U+FFFD and is not an error by itself; the file then fails only if the replacement breaks the JSON or the field's value.
- One U+FEFF (byte-order mark) at the very start of the file is skipped. A U+FEFF anywhere else is a syntax error.
- An empty file, or one holding only whitespace, is not malformed JSON; it reads as an absent value, which then fails to decode as an entry (REG-ENTRY-003) or as a tag file (REG-TAG-004).

Provenance: `source_suggested`. Confidence: medium. Experiment: add `// x` to a
copy of a vanilla damage type in a pack. Expected: startup fails, naming that
entry. For tags, expected: the tag file is skipped (REG-TAG-004). Repeat with a
leading byte-order mark (expected: loads) and with a lone `0xFF` byte inside the
`message_id` string (expected: loads, and the registry data packet carries U+FFFD
in that string).

A repeated key inside one JSON object is not malformed; REG-ENTRY-008 states what
it means.

### REG-ENTRY-003: Field decoding (short form)

The schema of each registry, meaning its fields, types, defaults and numeric
ranges, is out of scope (§0.6). The following holds for every registry:

- A missing required field, a value of the wrong type, a value out of range, or a string that is not a valid identifier where one is required is an entry error (REG-ERR-001). A lenient field is different: a value that is not valid there reads as the default. `registry-fields.md` marks each lenient field, for example the `properties` of a block state (REG-FLD-303).
- Fields that the schema does not name are ignored, at any depth of the entry, in every data-pack registry. The list below states the exceptions. An ignored field is not an error and not a warning, and it does not reach the network form or any other output. This is the game's behaviour and the rule this specification adopts.
- The value of an ignored field has no effect. It can be `null`, or a list or an object that contains `null` (REG-FLD-011). The limit of the nesting depth of the file is the one exception: it applies before the decode, also to an ignored value (REG-FLD-010).
- This rule applies to each entry type of a data pack. Examples are a dimension type, a world preset, a dialog, a recipe and the `display` of an advancement. It applies also to each registry of `worldgen/`, with the exceptions below.

**Exceptions.** In three places, the decode does not ignore an unknown key:

1. A **vertical anchor** has exactly one key. A second key is an entry error (REG-FLD-336).
2. A **map object** has keys that are data, not names of fields. The rule of the map states the valid keys and the valid values. A value that is not valid is an entry error. A key that is not a valid key of the map is also an entry error. The objects of the table below are map objects.
3. **Raw NBT data**, for example the item component `custom_data` and the entity data of a spawner entry, keeps each field (REG-FLD-005).

| Map object | Keys |
|------------|------|
| `attributes` of a dimension type and of a biome | environment attribute ids |
| `tracks` of a timeline | environment attribute ids |
| `time_markers` of a timeline | identifiers; each identifier is valid |
| the maps of mob spawns and spawn costs of a biome | mob categories and entity type ids |
| `spawn_overrides` of a structure | mob categories |
| each element of `spawn_target` of the noise settings | density function ids |
| `dimensions` of a world preset | dimension ids; each key is one more dimension |
| `effects` of an enchantment | enchantment effect component ids (REG-FLD-351) |
| an entity predicate, at its top level | REG-FLD-006 |
| `components` and `predicates` of an item | component ids and component predicate ids |
| the state properties of a block predicate or of a fluid predicate | property names |
| `effects` of a mob effect predicate, `enchantments` of `set_enchantments` | mob effect ids, enchantment ids |
| `criteria` of an advancement, `key` of a shaped recipe | names and symbols that the file selects |
| `shapes` of the firework star recipe | firework shape names |

The object `properties` of a block state is not a map object. An unknown property there is
ignored (REG-FLD-303).

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: in a pack, copy
`damage_type/arrow.json` to `t:arrow2` and add `"zzz": 1`. Expected: the server
starts, and the registry data packet contains `t:arrow2` without `zzz`. To cover
the decoder families, repeat with one entry each of `wolf_variant`,
`worldgen/placed_feature`, `dialog`, `test_instance`, `enchantment` and
`timeline`, adding `"zzz": 1` at the top level and inside one nested object.

### REG-ENTRY-004: Numeric ids of data-pack registries

- **Inputs:** the set of winning entry files of registry R.
- **Relevant state:** none. The ids do not depend on which pack supplied each file or on how loading is scheduled.
- **Behavior:** for an entry e with namespace `n(e)` and path `p(e)`, define `F(e) = <R path> + "/" + p(e) + ".json"`. The entries are numbered `0..n-1` in ascending order of the pair `(F(e), n(e))` under the order of REG-ID-002: path string first, then namespace, both byte-wise. All entries share the `<R path>/` prefix, so this is the same as ascending `(p(e) + ".json", n(e))`.

  This order is not the order of the bare keys. The `.json` suffix takes part in the comparison:

| Entry paths | Order | Why |
|-------------|-------|-----|
| `a`, `a_b` | `a`, `a_b` | `.` < `_` |
| `a`, `a/b` | `a`, `a/b` | `.` < `/` |
| `a`, `a-b` | `a-b`, `a` | `-` < `.` (unconfirmed) |
| `a`, `a.b` | `a.b`, `a` | `a.b.json` vs `a.json`: `b` < `j` (unconfirmed) |
| `a`, `a.k` | `a`, `a.k` | `j` < `k` (unconfirmed) |

  The three rows marked unconfirmed are the only cases where the suffix changes the order. No registry shipped at this version has such a pair: for every registry in `names.json`, sorting by `p` and by `p + ".json"` gives the same order. Those rows therefore rest on the reference behaviour alone until the experiment below is run, and an implementation must not be considered conforming on them before that.
| `z:x`, `a:y` | `z:x`, `a:y` | the path decides before the namespace |
| `a:x`, `b:x` | `a:x`, `b:x` | equal paths, so the namespace decides |

- **Postconditions:**
  - Adding, removing or filtering one entry shifts the ids of every entry after it.
  - The ids are recomputed each time the registry is loaded.
- **Invariants:**
  - The order of entries in the registry data packet is the id order (REG-NET-005).
  - Every reference by id on the wire uses these ids (REG-NET-006).
- **Conformance tests:**
  - **Initial state:** a stack with no pack other than `vanilla`, so `minecraft:dimension_type` holds `overworld`, `overworld_caves`, `the_end`, `the_nether` (`names.json`).
  - **Expected ids:** 0, 1, 2, 3.
  - **Input:** add `t:aaa` and `a:the_end` in a world pack (any other pack that adds entries to this registry changes the expected ids accordingly).
  - **Expected order:** `t:aaa`, `minecraft:overworld`, `minecraft:overworld_caves`, `a:the_end`, `minecraft:the_end`, `minecraft:the_nether`.
- **Experiment:** use a pack that adds `painting_variant` entries `t:a`, `t:a-b`, `t:a.b` and `u:a`. Capture the registry data packet for `minecraft:painting_variant`. The relative order must be `t:a-b`, `t:a.b`, `t:a`, `u:a`. Also check that a painting with variant `t:a` placed in the world arrives in entity data with the index of `t:a` in that packet.

Provenance: `source_suggested`. Confidence: medium.

### REG-ENTRY-005: Entry set (short form)

The entries of a data-pack registry are exactly the keys of its winning files.
The game adds none from code at this version; this includes the world generation
registries whose files the corpus omits (REG-ENTRY-007). `minecraft:dimension` is the one
exception: the dimensions of the world's settings join it, and its specification
belongs to the world settings.

Provenance: `source_suggested`. Confidence: medium. Experiment: start with
`--safeMode` and compare the entries of every synced registry in the registry
data packet with the files of the vanilla pack, or with `names.json` for the
registries whose files the corpus omits.

### REG-ENTRY-006: Known-pack attribution (short form)

An entry whose winning file comes from a pack with a known-pack identity
(REG-NET-002) is attributed to that identity. An entry whose winning file comes
from any other pack, including every `file/…` pack, has no attribution. Only the
winning file counts. The lower packs that also had the path do not.

Provenance: `source_suggested`. Confidence: medium. The experiment is under REG-NET-005.

### REG-ENTRY-007: Where the vanilla world generation entries come from

- **Inputs:** the `vanilla` pack.
- **Relevant state:** the client jar's `data/minecraft/` tree.
- **Preconditions:** `vanilla` is in the stack (REG-PACK-002).
- **Behavior:** the vanilla entries of `worldgen/biome`, `worldgen/noise`, `worldgen/density_function`, `worldgen/noise_settings` and `worldgen/template_pool` are ordinary files of the built-in `vanilla` pack, at `data/minecraft/<R path>/<p>.json`, like the entries of every other data-pack registry. The game does not create them from code at run time. They therefore take part in ordering (REG-ENTRY-004), override (REG-PACK-003), filtering (REG-PACK-004) and known-pack attribution (REG-ENTRY-006) exactly as any other file of the `vanilla` pack.
- **Ordering constraints:** none of their own; they are numbered with every other entry of their registry (REG-ENTRY-004).
- **Numeric semantics:** none.
- **Postconditions:** a world pack file at the same path overrides one of them; a filter in a higher pack can hide one.
- **Edge cases:** of these five, only `worldgen/biome` is synced (REG-NET-004). A vanilla client fills an absent-data biome from the same file in its own copy of the `vanilla` pack (REG-NET-007).
- **Local rule: entries built in code.** This implementation can build an entry in code instead of reading its file. A built entry belongs to one pack and is at the path of its file in that pack, `data/<namespace>/<R path>/<path>.json`. It takes part in ordering, override, filtering and known-pack attribution as a file at that path does. It replaces a file at the same path in the same pack, and the implementation does not read that file. An entry built for a pack that is not in the stack does not exist. The world generation plugin adds the built entries; without it, the files give the entries. The game has no such entries; the observable result must equal the one the files give.
- **Invariants:** the counts below equal the entry names `names.json` lists for each registry.
- **Conformance tests:** on a stack with no pack other than `vanilla`, the entry counts are:

| Registry | Entries |
|----------|---------|
| `minecraft:worldgen/biome` | 68 |
| `minecraft:worldgen/noise` | 65 |
| `minecraft:worldgen/density_function` | 55 |
| `minecraft:worldgen/noise_settings` | 7 |
| `minecraft:worldgen/template_pool` | 245 |

  and every one of them is attributed to `(minecraft, core, <version id>)`.

Provenance: `black_box_confirmed` for the files and counts (the client jar,
`data/minecraft/worldgen/{biome,noise,density_function,noise_settings,template_pool}/`,
68, 65, 55, 7 and 245 `.json` files; the same counts are in
`assets/mcrs/reports/names.json`). `source_suggested` for "not created from code at
run time". Confidence: high for the files, medium for the rest. Experiment: start a
vanilla server with a world pack that holds `data/minecraft/worldgen/biome/plains.json`
with a changed `temperature`, and capture the registry data packet with an empty
negotiated set: `minecraft:plains` carries the pack's value.

### REG-ENTRY-008: Repeated keys in one JSON object

- **Inputs:** an entry file, a tag file or a `pack.mcmeta` in which one JSON object names the same key more than once.
- **Relevant state:** none.
- **Preconditions:** the file is otherwise valid JSON (REG-ENTRY-002).
- **Behavior:** the file is not malformed. The object holds the key once, with the value of its last occurrence. Where the order of an object's keys is observable (for example a map whose keys are entry or criterion names), the key keeps the position of its first occurrence.
- **Ordering constraints:** only the textual order of the occurrences within the one object matters.
- **Numeric semantics:** none; the surviving value is decoded as if it were the only one.
- **Postconditions:** the earlier values are discarded before decoding, so they cannot cause an error even when they are invalid.
- **Edge cases:** the rule applies at every depth and in every registry alike, independently of whether the object is decoded as a record of named fields or as a map.
- **Invariants:** decoding a file with repeated keys gives the same value as decoding the file with every earlier occurrence removed.
- **Conformance tests:**
  - A damage type file `{"message_id": "a", "exhaustion": "bad", "scaling": "never", "exhaustion": 5.0}` loads, with `exhaustion` 5.0.
  - A tag file `{"values": ["minecraft:stone"], "values": ["minecraft:dirt"]}` gives `[dirt]`.

Provenance: `source_suggested`. Confidence: medium.

---

## 5. References between entries

### REG-REF-001: Reference forms

- **Inputs:** a field of an entry that names other entries. Which form a field accepts is fixed by that field's schema in the game.
- **Behavior:** a referencing field takes one of these forms:

| Form | JSON | Meaning |
|------|------|---------|
| key reference | `"ns:path"` | the entry with that key |
| inline value | `{ ... }` | an anonymous value, only where the field allows inline values |
| entry set, tag | `"#ns:path"` | the tag's members, as resolved |
| entry set, single | `"ns:path"` | a one-element set |
| entry set, list | `["ns:a", "ns:b", ...]` | those entries, in order. Where inline values are allowed, list items may be inline objects. A list item cannot be a `#tag`. |

  A field that does not allow inline values rejects an object, and that is an entry error.
- **Postconditions:**
  - An inline value has no key and no numeric id. It cannot be a tag member and cannot be referenced from anywhere else.
  - On the wire, an inline value is encoded in place and a reference is encoded as its key (REG-NET-005).
- **Conformance tests (shipped data):**
  - Key references: `data/minecraft/worldgen/placed_feature/*.json` (`"feature": "minecraft:…"`).
  - Inline values: `data/minecraft/worldgen/feature/forest_flowers.json`. Its `features` list holds an inline placed feature with an inline feature.
  - Tag sets: `data/minecraft/enchantment/*.json` (`"supported_items": "#minecraft:enchantable/…"`) and `data/minecraft/worldgen/structure/*.json` (`"biomes": "#minecraft:has_structure/…"`).

Provenance: `source_suggested_black_box_confirmed`. Confidence: high.

### REG-REF-002: Reference resolution

- **Inputs:** a key reference or tag reference from an entry in stage *k* to registry T.
- **Behavior:**

| Target registry T | Key or tag present | Key absent | Tag absent or failed |
|-------------------|--------------------|------------|----------------------|
| static, or an earlier stage | resolved | the entry fails to decode, and the load fails | the entry fails to decode, and the load fails |
| same stage *k* | resolved, from any file of the stage | the load fails, reported as unresolved keys of T | the load fails, reported as unresolved tags of T |
| later stage, field that holds only a key | not resolved at load time: the field keeps the key unchecked | loads; the key is looked up when used | n/a |
| later stage, field that takes a reference or an inline value | a key or tag reference fails to decode, because the later registry does not exist yet, and the load fails; an inline value loads | the same | the same |

  A tag that failed to resolve (REG-TAG-006) counts as absent.
  - Which kind a field is belongs to that field's schema (§0.6). The cross-stage fields of the vanilla stage 1 registries at this version are:

| Registry (stage 1) | Field | Target (stage 3) | Kind |
|--------------------|-------|------------------|------|
| `trial_spawner` | `loot_tables_to_eject[].data` | `loot_table` | key only |
| `trial_spawner` | `items_to_drop_when_ominous` | `loot_table` | key only |
| `trial_spawner` | `spawn_potentials[].data.equipment.loot_table` | `loot_table` | key only |
| `block_transformer` | `loot` | `loot_table` | key only |
| `worldgen/processor_list` | `loot_table` of an `append_loot` block entity modifier | `loot_table` | key only |
| any registry whose values carry item components | `loot_table` of a `minecraft:container_loot` component | `loot_table` | key only |
| `villager_trade` | `merchant_predicate` | `predicate` | reference or inline |
| `villager_trade` | `given_item_modifier` | `item_modifier` | reference or inline |
| `villager_trade` | `max_uses`, `xp`, `wants.count`, `additional_wants.count` | `context_int_provider` | reference or inline |
| `villager_trade` | `reputation_discount` | `context_float_provider` | reference or inline |
| `trade_set` | `amount` | `context_int_provider` | reference or inline |
| `enchantment` | `requirements` of each conditional effect in `effects`, including `post_attack` and `equipment_drops` | `predicate` | reference or inline |
| `worldgen/template_pool` | `processors` of a `single_pool_element` or `legacy_single_pool_element`, when it is an inline processor list with an `append_loot` block entity modifier | `loot_table` | key only |
| `worldgen/configured_feature` | `processors` of a `template` feature, when it is an inline processor list with an `append_loot` block entity modifier | `loot_table` | key only |
| `worldgen/configured_feature` | `fossil_processors` and `overlay_processors` of a `fossil` feature, when it is an inline processor list with an `append_loot` block entity modifier | `loot_table` | key only |
| any registry whose values carry item components | `recipes` component, each list item | `recipe` | key only |
| any registry whose values carry item components | `layers` of a `compostable` component | `context_int_provider` | key only; a number is also accepted |
| any registry whose values carry item components | `burn_time` of a `cooking_fuel` component | `context_int_provider` | key only; a number is also accepted |
| any registry whose values carry item components | `speed_multiplier` of a `cooking_fuel` component | `context_float_provider` | key only; a number is also accepted |
| any registry whose values carry item components | `uses` of a `brewing_fuel` component | `context_int_provider` | key only; a number is also accepted |
| any registry whose values carry item components | `speed_multiplier` of a `brewing_fuel` component | `context_float_provider` | key only; a number is also accepted |

  - A key-only field naming a loot table that does not exist behaves, when used, as an empty loot table.
  - The rule continues inside an inline value. An inline loot condition can hold more loot conditions, for example `terms` of `all_of` and `any_of`, and `term` of `inverted`. Each nested condition is also reference or inline, so a key in it also fails the load.
  - An inline `set_loot_table` function in an inline item modifier accepts only a reference. In a stage 1 entry, the key fails and an inline table is rejected. Thus such a function never loads in stage 1.
  - The processor list rows apply wherever a processor list is inline: in a template pool, in a feature, and in an inline feature or pool inside a biome, a placed feature or a structure.
  - The `block_transformer` item component holds only the key of a block transformer (REG-FLD-549). An inline block transformer in that component is an error. Thus the `loot` row of `block_transformer` does not apply inside item components.
  - A name of a static registry (REG-SET-001) inside an item component, an item predicate, a block predicate or an entity predicate is checked at the decode of the entry. An unknown name is a decode failure of the entry (REG-ERR-001). It is not an unresolved reference. Example: `{"components": {"minecraft:potion_contents": "minecraft:nope"}}` in an item predicate.
  - Fields that hold raw NBT are not references. Examples are the `custom_data`, `entity_data`, `block_entity_data` and `bucket_entity_data` components, and `spawn_potentials[].data.entity`. The load does not check them, even when they contain a loot table id. The game reads such an id only at use time.
  - No stage 1 field references `advancement` or `slot_source`.
  - The table comes from a search across all fields, not from a check of each feature type by hand. A rare feature type with an inline processor list can be missing from it. The field names `fossil_processors` and `overlay_processors` are not confirmed by a second check.
- **Ordering constraints:** same-stage references are checked only after every entry and tag of the stage has loaded. The order of files does not matter. Reordering them never changes success or failure.
- **Postconditions:** after a successful load, every same-stage or earlier-stage reference names an existing entry or tag.
- **Edge cases:**
  - An entry can reference its own registry, for example an enchantment's exclusive set naming enchantments.
  - Cycles among entries are not rejected at load time (see OQ-08).
  - An optional tag member that is absent is not a reference failure (REG-TAG-006).
- **Conformance tests:**
  - **Input:** a pack that adds `enchantment/t.json` with `"exclusive_set": "#t:none"` and no such tag.
  - **Expected:** startup fails, naming `minecraft:enchantment` and the tag `t:none`.
  - **Input:** the same pack, with `"supported_items": "#t:none"` (an item tag, so stage 0).
  - **Expected:** startup fails, naming the entry `t:t`.
  - **Input:** a pack that copies `trial_spawner/trial_chamber/breeze/ominous.json` to `t:s` and sets the first `loot_tables_to_eject` item's `data` to `t:no_such_table`, with no such loot table.
  - **Expected:** the server starts.
  - **Input:** a pack that adds a `villager_trade` entry whose `merchant_predicate` is a key string such as `"t:p"`, whether or not a predicate file `t:p` exists.
  - **Expected:** startup fails, naming that entry; the same predicate written inline loads.
  - **Input:** a pack that adds `enchantment/t.json` with `"requirements": "t:p"` in one conditional effect.
  - **Expected:** startup fails, naming that entry. The same condition written inline loads.
  - **Input:** a pack that adds a dialog with an item body whose item has `"minecraft:recipes": ["t:no_such_recipe"]`.
  - **Expected:** the server starts.

Provenance: `source_suggested`, and `source_suggested_black_box_confirmed` for an unknown potion in a
predicate file: the server does not start, and the log names the registry and the entry.
Confidence: medium. Experiment: as in the
conformance tests. Compare the server log for each case. For the trial spawner,
also run an ominous trial spawner using `t:s` and check that the ejections that
pick `t:no_such_table` produce nothing.

---

## 6. Failures

### REG-ERR-001: Failure classification

- **Inputs:** the pack stack at startup, or on `/reload`.
- **Behavior:**

| Situation | At server start | On `/reload` |
|-----------|-----------------|--------------|
| file or namespace name is not a valid identifier | file ignored, logged (REG-PACK-001) | same |
| pack unavailable because of its `pack.mcmeta` (REG-PACK-005) | pack left out, warning logged | same |
| pack filter malformed or a pattern does not compile (REG-PACK-004) | filter ignored, error logged | same |
| entry file is malformed JSON (REG-ENTRY-002) | the load fails | stages 1–2: the file is not re-read, so there is no effect. Stage 3: the reload fails |
| entry fails to decode (REG-ENTRY-003) | the load fails | as above |
| unresolved reference (REG-REF-002) | the load fails | as above |
| empty registry from REG-SET-004 | the load fails | n/a (stage 1) |
| registry-wide validation fails (REG-SET-005) | the load fails | n/a (stage 1) |
| loot validation problem in stage 3 (below) | the load fails | the reload fails |
| advancement criterion validation problem | warning logged | warning logged |
| advancement whose `parent` does not exist (REG-ENTRY-001) | advancement left out of the tree, error logged | same |
| tag file malformed or schema-invalid | that file is skipped, error logged | same |
| tag has a missing required member | see REG-TAG-006 | see REG-RELOAD-002 |

  - "The load fails" means that the server does not start (REG-ERR-003). No partial registry set is used.
  - "The reload fails" means that the server keeps all previous data (REG-ERR-004).
  - A stage 3 entry that fails to decode is not skipped on its own: one broken loot table, recipe or advancement file fails the whole load or reload.
  - **Loot validation.** After stage 3 loads, every loot table, predicate, item modifier, slot source and context number provider is checked, following references into the others and into tags. Every problem found is logged with the path to the problem (the root entry, then each followed reference or tag, field and index). Each problem of this table is fatal:

| Problem | Vanilla class |
|---------|---------------|
| an entry refers, directly or through other entries, back to itself | fatal |
| a tag refers, directly or through other tags or entries, back to an entry being checked | fatal |
| a part reads a context value that the context it is used in does not provide (for example a block-state condition inside an entity loot table) | non-fatal |
| a list has fewer elements than the field requires (the `inputs` of an aggregate number provider is empty) | non-fatal |
| an alternative of an `alternatives` entry can never be reached, because an earlier alternative has no condition | non-fatal |
| a composite loot entry has no children | non-fatal |

    If at least one problem was found, the load or reload fails after every problem has been logged. The vanilla server logs the non-fatal problems as warnings and loads. Making them fatal is a `design` choice: the owner decided in issue #72 that every loot issue found at load refuses the load. `loot.md` states the same rule (LOOT-CTX-013, LOOT-CTX-016) and records the difference (LOOT-DEV-100, LOOT-DEV-102). A reference to a loot table, predicate or item modifier that does not exist is not a validation problem; it is an unresolved reference (row above) and fails the load first. A `time_check` with `period` 0 (REG-FLD-715) and an NBT path that LOOT-MOD-047 of `loot-functions.md` does not accept are not validation problems either: each fails the decode of its entry (row "entry fails to decode").
- **Ordering constraints:**
  - Every entry error in a stage is collected before the stage fails, so one start reports all bad entries of that stage, not only the first.
  - Registry-wide checks (REG-SET-004, REG-SET-005) run only when the stage has no entry, reference or tag error; a report therefore holds errors of one kind or the other, never both.
- **Conformance tests:**
  - Use two bad damage type files in one pack. One start reports both.
  - A pack with `loot_table/t/a.json` whose only pool entry is `{"type": "minecraft:loot_table", "value": "t:a"}`. Expected: a warning names the recursion and startup fails.
  - A pack with an entity loot table `t:b` using the condition `minecraft:block_state_property`. Expected: the problem is logged, and startup fails. The vanilla server logs a warning and starts.

Provenance: `source_suggested`. Confidence: medium. Experiment: as in the
conformance tests, plus one case for each row.

### REG-ERR-002: Error report content (short form)

A failed load logs each error under its registry id and entry key. The errors are
grouped by registry; the groups are in ascending order of registry id and, within
a group, the errors are in ascending order of entry key, both under the order of
REG-ID-002 (path first, then namespace, byte-wise). The file of an entry plays no
part in the order. The crash summary lists the same errors, sorted by the same
pair, as `<registry>/<entry key>: <message>`. An entry has at most one error in a
report. An error about a whole registry (an empty registry under REG-SET-004,
entries referenced but never defined under REG-REF-002) is listed under the
registry `minecraft:root` with the failing registry's id as its key. Parse errors
name the source pack id. The exact wording is not part of this specification.

Provenance: `source_suggested`. Confidence: medium. The experiment is under
REG-ERR-001; the order is checked by REG-ID-002's conformance test.

### REG-ERR-003: Startup failure (short form)

When the load fails at startup, a dedicated server stops. Its log says that data
packs failed to load, and suggests fixing them or starting with `--safeMode`.
`--safeMode` loads only the `vanilla` pack (REG-PACK-002).

Provenance: `documentation`. Confidence: medium.

### REG-ERR-004: Reload failure (short form)

When `/reload`, `/datapack enable` or `/datapack disable` fails, the command
source receives the failure message `commands.reload.failure` ("Reload failed;
keeping old data"). Every entry, tag and the pack selection stay as they were.

Provenance: `documentation`. Confidence: medium. Experiment: break a loot table
in an enabled pack and run `/reload`. The message appears, and
`/loot spawn … loot <that table>` still uses the old table.

### REG-ERR-005: Diagnostics of a successful load

- **Inputs:** a load at startup or a reload that succeeds.
- **Relevant state:** the pack stack and its files.
- **Preconditions:** none.
- **Behavior:** a successful load can still produce errors and warnings. They are logged; none of them stops the load. Each names the following:

| Diagnostic | Level | Names |
|------------|-------|-------|
| a pack id in `Enabled` that is not available (REG-PACK-002) | warning | the pack id |
| a pack left out because of its `pack.mcmeta` (REG-PACK-005) | warning | the pack id |
| a selected pack removed for a feature the world does not enable | warning | the pack id and the features |
| a new pack found and appended, or not appended for missing features | informational | the pack id (and the features) |
| an empty stack replaced by `["vanilla"]` | informational | — |
| a pack filter ignored (REG-PACK-004) | error | the pack id |
| a file ignored for an invalid name (REG-PACK-001) | error (directory pack) or warning (zip pack) | the namespace and the path |
| a tag file skipped (REG-TAG-004) | error | the tag id, the file and the pack id |
| a tag that failed (REG-TAG-006) | error | the tag id and every missing member, each with the pack id of the file that listed it |
| an advancement criterion problem | warning | the advancement key and the problems |
| advancements left out of the tree (REG-ENTRY-001) | error | every advancement left out |

  A failed load logs the same kinds of diagnostic that were produced before it failed, and then the errors of REG-ERR-002.
  Override is silent: no diagnostic names an overridden entry, the pack whose file won or the lower packs it replaced (REG-PACK-003).
- **Ordering constraints:** diagnostics follow the order of the work: building the pack stack first, then stage 0 tags, stage 1, stage 2 and stage 3, and in each stage the tag file diagnostics before the tag resolution diagnostics, and loot and advancement diagnostics last. Within one of these phases the game gives no fixed order, because files are read in parallel; a conforming implementation may use any order within a phase, and should use a stable one.
- **Postconditions:** the set of diagnostics is a function of the pack stack and its files; loading the same input twice gives the same set.
- **Numeric semantics:** none.
- **Edge cases:** a diagnostic about a pack that is not in the stack (a missing or unavailable pack) is produced before any file is read.
- **Invariants:** a diagnostic of this table never makes the load fail, at startup or on reload.
- **Conformance tests:** a world pack with `data/minecraft/tags/block/bad.json` = `{"values": [3]}` and `data/minecraft/tags/block/t.json` = `{"values": ["t:nope"]}`. Expected: the server starts; one error names the tag `minecraft:bad`, its file and the pack id, and one error names the tag `minecraft:t`, the missing member `t:nope` and the pack id. The exact wording is not part of this specification.

Provenance: `source_suggested`. Confidence: medium. Experiment: the conformance
test above, plus one world pack for each row, reading the server log.

---

## 7. Tags

### REG-TAG-001: Tag file schema

- **Inputs:** a file at `data/<ns>/tags/<R path>/<p>.json`.
- **Behavior:**
  - The file is a JSON object with:
    - `values` (required): an array of member entries;
    - `replace` (optional boolean, default `false`).
  - Each member entry is one of:

| JSON | Kind | Required? |
|------|------|-----------|
| `"ns:path"` | element | yes |
| `"#ns:path"` | tag | yes |
| `{"id": "ns:path"}` or `{"id": "#ns:path"}` | element or tag | yes (`required` defaults to `true`) |
| `{"id": …, "required": false}` | element or tag | no (optional) |

  - A namespace left out of `id` defaults to `minecraft`.
  - Fields other than `values` and `replace` are ignored. Inside a member object, fields other than `id` and `required` are ignored too: `{"id": "minecraft:stone", "zzz": 1}` is a required element member.
  - A repeated key follows REG-ENTRY-008.
- **Edge cases:**
  - `"values": []` is valid. Fixture: `data/minecraft/tags/damage_type/no_hurt_sound.json`.
  - A missing `values`, or a member that is not a valid identifier, makes the whole file invalid (REG-TAG-004).
- **Conformance tests (shipped data):**
  - Element and tag members: `data/minecraft/tags/block/logs.json` (three `#` members).
  - A `replace` file: `data/minecraft/datapacks/trade_rebalance/data/minecraft/tags/villager_trade/librarian/level_1.json`.

Provenance: `source_suggested_black_box_confirmed`. Confidence: high.

### REG-TAG-002: Tag identity (short form)

A tag is identified by its registry and its id. The id `<ns>:<p>` comes from the
file path as in REG-ENTRY-001. Tags with the same id in different registries are
unrelated. Every registry, static or data-pack, can have tags.

Provenance: `source_suggested_black_box_confirmed` (`data/minecraft/tags/` has
tags for static registries such as `block` and for data-pack registries such as
`damage_type`). Confidence: high.

### REG-TAG-003: Merging tag files across packs

- **Inputs:** the visible files `f_1 … f_k` for tag T, in pack stack order (lowest first), excluding files hidden by filters and files rejected by REG-TAG-004.
- **Behavior:**
  - Let `r` be the largest index for which `f_r.replace = true`. If no file has `replace`, let `r = 1`.
  - The effective member list of T is the concatenation `values(f_r) ++ values(f_{r+1}) ++ … ++ values(f_k)`, with each file's `values` kept in array order.
  - `replace: true` discards only the contributions of lower packs. Packs above a replacing file still append.
- **Ordering constraints:** pack order is part of the result. Swapping two non-replacing packs swaps the order of their contributions in the resolved tag (REG-TAG-005), and that order is visible in the update tags packet.
- **Postconditions:** T exists when at least one visible file for it is valid JSON, whether or not that file is a valid tag file (REG-TAG-004; OQ-03 records the experiment that confirms this).
- **Conformance tests:**
  - **Fixture:** with `trade_rebalance` above `vanilla`:
    - `#minecraft:librarian/level_1` in `villager_trade` is exactly the nine members of the feature pack's file, because that file sets `replace`.
    - `#minecraft:trades/desert_common` in `enchantment` is the feature pack's list with nothing removed, because that file does not set `replace`. The vanilla pack has no file for this tag.
  - **Synthetic:** the stack is `[P1: values [a], P2: values [b] replace, P3: values [c]]`. Expected: `[b, c]`.
  - The shipped fixtures do not exercise appending: every tag that both `vanilla` and `trade_rebalance` define is a `replace` file in `trade_rebalance`, and `trades/desert_common` has no vanilla file, so "nothing removed" holds trivially. The synthetic case is the test of appending.

Provenance: `source_suggested`. Confidence: medium. Experiment: three world packs
each define `tags/block/t.json`, as in the synthetic case, using blocks `a`, `b`,
`c`. Capture the update tags packet. `#minecraft:t` lists the ids of `b` and `c`
in that order. `/execute if block <pos of a> #minecraft:t` fails.

### REG-TAG-004: Invalid tag files

- **Behavior:**
  - A tag file that is malformed JSON, or valid JSON that breaks REG-TAG-001, is skipped. An error naming the tag, the file and the pack is logged.
  - The skipped file contributes nothing. If it had `replace: true`, it does not discard the lower contributions.
  - The load continues.
- **Edge cases:**
  - A tag whose only visible file is valid JSON but schema-invalid exists, as an empty tag, and is sent with zero members (REG-TAG-008). A tag whose only visible file is malformed JSON does not exist. This is `source_suggested`; OQ-03 holds the experiment.
- **Conformance tests:**
  - **Initial state:** pack P1 has `tags/block/t.json` `{"values":["minecraft:stone"]}`. P2, above it, has `{"replace": true, "values": [3]}`.
  - **Expected:** `#minecraft:t = [stone]`, and an error is logged for P2's file.

Provenance: `source_suggested`. Confidence: medium. Experiment: as in the
conformance tests, observed in the update tags packet.

### REG-TAG-005: Resolution and member order

- **Inputs:** the effective member list of T (REG-TAG-003), and the resolved members of every tag that T references.
- **Behavior:**
  - The resolved members of T form the sequence obtained by walking the effective list in order:
    - an element member contributes that entry;
    - a tag member contributes the resolved members of the referenced tag, in that tag's order.
  - When an entry would appear more than once, only its first position is kept.
  - The result has no duplicates.
- **Ordering constraints:** member order is observable in the update tags packet, and wherever the game picks among a tag's members by position. Do not sort members.
- **Postconditions:** resolution of T does not depend on the order in which tags are processed, except in the cycle case of REG-TAG-007.
- **Edge cases:**
  - Duplicates in one file, duplicates across packs and members that also come through a nested tag all collapse to the first position.
  - A tag that references an empty tag gains nothing from it.
- **Conformance tests:**
  - **Input:** `#t:x = [c, #t:y, a]` and `#t:y = [b, c, d]`.
  - **Expected:** `#t:x` resolves to `[c, b, d, a]`.
  - **Shipped case:** `#minecraft:logs` (`data/minecraft/tags/block/logs.json`) resolves to the members of `#minecraft:logs_that_burn`, then `#minecraft:crimson_stems`, then `#minecraft:warped_stems`, each expanded in its own order.
- **Experiment:** capture the update tags packet on a vanilla-only server. The block ids listed for `minecraft:logs` must equal that expansion, with the ids taken from `registries.json`.

Provenance: `source_suggested`. Confidence: medium.

### REG-TAG-006: Missing members

- **Inputs:** a member that names an entry or tag that does not exist.
- **Behavior:**

| Member | Static registry (any time), or data-pack registry on `/reload` | Data-pack registry at server start |
|--------|---------------------------------------------------------------|------------------------------------|
| optional element, absent | skipped | skipped |
| required element, absent | **T fails** | the load fails, reported as unresolved keys of the registry |
| optional tag, absent or failed | skipped | skipped |
| required tag, absent or failed | **T fails** | **T fails** |

  - "T fails" means T does not exist at all. No partial tag is kept.
  - One error naming T and listing all of its missing members is logged.
  - Any tag that requires T fails in turn.
  - Every entry that references T then fails under REG-REF-002.
- **Ordering constraints:** none beyond dependency. A tag referenced later in the stack or in another pack resolves first.
- **Edge cases:**
  - Members are always keys of the tag's own registry. The same id in another registry does not satisfy a member.
  - For required elements in data-pack registries, startup and `/reload` behave differently. Both outcomes are observable and both are required (REG-RELOAD-002).
- **Conformance tests:**
  - **Input:** `tags/block/t.json` = `["minecraft:stone", "t:nope"]`.
  - **Expected:** `#minecraft:t` is absent, and `/execute if block ~ ~ ~ #minecraft:t` reports an unknown tag.
  - **Input:** the same file with `{"id": "t:nope", "required": false}`.
  - **Expected:** `#minecraft:t = [stone]`.
  - **Input:** `tags/damage_type/t.json` = `["t:nope"]` at startup.
  - **Expected:** the server does not start.

Provenance: `source_suggested`. Confidence: medium. Experiment: as in the
conformance tests.

### REG-TAG-007: Cycles

- **Inputs:** tags whose required or optional tag references form a cycle.
- **Behavior:**
  - **All references in the cycle are required**, including a tag that requires itself: every tag on the cycle fails (REG-TAG-006), and so does every tag that requires one of them.
  - **The cycle has at least one required edge and exactly one optional edge**, for example A requires `#B` and B optionally references `#A`. The tag holding the optional edge (B) resolves without the other tag's members. The other tag (A) resolves with B's members. Both exist.
  - **The cycle has two or more optional edges**, including the case where every edge is optional: exactly one optional edge is ignored. The tag holding the ignored edge resolves without the members it would have gained through that edge, and every other tag on the cycle resolves normally. No rule visible to a data pack author determines which optional edge the game ignores (OQ-02).
  - **Local rule for two or more optional edges (a free choice).** Conformance requires only the previous bullet: exactly one optional edge of the cycle is ignored. Within that freedom, this specification fixes the choice so that the same input always gives the same tags: the ignored edge is the optional edge of the cycle whose holding tag sorts last by REG-ID-002; when that tag holds more than one optional edge of the cycle, the one whose target tag sorts last by REG-ID-002 is ignored. If tags still form a cycle after that edge is removed, the rule is applied again to the remaining cycle. This rule is not the game's; it replaces whatever the game does until OQ-02 is answered, and a test must not treat a vanilla server that picks a different edge as wrong.
- **Postconditions:** resolution always terminates. A cycle never produces a tag that contains itself.
- **Conformance tests:**
  - `#t:a = [#t:b]`, `#t:b = [#t:a]`, both required. Expected: both are absent.
  - `#t:a = [x, #t:b]`, `#t:b = [y, {"id": "#t:a", "required": false}]`. Expected: `#t:b = [y]` and `#t:a = [x, y]`.
  - Local rule: `#t:a = [x, {"id":"#t:b","required":false}]`, `#t:b = [y, {"id":"#t:a","required":false}]`. `t:b` sorts after `t:a`, so the edge held by `t:b` is ignored. Expected: `#t:b = [y]`, `#t:a = [x, y]`, on every load. The conformance minimum alone accepts either this result or `#t:a = [x]`, `#t:b = [y, x]`.

Provenance: `source_suggested`. Confidence: medium (low for the all-optional case).
The local rule is a choice of this specification, not a fact about the game.

### REG-TAG-008: Empty tags (short form)

A tag whose resolved member list is empty exists. A lookup finds it, it matches
nothing, and the update tags packet sends it with zero members. Fixture:
`data/minecraft/tags/damage_type/no_hurt_sound.json`.

Provenance: `source_suggested_black_box_confirmed`. Confidence: medium.

### REG-TAG-009: Data-pack tags are the only tags (short form)

On a server running only the `vanilla` pack, the tags of every registry are
exactly the tag files of `data/minecraft/tags/`, resolved. The game defines no
tag from code. The set of tag names per registry is in `names.json` under `tags`.

Provenance: `source_suggested`. Confidence: medium. Experiment: on a
`--safeMode` server, capture the update tags packet. For every synced registry
(REG-NET-008), the tag ids must equal the `names.json` list for that registry.

---

## 8. What the client receives

### REG-NET-001: Configuration sequence

- **Inputs:** a client that has finished login and entered the configuration state.
- **Behavior:** the server sends, in this order (ids from `packets.json`, configuration state):
  1. `minecraft:update_enabled_features` (clientbound 13), carrying the ids of the world's enabled features (`enabled_features` of REG-SAVE-001). A reload never changes them. Entries of data-pack registries carry no feature of their own: a feature restricts them only through which packs are in the stack (REG-PACK-002).
  2. `minecraft:select_known_packs` (clientbound 15), carrying the offered known packs (REG-NET-002).
  3. The server waits for `minecraft:select_known_packs` (serverbound 7).
  4. One `minecraft:registry_data` (clientbound 7) per synced registry, in the order of REG-NET-004.
  5. `minecraft:update_tags` (clientbound 14).

  Later configuration packets, and finally `minecraft:finish_configuration`, follow. LOGIN-JOIN-001 of `login.md` states all the steps of this state and their order. Other packets that do not concern registries can come before step 2, for example the brand and server links. A server can also send a `commands` packet in this state (CMDP-PKT-003 of `commands-packet.md`).
- **Ordering constraints:**
  - No registry data is sent before the client answers. The server cannot know which entries to leave out until then.
  - All registry data packets come before the update tags packet. This is the order the game's server sends; the vanilla client itself only collects both until `finish_configuration` (REG-NET-007), so it does not depend on this order.
- **Postconditions:**
  - Registry data is sent only in the configuration state.
  - When the server starts a later configuration phase, it sends the full sequence again. A client must also accept a later phase that has no registry data packet (REG-NET-007).

Provenance: `source_suggested_black_box_confirmed` (packet ids:
`assets/mcrs/reports/packets.json`). Kind: wire for the packets, semantic for the order.
Confidence: medium. Experiment:

1. Connect a vanilla client to a vanilla server, and capture the configuration state.
2. Compare the order of the packets with the steps of this rule.

### REG-NET-002: Known packs offered by the server

- **Inputs:** the server's pack stack.
- **Behavior:**
  - The offered list holds, in pack stack order, one triple `(namespace, id, version)` for each enabled pack that has a known-pack identity:

| Pack | Triple |
|------|--------|
| `vanilla` | (`minecraft`, `core`, `<version id>`) |
| built-in feature pack `<id>` | (`minecraft`, `<id>`, `<version id>`) |
| any `file/…` or other pack | none (not offered) |

  - `<version id>` is the `id` of `assets/minecraft/version.json`.
  - A pack with no `data/` directory is offered like any other pack with an identity (REG-PACK-001).
- **Postconditions:** the offered list, and the attribution of every entry it covers (REG-ENTRY-006), come from the pack stack that the stage 1 and stage 2 registries were loaded with at server start. That stack stays fixed for the session: a `/datapack enable` or `disable`, or a `/reload` that finds a new pack, does not change the offer made to clients that join afterwards.
- **Edge cases:**
  - This postcondition is a deliberate rule of this specification and differs from the game. The game computes the offer from the pack stack of the latest successful reload, while the synced entries and their attribution stay those of the start. With the packs shipped at this version the difference shows only in the `select_known_packs` packet: `trade_rebalance` overrides no entry of a synced registry, so no entry data differs. A pack with an identity that did override a synced entry would make a vanilla client fill that entry from a stack the server did not load it with; the rule above prevents that.
- **Conformance tests:**
  - A vanilla-only server offers `[(minecraft, core, <version id>)]`.
  - With the stack `[vanilla, file/x, trade_rebalance]`, the server offers `[core, trade_rebalance]`, both with namespace `minecraft` and the version id.
  - Start with `[vanilla]`, run `/datapack enable "trade_rebalance"`, then join. Expected: the offer is `[core]`.

Provenance: `source_suggested`. Confidence: medium. Experiment: capture
`select_known_packs` from a vanilla server with and without `trade_rebalance`
enabled, and once after enabling it at run time (the game is expected to offer
`[core, trade_rebalance]` there, which this specification does not follow).

### REG-NET-003: Negotiation

- **Inputs:** the offered list O and the client's reply list A.
- **Behavior:**
  - If A equals O element by element (same length, same order, same triples), the negotiated set is the set of triples in O. Otherwise the negotiated set is empty, and the data of every entry is sent.
  - A reply with more than 64 triples is a protocol error.
  - A vanilla client replies with the triples of O that it has as built-in packs, in the order of O. With a matching version, that is all of O. With a different game version, the version strings differ, the reply is shorter, and the negotiated set is empty.
- **Edge cases:**
  - A reply that is a reordered O, or a subset of O, gives the empty negotiated set. No partial negotiation takes place.
  - An empty O with an empty A means equality, and the negotiated set is empty.
- **Conformance tests:**
  - O = [core], A = [core]: core entries are sent without data.
  - O = [core, trade_rebalance], A = [core]: every entry is sent with data.

Provenance: `source_suggested`. Confidence: medium. Experiment: a scripted client
replies with a subset and with an empty list. Capture the registry data, where
every entry must then carry data.

### REG-NET-004: Synced registries and their order

- **Inputs:** none. This data is fixed by the game, and no report shows it.
- **Behavior:**
  - The server sends exactly these data-pack registries, one registry data packet each, in this order:

    1. `minecraft:worldgen/biome`
    2. `minecraft:chat_type`
    3. `minecraft:trim_pattern`
    4. `minecraft:trim_material`
    5. `minecraft:wolf_variant`
    6. `minecraft:wolf_sound_variant`
    7. `minecraft:pig_variant`
    8. `minecraft:pig_sound_variant`
    9. `minecraft:frog_variant`
    10. `minecraft:cat_variant`
    11. `minecraft:cat_sound_variant`
    12. `minecraft:cow_variant`
    13. `minecraft:cow_sound_variant`
    14. `minecraft:chicken_variant`
    15. `minecraft:chicken_sound_variant`
    16. `minecraft:zombie_nautilus_variant`
    17. `minecraft:painting_variant`
    18. `minecraft:sulfur_cube_archetype`
    19. `minecraft:dimension_type`
    20. `minecraft:damage_type`
    21. `minecraft:banner_pattern`
    22. `minecraft:enchantment`
    23. `minecraft:jukebox_song`
    24. `minecraft:instrument`
    25. `minecraft:test_environment`
    26. `minecraft:test_instance`
    27. `minecraft:dialog`
    28. `minecraft:world_clock`
    29. `minecraft:timeline`
    30. `minecraft:decorated_pot_pattern`
    31. `minecraft:block_transformer`
    32. `minecraft:worldgen/block_state_provider`
    33. `minecraft:block_sound_set`
    34. `minecraft:dispense_behavior`

  - A packet is sent for each of these registries even when it has zero entries.
  - Static registries are never sent as entries, because both sides already know them (REG-SET-001).
  - Data-pack registries not on this list are never sent: the other world generation registries, `dimension`, and every stage 3 registry.
- **Local rule: registries outside the `minecraft` namespace.** This implementation can declare a registry whose key is outside the `minecraft` namespace. The server never sends such a registry, whether it is a static registry or a data-pack registry. It sends no registry data packet for it, and the update tags packet has no record for it (REG-NET-008). An entry outside the `minecraft` namespace in a `minecraft` registry is sent as any other entry. The game has no registry outside the `minecraft` namespace, so a vanilla client receives the same packets from this implementation as from the game.
- **Edge cases:** the vanilla client loads every synced registry together after it has received all packets. Whether a different packet order changes anything for it is OQ-06. For bit parity with vanilla, use the order above.
- **Invariants:** the list is a subset of the `elements: true` registries in `datapack.json`.

Provenance: `source_suggested`. Confidence: medium. Experiment: capture a vanilla
join and list the registry ids of the registry data packets in order.

### REG-NET-005: Registry data packet content

- **Inputs:** one synced registry R, its entries in id order (REG-ENTRY-004), and the negotiated set N (REG-NET-003).
- **Behavior:**
  - The packet lists every entry of R, in ascending numeric id. Each item is the entry key, plus the entry's data, which is present or absent.
  - The data is **absent** if and only if the entry's known-pack attribution (REG-ENTRY-006) is in N. Otherwise it is **present**.
  - Present data is the entry encoded as a network NBT value in the registry's network form:
    - For `worldgen/biome`, `dimension_type`, `timeline`, `wolf_variant`, `wolf_sound_variant`, `pig_variant`, `pig_sound_variant`, `frog_variant`, `cat_variant`, `cat_sound_variant`, `cow_variant`, `chicken_variant` and `zombie_nautilus_variant`, the network form is a reduced form that leaves out server-only fields.
    - For the other synced registries, the network form is the same shape as the data pack form.

    The per-registry shapes, including NBT numeric types, are out of scope (§0.6). The list of registries with a reduced form is `source_suggested`; the experiment below confirms or corrects it. In particular, `cow_sound_variant`, `chicken_sound_variant` and `sulfur_cube_archetype` are listed under the second bullet on purpose: their network form is suggested to be the full data pack form.
  - Inside present data, a reference to another entry is written as its key. An inline value is written in place. An entry set backed by a tag is written as `#tag`. Any other entry set is written as a list (REG-REF-001).
- **Postconditions:** the client can rebuild R with the same keys and the same numeric ids (REG-NET-006).
- **Edge cases:**
  - An entry overridden by a `file/…` pack always carries data, even when vanilla has a file at the same path.
  - An entry whose winning file comes from `trade_rebalance` is sent without data only when `trade_rebalance` is negotiated.
  - The server sends exactly one packet per synced registry and never splits a registry. A registry whose packet would exceed the size limits of REG-NET-010 cannot be sent; the game has no fallback.
- **Conformance tests:**
  - **Initial state:** a vanilla-only server, and a client that echoes the offer.
  - **Expected:** every entry of every synced registry has absent data.
  - **Input:** a world pack overrides `minecraft:damage_type/arrow`.
  - **Expected:** only `minecraft:arrow` in `minecraft:damage_type` carries data.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: as in the
conformance tests, by packet capture. Experiment for the reduced forms: join a
vanilla server with a scripted client that replies to `select_known_packs` with an
empty list, so that every entry carries data. For each of the 34 synced registries,
decode the data of every entry and compare its set of fields, at every depth, with
the entry's file in the `vanilla` pack. Record, per registry, which fields the
network data leaves out. The registries with no missing field use the data pack
form; the others use a reduced form, and the recorded field lists become part of
that registry's own specification.

### REG-NET-006: Network ids of synced entries

- **Behavior:** the network id of an entry of a synced registry is its zero-based index in the registry data packet for that registry. That index equals the server-side numeric id (REG-ENTRY-004).
- **Invariants:** wherever a play or configuration packet refers to a synced entry by number, the number is that index. This includes the dimension type in the login and respawn packets, biome ids in chunk data, entity variant ids in entity data, the members of the update tags packet, and id-encoded values in item components.
- **Edge cases:** a client applies the ids in the order received. So a server that sends any order is self-consistent, but it matches vanilla only with the order of REG-ENTRY-004.
- **Conformance tests:** on join, the dimension type id in the play `login` packet (`packets.json`: play clientbound 51) is the index of `minecraft:overworld` (0 on a vanilla-only server) in the `minecraft:dimension_type` registry data packet.

Provenance: `source_suggested`. Confidence: medium. Experiment: as in the
conformance test, by packet capture.

### REG-NET-007: Client acceptance of registry data

- **Inputs:** the configuration packets of REG-NET-001, up to `minecraft:finish_configuration`.
- **Behavior (vanilla client):**
  - **Order of work.** In the configuration state, the client only collects. It stores each registry data packet and each update tags packet as received, and it decodes and resolves nothing. At `minecraft:finish_configuration`, if the phase had at least one registry data packet, the client does these steps in this order:
    1. It builds the synced registries from all packets of this phase.
    2. It binds their tags.
    3. It decodes each entry.
    4. It resolves each reference inside an entry. This includes the references to tags.
    5. It applies the tags of the static registries.

    A received entry thus never needs a tag that arrives before it. It needs a tag that arrives before `finish_configuration`.
  - **A phase with registry data.** At least one registry data packet arrived in the phase. No entry and no id of an earlier phase stays. A synced registry with no packet in this phase is empty, which fails REG-SET-004 for the registries listed there.
  - **A later phase with no registry data.** The client keeps each registry, its entries, their ids and its tags as they are at `start_configuration`. A play-state update tags packet (REG-NET-009) is part of that state. The client then applies the update tags of the phase per registry, as REG-NET-009 states: a registry that no record names keeps its tags.
  - **A first phase with no registry data.** The connection has no registries to keep. The client fails at `finish_configuration`.
  - **Registry data with no update tags.** The synced registries have no tags. The load then fails with the vanilla data, because vanilla entries reference tags.
  - **A record with zero tags.** In a phase with registry data, it has the result of an absent record. In a later phase with no registry data, it removes all tags of the registry.
  - Several registry data packets for the same registry are concatenated in arrival order, and the entry ids follow that concatenation. This is `source_suggested` and unconfirmed; OQ-06 holds the experiment.
  - Several update tags packets in one configuration: for each registry, the last packet that names it replaces the earlier ones.
  - For an entry with absent data, the client reads `data/<ns>/<R path>/<p>.json` from its own copies of the negotiated packs, stacked in negotiated order (REG-PACK-003 applied to that stack). If no such file exists, loading fails. If the server sent no `select_known_packs`, there are no negotiated packs and every absent-data entry fails.
  - The client applies REG-SET-004 to the synced registries. Those tags that received entries reference must be present in the collected update tags.
  - The default components of the items reference tags of blocks and of other registries. The client resolves them again at the end of each phase. A referenced tag that does not exist then is a failure.
  - Tags of static registries come only from the update tags packet, never from files. Member ids that name no entry the client knows are dropped silently (REG-NET-008).
  - Any failure ends the connection at `finish_configuration`. The client does not crash. The disconnected screen opens with the title `disconnect.lost` and the reason `disconnect.packetError` (`client-title-screen.md`, TITLE-DISC-005). The player does not see the name of the registry or of the entry.
- **Postconditions:** a server must send every tag that a synced entry references. A record for a registry must hold each of its tags that a default item component references. Sending all tags (REG-NET-008) satisfies this. The short packet of REG-NET-013 also satisfies it.
- **Behavior (conforming client):** it accepts the registry data packets in any order of registries and accepts a registry split over several packets, concatenating them in arrival order. This accepts at least everything the vanilla server sends, whatever OQ-06 finds. In a phase with registry data, a static registry with no record, or with a record of zero tags, has no tags (REG-DEV-003).

Provenance:

- `source_suggested_black_box_confirmed` for these parts, from the fixture
  `docs/spec/fixtures/registry/reconfiguration.jsonl`:
  - a later phase with no registry data keeps the registries that a join needs, and the client
    joins again;
  - such a phase keeps the block tags, also those of a play-state packet, when no record names the
    registry;
  - a record in such a phase replaces the tags of its registry;
  - the client fails without a block tag that a default item component references;
  - the client accepts `update_tags` before the registry data, and fails without a tag that a
    received entry references.
- `design` for the static registries of a conforming client.
- `source_suggested` for the other parts.

Kind: semantic; deviation for these static registries (REG-DEV-003). Confidence: high for the
confirmed parts, medium for the others.

**Experiment** (`tools/vanilla-server/experiments/reconfiguration/`): connect a vanilla client
through a proxy. Do the scenes in the order of the table. Start a new connection for each of the
last three scenes. In each scene:

1. Send `start_configuration`.
2. Send the configuration packets of the table.
3. Send `finish_configuration`.
4. Send the play packets of the first join again.
5. Hold the jump key of the client.

| Scene | Configuration packets | Result |
|-------|-----------------------|--------|
| `tags` | `update_tags` with only the block registry; `minecraft:climbable` has only `minecraft:air` | the client joins, and the player climbs in the air |
| `tags-kept` | none | the client joins, and the player climbs |
| `tags-other-registry` | `update_tags` with only the item registry | the client joins, and the player climbs |
| `tags-first` | the packets of the first join, with `update_tags` before the registry data | the client joins, and the player jumps |
| `tags-play` | none; the packet of `tags` comes in the play state before step 1 | the client joins, and the player climbs |
| `tags-zero` | `update_tags` with zero tags for the block registry | the client disconnects |
| `tags-one` | `update_tags` with only `minecraft:climbable` for the block registry | the client disconnects |
| `tags-missing` | the packets of the first join, without the tag `minecraft:exclusive_set/armor` | the client disconnects |

**Experiment for a first phase with no registry data:**

1. Connect a vanilla client to a scripted server.
2. Send `finish_configuration` with no registry data packet before it.

Expected: the client disconnects.

### REG-NET-008: Update tags packet content

- **Inputs:** the resolved tags of every registry.
- **Behavior:**
  - The packet contains one record for each registry that has at least one tag and is either a static registry or a synced registry (REG-NET-004).
  - Registries with no tags are left out.
  - The tags of data-pack registries that are not synced are never sent. Examples are `worldgen/structure`, `villager_trade`, `worldgen/world_preset`, `worldgen/flat_level_generator_preset` and the stage 3 registries.
  - Local rule: a registry outside the `minecraft` namespace has no record (REG-NET-004).
  - Each record maps every tag id of the registry, including empty tags, to the numeric ids of its resolved members, in resolved order (REG-TAG-005). The ids are those of REG-SET-001 for static registries and of REG-NET-006 for synced registries.
- **Ordering constraints:**
  - The order of records, and of tags within a record, carries no meaning. Vanilla does not keep a stable order, and a client must accept any order.
  - The order of member ids within a tag carries meaning (REG-TAG-005).
- **Edge cases:** a vanilla client silently drops member ids that do not name an entry it knows.
- **Conformance tests:**
  - On a vanilla-only server, the record for `minecraft:block` has the tag names `names.json` lists under `tags."minecraft:block"`.
  - There is no record for `minecraft:worldgen/structure`, although `names.json` lists 33 tags for it.
  - A world pack defines `data/minecraft/tags/sound_event/t.json` = `{"values": ["minecraft:block.stone.break"]}`. Vanilla ships no `sound_event` tag. Expected: the packet has a `minecraft:sound_event` record holding `minecraft:t` with the one id `registries.json` gives that sound event. Every registry accepts tags (REG-SET-002), so tags a pack adds to any static or synced registry are sent.

Provenance: `source_suggested`. Confidence: medium. Experiment: as in the
conformance tests, by packet capture.

### REG-NET-013: Short update tags packet

A user can configure a short update tags packet. The setting is off by default. With the setting
off, REG-NET-008 states the content.

- **Observer:** the vanilla client, which reads the tags after it loads the registries.
- **Terms:**
  - The *full packet* is the packet of REG-NET-008. For a client of an older release, it is this
    packet after each down hop of the translation (`translation-777.md`, TR777-CFG-005;
    `translation-776.md`, TR776-CFG-005; `translation-775.md`, TR775-CFG-006).
  - A tag *stays* when the short packet holds it.
  - The *client list* is `assets/mcrs/protocol_translation/manifest/client_tags.json`. It holds
    each tag that the vanilla client or the mcrs client reads by name, with its registry and the
    reason. It has no tag that condition 7 keeps.
  - A *recipe of the client* is a recipe of the built-in data pack (section 0.4) of the release of
    the client, or a recipe that the server sends to the client.
- **Inputs:** the full packet, the protocol of the client, the client list, and the data of
  condition 1 to condition 5.
- **Behavior:** the short packet is the full packet without the tags that do not stay. A tag stays
  when one of these conditions is true:
  1. An entry of a synced registry references the tag. The entry counts also when the server sends
     it without data (REG-NET-005), because the client then decodes its own copy.
  2. A default item component references the tag.
  3. A recipe of the client references the tag, in an ingredient or in a display.
  4. The client list has the tag. A tag with a `last_protocol` stays only for a client of that
     protocol or an earlier one.
  5. The namespace of the tag is not `minecraft`. A mod of the client can read such a tag.
  6. The user adds the tag to the configuration of the setting.
  7. The registry of the tag is `minecraft:damage_type` or `minecraft:banner_pattern`. The protocols
     769 to 774 accept only a tag in some item components (REG-NET-014). An encoded stack has one
     form for all clients, so it holds the name, and each client needs the tag.
  8. The registry of the tag is `minecraft:dialog`. An inline dialog in a text or in a packet can
     name each of these tags.
- **Content of a tag:** a tag that stays has the same members in the same order as in the full
  packet. The member list is complete (REG-TAG-005), so a tag that only a different tag includes
  does not stay.
- **Records:** a registry with no tag that stays has no record.
- **References:** each reference names a tag of the registry that the field accepts. The table
  gives the forms. A text that starts with `#` in a colour field is not a reference.

| Form in the data | Registry of the tag |
|------------------|---------------------|
| `"#<tag id>"` where a field accepts a set of entries, for example `supported_items`, `exclusive_set`, `blocks`, `items`, `infiniburn`, `timelines`, `dialogs` | the registry of the set |
| `"#<tag id>"` where an entity condition gives an entity type | `minecraft:entity_type` |
| `tags` of a damage condition: a list of objects, with the tag in `id`. To protocol 776, `id` has no `#` | `minecraft:damage_type` |
| `tag` of a block condition with the type `minecraft:matching_block_tag`. The value has no `#` | `minecraft:block` |

- **Default namespace:** a tag id with no namespace is in `minecraft` (REG-ID-001).
- **Entry form:** condition 1 counts only the fields that the registry data packet holds
  (REG-NET-005). For example, the packet has no `spawn_conditions` of a `minecraft:wolf_variant`,
  so the biome tags in it do not count.
- **Older clients:** the server translates the packet for the release of the client, and then
  leaves out tags. It tests condition 1 to condition 4 with the data of that release:
  - condition 1 uses the entries that the server sends to this client after the translation, and
    the entries of the client's own copy of a known pack;
  - condition 2 uses the default item components of that release;
  - condition 3 uses the built-in recipes of that release, and the recipes that the server sends in
    the packets of that release;
  - condition 4 uses the protocol of the client. The client list has no first protocol. Thus a tag
    of a newer release that the full packet holds also stays, for example
    `minecraft:immune_to_poison` for protocol 777. The older client does not read this tag, and it
    has no effect;
  - condition 7 keeps also a tag that only the release of the server has, because a stack can name it.
    The full packet for the client holds this tag (`translation-777.md`, TR777-CFG-005).
- **Clients outside the client list:** `protocols` of the client list holds the protocols that the
  list covers. A client of a different protocol must receive the full packet.
- **Both states:** the rule applies to the update tags packet of the configuration state and of the
  play state (REG-NET-009). After a reload, the server tests the conditions with the new data.
- **Edge cases:**
  - A tag of the client list that the full packet does not have is not an error.
  - A tag that a pack adds in the namespace `minecraft` stays only by condition 1 to condition 4,
    or by condition 6 or condition 7.
  - When a data pack adds a recipe that the server does not send, the tags of the recipe do not stay
    by condition 3.
  - A left-out tag has no members on the client (REG-NET-009). Each test of it is false.
    The exception is a later packet that has no record of the registry. The client then keeps the
    former tags of that registry (REG-NET-009).
- **Postconditions:** the client joins. Its prediction, sounds, render, tooltips, recipes and
  screens are the same as with the full packet. REG-DEV-005 lists the differences that a player can
  see.
- **Conformance tests:** use a server with only the vanilla pack, and compare the tag names of the
  short packet with `docs/spec/fixtures/registry/short-update-tags.json`. The file has one object
  for each protocol from 775 to 778. It is for a server of release 26.4 and is exact: the packet
  has each name of the object and no other name. For protocols 775 to 777, the names are those of
  the packet after the translation.
  - The packet for protocol 778 has no record for `minecraft:worldgen/biome`,
    `minecraft:game_event`, `minecraft:point_of_interest_type` and `minecraft:potion`.
  - A world pack adds the item tag `t:x` and the item tag `minecraft:x`. No other data references
    them. The short packet has `t:x` and does not have `minecraft:x`.
  - The same pack adds a recipe with the ingredient `#minecraft:x`. When no packet of the server
    holds the recipe, the short packet does not have `minecraft:x`. When a packet holds the recipe,
    the short packet has `minecraft:x`.

Provenance:

- `source_suggested_black_box_confirmed` for the join of a vanilla client of the protocols 775 to
  778, and for the scenes of the experiment
  (`docs/spec/fixtures/registry/short-update-tags-scenes.jsonl`).
- `source_suggested` for the other tags that the vanilla client reads.
- `design` for the tags that the mcrs client reads, for a recipe that the server does not send, for
  condition 5 to condition 7 and for a client outside the client list.

Kind: deviation (REG-DEV-005). Confidence: high for the join, medium for the client list.

**Experiment** (`tools/vanilla-server/experiments/reconfiguration/`): connect a vanilla client of
each protocol from 775 to 778 through a proxy, in survival mode, with a diamond axe. Run the
experiment one time with the short packet and one time with the full packet.

1. Send the packet in place of the update tags packet of the first configuration phase.
2. Do the actions: press the use key on a note block, jump, break the block, and open the
   inventory.
3. Send the packet in the play state, and do the actions again.
4. Start a later configuration phase with only this packet, and do the actions again.

Result: the client joins each time and stays connected. The client sends the same number of
`use_item_on` packets, jumps to the same height, and breaks the block in the same time for the two
packets.

### REG-NET-014: Sets of entries with the short packet

This rule applies when the user turns the setting of REG-NET-013 on. With the setting off, each set
keeps the form of the reference, and a set that names a tag goes with the name.

- **Observer:** the vanilla client.
- **Terms:**
  - A *named set* is a set of entries that names a tag.
  - The *list form* of a named set is the list of the members of the tag, in the order of
    REG-TAG-005.
- **Sets that keep the name:** a named set of `minecraft:damage_type` or `minecraft:banner_pattern`
  must keep the name of the tag in each packet and in the hash. In a binary set, the name is the
  VarInt 0 and the key of the tag. In an NBT set and in the hash, it is the String `"#<tag id>"`.
  Condition 7 of REG-NET-013 keeps each such tag.
- **Item components:** the server must send each named set of a different registry in an item
  component in the list form.
  - The rule applies also when the tag stays.
  - The rule applies to each client, also to a client that receives the full packet.
  - The rule applies to each packet that holds a stack, and to an item in the hover event of a text.
- **Other sets:** a set of `minecraft:dialog` in an inline dialog keeps its name, because each tag
  of that registry stays (REG-NET-013, condition 8). A different set outside an item component must
  have the list form when it names a left-out tag.
- **Custom click events:** the server does not change the `payload` of a click event with the action
  `custom`. The client does not decode it.
- **Registry data:** the registry data packet does not change. Condition 1 of REG-NET-013 keeps each
  tag that it names.
- **Saves:** the world save and the player file keep the name of the tag.
- **Forms:** the table gives the list form.

| Members | Binary set | NBT set and hash |
|---------|------------|------------------|
| none | the VarInt 1 | an empty list |
| one | the VarInt 2 and the id | a String with the key of the entry |
| `n`, more than one | the VarInt `n + 1` and the ids | a list of `n` Strings |

- **Accepted NBT forms:** a client accepts also a list with one String. The hash of such a set is
  the hash of the String.
- **Empty set:** no item component refuses an empty set. An empty set and a tag with no members
  match the same entries.
- **Hash:** the client computes the hash of an item component from the set that it received. The
  server must compare that hash with the hash of the list form.
- **Members that the client does not have:** a member can be an entry that the release of the client
  does not have. The rule is the same for a binary set and for an NBT set:
  1. The substitute of the entry replaces the member (`translation-777.md` to `translation-769.md`).
  2. When the entry has no substitute, the member is left out of the set.
  3. When no member remains, the set is empty. The component and the packet stay.
  4. The server must not send the key of such an entry in an NBT set.
- **Fields that accept only a tag:** in the protocols 769 to 774, these fields of an item component
  accept a tag and no list:
  - `types` of `minecraft:damage_resistant`, a tag of `minecraft:damage_type`;
  - `bypassed_by` of `minecraft:blocks_attacks`, a tag of `minecraft:damage_type`;
  - `minecraft:provides_banner_patterns`, a tag of `minecraft:banner_pattern`.

  Each other set of an item component accepts a list in these protocols. Thus no component is lost
  because of the setting.
- **Outcome without the rule:** the client cannot decode a set that names an absent tag, or an NBT
  set with a key that the client does not have. It disconnects.
- **Creative mode:** the client sends the item back with the list form. The item then has the list
  and no longer the name of the tag, also in the save.
- **Reload:** a reload can change the members of a tag. An item that the client holds keeps the
  former list until the server sends the item again.
- **Plugins:** the server does not change a packet, a stack or a text that a plugin gives in its
  encoded form. The plugin must write the list form in it.
- **Edge cases:** the default item components are not in a stack that the client receives, so they
  keep the name of the tag. Condition 2 of REG-NET-013 keeps these tags.
- **Conformance tests:** use the short packet.
  - Give a player of protocol 778 the item
    `minecraft:stick[minecraft:can_break={blocks:"#minecraft:sand"}]`. The container packet has the
    ids of the members of `minecraft:sand`. The client stays connected.
  - Do the same with `blocks:"#minecraft:climbable"`. This tag stays. The container packet has the
    ids of its members, for protocol 778 and for protocol 774.
  - A world pack adds the block tag `t:one` with one member and the block tag `t:none` with no
    member. In a hover event, the set of `t:one` is a String, and the set of `t:none` is an empty
    list.
  - Give a player the item `minecraft:stick[minecraft:damage_resistant={types:"#minecraft:is_fire"}]`.
    The stack for protocol 778 has the VarInt 0 and the key `minecraft:is_fire`. The stack for
    protocol 774 has the component with this key.
  - Turn the setting off. The container packet of the first test has 0 and the key
    `minecraft:sand`.

Provenance:

- `source_suggested_black_box_confirmed` for the forms of a binary set and of an NBT set, for a key
  that the client does not have, and for the fields that accept a list or only a tag.
- `source_suggested` for the hash, creative mode and the reload.
- `design` for the registries that keep the name, for the list form of a tag that stays, for the substitutes, for a member that is left
  out, and for the text of a plugin.

Kind: deviation (REG-DEV-005). Confidence: high for the forms, medium for the hash.

**Experiment** (`tools/vanilla-server/experiments/reconfiguration/`): send the short packet to a
vanilla client of protocol 778. Then send the item of the first conformance test.

- With the name of the tag, the client disconnects.
- With the list of the members, the client stays connected.
- With the full packet and the name of the tag, the client stays connected.

Do the same with a set of one member and with an empty set. The client stays connected. The scenes
`item-tag`, `item-list`, `item-one` and `item-empty` of
`docs/spec/fixtures/registry/short-update-tags-scenes.jsonl` hold the results.

**Experiment for an NBT set** (the same folder): connect a vanilla client of each protocol from 775
to 778. For the last two rows, use the protocols 775 and 778. Send a `system_chat` packet for each
row of the table. Its text has a hover event with the action `show_item`, the item
`minecraft:stick` and the component `minecraft:can_break`. After each packet, the player jumps.

| Scene | `blocks` of the component | Result |
|-------|---------------------------|--------|
| `nbt-list` | a list of two known keys | the client stays connected |
| `nbt-one` | the String of a known key | the client stays connected |
| `nbt-one-list` | a list of one known key | the client stays connected |
| `nbt-empty` | an empty list | the client stays connected |
| `nbt-unknown` | a list of a known key and an unknown key | the client disconnects |
| `nbt-stay`, with the short packet | the name of a tag that stays | the client stays connected |
| `nbt-tag`, with the short packet | the name of a left-out tag | the client disconnects |

**Experiment for the forms of a release:** on a vanilla server of each protocol of the scenes, put a stick with the component in a chest with `/item replace`. Then read the chest with
`/data get`. The scenes with the prefix `command-` hold the results. `accepted` is false when the
server reports a malformed component.

- The server accepts a list of two keys, a list of one key and an empty list.
- It writes the set of one key as a String, and the empty set as an empty list.
- The server refuses a list with an unknown key.
- To protocol 774, the server refuses a list in each field that accepts only a tag. From protocol
  775, it accepts the list. The scenes are `command-damage-list`, `command-pattern-list` and
  `command-bypass-list`.
- To protocol 774, the server accepts a list in each other set. The sets are in
  `minecraft:can_break`, `minecraft:can_place_on`, `minecraft:tool`, `minecraft:repairable`,
  `minecraft:equippable`, the effects of `minecraft:consumable` and `minecraft:death_protection`, the
  `type` of `minecraft:blocks_attacks`, and the component predicates.

**Experiment for the hash:** with the short packet, the player moves the item with the list form to
a different slot. Expected: the hash of `minecraft:can_break` in the container click packet is the
hash of the list form.

### REG-NET-009: Updates during play (short form)

Registry data is never sent in the play state. After every successful reload
(REG-RELOAD-001), the server sends a new full update tags packet (play
clientbound 138 in `packets.json`) to every connected player, with the same
content rules as REG-NET-008. The entries of synced registries cannot change
without a restart, so their ids stay valid.

The vanilla client applies a play-state update tags packet per registry: for each
registry the packet names, that registry's tags become exactly the packet's tags,
and a tag the packet leaves out no longer exists on the client. A registry that the
packet does not name keeps its previous tags. A registry with no tag at all is left
out of the packet (REG-NET-008), so on the client it keeps its previous tags; see
REG-RELOAD-003 for when that matters. The same content rules give the
configuration-state and the play-state packet; only the packet id differs. REG-NET-013
states the content of the two packets when the user configures the short packet.

A record can leave out a tag that a default item component references. In the play
state, the vanilla client then stays connected. This is different from the
configuration state, where the client disconnects (REG-NET-007). The client does not
resolve the item components again. The component keeps its reference, and the
reference matches no entry. For example, a diamond axe then breaks a note block with
the speed of an empty hand. The use of the item on a block does not change.

A conforming client keeps the name of a left-out tag, and the tag then has no members. An
absent tag and a tag with no members match the same entries (REG-DEV-004).

Provenance: `source_suggested_black_box_confirmed` for the packet with the absent tag and
for the replacement of the block tags (the scenes `joined-axe` and `tags-in-play` of
`docs/spec/fixtures/registry/reconfiguration.jsonl`). `design` for the conforming
client. `source_suggested` for the other parts. Kind: wire for the packet of the server,
semantic for the client, deviation for the left-out tag (REG-DEV-004). Confidence: high for the
confirmed parts, medium for the others.

**Experiment for the packet of the server:**

1. Add a block tag file to a world pack.
2. Run `/reload`, and capture the packets.

Expected: the capture shows one play `update_tags` packet that includes the new tag.

**Experiment for the absent tag** (`tools/vanilla-server/experiments/reconfiguration/`):

1. Connect a vanilla client through a proxy, in survival mode, with a diamond axe.
2. Press the use key on a note block, then break the block.
3. Send a play-state `update_tags` packet. Give the block registry only the tag
   `minecraft:climbable`, with the one member `minecraft:air`.
4. Hold the jump key.
5. Press the use key on a second note block, then break the block.

Result: the client stays connected, and the player climbs in the air. The client sends
`use_item_on` before and after the packet. The first block breaks after 2 ticks, and the second
after 24 ticks.

### REG-NET-010: Wire layout (short form)

`VarInt` is the protocol's variable-length integer. A string is a `VarInt`
length followed by UTF-8. An identifier is a string.

- `select_known_packs` (both directions): `VarInt` count, then per pack: namespace string, id string, version string. The serverbound count is at most 64.
- `registry_data`: the registry id, a `VarInt` entry count, then per entry: the key, a boolean "data present", and, if present, one network NBT value. A network NBT value is a type byte and a payload, with no root name.
- `update_tags`: a `VarInt` registry count, then per registry: the registry id and a `VarInt` tag count. Per tag: the tag id (without `#`), a `VarInt` member count, and that many `VarInt` member ids.

Limits:

| Quantity | Limit | Outcome past it |
|----------|-------|-----------------|
| entries in one registry, at load | none beyond the `VarInt` range of ids | — |
| entries in one `registry_data` packet | none | — |
| tags per registry, members per tag, registries in `update_tags` | none | — |
| identifier or other string on the wire | 32 767 characters, and at most three bytes per character in UTF-8 | the receiver rejects the packet |
| network NBT value of one entry | 2 097 152 bytes of accounted size, nesting depth 512, checked by the receiver per entry | the receiver rejects the packet |
| one framed packet, after compression | 2 097 151 bytes (a three-byte length prefix) | the sender fails to encode it and the connection closes |
| one packet before compression, with compression on | 8 388 608 bytes | the sender fails to encode it and the connection closes; the vanilla client does not check this limit on what it receives |

There is no limit on the number of entries or tags at load time; a registry that
is too large to send fails only when a client joins. The server never splits a
registry over several packets (REG-NET-005).

Provenance: `source_suggested`. Confidence: medium. Experiment: decode a capture
with this layout and check that the whole frame is consumed. For the limits:
a world pack with 20 000 `painting_variant` entries, each with a long `title`
text, sized so that the `registry_data` packet exceeds 2 097 151 bytes after
compression. Expected: the server starts and a joining client fails in
configuration.

### REG-NET-011: Wire layout of the enabled features

- **Observer:** the vanilla client.
- **Behavior:** `update_enabled_features` has a `VarInt` count, then that number of identifiers.
  Each identifier is the id of an enabled feature (REG-NET-001, step 1).
- **Versions:** the layout is the same from protocol 772 to protocol 778. Each hop of
  `translation-<v>.md` keeps the body. The versions between 772 and 778 are `source_suggested`.
- **Example:** the vanilla server with no experimental pack sends one identifier,
  `minecraft:vanilla`. The body is `01 11` and then the 17 bytes of `minecraft:vanilla`.

Provenance: `source_suggested_black_box_confirmed`
(`crates/data/protocol/mcrs_minecraft_protocol_translation_core/tests/fixtures/772.cap` and `778.cap`,
recorded sessions of 772 and 778, each with the body of the example). Kind: wire. Confidence:
high.

### REG-NET-012: The enabled features of a connection

- **Observer:** a player who sees the creative screen.
- **Inputs:** an `update_enabled_features` packet, or a `finish_configuration` packet.
- **Behavior:**
  1. A new connection has the set `minecraft:vanilla`.
  2. Each `update_enabled_features` packet replaces the whole set. A packet with no identifier
     gives the empty set.
  3. The order of the identifiers and a repeated identifier have no effect.
  4. The set takes effect at `finish_configuration`.
- **Postconditions:**
  - A later configuration phase with no `update_enabled_features` keeps the set.
  - The end of the connection drops the set.
- **Unknown flags:** the set keeps an identifier that the game does not define (REG-DEV-002).

Provenance:

- `source_suggested_black_box_confirmed` for steps 1 and 2, for a repeated identifier, and for a
  later phase that keeps the set. The fixture is
  `docs/spec/fixtures/registry/reconfiguration.jsonl`.
- `design` for the unknown flags.
- `source_suggested` for the other parts.

Kind: semantic; deviation for the unknown flags (REG-DEV-002). Confidence: high for the confirmed
parts, medium for the others.

**Experiment** (`tools/vanilla-server/experiments/reconfiguration/`):

1. Connect a vanilla client through a proxy that drops `update_enabled_features`.
2. Give the player a stone, and turn the player to a note block.
3. Press the use key.
4. Send the client through a configuration phase with the packets of the table.
5. Press the use key again.
6. Do steps 4 and 5 for each row after `joined`, in this order.

The client sends `use_item_on` only when the set has the features of the stone.

| Scene | `update_enabled_features` packets | `use_item_on` |
|-------|-----------------------------------|---------------|
| `joined` | none, in the first phase | sent |
| `features-none` | the empty set | not sent |
| `features-kept` | none | not sent |
| `features-last` | the empty set, then `minecraft:vanilla` | sent |
| `features-last-none` | `minecraft:vanilla`, then the empty set | not sent |
| `features-repeated` | `minecraft:vanilla` two times in one packet | sent |

**Experiment for the end of the connection:**

1. Give a vanilla client the empty set, and close the connection.
2. Connect the client again with no `update_enabled_features`.
3. Press the use key.

Expected: the client sends `use_item_on`.

---

## 9. Reload

### REG-RELOAD-001: What `/reload` re-reads

- **Inputs:** `/reload`, or `/datapack enable|disable`, which reload with the new selection.
- **Behavior:**

| Content | Re-read on reload? |
|---------|--------------------|
| entries of stage 3 registries | yes |
| entries of stage 1 and 2 registries | no. Changes apply at the next server start |
| tags of every registry (static, stage 1, stage 2, stage 3) | yes |

  - The stack used for the reload is the current selection, plus available packs that are neither selected nor in `Disabled` (for `/reload`), or the current selection with the pack added or removed (for `/datapack`). It is used for tags and stage 3 entries only.
  - On success, the server switches to the new data, records the new selection (REG-SAVE-001) and resends tags (REG-NET-009).
  - On failure, see REG-ERR-004.
  - The world's enabled features do not change on reload (REG-NET-001).
- **Postconditions:**
  - After any reload, successful or not, the entry set, the decoded value of every entry and the numeric id of every entry of every stage 1 and stage 2 registry are identical to those loaded at server start. This holds even when their files changed on disk, when a pack that provides such entries was enabled or disabled, and when one of those files no longer parses. Every synced registry is in stage 1, so its wire ids and contents stay valid for the whole session.
  - The known-pack offer and the attribution of stage 1 entries stay those of the stack loaded at server start (REG-NET-002).
- **Edge cases:** enabling a pack that adds a biome or a damage type has no effect on those registries until restart, but the pack's tags apply at once.
- **Conformance tests:**
  - **Input:** while running, add `damage_type/t.json` and run `/reload`.
  - **Expected:** `/damage @s 1 t:t` reports an unknown damage type until restart.
  - **Input:** while running, change `message_id` in a world pack's `data/t/damage_type/x.json`, and replace the content of `data/t/damage_type/y.json` with `{`. Run `/reload`.
  - **Expected:** the reload succeeds; a new client receives `t:x` with the old `message_id` and `t:y` unchanged, at the same ids as before.

Provenance: `source_suggested`. Confidence: medium. Experiment: as in the
conformance tests.

### REG-RELOAD-002: Tag errors on reload

- **Behavior:**
  - On reload, the tags of every registry, data-pack registries included, follow the left-hand column of REG-TAG-006. A required element that is absent makes the tag fail, which is logged, and the reload continues.
  - At startup, the same file in a data-pack registry fails the load.
- **Experiment:** start with a valid pack, then edit `tags/damage_type/t.json` to name `t:nope` and run `/reload`. Expected: the reload succeeds, `#t` is missing from the next update tags packet, and an error is logged. A restart with the same file fails.

Provenance: `source_suggested`. Confidence: medium.

### REG-RELOAD-003: Tags that no longer exist after a reload

- **Inputs:** a successful reload after which a tag T of registry R that existed before does not exist: its files were removed or hidden by a filter, or it failed (REG-RELOAD-002).
- **Relevant state:** entries of stage 1 and 2 registries that were loaded at start and reference T, either as an entry set backed by T (REG-REF-001) or as a tag member.
- **Preconditions:** the reload succeeded. A failed reload changes nothing (REG-ERR-004).
- **Behavior:**
  - T has no members. Every test of an entry against T is false, and every use of an entry set backed by T sees an empty set.
  - This includes entry sets inside stage 1 and 2 entries loaded at start: they are not re-decoded, but they follow T's current members.
  - A lookup of T by id, for example in a command, reports an unknown tag.
  - T is absent from the update tags packet sent after the reload and from every later one, until T exists again.
  - A tag that exists again after a later reload has its new members, and entry sets backed by it follow them.
- **Ordering constraints:** none beyond REG-NET-009: the update tags packet is sent after the switch to the new data.
- **Numeric semantics:** none.
- **Postconditions:** the members of an entry set backed by a tag are always the current members of that tag, at all times between reloads.
- **Edge cases:**
  - The game itself is not consistent here: an entry set backed by a vanished tag still enumerates its old members, while a test of membership is false. This specification requires the consistent rule above; it is a minimum for this specification, not a claim about the game.
  - When R ends up with no tag at all after the reload, the game keeps all of R's previous tags unchanged and keeps sending them; it replaces a registry's tags only when the reload produced at least one tag for it. This specification does not follow that: R's tags are all absent, as above. The difference shows only for a registry that loses its last tag.
  - Whether a vanilla client that joins after the reload then fails to load a synced entry that references T is open (OQ-04).
- **Invariants:** a tag absent from update tags is never used by the server to match anything.
- **Conformance tests:**
  - **Initial state:** a world pack defines `data/t/tags/item/t.json` = `{"values": ["minecraft:stone"]}` and an enchantment `t:e` with `"supported_items": "#t:t"`, and the server is started.
  - **Input:** hide the tag with a filter pack and run `/datapack enable` on it.
  - **Expected:** the reload succeeds; `/enchant @s t:e` holding stone fails as an unsupported item; the next update tags packet has no `minecraft:t` in `minecraft:item`; `/execute if items entity @s weapon.mainhand #t:t` reports an unknown tag.

Provenance: `source_suggested` for the game's behaviour in the edge cases;
the main rule is a decision of this specification. Confidence: medium.
Experiment: the conformance test on a vanilla server, plus a second run that
starts with a world pack whose only content is `data/t/tags/sound_event/s.json` (vanilla has
no `sound_event` tag), removes that file and runs `/reload`, capturing update tags:
the game is expected to keep sending `minecraft:sound_event` with `t:s`.

---

## 10. Persistence

### REG-SAVE-001: Pack selection in `level.dat` (short form)

`level.dat` stores:

- `DataPacks: {Enabled: [<pack id>...], Disabled: [<pack id>...]}`. `Enabled` is in pack stack order, lowest priority first. `Disabled` lists the available packs that are not enabled.
- `enabled_features: [<feature id>...]`.

When `DataPacks` is absent, the default is `Enabled: ["vanilla"], Disabled: []`.
The selection is written back after every successful reload or pack change.

Provenance: `source_suggested`. Confidence: medium. Experiment: read `level.dat`
with an NBT viewer before and after `/datapack enable "file/x"`.

### REG-SAVE-002: No data-pack registry ids on disk (short form)

The save refers to entries of data-pack registries by key, never by numeric id.
This covers biome palettes in chunk sections, dimension keys, and entity variant
fields. A world therefore stays valid when packs that shift the ids
(REG-ENTRY-004) are added or removed.

Provenance: `source_suggested`. Confidence: medium. Experiment: create a world
and save it. Add a pack with `worldgen/biome/aaa.json`, which shifts every
vanilla biome id, and restart. Existing chunks keep their biomes (check with
`/locate biome` and F3).

---

## 11. Unresolved


- **OQ-02: Cycles with only optional edges** (REG-TAG-007). Open for the game's behaviour; REG-TAG-007 fixes a local rule meanwhile.
  - **Question:** with `#t:a = [x, {"id":"#t:b","required":false}]` and `#t:b = [y, {"id":"#t:a","required":false}]`, which tag includes the other, and is the choice stable across restarts and tag names?
  - **Experiment:** repeat with renamed tags (`t:a`/`t:b`, `t:b`/`t:a`, `u:q`/`v:q`), with a three-tag cycle, and with the tags of the cycle defined in different packs, over several restarts, capturing update tags each time. If the results vary, conformance only requires "exactly one includes the other", and the local rule of REG-TAG-007 stays. If they follow a fixed rule, that rule replaces the local one.
- **OQ-03: Schema-invalid tag file and tag existence** (REG-TAG-003, REG-TAG-004). Answered as `source_suggested`: the tag exists, empty. Kept until the experiment confirms it.
  - **Question:** when the only file for `#t:x` is valid JSON but invalid as a tag file, for example `{"values": [3]}`, does `#t:x` exist as an empty tag or not at all?
  - **Experiment:** `/execute if block ~ ~ ~ #t:x` reports either "false" or "unknown tag", and a capture of update tags shows whether `t:x` appears with zero members. Compare with a file that is syntactically invalid JSON (expected: unknown tag, absent from update tags).
- **OQ-04: Reload removes a tag that a stage 1 entry references** (REG-RELOAD-001, REG-RELOAD-003, REG-NET-007). Open for the client; REG-RELOAD-003 fixes the server's minimum.
  - **Question:** after `/reload` removes `#minecraft:exclusive_set/armor`, does a newly joining vanilla client, which receives an update tags packet without that tag, fail to load the enchantments that reference it?
  - **Experiment:** start with the tag, then hide it with a filter pack and `/reload`. Join with a new client, and capture the update tags packet and the client outcome. Also, before joining, combine two armor enchantments on an anvil on the server to see whether the old exclusivity still applies.
- **OQ-06: Order of registry data packets** (REG-NET-004, REG-NET-007).
  - **Question:** does a vanilla client accept the synced registries in a different packet order, or split across several packets?
  - **Experiment:** a scripted server sends the 34 packets in reverse order, and also splits `minecraft:worldgen/biome` into two packets. Observe whether the client joins and whether biome ids match. Whatever the result, a conforming client accepts both (REG-NET-007), and a conforming server sends the order of REG-NET-004 with one packet per registry.
- **OQ-07: Filter matching details** (REG-PACK-004).
  - **Question:** confirm unanchored matching, and confirm that a namespace pattern and a path pattern from different block entries combine.
  - **Experiment:** use only non-vanilla namespaces, so that no vanilla registry can become empty. The stack is `[vanilla, file/a, file/b]`. `file/a` provides `t:damage_type/x`, `u:damage_type/x` and `u:damage_type/y`. `file/b` has the filter `[{"namespace":"^t$","path":"^zzz$"},{"namespace":"^u$","path":"^damage_type/x\\.json$"}]`. Under either reading `u:x` is hidden and `u:y` is kept. If the patterns combine, `t:x` is hidden too (its namespace matches the first pattern and its path the second); if they do not, `t:x` is kept. Separately, filter `{"path":"black"}` and check whether `cat_variant/all_black.json` is hidden (expected: yes, since `black` occurs in it), which confirms unanchored matching.
- **OQ-08: Reference cycles between entries** (REG-REF-002).
  - **Question:** is an entry that references itself, directly or through other entries of the same registry (for example density functions), rejected at load, or only when it is used?
  - **Experiment:** a pack with `worldgen/density_function/t/a.json` = `"t:t/b"` and `t/b.json` = `"t:t/a"`, and a second pack with the self-reference `t/a.json` = `"t:t/a"`. Start the server, then create a world whose noise settings reference `t:t/a`.
- **OQ-09: Tags that the client of an older release reads** (REG-NET-013).
  - **Question:** which tags does the code of the vanilla client read by name in the protocols 769 to 774? The client list covers no such protocol, so these clients receive the full packet.
  - **Experiment:** connect a client of each release through the proxy of `tools/vanilla-server/experiments/reconfiguration/`. Leave out one tag in each run, and compare the predicted result with the result of the full packet. A failed join shows only the references of the data, not the tags that the code reads.

---

## 12. Intentional deviations

### REG-DEV-001: The overlay name `..`

- **Rule:** REG-PACK-005, the `overlays` section, for both pack types.
- **Reference:** the name is valid. For a directory pack, the overlay reads the directory that holds the pack, so it reads files outside the pack. For a `.zip` pack, the overlay has no file. RPL-EXP-08 of `resource-pack-layers.md`, step 21, shows this.
- **Reason:** a pack must not read a file outside its own root.
- **Visible to the client:** yes, for a pack with such an overlay. With mcrs, the pack is not available.
- **Bug reference:** none.
- **Test:** a differential test does not compare a pack with this overlay name.

### REG-DEV-002: An unknown enabled feature

- **Rule:** REG-NET-012, the unknown flags.
- **Reference:** the vanilla client drops an identifier that it does not know.
- **Reason:** content of a plugin can need a flag of that plugin.
- **Visible to the client:** no. No content of the game needs such a flag.
- **Bug reference:** none.
- **Test:** a differential test does not send an unknown identifier.

### REG-DEV-003: Tags of a static registry that a phase with registry data does not name

- **Rule:** REG-NET-007, the conforming client.
- **Reference:** a static registry that has no record, or a record with zero tags, keeps the tags that it had. These tags can come from an earlier phase or from an earlier connection.
- **Reason:** the tags of one server must not change the result on another server.
- **Visible to the client:** only with a server that sends registry data and leaves out the tags of a static registry. A vanilla server sends all tags in each phase.
- **Bug reference:** none.
- **Test:** a differential test does not leave out the record of a static registry in a phase with registry data.

### REG-DEV-004: A tag that a play-state update leaves out

- **Rule:** REG-NET-009, the conforming client.
- **Reference:** the tag no longer exists. A later configuration phase with no registry data then fails when a default item component references the tag (REG-NET-007).
- **Reason:** the item components resolve against the tags of the connection, and a missing tag is a failure there.
- **Visible to the client:** only when a server leaves out such a tag in the play state and then sends a phase with no registry data. The mcrs client joins again.
- **Bug reference:** none.
- **Test:** a differential test does not send that sequence.

### REG-DEV-005: The short update tags packet

- **Rule:** REG-NET-013 and REG-NET-014. The deviation applies only when the user turns the setting on.
- **Reference:** the vanilla server sends each tag of each static and synced registry (REG-NET-008), and it keeps the name of a tag in each later packet.
- **Reason:** each join sends the packet, and most of its tags have no reader in the client. An encoded stack goes to clients with different protocols and different tags, so it has one form for all of them. REG-NET-013, condition 7, keeps the tags of two registries, because the protocols 769 to 774 accept no list in their fields.
- **Visible to the client:** yes, in these places:
  - The chat screen does not suggest a left-out tag in a command, and it shows no such tag as valid. The server still accepts the tag.
  - The debug screen does not show a left-out tag for the block, the fluid or the entity that the player looks at.
  - A search for `#<tag>` in the creative inventory does not find a left-out tag.
  - An item model of a resource pack can test an item component against a left-out tag. The test is then false.
  - A saved toolbar of the creative inventory can hold an item that names a left-out tag. The client shows an empty slot for that item.
  - A mod of the client that reads a left-out tag of the namespace `minecraft` finds no members.
  - An item that comes back from a creative client has the list form for each set that REG-NET-014 sends in that form. A later change of the tag does not change that item.
  - After a reload, an item that the client holds has the former members of a tag until the server sends the item again.
  - A list can have an entry that the release of an older client lacks. The client then holds the substitute, so its click hash differs, and the server sends the slot again after each click.

  Condition 6 of REG-NET-013 prevents the first six results for the tags that the user adds.
- **Responsibility of a plugin:** a plugin can send its own encoded packet, its own encoded stack or its own encoded text. The server does not change it. When it names a left-out tag, the client disconnects. The plugin must write the list form, or the user must add the tag (condition 6).
- **Bug reference:** none.
- **Test:** a differential test of the update tags packet runs with the setting off.
