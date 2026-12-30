# RFD 71: A column supply that never starves its workers

- Authors: andreypfau
- State: discussion
- Labels: engine, worldgen, light, performance

This RFD gives a new shape for the path from a ticket or a view to a loaded column. The workers
that generate columns must always have work while work exists. No fixed window and no count per
tick may limit the throughput. The tick still never waits. Read this RFD before you change the
column store, the column generator, the staging store or the light stage.

The branch of the pull request builds this design, with the exceptions that sections "Migration"
and "Result" name. Where the design and the code differ, the text of each section states what the
code does. The sections "Problem", "What is known" and the tables at `db1fd6a684` describe the
state before the change and stay as history.

The maintainer made the determinations of section "Determination" on 2026-12-16. The maintainer
gave the goals, the measurements and the constraints too. A choice outside that section that the
maintainer did not make keeps the mark "Proposed". It is the proposal of the agent that wrote
this text.

## Terms

This RFD uses each term with one meaning only.

- **Column**: the full height of the world above one chunk position, as `ColumnPos` names it.
- **Cell**: one world that ticks a dimension or a part of it, as `docs/cells.md` defines it.
- **Host**: the main app. It routes the inputs and the outputs of the cells.
- **Machine**: the computer that runs a measurement.
- **Stage**: the far end of a `Link` of `mcrs_engine_link`. This RFD names three stages.
  - **Store**: `StoreStage` of `mcrs_engine_store` on the thread `ChunkStore`.
  - **Generator**: `GenerationStage` of `mcrs_minecraft_vanilla_worldgen_noise` on the thread
    `ColumnGen`. Its workers are tasks on the shared compute pool.
  - **Light stage**: `LightStage` of `mcrs_minecraft_vanilla_light`.
- **Level**: a position on the ladder of the generator, from `Planning` to `Delivered`
  (`Stage` in `staging.rs`). A **rung** is one feature pass. Each rung has a run level and a merge level.
- **Task**: one unit of work on a pool, such as a fill, a run, a merge, a pack or a light epoch.
- **Ready task**: a task whose inputs are all in the staging store.
- **Window**: a fixed count of requests or tasks that can be open at one time.
- **Reach square**: the square of columns that the top level of one column reads. Its reach is
  `2 × rungs` columns on each side (`ladder_reach` in `staging.rs`), so its side is
  `4 × rungs + 1` columns.
- **Landing**: the action of a cell that turns an arrived column into section entities.
- **Tick crossing**: a point where a column waits for the next tick of a cell or of the host.
- **Busy cores**: the CPU time of all threads of the process, divided by the wall time.
- **Track**: one line of work toward the throughput goal. Track 1 is this RFD. Track 2 has no
  RFD yet.

## Problem

This section describes the baseline before the change. The generator does not get enough work. On the benchmark machine, a forceload of 16 384 columns
in a fresh world loads 1198 columns each second. The workers are idle for most of the run.
Another Rust server loads 1778 columns each second on the same CPU set.

The cause is a chain of limits. The first limit is a window of 64 store reads, and each read
returns one tick later. With a wider window, a second limit inside the generator stops the
throughput at 1676 columns each second with 12.9 busy cores. Behind it is a count of section
spawns for each tick.

Light runs on a separate pool of a fixed size. The staging store frees nothing when no player
views the area, so the memory grows with the forceload.

Each limit is a local answer to one problem. Together, they make the throughput a function of
the tick rate and of constants, not of the CPU.

## What is known

### Measurements

The maintainer measured these numbers. The machine is an AMD EPYC 9454 with a cpuset of 16 CPUs.
The build targets x86-64-v3. The scenario is a forceload square of radius 64 (16 384 columns) in
a fresh world, with the tick frozen. Section "Benchmark" gives the procedure.

| Fact | Value |
|---|---|
| Throughput at the baseline `8de506f690` | 1198 columns/s |
| Throughput with `GET_WINDOW = 65536` | 1676 columns/s |
| Busy cores with the wide window | 12.9 of 16 |
| Busy share of the `ChunkGen` workers with the wide window | about 63 % |
| Columns that wait for generation with the wide window | up to 12 000 |
| Columns that wait for a store read at the baseline | about 7400, while 64 to 175 are in generation |
| CPU time of the `ChunkStore` thread | 0.06 s in a run of 13.7 s |
| CPU time for each column | 7.95 ms |
| Busy share of the light threads | 40 to 50 % |
| Tick gap p99 | 65 ms; 94 ms when 171 columns (4096 section spawns) arrive in one tick |
| Staging memory with no player | about 380 KiB for each column, never freed; 8.5 GiB at radius 64 |
| Other Rust server | 1778 columns/s, 13 to 15 busy cores |

The figure of 7.95 ms is the CPU time of the whole process during the generation window, divided
by the columns. It thus includes light, the pack and the landing. The maintainer gave this
answer.

The other server is known only by its published description. This text does not use its code.
Its known idea is one compute pool with an adaptive plan of jobs. It generates into dense 16-bit
buffers and packs them into palettes once, after light.

### The pipeline before the change, at `db1fd6a684`

Each statement is a read of the code at commit `db1fd6a684`, before the change. It is history: the
code of the branch differs. A path is relative to `crates/`.
The table follows one column of a forceload in a fresh world. The column "Waits" names each
point where progress waits for a tick, a window or a count.

| # | Action | Where | Waits |
|---|---|---|---|
| 1 | A ticket spawns the sections of the column as entities in `Loading`, nearest first | `engine/world/mcrs_minecraft_engine_column_lifecycle/src/ticket.rs:157`, `:184` | `MAX_SPAWNS_PER_TICK = 4096` sections each tick (`ticket.rs:22`): 170 columns of 24 sections |
| 2 | The cell reads the spawn message and calls `ColumnStoreLink::take` | `engine/world/mcrs_minecraft_engine_columns/src/stored_columns_landing.rs:52`, `:78` | none |
| 3 | `take` opens a read and sends `StoreInput::Get` | `engine/world/mcrs_minecraft_engine_columns/src/column_store.rs:447`, `:295`, `:315` | `GET_WINDOW = 64` open reads (`column_store.rs:42`, `:303`); the rest wait in `waiting_gets` |
| 4 | The cell output carries the Get to the host | `engine/host/mcrs_minecraft_engine_cells/src/dim_tick.rs:294` (`DimOutput.store_inputs`, `:89`) | the end of the cell tick |
| 5 | The host sends the Get to the store | `engine/host/mcrs_minecraft_engine_cells/src/dim_cells.rs:906` (`send_to_stores`) | none |
| 6 | The store answers on its thread; a disk read parses the record on the same thread | `engine/core/mcrs_engine_store/src/store_stage.rs:156`, `:428`; `engine/world/mcrs_minecraft_region_disk/src/region_disk.rs:160` | none for a missing column |
| 7 | The host collects the answer at the start of its next dimension pass | `dim_cells.rs:808`, `:824`, `:847` | **one tick** |
| 8 | The cell receives the answer and frees a slot of the window | `dim_tick.rs:236`; `column_store.rs:267`, `:277`, `:322` | the start of the cell tick |
| 9 | Only a `Missing` answer becomes a generation request | `stored_columns_landing.rs:135`; `column_store.rs:160` (`read_generated`) | none |
| 10 | The cell output carries the request to the host | `dim_tick.rs:295` (`DimOutput.generation_asks`, `:90`) | the end of the cell tick |
| 11 | The host routes the request and sends `GenerationInput::Want` | `engine/host/mcrs_minecraft_engine_generation/src/generation_plugin.rs:39`; `vanilla/world/mcrs_minecraft_vanilla_worldgen_noise/src/world_generation.rs:90` | after the cells tick, in the same pass |
| 12 | The generator plans, fills, runs each rung and merges each rung | `generation_stage.rs:789`, `:1042`, `:1120`-`:1175` | see the next table |
| 13 | The generator packs the column on its dispatch thread | `generation_stage.rs:494`, `:522`, `:545` | serial on one thread |
| 14 | The host collects the answer and gives it to the cell | `world_generation.rs:108`; `generation_plugin.rs:55`; `dim_cells.rs:593`, `:848` | **one tick** at most |
| 15 | The cell lands each arrived column at the start of its tick | `stored_columns_landing.rs:90` | no count limit; one deep copy for `keep_provisional` (`:152`) |
| 16 | The cell keeps the column as provisional in the store and sends its blocks to the cold light | `column_store.rs:362`; `engine/world/mcrs_minecraft_engine_columns/src/column_production.rs:143`, `:149` | one deep copy of the blocks (`:149`) |
| 17 | Light starts when the column and its 8 neighbours have landed | `engine/world/mcrs_minecraft_engine_column_streams/src/column_streams.rs:471`, `:526` | the 3×3 must land first |
| 18 | The light stage runs epochs on its own pool | `vanilla/world/mcrs_minecraft_vanilla_light/src/light_stage.rs:199`, `:370` | see the light table below |
| 19 | The lit column settles in the store | `column_production.rs:217`, `:266` | one deep copy (`settle(column, stored.clone())`) |

The limits inside the generator. The paths are in `vanilla/world/mcrs_minecraft_vanilla_worldgen_noise/src/`.

| Limit | Where |
|---|---|
| `IN_FLIGHT_PER_THREAD = 8`, so `max_in_flight` = 8 × threads = 128 | `generation_stage.rs:68`; `world_generation.rs:64` |
| `max_dispatch_per_pass = 256` | `generation_stage.rs:81` |
| The budget of a pass is `max_in_flight - occupied()`, at most 256 | `generation_stage.rs:789`-`:793` |
| `occupied()` counts the tasks in flight **and the parked columns** | `generation_stage.rs:146` |
| `has_work()` is false when `occupied() >= max_in_flight` | `generation_stage.rs:766` |
| When the fills exceed the threads, the fills go in groups of 4×4. The groups are split into `num_threads` tasks, so one task fills many groups | `generation_stage.rs:649`, `:1042`-`:1083` |
| A 4×4 group shares its climate samples and its aquifer cells | `generation_stage.rs:907`-`:918` |
| The `ChunkGen` pool has `num_threads` threads, apart from every other pool | `generation_stage.rs:115` |
| With no player, every column has the distance 0, so the queue order is the position only | `engine/world/mcrs_minecraft_engine_session/src/column_distance.rs:4` |

The limits of light. The paths are in `vanilla/world/mcrs_minecraft_vanilla_light/src/`.

| Limit | Where |
|---|---|
| The pool has `available_parallelism() / 4` threads, at least 1 | `light_budget.rs:34`; `light_stage.rs:370` |
| At most `epochs_in_flight` epochs run; the default is the thread count of the `AsyncComputeTaskPool` | `light_budget.rs:27`; `light_stage.rs:205` |
| An epoch holds at most `cells_per_epoch = 8 << 20` cells | `light_budget.rs:26` |
| A new epoch must not overlap the area of a running epoch | `light_stage.rs:208`; `rules/world/mcrs_minecraft_light_engine/src/queue.rs:153` |

The staging store is in `rules/worldgen/mcrs_minecraft_worldgen_staging/src/staging.rs`. At
`db1fd6a684`, before the change:

- An entry keeps the filled snapshot, one staged snapshot for each rung and nine deltas for each
  rung (`staging.rs:182`-`:188`).
- `evict_outside_halo` is the only bulk release. `screen` calls it only when a view exists
  (`generation_stage.rs:206`, `:226`, `:268`). `outside_halo` is false when no view exists, so
  `finish_stage` keeps each column (`generation_stage.rs:356`).
- The generator does not call `release_merged_below` (`staging.rs:283`). Only the area driver
  `rules/worldgen/mcrs_minecraft_worldgen_generator/src/generate_area.rs:100` calls it.
- The merge calls `Arc::unwrap_or_clone(base)` (`generation_stage.rs:1168`). This copies the
  snapshot when a second holder exists. The code shows two holders that are not tasks:
  - A rung can have no deltas. Then `insert_staged` keeps the same `Arc` in two slots: the slot
    of the rung and the slot below it (`generation_stage.rs:1149`-`:1159`).
  - A column read from the store gets one `Arc` in each rung (`insert_saved`, `staging.rs:237`,
    called at `generation_stage.rs:380`).
- By the dependencies of the ladder, each run that reads a base has ended before the merge of
  that base starts. This is a reading of the code, not a measurement.

The store and existence, at `db1fd6a684`, before the change:

- `RegionFile::open` reads the 8 KiB header once and keeps it
  (`data/storage/mcrs_minecraft_region_file/src/region.rs:65`). `read_record` returns nothing for
  an empty header entry before it reads a body. `present` lists the columns of a region from the
  header (`region.rs:146`).
- `RegionDisk::read` calls `path.is_file()` for each Get (`region_disk.rs:170`).
- Thus the store already knows that a column is absent at the cost of one lookup in memory. The
  cost of a missing column is the tick crossings and the window, not the knowledge.
- A present header entry can still answer `Missing`: a column below the status Full, or a
  quarantined column (`region_disk.rs:162`-`:165`).

### What the measurements show, and what they do not show

This section states what the baseline showed. The first limit is known. The window admits 64 reads, and each read returns one tick later. Thus
the rate is at most 64 × 20 = 1280 columns each second. The store is not slow: its thread used
0.06 s of CPU.

The second limit is not known. The code shows three candidates:

1. **H1: parked columns use the budget.** `occupied()` adds the parked columns to the tasks in
   flight. A column parks while it waits for structure starts. Parked columns can fill the 128
   slots while the workers are idle.
2. **H2: the dispatch thread is busy.** `take_generated` packs each section and copies the biomes
   and the heightmaps on the `ColumnGen` thread. The readiness checks and the queue walk run
   there too.
3. **H3: coarse fill tasks.** Many groups of fills go into `num_threads` large tasks. While the
   last of these tasks runs, the other workers can be idle.

The rise of the tick gap has two candidates too. At 171 columns in one tick, the cell spawns 4096
section entities and lands 171 columns. The measurement does not separate the two.

Light is not a limit at the measured point: its threads are 40 to 50 % busy. Its risk is the
latency of the landed 3×3 and the partition of the CPUs between two pools.

The measure commit of the migration measures each candidate. The design removes H1, H2 and H3 in
all cases.

## Determination

The maintainer decided these points on 2026-12-16.

1. **The goal has two tracks.** Track 1 is this RFD: the throughput, with no starvation of the
   workers. Track 2 is the CPU cost of a column and needs an RFD of its own. It covers dense 16-bit generation
   buffers, packed to palettes once after light, and inlined hot accessors. The combined target
   of the two tracks is at least 2500 columns each second on 16 CPUs, with at least 15 of 16
   busy cores. The gate of this RFD is its own prediction of 1800 to 1950 columns each second.
   The gate also asks for at least 15 busy cores and a tick gap p99 not above the baseline. The
   staging bytes must stay within the budget.
2. **Shared ownership of immutable values is allowed for `'static` pool tasks.** Each kind of
   such a value has one named type and one release rule. Interior mutability stays forbidden.
   This amends #566. The section "Ownership, locks, dispatch and allocation" of `AGENTS.md`
   states the exception.
3. **A generated column arrives lit, on one condition.** An investigation of the light kernel
   had to confirm an entry that lights one column at the cost of one column. The investigation
   did not confirm it, so the condition failed. Part A of section "5. Light" stays and Part B
   does not come. Light stays after landing and runs on the one pool. The batched epochs of the
   migration step 7 are decided but not built in the branch. Section "5. Light" gives the reason.
4. **The build defaults change.** Section "Build defaults" gives the change and its
   measurements. The benchmark builds the default release profile.
5. **The landing budget is in units of cost.** The driver of the cell sets it from the
   measured landing time of earlier ticks. No system reads a clock for it.
6. **The process has one set of compute threads.** Generation, light and the store encoder are
   tasks of one pool with the CPU count minus one threads. A pool task does not start a nested
   parallel iterator. The unit of parallel work is a task. Section "7. One compute pool" records
   why the pools were split before. The delay of hot light after block edits is measured in a
   scenario with players before any proposal of a second pool.
7. **A generated column has one owner at a time.** A crash before the save loses the column. The
   generator then makes the same column again from the seed.
8. **A benchmark in the repository measures each step.** `cargo run -p genbench --release` runs it.
   Section "Benchmark" gives its procedure and its metrics. Each step of the migration reports
   the values before and after the step, from a dedicated x86 machine with 16 CPUs.
9. **One branch and one pull request carry this RFD and the whole implementation.** Each step
   of the migration is one commit, and each commit deletes the path that it replaces. Section
   "Migration" lists the steps.
10. **The numeric deviation `fast` is not part of this RFD.** It is a separate change.

The maintainer did not decide yet whether a want can come without the spawn of entities. Section
"Open questions" gives that question.

The branch meets three determinations in part. Determination 3 gives light after landing on the
one pool, with no batched epochs (section "5. Light"). Determination 7 holds for a column that
lands in sections. A column that only a view wants keeps its copies (section "6. The tick side").
The staging bytes of determination 1 are reported, but no byte budget bounds them (section "3.
Scheduling: a graph dispatched by readiness").

## Proposal

### Overview

Determination 9 names the steps of this design. Its details are proposed unless a determination
states them. Each stage consumes a queue of ready work. No stage has a window of a fixed count.
The cell limits new reads by the bytes of arrived columns that wait for landing. The generator
limits the work that it holds by pins and by a bound in columns.

1. A cell sends a Get and a conditional generation want together. A `Missing` answer turns its
   read into a wait for the generator, and the cell sends no second request.
2. The store answers `Missing` from the header in memory. The host sends the want of a missing
   column straight to the generator.
3. The generator dispatches each ready task at once, in the order of priority. Its dispatch
   thread does only bookkeeping. A pool task does each action on blocks, the pack included.
4. The generator, the light stage and the store encoder use one compute pool.
5. The staging store releases an entry when no pinned column lies within the reach of a fill. A
   bound in columns limits the released entries that stay.
6. A cell lands arrived columns within a budget for each tick. The column nearest to a player or
   to a join goes first, then the position of the column.

### Classification of the state

Proposed. Each value has one owner, as the rules of `bevy-ecs` ask.

| Value | Category | Owner | Release |
|---|---|---|---|
| The wanted columns of a cell, with their pins | truth | the cell (`ColumnStoreLink`) | when the last section of the column unloads |
| A Get, a want and a release | temporal fact | the boundary | consumed by the host |
| A conditional want that waits for the store answer | temporal fact | the host | on the store answer |
| The existence of a column on disk | materialized: the region header | the store | when the region file closes |
| A staged snapshot or a delta | materialized: the seed can make it again | the generator | when no pinned column lies within its reach and the bound of released columns drops it, or when its 3×3 is delivered |
| The pin count of a column | derived from the wanted, covered and packing columns within reach | the generator | when a pinning column leaves |
| The ready queue | derived from the levels of the entries | the generator | on each dispatch |
| The bytes of the staging store | derived; reported on the supply line, bounded by no budget | the generator | at each report |
| The bytes that a cell has not landed | materialized sum | the cell | on each arrival and landing |
| An arrived column that waits for landing | temporal fact | the cell | when it lands |
| The landing time of one unit of cost, as a moving average | materialized from the measured landing time of earlier ticks | the cell (`LandingPace`) | when the driver records a landing |
| The units of cost that the landing of the tick took | temporal fact | the cell (`LandingPace`) | when the driver records the landing |

### 1. Interest: a Get with a conditional want

Determination 9 names this step. Its details are proposed unless a determination states them. A
cell that wants a column sends the Get and a conditional want in the same tick. The want goes
through `DimOutput.generation_asks`. The host keeps the want until the store answers the Get. On
`Missing`, the host routes the want to the generator in the same pass. On `Found`, the host drops
it. On `Unreadable`, the host drops it too: a column that the store cannot read is never
generated, and the retry of the read sends a new Get with a new want.

A later change of the pin (from a view to a ticket) goes through the same field. The generic
store does not learn about generation, and the pin stays a type of the game.

The cell keeps one read for the column. A `Missing` answer of the store turns that read into a
wait for the generator (`read_generated`), and the cell sends no second request. The cell gets
the generated column or `Failed`.

The window `GET_WINDOW` and the queue behind it are gone. In their place, the cell counts the bytes
of the arrived columns that wait for landing. It adds an estimate for each Get that the store did
not answer: the moving average of the bytes of a stored column. The average starts at 320 KiB. The
bytes of a column are its section palettes, its light, its heightmaps and the rows of its block
entities and ticks. The count does not walk the data inside a block entity or a structure. The
budget is 256 MiB. When the sum exceeds it, the cell holds each new Get in a queue in the order of
the requests. It sends the held Gets in that order when an answer or the landing frees bytes. A
`Missing` answer has no bytes. The first estimate admits about 800 Gets in flight, so this limit
does not slow a fresh world. A world on disk has a limit in bytes. The cell does not order its Gets
by distance.
The landing orders the arrived columns (section "6. The tick side").

`MAX_SPAWNS_PER_TICK` stays in this RFD. This is a deviation from the goal "no count per tick".
The count admits 4096 sections, which is 170 columns each tick or 3400 columns each second. That
rate is above the target. The count also bounds the cost of the spawns in one tick, and the
measure commit measures that cost. Open question 1 asks whether a want must stop depending on
the spawn of an entity.

### Tickets by area

A hot ticket writes one message for its area: hold, release or move. The dimension counts the
holders of each area. Only the first holder raises the columns of the area, and only the last
holder lowers them. A move that empties one area and enters another changes only the columns that
differ. Two holders share a count only when their areas are equal.

The sections of a simulation area follow the same rule. Without the count, each player that joins,
moves or leaves repeats the work of the other players at the same place.

### 2. Store existence

Determination 9 names this step. Its details are proposed unless a determination states them. The
store keeps the existence knowledge that it has now. It checks the dirty versions, the provisional
versions and the owner asks first, and the region header last. `RegionDisk` asks the file system
for the region file on each Get and before each write, as before this RFD. A write into a file
that appeared later opens that file, and its other records stay. One limit remains. If the read of
a column finds no file and the file then appears with that column, the write of the generated
column replaces the record. The two calls cost about 2 µs for each missing column. A memory of the
missing files is not taken: it saves only this cost, and it is a second copy of a fact that the
file system owns.

The store thread reads the bytes of a present record, and of an external column file. A task of
the shared pool decompresses and parses these bytes, and it builds the stored column. The task owns
the bytes. It holds no file and no borrow. The store thread takes the result of the task. All work
on the state of the disk stays on that thread: the version of the column, the known damage and the
copy to quarantine.

A write never overtakes an open decode of the same column. The store starts no encode and writes
no batch for a column that has an open decode. When the decode ends, the store applies its effects
on the disk state first, and then it answers. When an unwritten version of the column exists at
that moment, the answer is that version. A flush that covers the unwritten version waits for its
write.

A column has at most one open decode. Each Get of that column gets one answer. The answers of
different columns can come in another order than their Gets, so the host finds the receiver by the
column. When a task ends without a result, the answer is `Unreadable`.

Tick crossings of a missing column, after the change:

| Crossing | Before the change | After the change |
|---|---|---|
| The Get and the want leave the cell | 1 | 1 |
| The host collects the store answer | 1 | 1 |
| The store answer goes back into the cell, and the want leaves it | 1 | 0 |
| The column reaches the cell | 1 | 1 |

One crossing from the host to the store and back stays. It adds latency only. The throughput does
not depend on it, because no window limits the number of columns on that path.

Options not chosen for this part:

- **Raise the constants.** A window of 65 536 gave 1676 columns each second. The next constant
  then limits the throughput, and the bytes in flight have no bound.
- **The store owns a `Link` to the generator.** The store thread waits on its inputs and on its
  own tasks only (`engine/core/mcrs_engine_link/src/tasks.rs`, `select`). It would not wake for an
  answer of the generator. The generic store would need the generator as a type parameter. That
  is a second mechanism between stages, and "Crossing a boundary" allows one.
- **The cell asks the generator alone, and the generator asks the store.** The same objections
  apply in the other direction.
- **An existence index outside the store.** It would be a second copy of one fact with a second
  writer. The generator does not know the dirty versions of the store, so it could generate a
  column that the store holds.

### 3. Scheduling: a graph dispatched by readiness

Determination 9 names this step. Its details are proposed unless a determination states them. The
generator keeps its ladder and its rule of readiness: a column can climb one level when its 3×3 has
reached the level before (`neighbourhood_reached` in `staging.rs`). The ladder is the graph. The change is in how the
dispatch thread uses it.

- **Readiness from events.** When a task ends, the dispatch thread checks only the 3×3 around its
  column. It puts each column that became ready into the ready queue. The ready queue is ordered
  by priority. The dispatch thread does not walk all wanted columns on each pass.
- **No count of columns in flight.** A parked column occupies nothing. `IN_FLIGHT_PER_THREAD`,
  `max_in_flight` and `max_dispatch_per_pass` are gone. The look-ahead below bounds the tasks on
  the pool.
- **One fill group, one task.** A task fills one 4×4 group, so the group keeps its shared climate
  samples and aquifer cells. A task never holds two groups.
- **The pack is a task.** The pool builds the stored sections from the merged snapshot. The
  dispatch thread does O(1) bookkeeping for each ended task.
- **Priority.** The key is the distance to the nearest view or ticket, then the progress of the
  owed work (pack, merge, run, fill, in this order, a higher rung first), then the position. The
  progress comes before the position so that the columns that started finish before a new fill
  starts. At equal distance, a fill of a low column otherwise goes before the run of a high
  column, and the staged bytes climb. The generator receives the positions of the tickets as
  `Centres`, and the views and the coverage of the columns that are loaded as `Views`. The centres
  are the hot tickets of the players and of the joins. With no hot ticket, for example a forceload
  on an empty server, each distance is 0, and the progress and the position give the order.

**The look-ahead.** The pool runs its tasks in the order of submission. If the dispatch
thread submits all ready tasks, a near task waits behind thousands of far tasks. The dispatch
thread thus keeps the submitted tasks that have not started at most equal to the thread count of
the pool. The look-ahead is not a tunable. It follows the size of the pool. At most twice the
thread count of tasks are on the pool: the running tasks and the look-ahead.

The look-ahead cannot starve a worker for two reasons. First, the dispatch thread wakes on each
ended task (`tasks.rs`, `select`) and refills at once. Second, its bookkeeping is O(1) for each
task, which is microseconds against milliseconds of a task. A worker that ends a task thus finds
the next one in the queue of the pool. The limit before the change (128 slots for 16
threads) is wider, but it counts parked columns and running tasks together. The look-ahead is
safe only when the dispatch thread is fast. The commit of the dispatch by readiness makes both
changes together.

**Backpressure.** The design asked for two byte budgets that stop the dispatch of new fills: one
for the staging store and one for the generated columns that the cells have not landed. The
second budget needed a new field of `DimOutput` and a new `GenerationInput`. The branch does not
build them. These bounds hold in their place:

- The cell holds new Gets when the bytes of its arrived columns exceed 256 MiB (section "1.
  Interest").
- The progress order of the ready queue finishes the columns that started before it starts a new
  fill.
- The release by pin count and the bound in columns bound the staging store (section "4. Staging
  lifetime").

The staging store counts its bytes, and the generator line reports them as `staged_bytes`. No
budget stops a fill when the bytes are high. Each worker keeps at most one scratch buffer for each
kind of task.

### 4. Staging lifetime

Determination 9 names this step. The release rule is not the rule that the first text proposed.
The first text released an entry when no future task could read it, and it moved the base into
the merge. The branch releases by pin count and does not move the base.

**Pins.** A column pins in three cases: the generator wants it, a view covers it (`ColumnCoverage`),
or its pack is in progress. Each pinning column adds one pin to each column within the fill reach
(`fill_reach`, which is `2 × rungs` columns on each side). The count of an entry is the number of
pinning columns that reach it. A staged column stays while its count is above zero. A pin that
returns takes the entry out of the release list.

**The bound.** An entry whose count is zero goes into a list in the order of its release
(least recently used first). When the list holds more than a bound in columns, the generator
drops the oldest entry. The bound is `NoiseWorldgenPlugin::releasable_columns`. The default is
4096 columns. The generator reports each drop as `evicted` on its supply line.

An entry near a view stays, also above the bound. Near means within the fill reach of a column
that a view can want next. A bound for all players would drop the border of one player while
other players walk, and each step of that player would then fill about 500 columns in place of
about 40. The generator puts such an entry back at the new end of the list. It puts back at most
64 entries in each step, so many views do not slow the dispatch thread.

**The delivered column.** When a column is delivered and its 3×3 is delivered, it drops its data
(`tombstone`). Its level stays `Delivered`, and its snapshots, its staged snapshots and its deltas
go. The columns that read that data have delivered.

**A column that is wanted again.** A column can become wanted after the release of a neighbour
entry. A player who walks on causes this. The generator then makes the column again from the
seed. The seed gives the same blocks. The generator counts each such fill of a dropped column as
`refills` on its supply line. When a column is filled again, each delivered neighbour that lost
its data goes back to the ready queue and is made again too (`reopen_around`).

A wanted column can lose its staged data: it was delivered, its data went, and a new want arrives.
The stage then forgets the column and queues its reach again. Thus this rule holds: each column in
the reach of a wanted column that owes a step for it has an entry in the ready queue, waits as
parked, or is in a task. The stage releases all its entries when it has no work and no column is
covered. It also releases them when it has no work and no view, and each covered column is
delivered. So a server without players gives this memory back, also when a forceload or the spawn
keeps columns loaded. A player who leaves and joins again after that
moment pays for the border columns once more.

`evict_outside_halo` and `outside_halo` are gone. An abandoned column, which a view or a ticket
left, loses its pin like any other and leaves through the pin count and the bound. The other
paths that drop data are the tombstone of a delivered column and the drop of a delivered column
that a fill of its neighbour reopens.

**Merge by move: not built.** The first text moved the base into the merge and removed the two
shared holders. The code still shares them. `carry_or_take_merge` clones the `Arc` of the base,
and the store keeps its own until the merged snapshot replaces it. `Arc::unwrap_or_clone` then
copies the snapshot when the store still holds the base. An empty rung still keeps one `Arc` in
two slots. The byte count counts such a snapshot once. The generator still does not call
`release_merged_below`. The reason to keep these is not measured.

The runs of a rung read nine snapshots, and the nine runs around one column run at the same time.
This is shared read access to immutable data from `'static` tasks. Determination 2 allows it. A
snapshot is one named type with shared ownership. Section "The decided questions" gives the
options that the maintainer did not take.

### 5. Light

Light has two parts.

**Part A.** The maintainer took this part in determination 6. The light stage runs its epochs on
the shared compute pool, not on a pool of CPUs / 4 threads. At the measured point light is not a
limit. With one pool, light can use the CPU that generation leaves, and the fixed partition
between the two pools goes. The overlap rule of epochs and the gate of the landed 3×3 stay. The
light stage keeps its epochs. The pool of the stage and its setting for the thread count are
gone. The kernel starts no nested parallel work: the join, the
read-back, the sky frontiers, the section seeds, the relaxation rounds and the dense spread table
run in sequence inside the epoch task.

**Part B does not come.** The maintainer took this part in determination 3, on the condition of an
investigation. The condition failed for three reasons.

1. The kernel has no entry that lights one column at the cost of one column. A job that lights a
   fresh 3×3 and keeps the centre costs about 4.1 ms for each column, against 1.0 ms today. A
   column that is lit without its neighbours differs from the correct light in 43 of 64 columns.
2. The deletion of the provisional path would be partial. Columns from the data layer arrive
   without light, and hot light stays. The provisional path stays for them. The branch deletes
   the provisional copy only for a generated column that lands in sections (section "6. The tick
   side").
3. `docs/spec` has no specification of light propagation. A new entry has no specification to
   follow.

**The light step: decided, not built.** One light epoch over 100 columns costs 0.375 ms for each
column, against 1.0 ms with one epoch for each column. The design batched the epochs over areas of
about 100 landed columns (migration step 7). A prototype of lit columns and of epochs over such
areas gave no gain in the throughput and longer ticks. The branch does not build step 7. The light
stage keeps its epochs of today on the one pool. The light and the batched epochs stay open for a
later change that has a measurement of its own.

### 6. The tick side

Determination 9 names this step, and determinations 5 and 7 state its budget and its owner. The
other details are proposed. The tick takes only work that is ready, and its cost does not grow with
the throughput.

- The cell takes the arrived columns at the start of its tick. It lands a prefix of them within a
  budget. The order is the squared distance to the nearest hot ticket of a player or of a join,
  then the position of the column, then the order of arrival. The rest wait for the next tick. The writes and their order do not
  depend on the threads; only the tick of a column does. This is choice 3 of
  `docs/minecraft-bevy-sharding-architecture.md`, section 18, which generation uses now.
- The landing is a schedule of its own, `ColumnLanding`. The driver of the cell runs it at the start
  of the tick, before the other schedules. Thus the results of generation and of the disk apply at
  the start of a tick. A paused or frozen dimension also lands its columns. When no column has
  arrived, the driver does not run the schedule and does not read the clock.
- An app that runs the main schedules of Bevy without the driver has `ColumnLanding` before
  `FixedFirst`. Nothing measures the landing there, so the budget keeps its first value.
- The budget is in units of cost: the sections of a column plus its block entities. A column that
  lands in no section has no units, because its data only moves to the view. It is the
  target time divided by the moving average of the nanoseconds for each unit, and it stays between
  64 and 2^20 units. The target is 7 ms. The average has the weight 1/4 for each tick that landed
  a unit, and it starts at 5 µs for each unit. The first column of a tick always lands, so that a
  column of a cost above the budget lands.
- The driver measures the landing from outside and gives the time to `LandingPace`. No system reads
  a clock. The value of each tick can be recorded for a replay.
- A budget from the length of the whole tick was measured and not taken. With 100 000 mobs the
  base tick is over the target, and the landing fell from 1315 to 692 columns each second. For a
  world from disk the budget was too large, and the p99 of the tick rose from 25.9 ms to 43.5 ms.
- A generated column that lands in its sections moves into the cell with no copy. The cell keeps
  no provisional copy of it, and the store gets no `Put` at the delivery. A view that wants the
  same column reads it through the dimension after the column is loaded.
- A generated column has one owner at a time (determination 7), for a column that lands in
  sections. The cell owns it while a section of it is loaded. The cell writes it once, when the
  column cools or when the server stops. When nothing holds the column any more, the store gets
  it at once. A crash before that write loses the column, and the generator makes the same column
  again from the seed.
- A column that only a view wants does not land in sections. This path keeps the copies of the
  first design. The store gets a `Put` at the delivery with a copy of the column, the settled
  column is written again with its light after the light, and the cold light gets a copy of the
  blocks. Determination 7 does not hold for this path.
- The pack task builds the stored column off the tick: the sections, the heightmaps, the block
  entities, the structure starts and the scheduled ticks. Landing inserts the values of the
  stored column into the sections.
- The arrived columns use `DimInput.generated_answers` and `DimInput.store_answers`, as before.
  The byte count of section 3 has no field. `DimOutput` has one new field, `coverage`: the
  columns that tickets and views cover. The generator takes the pins from it.

### 7. One compute pool

The maintainer took this part in determination 6. The generator, the light stage and the store
encoder put their tasks on one pool of the CPU count minus one threads. The `ChunkGen` pool and
the light pool are gone.

The one pool is the `AsyncComputeTaskPool` of Bevy. The store encoder already uses it
(`dim_cells.rs`), and the generator already spawned on a `bevy_tasks` pool. A pool of
`rayon` would need a new owner that an engine crate and two vanilla crates share, so it is not
taken. `TaskPoolPlugin` creates the pool. `ServerCorePlugin::background_threads` sets its size.
The default is the CPU count minus one. The generator and the light stages borrow the pool. They
do not build a pool.

The process has one set of threads for background work, and the tick keeps its own. The
`ComputeTaskPool` stays: it runs the parallel systems of the tick, which are short and must not
wait behind background work. The `IoTaskPool` keeps the size that Bevy gives it. A client that
embeds the server owns the pools. Its `TaskPoolOptions` set the size of the one pool, and the
meshing of the client shares that pool with the server. The native client gives the pool
the CPU count minus one, because the embedded server has no threads of its own. With half of the
CPUs, as before, a new world of 4489 columns loaded in 8.0 s. With the larger pool it loads in
7.1 s, the same as with two pools (medians of 5 runs on 16 CPUs).

A pool task does not start a nested parallel iterator. The unit of parallel work is a task. A
task that needs more parallel work splits it into more tasks for the dispatch thread.

The pools were split before for this reason. In #1206, light epochs ran on the global `rayon`
pool. Each generation thread woke that pool too, so more than 32 threads spun in `rayon` on 16
cores. The light pool then became a pool that its stage owns, in place of a pool behind a
process-wide `OnceLock`. The rule of the paragraph before removes that cause: no task wakes a
second pool from inside the pool. The light kernel no longer uses `rayon`.

Before the step of the one pool, the process had 16 `ChunkGen` threads, 4 light threads, the
`ColumnGen` thread, the `ChunkStore` thread and the cell threads on 16 CPUs. The pools competed
with no order between them. One pool removes that competition. Each dispatch thread keeps its own order, and the look-ahead
keeps the queue of the pool short.

The cell threads are outside the pool. The pool has one CPU less than the machine, so that the
tick threads keep one CPU. The pool has no priority: it starts the tasks in the order of
submission. A light task of hot space (after a block edit) thus waits behind the tasks that are
queued before it. Each generator keeps at most one look-ahead queued, and its look-ahead is the
thread count of the pool. Each light stage keeps at most `epochs_in_flight` epochs, which is also
the thread count of the pool. The bound of the wait is the sum over all dimensions: one
look-ahead of each generator and the epochs of both light stages of each dimension. A scenario
with players and block edits measures that delay before anyone proposes a second pool for hot
work.

All dimensions share the pool. Each generator orders only its own work. A dimension with many
ready tasks delays the tasks of another dimension by at most its look-ahead.

#### The compression on the pool

The pool also runs the compression of columns, shared frames and large outbound batches. RFD 60,
"Compression on the background pool", gives the rules. Generation, light and compression thus wait
for the same threads.

This measurement compares two places for the compression: the one pool, and the `IoTaskPool` as a
separate pool. The players fly over new terrain. Each value is from the middle one of three runs. The
wait is the time that a batch of columns waits for a thread. The pack is the time to compress one
batch of columns.

| Scenario | Value | One pool | `IoTaskPool` |
|---|---|---|---|
| 8 CPUs, 50 players, 40 blocks/s | wait p99 | 38.5 ms | 24.5 ms |
| | pack p50 | 1.6 ms | 5.3 ms |
| | tick p99 | 32.8 ms | 37.1 ms |
| 8 CPUs, 50 players, 20 blocks/s | wait p99 | 10.1 ms | 11.2 ms |
| | tick p99 | 14.3 ms | 15.2 ms |
| 2 CPUs, 20 players | wait p99 | 58.7 ms | 14.3 ms |
| | tick p99 | 11.2 ms | 13.5 ms |

The two places give the same count of chunks each second. Before the compression left the tick, the
tick p99 was 43.4 ms, 21.6 ms and 20.9 ms in the three scenarios.

The one pool has the shorter tick in all three scenarios. The separate pool has the shorter wait in
two of them. The maintainer selected the one pool on 2026-12-27, because its ticks are shorter and the
engine has one pool to size. The cost is a longer wait for a column while generation is busy.

## Build defaults

The maintainer decided these defaults in determination 4. The benchmark builds the default
release profile, so each measurement of the migration includes them.

- `.cargo/config.toml` gives `-C target-cpu=x86-64-v3` to the x86_64 targets of Linux and of
  Windows.
- `[profile.release]` of the workspace sets `lto = "fat"` and `codegen-units = 1`.
- `[profile.dist]` is the release profile plus `strip`.

The maintainer measured these effects:

| Change | CPU time for each column |
|---|---|
| `target-cpu=x86-64-v3` | −18 %, with identical terrain |
| `lto = "fat"` | −4 % |

The terrain does not change with the CPU target. `f32::mul_add` is correctly rounded on every
target, with or without a fused instruction. The JIT and the interpreter of the density functions
agree bit for bit. A binary for x86-64-v3 does not run on a CPU without AVX2. A user with such a
CPU builds with a different `target-cpu`.

The measurements of section "What is known" already target x86-64-v3. The prediction of this RFD
thus does not count the 18 % again. It does not count the gain of fat LTO either.

## Cost model and expected throughput

The CPU cost of a column decides the throughput when the workers are never idle. Both rows count
all work of the process for each column: generation, light, the pack and the landing.

| Assumption | Columns/s at 15 busy cores | At 16 |
|---|---|---|
| 7.95 ms for each column, as measured | 1887 | 2012 |
| 7.70 ms for each column: 12.9 busy cores / 1676 columns/s | 1948 | 2078 |

The prediction is **1800 to 1950 columns each second** with at least 15 busy cores. It holds if
the cost of all work for each column stays at or below 8.3 ms. The removal of the copies lowers
that cost, but this text does not claim a number for it. The combined target of 2500 columns each
second needs about 6 ms for each column at 15 busy cores. Track 2 aims at that cost.

What would falsify the prediction:

- The busy cores stay below 15 after the commit of one pool. Then a limit that this text does not
  name remains, and the trace of the measure commit must find it.
- The cost of all work for each column is above 8.3 ms at 15 busy cores. Then the throughput
  stays below 1800, and the next lever is the cost of a column, not the schedule. That lever is
  Track 2.
- The tick gap p99 rises. At 1900 columns each second, a cell receives 95 columns in each tick.
  The rise from 65 ms to 94 ms at 171 columns is about 0.17 ms for each column, for the spawn and
  the landing together. That is a division of two measurements, not a measurement of landing.
  If landing costs more than 0.1 ms for each column after the copies go, the landing budget
  limits the throughput.

## Benchmark

The maintainer decided the benchmark in determination 8. `cargo run -p genbench --release` runs it from the
repository, and a second run gives the same procedure. Each step of the migration reports its
values before and after the step, from a dedicated x86 machine with 16 CPUs.

The procedure of scenario A:

1. Create a fresh world.
2. Freeze the tick.
3. Forceload a square of radius R.
4. Wait until the last column has landed.
5. Verify that each column of the square is on disk with the status Full.

Scenario A uses R = 64 for the gate. The benchmark reports these metrics:

- the columns each second, from the first ticket to the last landed column;
- the CPU time in milliseconds for each column;
- the busy cores;
- the tick gap p99;
- the peak RSS.

The gate of this RFD is section "Determination", determination 1:

| Metric | Gate |
|---|---|
| Columns/s (A) | at least 1800; the prediction is 1800 to 1950 |
| Busy cores (A) | at least 15 of 16 |
| Tick gap p99 (A) | at most the value of the baseline |
| Bytes of the staging store, peak (A) | at most the staging budget |

`genbench` runs scenario A only. It reports the columns each second, the CPU time for each column,
the busy cores, the peak RSS and the tick time from the tick query, and it checks the status Full
of each column on disk. Its report does not hold the tick gap p99 of the gate under that name. The
scenarios and the metrics below are not built.

Proposed: these scenarios and metrics come in addition.

- Scenario B: one player joins a fresh world with a view distance of 32 and does not move.
- Scenario C: one player flies in a straight line at constant speed through a fresh world. It
  checks the release of staging entries and the refill of released neighbours.
- Scenario D: scenario A after a restart, with the world on disk. It checks the store decode
  in the tasks of the pool.
- A scenario with players and block edits. It measures the delay of hot light that
  determination 6 asks for. This text does not define it yet.

| Metric | Proposed gate |
|---|---|
| Time from the last landed column to the last lit column (A) | reported; at most 1 s |
| Peak light backlog in columns (A) | reported |
| Peak RSS (A) | at most the landed world plus the staging budget plus 10 % |
| Bytes of the staging store at the end (A) | 0 |
| Time until the 3×3 of the player has landed (B) | at most the value of the baseline |
| Bytes of the staging store, peak (C) | at most the staging budget |
| Columns/s (D) | reported, no gate |

The trace also records these values:

- the busy share of the `ColumnGen` thread;
- the length of the ready queue;
- the tasks in flight and the time of each task, by kind;
- the time of the spawns and the time of the landing in each tick.

### The supply lines

The server writes two kinds of line at the level `DEBUG` with the target `column_supply`.
`RUST_LOG=column_supply=debug` turns them on. Each line contains
`column_supply: <kind> key=value ...`, and the name of an open span can come before it. The keys
stay in this order. A benchmark reads the lines from the standard error of the server. A line that changes a key
changes this table in the same commit.

The thread `ColumnGen` of each dimension writes the line `generator`. It writes the line at the
first step that comes one second or more after the start of the interval. It also writes the
line at a step after which the generator is idle, so the last interval of a run is not lost. A
step without a spawned or finished task ends the interval and writes no line. An
interval starts at the first input or task result after the previous line, so it does not
contain an idle gap. A time is in microseconds.

| Key | Value |
|---|---|
| `dimension` | the key of the dimension |
| `interval_us` | the wall time from the start of the interval to the line |
| `busy_us` | the time that the thread `ColumnGen` spent in receive, finish and step |
| `receive_us` | the part of `busy_us` that accepted inputs |
| `finish_us` | the part of `busy_us` that accepted the results of the tasks |
| `dispatch_us`, `passes` | the part of `busy_us` in the dispatch passes, and the count of the passes |
| `workers` | the threads of the shared pool; the look-ahead is equal to this count |
| `<kind>_tasks`, `<kind>_work_us` | for each kind `plan`, `fill`, `run`, `merge` and `pack`: the pool tasks that started, and the time that the finished tasks ran |
| `fill_columns`, `fill_columns_max` | the columns of the fill tasks, and the most columns of one fill task |
| `refills`, `evicted` | the columns that the generator filled again after it dropped their data, and the entries that the bound of released columns dropped |
| `in_flight` | at the line: the pool tasks that did not end |
| `queued`, `queued_max` | at the line, and the most at the end of a pass: the pool tasks that wait for a thread, that is `in_flight` minus `workers` |
| `ready`, `ready_max` | at the line, and the most at the end of a pass: the entries of the ready queue |
| `plan_jobs` | at the line: the plan jobs that wait for the look-ahead |
| `parked` | at the line: the columns that wait for a plan |
| `staged`, `staged_bytes` | at the line: the entries of the staging store, and their bytes |

The busy share of the workers is the sum of `<kind>_work_us` divided by `workers × interval_us`.
The busy share of the thread `ColumnGen` is `busy_us / interval_us`. The rest of `busy_us` after
`receive_us`, `finish_us` and `dispatch_us` is the emission of the answers and the retention of
the plans. The ready queue holds the columns that an event touched. An entry can be stale, and
the dispatch thread checks it again when it takes it. `staged_bytes` counts each
snapshot once, its section palettes, its vectors and the deltas. It does not count the hash
tables of the palettes or the heightmaps.

The cell of each dimension writes the line `cell`. It writes the line after 20 passes of the
landing system, or when the column store becomes idle. It writes no line when nothing moved.
The line does not name the dimension.

| Key | Value |
|---|---|
| `passes` | the passes of the landing system |
| `reads` | at the line: the open column reads |
| `held_gets` | at the line: the Gets that wait because the arrived bytes and the estimate of the Gets in flight are over the budget |
| `waiting_max` | the most held Gets at the end of a pass |
| `arrived_bytes`, `arrived_bytes_max` | at the line: the bytes of the arrived columns that did not land, and the most such bytes |
| `budget_bytes` | the budget of the arrived bytes and the estimate of the Gets in flight |
| `store_answers` | the answers of the store |
| `asks` | the generation wants that the cell sent with a Get, and the pin raises |
| `generated` | the answers of the generator |
| `landed`, `landed_max` | the landed columns, and the most columns that landed in one pass |
| `budget_units` | the landing budget of the last pass, in units of cost |
| `landed_units` | the units of cost of the answers that the passes took for landing |
| `deferred` | at the line: the arrived answers that wait for a later pass |

The spans `world::column_dispatch`, `world::column_emit`, `world::column_landing` and
`world::section_spawns` give the time of each step to a trace. The spans `world::column_landing`
and `world::section_spawns` contain only the queue of the commands. Bevy applies the commands at
the next sync point. With the feature `trace`, Bevy records that application in a span
`system_commands` with the name of the system: `land_stored_columns` and `spawn_chunks`.

## Crate map

The branch adds no crate. `mcrs_minecraft_vanilla_light` keeps `rayon` as a dev-dependency of its
example only.

| Crate or file | Change |
|---|---|
| `tools/genbench` | the benchmark tool, a binary crate; `xtask/src` is at the limit of the check `wide-directory` |
| `.cargo/config.toml`, workspace `Cargo.toml` | the build defaults |
| `mcrs_minecraft_engine_columns` | `GET_WINDOW`, `waiting_gets` and `gets_in_flight` are gone; the want goes out with the Get; the held Gets and the byte budget of arrived columns; the schedule `ColumnLanding`, the landing order and the landing budget; a generated column that lands in sections moves and is written once |
| `mcrs_engine_cell` | `SubAppWorld::with_opening`: a function that the driver of a cell calls at the start of each tick that is not idle |
| `mcrs_minecraft_engine_cells` | the host keeps conditional wants until the store answer and routes them on `Missing`; `DimOutput.coverage`; the host writes a generated column that no cell asks for any more; the driver of a cell runs `ColumnLanding` at the start of the tick and gives its time to the landing budget |
| `mcrs_minecraft_engine_generation` | the host gives the coverage of each cell to the generator; the want has a kind, `IfMissing` or `PinRaise`, and a raise reaches only an asker that holds the column |
| `mcrs_minecraft_engine_column_streams` | follows the kind of the want (`WantKind`) when it answers `Failed` |
| `mcrs_minecraft_engine_column_lifecycle` | the span `world::section_spawns` |
| `mcrs_minecraft_engine_world` | `server_loop.rs` sizes the async compute pool from `background_threads` |
| `mcrs_minecraft_vanilla_worldgen` | `WorldGenPlugin` loses its thread setting |
| `mcrs_minecraft_worldgen_terrain` | `chunk_lattice.rs` keeps the corner checks of the lattice in range at the world edge |
| `mcrs_minecraft_worldgen_staging` | the byte accounting (`bytes_held`) and `tombstone` |
| `mcrs_minecraft_vanilla_worldgen_noise` | the ready queue; the end of the count limits; one task for each fill group; the pack as a task; the priority by ticket and by progress; the shared pool; the pin counts and the bound of released columns (`NoiseWorldgenPlugin::releasable_columns`); the supply lines |
| `mcrs_minecraft_vanilla_light` | the shared pool; the light pool and its thread settings are gone |
| `mcrs_minecraft_light_engine` | no nested parallel work in `epoch.rs`, `relax.rs` and `spread_table.rs`; no `rayon` dependency |
| `mcrs_minecraft_engine_server`, `mcrs_minecraft_server` | `ServerCorePlugin::background_threads` sizes the shared pool |

Public names: `NoiseWorldgenPlugin::releasable_columns` is the bound of released columns. `GenerationBudget`
does not exist, because the byte budgets of the generator are not built. `max_in_flight` and
`max_dispatch_per_pass` are gone. `DiskStore::read` of `mcrs_engine_store`
returns a finished read or a started decode, and `DiskStore::finish_read` takes the result of
the task.

## Migration

The maintainer decided the form in determination 9. One branch and one pull request carry this
RFD and the whole implementation. This is the maintainer's exception to the split of a large
pull request. Each step is one commit or a few commits. Each commit deletes the path that it
replaces. Each step reports the values of `cargo run -p genbench --release` before and after the
step where the step changes the throughput. The state of each step is the state of the branch.

1. **Measure. Built.** Spans and counters in the generator, the staging store and the cell, the
   build defaults and `genbench`. The commit did not decide which of H1, H2 and H3 holds. The
   commit of the dispatch by readiness found that the generator thread limited the supply (H2):
   at radius 64 on 16 CPUs its busy share reached 0.78 to 0.87, and the pack of the delivered
   columns took 51 to 63 % of each interval.
2. **The conditional want. Built.** The want goes out with the Get, and the host routes it on `Missing`.
   `GET_WINDOW`, `waiting_gets` and `gets_in_flight` are gone. The byte budget of arrived columns
   holds the Gets. `read_generated` stays as the step that turns a `Missing` answer into a wait
   for the generator.
3. **Staging lifetime. Built, with a different rule.** The byte accounting, the pin counts, the
   bound of released columns and the release of a delivered column with its 3×3. The merge by
   move and the end of the two shared holders are not built. `release_merged_below` stays unused
   by the generator.
4. **Dispatch by readiness. Built, without the byte budgets.** The ready queue and the end of the
   count limits. One task for each fill group, and the pack as a task. The priority by ticket and
   by progress. The byte budgets and the input of unlanded bytes are not built.
   `IN_FLIGHT_PER_THREAD`, `max_in_flight` and `max_dispatch_per_pass` are gone.
5. **One pool. Built.** The generator and the light stage use the shared pool. The `ChunkGen`
   pool and the light pool are gone.
6. **The landing budget and the end of the copies. Built, for the columns that land in
   sections.** The budget in units of cost, the landing order, the move into the sections and one
   owner for each generated column that lands in sections. A column that only a view wants keeps
   its copies.
7. **Light: batched epochs on the one pool. Not built.** The light stage keeps its epochs on the
   shared pool. A prototype gave no gain and longer ticks.

## Result

A Linux server ran the scenario A of section "Benchmark" with a fresh world and 16 384 columns
(radius 64). Each figure is the median of the runs. The column "main" is the build of `main`
before the branch. The column "branch" is the build of the branch.

| CPUs | Build | Columns/s | CPU ms for each column | Peak memory, MiB |
|---|---|---|---|---|
| 16 | main | 1087 | 12.97 | 7499 |
| 16 | branch | 1834 | 7.54 | 5380 |
| 4 | main | 398.8 | 9.50 | 6399 |
| 4 | branch | 494.1 | 6.36 | 3599 |

The branch changes the figures as this table shows.

| CPUs | Columns/s | CPU ms for each column | Peak memory |
|---|---|---|---|
| 16 | +69 % | −42 % | −28 % |
| 4 | +24 % | −33 % | −44 % |

This table has no busy cores and no tick gap p99. The gates on these two metrics in section
"Determination", determination 1, are not checked here. No byte budget bounds the staging store,
so the gate on the staging bytes has no budget to check.

The step 7 of the migration is not built. The light stage runs its epochs of before on the one
pool. A prototype of lit columns and batched epochs gave no gain and made the ticks longer.

## The decided questions

The first text asked the maintainer these questions. Section "Determination" gives each answer.
This section keeps the options that the maintainer did not take, with their reasons.

### Shared read access to immutable data from pool tasks

This question followed the procedure of RFD 2, section "Architecture before metrics".

1. *Root cause.* A task on the pool is `'static`. It cannot borrow from the dispatch thread. The
   nine runs around a column read its snapshot at the same time. Each task also reads the
   context of the dimension: the noise router, the feature program and the light registry.
2. *The rule applies.* #566 forbade `Arc` in new library code in layers 1 to 5. It allowed a
   copy when the version changes. The context of today uses `Arc`
   (`vanilla/world/mcrs_minecraft_vanilla_worldgen_noise/src/generation_input.rs:13`;
   `rules/worldgen/mcrs_minecraft_worldgen_generator/src/stages.rs:100`; `epoch.rs:121`), and so
   does the staging store.
3. *The correct design.* The data is immutable, has many concurrent readers and has one release
   point. The release rule of part 4 gives the release point. Shared ownership of immutable data
   expresses exactly that. A copy for each reader expresses it with more work. A borrow for one
   wave expresses it with a barrier.
4. *A minimal reproducer.* Two tasks on `AsyncComputeTaskPool` read one `Vec<u16>` of 192 KiB at
   the same time. The owner frees it after both end. No safe form does this with no `Arc`, no
   copy and no wait of the owner.

The options:

- (a) Amend #566: shared ownership is allowed for immutable values that `'static` tasks read.
  The maintainer took this option (determination 2).
- (b) Copy the 3×3 into each run, and copy the context into each task. Not taken. It costs nine
  snapshots for each run of each rung, plus the context for each task. That cost is not
  measured. It contradicts the goal "merge without deep copies" for the runs.
- (c) Scoped tasks that borrow for one wave. Rejected. The dispatch thread waits for the wave.
  That is a barrier, which is the starvation this RFD removes.
- (d) Lend by move with a colouring of nine colours. Rejected. `docs/scattering.md`, section 3.3,
  rejects the colouring for a streaming dispatcher.

### The form of the landing budget

- (a) A deadline in wall time inside the landing system. Not taken. It reads the clock in a tick
  system, and the tick of a column depends on the speed of the machine.
- (b) A budget in units of cost, set once for each tick from earlier ticks. The maintainer took
  this option (determination 5).
- (c) A fixed count of columns for each tick. Rejected: it is a window.

### The pool

- One pool of CPUs minus one for all compute tasks. The maintainer took this option
  (determination 6).
- A small second pool for hot work. Not taken now. The delay of hot light is not measured yet. A
  measurement in a scenario with players and block edits comes before this option can return.

### The owner of a generated column

- One owner at a time, and a crash before the save loses the column. The maintainer took this
  option (determination 7). The seed makes the same column again.
- A provisional copy in the store, and a second settled copy after light, as before the change.
  Not taken for a column that lands in sections. It costs two deep copies for each column. A
  column that only a view wants still has these copies.

## Open questions

1. **Wants without entities.** A ticket spawns 24 entities before it asks for a column, and
   `MAX_SPAWNS_PER_TICK` stays as a count per tick. Should the want come from the ticket, and the
   entities come with the column? The maintainer decides after the measure commit shows the cost
   of the spawns.

## What would reopen this

- Busy cores stay below 15 of 16 after the commit of one pool.
- The throughput of scenario A stays below 1800 columns each second at 15 busy cores. The cost
  of all work for each column is at or below 8.3 ms.
- The tick gap p99 rises above the value of the baseline.
- The byte budgets deadlock a forceload or a view.
- The delay of hot light in the scenario with players and block edits is too long on one pool.
- A build for x86-64-v3 gives terrain that differs from a build for the base x86-64 target.

## Objections

No second agent has read this text yet. RFD 1 asks for that pass before the text goes to the
maintainer for a determination. The maintainer made the determinations before the pass. The pass
runs before this RFD moves to the state published.

## References

- RFD 1, `docs/rfd/0001-requests-for-discussion.md`.
- RFD 2, `docs/rfd/0002-mission-principles-values.md`, section "Architecture before metrics".
- RFD 51, `docs/rfd/0051-crate-boundaries.md`.
- `docs/cells.md`, sections 4, 7 and 8.
- `docs/scattering.md`, section 3.
- `docs/minecraft-bevy-sharding-architecture.md`, section 18.
- Issue #566: ownership, locks, dispatch and allocation.
- Pull request #1206: the light pool that its stage owns.

## Status

2026-12-16: the first draft. No determination. The author read the code at commit `8de506f690`.

2026-12-16: the second text. The maintainer made the ten determinations of section
"Determination" and answered the question on the figure of 7.95 ms. The text removes the row of
9.0 ms from the cost model, because that figure already includes light. The answered questions
moved to section "The decided questions". The section "Migration" is now the commits of one pull
request. The author checked each reference to the code again at `db1fd6a684`. No cited code file
changed after `8de506f690`. `docs/cells.md` and `docs/minecraft-bevy-sharding-architecture.md`
changed, but their cited sections still hold. The measurements stay those of the baseline
`8de506f690`. The state is discussion: the implementation follows on the branch of
the pull request, and the review pass of RFD 1 has not run.

2026-12-24: the branch builds the design. The staging release uses pin counts and a bound in
columns, not the release rule of the first text. The merge by move, the byte budgets of the
generator and the batched light epochs are not built. Section "Result" gives the measurement.

2026-12-25: adds the section "Tickets by area".

2026-12-26: RFD 84 widens the use of determination 2. The properties of a profile are one
immutable value with shared ownership, and connections and dimension worlds hold it.

2026-12-27: adds the section "The compression on the pool".

2026-12-29: `ZipPack` of `mcrs_minecraft_datapack` uses determination 2. It holds an open archive
and its index, and the tasks of the asset server read it. The archive closes when the last pack
that holds it goes.
