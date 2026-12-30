# translation-773

Inputs for the experiments of `docs/spec/translation-773.md`. The runs use `../bot.py`, and `run.sh`,
`decode.py` and `inject.py` of `../translation-776/`. Give `run.sh` the release 1.21.10 (protocol
773) or 1.21.11 (protocol 774).

    MINECRAFT_EULA=true ../translation-776/run.sh RELEASE COMMANDS OUT [ACTIONS]

A file with the suffix `-773` is for 1.21.10, and a file with the suffix `-774` is for 1.21.11.

## Runs

| Experiment | Commands | Actions | Environment and notes |
| - | - | - | - |
| Server capture | `commands-server.txt` | `actions-server.txt` | both releases, no `--known-packs` |
| Actions | `commands-actions.txt` | `actions-773.txt`, `actions-774.txt` | `BOT_SECONDS=30` |
| Actions, near | `commands-near.txt` | `actions-near.txt` | 1.21.11, `BOT_SECONDS=15` |
| Layouts | `commands-layout-773.txt`, `commands-layout-774.txt` | none | `BOT_SECONDS=10` |
| Kinetic hit | `commands-kinetic.txt` | none | 1.21.11, `BOT_SECONDS=35` |
| Stab form | `commands-stab.txt` | `actions-stab.txt` | 1.21.10, `BOT_SECONDS=12` |
| Command tree | `commands-tree.txt` | none | both releases |
| Client decode | `commands-client.txt` | none | 1.21.10, `VANILLA_CLIENT_NAME=spec773 CLIENT_INPUT=client-input.txt DATAPACK=pack774` |
| Client injection | `commands-kin.txt` | none | 1.21.10, `VANILLA_CLIENT_NAME=spec773 CLIENT_INPUT=client-kin-input.txt INJECT=inject-kin.txt` |
| Body forms | `commands-forms.txt` | none | 1.21.10 or 1.21.11, `BOT_SECONDS=10 DATAPACK=<good pack>` |
| Client forms | `commands-client-forms.txt` | none | 1.21.10, `VANILLA_CLIENT_NAME=spec773 CLIENT_INPUT=client-input.txt NO_TEE=1 INJECT=inject-none.txt DATAPACK=<good pack>` |
| Item patch | `../translation-772/commands-item-creative.txt` | none | 1.21.10, `NO_TEE=1 CLIENT_INPUT=$PWD/../translation-772/client-input-item.txt INJECT=$PWD/../translation-772/inject-item.txt INJECTOR=$PWD/../translation-772/inject-log.py`; the client stays in creative mode |
| Lock capture | `commands-lock-773.txt`, `commands-lock-774.txt` | none | `BOT_SECONDS=10` |
| Lock injection | `../translation-772/commands-client-t.txt` | none | 1.21.10, `NO_TEE=1 CLIENT_INPUT=$PWD/../translation-772/client-input-t.txt INJECTOR=$PWD/../translation-772/inject-log.py INJECT=$PWD/inject-lock.txt`; one more run with `INJECT=$PWD/inject-lock-type.txt` one with `INJECT=$PWD/inject-forms.txt` and one with `INJECT=$PWD/inject-lock-tag.txt` |

The actions of `actions-773.txt`, `actions-774.txt` and `actions-near.txt` name the entity ids of the
golden and the camel as `@<id>`. The server numbers these entities in the order of the summons, so
read the ids in the report `list` of a first run and change the files when they differ.

`pack774` is the data pack of the client decode run. It has the eight enchantments in the 1.21.11 form
and the item tags and the enchantment tags of these bodies.

## Body forms

    MINECRAFT_EULA=true ./forms.sh RELEASE OUT
    python3 -I forms.py DIR good RELEASE

`forms.sh` starts the server of 1.21.8, 1.21.10 or 1.21.11 with a data pack from `forms.py`. Each
biome and dimension type of the pack omits or renames one key of the body. For 1.21.8 and 1.21.10
the pack also has an enchantment with no effect map and one with an empty list of effects. The script prints
`loaded` or `rejected` for each entry, with the first cause of the rejection. It stops the server
when the server is ready or has stopped. `forms.py DIR good RELEASE` writes only the valid entries
to `DIR/forms773`. That directory is the `<good pack>` of the runs above.

## Load of attribute values

    MINECRAFT_EULA=true ./ranges.sh RELEASE OUT
    python3 -I ranges.py DIR good OVERWORLD_JSON DATA_MAJOR DATA_MINOR

This is the load experiment of `docs/spec/environment-attributes.md`. `ranges.sh` starts the
server of RELEASE with a data pack from `ranges.py`. Each dimension type of the pack is the
built-in overworld of the release with one attribute entry. The script prints `loaded` or
`rejected` for each entry, with the first cause of the rejection. `ranges.py DIR good ...` writes
only the entries that load to `DIR/ranges773`. `OVERWORLD_JSON` is the dimension type
`minecraft:overworld` of the built-in data pack, and the last two arguments are the data pack
version of the release. To read the bodies of these entries, run
`BOT_SECONDS=10 DATAPACK=DIR/ranges773 ../translation-776/run.sh 1.21.11 commands-forms.txt OUT`
and decode the capture with the report `registry-nbt`.

## Analysis scripts

`DECODE_PY` is `../translation-776/decode.py`, and `ROOT` is the repository root.

    python3 -I ed.py DECODE_PY ROOT PROTOCOL CAP [TYPE...]
    python3 -I tagnames.py DECODE_PY PROTOCOL PACKETS_JSON CAP
    python3 -I climate.py REGISTRIES_774 REGISTRIES_773 [-v]

- `ed.py` prints each `set_entity_data` of the named entity types and of the entity 1.
- `tagnames.py` prints the names of the tags of `update_tags`.
- `climate.py` applies TR773-CFG-004 and TR773-CFG-005 to the bodies of the 1.21.11 capture and compares
  them with the bodies of the 1.21.10 capture. Each input is the output of
  `decode.py PROTOCOL PACKETS_JSON CAP registries` of the server capture.

For the report `chunks`, `decode.py` reads a section header of 2 bytes for the protocols up to 774.
