# The lanes that a mob of the game takes

This folder holds an experiment for the rules of `docs/spec/pathfinding.md` that the walk of a mob can
show.

- `arenas.json`: the arenas. Most of them have a short lane with the thing to test and a longer lane
  with nothing in it. Each arena names its rules, its blocks, the start and the target of the mob, and
  the marks: the columns that tell which way the mob took.
- `run.py`: the driver. It builds the arenas with a data pack in a new flat world with the seed 42, one
  wandering trader in each. The tag `wander_target` sends a trader to the target. The function of each
  tick stores the positions of the mobs. No player joins.
- `recording.json`: the output. `passes` holds the marks of the first walk, `cells` its block positions. An
  arena with a block change also has the ticks of its changes and the `x` of the mob in each tick.

The test `mob_paths` of `mcrs_minecraft_collision_table` searches a path in each arena without a block
change and compares its marks with the recording.

Run the experiment from the root of the repository with the Java version of the release:

```sh
MINECRAFT_EULA=true python3 -I tools/vanilla-server/experiments/mob-paths/run.py
```

The value `MINECRAFT_EULA=true` states that you accept the Minecraft EULA
(https://aka.ms/MinecraftEULA). The variable `VANILLA_PORT` sets the port, 25571 by default. The server
listens on 127.0.0.1 and stops at the end. The world goes to `target/vanilla-server/<version>/mob-paths/`.
