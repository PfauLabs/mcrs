# translation-771

Inputs for the experiments of `docs/spec/translation-771.md`. The runs use `../bot.py`, and `run.sh`,
`decode.py` and `inject.py` of `../translation-776/`. Give `run.sh` the release 1.21.6 (protocol 771)
or 1.21.8 (protocol 772).

    MINECRAFT_EULA=true ../translation-776/run.sh RELEASE COMMANDS OUT [ACTIONS]

Each `-771` file is for 1.21.6, and each `-772` file is for 1.21.8. A file with no suffix serves both.
Each run that starts the vanilla client sets `NO_TEE=1`, `INJECT=<frames file>`, `INJECT_PORT` and
`BOT_PORT` to free ports, and `CLIENT_INPUT=$PWD/<file>`. `inject-none.txt` has no line, so it injects nothing.

## Runs

| Experiment | Commands | Environment and notes |
| - | - | - |
| Server capture | `../translation-772/commands-772.txt` | both releases, with `../translation-772/actions-772.txt`, `BOT_SECONDS=40` |
| Packet sweeps | `../translation-772/commands-y.txt`, `commands-z.txt`, `commands-w.txt`, `commands-v.txt`, `commands-components.txt`, `commands-component-sweep.txt`, `commands-component-sweep-2.txt`, `../translation-776/commands-summon-all.txt` | both releases, with the actions and the environment of the table of `../translation-772/README.md` |
| Jukebox capture | `commands-jukebox-772.txt`, `commands-jukebox-771.txt` | 1.21.8 and 1.21.6, `BOT_SECONDS=40` |
| Chunk capture | `commands-chunk-772.txt`, `commands-chunk-771.txt` | 1.21.8 and 1.21.6 |
| Patch capture | `commands-patch-772.txt`, `commands-patch-771.txt` | 1.21.8 and 1.21.6 |
| Song injection | `../translation-772/commands-client.txt` | 1.21.6, `CLIENT_INPUT=$PWD/client-input-song.txt INJECT=$PWD/inject-song-key.txt`; the control has `inject-song-key-control.txt` and the direct form has `inject-song-direct.txt` |
| Client join | `commands-client-771.txt` | 1.21.6, `CLIENT_INPUT=$PWD/client-input-771.txt INJECT=$PWD/inject-none.txt DATAPACK=packs/client-771/pack` |
| Client sound | `commands-client-sound-771.txt` | 1.21.6, `CLIENT_INPUT=$PWD/client-input-sound.txt INJECT=$PWD/inject-none.txt` |
| Pot injection | `commands-client-pot-771.txt` | 1.21.6, `CLIENT_INPUT=$PWD/client-input-pot.txt INJECT=$PWD/inject-pot.txt` |
| Hover injection | `../translation-775/commands-hover-client.txt` | 1.21.6, `CLIENT_SECONDS=150 CLIENT_INPUT=../translation-775/client-hover-input.txt`, frames from `../translation-775/hover.py` for the item keys `minecraft:music_disc_13` and `minecraft:music_disc_lava_chicken` |

`song.py` writes the line of an injected `registry_data` packet of jukebox songs for the
injector. `inject-song-key.txt` gives the song a sound as a reference by key. `inject-song-direct.txt`
gives the song the direct form of a sound event. The control file gives a reference by key to a sound
event that release 1.21.6 knows.

`pot.py` writes the file `inject-pot.txt`: two frames `block_entity_data` for a decorated pot at the block 2 -60 2. The frame `ok` holds the item of the music disc 13, and the frame `bad` holds the item of the new music disc. The client chats the markers of `client-input-pot.txt` one after the other, and then the marker `after`.

`lengths.py` compares the sets of body lengths of the captures of two releases. `tags.py` compares
the content of `update_tags` of two captures by key. The data pack of `packs/client-771/pack` adds
the jukebox song `lava_chicken` with a direct sound and the painting variant `dennis`.

`commands-client-771.txt` and `commands-client-sound-771.txt` have no assertion line. The reader
looks at `server/server.log` for the player leaving, and at `client.out` for errors.
