# The debug values that the game sends for a mob

This folder holds the experiment for the rules of `docs/spec/debug-views.md`.

- `run.py`: the driver. It starts the vanilla server with a new flat world and joins one client. The
  client requests the types `goal_selectors` and `entity_paths`. The tag `wander_target` sends one
  wandering trader to a target. The driver then changes the request, the operator status, the dimension
  and the life of the client, and removes and spawns the trader. At the end it sends three requests at
  the limits of the packet.
- `recording.json`: the output. `path` is the shortest path value of the run, with the bytes of its
  packet body. `goals` is the first goal value, with the length of each name in place of the name.
  `refused` holds the results of the three requests. `steps` holds the packets about the trader in each
  step. A path value in `steps` has the size of each node list in place of the list.

The driver stops with an error when a value has bytes after its last field.

Run the experiment from the root of the repository with the Java version of the release:

```sh
MINECRAFT_EULA=true python3 -I tools/vanilla-server/experiments/debug-views/run.py
```

The value `MINECRAFT_EULA=true` states that you accept the Minecraft EULA
(https://aka.ms/MinecraftEULA). The variable `VANILLA_PORT` sets the port, 25572 by default. The server
listens on 127.0.0.1 and stops at the end. The world goes to
`target/vanilla-server/<version>/debug-views/`.
