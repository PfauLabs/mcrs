# RFD 49: The client entities without the drawing inputs

- Authors: andreypfau
- State: prediscussion
- Labels: crate, client

This RFD answers open question 2 of RFD 34. It closes the `wide-directory` finding of
`mcrs_minecraft_client_entity` with no new crate. The crate gives three derived inputs of the
renderer to the drawing crate `client_entity_view`. It applies the placement rule of RFD 14 to
two more items, and one helper goes to the crate that owns the entity tick. Read this RFD before
you move a file of `client_entity`, or before you add a system that writes the light, the bed or
the tick velocity of an entity.

Names in this RFD drop the prefix `mcrs_minecraft_`. This RFD holds no code.

## Problem

`.deslop-please.allow` holds one line of `wide-directory` for `client_entity/src`. The crate
holds 22 entries, and the limit of RFD 14 is 15. Step 9 of RFD 34 removes `client_tables.rs` and
moves `simulated_motion.rs` into `receive.rs`. Then the crate holds 20 entries, and the allow
line stays.

RFD 34 found no cut with a witness. It gave the cause and one candidate, and it did not measure
the candidate. Step 6 of RFD 26 applies: the crate needs a new design in its own RFD. This is
that RFD.

## What is known

The author read the facts at commit `9c2614f7f`. Each `cargo tree` command ran with
`CARGO_BUILD_RUSTC_WRAPPER=` and `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the environment.

- The crates above a crate come from the command of RFD 14:
  `cargo tree -i <crate> -e normal --prefix none | cut -d' ' -f1 | sort -u`.
- The stand-alone tree of a crate comes from
  `cargo tree -p <crate> -e normal --config 'resolver.feature-unification="selected"'`.
- The items that a user names come from a search for `client_entity::` and for each public name
  in `crates/`, `tools/` and `examples/`.

### The entries today

| Entry | Lines | It holds |
|---|---|---|
| `lib` | 31 | the `mod` lines and the re-exports |
| `plugin` | 119 | `ClientEntityPlugin` and its schedule |
| `receive` | 394 | the observers of 13 entity packets, `WORLD_LIMIT`, `DEATH_EVENT` |
| `receive_movement` | 238 | the observers of 6 movement packets |
| `moved_entity` | 147 | `MovedEntity`, a `QueryData`, and its methods |
| `delta` | 84 | `motion_path` and `sync_path`, which make a `PacketPath` from a packet |
| `network_entities` | 46 | `NetworkEntities` and the system that clears it |
| `add_entity_data` | 4 | `AddEntityData` |
| `entity_damaged` | 11 | `EntityDamaged` |
| `item_entity_stack` | 8 | `ItemEntityStack` |
| `fuse` | 24 | `Fuse` and the system that burns it |
| `tracked_velocity` | 107 | `VelocityApproach` and the system that ticks it and `Velocity` |
| `orb_interpolation` | 107 | `OrbInterpolation` and the system that steps it |
| `ticked` | 6 | `ticked`, which tells if the tick changed the `Age` of an entity |
| `motion_tick` | 16 | `MotionTick` and the system that advances it |
| `simulated_motion` | 35 | the start state of a simulated entity |
| `simulated_step` | 86 | the step of the simulated entities |
| `project_simulated_positions` | 16 | the copy of the simulated position into `Motion` (superseded, see "The public names") |
| `remove_spent_entities` | 63 | the removal of a spent item, falling block, TNT or orb |
| `client_tables` | 27 | a second copy of the collision tables |
| `entity_light` | 90 | the light sample at the eye of an entity |
| `sleeping_beds` | 68 | the bed facings and the bed of a sleeping player |

### The users

The crates above `client_entity`:

```
client client_entity client_headless
```

`client_headless` adds `ClientEntityPlugin` to the core plugins of the bot. `client` adds it in
`web.rs`. A test of `client` reads `EntityDamaged`. No other crate names an item of the crate.
`NetworkEntities`, `OrbInterpolation`, `ItemEntityStack`, `AddEntityData`,
`Fuse`, `DEATH_EVENT`, `WORLD_LIMIT` and the module `delta` have no user outside the crate. The
hit of `sync_path` in the tests of `protocol_clientbound` is the name of a test, not a call.

The users of the profiles of `crates/profiles.json`:

| Profile | Crate of the row | Result |
|---|---|---|
| Bot | `client_headless` | It takes the full plugin. It refuses `wgpu`, `bevy_render`, `bevy_window` and `winit`. The stand-alone tree of `client_entity` holds none of them. |
| Online world map | `client_column` | It takes no entity. It refuses Bevy, and each file of `client_entity` except `delta` uses Bevy. |
| Proxy | `protocol_*` | It refuses each crate of layer 4 and higher. `delta`, the one file without Bevy, names `entity_visual` of layer 4. |
| Other rows | | No row names an entity of a client. |

Thus no profile test of RFD 26 passes for a part of `client_entity`.

### The candidate of RFD 34, measured

RFD 34 gave a candidate in two halves.

**Half 1: the two drawing inputs go to the entity view crate.** The crate `client_entity_view`
exists. It holds 8 entries, and RFD 33 plans 9. Its one user is `client`:

```
client client_entity_view
```

It depends today on `client_world`, `client_column`, `block`, `registries`, `volume`, `voxel`,
`engine_entity_visual` and `entity_visual_frame`. The two files also name `glam`, `block_key`
and `core`. The stand-alone tree of `client_entity_view` holds the three, and its manifest does
not name them. Thus the move adds three lines to the manifest and no crate to the tree.
`entity_view` of layer 7 cannot take them: they read `ColumnStore` of layer 5.

The files of `client_entity` that name an item of `entity_visual_frame`:

```
entity_light.rs:6:     use mcrs_minecraft_entity_visual_frame::{EntityLight, HostLight};
plugin.rs:15:          use mcrs_minecraft_entity_visual_frame::EntityLightSystems;
tracked_velocity.rs:6: use mcrs_minecraft_entity_visual_frame::TickVelocity;
receive.rs:16:         use mcrs_minecraft_entity_visual_frame::{SleepingBed, TickVelocity};
sleeping_beds.rs:8:    use mcrs_minecraft_entity_visual_frame::SleepingBed;
```

The description of `entity_visual_frame` is "the state that only a drawing host holds: light,
bed, tick velocity and name tag". `client_entity` writes three of the four. The crates above
`entity_visual_frame`:

```
client client_capture client_entity client_entity_view client_headless client_scene_capture
entity_library entity_render entity_view entity_visual_frame gui_figure gui_render
```

The path of `client_headless` to it:

```
mcrs_minecraft_entity_visual_frame
└── mcrs_minecraft_client_entity
    └── mcrs_minecraft_client_headless
```

The other dependencies of `client_headless` are `assets`, `block`, `client_world`, `datapack`,
`inventory_predict` and `network`. No one of them is in the list above. Thus the bot builds
`entity_visual_frame` only through `client_entity`. The move of the two files alone does not
change that, because `receive.rs` and `tracked_velocity.rs` still write `SleepingBed` and
`TickVelocity`. Half 1 gives a witness only when the three writes leave together.

**Half 2: the model of the motion between two packets goes down to a rules crate.** The author
measured each file of the half.

| File | Result |
|---|---|
| `delta` | Two functions and no Bevy. It names `PacketPath` of `entity_visual` and the packets of `protocol_clientbound`. `entity_visual` does not depend on `protocol_clientbound`. Condition 5 of the layer test refuses a crate for two functions. |
| `tracked_velocity` | The type has no Bevy beyond a derive. The file also holds the system `tick_velocities`, which stays in a crate of layer 5. The file keeps its entry. |
| `orb_interpolation` | The same: the type moves, the system `step_orb_interpolations` stays. The file keeps its entry. |
| `moved_entity` | A Bevy `QueryData`. Each method takes a `Mut`. Condition 1 of the layer test refuses it. |

The owner of the types is `entity_visual`, "the state of an entity that a client tracks". It
holds 15 entries. Two more files give it 17 and a new finding. Thus half 2 lowers no count, and
it moves a finding to another crate.

### The placement pass

Step 1 of RFD 26 applies the placement rules of RFD 14 before each cut. RFD 34 applied
determination 22 to `simulated_motion`. The author applied determinations 9, 17 and 22 to each
item of the crate. Determination 17 counts only a type that a file uses as a parameter or as a
result.

| Item | Rule | The one file that names it or calls it | Mentions that do not count |
|---|---|---|---|
| `motion_path`, `sync_path` | 22 | `receive_movement` | none |
| `MovedEntity` and its `impl` | 9, 17; 22 for the `impl` | `receive_movement`: `Query<MovedEntity>` | none |
| `EntityDamaged` | 9, 17 | `receive`: `MessageWriter<EntityDamaged>` | `plugin`: `add_message::<EntityDamaged>()` in a body |
| `AddEntityData` | 9, 17 | `remove_spent_entities`: a `Query` | `receive`: an `insert` in a body |

Each other type is a parameter in two files or more, or it has its own `impl` and its own
system. Examples: `Fuse` (`receive`, `remove_spent_entities`, `fuse`), `ItemEntityStack`
(`receive`, `remove_spent_entities`), `MotionTick` (four files), `ticked` (three callers).

These moves are not the option that RFD 34 refused. RFD 34 refused a move of each system into
the plugin file that schedules it: the plugin names a system as a value, and no rule of RFD 14
moves it. Here a function has one caller, or a type is a parameter of one file. Determinations 9
and 22 place these items in each crate of the workspace, also without a finding.

### The shared facts

`AGENTS.md` says that a fact that the server and the client both hold is one component in the
shared crate. The author compared each type of `client_entity` with the server side.

| Client | Server | Verdict |
|---|---|---|
| `ClientTables`, `ClientPhysicsTables` of `client_world` | `PhysicsTables` of `engine_mob` | The same fact: `Tables` from `Blocks` and the block tags. Step 9 of RFD 34 removes `ClientTables`. The pair `ClientPhysicsTables` and `PhysicsTables` stays. Open question 3. |
| `NetworkEntities` | `NetworkIds` of `engine_entity_motion_replication` | Not the same fact. The server derives its map from `Owner` and `MotionId`, which it assigns. The client map is the truth of the session, and packets write it. |
| `AddEntityData` | `Falling` of `vanilla_falling_block`, with `Fall::carried` of `falling_block` | The same fact for a falling block: the carried block state. The client keeps the wire form and decodes it at the first step. `Fall` also holds the item drop, the landing rule and the start, which the client does not keep. Open question 2. |
| `ItemEntityStack` | a stack entity in `Stacks` of `engine_item` | The same fact in two models. The server model is the stack entity of RFD 8. The client holds the wire form, and the server makes that form only to encode it. Open question 4. |
| `EntityDamaged` | `Damaged` of `engine_damage` | Not the same fact. `Damaged` holds the hit report, which the client never receives. `EntityDamaged` holds what the damage packet says. |
| `MotionTick` | `BirthClock` of `engine_tick` | Not the same fact. `BirthClock` is the saved world tick of the server. `MotionTick` only marks the outcome of one run of the motion pass. |

No row changes the entries of `client_entity`. The open questions keep the rows that a later
change can affect.

## Proposal

### The design

`client_entity` holds the packet side and the simulation of the entities that the server adds.
It does not write the state that only a drawing host holds. `client_entity_view` writes the
three values of `entity_visual_frame` from the truth that `client_entity` keeps.

| Value | Truth | Writer today | Writer after |
|---|---|---|---|
| `EntityLight` | `Motion`, `SyncedData`, the light of `ColumnStore` | `client_entity` | `client_entity_view` |
| `SleepingBed` | `SyncedData::sleeping_position`, the blocks of `ColumnStore`, the bed tag | `client_entity` | `client_entity_view` |
| `TickVelocity` | `Velocity` at each entity tick | `client_entity` | `client_entity_view` |

Each value is materialized derived state with one owner. The cost model does not change.
`EntityLight` changes when `Motion` or `SyncedData` of an entity changes, or when a column of its
sample point gets new light. `SleepingBed` is one read of a block for each player at each tick.
`TickVelocity` is one copy for each ticked player.

The bot is the client with rendering off. After this change the bot builds no crate that holds
drawing state of an entity, and it runs none of the four systems of light and beds.

This is a change of design, not a move of files.

- Today `receive.rs` adds `SleepingBed` and `TickVelocity` to a player in its spawn bundle. After
  the change, `client_entity_view` adds them. An observer of `Add` on `VelocityApproach` adds
  `TickVelocity::new` with the value of `Velocity` to an entity of the kind `Player`. That
  is the start value of today. `SleepingBed` gets the default value, as today.
- Today `tick_velocities` advances `TickVelocity` after it sets the next `Velocity`. After
  the change, a system of `client_entity_view` advances `TickVelocity` from `Velocity`
  after the set `ClientEntityMotion`, in the same fixed tick. It gives the same value, because
  no system writes `Velocity` between the two.
- `ticked` moves to `tick.rs` of `engine_entity_visual`, the file that advances `Age`. It tells if
  that system changed the `Age` of an entity in this tick. `client_entity` calls it from three
  files and `client_entity_view` calls it from one. It needs no new dependency.
- `ticked` is not a property of `Age` that moves to a user crate. It is a free function today. It
  reads a `Ref`, so it cannot be a method of `Age` in `entity_visual` (section "Options not
  chosen"). It states the contract of the system in `tick.rs`: that system writes `Age` once in
  each tick of an entity. `engine_entity_visual` owns that system.
- The fallback, when the owner refuses the move: `ticked` stays in `client_entity` as a public
  function, and `client_entity_view` calls it there. Then `client_entity` ends at 16 entries, and
  open question 1 is necessary to reach 15.

### The public names

| Name | Crate, file | Change |
|---|---|---|
| `ClientEntityMotion` | `client_entity`, `plugin.rs` | New. A `SystemSet` and a schedule label, not a name space. In `FixedUpdate` it holds `tick_velocities` and the two runs of `project_simulated_positions`. In `PostUpdate` it holds the run of `project_simulated_positions`. Superseded in part: see the text below this table. |
| `ticked` | `engine_entity_visual`, `tick.rs` | New public function. It leaves `client_entity`. |
| `motion_path`, `sync_path` | `client_entity`, `receive_movement.rs` | The module `delta` ends. The two functions become private. They have no user outside the crate. |
| `EntityDamaged` | `client_entity`, `receive.rs` | It moves by open question 1 and keeps its path at the crate root. |
| `AddEntityData` | `client_entity` | No change. Open question 2. |
| the systems of `entity_light.rs` and `sleeping_beds.rs` | `client_entity_view` | `pub(crate)`. `ClientEntityRenderPlugin` adds them. |

Superseded: the text of this RFD about `project_simulated_positions`. The system and its module no
longer exist. The `Transform` of a client entity holds its current position and its current rotation,
and each reader takes them from there. `Motion` holds the previous values and the state of the
interpolation. `ClientEntityMotion` holds only `tick_velocities`, in `FixedUpdate`.

No item becomes public only for a test. No step leaves a re-export of a moved item.

`client_entity_view` gets a normal dependency on `client_entity`: it reads `VelocityApproach` and
orders after `ClientEntityMotion`. The one crate above `client_entity_view` is `client`, which
holds `client_entity` today. Thus no user pays for a new crate.

### The crate map

| Crate | Entries before | Entries after | Change |
|---|---|---|---|
| `client_entity` | 20 after step 9 of RFD 34 | 14 | `delta`, `moved_entity`, `entity_light`, `sleeping_beds` and `ticked` leave; `entity_damaged` leaves by open question 1 |
| `client_entity_view` | 8, or 9 after step 22 of RFD 33 | 11, or 12 | `entity_light`, `sleeping_beds` and `advance_tick_velocities` arrive |
| `engine_entity_visual` | 6 | 6 | `ticked` goes into `tick.rs` |

No new crate. Thus no new witness of RFD 26 step 5 is necessary. The move between two crates
still has one, in the next section.

Open question 1 is accepted. Thus the crate ends at 14 entries, with a margin of one entry.

The 14 entries of `client_entity` after step 2: `lib`, `plugin`, `receive`, `receive_movement`,
`network_entities`, `add_entity_data`, `item_entity_stack`, `fuse`, `tracked_velocity`,
`orb_interpolation`, `motion_tick`, `simulated_step`, `project_simulated_positions` (superseded, see
"The public names"), `remove_spent_entities`.

The new description of `client_entity`: "The client entities that the server adds: the packets
that add, move and change an entity, the network id of each entity, and the local steps of the
items, falling blocks, TNT and orbs". The new description of `client_entity_view` adds "and the
light, the bed and the tick velocity of each drawn entity".

### The witness

The witness is `client_headless`, the crate of the profile "Bot". It is a production crate under
`crates/app/client`. It builds `client_entity` and does not build `client_entity_view` or
`entity_visual_frame`. The test is the own-dependency test of RFD 14 (determination 8): a
workspace crate is a dependency.

- Before: `client_headless` is in the list of `entity_visual_frame`, as section "The candidate of
  RFD 34, measured" shows. `client_entity` names that crate in five files.
- After step 2: no file of `client_entity` names `entity_visual_frame`. The manifest of
  `client_entity` loses the dependency. No other dependency of `client_headless` holds it.
- The check: `cargo tree -i mcrs_minecraft_entity_visual_frame -e normal --prefix none` does not
  list `mcrs_minecraft_client_headless`, and the stand-alone tree of `client_headless` does not
  hold `mcrs_minecraft_entity_visual_frame`.

The bot refuses no crate of `entity_visual_frame` in `crates/profiles.json`. Thus this is not a
profile test, and no profile row guards it. Section "What would reopen this" names the event
that breaks it.

### The decision of open question 1

**`EntityDamaged` goes into `receive.rs`.** The owner forbids a merge of files only to lower a
count. Thus the move is accepted only when `receive.rs` is the one writer of the message in the
crate, and each reader of the message is outside the crate. Then the file of the type is the file
that makes it. The implementer measured the facts at commit `1209edf03`.

- The writer: `receive.rs` takes `MessageWriter<EntityDamaged>` and writes the message in the
  observer of the damage packet. No other file of `src/` writes it.
- `plugin.rs` calls `add_message::<EntityDamaged>()` in a body. That is a registration, not a
  write and not a read.
- No file of `src/` reads the message.
- The readers: the test `control.rs` of `client` takes `MessageReader<EntityDamaged>` as a
  parameter.
- The test `packets.rs` of `client_entity` names the message in a body, through the public path
  at the crate root. An integration test is a crate of its own, so the author counts it as a
  reader outside the crate.

The condition holds. Step 1 moves the type.

### Two concepts stay

After step 2 the crate holds two concepts: the packet side and the local simulation of four
entity kinds. No cut has a witness. `client` and `client_headless` take both parts, and no
profile refuses a cost of one part. The new description names both concepts.

## Migration

Each step is one pull request and one implementer job. No step leaves a re-export of a moved
item. Each step updates `docs/crates.md`. The steps run in order.

Step 1 has the type `refactor` and changes no behaviour. Step 2 has the type `perf`. A client
that draws keeps its behaviour. The bot changes, and that change is the result that this RFD
wants: its entities get no `EntityLight`, `SleepingBed` and `TickVelocity`, and it runs none of
the systems that write them.

The order with RFD 34. Steps 4 to 8 of RFD 34 change the `use` lines of `client_entity`. Step 9
of RFD 34 changes `receive.rs`, `plugin.rs` and `remove_spent_entities.rs`. Step 1 of this RFD
runs after step 9 of RFD 34. A file path in this section is the path after RFD 34.

1. **The placement pass.** Crate: `client_entity`.
   - `delta.rs` goes into `receive_movement.rs`, with its unit test. `pub mod delta` ends in
     `lib.rs`.
   - `moved_entity.rs` goes into `receive_movement.rs`: the type, its `impl` and `set_field`.
   - `EntityDamaged` goes into `receive.rs` by open question 1, and `pub use receive` names it
     in place of the old line. Update
     `docs-site/src/content/docs/en/client/automation.mdx`, which names `entity_damaged.rs`.
   - Entries: 20 to 17.
   - Tests: `cargo nextest run -p mcrs_minecraft_client_entity`, and the skill `run-client`. The
     unit test of `delta` moves without a change.
   - Lines: about 250 lines move, and about 10 lines change.
   - Conflicts: step 9 of RFD 34 (`receive.rs`).
2. **The drawing inputs.** Crates: `client_entity`, `client_entity_view`,
   `engine_entity_visual`.
   - `entity_light.rs` and `sleeping_beds.rs` move to `client_entity_view`.
   - A new file `advance_tick_velocities.rs` in `client_entity_view` holds the observer that adds
     `TickVelocity` and the system that advances it. `sleeping_beds.rs` gets the observer of `Add`
     on `ClientEntity` that adds `SleepingBed` to an entity of the kind `Player`.
   - `receive.rs` stops the insert of `SleepingBed` and `TickVelocity`. `tick_velocities` stops
     the advance of `TickVelocity`.
   - `ticked.rs` goes into `tick.rs` of `engine_entity_visual` as a public function.
   - `plugin.rs` of `client_entity` adds `ClientEntityMotion`. It stops the four systems of light
     and beds, and it stops the order before `EntityLightSystems`.
   - `entities.rs` of `client_entity_view` adds the systems. It orders `EntityLightSystems` after
     `ClientEntityMotion` in `PostUpdate`, and `advance_tick_velocities` after
     `ClientEntityMotion` in `FixedUpdate`. `find_sleeping_beds` stays after `ClientEntityTick`.
     Each new system runs only when its resources exist, because the web client without a server
     adds the drawing plugin and no `ClientEntityPlugin`.
   - Manifests: `client_entity` loses `entity_visual_frame`, and each other dependency that no
     file names after the move. `client_entity_view` gets `client_entity`, `glam`, `block_key`
     and `core`. Its stand-alone tree gets only `client_entity`.
   - Remove the line of `client_entity` from `.deslop-please.allow`.
   - Entries: `client_entity` 18 to 15, or 17 to 14; `client_entity_view` 8 to 11, or 9 to 12.
   - Tests: the module `entity_light` of `tests/it` moves to a new `tests/it` of
     `client_entity_view`. It builds each entity from the public components and a
     `ColumnStore`, so it needs no fixture of `client_entity`. Add one test of the start value
     and the advance of `TickVelocity` for a player, and one test of the bed facing of a
     sleeping player. No test covers these two writes today, and this step moves them.
   - Run `cargo nextest run` for `client_entity`, `client_entity_view`, `engine_entity_visual`,
     `client_headless` and `client`, and the skill `run-client`.
   - Lines: about 160 lines move, about 150 lines of tests move, and about 120 lines are new.
   - Conflicts: step 22 of RFD 33 (`client_entity_view`, `lib.rs`), RFD 34 steps 4 to 9.

The checks of each step:

- `ls <crate>/src | wc -l` gives at most 15 for each crate of the step;
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding;
- step 2 only: the check of section "The witness", with its output in the pull request body;
- `git grep -n '<old path of the file>' -- docs-site .agents docs ':!docs/rfd'` prints nothing
  for each file that the step moves.

Stop rules. The implementer stops and reports to the author when one of these occurs:

- an assembly adds `ClientEntityPlugin` and draws entities without `ClientEntityRenderPlugin`;
- after steps 4 to 8 of RFD 34, the stand-alone tree of `client_headless` holds
  `entity_visual_frame` through a crate other than `client_entity`;
- a test of `client_entity` needs a new expected value;
- the test of `client_entity_view` needs the packet fixture of `client_entity`, or a private item
  of `client_entity`;
- the start value or the advance of `TickVelocity` needs an order other than the one of this
  RFD;
- a step needs a new `#[allow]` or `#[expect]`, a new feature, or a 16th entry.

## Options not chosen

| Option | Reason |
|---|---|
| Half 2 of the candidate of RFD 34 | It lowers no count, and it gives `entity_visual` 17 entries. Section "The candidate of RFD 34, measured". |
| Move only `entity_light.rs` and `sleeping_beds.rs` | `client_entity` still writes `SleepingBed` and `TickVelocity`. No user stops a build, so the move has no witness. |
| A cut into the packet side and the simulation | `client` and `client_headless` take both parts. No witness. |
| `delta` in `path.rs` of `entity_visual` as constructors of `PacketPath` | It adds `protocol_clientbound` to each crate above `entity_visual`, which includes the renderers. |
| The drawing inputs in `entity_view` of layer 7 | They read `ColumnStore` of layer 5, and Rendering depends on no crate of Engine. |
| `ticked` as a method of `Age` | `entity_visual` is below layer 5. Its feature `bevy` adds derives only, and `ticked` reads a `Ref`. |
| An insert of `SleepingBed` in `find_sleeping_beds` | It makes a structural change inside a fixed tick. The observer makes it once, at the spawn. |
| A new crate for the drawing inputs | `client_entity_view` owns the drawn entity and already takes each dependency. A new crate has the same one user, `client`. |

## Open questions

1. **`EntityDamaged` in `receive.rs`.** Accepted. Section "The decision of open question 1"
   gives the condition and the evidence. The text of the question stays below. Determinations 9 and 17 move it: `receive`
   is the one file that uses it as a parameter. It is a public message of 11 lines. Without it,
   `client_entity` ends at 15 entries and no margin. With the fallback of `ticked`, the move is
   necessary to reach 15. The author recommends the move in step 1.
2. **`AddEntityData` and the carried block state.** For the owner. Determinations 9 and 17 move
   it into `remove_spent_entities.rs`. The type holds the same fact as `Fall::carried` of the
   server, so its final home can be a shared component. The author recommends no move in this
   RFD. A later change of the falling block decides the shared component, and the type moves
   once.
3. **One type for the collision tables.** For the owner. `ClientPhysicsTables` and
   `PhysicsTables` hold the same value, which the same function builds. The author recommends
   an issue that gives one resource type to the crate that both sides take. That change touches
   no entry of `client_entity`.

4. **One component for the stack of an item entity.** For the owner. `ItemEntityStack` and the
   stack entity of the server hold the same fact in two models. RFD 8 owns the model of a stack.
   The client has no `Stacks`, so it cannot hold the server model without a change of RFD 8. The
   author recommends no change in this RFD. The file stays in `client_entity`, and its entry
   count is in each number of this RFD.

## What would reopen this

- A dependency of `client_headless`, other than `client_entity`, gets `entity_visual_frame`. The
  witness of step 2 then ends, and no profile row catches it.
- A crate takes the packet side of `client_entity` without the simulation, or the reverse. A cut
  of the two concepts then has a witness.
- A shared component for the carried block state of a falling block. Then `AddEntityData` moves.
- `entity_visual` gets a cut that makes room for the types of `tracked_velocity` and
  `orb_interpolation`. Half 2 of the candidate is then a new question, and it still needs a home
  for the two systems.

## Objections

The review pass of RFD 1 did not run. No objection is recorded. The author did not load the
skills `bevy-ecs` and `rust-style` before the design. The reviewer checks the observers, the set
`ClientEntityMotion` and the order of step 2 against them.

## References

- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 33: Cut the client program, the client GUI and the crates below them.
  `docs/rfd/0033-client-app-cut.md`.
- RFD 34: Cut the client world, the client inventory and the client entities.
  `docs/rfd/0034-client-world-cut.md`.
- RFD 35: Cut the render, model, mesh and entity view crates. `docs/rfd/0035-render-cut.md`.
- `AGENTS.md`, sections "Layers" and "ECS".

## Status

2026-12-10: first text. The author measured the facts at commit `9c2614f7f`. No determination
exists. Four questions are open.

2026-12-10: open question 1 is accepted with a condition, and the condition holds. Three
questions are open.
