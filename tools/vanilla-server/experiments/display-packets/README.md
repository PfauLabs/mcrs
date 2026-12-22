# display-packets

Records the bodies of the title, team, map, boss bar and sound packets from the vanilla server, and the reaction of the
vanilla client to bodies that the server does not send. The scripts are those of `../translation-776`.

`docs/spec/display-packets.md` uses the results. The bodies are in `docs/spec/fixtures/display-packets`.

The scenes and the files `hud-*.txt` measure how the vanilla client draws the titles and the boss bars.
`docs/spec/client-title.md` and `docs/spec/client-boss-bar.md` use the results.

## The server capture

From this directory, with an `OUT_DIR` outside the repository:

    MINECRAFT_EULA=true OBSERVER=60 BOT_SECONDS=54 ../translation-776/run.sh 26.4 commands.txt OUT_DIR actions.txt

The bot `Bot` receives each packet. The second bot `Obs` records the sound of the goat horn of `Bot`, which the server
does not send to `Bot`. Print the bodies of one packet:

    python3 -I ../translation-776/decode.py 778 ../../../../assets/mcrs/protocol_translation/778/packets.json \
        OUT_DIR/session.cap body map_item_data

The actions do these steps:

- At 16 seconds, the bot uses the empty map of hotbar slot 0. The server sends the full region.
- At 33 and 34 seconds, the bot uses the filled map on the banner "Base" and on the banner without a name.
- From 35 to 38 seconds, it puts the map and a paper, then the new map and a glass pane, into the cartography table.
- At 42 and 44 seconds, it uses the two goat horns.

The server never sends the boss bar operation 5, because no console command and no boss changes the flags of a boss bar
that a player sees. The server also never sends a registry sound for `/playsound`: the command sends each sound inline.

## The client reactions

Start the server in one shell. The file `client-commands.txt` makes each player an operator again and again, so the
client gets the permission for its commands after it joins.

    MINECRAFT_EULA=true OBSERVER=180 ../translation-776/run.sh 26.4 client-commands.txt OUT_DIR

Then start the injector and the client in two more shells. The last argument of the client keeps its window open for
screenshots.

    python3 -I ../translation-776/inject.py 25633 25630 \
        ../../../../assets/mcrs/protocol_translation/778/packets.json client-frames.txt
    MINECRAFT_EULA=true ../../../vanilla-client/run.sh localhost:25633 client-input.txt 30

The client sends each marker of `client-input.txt` as a chat message, and the injector then sends the frames of that
marker. Take a screenshot one second after each marker. These markers need a different time:

- `negative-times` and `clear-false`: 8.5 seconds, when a title with the start times is gone;
- `clear-true`: 2.5 and 6.3 seconds;
- `times-in-show-2`: 5.5 seconds;
- `bar-flags` and `bar-flags-high-bits`: 2 seconds.

The answers to `/data get` in the output of the client give the position after `team-never` and after
`team-unknown-ids`. The client stands 0.2 blocks from the member of the team, so a push moves it.

The other markers of `client-frames.txt` can close the connection. Run the injector and the client one time for each of
them, with this input file. Look for `closed serverbound` in the log of the injector, or for `Client disconnected with
reason` in the output of the client:

    auto 60
    0 none 0 0
    chat 5 <marker>
    205 leave

The connection is closed by the body when the line comes less than one second after the frame. Without a close, the
client leaves 10 seconds after the marker.

Two frames are too large for `client-frames.txt`. This command writes them as the markers `large-title` and
`large-decoration-name`:

    python3 - >OUT_DIR/large-frames.txt <<'P'
    entry = lambda i: b"\x08\0\1" + bytes([97 + i]) + b"\xff\xff" + b"x" * 65535
    text = b"\x0a\x08\0\4text\0\5Large" + b"".join(map(entry, range(17))) + b"\0"
    print("large-title set_title_text", text.hex())
    print("large-decoration-name map_item_data", (bytes.fromhex("4d000001010a00000801") + text + b"\0").hex())
    P

## The scenes of the titles and the boss bars

The scenes are for the frame capture of `tools/vanilla-oracle`. From that directory, with an `OUT_DIR` outside the
repository:

    ./gradlew captureClientFrames -PoracleOut=OUT_DIR \
        -PsceneDir=$PWD/../vanilla-server/experiments/display-packets/scenes

Add `-Pscene=NAME` to capture one scene. One run captures all the scenes in one client, in the order of their names, so
`session_2` is the world after `session_1`. Each capture waits for the client, so 52 client ticks go by between two
captures without a wait.

## The titles and the boss bars in the client

These input files need a player at the permission level of an operator, thus the server with `client-commands.txt` as
above, and `hud-frames.txt` as the frames of the injector:

| Input file | Injector | Subject |
|------------|----------|---------|
| `hud-input.txt` | `inject-reconfigure.py` | the flags, the order and the movement of the boss bars, the start of a configuration, the fade of a title |
| `hud-medium-input.txt` | `../translation-776/inject.py` | the flags with night vision, with blindness, in water and in lava |
| `hud-darkness-input.txt` | `../translation-776/inject.py` | the dense fog with the effect darkness, on a white wall 12.5 blocks away |
| `hud-blindness-input.txt` | `../translation-776/inject.py` | the dense fog in the last 20 ticks of the effect blindness, on black posts |
| `hud-end-input.txt` | `../translation-776/inject.py` | the flags in the End, with and without the End flash |
| `hud-list-input.txt` | `../translation-776/inject.py` | the player list and the debug screen over the boss bars |
| `hud-sound-input.txt` | `../translation-776/inject.py` | a sound category that has no meaning |

`inject-reconfigure.py` takes the arguments of `inject.py`. It records the frames of the join. After a marker with
`start_configuration`, it sends these frames to the client again, so the client leaves the PLAY state and comes back
while the server knows nothing of it.

Change these options in the options file that `tools/vanilla-client/run.sh` writes:

- `renderDistance:8` and `gamma:0.0` for `hud-input.txt`, `hud-medium-input.txt` and `hud-end-input.txt`;
- `gamma:0.0` and `darknessEffectScale:0.0` for `hud-darkness-input.txt`;
- `renderDistance:16` and `gamma:0.0` for `hud-blindness-input.txt`;
- `musicToast:"pause_and_toast"` and a master volume above 0 for `hud-end-input.txt`;
- `guiScale:2` for the limit of the stack. Send `bars-3` and `bars-4-more` with a window whose frame has 854 x 532
  pixels, and then 854 x 534 pixels.

`hud-medium-input.txt` needs a data pack in the world. It has a copy of `data/minecraft/dimension_type/overworld.json`
with three more attributes: `minecraft:visual/fog_start_distance` with 40.0, `minecraft:visual/fog_end_distance` with
200.0 and `minecraft:visual/water_fog_end_distance` with 200.0. The variable `DATAPACK` of `../translation-776/run.sh`
gives the directory of the data pack.

Take a screenshot before each marker. The player list, the debug screen and the hidden HUD are on the keys Tab, F3 and
F1. The movement of a boss bar and the fade of a title need the pixels of each frame: record the window at 60 frames for
each second or more, and read the pixel row 26 for the first boss bar and the pixel row 162 for the title. The rows are
those of a frame with 854 x 480 pixels at the GUI scale 2.

Run the input file of the sounds one time for each marker, as for the markers that can close the connection:

    for marker in sound-category-10 sound-category-11 sound-category-minus-1 sound-entity-category-10 \
        sound-entity-category-11 sound-entity-category-minus-1 stop-sound-category-10 stop-sound-category-11 \
        stop-sound-category-minus-1; do
        sed "s/MARKER/$marker/" hud-sound-input.txt >OUT_DIR/$marker.txt
    done
