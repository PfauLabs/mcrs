# mob-sizes-and-moves

The experiment CENTS-E15 of `docs/spec/client-entities.md`. It measures the sizes of the babies, the first
spawn setup, the climb of a spider and the water drag of some mobs. The script of `../translation-776` runs
it. A bot joins; no vanilla client runs.

    python3 -I experiment.py commands >COMMANDS
    MINECRAFT_EULA=true BOT_PORT=25891 BOT_SECONDS=150 ../translation-776/run.sh 26.4 COMMANDS OUT
    python3 -I experiment.py report ROOT OUT >record/mob_sizes_and_moves.json

ROOT is the repository root. The run has four parts:

- **Sizes.** Each baby stands at `(0, 0, 0)` with no AI and no gravity. A marker at `anchored eyes` gives
  the eye height. A selector with a box finds the baby 1E-6 inside its expected box edge, and must not find
  it 1E-6 outside. The table `BABIES` has the expected values. A text value there is a factor of the adult
  size. The record has `null` for an edge that is not at the expected place. The error stream shows each
  difference.
- **First spawn setup.** `summon <type>` runs 200 times for each type. The record has the count of the
  mobs, of the left handed mobs, and of the mobs with the modifier `minecraft:random_spawn_bonus`. With the
  probability 0.05, 200 mobs give about 10 left handed mobs.
- **Climb.** The server is frozen, and the script steps one tick at a time. A mob stands against a wall. The
  script sets its `x` velocity to 0.3 for 5 ticks and to -0.3 for 2 ticks. `climb` has the velocity after
  each tick, and `entity_data` has each `set_entity_data` body of the spiders after the network id. `vines`
  has the velocity of a mob that fell at 0.5 blocks per tick in a climbable block with no wall.
- **Water.** A mob in still water gets the `x` velocity 0.1. `water` has the velocity after one tick.
