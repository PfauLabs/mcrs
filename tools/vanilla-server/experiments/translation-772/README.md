# translation-772

Inputs for the experiments of `docs/spec/translation-772.md`. The runs use `../bot.py`, and `run.sh`,
`decode.py` and `inject.py` of `../translation-776/`. Give `run.sh` the release 1.21.8 (protocol 772) or
1.21.10 (protocol 773). Each line `OUT` below is an output directory.

    MINECRAFT_EULA=true ../translation-776/run.sh RELEASE COMMANDS OUT [ACTIONS]

Each `-772` file is for 1.21.8, and each `-773` file is for 1.21.10. A file with no suffix serves both.
The actions of the bot name no entity id, except where the text says so.

## Runs

| Experiment | Commands | Actions | Environment and notes |
| - | - | - | - |
| Server capture | `commands-772.txt`, `commands-773.txt` | `actions-772.txt`, `actions-773.txt` | `BOT_SECONDS=40` |
| Shoulders | `commands-b-772.txt`, `commands-b-773.txt` | `actions-b-772.txt`, `actions-773.txt` | `PLAYERDATA=pd-772.dat` or `pd-773.dat` |
| Debug sample | `commands-b-772.txt`, `commands-b-773.txt` | `actions-b-772.txt`, `actions-773.txt` | `BOT_SECONDS=160` |
| Code of conduct | `commands-coc.txt` | none | 1.21.10, `COC=coc.txt PROPERTIES=coc.properties`, `BOT_SECONDS=20`; add `--no-accept` for the run with no answer |
| Summon sweep | `../translation-776/commands-summon-all.txt`, `commands-ser.txt`, `commands-ser2.txt`, `commands-ser2b.txt` | none | `BOT_SECONDS=60` |
| Pack load | `commands-pack.txt` | none | `DATAPACK=packs/<name>/pack`, no `JOIN` line, read `server/server.log` |
| Client join | `commands-client.txt` | none | 1.21.8, `CLIENT_INPUT=client-input-772.txt DATAPACK=packs/client-772/pack` |
| Dig | `commands-dig2-772.txt`, `commands-dig2-773.txt` | `actions-dig2.txt`, `actions-dig3.txt` | `BOT_SECONDS=35` |
| Dig, tools | `commands-dig.txt` | `actions-dig.txt` | `BOT_SECONDS=25` |
| Survival run | `commands-x-772.txt`, `commands-x-773.txt` | `actions-x.txt` | `PLAYERDATA` as in the shoulders run |
| Item patch | `commands-item.txt` | none | 1.21.8, `VANILLA_CLIENT_NAME=spec772 CLIENT_INPUT=client-input-item.txt INJECT=inject-item.txt` |
| Packet sweep 1 | `commands-y.txt` | none | `BOT_SECONDS=20` |
| Packet sweep 2 | `commands-z.txt` | `actions-z.txt` | `BOT_SECONDS=20` |
| Packet sweep 3 | `commands-w.txt` | `actions-w.txt` | `OBSERVER=30`, the second bot is `Obs` |
| Packet sweep 4 | `commands-v.txt` | `actions-v.txt` | `BOT_SECONDS=20` |
| Second packet sweep | `commands-t.txt` | `actions-t-772.txt`, `actions-t-773.txt` | `BOT_SECONDS=28 PROPERTIES=minecart.properties` |
| Client injection | `commands-client-t.txt` | none | `NO_TEE=1 CLIENT_INPUT=client-input-t.txt INJECT=inject-t.txt INJECTOR=inject-log.py` |
| Client injection, control | `commands-client-t.txt` | none | as the client injection, with `INJECT=inject-t-bad.txt` |
| Client injection, chat deletion | `commands-client-t.txt` | none | as the client injection, with `INJECT=inject-d.txt` |
| Predicate form | `commands-predicate.txt` | none | both releases, `BOT_SECONDS=12` |
| Team capture | `commands-team.txt` | none | 1.21.8, `BOT_SECONDS=8` |
| Team injection | `commands-client-t.txt` | none | 1.21.8, `NO_TEE=1 CLIENT_INPUT=$PWD/client-input-team.txt INJECT=$PWD/inject-team.txt INJECTOR=$PWD/inject-log.py` |
| Unknown keys | `commands-client-t.txt` | none | as the team injection, with `INJECT=$PWD/inject-unknown.txt`; the control has `INJECT=$PWD/inject-unknown-control.txt` |
| Component forms | `commands-components.txt` | none | both releases, `BOT_SECONDS=75` |
| Component sweep | `commands-component-sweep.txt` | none | both releases, `BOT_SECONDS=340` |
| Component sweep, second part | `commands-component-sweep-2.txt` | none | both releases, `BOT_SECONDS=45` |
| Lock injection | `commands-client-t.txt` | none | as the team injection, with `INJECT=$PWD/inject-lock.txt`; the control has `INJECT=$PWD/inject-lock-control.txt` |
| Hover injection | `../translation-775/commands-hover-client.txt` | none | 1.21.8, `NO_TEE=1 CLIENT_SECONDS=150 CLIENT_INPUT=$PWD/client-input-hover.txt`, one run with `INJECT=$PWD/inject-hover-type.txt` and one with `INJECT=$PWD/inject-hover-key.txt` |
| UUID form | `commands-uuid.txt` | none | both releases, `BOT_SECONDS=10` |
| Value forms | `commands-client-t.txt` | none | as the team injection, with `INJECT=$PWD/inject-forms.txt` |
| Lock tag | `commands-client-t.txt` | none | as the team injection, with `INJECT=$PWD/inject-lock-tag.txt` |
| Saved components | `commands-client-t.txt` | none | as the team injection, with `INJECT=$PWD/inject-saved.txt`; one more run with each of `inject-uuid-short.txt`, `inject-decoration-key.txt`, `inject-debug-key.txt` and `inject-debug-property.txt` |

`minecart.properties` turns on the experimental pack `minecart_improvements`. The action files of
the second packet sweep differ only in the entity type ids of the villager, the horse and the boat.

`inject-log.py` is `inject.py` of `../translation-776/` with three changes. It logs each serverbound
play packet with its body, except movement, `keep_alive` and other periodic packets. It does not
send `pong`, `cookie_response`, `resource_pack` and `configuration_acknowledged` to the server. After
it injects `start_configuration`, it sends no further clientbound packet. The client chats the
markers `c1` to `c12` of `client-input-t.txt` one second apart. The ports must be free, for example
`BOT_PORT=25810 INJECT_PORT=25811`.

`inject-team.txt` sends a creation of the team `mcrs.npc` at the markers `c1` and `c2`, each one
followed by a `ping`. The client passes when it answers both pings and stays in the session.

`inject-unknown.txt` sends a `player_info_remove` with an unknown UUID at `c1`, and a slot with an
item key of 1.21.10 in a block predicate at `c2`, each one followed by a `ping`.

`inject-hover-type.txt` and `inject-hover-key.txt` come from `../translation-775/hover.py`. At
`ok`, each sends a `system_chat` with a `show_item` hover of a stone, and of a stone with
`minecraft:unbreakable`. At `bad`, the first sends a stone with `minecraft:max_stack_size` as an
empty compound, and the second a stone with the component type `minecraft:no_such_type`. The
client passes a frame when it sends the next marker. The client writes the report of a close to
`debug/disconnect-*-client.txt` in its game folder.

`frames.py` writes the files of the saved components run and of the lock injection of
`../translation-773/`. Each argument is `MARKER,KIND,VALUE`. `KIND` is `ping`, `show_entity`, or the
name of a component type for a slot of a stone. The output goes to the file of the run, for example:

    python3 -I frames.py c1,ping,1 "c2,debug_stick_state,minecraft:stone=axis" c2,ping,2 c3,ping,3

`inject-lock.txt` sends at `c1` a slot with a stone whose `minecraft:lock` holds the item key
`minecraft:copper_nugget`, then a `ping`. The control has `minecraft:iron_nugget`.

`commands-component-sweep.txt` gives one stone for each component type that has a sample in
`docs/spec/fixtures/item-component-samples.json`. Before each give, the console clears the
inventory and says `sweep <type>`, so the server log marks the type of each slot.
`commands-component-sweep-2.txt` does the same with a valid value for each sample that both
releases reject, and for the types with no sample.

The experiment "Reports" runs the data generator of the server jar of each release with
`--reports`. Its output is not in the repository.

`commands-b-*.txt` summons the arrows of the shoulders run, and `data get` reads both shoulders. The
bot of the shoulders run is the player `Bot`, so `pd-*.dat` is stored under its offline UUID.

## Packs

`packs/<name>/pack` is a data pack. `packs/directsound-772`, `refsound-772`, `extra-772`,
`tagref-772`, `target-772` and `target-773` are the packs 3, 2, 1, 5 and 4 (for 1.21.8 and for
1.21.10) of the experiment "Pack load". `packs/client-772` has the packs 3 and 5, and the block tag
`minecraft:lightning_rods`.

    MINECRAFT_EULA=true ../translation-776/run.sh 1.21.8 commands-pack.txt OUT

with `DATAPACK=$PWD/packs/target-772/pack`. The server log gives the data pack error, or the line
that lists the pack.

## Analysis scripts

Each script takes the path of `../translation-776/decode.py` as `DECODE_PY` and the repository
root as `ROOT`. `PROTOCOL` is 772 or 773.

    python3 -I chat.py DECODE_PY ROOT PROTOCOL CAP NAME
    python3 -I chunks.py DECODE_PY ROOT CAP_772 CAP_773
    python3 -I sections.py DECODE_PY ROOT CAP_772 CAP_773
    python3 -I ents.py DECODE_PY ROOT PROTOCOL CAP [TYPE...]
    python3 -I sers.py DECODE_PY ROOT CAP_772 CAP_773 [CAP_772 CAP_773]...
    python3 -I vel.py DECODE_PY ROOT PROTOCOL CAP
    python3 -I playerdata.py DATA_VERSION OUT

- `chat.py` decodes the NBT text of each packet `NAME`.
- `chunks.py` compares the first chunk packets of both captures. `sections.py` decodes the sections and
  compares the states, the biomes and the tails.
- `ents.py` lists `add_entity` and `set_entity_data` by entity type.
- `sers.py` gives the serializer of each entity type and index in both captures.
- `vel.py` decodes the velocity of each arrow and snowball in `add_entity`.
- `playerdata.py` writes the player file of the shoulders run. `pd-772.dat` and `pd-773.dat` are its
  output for the data versions of the two releases.

For the report `chunks` of `decode.py`, the section header has 2 bytes for protocols up to 774.

## Block facts

    MINECRAFT_EULA=true ../../../vanilla-oracle/older-release/run.sh 26.1.2 block_facts \
        $PWD/block-facts-772.txt OUT

Each odd line of `block-facts-772.txt` is one state of a 773 block. The next line is the state of its
substitute. Compare the two output lines of each pair, without the first word of each line.
