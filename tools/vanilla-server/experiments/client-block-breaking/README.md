# client-block-breaking

Inputs for the experiments of `docs/spec/client-block-breaking.md`.

## Spectator press (X20)

    MINECRAFT_EULA=true CLIENT_INPUT=$PWD/spectator-input.txt ../translation-776/run.sh 26.4 \
        ../translation-776/client-commands.txt OUT_DIR

- The client changes to spectator mode. It presses the attack input on the stone floor, on the
  sky and on the pig of `client-commands.txt`. It holds each press for 3 ticks.
- Read the serverbound `spectator_action` frames of `OUT_DIR/session.cap`.
- `run.sh` must accept the release 26.4 with the protocol 778.

## Hold after the end of a break (X21)

    MINECRAFT_EULA=true OBSERVER=95 CLIENT_INPUT=$PWD/resume-input.txt ../translation-776/run.sh 26.4 \
        resume-commands.txt OUT_DIR

- The client is in survival mode and digs the block at `0 102 2`. Only air is behind this block.
- Each part of `resume-input.txt` sets the block again with `/setblock`, and ends with a chat line that
  the server sends only when the block is air. Read these lines in `OUT_DIR/server/server.log`.

| Part | Ticks | What the client does |
|------|-------|----------------------|
| a | 10 to 70 | Digs dirt, turns to the sky for 8 ticks and turns back. |
| b | 80 to 190 | Breaks dirt. A new block appears two times during the hold. |
| c | 200 to 260 | Digs dirt, releases the input for 6 ticks and presses again. |
| a with a pig | 270 to 330 | As a, and turns to the pig in place of the sky. |
| a, b with a pickaxe | 340 to 510 | As a and b, on stone with a wooden pickaxe. |
| d | 520 to 600 | Digs dirt, breaks a slime block at once and turns back. |

Print the packets of the client and of the observer:

    python3 -I breaks.py ../../../../assets/mcrs/protocol_translation/778/packets.json OUT_DIR/session.cap
    python3 -I breaks.py ../../../../assets/mcrs/protocol_translation/778/packets.json OUT_DIR/observer.cap

The first run downloads the client. The observer leaves after 95 seconds, so run the experiment again
when `observer.cap` ends before the first dig.
