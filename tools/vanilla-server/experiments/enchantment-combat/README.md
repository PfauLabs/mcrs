# enchantment-combat

Checks the effect components of an enchantment that change a hit. The experiment runs a vanilla
server with the data pack `example` and two scripted offline clients. The client `Alice` attacks,
and the console runs `/damage`. Each case prints one JSON line with the result, the expected result
and the field `same`.

## Files

- `run.sh`: makes the data pack, starts the vanilla server and runs each named mode.
- `make_pack.py`: writes the data pack `example` with its enchantments and functions.
- `game.py`: the console, the clients and the check of a case. It uses the client of `pick-block`.
- `combat.py`: the cases for `damage`, `damage_protection` and `damage_immunity`.
- `post_attack.py`: the cases for `post_attack` and its actions.
- `record/`: the output of one run for each mode.

## Usage

### run.sh

    MINECRAFT_EULA=true run.sh OUT_DIR [MODE]...

- `MINECRAFT_EULA=true` is required. The script stops without it.
- `MODE`: one or more of `combat` (the default) and `post_attack`. The script runs each mode in order
  on one server.
- `OUT_DIR`: the output directory. It gets one `MODE.jsonl` file for each mode. The server runs in
  `OUT_DIR/server`.
- `ENCHANTMENT_COMBAT_PORT`: the server port. The default is 25931.
- The exit code is 1 when a result is different from the expected result.
