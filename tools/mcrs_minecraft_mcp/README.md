# mcrs_minecraft_mcp

An MCP server (stdio) and a command line that build, start, wait on and stop the mcrs
server, the pinned vanilla server and the mcrs client. An agent waits for a log line,
never for a time.

## Use

- Build: `cargo build -p mcrs_minecraft_mcp`. The binary is `target/debug/mcrs_minecraft_mcp`.
- MCP: the project `.mcp.json` registers it as `mcrs`. For another checkout, run
  `claude mcp add mcrs --scope user -- <path>/target/debug/mcrs_minecraft_mcp`, then start a new session.
- Command line: `mcrs_minecraft_mcp <tool> '<json arguments>'`; `mcrs_minecraft_mcp help` lists the tools.
  The result goes to stdout; an error goes to stderr with exit code 1. The single quotes are for a
  Unix shell. The Windows Command Prompt needs `mcrs_minecraft_mcp stop "{\"id\":\"all\"}"`.

Each handle belongs to a session. A command-line call takes its session from
`mcrs_minecraft_mcp --session <name> <tool> '<json>'`, else from `MCRS_MCP_SESSION`, else it
uses the current directory. The working directory of an agent is its worktree, and it does not
change between two Bash calls. An MCP server is one session. `stop` refuses a handle of another
session unless `"force":true`.

Every tool that touches a checkout takes `workdir`, the absolute path of the worktree.
The default is the directory where the binary started.

A server listens on 127.0.0.1 only, because it does not check accounts. To let another machine join,
pass `"env":{"MCRS_BIND_ADDRESS":"0.0.0.0"}` to `server_start`. This does not apply to `kind=vanilla`.

## Tools

`mcrs_minecraft_mcp help` lists the tools and what each one does. An MCP client reads their
arguments from the tool list.

Both start tools take `env`, extra `MCRS_*` variables, for example `{"MCRS_VIEW":"8"}`.
Each handle gets a free port and its own run directory under `$TMPDIR/mcrs_minecraft_mcp/<id>`.
The client gets its own game directory there, so two runs do not share options or a port.
`list` drops a handle whose process is gone. The log stays in the run directory, and `logs` reads it
also after the handle is gone.

Typical run: `build`, `server_start`, `wait server_ready`, `client_start`, `wait world_ready`,
`wait on_ground`, set up with `command`, act with `client_input`, read with `client_state` and `command`,
`screenshot`, `logs level=error`, `stop all`.

## Vanilla server

`"kind":"vanilla"` writes `server.properties` and `ops.json` into the run directory, so a local
offline client can join and run commands: `online-mode=false`, `white-list=false`,
`enforce-secure-profile=false` and `spawn-protection=0`. Each name in `ops` becomes an operator of
level 4. Its UUID is the offline UUID of the name: the MD5 digest of the UTF-8 string
`OfflinePlayer:<name>`, with the version set to 3 and the variant to RFC 4122. The mcrs server
gives an offline player the same UUID.

## Client control

`build` builds the client with the feature `control`. A build without it has no control
socket, and `--control` makes it exit with an error. `client_start` passes
`--control <run dir>/control.sock`. The run directory has the mode 0700, on Windows an access
list with only its owner, so only its user can reach the socket. The client refuses a path that holds a file that is not a socket, or
the socket of a live process. It removes the socket on exit, and `stop` removes it too.

One request line goes in, one JSON line comes out. A line is at most 4096 bytes. The client
reads one request in each tick, in `FixedUpdate` before the local player tick, so a read
after an input shows the effect of that input. A connection that waits for input costs one
`accept` call in each tick, and an open connection one `read` call.

The input is a second source beside the keyboard and the mouse: the client merges the held
keys and the attack button of the control with its own. The client refuses an attack while
a screen is open or the cursor is free.

The requests `key`, `press`, `release`, `pointer`, `click`, `scroll` and `type` write the
input messages of Bevy, before the input systems of each frame, as the window system writes
them. The game reads them as a keyboard and a mouse. The client takes one step in each frame
and replies after the last step and one more frame. They need a primary window: an off-screen
client has one without winit, of the off-screen size, and a headless client has none.

| Request | Reply |
| - | - |
| `ready` | `{"ready":{...}}`: `joined`, `placed` (the player is loaded), `terrain` (the 5 x 5 columns around the player are held), `meshing` (`not_rendered`, `pending` or `done`) |
| `player` | `{"player":{...}}`: position, `yaw`, `pitch`, `health`, `food`, `game_mode`, `on_ground`, `slot`; `null` for a value the client did not receive yet |
| `target` | `{"target":{...}}`: `kind` `entity`, `block` or `none`, the pick of the crosshair now |
| `entities [RADIUS]` | `{"entities":[...]}`: at most 32 entities, nearest first: `id` (network id), `type`, position, `distance`; radius 16 by default |
| `block X Y Z` | `{"block":{...}}`: `block` and `state` |
| `look YAW PITCH`, `look_at X Y Z`, `look_entity ID` | `"done"` |
| `hold KEYS TICKS` | keys `forward,back,left,right,jump,sneak,sprint`; `"done"` after TICKS ticks |
| `attack [TICKS]` | one press, then the button stays down for TICKS ticks (1); `{"attacked":{...}}` with the pick at the press, as `target` |
| `slot N` | hotbar slot 0 to 8 |
| `chat TEXT`, `command TEXT` | sent as the player; the text is normalized as in the chat screen, and a chat message is at most 256 characters |
| `key KEYS [FRAMES]` | KEYS are key names joined with `+`, at most 4: a letter or digit (`E`, `1`), or a Bevy `KeyCode` name (`KeyE`, `F3`, `Escape`, `Enter`, `Space`, `ShiftLeft`); the client presses the keys in order, one in each frame, holds them FRAMES frames (1), releases them in reverse order; `"done"` |
| `press KEYS`, `release KEYS` | press or release the keys in that order; a pressed key stays down after the connection closes, until `release` or the end of the client |
| `pointer X Y` | moves the pointer to the pixel X Y of the GUI surface, origin top left |
| `click X Y [left\|right\|middle] [shift]` | moves the pointer, then presses and releases the button (left), each in its own frame; `shift` holds the left shift key around the click |
| `scroll N` | N wheel notches, positive away from the user, at most 100 |
| `type TEXT` | each character as a key press with its text and a release |

An error is `{"error":"..."}`. `client_input` stops at the first error. The crate
`mcrs_minecraft_client_control` holds the parser `Request` and the reply type `Reply`, and
this launcher uses both.

A release build without the feature `control` does not link the crate. The client adds the
plugin only for `--control`.

## Behaviour

- The MCP server stops all its children when it exits, also on `SIGKILL`: a watchdog,
  a second process of this binary, holds a pipe to it and stops each child when the pipe closes.
  The watchdog skips a child whose `handle.json` is gone or names another process.
- Handles that the command line starts outlive the call.
- On Unix a child runs while a process holds the read end of its FIFO. A process that the child
  started and that inherited its input counts too, and `stop` ends the whole process group.
  On Windows a child is its process id with its creation time.
- `command` writes to the console of the server through a FIFO in the run directory, on
  Windows through a message pipe that the server process holds. The console gets the whole line or
  nothing: a full pipe is an error, not a wait. On Unix a line longer than `PIPE_BUF` (512 bytes on
  macOS, 4096 on Linux) is an error too.
- Before the first line, `command` waits for `server_ready`, at most 120 s. The wait ends with an
  error when the time ends or the server exits.
- `command` returns, as `reply`, the console answers that appear within `window_ms` (2000) after
  each command. When no answer appears in that time, the result has `no_reply` in place of `reply`.
  The console does not mark the end of a command. Thus `no_reply` does not show that the command
  has no output. The server can answer later, and the answer is then in the log or in the next reply.
- `stop` sends `SIGTERM`, on Windows `CTRL_BREAK`, and ends the process after 60 s.
  A process that does not take the signal ends at once, and the reply gives the cause.
  A child gets the signal once: a second signal ends the server before it saves the world. A second
  `stop`, and the watchdog after it, only wait for the end.
  `id=all` stops the handles at the same time. A handle that still runs makes the call an error.
  `stop` removes `handle.json` after the process ends.
- `client_start` starts the client off screen by default: it sets `MCRS_OFFSCREEN=1280x720`,
  opens no window and takes no keyboard or mouse. `offscreen` sets another size,
  `window: true` opens a window, and `headless: true` starts the client without a renderer.
- `screenshot` uses the capture trigger file of the client. It needs a drawn window or an
  off-screen image; a headless client has neither.

## Limits

- No item use, no web client.
- `kind=vanilla` does not work on Windows: `tools/vanilla-server/run.sh` is a shell script.
  `server_start` refuses that kind there.
- On Windows `build` cannot replace the binary of a running server or client. Stop it first.
- A regex `wait` matches only the lines that the log gets after the call. `server_ready` and
  `client_joined` match any line of the log. Use `logs` with `grep` for an older line.
- `server_ready` of the mcrs server means that the console takes commands. A server that was built
  before it logged this line never gets ready.
- `server_ready` and `client_joined` are log lines. A change of those lines breaks them.
- `build` builds the `visual` profile only: release without fat LTO. Do not take performance numbers
  from it.
- On a locked screen the windowed client draws nothing: `world_ready` stays false and a
  capture is black. The headless client works there.
- `world_ready` does not wait for the player to land. The player can fall from the spawn
  height for about 1 s. Use `wait on_ground` before you aim. A player that flies or swims
  never gets `on_ground`.
- `attack` hits the pick of the crosshair, not the entity of `look_entity`. A block in front
  of the entity takes the hit, and in creative the block breaks. The reply `attacked` names
  what the press hit.
- Our server does not answer every read command yet: `data get entity` of a player and
  `attribute` fail, `data get entity` of a mob and `execute if block` work.
