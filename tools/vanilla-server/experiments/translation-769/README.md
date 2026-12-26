# translation-769

Inputs for the experiments of `docs/spec/translation-769.md`. The runs use `../bot.py`, and `run.sh` and
`inject.py` of `../translation-776/`. Give `run.sh` the release 1.21.4 (protocol 769) or 1.21.5
(protocol 770). Each line `OUT` below is an output directory.

    MINECRAFT_EULA=true ../translation-776/run.sh RELEASE COMMANDS OUT [ACTIONS]

Each `-769` file is for 1.21.4, and each `-770` file is for 1.21.5. A file with no suffix serves both.
Set `BOT_PORT`, `TEE_PORT` and `INJECT_PORT` to free ports.

## Runs

| Experiment | Commands | Actions | Environment and notes |
| - | - | - | - |
| Base capture | `../translation-772/commands-772.txt` | `../translation-772/actions-772.txt` | both releases, `BOT_SECONDS=40` |
| Packet sweep 1 | `../translation-772/commands-y.txt` | none | both releases, `BOT_SECONDS=20` |
| Packet sweep 2 | `../translation-772/commands-z.txt` | `../translation-772/actions-z.txt` | both releases, `BOT_SECONDS=20` |
| Packet sweep 3 | `../translation-772/commands-w.txt` | `../translation-772/actions-w.txt` | both releases, `OBSERVER=30` |
| Packet sweep 4 | `../translation-772/commands-v.txt` | `../translation-772/actions-v.txt` | both releases, `BOT_SECONDS=20` |
| Summon sweep | `../translation-776/commands-summon-all.txt` | none | both releases, `BOT_SECONDS=60` |
| Summon values | `commands-summon-values-769.txt`, `commands-summon-values-770.txt` | none | `BOT_SECONDS=40` |
| Variants run | `commands-variants.txt` | none | both releases, `BOT_SECONDS=10` |
| Component sweep | `commands-components-769.txt`, `commands-components-770.txt` | none | `BOT_SECONDS=45` |
| Value capture | `commands-t-769.txt`, `commands-t-770.txt` | `actions-t-769.txt`, `actions-t-770.txt` | `BOT_SECONDS=32 PROPERTIES=../translation-772/minecart.properties` |
| Click run | `commands-click.txt` | `actions-click-769.txt`, `actions-click-770.txt` | `BOT_SECONDS=32` |
| Nested stack | `commands-nested.txt` | `actions-nested-770.txt` | 1.21.5, `BOT_SECONDS=18` |
| Client injection, page | `../translation-772/commands-client-t.txt` | none | 1.21.4, `NO_TEE=1 CLIENT_INPUT=../translation-772/client-input-t.txt INJECTOR=../translation-772/inject-log.py INJECT=inject-page.txt` |
| Client injection, type | as above | none | as above, with `INJECT=inject-type.txt` |

The pages, the wolf variant and the other frames of the injections come from `forms.py`:

    python3 -I forms.py page > inject-page.txt
    python3 -I forms.py type > inject-type.txt

## Readers

`wire.py` reads each clientbound PLAY packet of a capture with the layouts of the specification. It
stops with an error on a byte that it does not expect. With packet names, it prints these packets.
`SECTIONS` is the number of sections of a chunk: 24 in the overworld, and 16 in the other dimensions.

    python3 -I wire.py 769 OUT/session.cap [PACKET_NAME ...]

`entities.py` compares the spawns and the entity data of two captures by entity type.

    python3 -I entities.py OUT_769/session.cap OUT_770/session.cap
