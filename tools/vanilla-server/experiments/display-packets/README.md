# display-packets

Records the bodies of the title, team, map, boss bar and sound packets from the vanilla server, and the reaction of the
vanilla client to bodies that the server does not send. The scripts are those of `../translation-776`.

`docs/spec/display-packets.md` uses the results. The bodies are in `docs/spec/fixtures/display-packets`.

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
