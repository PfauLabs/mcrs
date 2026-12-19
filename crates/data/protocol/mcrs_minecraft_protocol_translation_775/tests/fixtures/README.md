# Capture fixtures

`776.cap` and `775.cap` are trimmed copies of two recorded sessions. In each session, the bot of
`tools/vanilla-server/experiments/translation-776/run.sh` joins a vanilla server in offline mode,
with no compression. The bot answers `select_known_packs` with no pack, so each registry entry has
its body.

| File | Release | Protocol | Server jar SHA-1 |
| - | - | - | - |
| `776.cap` | 26.2 | 776 | 823e2250d24b3ddac457a60c92a6a941943fcd6a |
| `775.cap` | 26.1.2 | 775 | 97ccd4c0ed3f81bbb7bfacddd1090b0c56f9bc51 |

The command is `MINECRAFT_EULA=true BOT_SECONDS=4 run.sh RELEASE COMMANDS OUT_DIR`. The commands
file holds the one line `JOIN`.

## Format

As `tools/mcrs_minecraft_client_recorder/recordings/sessions/README.md` states.

## Trim

The trim keeps each clientbound record of the login state and of the configuration state, in its
order, and changes no byte of a record. It drops each other record.

| File | Records of the session | Records kept | Bytes |
| - | - | - | - |
| `776.cap` | 207 | 35 | 157696 |
| `775.cap` | 226 | 34 | 140881 |

## Serverbound fixture

`775.serverbound.cap` holds serverbound records of the PLAY state of a session of release 26.1.2
(protocol 775), in the same format. A vanilla client connected to a vanilla server of the same
release, in offline mode, with the compression threshold 256, through the raw frame tee of
`tools/mcrs_minecraft_client_recorder`.

The command is `MINECRAFT_EULA=true CLIENT_INPUT=$PWD/client-input-sb.txt COMPRESSION=256
../translation-776/run.sh 26.1.2 ../translation-776/client-commands.txt OUT_DIR` in
`tools/vanilla-server/experiments/translation-775`. The input is `client-input.txt` without its
last line, and then two clicks in the survival inventory with a sword in slot 36. The session has
a spectator attack at a pig and at the air.

The trim keeps the first 32 serverbound PLAY records of each packet id, in their order, and
changes no byte of a record. The file has 307 records and 9748 bytes.

## Play fixture

`776-play.cap` is a trimmed copy of one recorded 26.2 session with the same bot. It keeps the
first `login` of the play state, four `level_chunk_with_light` packets (one with three block entities, three with none), and
the first two packets of each of `level_event`, `block_update` and `section_blocks_update`.

| File | Records of the session | Records kept | Bytes |
| - | - | - | - |
| `776-play.cap` | one 26.2 session | 11 | 117398 |

## Clientbound play fixture

`776-play-clientbound.cap` is a trimmed copy of two recorded sessions of the 26.2 server, with
the server jar of `776.cap`. The bot of `tools/vanilla-server/experiments/translation-776/run.sh` records each
session. The commands files are in `tools/vanilla-server/experiments/translation-775/`.

| Session | Commands file | Records of the session |
| - | - | - |
| sulfur | `commands-sulfur-776.txt` | 5293 |
| particles | `commands-particles-776.txt` | 216 |

The trim keeps the clientbound records of the play state, sulfur first, in their order, and changes
no byte of a record. It keeps the first 32 records of each packet. It drops each
`level_chunk_with_light`, `light_update` and `chunks_biomes` record. The file has 430 records and
25184 bytes.

## Item captures

`776-items.cap` and `775-items.cap` are trimmed copies of two recorded item sessions. In each
session, a vanilla client joins a vanilla server of the same release. The console gives items with
many data components, fills a chest, equips an armor stand and spawns a villager with a trade.

| File | Release | Protocol | Server jar SHA-1 | Client jar SHA-1 | Session SHA-1 |
| - | - | - | - | - | - |
| `776-items.cap` | 26.2 | 776 | 823e2250d24b3ddac457a60c92a6a941943fcd6a | 2dc72797acbc1b63fc16a11c4ac393605f453754 | 7dd182b0585194d696c4e43cb0fb21afc213817a |
| `775-items.cap` | 26.1.2 | 775 | 97ccd4c0ed3f81bbb7bfacddd1090b0c56f9bc51 | 4e618f09a0c649dde3fdf829df443ce0b8831e65 | 8c8a022aae3172324f0e3f3126707b3403c6f2c1 |

The trim keeps the order of the records and changes no byte of a record. It keeps each PLAY record
of these clientbound packets: `set_cursor_item`, `set_player_inventory`, `set_equipment`,
`container_set_content`, `container_set_slot`, `merchant_offers`, `update_recipes`,
`recipe_book_add`, `place_ghost_recipe` and `update_advancements`. It also keeps each PLAY record of
the serverbound `set_creative_mode_slot`. It drops each other record.

| File | Records of the session | Records kept | Bytes |
| - | - | - | - |
| `776-items.cap` | 111529 | 148 | 24585 |
| `775-items.cap` | 123111 | 196 | 30387 |
