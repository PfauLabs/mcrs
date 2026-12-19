# Console checks of the command `item`

This folder holds the experiment CMD-ITEM-E2 of `docs/spec/command-item.md`.

- `pack/`: a data pack. It adds the slot sources `itemprobe:first_two`, `itemprobe:none` and
  `itemprobe:self`, and the item modifiers `itemprobe:three` and `itemprobe:needs_attacker`.
- `queries.commands`: the console commands of the experiment. A line `wait N` is not a
  command. It tells the driver to wait N seconds before the next line.
- `send.sh`: the driver. It copies the data pack into a new flat world with the seed 42 and starts
  the vanilla server. It sends each command to the console 0.3 seconds after the previous one.
  Then it stops the server and prints the replies of the console.

The probe cannot add a data pack, so this experiment uses the console. The world has no player.
The property `pause-when-empty-seconds` is -1, so the server does not pause. The experiment also
writes to a pillager. The probe world is peaceful, and a pillager does not stay in a peaceful
world. Other lines check the slots of entity types that the probe trace does not have: a hopper
minecart, a chest raft, a glow item frame, a spectral arrow, a trident, a fireball and a block
display. One line checks the order of two errors at a block that is not loaded.

Run the experiment from the root of the repository:

```sh
MINECRAFT_EULA=true tools/vanilla-server/experiments/item-console/send.sh
```

The value `MINECRAFT_EULA=true` states that you accept the Minecraft EULA
(https://aka.ms/MinecraftEULA). The variable `VANILLA_PORT` sets the port, 25567 by default.
The world and the log go to `target/vanilla-server/<version>/item-console/`.
