# Player list

The inputs of the experiments of `docs/spec/player-list.md`. Run them from this directory with
`MINECRAFT_EULA=true`. Each run starts the 26.4 server in offline mode with the scripted clients of
`../translation-776/bot.py`.

## PLIST-E1

    BOT_PORT=25881 ./run.sh OUT dimensions

The bot `Obs` joins and moves to the Nether. The vanilla client `Recorder` of
`tools/vanilla-client` joins in the Overworld with `client-input.txt`. The bot `Bot` joins,
becomes an operator and moves to the End. `actions-bot.txt` makes `Bot` send the chat message
`hi`, the commands `say hey` and `msg Recorder psst` as `chat_command`, and three
`client_information` packets: the hat bit on, another bit on, the hat bit off. `Recorder` sends
`hello` and `/msg Bot hey`. The console sets `Bot` to spectator mode. The bot `Tmp` joins for
6 seconds. The run lasts 90 seconds, then the server stops.

The log of the vanilla client is `OUT/client.out`; its chat lines contain `[CHAT]`. List the
player list packets of a bot with

    python3 -I report.py ../../../../assets/mcrs/protocol_translation/778/packets.json OUT/Obs.cap

## PLIST-E2

    BOT_PORT=25883 ./run.sh OUT cap

`Obs` joins and moves to the Nether. It is `slow_bot.py`, which waits 200 ms before each answer
to `keep_alive`. Then 85 bots `B01` to `B85` join, each for 40 seconds. The player limit is 100.

## PLIST-E3

    BOT_PORT=25885 INJECT_PORT=25886 NO_TEE=1 CLIENT_SECONDS=100 \
        CLIENT_INPUT=$PWD/client-inject-input.txt INJECT=$PWD/inject-entry.txt \
        ../translation-776/run.sh 26.4 commands-inject.txt OUT

The vanilla client joins through the injector of `../translation-776/inject.py`. Its chat
markers make the injector send the frames of `inject-entry.txt`:

- `ghost`: `add_entity` of a player with a UUID that has no entry;
- `known`: `player_info_update` with all eight actions for a second UUID, then `add_entity` of a
  player with that UUID;
- `update`: `player_info_update` with only the game mode action for a third UUID that has no
  entry.

The log of the client is `OUT/client.out`.

## PLIST-E4

    BOT_PORT=25887 ./run.sh OUT renamed

The world starts with `usercache.json`. It holds the name `OldBot` for the UUID of `Bot`, and the
name `TMP` for the UUID of `Tmp`. `Obs` joins. Then `Bot` and `Tmp` join, one after the other,
each for 6 seconds.

## PLIST-E5

    BOT_PORT=25891 ./run.sh OUT duplicate

`Obs` joins and moves to the Nether. `Bot` joins for 30 seconds. 3 seconds later, a second bot
with the name `Bot` joins, and its capture is `OUT/Bot-2.cap`.

## PLIST-E6

    BOT_PORT=25895 INJECT_PORT=25896 NO_TEE=1 CLIENT_FPS=30 CLIENT_SECONDS=400 \
        CLIENT_INPUT=$PWD/client-departure-input.txt INJECT=$PWD/inject-departure.txt \
        ../translation-776/run.sh 26.4 commands-departure.txt OUT

The vanilla client joins through the injector, as in PLIST-E3. `CLIENT_FPS` keeps its window open.
The client sends one chat marker each 3 seconds. Each entry of `inject-departure.txt` has the
skin of the public profile `MHF_Creeper`, so a default skin is easy to see. The markers are:

- `mount-spawn`, `mount-entry`, `mount-entity`: `Rider` rides a pig and `Carrier` carries a pig.
  The entries go, then the entities. After the entries go, the injector turns the head of
  `Rider`;
- `camera-spawn`, `camera-on`, `camera-entry`, `camera-entity`, `camera-off`: the same with the
  player `Seen` as the camera of the client;
- `seat-spawn`, `seat-entry`, `seat-entity`: the same with the client as the passenger of `Seat`;
- `late`, `late-remove`: the spawn bundle of a player with no entry, then `remove_entities`;
- `relog-spawn`, `relog-entry`, `relog-entity`: the old entry goes and the new entry comes. Then
  the old entity goes and the new entity comes;
- `queued`: the old `add_entity` comes after the new entry, then the old entity goes and the new
  entity comes;
- `brief`, `brief-remove`: an entry, its entity and the removal of the entry come together. Then
  the entity goes;
- `swap-spawn`, `swap-add`, `swap-remove`: the new entity comes before the old entity goes.

The log of the client is `OUT/client.out`. The window shows the skins and the name plates.

## PLIST-E7

    BOT_PORT=25895 INJECT_PORT=25896 NO_TEE=1 CLIENT_FPS=30 CLIENT_SECONDS=300 \
        CLIENT_INPUT=$PWD/client-unlisted-input.txt INJECT=$PWD/inject-unlisted.txt \
        ../translation-776/run.sh 26.4 commands-departure.txt OUT

The vanilla client joins through the injector, as in PLIST-E6. The client sends one chat marker
each 2 seconds. The input agent has no key for the player list. Hold the Tab key in the window
of the client to read the list. The names start with `Un`, and each entry has the skin of PLIST-E6.
A "profile-only entry" has only the action "add player". The markers are:

- `fresh`: the profile-only entry and the entity of `UnA`;
- `fresh-full`: the full entry of `UnA`;
- `late`: the full entry of `UnB`, then a profile-only entry with the same UUID, the name `UnOldB`
  and no skin, then the entity;
- `late-eight`: the full entry of `UnC`, then the same entry with "listed" false, then the entity;
- `mark`: the full entry of `UnD`. Then `UnA`, `UnB` and `UnD` become unlisted: survival mode and
  "listed" false. Then the entity of `UnD`;
- `respawn`: the entity of `UnA` goes. Then its profile-only entry and its entity come;
- `relist`: the full entry of `UnA`;
- `leave`: the entry and the entity of `UnA` go. Then `player_info_remove` for a UUID with no
  entry, the profile-only entry of that UUID with the name `UnE`, its entity and the removal of the
  entity. Then the client opens the chat screen and types `/msg Un`;
- `rejoin`: the full entry of the UUID of `UnE` with the name `UnF`;
- `rejoin-clean`: the removal of that entry, then the same full entry;
- `unknown`: "listed" true for a UUID that has no entry;
- `head`: the full entry of `UnH` in spectator mode, then its entity;
- `body`: `UnH` becomes unlisted, as in `mark`;
- `spectator`: the client goes to spectator mode. The profile-only entry and the entity of `UnG`
  come, and the entity is invisible;
- `spectator-mode`: the entry of `UnG` gets spectator mode.

A marker that starts with `look-` injects nothing. It gives the time to look at the window.
