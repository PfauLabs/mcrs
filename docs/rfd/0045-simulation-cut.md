# RFD 45: Cut the queues out of the block simulation kernel

- Authors: andreypfau
- State: published
- Labels: crate, rules

This RFD holds step 8 of RFD 40. It closes the `wide-directory` finding of
`mcrs_minecraft_simulation`. It finds one reader that takes a part of the kernel without the
step: the column store of `engine_columns`. The reader exists today, and it reaches the queues
through a pair of messages. This RFD gives the change that lets it read the queues directly, the
crate that the change makes, and the steps. Read it before you move a file of `simulation`,
change `BlockShard`, or change how a column saves its scheduled ticks.

The state is published. The determination: the column store owns the scheduled ticks, the
protocol of the column store goes, and the queues move to `mcrs_minecraft_simulation_queue`.
Section "Status" gives the rulings. Names in this RFD drop the prefix `mcrs_minecraft_`.

## Problem

`.deslop-please.allow` holds one line of `wide-directory` for `simulation`. After steps 1 and 2
of RFD 40 the crate holds 16 entries, and the limit of RFD 14 is 15. RFD 40 tested each cut and
each move of files, and each failed for a fact. It named three candidate readers and measured
no one of them.

## What is known

The author read the facts at commit `151dcb4f7`. Each `cargo tree` command ran with
`CARGO_BUILD_RUSTC_WRAPPER=` in the environment. A count of a tree includes the crate itself.

- The users of a crate come from `cargo tree -i <crate> -e normal --workspace`.
- The stand-alone tree of a crate is the command of RFD 26, section "The checks".
- The items that a user names come from a search for `mcrs_minecraft_simulation::` in `crates/`,
  `tools/` and `examples/`. A file under `tests/` or `benches/` counts as a dev-dependency.

### The entries today

`src/` of `simulation` holds 16 entries and 3194 lines.

| Entry | Lines | It holds |
|---|---|---|
| `lib` | 57 | the `mod` lines, the re-exports and one size test |
| `access` | 26 | `SectionProperties`, `SimulatedSections`, `SimulationVolume`, `PartitionKind` |
| `chain` | 160 | `ChainLimit` and the private chain of neighbour updates |
| `cx` | 824 | the private step context and its implementation of the block contract |
| `event_queue` | 217 | `BlockEvent`, `QueuedEvent`, `EventQueue` |
| `message` | 92 | `Message`, `MessageBody`, `UpdateRequest`, `ChainOrigin` |
| `output` | 137 | `StepOutput`, `StepReport`, `BlockWrite`, `Destroyed`, `ChainLedger`, `StepError` |
| `overlay` | 130 | the private volume of one tile task |
| `policy` | 253 | `OrderingPolicy`, `ChainOrder`, `VanillaOrder`, `SemanticOrder`, `CollectScratch` |
| `random_step` | 115 | `random_step`, `TileRun`, `TileScratch` |
| `region` | 54 | the private bounds and colour of a tile |
| `section` | 20 | the private section order and two size helpers |
| `shard` | 111 | `BlockShard`, `KernelConfig`, `Env`, `Phase`, `PhaseInput`, `StepAt` |
| `step` | 304 | `step` |
| `tick_queue` | 505 | `TickQueue`, `PositionedTick`, `SavedTick`, `SectionTicks`, `SectionTicksRef`, `Collected`, `Queued` |
| `tile_task` | 189 | the private task of one tile |

### The users

`cargo tree -i` gives two direct users: `engine_block` and `server`. The trees of 16 other
workspace crates hold `simulation`, each through `engine_block`.

| Crate | Crates in its stand-alone tree | Holds `simulation` | Holds `engine_columns` |
|---|---|---|---|
| `simulation` | 43 | | no |
| `block_behaviour` | 39 | no | no |
| `random_tick` | 38 | no | no |
| `scheduled_tick` | 25 | no | no |
| `engine_columns` | 216 | no | |
| `engine_column_streams` | 221 | no | yes |
| `vanilla_light` | 255 | no | yes |
| `engine_player_flow` | 334 | no | yes |
| `vanilla_command` | 364 | no | yes |
| `engine_block` | 339 | yes | yes |
| `engine_cells` | 399 | yes | yes |

The tree of `engine_columns` holds `mcrs_voxel`, `core`, `random_tick`, `scheduled_tick`,
`rustc-hash`, `thiserror`, `anvil` and `volume_paletted`. It does not hold `block_behaviour`.

### The readers of each file

| File | Items that production code outside the crate names | Reader |
|---|---|---|
| `access` | `SectionProperties`, `SimulatedSections`, `PartitionKind` | `engine_block` |
| `chain` | `ChainLimit` | `server` |
| `cx` | none; the file is private | |
| `event_queue` | `BlockEvent` | `engine_block` |
| `message` | `Message`, `MessageBody`, `ChainOrigin` | `engine_block` |
| `output` | `BlockWrite`, `ChainLedger`, `Destroyed`, `StepOutput` | `engine_block` |
| `overlay` | none; the file is private | |
| `policy` | `VanillaOrder` | `engine_block` |
| `random_step` | `random_step`, `TileRun`, `TileScratch` | `engine_block` |
| `region` | none; the file is private | |
| `section` | none; the file is private | |
| `shard` | `BlockShard`, `Env`, `Phase`, `PhaseInput`, `StepAt`; `KernelConfig` | `engine_block`; `server` |
| `step` | `step` | `engine_block` |
| `tick_queue` | `TickQueue`, `SavedTick`, `SectionTicksRef` | `engine_block` |
| `tile_task` | none; the file is private | |

- `engine_block` names the kernel in three files: `block_simulation.rs`, `block_mail.rs` and
  `cell_volume.rs`.
- `server` names `ChainLimit` and `KernelConfig` in `vanilla_blocks.rs`. Its tree holds
  `engine_block`.
- `engine_cells` reads `BlockMail`, `BlockOutbox` and `BlockSimulation` of `engine_block`. It
  names no item of `simulation`.
- Only tests and two benches name `SemanticOrder`, `ChainOrder`, `PartitionKind::Cell`,
  `EventQueue`, `TickQueue::put_section`, `release_empty` and `next_due`, and the three functions
  `heap_bytes`. The benches are `random_ticks.rs` of `engine_section` and `random_ticks_save.rs`
  of `server`.

Thus no production crate takes a part of `simulation` without the rest today. This agrees with
RFD 40.

### The edges between the files

| Group | Files | It names |
|---|---|---|
| queues | `tick_queue`, `event_queue`, `policy`, `section` | no file outside the group |
| mail | `message`, `output`, `chain` | `event_queue` (`BlockEvent`) |
| step | `access`, `shard`, `cx`, `step` | queues, mail |
| random step | `random_step`, `tile_task`, `overlay`, `region` | step, mail, `policy` |

- `section.rs` holds helpers that are private to the crate. `tick_queue`, `policy` and
  `event_queue` call them. `event_queue` also names `Queued` of `tick_queue`.
- Thus the four files of the group "queues" are closed. A smaller set makes a private helper
  public only to cross a boundary.
- The external dependencies of the group are `mcrs_voxel`, `core` (`Direction`), `random_tick`
  (`GameTick`, `SubTick`, `TickKey`), `scheduled_tick`, `rustc-hash` and `thiserror`. The tree of
  `engine_columns` holds each of them.

### The reader that exists: the column store

`engine_columns` saves a column and loads it. The scheduled ticks of a column are a part of its
saved form: `ColumnTicks` of `anvil` holds a list of `StoredTick` for the blocks and one for the
fluids. While a column is loaded, its ticks live in the two `TickQueue` values of `BlockShard`.
`BlockShard` is a private field of the resource `BlockSimulation` of `engine_block`.
`engine_columns` is below `engine_block`, so it cannot read that resource.

Today the two crates move the ticks with this protocol.

| Direction | Mechanism | Files |
|---|---|---|
| store to queue | `engine_columns` pushes into the resource `LandedTicks`. `run_block_simulation` drains it and calls `hold_saved`. | `stored_columns_landing.rs`; `block_simulation.rs` |
| queue to store | `engine_columns` writes the message `ColumnTicksAsk`. `hand_over_column_ticks` of `engine_block` answers with `ColumnTicksAnswer`. Three systems of `engine_columns` read the answers. | `cold_columns.rs`, `column_ticks_exchange.rs`, `column_store_plugin.rs`; `block_simulation.rs` |

- The protocol needs the set `ColumnTicksExchange` with three members, in two schedules:
  `FixedUpdate` and `Last`. `engine_block` registers `hand_over_column_ticks` two times.
- `write_cold_columns`, `save_dirty_loaded_columns` and `save_all_loaded_columns` pair an answer
  with its ask by position: `answers.next_if(|answer| answer.entity == ask.entity)`.
- `block_simulation.rs` holds about 170 lines for the protocol: `hold`, `copy_column`,
  `take_column`, `hand_over_column_ticks`, `hold_list`, `Ordered` and `Taken`. These lines hold
  a rule of the save: the order of the saved list, the delay of an active tick, and the sequence
  of a restored tick. They call no function of the step.
- The protocol exists for one reason: the queues are a field of the shard, and only the driver
  of the step holds the shard.
- `src/` of `engine_columns` holds 15 entries. `column_ticks_exchange.rs` holds only the set
  `ColumnTicksExchange`. `src/` of `engine_block` holds 14 entries.
- `BlockSimulation` also holds `held` and `activated`. `held` holds the sections whose loaded
  ticks wait for `RUNS_SCHEDULED_TICKS`. `activated` holds the columns with an activated section
  since the last save. The answer reads `activated` for its member `changed`.
- `hand_over_column_ticks` carries an `expect` of `mcrs::alloc_in_tick`. The three systems of
  `engine_columns` that read the answers each carry one too.
- `ColumnTicks` of `anvil` holds `StoredTick<Id<Block>>` and `StoredTick<Id<Fluid>>`. These are
  the two types of `WorldKinds` of `engine_block`.

### What `BlockShard` holds

| Field | Class | Reader outside the step |
|---|---|---|
| `block_ticks`, `fluid_ticks` | truth; the save holds it | the column store |
| `events` | truth; the save does not hold it | none |
| `clock` | truth | none |
| `scratch`, `collected_blocks`, `collected_fluids`, `ticking`, `palette`, `chain`, `rain_hits` | scratch of one step | none |

`TileTask` makes one `BlockShard` for each tile. It uses the scratch and never pushes into the
queues of that shard: a tile task defers each tick as a message. It reads the queue of the real
shard through `TileCx::base`, for `has_scheduled_block_tick` only.

Thus the shard joins a state that a second crate saves with the scratch of the step. This is
the cause of the finding: the one reader of the queues cannot take them.

### The three candidate readers of RFD 40

| Candidate of RFD 40 | Result |
|---|---|
| The crate that moves the scheduled ticks between a column and the queue | It exists: `engine_columns` owns the two ends of the protocol. It becomes the witness when the queues leave the shard. |
| The crate that saves a column | No witness. `StoredTick` is a type of `anvil`, and `SavedTick` of `tick_queue.rs` has the same four members and a sequence. `anvil` has 113 crates in its tree and does not read the queue. The owner of one tick form is `scheduled_tick`, and that gives no boundary in `simulation`. See the open points. |
| A driver of the scheduled ticks without the random ticks | No witness. One system of `engine_block` runs the two steps in one loop. No user asks for one of them. |

### Other checks

- **Generator.** `owners.rs` is a file of the tool `keys_generator`. It names no crate of this
  RFD. Each move is a move by hand.
- **Open pull requests.** #707, #1145, #1158, #1205 and #1217 are open. No one of them touches
  `simulation`, `engine_block` or `engine_columns`.
- **Profiles.** `crates/profiles.json` has no row for these crates. The profile "Kernel caller"
  refuses Bevy and `tokio`, and no tree of the kernel holds one. The profile test gives no cut.
- **Placement.** RFD 40 ran the placement rules of RFD 14. They do not lower the count.

## Proposal

### The design: the column store owns the queues

The scheduled ticks are truth, and the save holds them. Their owner is the crate that saves
them. The step borrows the queues for one call and does not own them.

- `BlockShard` loses `block_ticks` and `fluid_ticks`. It keeps `events`, `clock` and the scratch.
- The step takes the two queues as a borrow beside the shard. A tile task reads the queue of
  the block ticks through a shared borrow, as it does today through `TileCx::base`.
- `engine_columns` gets the resource `ScheduledTicks`. It holds a `TickQueue<Id<Block>>`, a
  `TickQueue<Id<Fluid>>`, `held` and `activated`. These are the types of `ColumnTicks`, so the
  resource names no type of `engine_block`.
- The landing of a column puts its ticks into `ScheduledTicks` directly. `LandedTicks` goes.
- The three systems that save a column take the ticks from `ScheduledTicks` directly. The
  messages `ColumnTicksAsk` and `ColumnTicksAnswer`, `TickHandoff` and the set
  `ColumnTicksExchange` go.
- `hold`, `copy_column`, `take_column`, `hold_list`, `Ordered` and `Taken` move from
  `block_simulation.rs` to one file of `engine_columns`. `hand_over_column_ticks` goes, with its
  `expect`. Its allocations join the `expect` that each of the three systems carries; the
  implementer changes the number of `alloc_sites` only.
- The activation of the held sections stays a call in `run_block_simulation`, because it reads
  the volume through `SimulatedSections`. It writes `held` and `activated` of `ScheduledTicks`
  before the step. The column store reads `activated` after the step.
- `engine_columns` gets the set `ColumnSaveSet` in `column_store_plugin.rs`, beside
  `StoredColumnLandSet`. The three save systems are its members. `engine_block` orders
  `BlockSimulationSet` after `StoredColumnLandSet` and before `ColumnSaveSet`.
- The column store inserts `ScheduledTicks` in each dimension. Without the block simulation, the
  queue keeps the stored ticks of a column, and the save writes them back. **Superseded**:
  `engine_block` inserted the resource, and the landing and the save systems took it as an `Option`.
  Section 9 of [RFD 84](0084-memory-of-idle-players.md) gives the reason.

The resource lives in the engine layer. The queue crate gets no `bevy` feature.

### The crate map

| Crate | Directory | Entries of `src/` | Files |
|---|---|---|---|
| `simulation_queue` (new) | `crates/rules/world/` | 5 | `lib`, `tick_queue`, `event_queue`, `policy`, `section` |
| `simulation` | `crates/rules/world/` | 12 | `lib`, `access`, `chain`, `cx`, `message`, `output`, `overlay`, `random_step`, `region`, `shard`, `step`, `tile_task` |
| `engine_columns` | `crates/engine/world/` | 15 | `column_ticks_exchange` goes; `scheduled_ticks` comes |
| `engine_block` | `crates/engine/world/` | 14 | no file comes or goes |

- `crates/rules/world/` holds 8 crates today and 9 after the cut.
- `section.rs` keeps its own file: three files of the new crate name its helpers
  (determination 9 of RFD 14).
- `simulation` depends on `simulation_queue`. `simulation_queue` depends on `mcrs_voxel`,
  `core`, `random_tick`, `scheduled_tick`, `rustc-hash` and `thiserror`.
- `simulation_queue` does not start as `#![no_std]`. Its dependency `random_tick` is a crate
  with `std`, and `FxHashMap` of `rustc-hash` is a map of `std`. The commit message says so.

### The witness

`engine_columns` takes `simulation_queue` without `step`. It names `TickQueue`, `SavedTick` and
`SectionTicksRef` of `tick_queue.rs`. The files `event_queue`, `policy` and `section` go into
the crate because the group "queues" is closed, not because the witness reads them.

The check, after step 3 of the migration, with `CARGO_BUILD_RUSTC_WRAPPER=` in the
environment:

```sh
cargo tree -p mcrs_minecraft_engine_columns -e normal \
  --config 'resolver.feature-unification="selected"' --prefix none \
  | awk '{print $1}' | sort -u | grep -E '^mcrs_minecraft_simulation(_queue)?$'
```

The expected output is one line: `mcrs_minecraft_simulation_queue`. Today the tree holds
neither crate. This is a prediction, not a measurement. The pull request of step 3 runs the
check and gives its output. The pull request removes the line of `.deslop-please.allow` only
when the output agrees.

The cut has two parts. `simulation_queue` is the lower part, because `simulation` depends on
it. A production crate takes the lower part without the upper part, so the cut has a meaning
(determination 13 of RFD 14).

## Migration

Each step is one pull request of the type `refactor` and one implementer job. No step changes
behaviour. No step leaves a re-export of a moved item. Each step updates `docs/crates.md`. The
steps run in order. A change at the call sites of a user crate is part of the step that makes
it, as in step 1 of RFD 40.

1. **The step borrows the queues.** Crates: `simulation`, `engine_block`.
   - Files: `shard.rs`, `step.rs`, `random_step.rs`, `tile_task.rs`, `cx.rs` of `simulation`;
     `block_simulation.rs` of `engine_block`.
   - `BlockShard` loses the two queues and their four accessors. `step` and `random_step` take
     the two queues as a borrow. `BlockSimulation` holds the two queues beside the shard.
   - The protocol of the column store does not change in this step.
2. **The column store owns the queues.** Crates: `engine_columns`, `engine_block`.
   - Files: `cold_columns.rs`, `column_store_plugin.rs`, `stored_columns_landing.rs`, `lib.rs`;
     `column_ticks_exchange.rs` goes; `scheduled_ticks.rs` comes. In `engine_block`:
     `block_simulation.rs`.
   - Apply section "The design". `engine_columns` depends on `simulation` for one step. Its
     tree then holds `block_behaviour`; step 3 removes the edge.
3. **The cut.** Crates: `simulation`, the new `simulation_queue`, `engine_columns`,
   `engine_block`, `engine_section` (bench), `server` (bench).
   - Files: move `tick_queue.rs`, `event_queue.rs`, `policy.rs` and `section.rs`. Split the
     `pub use` lines of `lib.rs`. Change the `use` lines and `Cargo.toml` of each user. Add the
     crate to the workspace. Remove the line of `simulation` from `.deslop-please.allow`.
   - The cut makes no private item public. Each item that the remainder names is `pub` today.
   - The size test of `lib.rs` names `QueuedTick` and `SectionQueue`. It moves to the new crate.

The checks of each step:

- `cargo nextest run -p <crate>` for each crate that the step touches, and
  `cargo nextest run --workspace` once before the push;
- `cargo bench --no-run -p mcrs_minecraft_engine_section -p mcrs_minecraft_server`;
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding;
- `ls <crate>/src | wc -l` gives at most 15 for each crate of the step;
- step 3 only: the check of section "The witness", with its output in the pull request body;
- a search of `docs-site` and `docs/spec` for each moved file and each removed type.

Stop rules. The implementer stops and reports to the author when one of these occurs:

- a test of the save or the load of the ticks needs a new expected value;
- the order of a saved list, the delay of an active tick or the sequence of a restored tick
  needs a change;
- `engine_columns` needs a 16th entry;
- the cut needs an item of the group "queues" to become `pub`, or a `pub` item of
  `simulation` to move to the new crate without a reader there;
- the output of the witness check is not the expected line;
- a step needs a new `#[allow]` or `#[expect]`, or a new `alloc_sites` attribute.

## Options not chosen

| Option | Why not |
|---|---|
| Cut first, then move the owner | The witness exists only after the move. A cut without it has no meaning (determination 13 of RFD 14). |
| Steps 2 and 3 in one pull request | Step 2 moves the owner of truth and needs a review of parity. Step 3 is a move of files. In one pull request the move hides the parity review. |
| `ScheduledTicks` in the new crate, behind a `bevy` feature | A feature gate hides code. The resource is engine state and belongs to layer 5. |
| `ScheduledTicks` in `engine_block` | `engine_columns` is below `engine_block` and cannot read it. The protocol stays. |
| One queue per column, as a component | The step reads the due ticks of a dimension in one order. A component per column breaks that order. |
| A smaller cut: `tick_queue` alone | `section.rs` is private to the four files. A smaller set makes a private helper public only to cross a boundary. |
| Move the activation to `engine_columns` | It reads `SimulatedSections` of `simulation`. `engine_columns` would keep the edge to `simulation`. |
| One tick form for `StoredTick` and `SavedTick` | It gives no boundary in `simulation`. It is open question 3. |

## Open questions

1. **For the owner: the determination.** Is the design of section "Proposal" accepted, with the
   protocol of the column store removed?
2. **For the owner: the name.** The author proposes `mcrs_minecraft_simulation_queue`. The crate
   holds the queue of the scheduled ticks, the queue of the block events and the order policy.
3. **For the owner: one tick form.** `StoredTick` of `anvil` and `SavedTick` have the same four
   members. Step 2 keeps the two and converts them in `engine_columns`. A later RFD can merge
   them into `scheduled_tick`.
4. **For the owner: the temporary edge.** Step 2 adds an edge from `engine_columns` to
   `simulation`, and step 3 removes it. Is an edge for one pull request acceptable?

## What would reopen this

- A stop rule of step 2 occurs. The design returns to the author before step 3.
- A crate other than `engine_block` needs the step without the column store. Then the owner of
  the queues is a new question.
- A later RFD merges `StoredTick` and `SavedTick`. Then the conversion of step 2 moves.

## References

- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 40: Cut the block simulation, the path search and the loot chain.
  `docs/rfd/0040-rules-cut.md`.
- `docs/spec/block-simulation.md`.

## Status

2026-12-10: first complete text. The author measured the facts at commit `151dcb4f7`.

2026-12-10: the lead gives these rulings on the open questions.

- Question 1: the design of section "Proposal" is accepted. The protocol of the column store goes.
- Question 2: the name `mcrs_minecraft_simulation_queue` is accepted.
- Question 3: `StoredTick` and `SavedTick` stay two types. A later RFD merges them.
- Question 4: the edge from `engine_columns` to `simulation` for the one pull request of step 2
  is accepted.

2026-12-10: step 1 is done. `BlockShard` holds no queue. The type `StepState` of `shard.rs`
lends the shard and the two queues to `step` and `random_step` in one argument. A lint limits a
function to seven arguments, so the two queues do not travel as two more arguments. A tile task
keeps two empty queues of its own, as its shard did before the step.

2026-12-10: step 2 is done. The resource `ScheduledTicks` of `scheduled_ticks.rs` in
`engine_columns` holds the two queues, `held` and `activated`. The landing holds the ticks of an
owned column directly. The three save systems copy or take the ticks directly and are the members
of `ColumnSaveSet`. `LandedTicks`, `ColumnTicksAsk`, `ColumnTicksAnswer`, `TickHandoff`,
`ColumnTicksExchange` and `hand_over_column_ticks` are gone. `StepState` is a public type of
`simulation`. The system that sends the hold of a cold column to the store is
`report_cold_columns`.

Open point for the author: a tile task still owns two empty queues.
