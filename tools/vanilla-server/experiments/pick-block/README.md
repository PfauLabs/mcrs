# pick-block

Checks the stack that the pick key puts into the inventory for a block or an entity. The
experiment runs a vanilla server and a scripted offline client. The case records of `cases.py`
set up the world, press the pick key and read the result. A record may carry a `note` that states
the rule the case checks.

## Files

- `run.sh`: starts the vanilla server, joins it as the operator `Picker`, and runs each named mode.
- `client.py`: the scripted offline client. It drives the console and prints one JSON line per result.
- `cases.py`: the case records for mode `cases`.
- `check.py`: compares the picks of a run with the base rule of the specification.
- `decode.py`: prints the pick, held slot, chat command and inventory packets of a capture.
- `vanilla.sh`: runs the vanilla client `PickProbe` through a recorder tee, with `vanilla.txt`.
- `vanilla.txt`: the steps of `PickProbe`. A line `chat TICK COMMAND` sends a command, `TICK pick`
  presses the pick key and `TICK leave` leaves the game.

## Usage

### run.sh

    MINECRAFT_EULA=true run.sh OUT_DIR [MODE]...

- `MINECRAFT_EULA=true` is required. The script stops without it.
- `MODE`: one or more of `cases` (the default), `blocks`, `block_entities`, `block_entities_loot`
  and `entities`. The client runs each mode in order on one server.
- `OUT_DIR`: the output directory. It gets one `MODE.jsonl` file for each mode and `server.log`.
  The server runs in `OUT_DIR/server`.
- `PICK_BLOCK_PORT`: the server port. The default is 25911.
- `PICK_BLOCK_OP_LEVEL`: the permission level of `Picker`. The default is 4. `Target` always has
  level 4.

### vanilla.sh

    MINECRAFT_EULA=true vanilla.sh OUT_DIR

- `MINECRAFT_EULA=true` is required. The script stops without it.
- `PICK_BLOCK_PORT`: the server port. The default is 25921. The recorder tee listens on the next port.
- The script needs `target/release/mcrs_minecraft_client_recorder`.
- `OUT_DIR` gets `probe.cap` (the capture), `probe.jsonl` (the decoded packets), `tee.out`,
  `client.out` and `server.log`.

### client.py

    python3 -I client.py HOST PORT CONSOLE_FIFO SERVER_LOG REGISTRIES_JSON MODE

- The client sends console lines through `CONSOLE_FIFO` and reads the replies from `SERVER_LOG`.
- `cases`: runs the records of `cases.py`. Any other `MODE` value also runs them.
- `blocks`: places each block of the block registry next to the player in creative mode and picks it.
- `entities`: summons each entity type and picks it.
- `PICK_BLOCK_CASES`: a space-separated list of case id prefixes. In mode `cases`, only the
  records whose id starts with one of them run. When the variable is empty, all records run.

### check.py

    python3 -I check.py blocks|entities|block_entities ITEM_DEFINITION_DIR JSONL

- `blocks` and `entities`: compare each pick of a `run.sh` output with the base rule of the
  specification. The base rule of a block is the item whose `block_placer` field names the block.
  For a wall block, it is the item of the standing block. The base rule of an entity is the item
  whose `entity_data` component names the entity type.
- The script prints each difference and then the counts.
- `block_entities`: prints, for each block entity type, the components of the picked stack and
  the keys of its `block_entity_data`. It reads the output of `run.sh OUT block_entities`.

### decode.py

    python3 -I decode.py CAPTURE PACKETS_JSON

- Prints the pick, held slot, chat command and inventory slot packets of the play state of a capture,
  one JSON object per line.
- A stack prints its item id and its count only.
- `PACKETS_JSON` is the packet table, `assets/mcrs/reports/packets.json`.

## Case records

Each record in `CASES` is a dictionary. Its fields are:

- `id`: the name of the case. The `PICK_BLOCK_CASES` filter matches on it.
- `setup`: the console lines of the case. They run after the reset and the game mode line.
- `pick`: `('block', (x, y, z), include_data)` or `('entity', type or player name, include_data)`.
  The entity target is the newest entity of that type that the client saw. For a dragon part,
  `ender_dragon+N` picks the part that follows the dragon entity id by `N`.
- `select` (optional): the hotbar slot that the client selects before the pick.
- `read`: the console lines that run after the pick. The default reads the selected slot and
  the inventory of `Picker`.
- `settle`: the seconds that the client waits after the setup lines. The default is 1.0.
- `note` (optional): the setup and the expected behaviour of the case.

Before each case, the reset lines clear `Picker`, kill the entities that are not players and kill
the item entities. They also set the blocks at `(2, -60, 0)` and `(10, -59, 0)` to air. `Picker`
then teleports to the start position. `OTHERS` lists the other players that join the game. The
only other player is `Target`.

Case id prefixes:

- `s-`: search of the inventory, survival mode. `a-` and `sp-` repeat part of the search in
  adventure and spectator mode.
- `c-`: creative mode. The stack that the pick makes.
- `d-`: include data, creative mode. The `-no-flag` records pick without the include-data flag.
- `v-`: include data, creative mode. The value of each component that a key of the block entity
  gives. Each `v-` record also reads the block entity with `/data get block`. Some records hold a key
  or an element that the block entity refuses.
- `e-`: entities. `e-dragon-part-N` picks the part `N` of an ender dragon that places its parts.
