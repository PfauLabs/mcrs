# The candidates of an entity selector

This folder holds the experiment ARG-ENT-E2 of `docs/spec/argument-entity.md`.

- `queries.commands`: the console commands of the experiment. A line `wait N` is not a
  command. It tells the driver to wait N seconds before the next line.
- `send.sh`: the driver. It starts the vanilla server in a new flat world with the seed 42, and
  sends each command to the console 0.3 seconds after the previous one. Then it stops the server
  and prints the replies of the console.

The world has no player. The property `pause-when-empty-seconds` is -1, so the server does not
pause.

Run the experiment from the root of the repository:

```sh
MINECRAFT_EULA=true tools/vanilla-server/experiments/selector-candidates/send.sh
```

The value `MINECRAFT_EULA=true` states that you accept the Minecraft EULA
(https://aka.ms/MinecraftEULA). The variable `VANILLA_PORT` sets the port, 25567 by default.
The world and the log go to `target/vanilla-server/<version>/selector-candidates/`.
