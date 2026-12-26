# reconfiguration

Sends the vanilla client through later configuration phases, and measures what it keeps.
`docs/spec/registry.md` uses the results (REG-NET-007, REG-NET-009, REG-NET-012). The result is in
`docs/spec/fixtures/registry/reconfiguration.jsonl`.

From this directory, with an `OUT_DIR` outside the repository:

    MINECRAFT_EULA=true VANILLA_CLIENT_HIDDEN=true NO_TEE=1 CLIENT_SECONDS=420 \
        CLIENT_INPUT=$PWD/input.txt INJECT=$PWD/frames.txt INJECTOR=$PWD/inject.py \
        ../translation-776/run.sh 26.4 commands.txt OUT_DIR
    grep '"scene"' OUT_DIR/inject.out

The scenes `tags-zero`, `tags-one` and `tags-missing` close the connection. Do one more run for each
of them, with a copy of `input-close.txt` as `CLIENT_INPUT`. In the copy, replace `SCENE` with the
name of the scene.

The scene `tags-in-play` has no configuration phase. Do one more run for it, with `input-play.txt` as
`CLIENT_INPUT` and `commands-play.txt` in place of `commands.txt`. The player is in survival mode,
holds a diamond axe, and breaks one note block before the packet and one after it.

The window of the client stays hidden. The packets that the client sends show the results.

- The player holds a stone and looks at a note block. The client sends `use_item_on` only when its
  enabled features have the features of the stone.
- The player holds the jump key for 20 ticks. A jump rises 1.25 blocks. The player rises more only
  when the block tag `minecraft:climbable` of the client has the block `minecraft:air`.

`inject.py` drops the packet `update_enabled_features` of the first join. At a marker of
`frames.txt`, it sends the packets of the marker up to `start_configuration` in the play state. It
sends the other packets of the marker in the configuration state, and then
`finish_configuration`. Then it repeats the play packets of the first join. `@join` repeats the
packets of that name of the first configuration phase. These options after `@join` change a repeated `update_tags`:

- `only=<registry>` keeps the record of that registry and no other;
- `without=<tag>` leaves out the tag;
- `first_entry=<tag>` gives the tag the one member id 0. In the block registry, this id is
  `minecraft:air`.

Each scene starts from the state that the scene before it leaves. A line of the result has these keys:

- `scene`: the marker. `joined` and `joined-axe` are the first join, before a later packet;
- `joined`: true if the client sends its position after the phase;
- `use_item_on`: the number of `use_item_on` packets;
- `highest_y`: the highest `y` of the player. The floor is at -60;
- `dig_ticks`: the client ticks from the start to the end of the last dig. The key is absent when
  the player breaks no block.
