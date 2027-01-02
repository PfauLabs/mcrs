# mcrs_minecraft_update

Moves the repository to another Minecraft version. It replaces the version
file, the client jar descriptor, the generated reports and the block and item
definitions from the game itself, and it regenerates the fixtures that were
captured from the game. It ports no code: what the new version changes in the
Rust crates is found by the tests it breaks and by the diffs it prints.

## Where the version lives

`assets/minecraft/version.json` is the only statement of the version. It is the
file of the same name from the client jar, copied byte for byte, and
`mcrs_minecraft_core::VERSION` embeds it. Nothing else states the version or
one of the values in it:

- A test of the core crate fails when a Rust, TOML or Gradle source file
  contains one of its values.
- `tools/vanilla-oracle` reads the game version from the file when Gradle
  configures it.
- The world plugin refuses to start on a data pack whose `version.json`
  differs from the one the binary embeds.
- Chunks, save files and templates written at another `DataVersion` fail to
  load. There is no datafixer. Worlds written between an update and the ports
  that follow it are not worth keeping.

## Where the data pack lives

The game's data pack is not in the repository. Every consumer reads the
`data/minecraft` tree and `version.json` of the client jar that
`crates/data/registry/mcrs_minecraft_client_jar/src/release.json` describes. They read it
straight from the jar (`mcrs_minecraft_client_jar::vanilla_pack`), which is
served as the `minecraft` directory of the pack root. The server takes it
from `ServerCorePlugin::data_pack`: an opened pack, or by default the client
jar of a launcher's installation or else a download. The tests read the same
jar: the nextest setup script installs the jar before any test runs. The
resource pack is read from the same jar.

`assets/minecraft` holds only `version.json`. Local data lives in packs under
`assets/mcrs/datapacks/`, layered over the game's data pack, and the update
never touches them.

`mcrs_minecraft_worldgen_builtin` builds the entries of
`worldgen/density_function`, `worldgen/noise_settings`, `worldgen/noise`,
`worldgen/template_pool`, `worldgen/biome` and the village templates of
`structure`. A built entry replaces the game's file of the same name, and a file
of a local pack replaces the built entry. A test of that crate compares every
built entry with the game's file and fails, naming each one, when they differ:
after an update, port the difference into the code.

## Updating

```sh
cargo run -p mcrs_minecraft_update -- <version id> [--allow-dirty] [--diff-out <directory>]
```

The version id is the only argument, for example `26.4-snapshot-7`. The
options are:

- `--allow-dirty` lets the update run when the version file, the reports, the
  definitions, the descriptor or the font hint have uncommitted changes. Without it the tool prints those changes and
  stops before it writes anything, so that the diffs below can be read from git.
- `--diff-out <directory>` also writes the three diffs to `protocol_id.txt`,
  `definitions.txt` and `names.txt` in that directory.

The steps, in order:

1. Fetch Mojang's version manifest and find the id in it. The package descriptor
   it points at must match the SHA-1 the manifest gives, and the client jar must
   match the size and SHA-1 of the package descriptor. The jar is cached in the
   launcher directory (`versions/<id>/<id>.jar`) and downloaded only when no
   verified copy is there.
2. Read `version.json` from the jar and stop if its id is not the requested one.
3. Write `version.json` of the jar to `assets/minecraft/version.json`.
4. Write `crates/data/registry/mcrs_minecraft_client_jar/src/release.json`, the descriptor of
   the jar, its central directory, its data pack entries and the package descriptor,
   `crates/data/registry/mcrs_minecraft_client_jar/src/font_hint.json` and
   `crates/data/registry/mcrs_minecraft_client_jar/src/index_objects.json`, the font and
   title background folders of the asset index the package descriptor names.
5. Run the game's data generator through the `dumpReports` task of
   `tools/vanilla-oracle` and the `dumpDefinitions` task, both into temporary
   directories.
6. Compare the dumped block definitions with the `blocks.json` the generator
   wrote and stop on any disagreement: both name the same blocks, the reported
   state ids are a gapless range, and for every block the state count, the id of
   every state computed from the declared property order and the default state
   agree. `blocks.json` is checked here and not stored.
7. Store `registries.json`, `packets.json` and `datapack.json` in
   `assets/mcrs/reports`, and replace `assets/mcrs/block_definition`,
   `assets/mcrs/item_definition` and `assets/mcrs/registry_definition` (the game
   rules, the effects of each potion and the colour of each effect) with what
   the dump wrote, including the README of the block definitions.
8. Write `assets/mcrs/reports/names.json` from the jar (see below), then
   regenerate the registry key sources from the three reports and the
   definitions `game_rule.json`, `potion.json` and `mob_effect.json` of
   `assets/mcrs/registry_definition`.
9. Write `assets/mcrs/reports/creative_tabs.json` from a run of the game (see
   below).

Three diffs are printed, and each is computed before the files it describes are
replaced:

- The `protocol_id` diff compares the new `registries.json` with the stored one:
  every registry entry whose protocol id moved, was added or was removed.
- The definition diff lists, per file of the block and item definitions, which
  fields were added, removed or changed, and counts the files that changed only
  in how they are written.
- The names diff lists the entries and tags the new `names.json` adds (`+`) or
  drops (`-`) against the stored one; a tag is written with a leading `#`.

The Gradle tasks run through `tools/vanilla-oracle/gradlew` with `--no-daemon`.
The first run downloads the game and its libraries.

## Reports of any release

```sh
cargo run -p mcrs_minecraft_update -- reports <version id> --out target/update-reports/<id>/out
cargo run -p mcrs_minecraft_update -- translation <version id>...
```

`reports` resolves the release in the launcher manifest, checks the package descriptor against the
manifest SHA-1, downloads the server jar and checks its SHA-1 and size. It caches the jar under
`target/update-reports/<id>/`, runs the data generator of the jar with `java` from the path, and
writes the generator output into the directory. It does not touch `assets/minecraft/version.json`.
It writes no tracked file when the directory is under `target/`. A directory elsewhere can hold
tracked files, and the generator overwrites them.

`translation` runs that for each release and writes the tables of one protocol under
`assets/mcrs/protocol_translation/<protocol>/`. The protocol is the one the jar states in its `version.json`.
Name one representative release for each protocol; two releases of one protocol are an error. The
files are:

- `schema.json`: protocol, release, world version, jar SHA-1 and size, the source of the item
  defaults and the SHA-256 of each report file of the run.
- `packets.json`: the packet names of each `state/direction`, in packet id order.
- `registries.json`: the entry names of each built-in registry, in protocol id order.
- `data_registries.json`: the names of the data registries of `datapack.json` that have elements, sorted.
- `core_entries.json`: the entry names of each registry that the server sends, from the core data pack
  in the jar, sorted. The generator derives from it the entries that a newer release adds.
- `core_tags.json`: the tags of each registry that an entry of the core data pack, a recipe of that
  pack or a default item component references.
- `blocks.json`: one row for each block with its first state id, the offset of its default state
  and its properties in state order. The tool checks that the states of each block are the
  product of its properties, last property fastest, and that the ids are dense.
- `item_defaults.json`: the default components of each item in item id order. A release that
  writes `items.json` is the source; else the files of `minecraft/components/item`; else the run
  fails.

The tool fails when an id is not dense, a state breaks the property order, or a source is absent.
The output holds no clock value, so a second run writes the same bytes. The tool needs Java 25 for
every release 1.21.4 to 26.4.

## The names report

```sh
cargo run -p mcrs_minecraft_update -- names
```

`assets/mcrs/reports/names.json` lists, per registry, the names of its entries
and the names of its tags, in sorted order. The vanilla names come from the
client jar that `release.json` names, never from the built-in crate. The entries are those of every registry that `datapack.json`
marks as having elements; a registry with elements and no file in the jar is
listed empty. The tags are those of every registry with a tag file below
`data/minecraft/tags/`. `minecraft:dimension` has no files of its own: its
entries are the dimensions named by the world presets. The experimental packs
under `data/minecraft/datapacks/` contribute nothing.

The `names` command reads the stored `datapack.json`, verifies the jar against
the descriptor, prints the names diff and writes the report. It touches neither
`assets/minecraft/version.json`, the descriptor nor another report, and it runs no Gradle
task. A second run over the same jar prints `names diff: 0 rows` and leaves the
file unchanged.

## The creative report

```sh
cargo run -p mcrs_minecraft_update -- creative-tabs
```

`assets/mcrs/reports/creative_tabs.json` holds the stacks of each items tab of the
creative screen and the feature flags of each item that needs a flag other than
`minecraft:vanilla`. The data pack does not contain the tab lists, so the task
`dumpCreativeTabs` of `tools/vanilla-oracle` takes them from a run of the game on
the vanilla data pack with each feature flag on. `docs/spec/client-creative-inventory.md`,
CCI-CNT-001, states the shape.

The command runs that task, reads its output with `mcrs_minecraft_creative_report`
and stops if the reader rejects it. Then it replaces the stored report. The tabs are
in the order of the registry, and the items and the keys of each stack are in
sorted order, so a second run gives the same bytes. A full
update writes this report after the names report. The reader knows the tabs from
the registry key sources that the binary was built with. When a version adds or
renames a tab, the full update stops at this step with an unknown tab. Run
`creative-tabs` again: the rebuild takes the new key sources.

## The Bedrock files

```sh
cargo run -p mcrs_minecraft_update -- bedrock <tag>
```

`crates/data/registry/mcrs_minecraft_client_jar/src/bedrock_objects.json` pins the files of
`Mojang/bedrock-samples` that the client fetches at run time: the tag, and the path, SHA-1 and size of
each file. The path is `bedrock/` and then the path under `resource_pack`. The repository holds no
file of the pack.

The command makes a sparse checkout of the tag with `git`. It reads the client entity files of the
frog, the pig, the player and the warden. It takes the newest file of each entity. Then it lists:

- the entity file;
- each file that defines a geometry, a legacy geometry parent, an animation, an animation
  controller or a render controller that the entity names;
- each PNG texture that the entity names;
- the slim player geometry `geometry.humanoid.customSlim`.

The command prints each name that the pack does not define. The player entity of the pack names some
such animations and controllers.

## The entity type table

```sh
cargo run -p mcrs_minecraft_update -- entity-types
```

`crates/data/entity/mcrs_minecraft_entity_kind/src/entity_type_table.rs` holds the width, the height,
the eye height, the baby size and age scale, the tracking range in columns, the update interval in
ticks, the class, the fire immunity, the peaceful rule and the summonable flag of each entity type,
in the order of the protocol ids of `EntityType`. The command reads
them from the fixture `entity_types`, which the task `dumpEntityTypes` of `tools/vanilla-oracle`
captures from the game.

The class comes from the part `default_attributes` of the fixture `attributes`. A type with a row is
living. A living type that has `minecraft:follow_range` is a mob. A type without a row is neither.

The command stops when `entity_types` lacks a type of the registry, or when a fixture has a type that
the registry lacks. Run it after `recapture entity_types` and after `recapture attributes`.

## The registry key sources

```sh
cargo run -p mcrs_minecraft_keys_generator
```

The update and the `names` command end by writing the registry key sources
from `registries.json`, `datapack.json` and `names.json`, and from
`game_rule.json`, `potion.json` and `mob_effect.json` of
`assets/mcrs/registry_definition`: they run the key generator, which reads the stored reports
and definitions alone. A source file the generator no longer produces
is deleted. Never edit a generated source by hand.

`OWNERS` in `tools/mcrs_minecraft_keys_generator/src/owners.rs` names, per registry, the crate that owns it and its
value type: a type the crate defines, or, for a static registry with entries, an
enum the generator writes. An owned registry is keyed in flat modules of its
owner: `src/registry_keys.rs` holds the `RegistryKey` and its `Registered`
implementation, and each registry gets `src/<registry>_keys.rs` and, with tags,
`src/<registry>_tag_keys.rs`. The owner declares these modules in its own
`lib.rs`; the generator stops and names a declaration that is missing. The
modules are:

- a static registry with entries is a `mcrs_minecraft_registries::static_registry!` enum of its
  entries, numbered by protocol id, with their locations in `ENTRIES`. In a
  `no_std` owner the enum has only the items of `static_registry_core!`, and
  the items of `static_registry!` when the owner's feature `std` is on. An
  owner that `OWNERS` marks as `NoStdEnum` depends on
  `mcrs_minecraft_static_registry` and declares the feature
  `std = ["mcrs_minecraft_static_registry/std"]`;
- a static registry that `OWNERS` marks as `Reported` is an empty enum in
  `registry_keys.rs`. No crate reads the protocol id of its entries at compile
  time. The catalog lists it as `Names::Reported`, and the load reads its names
  from `registries.json` in the order of the protocol ids. Its module holds
  `ResourceKey` constants only for the name prefixes that `NAMED_ENTRIES` of
  `tools/mcrs_minecraft_keys_generator/src/key_module.rs` lists, because a constant with no reader is not written;
- a data registry with entries in `names.json` is a module of `ResourceKey`
  constants, except `minecraft:recipe` and `minecraft:advancement`.

`KEY_CRATES` in `tools/mcrs_minecraft_keys_generator/src/owners.rs` lists the owners that hold nothing but generated
files. The generator writes every file of the `src/` of such a crate, `lib.rs`
included, deletes a file it no longer writes, and spells the enum macro as
`mcrs_minecraft_static_registry::static_registry!`. A key crate depends only on
`mcrs_minecraft_resource` and `mcrs_minecraft_static_registry` with its feature `std`. The one
exception is `mcrs_minecraft_entity_type_key`: `ENUM_ATTRIBUTES` of
`tools/mcrs_minecraft_keys_generator/src/key_module.rs` puts a `Component` derive on `EntityType`
behind its feature `bevy`, so that crate also depends on `bevy_ecs` when the feature is on.

Each row of `OWNERS` states in `constants` which constant files the owner needs:
`Keys`, `Tags`, `Both` or `None`. A row states a file only when a crate reads
it. The generator writes the other files of that owner no more and deletes
those it wrote before. A registry with an `Enum` value type needs `Keys`, because
its `ENTRIES` is the list that the catalog reads; the generator refuses a row
that says otherwise.

`crates/data/registry/mcrs_minecraft_keys` keys only the static registries no crate owns, with
locations in place of typed keys. It holds a module of entry constants only for a registry in
`TYPED_READERS` of `tools/mcrs_minecraft_keys_generator/src/key_module.rs`, because a crate reads those constants. A data registry
that no crate owns gets no name there, because nothing reads it. The keys crate holds no tags
module. A registry with tags in `names.json` gets a tags module of `TagKey` constants,
`<module>_tag_keys`, in an owner whose row states `Tags`, so `block_tag_keys::LOGS` and
`item_tag_keys::LOGS` are two constants of two registries. A constant is the entry
path in upper case with `/`, `.` and `-` as `_`; the jukebox songs `5`, `11`
and `13` become `FIVE`, `ELEVEN` and `THIRTEEN`, and a `brigadier:` entry takes
the prefix `BRIGADIER_`. Any other digit-leading name, a namespace without a
rule and two names that make one constant stop the generator with the name.

`crates/data/registry/mcrs_minecraft_registry_catalog`, manifest included, is generated as
well: `STATIC_REGISTRIES` lists every static registry with its `ENTRIES` as
`Names::Listed`, or with `Names::Reported`. A static registry of the keys crate without a module
gets its name list as a `<KEY>_ENTRIES` constant of the catalog, in protocol id order. The
catalog depends only on the crates that own a static registry. An owner that
depends on the catalog cannot own a static registry. The catalog stays below
world generation: an owner in `OWN_LISTS` of `tools/mcrs_minecraft_keys_generator/src/owners.rs` gets the
`STATIC_REGISTRIES` of its own static registries in `registry_keys`, and the
catalog does not list them.

A test of this crate regenerates the sources from the stored reports and fails,
naming the first file that differs, if a checked-in source is not what the
generator writes.

## Recapturing fixtures

Some test fixtures are output of the game, taken by the oracle tasks of
`tools/vanilla-oracle`. After an update they are stale, and one command
regenerates them:

```sh
cargo run -p mcrs_minecraft_update -- recapture <fixture name>
cargo run -p mcrs_minecraft_update -- recapture --all
```

A recapture runs the fixture's Gradle task into a temporary directory, copies
the files it wrote to their fixture directories and records the fixture in
`tools/captures.json`. The table in `tools/fixtures.json` is the one place that
states a fixture's name, task and destination; this tool and the tests read it
through `mcrs_minecraft_captures`. With `--all` every fixture is recaptured in
turn, a failure does not stop the others, and the exit status is non-zero if
any failed. An unknown name prints the known names. The update command itself
recaptures nothing.

`tools/captures.json` maps each fixture name to the id of the corpus version it
was captured at. A test reads its fixture through `capture` of
`mcrs_minecraft_captures`. The read fails when the entry is not the id in
`assets/minecraft/version.json` or when the file has no entry for the fixture.
The error names the fixture and the recapture command. No check covers a fixture
that no test reads, or an entry that names no fixture.

A golden that carries its own cases is rewritten from them: the inputs are
kept and the game supplies every expected value. When the game rejects an input
it accepted at the previous capture, or accepts one it rejected, the run stops
and names the case (a golden without named cases prints the input itself), the
file stays as it was and nothing is recorded. The vanilla player file is such a
golden: its item stacks are rewritten through the game's item codecs and the
file is stamped with the game's data version.

Not regenerated from the current game and outside the fixture table: the Beta
fixtures (`beta_surface_corpus.json`, `beta_climate.json`,
`beta_draw_counts.json`), and the two light update fixtures of the protocol
crate, which are built by hand.

## After an update

A new snapshot may also need a few compile fixes in the worldgen oracles of
`tools/vanilla-oracle` before the fixtures can be recaptured; see its README.

## Requirements and limits

- JDK 25 on the path of Gradle.
- Network access to Mojang's metadata and downloads, and to the Fabric Maven
  repository, from which Gradle fetches Fabric Loom.
- One run at a time. Two runs of the tool against one working tree are not
  supported, and Gradle invocations against `tools/vanilla-oracle` are never run
  in parallel.
