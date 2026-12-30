# Stages and the Simplest Server

> **Status.** This is a working note. `physics-architecture.md` is the authority for the
> simulation of entities.

This document describes the stages of a world and the smallest server that the layering allows.
It extends `minecraft-bevy-sharding-architecture.md`: shards and kernels stay as that document
defines them. A dimension is one world, and one cell ticks it.

---

# 1. Stages

A chunk climbs a ladder of levels. In Minecraft: requested, generated, lit, active. An active
chunk is hot or can become hot, and the client can draw it.

A stage takes the data of a chunk, and of the neighbours it needs, and gives the data of the
next level. It runs off the tick, with the placement of its link.

The same stage code serves cold and hot space:

- In cold space, the data layer runs the stages. After generation, the light stage lights the
  new chunk from its blocks and the blocks of its neighbours. The blocks of a cold chunk do not
  change after that. The light stage of cold space hands back only the light of the chunks that
  wait for it. In Minecraft, the data layer of a dimension has the generation stage of the world and a light
  stage of its own. They run the same code as the stages of the dimension, and own no section
  of the dimension.
- In hot space, the dimension runs the light stage after each change of blocks. It sends the
  changes and the neighbours they need. The result applies at the start of a later tick.

A stage is a kernel in the sense of the sharding document: plain Rust, with no Bevy and no
thread of its own. A stage that keeps state between steps, such as the light of the chunks it has
seen, keeps it inside its kernel.

The link gives a stage its host. A host has three forms:

- Inline: the near end steps the stage on its own thread.
- Thread: the stage has a thread of its own.
- Pool: the stage is one task of a `StagePool`, which has a fixed number of threads.

A stage of a pool runs on one thread at a time, but the thread can change when the stage waits. Half
of the threads are homes. A stage has one home for its life and runs there when the home is free, so
the caches of the CPU stay warm. When the home is busy, a shared thread runs the stage. One message
wakes one thread. A stage that gets a message while it runs goes on with the same thread. It gives
its thread away only when another stage waits.

By default, a dimension that opens starts no thread for its stages. The server has up to three
pools, and all dimensions share them:

- The cell pool and the light pool run the cells and the light stages. Each has one thread for each
  CPU. `ServerCorePlugin::stage_threads` sets the number. A step of light must not delay a tick.
  The lighting plugin starts the light pool in its `finish` with `StageHosts::open_lights`. A
  server without that plugin has no light threads.
- The store pool runs the column stores. It has two to four threads.
  `ServerCorePlugin::store_threads` sets the number. A step of a store reads and writes region
  files, and a slow disk must not delay a tick.

The main app owns the pools and lends them to the links. The threads of a pool end when the pool
and the last of its stages are gone. A step must not wait for the answer of a stage of the same
pool: with one thread, that stage never runs.

The stages that the server has once, such as the Muxer, keep a thread of their own. The generator
of a dimension also keeps one.

---

# 2. The simplest server

A user can drop cells, the Muxer, the Coordinator and the data layer, and write a server on one
thread. This is a requirement on the layering, not an extra mode:

- The game logic depends on kernels and on the world view trait (sharding document, section 13).
  It never depends on cells, links, the Muxer or the data layer.
- A stage is a plain kernel. A simple server calls it directly, inside its tick.
- The protocol, the network and the game data (layers 1 to 4) work without the engine crates.

The simple server is then one world, one loop and the connections:

```text
loop:
    read the packets of the connections
    tick the world: the domains, then the stages inline
    send each client the chunks and the changes in its view
```

Between the two ends there is a middle: the full engine with one cell for each world and every
link `Inline`. It runs on one thread and it is deterministic. It is also the mode of the tests.

