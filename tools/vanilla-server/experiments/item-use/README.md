# item-use

Records the packets of the use key for `docs/spec/item-use.md`: what the vanilla client sends for one click, and
what the server does with a refused use and with a use that lasts.

## Files

- `cases.py`: writes the commands and the actions of the bot. `refusals` has the acknowledgements, a chest and a
  saddled pig with a cooldown and in spectator mode. `lasting` has each end of the draw of a bow. `open` has the
  three packets while a teleport is open.
- `client.commands` and `client.py`: the clicks of the vanilla client. The chat lines of the input name the cases.
- `show.py`: prints the packets of each case.
- `recordings/`: the printed cases of the runs on the server 26.4 and with the client 26.4.

## Usage

`run.sh` is `../translation-776/run.sh`. `PACKETS` is `assets/mcrs/protocol_translation/778/packets.json` and
`REGISTRIES` is `assets/mcrs/reports/registries.json`.

    SECONDS_OF_BOT=$(python3 -I cases.py refusals commands.txt actions.txt)
    MINECRAFT_EULA=true BOT_SECONDS=$SECONDS_OF_BOT OBSERVER=$((SECONDS_OF_BOT + 6)) \
        run.sh 26.4 commands.txt OUT_DIR actions.txt
    python3 -I show.py bot PACKETS REGISTRIES OUT_DIR/session.cap OUT_DIR/observer.cap

The cases `open` need the argument `--confirm=none` after `actions.txt`. The cases `refusals` end with a
disconnect, so the exit code of `run.sh` is 1.

    python3 -I client.py > client.input
    MINECRAFT_EULA=true CLIENT_INPUT=$PWD/client.input CLIENT_SECONDS=150 run.sh 26.4 client.commands OUT_DIR
    python3 -I show.py client PACKETS REGISTRIES OUT_DIR/session.cap

The server binds to 127.0.0.1.
