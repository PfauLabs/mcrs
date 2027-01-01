# mcrs

A Minecraft **library**, server **and client** in Rust on Bevy ECS. Not a demo.
The server and the client are two consumers of crates that a proxy, a bot or a
world viewer must be able to take on their own. Assume every subsystem you
touch will be read by both processes and by code outside this repository.

- **Skills** live in `.agents/skills/<name>/SKILL.md`. `.claude/skills/` links
  to the same folders.
- **Domain rules** live in `.agents/rules/`. Claude Code loads
  `.agents/rules/*.md` by their `paths`; other tools read the rule whose
  `paths` match the crate.

## Layers

Each layer lives in `crates/<layer>/`. Each layer depends only on the layers
below it, with one exception: Rendering and Engine are siblings.
A user takes any prefix and pays for nothing above it.

1. **Base** (`base`): crates with no `mcrs` dependency. Math: numeric, random,
   Molang. Vocabulary: voxel positions, resource locations. No Bevy, no tokio,
   no files on disk.
2. **Wire** (`wire`): ids and positions, NBT, text, keys; codec traits and
   primitive codecs; framing, compression, encryption; the packets whose fields
   are not game data (handshake, status, login, configuration, and the
   play-state control packets), and the names of every packet table. No Bevy,
   no tokio, no files on disk.
3. **Network** (`network`): the connection state machine, login on both sides,
   Mojang authentication, proxy forwarding, raw frame passthrough, and the edge
   core: frames encoded once, subscriptions, per-connection encryption. tokio,
   no Bevy.
4. **Game data and rules** (`data`, `rules`): registries baked from the data
   pack; blocks, items, entities and the other value types with their dense
   tables and the packets that carry them; section storage, volumes and Anvil
   I/O. Beside them, rules crates: kernels and pure models without Bevy (block
   simulation, light propagation, movement, collision, inventory transactions,
   world generation). Rules depend on data, never the reverse. Usable without
   the engine.
5. **Engine** (`engine`): Bevy plugins for worlds, dimensions, chunk sources,
   players, events and commands, and the generic drivers of the kernels. No
   vanilla behaviour by default. Never depends on Rendering.
6. **Vanilla** (`vanilla`): behaviour crates without Bevy (what a block, an
   item or a mob does) and the removable plugins that wire that behaviour,
   gameplay, world generation and lighting into the engine. The plugin group
   `mcrs_minecraft_server` is here.
7. **Rendering** (`render`): meshing and pipelines over the data and rules of
   layers 1, 2 and 4. A sibling of Engine, above layer 4. Depends on none of
   Network, Engine, Vanilla and Applications.
8. **Applications** (`app`): the client, its GUI and control, the server
   settings, the console, the server binary, the examples.

Fixtures and developer tools live in `tools/`, outside the layers.

- Logic lives in crates without Bevy; Bevy crates schedule it and pass a query
  (`query.iter()`) straight in. A crate without Bevy holds no copy of ECS data:
  no table, roster or snapshot that exists so that a kernel avoids a query. A
  `bevy` feature on a crate below layer 5 adds derives, at most one resource
  and one message, is off by default and adds no system. One exception: a
  crate that owns a tick decision may add one plugin that configures the set
  of that decision with its run condition. Crates of every layer then join
  that set, and the gate exists once.
- Bevy is a feature below layer 5, never a requirement; tokio likewise below
  layer 3.
- Headless is first-class. The client is network, world state and input;
  rendering is a plugin it adds. A bot is the client with rendering off.
- What the server does with a player, a chunk, a command or a packet goes
  through a public message or plugin point a user can replace or cancel.
  Configuration comes through the plugin.
- Library code never panics (clippy denies the panicking calls); input a caller
  can get wrong returns `Option` or `Result`.
- A function that encodes a value derives each count and length from that value. It does not take
  them as parameters. A literal in place of a value that the specification defines is a defect.
- Validate external input once, at the point where it enters: a packet field, a
  file or a command argument. Code after that point trusts the value and does
  not check it again.
- The world that handles a packet checks it. A dimension that refuses a packet
  disconnects the player with `mcrs_minecraft_engine_bus::disconnect`. The main app
  does not check that packet again.
- A rule that the client and the server both apply has one home in a rules crate. When a crate below
  the rules also applies it, the home is the lowest crate that needs it. An example is
  `RelativeFlags` in `mcrs_minecraft_core`, which the translation hops use.
- A `pub` item in layers 1–5 is a commitment to users. Keep the rest
  `pub(crate)`, and give errors that cross a public boundary a type a caller can
  match on. `anyhow` is only for tests, `tools/` and `examples/`; the layer test
  (`cargo nextest run -p mcrs_crate_layers`) rejects it in a crate under `crates/`.
- A crate that is specific to the game is named `mcrs_minecraft_*`. `mcrs_*`
  is for a concept that is proven generic.

## The one rule that outranks the rest

> The reference is the authority on **data**, never on **code shape**.

Take from the game: JSON layouts, default values, numeric constants, semantics,
ordering, and parity of behaviour. Do **not** take its object graph. A manager
object with a mutable map and a post-construction `init()`, a sampler that
memoizes against a tick id and is poked from outside, a probe that
double-buffers values and is ticked externally: each is the object-oriented
answer to a problem Bevy solves with a resource, a system and change detection.
If your design needs an `update_*`, `invalidate_*` or `apply_to_*` method that
pushes values into somebody else's state, that shape has leaked in.

## Clean room

`docs/clean-room.md` is the rule; read it before you write a specification or
implement one.

- The author of a specification can read the reference. An implementer never
  reads the reference; when a behaviour needs the reference, a specification
  author writes or fixes the specification in `docs/spec/`.
- No class, method or field name of the game's code, and no path into it,
  appears in code, comments, tests, specifications, notes, commit messages or
  issues. Never decompile.
- The reference is not in this repository. Each specification author keeps a
  local copy and never writes its location into a tracked file. Experiments
  against the game run through the tools that `docs/spec/README.md` lists in
  its section "Experiments".

## Version

Target the **26.4.x** branch, one snapshot at a time. The single source of truth
is `assets/minecraft/version.json`, read through `mcrs_minecraft_core::VERSION`;
a test fails when a Rust, TOML or Gradle file states one of its values. Saves
have no backward compatibility and no datafixer: a `DataVersion` mismatch is a
loud error. The protocol is different: a client of an older release joins
through the translation hops at the network edge, down to the oldest hop that
the build compiles. See `docs/rfd/0059-versions-and-protocol-compatibility.md`.
The data pack and the resource pack come from the pinned client jar, not
from the repository; generated reports and definitions are written by
`cargo run -p mcrs_minecraft_update`, never by hand. See
`tools/mcrs_minecraft_update/README.md`.

## Data-driven, not hardcoded

If it ships as JSON, read it from the asset. Derive sets from the registry and
the loaded assets instead of hand-writing lists: a data pack that adds a track,
a biome or a clock is picked up without a code change. A shape is a `Serialize`
/ `Deserialize` implementation, validated at load. A registry identity comes from
`cargo run -p mcrs_minecraft_keys_generator`; never write `impl Registered` by hand.

A limit on what a screen shows is one input. The gesture and the planner both
read it. Do not add a second planning method for one screen. An entry that the
screen hides does not exist for a click: the menu view hides it in one place. Do
not add a check for each click kind.

## ECS

Classify each stored value as authoritative truth, derived, materialized
derived or temporal fact; store the truth, derive the rest, and give a
materialization one owner. See the skill `bevy-ecs`.

- **A block is not an entity and its behaviour is not an object.** Block state
  properties live in dense tables indexed by numeric id; tags are bitsets. No
  `HashMap`, string or `dyn` lookup inside a tick loop.
- Spawn an entity with a bundle. `#[require]` lists only what the entity cannot exist without. A
  feature adds its own component; an absent component is the default. Do not write a request message
  for a spawn.
- `Transform` of `mcrs_minecraft_motion_state` is only on an entity that is in the world. An entity
  that the client only draws has `DrawnAt`.
- **Work is proportional to change, not to population.**
  `Changed<T>` still visits every candidate, so sparse changes over a large
  population take an explicit work queue.
- **The tick runs in phases with few sync points:** ingest packets; simulate in
  parallel, each entity writing only itself and emitting messages; resolve
  cross-entity effects and world writes serially in sorted order; project
  derived state; encode packets in parallel per connection. A block action of a player is the
  exception: it completes, with its cascade, at the turn of its packet (RFD 65).
- **A write and its application are one operation.** Do not split them into a message and a flush
  that the caller must remember.
- No system takes `&mut World`.
- The tick never waits.
- No allocation in a steady-state tick.
- Systems are gated by run conditions.
- State that flips often is a value, not a marker.
- A request or an event lives in the crate that handles or triggers it, not in the crate of the
  components that it names.
- Global mutable state has one writer in the main app and reaches dimension
  sub-apps as a read-only snapshot.
- A fact that the server and the client both hold is one component in the shared
  crate. The client writes that component from packets and input. A client crate
  adds only what the server has no use for: prediction state, last-sent values,
  interface state. A system that copies a client type into a shared component is
  a defect. `mcrs_minecraft_inventory_client` follows this rule with `Slots`.
- A component or a resource that wraps a type of a lower crate shows that the
  lower crate lacks its `bevy` feature. Add the derive behind that feature instead.
- A check that can refuse the start of the server runs in `Plugin::finish`. A system of
  `PreStartup` already opens the world.
- The server installs its registries once. Bake a table that all dimensions share in
  `Plugin::finish`, never in a system. A selection and a finished bake are two facts: record
  the selection in `build`, and test the baked table for the result. A table that depends only on
  the registries is baked where they are installed. The client bakes in a system, because the registries of a server arrive later.
- Do not chain `.run_if` with `resource_exists_and_changed`: each condition runs, so the change is
  lost while another condition is false. Join the conditions with `.and_then`, the changed one last.
- A plugin registers only the messages that it reads. A writer does not register
  the message of another plugin: a missing consumer must be an error.
- A message or a field that production code writes has a reader in production.
  A test harness observes the messages that exist.
- One action of a player has one cancellable event, whatever path the action takes.
- An event about an entity that is going away carries the data, not the entity. Queue the
  cleanup of a state before the event that reports its end.
- Do not order a system against a set that the enclosing sets already order.
- The local player keeps one entity across respawns. State that lasts one life
  resets in an observer of `LocalPlayerSpawned`, never of a packet.
- A dimension is one world. Gameplay state lives on the entities and chunks of
  that world, never in global shared mutable state, so that a later split into
  shards stays possible. What crosses between the main app
  and a dimension world goes through `DimInput`/`DimOutput`. Do not build a
  shard, a cell or a halo.

## Crossing a boundary

Each boundary has one mechanism. Do not add another.

- Main app to a dimension sub-app, and back: a field of `DimInput` and a field of
  `DimOutput` (`SubAppWorld<DimInput, DimOutput>`). Nothing else crosses.
- The host owns the persisted codecs. A dimension gets a closed copy when it is built.
  Registration closes for good when the first dimension is built. See RFD 6, "Persisted codecs".
- One host plugin owns both halves of a feature: it registers the codecs and calls
  `add_dimension_plugin` for the systems. The dimension half is `pub(crate)`. The host plugin
  does not derive `Clone`, so `add_dimension_plugin` refuses it at compile time. The engine's
  own player systems are the exception: `DimCellsPlugin` registers their codecs, and the
  dimension builder of the same crate adds `DimPlayerPlugin`.
- Main world to render world: a small `Copy` setting uses Bevy `ExtractResource`.
  A buffer moves in an extract system that takes `ResMut<MainWorld>`, as
  `extract_entities` does in `mcrs_minecraft_entity_render`.
- Background work to a world: a task that a system polls with `check_ready`, as
  `mcrs_minecraft_client_column_cache` does for columns. A stage that runs inline or on a
  thread uses `Link` of `mcrs_engine_link`.
- A new `Arc<Mutex<..>>` queue between worlds is not allowed. A real cross-thread
  seam, such as a GPU map callback or a thread of another runtime, stays behind one
  named type with `#[expect(..., reason = "...")]`.

## Ownership, locks, dispatch and allocation

New library code in layers 1 to 5 follows these rules; existing code moves when
it is touched for another reason.

- **No shared ownership.** No `Arc` or `Rc`. Data has one owner, and the owner
  lends it. Data that crosses a world or a thread is moved, or copied when its
  version changes. One exception (RFD 71): an immutable value that `'static`
  pool tasks read can have shared ownership. Give each kind of such a value one
  named type and one release rule. Interior mutability stays forbidden.
- **No interior mutability or locks.** No `Mutex`, `RwLock`, `RefCell`, `Cell`,
  `OnceCell` holding mutable state, or atomics used as shared state.
- **No trait objects.** No `dyn` and no `Any`. A heterogeneous set is a generic
  parameter or an enum. A callback that the code stores is a `fn` pointer or an id the host resolves.
- **How a kernel reads the world.** A kernel takes `&W`, where `W` is bound by the
  smallest traits it uses. One trait covers one aspect. Only the methods that
  define the aspect are required; every other method has a default body that
  returns `None`, `false` or empty. Such a trait exists because a kernel names
  it as a bound and production code implements it, as the trait rule of RFD 51
  asks. The empty host is not a reason for a trait. The crate that owns the
  trait owns the one empty host. A closure that a caller passes for one call is `impl Fn`, never `&dyn`.
  `EntityColliders` and `NoEntities` in `mcrs_minecraft_collision_query` show a small trait with its
  one empty host.
- **No allocation on a hot path.** Scratch buffers belong to the caller. Borrow
  the input. An error is data, rendered to text at the edge. A hot path that
  claims zero allocations has a test with a counting allocator.
- **`no_std` with `alloc` where the dependencies allow it.** A new library crate
  starts as `#![no_std]` unless a dependency forbids it, and its commit message
  says which one.

Out of scope: code written against Bevy's or tokio's own API. Do not work
around a rule with an equivalent in disguise.

## Architecture before metrics

- Do not add a trait, a wrapper, a module, a crate, a callback or an
  intermediate representation only to satisfy a rule or a lint.
- A change that removes a finding and keeps the problem is not a fix.
- Never disable a check. Never add an exception or an `#[allow]` on your own.
- A lint finding is no reason to choose the home of a type.
- When a rule and a correct design conflict, say so to the owner; do not work
  around the rule.
- A kernel takes the derived value that it needs, such as a strength or a ramp.
  It does not take a copy of a type of another crate. A value that modifies one
  value travels inside the type of that value.

## Rust style and comments

See the skill `rust-style`.

- Crate boundaries follow RFD 51 (`docs/rfd/0051-crate-boundaries.md`).
- `src/` is flat; the `wide-directory` check of `korsai` enforces it. A subdirectory, a
  module behind `cfg`, a merge of files or a cut of a crate only for the count
  is an evasion.
- `lib.rs` and every module with submodules hold only `mod` lines and
  re-exports.
- No comments outside `examples/`, except `// SAFETY:` and the `// @generated`
  first line of a generated file. No check finds a comment; the review does.

## Working discipline

- A `refactor` pull request changes no behaviour.
- One way to do one thing. A migration ends with the old path deleted, in the PR
  that moves its last caller. A re-export of the old path is not a deletion.
- Before you write a helper, a value type or a test fixture, search the workspace for it,
  `tests/` and `tools/fixtures/` included. `docs/README.md` has the command that lists the crates
  with their descriptions. Use the one that exists. When the canonical
  crate lacks it, add it there, never a local copy. Delete a duplicate that you
  find in code you touch in the same change.
- Commit messages are plain, domain-focused Conventional Commits. No task name
  and no private planning id in code, tests, comments or commits.
- A lint finding points at a design problem one level up. Do not split a
  function to satisfy `too_many_lines`; ask why the code is long, and fix that.

## Testing

Do not write tests by default.

- Run `cargo nextest run -p <crate>` for the crates you touched.
- CI does not test the crates that depend on wgpu. A change to one of them needs a local
  `cargo nextest run -p <crate>` before the push. A change to a crate that one of them uses
  directly needs a local `cargo nextest run -p <consumer>` for each such consumer. This command
  lists them:

  ```sh
  cargo metadata --no-deps --format-version 1 | jq -r --arg crate <crate> '
    [.packages[] | {name, needs: [.dependencies[].name]}] as $all
    | def users: . as $of | [$all[] | select(any(.needs[]; IN($of[]))).name];
    (["wgpu"] | until(users - . == []; . + users | unique)) as $gpu
    | [$crate] | users[] | select(IN($gpu[]))'
  ```

- Never delete or weaken a test to go green. If a test fails, check that single
  test at `HEAD` to see whether you broke it.
- Sweeps live in a `mod exhaustive`; the default profile skips `exhaustive::` and `--profile full` runs it.
- One integration-test binary per crate: `tests/it/main.rs` plus modules.
- Every sweep keeps a small case in the default tier.
- **A test must be able to fail because of our code.** No test that greps
  source text, restates a constant or a derive, exercises std/Bevy/serde,
  re-implements the formula under test, or repeats another test. A system under
  test is the production system.
- **Cases that differ only in data are one test over a table.**
- **A test compares whole values.** A type that a test compares derives
  `PartialEq`; do not map it to a tuple or compare discriminants.
  When some fields can change in the test and others must not, move the fields
  that must not change into their own type and compare that type.
- **A test about game data reads the shipped data** through the fixtures, not
  through a literal that states every field. A parity test (`parity.rs`, `*_parity.rs`)
  always loads a fixture.
- **Share expensive fixtures** through a `LazyLock`.

## Agents and context

The skill `orchestrate` lists the agent roles, their models, the shape of the work, when
to stop, the check budget and the brief. A design decision and its reason go into an
RFD under `docs/rfd/`. An RFD that reverses a decision marks the old text as superseded in the
same pull request.

## Shipping

- A pull request that adds a server setting adds its row to
  `reference/env-vars.mdx` of `docs-site/` in both languages.
- A pull request that adds an example adds it to `concepts/layers.mdx` and
  `crates/overview.mdx` of `docs-site/` in both languages.
- A pull request that changes a crate `*client*`, `*render*`, `mesh` or `model` needs a run of
  the skill `run-client` before you report it as done.
- A release, a tag and a version commit belong to the owner.
