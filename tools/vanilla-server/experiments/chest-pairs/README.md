# The two halves of a double chest

This folder holds the experiment E1 of `docs/spec/chest-pairs.md`.

- `cases.json`: the cases. Each offset is `right up forward` from the target position, for the look of the
  placer. `$look`, `$back`, `$left` and `$right` stand for the four directions of that look. Each case runs
  for each of the four looks, in this order:
  - `blocks`: the driver sets these states with `strict`.
  - `item`, `click`, `face` and `sneak`: the placer uses the item on the face of the block at `click`.
  - `set`: the driver sets these states without `strict`.
  - `read`: the driver reads the state at each of these positions.
  - `open`: the placer uses a stick on the block at this offset, and the driver reads the menu.
  - `items`: the driver tests if each of these containers holds an item.
- `run.py`: the driver. It uses the world and the client of `../two-part-placing/run.py`.
- `recording.json`: the output. A case has one value when the four looks agree. Otherwise it has one value
  for each look. An entry `place X next to` has one pair for each old chest: the copper block of the new
  chest and of the old chest after the placement of X. Its look is south.

Run the experiment from the root of the repository with the Java version of the release:

```sh
MINECRAFT_EULA=true python3 -I tools/vanilla-server/experiments/chest-pairs/run.py
```

The value `MINECRAFT_EULA=true` states that you accept the Minecraft EULA
(https://aka.ms/MinecraftEULA). The variable `VANILLA_PORT` sets the port, 25573 by default. The server
listens on 127.0.0.1 and stops at the end.
