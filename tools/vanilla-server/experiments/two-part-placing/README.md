# The placement of blocks with two parts

This folder holds the experiment E63 of `docs/spec/block-placing.md`.

- `cases.json`: the cases. Each offset is `right up forward` from the target position, for the look of the
  placer. `click` is the clicked position, the block below the target position by default. The cursor is
  relative to the clicked position, on the same three axes. A case with no `looks` runs for each of the
  four looks. `$look` stands for the look.
- `run.py`: the driver. It makes a new flat world in a temporary directory and freezes the game. One
  scripted client sends the requests, and the console sets the blocks and reads them.
- `recording.json`: the output. The value of a door case is the `hinge` of both parts. Each other case
  has the state at each position of `cells`. A case with a game mode also has the `level_event` packets,
  and it tells if an item dropped and if the held item was used.

Run the experiment from the root of the repository with the Java version of the release:

```sh
MINECRAFT_EULA=true python3 -I tools/vanilla-server/experiments/two-part-placing/run.py
```

The value `MINECRAFT_EULA=true` states that you accept the Minecraft EULA
(https://aka.ms/MinecraftEULA). The variable `VANILLA_PORT` sets the port, 25573 by default. The server
listens on 127.0.0.1 and stops at the end.
