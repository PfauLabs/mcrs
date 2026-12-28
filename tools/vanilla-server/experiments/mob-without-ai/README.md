# A mob that loses its AI and gets it back

This folder holds an experiment for the rules of a mob with `NoAI`: TRK-DATA-010, GOAL-FRM-013 to
015, CGOAL-NEAR-013, CGOAL-HURT-007, CGOAL-RESET-ANGER-007 and PHY-ORD-016.

- `run.py`: the driver. It starts one server with a new flat world with the seed 42, and it runs the
  cases one after the other in that world. The ticks are frozen, and each case steps them. A client
  with no game joins and records the entry 15 of `set_entity_data`.
- `recording.json`: the output, one line for each case. A speed is a horizontal distance in one tick,
  in blocks.

| Case | What it does |
|------|--------------|
| `entity_data` | Switches the AI of a zombie that attacks a villager, and of a pig |
| `anger` | Six types that hold anger lose their AI for 1000 ticks |
| `alerts` | A hit of a wild wolf without AI, and of a wolf near one without AI |
| `stored_target` | The target of a zombie goes far away while the zombie has no AI |
| `physics` | Currents, pushes, water, a fall and knockback without AI |
| `resume` | Pigs in panic lose their AI for 50 and for 600 ticks |
| `corridor` | Traders on a path lose their AI for 50 and for 600 ticks |
| `born_without_ai` | Pigs and traders that have no AI from their spawn get AI |

Run the experiment from the root of the repository with the Java version of the release:

```sh
MINECRAFT_EULA=true python3 -I tools/vanilla-server/experiments/mob-without-ai/run.py
```

The value `MINECRAFT_EULA=true` states that you accept the Minecraft EULA
(https://aka.ms/MinecraftEULA). The variable `VANILLA_PORT` sets the port, 25573 by default. The
variable `CASES` selects cases by name, with commas. The server listens on 127.0.0.1 and stops at
the end. The world goes to `target/vanilla-server/<version>/mob-without-ai/`.

The mobs move at random in some cases. Thus the positions of those cases differ from run to run.
