# reconfiguration

Sends the vanilla client through later configuration phases, and measures what it keeps.
`docs/spec/registry.md` uses the results (REG-NET-007, REG-NET-009, REG-NET-012,
REG-NET-013). The result is in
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

The scenes `short-join`, `short-play` and `short-later` send the short update tags packet of
REG-NET-013. Do one more run for them, with `input-short.txt`, `frames-short.txt` and
`commands-short.txt`. The release can be 26.1.2, 26.2, 26.3 or 26.4. For the run with the full packet,
use a copy of `frames-short.txt` without `,kept=<path>`. The result is in
`docs/spec/fixtures/registry/short-update-tags-scenes.jsonl`. A line of it also has `protocol`, and
`packet` with the value `short` or `full`.

In some runs of release 26.2 with the full packet, the client sends no `use_item_on` and breaks no
block in the first two scenes. The cause is not known. Do such a run again.

The scenes `item-tag` and `item-list` show an item that names a left-out tag. Add one of these lines
to the end of a copy of `commands-short.txt`. `connected` is false when the client disconnects.

    item replace entity @a weapon.offhand with minecraft:stick[minecraft:can_break={blocks:"#minecraft:sand"}]
    item replace entity @a weapon.offhand with minecraft:stick[minecraft:can_break={blocks:["minecraft:sand","minecraft:red_sand","minecraft:suspicious_sand"]}]

The other scenes of that file have no input file here. REG-NET-014 states the steps of each one.

- `item-one` and `item-empty` are as `item-list`, with one block and with `blocks:[]`.
- The scenes with the prefix `nbt-` send a `system_chat` packet with an item in a hover event. Write
  the bytes of the packet in a copy of `frames-short.txt`. For the full packet, leave out its lines.
- The scenes with the prefix `command-` need no client. A vanilla server gets an `/item replace`
  command with the component. `accepted` is false when the server reports a malformed component.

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
- `kept=<path>` keeps only the tags that the file lists for the protocol, and it leaves out a record
  with no tag. The path starts at this directory;
- `first_entry=<tag>` gives the tag the one member id 0. In the block registry, this id is
  `minecraft:air`.

At the marker `join`, `inject.py` replaces the packet of the first configuration phase.

Each scene starts from the state that the scene before it leaves. A line of the result has these keys:

- `scene`: the marker. `joined` and `joined-axe` are the first join, before a later packet;
- `joined`: true if the client sends its position after the phase;
- `use_item_on`: the number of `use_item_on` packets;
- `highest_y`: the highest `y` of the player. The floor is at -60;
- `dig_ticks`: the client ticks from the start to the end of the last dig. The key is absent when
  the player breaks no block.
