# Player equipment

The experiment PLD-E10 of `docs/spec/player-death.md`. Run it from this directory with Java 25:

    MINECRAFT_EULA=true BOT_PORT=25893 ./run.sh OUT

The script starts the 26.4 server in offline mode on a new flat world, on 127.0.0.1. `steps.py`
drives the console of the server and three scripted clients of `../translation-776/bot.py`: `Bot`
wears the equipment, `Obs` sees each change, and `Late` joins after the changes. The server runs at
4 ticks per second, so the packets of one tick arrive together. The run takes about 3 minutes, then
the server stops.

`OUT/steps.jsonl` has one line for each step and each client. `ticks` is one list for each tick with
a packet, with the packets in the order of their arrival. `ids` gives the network id of each player.
In an entry of `set_equipment`, `slot_byte` is the first byte of the entry as it is on the wire.
The list has only the packets that `describe` in `steps.py` knows.

`record/steps.jsonl` is the output of the run of 2026-12-24.
