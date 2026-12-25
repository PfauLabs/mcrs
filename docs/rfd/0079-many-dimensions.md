# RFD 79: A server with a thousand dimensions

- Authors: andreypfau
- State: discussion
- Labels: engine, performance, memory

A server lets each player create a world. It must hold hundreds of dimensions, and up to a
thousand. A dimension opens and closes while the server runs. This RFD states what one dimension
costs, what must become shared, and the order of the work. Read it before you add a table, a
thread or a system to a dimension.

The maintainer set the goal and took the five steps of section "Determination" on 2026-12-25.
A choice with the mark "Proposed" is the proposal of the agent that wrote this text.

## Terms

- **Dimension**: one world with its own `SubApp`. One cell ticks it, as `docs/cells.md` defines.
- **Host**: the main app. It opens and closes the dimensions.
- **Baked table**: an immutable value that the server computes from the registries.
- **Stage**: the far end of a `Link` of `mcrs_engine_link`.
- **Empty dimension**: a dimension with no player and no loaded column.
- **Main thread**: the thread that runs the host.

## Problem

A test build opened empty dimensions on a server that ran. It opened ten dimensions for each tick. The
machine was Linux x86-64 with 8 CPUs for the server.

| Open dimensions | Heap and stacks | Threads | Time to open all | CPU time to open all |
|---|---|---|---|---|
| 3 | 86 MiB | 54 | | |
| 103 | 1071 MiB | 454 | 3.2 s | 12 s |
| 303 | 3032 MiB | 1254 | 9.7 s | 38 s |
| 1003 | 9846 MiB | 4054 | 33.1 s | 133 s |

One dimension costs about 10 MiB, four threads, 33 ms of the main thread and 130 ms of CPU time.
A tick has 50 ms, so the server loses most of one tick when one player opens a world. With 1003
empty dimensions the server uses 0.9 CPU cores while it does nothing.

The four threads are the cell, the column store and the two light stages.

A heap profile with 103 dimensions gives the parts of the 10 MiB:

| Part | MiB for each dimension | Can be shared |
|---|---|---|
| Command systems and the command tree | 3.0 | the tree, and the definition of each command |
| Baked loot tables | 1.7 | yes |
| Baked block tables | 0.8 | yes |
| Schedules, systems and storages of Bevy | about 4 | no |

A dimension that closes gives its memory back. After 1000 dimensions closed, the server kept
268 MiB in place of 86 MiB. The cause is not known.

## Determination

1. **One baked table for all dimensions.** The host bakes the loot tables and the block tables
   once. Each dimension reads the same immutable value.
2. **A command system starts with its first use.** The command tree and the list of the commands
   are shared. A dimension makes the system of a command when a source runs the command there for
   the first time.
3. **The stages share a pool of threads.** The number of threads depends on the CPUs and not on
   the number of dimensions.
4. **A dimension is built off the main thread.** The host only adds the finished dimension.
5. **An empty dimension can close and open again.** A plugin decides when. The engine saves the
   dimension, closes it, and opens it for the next player.

## Step 1: baked tables

A baked table is immutable, has many readers and has one owner. The host already shares the
registries this way: `Versioned<RegistrySnapshot>` holds an `Arc` and a version. RFD 71 allows
shared ownership of an immutable value that a `'static` task reads. A cell runs on its own
thread, so its reads have the same need. The baked tables use the same `Versioned` type.

The rule for new code: a plugin of a dimension does not bake a table from the registries. The
host bakes it, and the dimension receives it when it opens.

## Step 2: commands

A Bevy system remembers where the components of one world are. Bevy refuses to run it in another
world. Two dimensions also tick at the same time, and one system cannot run twice at once. So
the state of a command system stays in the dimension. The rest is the same for all dimensions:
the command tree, the packets that carry it, the function of each command and the description of
its input.

The host keeps one list that tells how to make the system of each command. A dimension makes a
system on the first run and keeps it. A dimension where no source runs a command holds none.

Options:

- (a) Make the system on the first run and keep it. The maintainer took this option.
- (b) Make the system for each run and drop it. It holds no memory. A command block and a
  suggestion pay the cost of the setup each time.
- (c) Make all systems when the dimension opens, as today. It costs 3 MiB for each dimension.

## Step 3: threads

A stage is a state machine without a thread. A link gives it a place: `Inline` or `Thread`.
*Proposed:* a third place, `Pool`. A pool has a fixed number of threads. An input puts the stage
into the queue of the pool, and a free thread runs its steps until it has no work. One stage runs
on one thread at a time, so a stage needs no change.

The cell, the column store and the light stages of a dimension use the pool. The generator keeps
its thread, because its workers already run on the compute pool.

*Proposed:* the host sends no tick to an empty dimension that has no work. Today the dimension
receives the tick and finds that it is idle. That is most of the 0.9 cores.

Open question: a stage can wait for the disk. The column store then holds a thread of the pool.
The store stages can need a pool of their own.

## Step 4: the build

The build of a dimension reads the host and writes a new `SubApp`. *Proposed:* the host copies
what the build reads, and a task of the compute pool builds the `SubApp`. A system of the host
polls the task, as `mcrs_minecraft_client_column_cache` does, and adds the finished dimension.
Nothing waits in a tick. A player who enters stays in the old dimension until the new one is
ready.

Steps 1 and 2 come first, because they remove most of the work of the build.

## Step 5: closed dimensions

The engine already opens a dimension through `DimSpawnQueue` and closes it through
`DimDespawnQueue`. *Proposed:* a public message to open a dimension and a public message to close
it, each with an answer, and an event when a dimension has no player. A plugin holds the rule, for
example "close after five minutes". The engine closes no dimension by itself.

The close saves the columns and the entities first, as the stop of the server does. Then the
memory depends on the dimensions in use and not on the dimensions that exist.

## Expected result

| | Today | After steps 1 to 4 |
|---|---|---|
| Memory for each open dimension | 10 MiB | 4 to 5 MiB |
| Threads for each open dimension | 4 | 0 |
| Main thread for each open | 33 ms | below 1 ms |

These numbers are estimates. Each step repeats the measurement of section "Problem" and writes
its result here.

## Results

Each step repeats the test of section "Problem" with 1000 dimensions more.

| | Before | After step 1 | After step 2 |
|---|---|---|---|
| Heap and stacks | 9846 MiB | 7152 MiB | 4673 MiB |
| CPU time to open all | 133 s | 27 s | 17 s |
| Time to open all | 33.1 s | 16.7 s | 7.1 s |
| Heap and stacks after all closed | 268 MiB | 215 MiB | 163 MiB |

## Not in this RFD

- **Several player worlds in one dimension.** The 4 MiB of Bevy would then serve many worlds. The
  rule "a dimension is one world" and the identity of a dimension for the client change with it.
  Open this option again if 4 MiB for each dimension in use is too much.
- **The memory of the loaded columns.** It depends on the players and not on the dimensions.

## What would reopen this

- The memory for each open dimension stays above 6 MiB after step 2.
- The tick time of a dimension with players grows when its stages share the pool.
