# Dimensions

A server with one plugin that opens dimensions while the server runs and generates their terrain. It
runs in offline mode on a flat world, so a vanilla client of the same version can join.

The engine does not carry out the orders yet. Each command answers with an error that says so.

Every player is an operator, so that you can run `/dimensions`. Do not let this example face
the internet.

```sh
cargo run -p mcrs_minecraft_dimensions -- 25565
```

| Command | What it does |
|---|---|
| `/island` | Opens your island, or makes it, and takes you there. |
| `/dimensions create_island <dimension>` | Makes an island that opens at each start. |
| `/dimensions create_arena <dimension>` | Makes an island that lives in memory only. |
| `/dimensions create_resource <dimension>` | Makes a vanilla overworld with a seed of its own. |
| `/dimensions open <dimension>` | Opens a saved dimension. |
| `/dimensions save <dimension>` | Saves an open dimension. |
| `/dimensions evict <dimension>` | Moves the players out and closes the door. |
| `/dimensions close <dimension>` | Saves and closes a dimension. |
| `/dimensions delete <dimension>` | Closes a dimension and removes its files. |
| `/dimensions autosave_on <dimension>`, `autosave_off` | Changes the periodic save. |
| `/dimensions start_on <dimension>`, `start_off` | Changes what opens at the next start. |

`src/sky_island.rs` shows a generator: its settings, its plan and its columns. It needs no Bevy.

`src/dimensions_plugin.rs` shows the calls of `Dimensions` and an observer that gets the answer.
