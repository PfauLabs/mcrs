# mcrs_minecraft_probe

The probe runs one scenario file against a server and writes a trace. A scenario is an experiment
of a specification under `docs/spec/`, written as steps of scripted clients. A trace holds what
each client observes at each step. The clients connect over TCP in offline mode, so an mcrs server
under test starts with `MCRS_ONLINE_MODE=off`.

The library has the scenario type, the trace type, the trait `Host` and the driver `run`. The
driver takes the scenario, the socket address of the server, the quiet window and the host. The
host reads the player ban file, reads a saved player file and restarts the server. A host can
also report when the server completes the command line of a player. The driver does
not start a server, and it does not apply the `target` part of the scenario. The host of the
server does that before it calls the driver.

The binary is the host for the vanilla dedicated server. It starts the server on a new flat world
in an empty directory. It writes the operators of the scenario to `ops.json` and the bans to
`banned-players.json` before the start. It reads a player file from `world/players/data`.

## Scenario

A scenario is a JSON file in `scenarios/`.

| Field | Content |
|-------|---------|
| `target.operators` | the names of the players that are operators |
| `target.operator_levels` | optional map of operator name to permission level `1..=4` (default `4`) |
| `target.banned_players` | the content of the player ban file at the start |
| `observe.inventory` | `true` records the menu packets of each step; the default is `false` |
| `observe.sound` | `true` records the sound packets of each step; the default is `false` |
| `observe.commands` | a list of command names; each step records, for each `commands` packet, the subtree of each named literal child of the root; the default is the empty list |
| `observe.swing` | `true` records the `swing_animation` packets of each step; the default is `false` |
| `observe.animate` | `true` records the `animate` packets of each step; the default is `false` |
| `observe.packet_order` | `true` allows steps with `packet_order: true` to record tracked packet arrival order; the default is `false` |
| `observe.chat` | `true` records system chat messages received by non-sender clients during `command` steps; the default is `false` |
| `resource_packs` | optional map of client name to the answer of that client to each pack that the server offers, in the configuration and in the game: `load`, `decline`, `fail` or `silent`; a client with no entry is `silent` |
| `steps` | the steps, each with an `id`, one action, and optional fields (`packet_order`, `replies_as_json`, `deviation`, `read_player_bans`, `read_player_file`) |

| Action | Effect |
|--------|--------|
| `"join": "<name>"` | a new client logs in with this name |
| `"join_deferred": "<name>"` | a new client logs in with this name without sending `player_loaded` |
| `"send_loaded": "<name>"` | the client sends `player_loaded` |
| `"sync_position": "<name>"` | the client sends `move_player_pos_rot` for its last accepted teleport pose |
| `"leave": "<name>"` | the client closes its connection |
| `"command": { "client": "<name>", "line": "<command>" }` | the client sends a chat command, without the slash |
| `"suggest": { "client": "<name>", "line": "<command>" }` | the client requests command suggestions for the text up to the cursor |
| `"client_main_arm": { "client": "<name>", "arm": "left" \| "right" }` | the client sends `client_information` with the named main arm |
| `"punch_extra_byte": { "client": "<name>" }` | the client sends `punch` with one extra trailing byte |
| `"console": { "lines": ["<command>", ...] }` | the host runs the commands on the server console, in order, without the slash; the step records the replies that the server printed |
| `"click": { "client", "slot", "button", "mode", "container", "state_id_offset", "changed_slots", "carried" }` | the client sends a container click |
| `"close": { "client", "container" }` | the client sends a container close |
| `"select_slot": { "client", "slot" }` | the client sends the selected hotbar slot; the value goes on the wire as it is, so 9 and -1 are possible |
| `"player_action": { "client", "status", "position", "face" }` | the client sends a player action with optional `position` (default `[0, 0, 0]`) and `face` (default `down`), sequence `0` |
| `"creative_slot": { "client", "slot", "stack" }` | the client sets a slot in creative mode; the count can be more than 64 |
| `"use_block": { "client", "position": [x, y, z] }` | the client uses the main hand on the top face of the block, with the cursor at the centre of the face |
| `"punch": { "client": "<name>" }` | the client sends `punch` |
| `"punch_burst": { "client": "<name>", "count": <n> }` | the client sends `count` `punch` packets without delay |
| `"use_item": { "client", "hand", "sequence" }` | the client sends `use_item` for `main` or `off` hand |
| `"use_item_on": { "client", "hand", "position": [x, y, z], "face", "sequence" }` | the client sends `use_item_on` at the block position and face |
| `"attack": { "client", "target" }` | the client sends `attack` against the nearest tracked entity matching `target` |
| `"interact": { "client", "target", "hand", "secondary" }` | the client sends `interact` against `target`; optional `secondary` defaults to `false` |
| `"wait": { "ms": <n> }` | the driver waits `ms` milliseconds and settles events |
| `"await_packet": { "client": "<name>", "packet": { "swing": { "subject": "<name>" } } }` | waits up to ten seconds for a matching packet received since the step began. A swing predicate requires `observe.swing`. Other predicates are `add_entity` and `remove_entity` with `subject`, `block_ack` with `sequence`, and `player_position` with `block_center: [x, y, z]` |
| `"advance_ticks": { "ticks": <n> }` | within five seconds verifies the server is frozen, steps the world by `n` ticks, and waits until the reported game time advances by exactly `n`. With zero ticks, it checks that world time holds |
| `"await_player_ticks": { "client": "<name>", "ticks": <n> }` | waits up to 30 seconds for the player's timed Luck effect to decrease by at least `n` ticks. Give the player Luck beforehand and allow enough duration for both samples |
| `"sequence": { "steps": [...] }` | runs inner `send_loaded`, `sync_position`, `click`, `close`, `select_slot`, `player_action`, `creative_slot`, `use_block`, `punch`, `punch_burst`, `use_item`, `use_item_on`, `attack`, `interact`, `client_main_arm`, `punch_extra_byte`, `console`, `wait`, `await_packet`, `advance_ticks`, and `await_player_ticks` in order, then settles events once at the end |
| `"restart_server": {}` | the driver closes the connection of each client; then the host stops the server, which saves the world, and starts it again on the same world and port. A later step of such a client needs a new `join` |

A click has these fields:

- `mode` is the click kind: `pickup`, `quick_move`, `swap`, `clone`, `throw`, `quick_craft` or
  `pickup_all`. The packet type has no field for a kind outside this list.
- `container` is optional. The default is the container of the last `open_screen` that the client
  got. After a close in one of the two directions, the default is 0.
- Each menu has its own state id: the inventory menu (container 0) and the open container. The
  client sends the last state id that it got for the container of the click, plus
  `state_id_offset`. For a container that is not open, the state id is 0. The default offset is 0.
- `changed_slots` is a list of `{ "slot", "stack" }`, and `carried` is a stack. They are the
  prediction of the scenario. The defaults are no changed slots and no carried stack.

A stack in a scenario is `null` or `{ "item": "<name>", "count": <n> }`, with no components.
A close without `container` uses the same default as a click.
A click and a close need `observe.inventory`. A scenario with a click or a close and without it
does not load.

The status of a player action is one of `start_destroy_block`, `change_destroy_direction`,
`abort_destroy_block`, `stop_destroy_block`, `drop_all_items`, `drop_item`, `release_use_item`,
`swap_item_with_offhand` or `stab`.

The probe does not respawn a client, and it records no health packet and no combat packet. Thus a
scenario must prevent the death of its players, for example with `difficulty peaceful` as its
first command.

The answer `load` sends `accepted`, `downloaded` and `successfully_loaded`. The answer `decline` sends
`declined`. The answer `fail` sends `accepted` and `failed_download`. The probe never downloads a pack.
A server waits in the configuration for the answer to an offer, so the `join` of a `silent` client
fails after 60 seconds.

A step with `"read_player_bans": true` adds the player ban file after the step to the trace.
A step with `"read_player_file": { "client": "<name>", "fields": [...] }` adds the named top-level
fields of the saved player file after the step to the trace. The harness does not save the world.
Put a `save-all flush` command in the step.

A `command` step with `"replies_as_json": true` writes each reply as its JSON text, a string, in
`reply_json`, and its `replies` list is empty. Use it for a reply that is more than 64 JSON levels
deep, for example a text with 100 levels of `extra`. Most JSON readers stop at 128 levels, and a
reply as a string keeps the trace inside that limit. The string is the exact JSON of the reply.

A step with `"deviation": "<rule id>"` names an intentional deviation of a specification. The
driver copies the field into the trace. The trace still holds the result of the reference. mcrs
gives the result of the named rule at that step, so do not compare the step with the trace.

With `observe.inventory`, `observe.swing`, `observe.animate` or `observe.packet_order`, each client answers a position sync with an accept and the end of a chunk batch with a receipt. With `join`, each client sends `player_loaded` once after login. `join_deferred` waits for an explicit `send_loaded` step. Scenarios with `attack`, `interact`, or `use_item` acknowledge `player_position` so target lookups and item use have the current position or look. Chunk receipts, automatic `player_loaded`, and the `sync_position` action still require an observation flag from the first sentence.

Use long lower-case names that no account holds. The vanilla server asks the account service for
a name that is not online.

## Trace

A trace is a JSON file in `traces/`. The types in `mcrs_minecraft_probe_trace` define its fields.
Its header has the name and the protocol number of the game version. Each step has one result:

| Result | Content |
|--------|---------|
| `joined` | the client is in the game state |
| `refused` | the connection state (`login`, `configuration` or `play`) and the reason; the reason is `null` when the server closes the connection without a disconnect packet |
| `left` | no content |
| `command` | `replies`: the system chat messages that the sender gets; `reply_json`: the same messages as JSON text when the step has `replies_as_json`; `chat`: optional non-sender chat when `observe.chat` is `true`, grouped by client; `disconnects` |
| `suggestions` | the suggestion range and the candidate strings that the client gets |
| `sent` | `disconnects`, and `console_output` for `console` steps inside a `sequence`; the result of a step that sends a game packet |
| `console` | `output`: the replies that the server printed, in order, without the log prefix; `chat`: the system chat that the clients received, grouped by client in order of arrival |
| `restarted` | no content |

Each `observe.*` flag of the scenario adds one list to every step: `inventory`, `sound`,
`commands`, `swing`, `animate` and `packet_order`. Each entry names its `client` and holds the
fields of the packet. A stack is `null` or `{ "item", "count",
"components" }`; `components` lists the names of the added and the removed component types, never
their values. The seed of a sound is random in each run. A packet with an inline sound event stops
the run with an error.

The trace groups the entries of each such list, the `chat` of a `command` or a `console` step,
and the `disconnects` of a step, by client. The clients come in the order of their first `join` or `join_deferred` step in
the scenario. The entries of one client keep their order of arrival. Thus two recordings of a
scenario do not differ in the order of the packets of separate clients.

`await_packet`, `advance_ticks` and `await_player_ticks` add a checkpoint to the step, in action
order. A packet that a checkpoint skips stays available to later checkpoints of the step. A failed
checkpoint stops the recording. A step with `read_player_file` has `player_file`: each named field
as SNBT text, `null` when the file lacks it.

The trace has no times and no entity ids. A text component keeps its structure. In a disconnect
reason that starts with `Internal Exception: `, the probe replaces the qualified exception class
names with `<decode error>` and removes the class name in parentheses after the packet id. Without
`observe.chat`, the trace holds only the chat of the sender of a `command` step and the chat of a
`console` step. It never holds the chat of a `join` or a `leave` step.

A step is complete when no client gets a chat message, a menu packet, a disconnect or a close
for the quiet window. The caller of the driver gives the quiet window; the binary uses 1 second.
A command and a leave wait at most 10 seconds for the first of these. A host that reports the
completion of a command line ends that wait: the command step then waits only for the quiet
window. The vanilla host does not report it. A step that sends a game
packet, and a join with `observe.inventory`, wait at most 2 seconds. When the connection of the
sender of a game packet closes without a disconnect packet, the run stops with an error.

A console step waits for the quiet window after the last reply, so that the clients get the packets
of the commands. It does not respawn a client: a player that a command kills stays on the respawn
screen.

## Known differences

The file `traces/<scenario>.mcrs.json` lists the steps where the mcrs server does not give the
result of the trace. It has two lists:

- `differences`: each entry has the fields of a trace step with the result of mcrs, and a
  `reason`. A test of the mcrs server compares the step with its entry. An entry can also have an
  `action`, in the form of a scenario step. The mcrs run then sends this action instead of the
  action of the scenario. Use an `action` only when the step uses a subsystem that mcrs does not
  have to set up or to observe a result, and mcrs can show the result without it. The `reason`
  names that subsystem.
- `skipped`: each entry has the `id` of a step, the subsystem that the step needs in `missing`,
  and a `reason`. The mcrs run does not send the step, and the test does not compare it. Skip a
  step only when its result needs a subsystem that mcrs does not have.

The test compares each other step with the trace. Remove or change an entry when the result of
mcrs changes.

The test does not compare `node_count` and the `index` of a node in `command_trees`. The count
depends on the full set of commands, not on the observed subtree. The numbers of the nodes are
unspecified (`commands-packet.md`, CMDP-TREE-003). The test compares a `redirect` to an observed
node as the path of names from the root to that node. It compares any other `redirect` as a
number.

A step with `deviation` in the trace differs on purpose (see "Scenario"). Its entry in this file
holds the result of mcrs when an mcrs server runs the scenario.

## Compare two traces

The subcommand `compare` compares two traces with the rules of the test:

```sh
cargo run -p mcrs_minecraft_probe -- compare <vanilla.json> <mcrs.json> [known.mcrs.json]
```

The second trace takes the place of the mcrs result. When you give a file of known differences, the
subcommand uses its entries as the test does. The subcommand prints each difference and exits with
status 1. It exits with status 0 when the traces agree. To check that a recording is stable, record
the scenario twice and compare the two traces.

To check an entry with an `action` against the game, record the scenario with the file of known
differences as a fourth argument. The run then skips and replaces the steps as the mcrs run does:

```sh
cargo run -p mcrs_minecraft_probe -- <server.jar> <scenario.json> <trace.json> <known.mcrs.json>
```

Then compare the vanilla trace and this trace with the file of known differences. A replaced step
that differs shows where the game and mcrs give a different result for the same action.

## Record a trace

You need Java 25 or later and `jq`.

1. Read https://aka.ms/MinecraftEULA.
2. Run the script with the name of the scenario:

   ```sh
   MINECRAFT_EULA=true tools/mcrs_minecraft_probe/record.sh bans
   ```

   The script downloads and verifies the server jar, runs the scenario and writes
   `traces/<scenario>.json`.
3. Run the script again. Make sure that `git diff` shows no change in the trace. A trace with
   `observe.sound` differs in the seeds and in the player identifiers of the text components.
4. Commit the trace.

After an update of the game version, record each trace again.
