# spectator-camera

Inputs for the experiments of `docs/spec/spectator-camera.md`. The runs use
`../translation-776/run.sh` with the release 26.4.

## Targets (S1)

    MINECRAFT_EULA=true BOT_SECONDS=64 DATAPACK=$PWD/pack \
        ../translation-776/run.sh 26.4 commands.txt OUT_DIR actions.txt

- The function `spect:setup` of `pack/` summons each target just before an entity of another type,
  the carrier. The carrier then has the network id of its target plus 1. The word `@<type>` of
  `actions.txt` sends the network id of the carrier, so the bot sends the value of its target.
- The pig in the Nether is between a polar bear and a panda of the Overworld. The id of the polar
  bear plus 2 is the id of the panda. The console line after the function writes the position of
  the pig in the Nether to `OUT_DIR/server/server.log`. A log with no position makes the Nether case void.
- The llama comes after the join, so its id is the id of the bot plus 1. The `login` packet gives
  the id of the bot.
- Check each pair in the `add_entity` frames of `OUT_DIR/session.cap` with `decode.py ... list`.
  Then read the frames `player_position` and `set_camera` after each `spectator_action`.

## Idle time (S2, S3)

    MINECRAFT_EULA=true BOT_SECONDS=130 OBSERVER=130 PROPERTIES=$PWD/idle.properties \
        ../translation-776/run.sh 26.4 commands-idle-spectator.txt OUT_DIR actions-idle.txt
    MINECRAFT_EULA=true BOT_SECONDS=130 OBSERVER=130 PROPERTIES=$PWD/idle.properties \
        ../translation-776/run.sh 26.4 commands-idle.txt OUT_DIR actions-idle.txt

- The idle limit is 1 minute. The bot sends `spectator_action` with the value 0 at 40 seconds. The
  second bot `Obs` is a spectator and sends nothing.
- In the first run the bot is a spectator. In the second run it stays in creative mode.
- Read the time of each disconnect for idle time in `OUT_DIR/server/server.log`.

## Vanilla client (S4)

    MINECRAFT_EULA=true CLIENT_INPUT=$PWD/../client-block-breaking/spectator-input.txt \
        ../translation-776/run.sh 26.4 ../translation-776/client-commands.txt OUT_DIR

- The vanilla client presses the attack input at the pig in spectator mode, then sneaks.
- Read the frames `spectator_action`, `player_position` and `set_camera` of `OUT_DIR/session.cap`.
