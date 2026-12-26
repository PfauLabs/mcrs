# translation-776

Runs a vanilla server of release 1.21.4 to 1.21.11, 26.1, 26.1.1, 26.1.2, 26.2 or 26.3, then runs the console lines
of a file. A bot or a vanilla client joins the server and the session is recorded.

## Usage

    MINECRAFT_EULA=true run.sh RELEASE COMMANDS OUT_DIR [ACTIONS] [--known-packs] [--no-accept] [--confirm=MODE] [--no-loaded]

- `MINECRAFT_EULA=true` is required. The script stops without it.
- `RELEASE`: `1.21.4` (protocol 769), `1.21.5` (protocol 770), `1.21.6` (protocol 771), `1.21.7` or `1.21.8` (protocol 772), `1.21.9` or `1.21.10` (protocol 773), `1.21.11`
  (protocol 774), `26.1`, `26.1.1` or `26.1.2` (protocol 775), `26.2` (protocol 776) or `26.3`
  (protocol 777). The script sets `VANILLA_RELEASE` from it.
- `COMMANDS`: a file of console lines. The lines before a line `JOIN` run before the bot joins.
  A line `WAIT <s>` waits for `<s>` seconds.
- `OUT_DIR`: the output directory. The server runs in `OUT_DIR/server`.
- `ACTIONS`: an optional actions file.

`run.sh` gives each argument after `OUT_DIR` to `../bot.py`. The bot stops with the exit code 2 for an
argument that it does not know. When the session ends before `BOT_SECONDS`, or before the bot sent each
action, the bot says so and the exit code of `run.sh` is 1. An experiment that expects a disconnect
ends this way. With `CLIENT_INPUT`, no bot runs, and `run.sh` refuses these arguments.

- `--known-packs`: an optional flag. The bot answers `select_known_packs` with the packs of the server.
- `--no-accept`: an optional flag. The bot sends no `accept_code_of_conduct`, and stops after
  `BOT_SECONDS` when it never reaches the play state.
- `--confirm=MODE`: an optional flag. It gives the answer of the bot to each `player_position`.
  `bot.py` lists the modes. The bot gives no answer to a teleport when it does not know a value of
  the result, for example a relative position after it mounts an entity.
- `--no-loaded`: an optional flag. The bot does not send `player_loaded`.

The bot of `bot.py` stays for the time of `BOT_SECONDS`.
The bot declines each `resource_pack_push` of CONFIGURATION, so the server ends CONFIGURATION.

## Environment

- `BOT_PORT`: the server port. The default is 25630.
- `CLIENT_INPUT=<file>`: `JOIN` starts the vanilla client of `tools/vanilla-client` with that input
  file in place of the bot. The client runs behind the frame tee of
  `tools/mcrs_minecraft_client_recorder`. `RECORDER` names its binary and `TEE_PORT` its port. The
  player name is then `VANILLA_CLIENT_NAME`, or `Recorder` when it is not set.
- `INJECT=<file>`: with `CLIENT_INPUT`, the frame tee connects to the injector `inject.py` on
  `INJECT_PORT` (default 25633), and the injector connects to the server. Its log is
  `inject.out`.
- `OBSERVER=<seconds>`: a second bot, `Obs`, joins before the first console line. It records
  `observer.cap` for that time.
- `DATAPACK=<dir>`: the world starts with that data pack.
- `PLAYERDATA=<file>`: the world starts with that player file for the player `Bot`. `PLAYERDATA_UUID`
  names another player UUID.
- `COC=<file>`: the server has the file `codeofconduct/en_us.txt` with the content of that file. Set
  `enable-code-of-conduct=true` with `PROPERTIES`.
- `NO_TEE=1`: with `CLIENT_INPUT` and `INJECT`, the client connects to the injector with no frame
  tee. The log of the injector is the only record.
- `INJECTOR=<file>` and `REPLACE=<file>`: run that script in place of `inject.py`, with `REPLACE` as
  its last argument. `../translation-774/rewrite.py` is such a script.
- `PROPERTIES=<file>`: the lines of that file go to the end of `server.properties`.

## The injector

    python3 -I inject.py LISTEN_PORT SERVER_PORT PACKETS_JSON FRAMES

The injector passes each frame between one client and the server without a change. It needs a
session with no compression and no encryption. Each line of `FRAMES` is
`<marker> <clientbound play packet name> <body as hex>`. When the client sends the chat message
`<marker>`, the injector sends each frame of that marker to the client, in the order of the file.
The marker can also come from a chat command. A frame with the marker `@login` or
`@configuration` goes to the client before the end of that state, and it names a clientbound
packet of that state. The word `{self}` in a body stands for the VarInt entity id of the client
player. The log gives the time and the bytes of each frame that it adds, each marker, and the end
of each direction.

`inject-776.txt` and `inject-777.txt` are the frames of the client injection. `bad` is a control:
a `set_entity_data` frame with one extra byte. The client must close the session on it.

`commands-item-entity-data.txt` needs no bot. Dispensers fire spawn eggs and a bucket with entity
data in the forms of both releases, and `data get entity` writes each result to `server.log`.

`commands-trade-776.txt` and `commands-trade-777.txt` go with `actions-trade-776.txt` and
`actions-trade-777.txt` and `BOT_SECONDS=38`. The villager is in front of the bot, and the bot
uses it with `interact` at 5 seconds. The bot closes the trade screen, opens the barrel at
-2 101 0 and closes it. At 10 seconds, it uses the empty map of hotbar slot 1. At 14 seconds, it
holds the map of slot 2, which has the map id 0 and a decoration `minecraft:mansion`. At 16
seconds, it uses this map on the banner with the name "Base" at 1 101 -2. At 18
seconds, it sleeps in the bed at 2 101 2. It leaves the bed at 21 seconds and sends
`client_command` with the action 1, the request of statistics, at 23 seconds. The two action files
differ only in the entity type id of the villager: 140 in 26.2 and 143 in 26.3.

`commands-pot-776.txt` and `commands-pot-777.txt` need no bot. A cracked pot drops its sherds, and
a pot that is not cracked drops itself. `loot insert ... mine` puts the drops of each pot in the
chest at the same x.

`decode.py PROTOCOL PACKETS_JSON SESSION_CAP body NAME` prints the time, the length and the body
of each packet `NAME` as hex. In a `recipe_book_add` of the trade run, the display
`minecraft:only_with_component` of a dye recipe is the byte 03, the tag display of
`minecraft:dyes`, and then the VarInt id of the component type.

    [PROTOCOLS=OLD,NEW] python3 -I entity_data.py DECODE_PY ROOT CAP_OLD CAP_NEW [CAP_OLD CAP_NEW]...

`entity_data.py` compares the serializer of each entity type and index in `set_entity_data` of two
captures. `ROOT` is the repository root. `PROTOCOLS` gives the protocol of the old and of the new
captures, and it is `776,777` by default. Each further pair of captures adds its pairs.

`commands-bundle.txt` and `client-bundle-input.txt` go with `NO_TEE=1` and an empty `INJECT`
file, for 26.2. The client puts two bundles with 16 snow and two stacks of 64 snow in its hotbar.
Only the snow in the first bundle has `minecraft:max_stack_size` = 16. In the survival inventory, it
picks up each stack of 64 snow, clicks it onto the bundle before it and puts it back. Then
`data get entity` writes the inventory to the chat of the client, which is in `client.out`.
