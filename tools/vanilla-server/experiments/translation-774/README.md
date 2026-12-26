# translation-774

Inputs for the experiments of `docs/spec/translation-774.md`. The runs use `../bot.py`, and `run.sh`,
`decode.py` and `inject.py` of `../translation-776/`. A file with the suffix `-774` is for 1.21.11, and a
file with the suffix `-775` is for 26.1.2. A file with no suffix serves both releases. The player
name of a client is `spec774`, so give `VANILLA_CLIENT_NAME=spec774` to a client run.

    MINECRAFT_EULA=true ../translation-776/run.sh RELEASE COMMANDS OUT [ACTIONS]

## Runs

| Experiment | Commands | Other inputs |
| - | - | - |
| Server capture | `commands-server.txt` | `BOT_SECONDS=40`, both releases |
| Client capture | `commands-client.txt` | `CLIENT_INPUT=client-input.txt`, both releases; `client-stand-input.txt` is the part with the armor stand |
| Interaction | `commands-interact.txt` | `actions-interact-774.txt` for 1.21.11, `actions-interact-775.txt` for 26.1.2 |
| Summon sweep | `commands-summon-values-774.txt` | `BOT_SECONDS=60`; `commands-soundvar.txt` for the sound variants, on 26.1.2 |
| Events | `commands-events.txt` | both releases |
| Disk warning | `commands-inject.txt` | 26.1.2, `NO_TEE=1 CLIENT_INPUT=client-disk-input.txt INJECT=inject-disk.txt` |
| Default patch | `commands-inject-survival.txt` | 1.21.11, `NO_TEE=1 CLIENT_INPUT=client-default-input.txt INJECT=inject-default.txt`; the second run uses `client-default10-input.txt` |
| Text fields | `commands-inject-survival.txt` | `NO_TEE=1 CLIENT_INPUT=client-text-input.txt INJECT=inject-text-774.txt` (1.21.11) or `inject-text-775.txt` (26.1.2); the runs with no `plain` and no `fallback` use `inject-textctl-774.txt` and `inject-textctl-775.txt` |
| Body acceptance | `commands-inject.txt` | 1.21.11, `NO_TEE=1 CLIENT_INPUT=client-inject-input.txt INJECT=inject-774.txt INJECTOR=$PWD/rewrite.py REPLACE=<file>` |
| Block updates | `commands-sbu-774.txt`, `commands-sbu-775.txt` | a bot; the brush run uses `commands-brush.txt` and `CLIENT_INPUT=client-brush-input.txt` |
| Trim forms | `commands-trim-forms.txt` | `BOT_SECONDS=75`, the releases 1.21.11, 26.1.2, 26.2 and 26.3; `translation-775.md` and `translation-776.md` cite the same runs |
| Component forms | `commands-component-forms.txt` | `BOT_SECONDS=20`, both releases |
| Block facts | none | `block-facts-774.txt`, see below |

`NO_TEE=1` starts the vanilla client with no frame tee, behind the injector. The injector is the
only recorder of such a run, so read `inject.out`.

## Body acceptance

`rewrite.py LISTEN_PORT SERVER_PORT PACKETS_JSON FRAMES [REPLACE]` is `../translation-776/inject.py`
with two additions. A `registry_data` packet of a registry in `REPLACE` gets the entries of that file,
each with its full body. The log has a line `click <hex>` for each `container_click` of the client and a
line `cb ...` for each stack packet of the server. Each line of `REPLACE` is
`<registry> <key> <NBT as hex>`, and the key `-` empties the registry.

- `empty-eight.txt` empties the eight registries of TR774-CFG-003. `empty-jukebox.txt` empties the
  jukebox songs, and `empty-wolf-sound.txt` empties the wolf sound variants.
- The runs with the bodies of the body compare use the file `OUT` of `cfg.py`, run on the reports
  `registry-nbt` of the 26.1.2 capture and of the 1.21.11 capture.
- The run with the 26.1.2 dimension types uses the lines of that file with `minecraft:dimension_type`
  replaced by the lines of `dimension-types-775.txt`. They are the dimension types of the 26.1.2
  capture.

## Analysis scripts

`DECODE_PY` is `../translation-776/decode.py`, `BODIES_PY` is `../translation-775/bodies.py` and
`ROOT` is the repository root.

    python3 -I cfg.py BODIES_PY REPORT_775 REPORT_774 OUT
    python3 -I entity774.py DECODE_PY ROOT CAP_775 CAP_774 [CAP_775 CAP_774]...
    python3 -I clicks.py DECODE_PY ROOT PROTOCOL CAP
    python3 -I sections.py DECODE_PY PROTOCOL PACKETS_JSON CAP
    python3 -I heads.py DECODE_PY PROTOCOL PACKETS_JSON CAP HEAD
    python3 -I icon.py DECODE_PY PROTOCOL PACKETS_JSON CAP
    python3 -I recipes.py DECODE_PY PROTOCOL ROOT CAP

- `cfg.py` applies TR774-CFG-002 and TR774-CFG-004 to the bodies of 26.1.2. `REPORT_*` is the report
  `registry-nbt` of `decode.py`. `OUT` has the rewritten bodies.
- `entity774.py` maps the entity data of 26.1.2 by TR774-ENT-001 and TR774-ENT-002 and compares it with
  1.21.11.
- `clicks.py` prints the claims of each `container_click` of a client capture, by key.
- `sections.py` counts the sections that fit a header of `H` bytes. `heads.py` prints the header bytes of
  the first sections of the chunk (0, 0). `icon.py` prints the bytes of the icon of the advancement
  `story/mine_stone`. `recipes.py` counts the slot display types of each `recipe_book_add`.

For the report `chunks`, `decode.py` reads a section header of 2 bytes for the protocols up to 774.

## Block facts

    MINECRAFT_EULA=true ../../../vanilla-oracle/older-release/run.sh 26.1.2 block_facts \
        $PWD/block-facts-774.txt OUT

Lines 1 and 2 are the golden dandelion and its pot. Lines 3 and 4 are their substitutes.
