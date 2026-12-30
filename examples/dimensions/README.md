# Dimensions

A server with one plugin that opens dimensions while the server runs and generates their terrain. It
runs in offline mode on a flat world, so a vanilla client of the same version can join.

Each command tells its answer when the engine has done the work, not when it takes the order.

The island of `/island` closes when its last player leaves, and a closed island costs nothing.
With a world folder, `create_island` makes an island that stays open and opens again at the next start.

A dimension with players inside does not close. Run `evict` first: it moves the players to the
world spawn, and nobody can enter until the dimension closes.

Every player is an operator, so that you can run `/dimensions`. Do not let this example face
the internet.

The last argument is the folder of the world. With no folder the world lives in memory: `save`,
`start_on` and `delete` then answer with an error, and nothing opens at the next start.

```sh
cargo run -p mcrs_minecraft_dimensions -- 25565 my_world
```

| Command | What it does |
|---|---|
| `/island` | Opens your island, or makes it, and takes you there. |
| `/dimensions create_island <dimension>` | Makes an island that opens at each start. |
| `/dimensions create_arena <dimension>` | Makes an island that lives in memory only. |
| `/dimensions create_void <dimension>` | Makes an empty dimension for your own builds. |
| `/dimensions create_resource <dimension>` | Makes a vanilla overworld with a seed of its own. |
| `/dimensions create_seeded <dimension>` | Makes a dimension with the vanilla overworld generator and another seed. |
| `/dimensions open <dimension>` | Opens a saved dimension. |
| `/dimensions save <dimension>` | Saves an open dimension. |
| `/dimensions evict <dimension>` | Moves the players out and closes the door. |
| `/dimensions close <dimension>` | Saves and closes a dimension. |
| `/dimensions delete <dimension>` | Closes a dimension and removes its files. |
| `/dimensions autosave_on <dimension>`, `autosave_off` | Changes the periodic save. |
| `/dimensions start_on <dimension>`, `start_off` | Changes what opens at the next start. |

`src/sky_island.rs` shows a generator: its settings, its plan and its columns. It needs no Bevy.

`src/void_world.rs` shows the shortest generator: it leaves each column empty.

`src/dimensions_plugin.rs` shows the calls of `Dimensions` and an observer that gets the answer.
