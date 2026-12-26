# translation-770

Inputs for the experiments of `docs/spec/translation-770.md`. The runs use `../bot.py`, and `run.sh`,
`decode.py` and `inject.py` of `../translation-776/`. Give `run.sh` the release 1.21.5 (protocol 770)
or 1.21.6 (protocol 771).

    MINECRAFT_EULA=true ../translation-776/run.sh RELEASE COMMANDS OUT [ACTIONS]

Set `BOT_PORT` to a free port for each run. Each `-770` file is for 1.21.5, and each `-771` file is
for 1.21.6. A file with no suffix serves both.

## Runs of both releases

Run these lines in `../translation-772/`. The files are there, unless the line gives a path. They
are the packet sweeps, and the first line is also the server capture.

| Experiment | Commands | Actions | Environment |
| - | - | - | - |
| Server capture, tag capture, command tree | `commands-772.txt` | `actions-772.txt` | `BOT_SECONDS=40` |
| Summon sweep | `../translation-776/commands-summon-all.txt`, `commands-ser.txt`, `commands-ser2b.txt` | none | `BOT_SECONDS=60` |
| Packet sweep 1 | `commands-y.txt` | none | `BOT_SECONDS=20` |
| Packet sweep 2 | `commands-z.txt` | `actions-z.txt` | `BOT_SECONDS=20` |
| Packet sweep 3 | `commands-w.txt` | `actions-w.txt` | `OBSERVER=30` |
| Packet sweep 4 | `commands-v.txt` | `actions-v.txt` | `BOT_SECONDS=20` |
| Packet sweep 5 | `commands-t.txt` | `../translation-770/actions-t-770.txt` for 1.21.5, `actions-t-772.txt` for 1.21.6 | `BOT_SECONDS=28 PROPERTIES=$PWD/minecart.properties` |
| Dig | `commands-dig2-772.txt` | `actions-dig2.txt` | `BOT_SECONDS=35` |
| Survival run | `commands-x-772.txt` | `actions-x.txt` | `BOT_SECONDS=40 PLAYERDATA=$PWD/pd-772.dat` |
| Debug sample | `commands-b-772.txt` | `actions-b-772.txt` | `BOT_SECONDS=160` |
| Component forms | `commands-components.txt` | none | `BOT_SECONDS=75` |
| Component sweep | `commands-component-sweep.txt` | none | `BOT_SECONDS=340` |
| Component sweep, second part | `commands-component-sweep-2.txt` | none | `BOT_SECONDS=45` |

The action files give the serverbound packets that the bot sends. The two files of the packet sweep 5
differ only in the entity type ids of the villager, the horse and the boat.

## Run of 1.21.6

| Experiment | Commands | Actions | Environment |
| - | - | - | - |
| New features | `commands-new-771.txt` | `actions-new-771.txt` | `BOT_SECONDS=55` |

`actions-new-771.txt` sends `player_input` with the sneak flag, and no `player_command`. It then
asks for the suggestions of six commands. The server log has the line `sneak by player_input` when
the player sneaks, and it never has the line `sneak before`.

## Runs of the client of 1.21.5

Each run sets `NO_TEE=1`, `BOT_PORT` and `INJECT_PORT` to free ports, and
`INJECTOR=$PWD/inject-input.py`. `inject-input.py` is `inject-log.py` of `../translation-772/`, and
it also logs `player_input`.

| Experiment | Commands | Environment |
| - | - | - |
| Client join, 770 form | `commands-client-770.txt` | `CLIENT_INPUT=$PWD/client-input-kept.txt INJECT=$PWD/inject-kept.txt` |
| Client injection, source form | `commands-client-one-770.txt` | `CLIENT_INPUT=$PWD/client-input-one.txt`, one run for each `INJECT` of `inject-click-custom.txt`, `inject-click-dialog.txt`, `inject-source-ui.txt`, `inject-hover-item.txt` and `inject-hover-attribute.txt` |
| Client disconnect | `commands-client-one-770.txt` | `CLIENT_INPUT=$PWD/client-input-one.txt INJECT=$PWD/inject-disconnect.txt` |
| Client sneak | `commands-client-one-770.txt` | `CLIENT_INPUT=$PWD/client-input-sneak.txt INJECT=$PWD/inject-none.txt` |
| Client packets | `../translation-772/commands-client-t.txt` | `CLIENT_INPUT=$PWD/../translation-772/client-input-t.txt INJECT=$PWD/../translation-772/inject-t.txt INJECTOR=$PWD/../translation-772/inject-log.py` |

The client chats the markers of its input file, and the injector sends the frames of each marker. A
`ping` follows the frames of a marker. The client passes when `inject.out` has the `pong`. When the
client closes the session, its log and its report name the packet. `inject-none.txt` injects nothing.

`frames.py` writes the frames files, except `inject-none.txt`:

    python3 -I frames.py ROOT CAPTURE_770 CAPTURE_771 OUT_DIR

ROOT is the repository root. The two captures are the `session.cap` of the server capture of 1.21.5
and of 1.21.6.

## Block facts

    MINECRAFT_EULA=true ../../../vanilla-oracle/older-release/run.sh 26.1.2 block_facts \
        $PWD/block-facts-770.txt OUT

The file has each dry state of the dried ghast, each state of the sniffer egg, and the heavy core.

## Comparison of the captures

- `lengths.py` of `../translation-771/` compares the sets of body lengths of two releases.
- `tags.py` of `../translation-771/` compares the content of `update_tags` of two captures by key.
- `ents.py` compares the entity data of two releases by entity type and index:

      python3 -I ents.py ROOT CAPTURE_770 CAPTURE_771 [CAPTURE_770 CAPTURE_771]...
