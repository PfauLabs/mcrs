# Homes

A server with one plugin that adds commands. It runs in offline mode on a flat world, so a
vanilla client of the same version can join.

Every player is an operator, so that you can run `/arena create`. Do not let this example face
the internet.

```sh
cargo run -p mcrs_minecraft_homes -- 25565
```

| Command | What it does |
|---|---|
| `/sethome <name>` | Saves your position as a home. |
| `/home <player> <name>`, `/h` | Takes you to a home of a player who is online. |
| `/warp <name>` | Takes you to a warp of `warps.txt`. |
| `/arena create <name>` | Makes an arena at your position. |
| `/arena visit <arena>` | Takes you to an arena. |

`src/homes_plugin.rs` shows:

- homes that a background task reads from a file for each player (`Load`, `Loads`). The
  suggestions of `<name>` depend on the earlier `<player>`, and each one has a tooltip with its
  coordinates;
- a write that is also a `Load`: `/sethome` waits for it outside the tick, and then calls
  `Loads::forget`;
- an argument type whose values come from a file (`/warp`);
- an argument type that reads the arenas of the world (`/arena visit`).

The server writes the homes to `target/homes`, one file for each player, with the UUID as the
file name. A move keeps the dimension in which you are. Each dimension world has its own arenas,
and they are gone after a restart.
