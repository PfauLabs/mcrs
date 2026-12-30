# translation-777

Inputs of the experiments of `docs/spec/translation-777.md`.

## Client injection

    MINECRAFT_EULA=true VANILLA_CLIENT_NAME=speclay CLIENT_SECONDS=100 RECORDER=RECORDER_BINARY \
        INJECT=$PWD/inject-777.txt CLIENT_INPUT=$PWD/client-input.txt \
        ../translation-776/run.sh 26.3 commands-client.txt OUT_DIR

- The run needs the frame tee, so `NO_TEE` is not set. The console sets the player at
  `(0.5, 101, 0.5)` on a stone floor, in survival mode. `commands-client.txt` uses the player name
  `speclay`.
- The client sends the commands `entities`, `air`, `stone`, `knock`, `alive`, `bad` and `after`.
  The injector answers each command with the frames of that name in `inject-777.txt`.
- `entities` has each entity packet for the id 1000000, which has no spawn. `air` and `stone` are
  explosions of radius 0 near the player with the particle `minecraft:block` of air and of stone.
  `knock` is an explosion at `(0, 10000000, 0)` with the knockback `(2, 0.5, 0)`. `bad` is a
  `set_entity_data` with one more byte.
- The particle report of the client covers the ticks 56 to 70 and 86 to 100. The command `air` is
  at tick 60, and `stone` at tick 90.
- Read the markers in `inject.out`, and the serverbound `move_player_pos` frames after `knock` in
  the capture of the tee.

## Block facts

    python3 -I facts.py SOURCE_BLOCKS TARGET_BLOCKS FACTS_26_4 FACTS_26_3
    ../../../vanilla-oracle/older-release/run.sh 26.3 block_facts FACTS_26_3 OUT_DIR

- `SOURCE_BLOCKS` is `assets/mcrs/protocol_translation/778/blocks.json`, and `TARGET_BLOCKS` is
  the same file of 777. The script writes each state of each 26.4 block of the override list, and
  on the same line of the second file, its substitute state.
- The pinned oracle has no golden `block_facts`. For 26.4, copy `tools/vanilla-oracle` to a
  temporary folder, as `older-release/run.sh` does, with `def game = [id: '26.4']`. Copy
  `older-release/BlockFacts.java` into it, and add the golden `block_facts` to the map of
  `src/data/java/mcrs/data/GoldenTable.java`. Then run `dumpGolden` with `-Pgolden=block_facts` on `FACTS_26_4`.
- Compare the two outputs line by line.

## Icicle shapes, shape search and offset

    python3 -I states.py TARGET_BLOCKS STATES_26_3
    ../../../vanilla-oracle/older-release/run.sh 26.3 block_facts STATES_26_3 OUT_DIR
    ../../../vanilla-oracle/older-release/run.sh 26.3 block_facts offset-26.3.txt OUT_DIR

- `states.py` writes each state of each block of `TARGET_BLOCKS`. In the output, find each state
  whose `collision` and `outline` are equal to the box of an icicle thickness.
- `offset-26.3.txt` has the dripstone with the thickness `base` at 17 positions. The positions
  give each value of the offset on both axes, and two of them are in the same column.
- For the icicle shapes, run the golden `block_facts` of the temporary 26.4 copy on each state of
  `minecraft:icicle`.

## Component encode

- `cases-tooltip.json` has two rows of `minecraft:tooltip_display`: one with `hide_tooltip` =
  `false` and one hidden component, and one with `hide_tooltip` = `true`. Run the golden
  `item_plain` on it for 26.3 with `older-release/run.sh`, and for 26.4 with the pinned oracle.
  The wire bytes show the position of the Boolean that only 26.4 has.

## Registry injection

    MINECRAFT_EULA=true NO_TEE=1 VANILLA_CLIENT_NAME=regprobe CLIENT_SECONDS=150 \
        INJECT=$PWD/inject-registry.txt CLIENT_INPUT=$PWD/client-registry-CASE.txt \
        ../translation-776/run.sh RELEASE commands-registry.txt OUT_DIR

- `RELEASE` is `26.3`, `26.2` or `26.1.2`. `CASE` is `tag`, `resource` or `selector`. The argument
  type ids are equal in the three releases, so one injection file serves each of them.
- The client sends the commands `held`, `tagkey`, `key` and then `CASE`. The injector answers each
  command with one `commands` packet. The tree has the literal `probe` and one argument `x`.
- `held` is `minecraft:resource_or_tag` with `minecraft:worldgen/biome`. `tagkey` is
  `minecraft:resource_or_tag_key` and `key` is `minecraft:resource_key`. `tag`, `resource` and
  `selector` name `minecraft:worldgen/structure`.
- Read the markers in `inject.out`, and the error of the `commands` packet in `client.out`.

## Tree capture

    MINECRAFT_EULA=true BOT_SECONDS=15 ../translation-776/run.sh 26.3 commands-tree.txt OUT_DIR
    python3 -I ../translation-775/tree.py ../translation-776/decode.py 777 \
        ../../../../assets/mcrs/protocol_translation/777/packets.json OUT_DIR/session.cap PARSER_ID

- `commands-tree.txt` makes the bot an operator. `PARSER_ID` is 45 for
  `minecraft:resource_or_tag_key` and 47 for `minecraft:resource_key`.
- For 26.4, read the same nodes in `commands.json` of the 26.4 version report.
