# Library examples

Each example is a package under `examples/<name>/` with its own `Cargo.toml`.
Add its path to the root `workspace.members` when you add the package. Use
`publish = false` and inherit the workspace edition and lints.

Add the package name to `examples/dependencies.json`. Its value is a list of
forbidden normal dependencies, including transitive dependencies. Names match
exactly, or by prefix with a final `*`. A pattern that starts with `!` removes the
matches from the forbidden set. For example, a network client can forbid
`bevy` and `bevy_*`. An empty list explicitly permits every dependency.

Every example must have an entry, and every entry must name an example workspace
member. [Status ping](status_ping/) queries a server without Bevy.
[Inventory save viewer](inventory_save_viewer/) reads a player file without Bevy.
[Player attributes](player_attributes/) prints and edits the attributes of a player file
without Bevy or the engine.
[Inventory minigame](inventory_minigame/) runs inventory plugins without the packet
edge of the inventory (`mcrs_minecraft_inventory_server` and its sync and decode crates) and without the click and
client view crates. The engine still links the network crates today.
[Loot validate](loot_validate/) checks the loot tables of a data pack without the engine.
[Guard](guard/) is a server with one plugin that owns a mob with an AI of its own.
[Hologram](hologram/) is a server with one plugin that owns still entities: displays, an item
frame, an armor stand, a static pig and an interaction. A second armor stand is only a packet that
each player gets as it enters.
[Pets](pets/) is a server with one plugin that gives goals to single mobs: a pig that follows a
player, a pig that does not stroll and an ordinary pig.
[Homes](homes/) is a server with one plugin that adds commands: argument types of its own, homes
that load on a background task and suggestions that depend on an earlier argument.
[Tab menu](tab_menu/) is a server with one plugin that owns the tab list: columns, a rank, a list
of an arena, a vanished player and a row for one viewer.
[Proxy frames](proxy_frames/) is a server that lays out its compressed frames for a proxy with its
own format.
[Worldgen preview](worldgen_preview/) draws the terrain of a data pack as PNG maps without
Bevy, the engine or a server.
[Block outline](block_outline/) is a client that joins a server and restyles the outline of the
aimed block. It also outlines the ore vein of that block. Run it with
`cargo run -p mcrs_minecraft_block_outline_demo -- [host:port]`; the default address is
`127.0.0.1:25565`. To replace the vanilla rule, leave out `VanillaOutlineRulePlugin`
and write `TargetOutline` from your own system in `TargetOutlineSystems`.

Run `cargo run -p xtask -- lint` to check the policies. CI runs the same trigger.
The check reads workspace membership through Cargo
metadata and resolves each example's normal dependency tree with its own default
features, across all targets. Build and development dependencies are excluded.
A failure reports the example and the dependency path to the forbidden crate.

Put behavior tests in `tests/it/main.rs` and its modules. Share expensive fixtures,
such as an embedded server, through `LazyLock`. Server dependencies belong in
`dev-dependencies` so the executable keeps its declared library boundary.
