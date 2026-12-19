# translation-775

Inputs for the experiments of `docs/spec/translation-775.md`. The runs use the scripts of
`../translation-776/` and `../../../vanilla-oracle/older-release/`.

## Sulfur run

    MINECRAFT_EULA=true ../translation-776/run.sh 26.2 commands-sulfur-776.txt OUT_DIR
    MINECRAFT_EULA=true ../translation-776/run.sh 26.1.2 commands-sulfur-775.txt OUT_DIR

- Both files place beds, set teams and summon a slime, a magma cube and a TNT minecart. They let
  a pointed dripstone fall, place a bed after the join and measure the slime with a volume
  selector.
- `commands-sulfur-776.txt` also places a dry potent sulfur and a geyser over lava, summons sulfur
  cubes and an armor stand, lets a sulfur spike fall and sets the new attributes of the bot.
- The server log gives `Test passed` or `Test failed` for each measure.

## Trade run

    BOT_SECONDS=38 ../translation-776/run.sh 26.1.2 ../translation-776/commands-trade-776.txt \
        OUT_DIR actions-trade-775.txt

`actions-trade-775.txt` is `../translation-776/actions-trade-776.txt` with the entity type id of
the villager in protocol 775.

## Client run

    CLIENT_INPUT=$PWD/client-input.txt ../translation-776/run.sh RELEASE \
        ../translation-776/client-commands.txt OUT_DIR

`client-input.txt` is `../translation-776/client-input.txt` with a spectator part at the end. The
client changes to spectator mode, attacks a pig, then attacks the air.

`client-input-sb.txt` is `client-input.txt` with the last line removed and two clicks in the survival
inventory at the end, for the serverbound fixture of the hop crate.

## Particle run

    MINECRAFT_EULA=true ../translation-776/run.sh 26.2 commands-particles-776.txt OUT_DIR

The console sends each of the eight particle types that 26.1 does not have. Each option has a
different value, so each value is easy to find in the body of `level_particles`.

## Wire forms run

    MINECRAFT_EULA=true BOT_SECONDS=30 ../translation-776/run.sh RELEASE commands-wire.txt OUT_DIR
    python3 -I ../translation-776/decode.py PROTOCOL PACKETS_JSON OUT_DIR/session.cap body NAME
    python3 -I tree.py ../translation-776/decode.py PROTOCOL PACKETS_JSON OUT_DIR/session.cap 16

- Run it for 26.1.2 and for 26.2. `NAME` is `set_player_team`, `update_attributes`,
  `section_blocks_update`, `block_update` or `level_particles`.
- The console makes a team with each field and makes the bot an operator. It gives the bot an
  attribute modifier and fills three blocks of one section with stone.
- It sends one particle for each layout of options, with a different value in each option. An
  allay hears a note block, so the server sends a vibration to an entity.
- `tree.py` prints each argument node of the command tree with that parser id, with its path and
  the names of its siblings.

## Summon sweep

    BOT_SECONDS=60 ../translation-776/run.sh RELEASE ../translation-776/commands-summon-all.txt OUT_DIR
    PROTOCOLS=775,776 python3 -I ../translation-776/entity_data.py \
        ../translation-776/decode.py ROOT CAP_26.1.2 CAP_26.2 [CAP_26.1.2 CAP_26.2]

The second pair can be the captures of the sulfur run.

## Client injection

    CLIENT_INPUT=$PWD/../translation-776/client-inject-input.txt INJECT=$PWD/inject-775.txt \
        ../translation-776/run.sh 26.1.2 ../translation-776/commands-inject.txt OUT_DIR

`inject-775.txt` has the frames `entities` and `bad` of `../translation-776/inject-776.txt`. The
client must stay in the session after the frames `entities`, and close it on the frame `bad`.

## Block facts

    MINECRAFT_EULA=true ../../../vanilla-oracle/older-release/run.sh 26.2 block_facts \
        $PWD/block-facts-776.txt OUT_DIR
    MINECRAFT_EULA=true ../../../vanilla-oracle/older-release/run.sh 26.1.2 block_facts \
        $PWD/block-facts-775.txt OUT_DIR

Line `n` of `block-facts-775.txt` is the substitute state of line `n` of `block-facts-776.txt`.
Compare the two outputs line by line, without the first word of each line.

## Body rewrite

    python3 -I bodies.py IN OUT REGISTRIES_JSON [--cases] [--raw]

- `IN` has one line `<registry> <key> <NBT as hex>` for each body, as the report `registry-nbt` of
  `../translation-776/decode.py` writes it from a 26.2 capture.
- `OUT` receives the bodies in the 26.1 form, for the golden `registry_bodies` of release 26.1.2.
- `REGISTRIES_JSON` is the `registries.json` of protocol 776. The script reads the order of the
  entity sub-predicate types from it.
- `--cases` adds the bodies that a vanilla data pack does not send: infiniburn as a list and as a
  block id, difficulty test environments, and entity predicates with scoreboard tags, cube mobs,
  two type-specific parts and a nested vehicle.
- `--raw` writes the bodies without the rewrite.

## Hover runs

    MINECRAFT_EULA=true BOT_SECONDS=15 ../translation-776/run.sh 26.2 commands-hover-776.txt OUT_DIR
    MINECRAFT_EULA=true BOT_SECONDS=15 ../translation-776/run.sh 26.3 commands-hover-777.txt OUT_DIR
    MINECRAFT_EULA=true BOT_SECONDS=15 ../translation-776/run.sh 26.4 commands-hover-778.txt OUT_DIR

- The console makes the bot an operator, so the bot gets the feedback of each command. It gives
  the bot new items, also with a new component, and summons new entities. In 26.2 and 26.4, the
  new mob then kills the bot.
- Decode the NBT of each `system_chat` of the capture. The hovers are in `hover_event`.

`hover.py` writes the frames for the injector. Each argument is `<marker>,item,<item key>`,
`<marker>,item,<item key>,<component type>` or `<marker>,entity,<entity type key>`. Each frame is a
`system_chat` with the text `h` and one hover. A component type gets an empty compound as its value.

    python3 -I hover.py ok,item,minecraft:tadpole_bucket ok,entity,minecraft:slime \
        bad,entity,minecraft:sulfur_cube >FRAMES
    MINECRAFT_EULA=true NO_TEE=1 CLIENT_SECONDS=150 INJECT=FRAMES \
        CLIENT_INPUT=$PWD/client-hover-input.txt ../translation-776/run.sh RELEASE \
        commands-hover-client.txt OUT_DIR

- The client sends `ok`, `alive`, `bad` and `after`. The server log shows each chat line that
  reaches the server. A client that closes the session on `bad` never sends `after`.
- Do one run for each frame of `bad`. The client writes the report of the close to
  `debug/disconnect-*-client.txt` in its game folder.

## Limit runs

`limits.py` writes frames for a 26.2 client. Each argument is `<marker>,attr,<n>`,
`<marker>,proj,<n>` or `<marker>,slot,<n>`. `attr` is an `update_attributes` of the player with
`n` entries of `minecraft:movement_speed`. `proj` is a `container_set_slot` of slot 36 with a
crossbow, and its `minecraft:charged_projectiles` has `n` arrows. `slot` is the same crossbow in a
serverbound `set_creative_mode_slot`, with the length of the component. The ids are the ids of
26.2.

    python3 -I limits.py ok,attr,128 ok,proj,1024 bad,attr,129 >FRAMES

Run it as the hover injection, for 26.2. Do a second run with `bad,proj,1025`.

The output for `slot` is an actions file when each marker is a time in seconds:

    python3 -I limits.py 5,slot,1024 9,slot,1025 >ACTIONS
    MINECRAFT_EULA=true BOT_SECONDS=13 ../translation-776/run.sh 26.2 commands-limit-sb.txt \
        OUT_DIR ACTIONS

## Client pack answer

`packs.py` is `../translation-776/inject.py` with two additions. It writes `REPLACE` as the version
of each pack of the `select_known_packs` of the server. It logs `select_known_packs` in each
direction, and for each `registry_data`, whether an entry has a body. It sends no frames.

    MINECRAFT_EULA=true NO_TEE=1 CLIENT_SECONDS=150 INJECT=/dev/null INJECTOR=$PWD/packs.py \
        REPLACE=26.2 CLIENT_INPUT=$PWD/client-hover-input.txt ../translation-776/run.sh 26.1.2 \
        commands-hover-client.txt OUT_DIR

## Entity data injection

    MINECRAFT_EULA=true NO_TEE=1 CLIENT_SECONDS=60 CLIENT_INPUT=$PWD/client-data-input.txt \
        INJECT=$PWD/inject-data-index.txt ../translation-776/run.sh 26.1.2 \
        ../translation-776/commands-inject.txt OUT_DIR

- The client sends `data`, and two seconds later `after`. On `data`, the injector sends one
  `set_entity_data` for the player of the client.
- Do one run for each of `inject-data-index.txt` (index 99, an Int), `inject-data-kind.txt`
  (index 0, a Boolean) and `inject-data-byte.txt` (index 0, a Byte).
- Read the close in `inject.out`, the error in `client.out`, and the chat lines in the server log.

## Debug request

    MINECRAFT_EULA=true BOT_SECONDS=14 ../translation-776/run.sh 26.1.2 commands-debug-request.txt \
        OUT_DIR actions-debug-request-775.txt
    MINECRAFT_EULA=true BOT_SECONDS=14 ../translation-776/run.sh 26.2 commands-debug-request.txt \
        OUT_DIR actions-debug-request-776.txt
    MINECRAFT_EULA=true BOT_SECONDS=14 ../translation-776/run.sh 26.2 commands-debug-request.txt \
        OUT_DIR actions-debug-request-776-id.txt

Each action sends one `debug_subscription_request`, one second after the action before it. The
server log gives the time of the close and the packet that the server did not decode.

## Text carriers

    MINECRAFT_EULA=true BOT_SECONDS=30 ../translation-776/run.sh RELEASE commands-texts.txt OUT_DIR
    python3 -I texts.py ../translation-776/decode.py PROTOCOL PACKETS_JSON OUT_DIR/session.cap \
        minecraft:tadpole_bucket

- Run it for 26.2, 26.3 and 26.4.
- Each text of the console lines has a hover `show_item` of `minecraft:tadpole_bucket`. The
  console puts such a text into each place that a vanilla command can reach: a boss bar, an
  objective and its number formats, a score, a team, the chat, the titles, entity data, the
  components of stacks, a dialog and the kick message.
- The two trim lines differ only in the field name of the inline material. 26.2 accepts the first
  line, and 26.3 and 26.4 accept the second line.
- `texts.py` prints each clientbound packet name whose body holds the marker, with a count. Run it
  again with the marker `minecraft:player` for the hovers of the name of the player.

## Carrier injection

    python3 -I carriers.py REGISTRIES_JSON PROTOCOL MARKER KEY CARRIER... >FRAMES
    MINECRAFT_EULA=true NO_TEE=1 CLIENT_SECONDS=100 INJECT=FRAMES \
        CLIENT_INPUT=$PWD/client-carriers-input.txt ../translation-776/run.sh RELEASE \
        commands-hover-client.txt OUT_DIR

- `REGISTRIES_JSON` is `assets/mcrs/protocol_translation/PROTOCOL/registries.json`. The script
  takes the registry ids of the frames from it.
- Each `CARRIER` gives the frames of one place with a hover `show_item` of `KEY`:
  `configuration_disconnect`, `configuration_dialog`, `configuration_resource_pack_push`,
  `configuration_server_links`, `resource_pack_push`, `server_links`, `tab_list`, `server_data`,
  `player_info_update`, `open_screen`, `player_chat`, `chat_type`, `chat_type_narration`,
  `command_suggestions`, `test_instance_block_status`, `map_item_data`, `update_advancements`,
  `painting_entity`, `trim_material`, `jukebox_song` and `painting_item`. Protocol 777 and later also have
  `sign_front` and `sign_back`. `chat_type` has the hover in the style of the chat decoration, and
  `chat_type_narration` in the style of the narration decoration.
- A frame of a play packet has `MARKER`. A frame of a CONFIGURATION packet has the marker
  `@configuration`, and the injector sends it before the end of CONFIGURATION.
- Make the frames `ok` with `minecraft:tadpole_bucket` and all carriers. Make the frames `bad`
  with a source-only key and one carrier. Put both in `FRAMES`.
- The client sends `/ok`, `/alive`, `/bad` and `/after` as commands, so the server sends no
  `player_chat` that the injector must count. A client that closes the session on `bad` never
  sends `after`. Read the markers in `inject.out`.
- The client writes the report of the close to `debug/disconnect-*-client.txt` in its game folder.
  The report names the packet and the key.

## Login reason

    python3 -I login.py PORT KEY
    MINECRAFT_EULA=true VANILLA_RELEASE=RELEASE ../../../vanilla-client/run.sh localhost:PORT \
        INPUT 30

- The script reads the handshake and the login start, and answers with a `login_disconnect`. The
  reason is the JSON text `h` with a hover `show_item` of `KEY`.
- `INPUT` has the lines `auto 100` and `0 none 0 30`. The last argument is the frame limit.
- A close in LOGIN writes no report and no log line. Take a picture of the screen of the client.

## Text layouts

    MINECRAFT_EULA=true BOT_SECONDS=25 PROPERTIES=$PWD/properties-layouts.txt \
        ../translation-776/run.sh RELEASE commands-layouts.txt OUT_DIR

- `properties-layouts.txt` adds a message of the day and a pack with a prompt that is not
  required. The URL of the pack has no server, and the bot declines the pack.
- `commands-layouts.txt` makes the boss bar `test:b` and the objective `o` in the sidebar. After
  the bot joins, it changes each field of the bar and of the objective, summons a wither with no
  AI, and gives the bot a score with each number format.
- Decode `boss_event`, `set_objective`, `set_score`, `server_data` and `resource_pack_push` with the
  report `body` of `decode.py`.

## Layout injection

    MINECRAFT_EULA=true NO_TEE=1 CLIENT_SECONDS=100 INJECT=$PWD/inject-layouts.txt \
        CLIENT_INPUT=$PWD/client-carriers-input.txt ../translation-776/run.sh RELEASE \
        commands-hover-client.txt OUT_DIR

- The frames `ok` are an add of a boss bar with the overlay 4, an update of its flags to 6, its
  remove, a `server_data` with an icon of 3 bytes and a `test_instance_block_status` with the size
  300, -1 and 5.
- The frame `bad` is the same `test_instance_block_status` with one more byte. The client closes
  the session on it, and its report in the folder `debug` names the packet.
