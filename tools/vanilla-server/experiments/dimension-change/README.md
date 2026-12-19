# Dimension change

The inputs of the experiments of `docs/spec/dimension-change.md`. The script of
`../translation-776` runs them.

## DIM-CHG-E1

    MINECRAFT_EULA=true BOT_PORT=25851 OBSERVER=80 BOT_SECONDS=70 \
        ../translation-776/run.sh 26.4 commands.txt OUT

The observer `Obs` joins first. The bot `Bot` joins at the line `JOIN` and becomes an operator
with one effect. `commands.txt` has five parts:

1. `Bot` moves to the Nether, and `Obs` stays in the Overworld.
2. `Obs` arrives in the Nether after `Bot`, leaves and arrives again. Each `say` line shows the
   order of the Nether players.
3. A pig changes dimension. The UUID lines show that it keeps its UUID.
4. `Bot` moves back to the Overworld while it rains there.
5. `Bot` rides a boat, and `Obs` spectates `Bot` as a spectator. `Bot` moves to the Nether.

The answers of the console are in `OUT/server/server.log`. The packets of `Bot` are in
`OUT/session.cap`, and those of `Obs` are in `OUT/observer.cap`. List them with
`python3 -I ../translation-776/decode.py 778 ../../../../assets/mcrs/protocol_translation/778/packets.json <cap> list`
from this directory.

## DIM-CHG-E2

    MINECRAFT_EULA=true BOT_PORT=25895 OBSERVER=60 BOT_SECONDS=50 \
        ../translation-776/run.sh 26.4 commands-2.txt OUT actions-2.txt

`Obs` waits in the Nether. `Bot` joins as an operator with a shield. Through `actions-2.txt`,
it uses the shield 7 seconds after its login. `commands-2.txt` has four parts:

1. `Bot` moves to the Nether with the yaw 90 while it uses the shield.
2. `Bot` moves to the End, the Nether and the Overworld at x 7100. A test of the advancement
   `minecraft:nether/fast_travel` follows. Then `Bot` moves to the Nether and to the Overworld
   at x 0, and the test runs again.
3. `Bot` becomes a spectator, spectates a pig, and moves to the Nether.
4. A pig with a chicken as its passenger moves to the Nether.
