# client-block-breaking

Inputs for the experiments of `docs/spec/client-block-breaking.md`.

## Spectator press (X20)

    MINECRAFT_EULA=true CLIENT_INPUT=$PWD/spectator-input.txt ../translation-776/run.sh 26.4 \
        ../translation-776/client-commands.txt OUT_DIR

- The client changes to spectator mode. It presses the attack input on the stone floor, on the
  sky and on the pig of `client-commands.txt`. It holds each press for 3 ticks.
- Read the serverbound `spectator_action` frames of `OUT_DIR/session.cap`.
- `run.sh` must accept the release 26.4 with the protocol 778.
