# Join from CONFIGURATION

The experiments LOGIN-JOIN-E1 to LOGIN-JOIN-E10 of `docs/spec/login.md`. Run them from this
directory:

    MINECRAFT_EULA=true python3 -I join.py SERVER_JAR PACKETS_JSON OUT_DIR [CASE ...]

- `SERVER_JAR`: the vanilla server jar of this version. `tools/vanilla-server/run.sh` puts it in
  `../../../../target/vanilla-server/<version>/server.jar`.
- `PACKETS_JSON`: the packet names, for example
  `../../../../assets/mcrs/protocol_translation/778/packets.json`.
- `OUT_DIR`: the output directory. The script deletes `OUT_DIR/server` and makes a new world there.
- `CASE`: the names of the experiments to run. With no name, the script runs all of them.
  `saved` is the second part of `order`. To run it, give the name `order`.
- `MINECRAFT_EULA=true` is required. The script stops without it.
- `BOT_PORT`: the server port. The default is 25873.

The script runs one server and stops it at the end. The server has the seed 42, a code of conduct,
a resource pack and a player limit of 1. The clients use `../bot.py`.

`OUT_DIR/events.txt` holds each packet of each client, each console line and each server log line.
A line starts with the time in seconds and the name of the experiment. The experiments run in this
order: `order`, `saved`, `held`, `silent`, `keep_alive`, `checks`, `full`, `early`, `gone` and
`stop`. The frequent packets of PLAY, for example the chunk packets, are not in the file.

The server can fail to stop in the experiment `stop`. End its process then.
