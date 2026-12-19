# Capture fixtures

`772-items.cap`, `776-items.cap`, `777-items.cap` and `778-items.cap` are trimmed copies of four recorded sessions. In each session,
a vanilla client connects to a vanilla server of the same release, in offline mode, with the
compression threshold 256. The raw frame tee of `tools/mcrs_minecraft_client_recorder` recorded
them. The format is the format of `tools/mcrs_minecraft_client_recorder/recordings/sessions/README.md`.

| File | Release | Protocol | Server jar SHA-1 | Client jar SHA-1 | Session SHA-1 |
| - | - | - | - | - | - |
| `772-items.cap` | 1.21.8 | 772 | 6bce4ef400e4efaa63a13d5e6f6b500be969ef81 | a19d9badbea944a4369fd0059e53bf7286597576 | 2bd87ecef2e1f279e8762bb77d183ce6f390591d |
| `776-items.cap` | 26.2 | 776 | 823e2250d24b3ddac457a60c92a6a941943fcd6a | 2dc72797acbc1b63fc16a11c4ac393605f453754 | 7dd182b0585194d696c4e43cb0fb21afc213817a |
| `777-items.cap` | 26.3 | 777 | 33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c | e877b6a07acd633fb3bb475002175cec036e7b87 | e385e56c11ebcbe597cec7701919494cb8d67dfd |
| `778-items.cap` | 26.4 | 778 | 61082a6d523bb729ae1e775a0c3c74bdee576c27 | 4c2bf9e253762186ec9d85a4583ace96caa2a82e | f659f6415cdac2089a9e4254edad0d01699082f4 |

## Session

The server seed is 42, the view distance is 6 and the client name is `Recorder`. After the player
joins, the server console gets these commands: `op Recorder` and `gamemode survival Recorder`; a
double chest filled with `item replace block`, one item for each slot; the same items through
`give Recorder`; armor and the off hand through `item replace entity`; an armor stand with items;
an item frame and a glow item frame with items; a dropped item entity; an item display; and a
villager with a trade. Each item has one or more data components. The server log shows no
command error.

The input agent opens the inventory at the client tick 10 and closes it at 50. It holds `use` at
tick 70 to open the chest, clicks the slots 5 and 40 at 120 and 130, closes the screen at 160 and
leaves at 200. The 772 session has its own input script: it clicks slot 5 of the chest five times and slot 6 once, and opens the merchant screen of the villager at tick 230.

## Trim

The trim keeps the order of the records and changes no byte of a record. It keeps each PLAY
record of these packets: `container_set_content`, `container_set_slot`, `set_cursor_item`,
`set_player_inventory`, `set_equipment`, `set_entity_data`, `container_click`,
`recipe_book_add`, `update_recipes` and `update_advancements`.

| File | Records of the session | Records kept | Bytes |
| - | - | - | - |
| `772-items.cap` | 25565 | 409 | 45159 |
| `776-items.cap` | 111529 | 3419 | 103287 |
| `777-items.cap` | 147792 | 2865 | 108873 |
| `778-items.cap` | 116501 | 1509 | 66671 |

The 776 trim keeps no `recipe_book_add` and no `update_advancements`. The packet layouts of 26.2 differ from the layouts of the tables that the test uses: the tag slot display and the advancement display have other fields (TR776-SUB-010, TR776-PLAY-010).

## Components

The test expects each component type of the commands at the top level of a stack, except a type
whose value is the default of its item. A stack patch has no entry for such a value. These types
are `max_stack_size` of the sword in both sessions, `pot_decorations` of the decorated pot in the 772 session, and `instrument` of the goat horn and
`jukebox_playable` of the music disc in the 778 session.

The 777 session uses the item list of the 772 session with two edits: `map_color` is removed from the filled map, and `pot_decorations` is a map. The test expects the types of the 772 session, except `map_color`, `instrument` and `jukebox_playable`.

The 776 session uses the item list of the 777 session with these edits: `pot_decorations` is a list of four item ids, and seven lines are added. They give a direct instrument, a direct trim material with an override map, a consumable and a totem with a `teleport_randomly` effect, a `can_break` and a `can_place_on` with a potion contents predicate, and a filled map with `map_color` 255. The test expects the types of the 777 session and `instrument`, `map_color` and `pot_decorations`.
