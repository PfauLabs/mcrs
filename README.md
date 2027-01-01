<p align="center">
  <a href="https://mc.rs"><img src="assets/mcrs-banner.webp" width="900" alt="mc.rs — Minecraft in Rust. Server, client and crates."></a>
</p>

<p align="center">
  <a href="rust-toolchain.toml"><img src="https://img.shields.io/badge/Rust-nightly-ea580c?style=flat-square" alt="Rust nightly"></a>
  <a href="https://bevyengine.org"><img src="https://img.shields.io/badge/Bevy-ECS-41454d?style=flat-square" alt="Bevy ECS"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-287d76?style=flat-square" alt="MIT or Apache 2.0"></a>
  <a href="https://discord.gg/ged3nMRzwG"><img src="https://img.shields.io/badge/Discord-join-5865f2?style=flat-square" alt="Join Discord"></a>
</p>

<p align="center">
  <a href="#build-with-mcrs">Crates</a> ·
  <a href="#inside-a-tick">The tick</a> ·
  <a href="#vanilla-as-plugins">Plugins</a> ·
  <a href="#what-we-check">Tests</a> ·
  <a href="#scale-and-benchmarks">Benchmarks</a> ·
  <a href="#get-started">Get started</a> ·
  <a href="https://mc.rs/docs/en/start/what-is-mcrs/">Docs</a>
</p>

# Minecraft, built as crates.

**mc.rs is a set of Rust libraries for building Minecraft Java Edition software.**
We use them to build a [server](src/main.rs) and a [client](crates/app/mcrs_minecraft_client/).
You can use the same world generator to draw a map, the same network stack to query a
server, or the same game rules to build a minigame.

<p align="center"><strong>Built with mc.rs · In production</strong></p>
<p align="center">
  <a href="https://funtime.su/"><img src="assets/funtime.svg" width="320" alt="FunTime — Minecraft lobby servers"></a>
  <a href="https://pfaumc.io/"><img src="assets/pfaumc.svg" width="320" alt="PfauMC — browser editor and schematic viewer"></a>
</p>

Our [goal](docs/rfd/0002-mission-principles-values.md) is for the next person building
a Minecraft tool to spend their time on what makes it different. They should be able
to read a chunk, inspect its blocks and render it without translating between three
different definitions of a block.

**Early development.** Gameplay is incomplete and the library APIs are changing.
[Run the server](#get-started) · [Browse working examples](examples/) · [Check compatibility](#compatibility)

## Build with mc.rs

Take world generation. The server asks for terrain as players explore.
A data pack author wants to see how a change affects the coastline before opening the game.
Both can call the [same generator](crates/rules/worldgen/mcrs_minecraft_worldgen_generator/).

The [preview tool](examples/worldgen_preview/) writes a heightmap, a biome map,
a surface map and a vertical slice. It runs without Bevy, a server or a client.
Run it from the [repository root](#get-started).

```sh
cargo run --release -p mcrs_minecraft_worldgen_preview -- \
  --assets assets --seed 2 --from -4,-4 --to 3,3 --out preview --slice x=0
```

| Build | Start with | What you can leave out |
| --- | --- | --- |
| A server monitor | [Status ping](examples/status_ping/) uses the protocol and network crates. | Bevy and game simulation |
| A save inspector | [Inventory viewer](examples/inventory_save_viewer/) reads a player's saved inventory. | A running server and Bevy |
| A data pack checker | [Loot validation](examples/loot_validate/) checks loot tables. | The game engine |
| An inventory minigame | [Inventory plugins](examples/inventory_minigame/) run game logic locally. | Inventory packet decoding and client sync |

The [data crates](crates/data/) define the values. The [rules](crates/rules/) operate
on them. Both the [engine](crates/engine/) and the [renderer](crates/render/) can use those
layers independently. We draw a [crate boundary](docs/rfd/0051-crate-boundaries.md)
where it lets a developer use one capability without taking on the cost of another.

[Crate guide](https://mc.rs/docs/en/crates/overview/) · [Workspace layers](AGENTS.md#layers) · [Explore the modules](https://mc.rs/#modules)

## Inside a tick

**What can still run in parallel when every player is in the same chunk?**

Consider two mobs pushing each other. If the first moves before the second looks
for neighbours, they see different positions. mc.rs computes pushes while positions
are still fixed. Then workers can move different entities at the same time, even
when those entities stand next to each other.

[![The host runs dimensions concurrently. In the Overworld, the push pass precedes parallel batches of motion updates and collection of the results.](assets/parallel-tick.svg)](https://mc.rs/#tick)

The highlights show execution order. Batch sizes and timings vary by workload.

In [Bevy ECS](https://bevyengine.org/), an entity is an ID, components hold its state,
and a system processes the entities that match its query. That gives the engine three
places to divide the work.

| Level | What can overlap | What keeps it correct |
| --- | --- | --- |
| **Within a system** | [Motion](crates/engine/entity/mcrs_minecraft_engine_entity_motion/src/motion_step.rs), [mob AI](crates/engine/entity/mcrs_minecraft_engine_mob_ai/src/think_mobs.rs) and [navigation](crates/engine/entity/mcrs_minecraft_engine_mob_navigation/src/navigate_mobs.rs) each split queries into batches. | In the motion pass, workers read shared blocks and write each entity's own motion state. |
| **Between systems** | Ready systems with compatible access can run together in `multi` mode. | Bevy checks reads and writes. Explicit dependencies define which results a later system needs. |
| **Between dimensions** | Each active dimension ticks its own Bevy world. | The [host](crates/engine/host/mcrs_minecraft_engine_cells/src/dim_cells.rs) routes inputs and collects outputs. |

For example, two systems can both read a position. A system that writes that position
must run separately. When the order matters, the plugin declares it. The
[server motion plugin](crates/engine/entity/mcrs_minecraft_engine_entity_motion/src/motion_pass_plugin.rs)
chains the two systems in this order.

```rust
(push_entities::<S>, step_server_entities::<S>)
    .chain()
    .in_set(MotionSteps)
```

The default executor, `single`, runs systems in each dimension in sequence.
Parallel batches and independent dimensions still work. Set
`MCRS_DIMENSION_EXECUTOR=multi` to let independent systems overlap too.
The extra scheduling work can outweigh the benefit on some workloads.

<details>
<summary>Follow a player from the Overworld to the Nether</summary>

At the end of tick N, the Overworld extracts the player's state, removes its local
entity and sends a departure to the host. The host routes it to the Nether.
On tick N + 1, the Nether creates the arriving player. Neither world needs to
mutate the other's entities. [Cross-world commands](docs/command-dimensions.md)
also send effects through the host.

</details>

<details>
<summary>Draw the actual system graph for one dimension</summary>

With Graphviz <code>dot</code> on your path, run the schedule tool.

```sh
cargo run -p mcrs_minecraft_schedule_graph -- --schedule FixedUpdate
```

Open `target/schedule-graph/index.html`. The [graph](tools/schedule-graph/) shows
the embedded server's ordering constraints and sync points. Runtime overlap depends
on the workload, executor and available workers.

</details>

[Step through a tick](https://mc.rs/#tick) · [Parallelism and determinism](https://mc.rs/docs/en/concepts/parallel-tick/)

## Vanilla as plugins

The engine owns the simulation schedule. [Vanilla plugins](crates/vanilla/) supply
game behaviour. You choose how much to change.

**For the whole server**, the [lobby benchmark](tools/lobby-server/src/server.rs)
builds the standard server group and switches off the parts its scenario leaves out.

```rust
let mut group = plugins.build();
if !setup.join_messages {
    group = group.disable::<JoinAnnouncerPlugin>();
}
if !setup.mob_ai {
    group = VanillaMobsPlugins::disable_in(group);
}
```

**For one mob**, the [Pets plugin](examples/pets/src/pets_plugin.rs) changes
one goal. The pig named `Stays` stops wandering but can still turn to look at a player.

```rust
commands.spawn((pig("Pet", 0.0), Pet::default()));
commands.spawn(pig("Stays", -3.0)).remove_goal(STROLL);
commands.spawn(pig("Ordinary", 3.0));
```

**On the client**, the [block outline example](examples/block_outline/) highlights
an entire ore vein when you aim at one block. It keeps the existing terrain renderer.

[For Paper developers](https://mc.rs/docs/en/plugins/not-paper/) · [Who steers a mob](docs/rfd/0086-who-steers-a-mob.md) · [More examples](examples/)

## What we check

We specify what a player sees, what a client receives and what a save contains.
The [clean-room process](docs/clean-room.md) leaves the implementation free to use
different algorithms. [Behaviour specifications](docs/spec/) give the tests their expected results.

| Question | Evidence |
| --- | --- |
| Does a seed produce the expected biomes? | [Biome parity tests](crates/rules/worldgen/mcrs_minecraft_worldgen_generator/tests/it/biome/biome_parity.rs) compare generated data with recorded fixtures. |
| Does thread count change the physics result? | The [state hash example](crates/engine/entity/mcrs_minecraft_engine_physics/examples/state_hash.rs) runs a fixed scene with 50,000 walkers and 50,000 items. |
| Where can behaviour differ? | The [compatibility policy](docs/rfd/0002-mission-principles-values.md#values) distinguishes exact behaviour, equivalent outcomes and documented deviations. |

<details>
<summary>Compare the physics scene on one and eight threads</summary>

```sh
cargo run --release -p mcrs_minecraft_engine_physics --example state_hash -- 1 100
cargo run --release -p mcrs_minecraft_engine_physics --example state_hash -- 8 100
```

Compare the final hashes. A match covers this scene after 100 ticks. Other systems
and workloads need their own checks.

</details>

## Scale and benchmarks

Our [design target](docs/rfd/0002-mission-principles-values.md#mission) is **10,000 players
in one dimension** using unmodified Java Edition clients and **100,000 or more simulated
entities at 20 TPS**. These are engineering goals. The workloads below measure specific
parts of the server.

One way to reduce tick cost is to make work follow changes. When a player moves an
item, [inventory sync](docs/rfd/0064-inventory-sync-by-change.md) tracks changed slots
instead of comparing every slot of every open menu. A resting entity can skip its
full physics step until something wakes it.

| Workload | What to measure |
| --- | --- |
| [Lobby restart](benchmarks/lobby-bench/) | Join latency, failed connections, tick times, queue depth and memory during a burst of 2,090 attempted joins in six seconds. |
| [World generation](benchmarks/genbench.md) | Completed columns per second, CPU time per column, peak RSS and tick times on a fixed seed. |

```sh
cargo build --profile profiling -p mcrs_minecraft_lobby_bench
./target/profiling/lobby-bench run --preset restart
```

The default lobby setup uses loopback and skips authentication, encryption and proxies.
Check the run's validity and failed joins before comparing results.

## Get started

Install [rustup](https://rustup.rs/). The repository selects its [nightly toolchain](rust-toolchain.toml).

```sh
git clone https://github.com/PfauLabs/mcrs.git
cd mcrs
cargo run --release -p mcrs
```

Join with a Java Edition client matching the [pinned game version](assets/minecraft/version.json).
Run these commands from the repository root in a second terminal as needed.

| Task | Command |
| --- | --- |
| Query the local server | `cargo run -p mcrs_minecraft_status_ping -- localhost 25565` |
| Start the native client | `cargo run --release -p mcrs_minecraft_client` |

### Compatibility

- **Clients.** The [network edge](crates/data/protocol/mcrs_minecraft_protocol_translation/) translates older protocols within the range enabled in the [build](Cargo.toml).
- **Saves.** The world's `DataVersion` must match the pinned game data. There is no save upgrader. To open an existing world, use `cargo run --release -p mcrs -- "/path/to/world-copy"` with a copy of the folder.
- **Assets.** The client reads models and textures from the official game jar.
- **CPU.** The [Linux GNU and Windows MSVC builds](.cargo/config.toml) target `x86-64-v3` on x86-64. Older CPUs can use `RUSTFLAGS="-C target-cpu=x86-64"`.

## Contributing

Start with the [contributor guide](https://mc.rs/docs/en/contributing/).
The [specifications](docs/spec/) describe behaviour. The [design decisions](docs/rfd/)
explain why the code is organised this way.

```sh
cargo nextest run -p mcrs_minecraft_status_ping
cargo clippy -p mcrs_minecraft_status_ping --all-targets -- -D warnings
```

[Updating game data](tools/mcrs_minecraft_update/README.md) · [Issues](https://github.com/PfauLabs/mcrs/issues) · [Discord](https://discord.gg/ged3nMRzwG)

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

mcrs is not affiliated with Mojang or Microsoft. Minecraft is a trademark of
Mojang Synergies AB.
