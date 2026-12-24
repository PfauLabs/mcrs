# projectiles

Checks the flight and the hits of an arrow and of a snowball for `docs/spec/projectiles.md`. The game is
frozen, and the script steps one tick at a time and reads the exact position, velocity and rotation of the
projectile from the server.

## Files

- `flight.commands`: the cases with one viewer: the forces in air and in water, the rotation, a block, the
  counters, the damage, the bounce, the margin and the types that stop an arrow.
- `players.txt`: the cases with the players `Bot` and `Obs`: PvP, a spectator, the order of two bodies, the
  owner, the damage by speed and the packets that a viewer gets.
- `expand.py`: turns `flight.commands` into the commands of `../translation-776/run.sh`.
- `show.py`: prints the cases of a server log.
- `recordings/`: the printed cases of the runs on the server 26.4.

`crates/rules/physics/mcrs_minecraft_projectile/tests/fixtures/recorded_flight.txt` holds the four cases of the
free flight. A test compares the flight kernel with them.

## Usage

    python3 -I expand.py flight.commands > flight.txt
    MINECRAFT_EULA=true BOT_SECONDS=230 ../translation-776/run.sh 26.4 flight.txt OUT_DIR
    MINECRAFT_EULA=true BOT_SECONDS=74 OBSERVER=80 ../translation-776/run.sh 26.4 players.txt OUT_DIR
    python3 -I show.py OUT_DIR/server/server.log

The server binds to 127.0.0.1. `OUT_DIR/session.cap` holds the packets of `Bot`.
