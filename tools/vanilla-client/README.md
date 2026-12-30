# vanilla-client

Starts the vanilla client of the corpus version without a human, for the recorder of
`tools/mcrs_minecraft_client_recorder`. This is an oracle tool in the sense of
`docs/clean-room.md`: its agent knows names of the client, so code of `crates/` never copies from
it. It changes nothing that the client computes: no physics, no movement and no packet.

```sh
MINECRAFT_EULA=true tools/vanilla-client/run.sh SERVER INPUT_FILE [MAX_FPS]
```

A `SERVER` of the form `singleplayer:<folder>` opens the world in the folder `<folder>` of
`saves/` in the game directory, with the integrated server, in place of a server address.

`VANILLA_CLIENT_NAME=<name>` sets the offline name; the default is `Recorder`. Each name other than
`Recorder` gets its own game directory, input agent and native libraries, so two clients with
different names can run at the same time.

`VANILLA_RELEASE=<id>` selects a release of the version manifest in place of the pinned one, for
example `1.21.8`. A release whose package lists `client_mappings` has obfuscated classes. For it,
`run.sh` uses `agent-mapped/` in place of `agent/`; that agent reads the mappings file at start
and finds the classes of the game through reflection. It supports `auto`, the keys, `chat`, the rotation,
`inventory`, `close`, `click:<slot>` and `leave`, and has no title trigger, no `drop`,
`swap_hands`, `perspective`, `leave_bed`, `type`, `open_chat`, `debug` or `particles`.

`run.sh` downloads the client jar, the libraries for macOS and the assets of the package in
`crates/data/registry/mcrs_minecraft_client_jar/src/release.json` to `target/vanilla-client`, and checks the
SHA-1 of each file. It builds the input agent with `javac` (Java 25), writes `options.txt`, and
starts the client with an offline name. The client joins `SERVER` at once.

## The input agent

The input agent in `agent/` adds one call at the start of each client tick. The call does these steps:

0. When the first line of `INPUT_FILE` is `auto <ticks>`, the script starts that many client
   ticks after the player exists, and its lines count from 0. The line `leave` disconnects.
1. When the title `Go` shows, it reads `INPUT_FILE`. The first line is `go <tick>`; each other
   line is an `input` line of the scenario format of the recorder, without the keyword.
2. In each client tick, it sets the down state of the key mappings of the line of the tick:
   forward, backward, left, right, jump, sneak, sprint, use and attack.
3. At the tick of a line with a rotation, it sets the yaw and the pitch of the player.
4. At the tick of a line with `leave_bed`, it closes the bed screen as the Escape key does. The
   client then sends the packet of the leave button.
5. At the tick of a line with `drop`, `swap_hands`, `inventory`, `perspective` or `pick`, it presses that key mapping
   one time. With `close`, it closes the open screen.
6. At the tick of a line with `click:<slot>`, it makes the click of the primary button on that
   slot of the open container screen. The mouse does not move, so the screen gets no press and no
   release.
7. At the tick of a `chat <tick> <text>` line, it sends the text as a chat message, or as a command
   when the text starts with `/`.
8. At the tick of a `type <tick> <text>` line, it types the text into the focused field of the open
   screen, one code point at a time, as the keyboard does. It logs the new value of the field. The
   text has no spaces at its start and its end, because the scenario format trims each line.
9. At the tick of a line with `open_chat`, it presses the chat key one time. The screen is open one tick
   later. With `debug`, it toggles the debug overlay (F3). With `debug_fps`, `debug_network` or
   `debug_profiler`, it toggles that chart of the overlay, and the log line shows the state of the
   overlay and of the three charts. The client sends the packet `debug_subscription_request` when
   the fps chart is on, and an empty one when it goes off. The network chart makes the client send
   `ping_request` each tick.
10. While a line holds `particles`, it logs each particle of the client in each tick (see "Reports").
11. When the title `Stop` shows, it releases each key.

The game reads the key mappings as it reads the keyboard, so the client does what a human with
the same keys does. The window has no focus, so the mouse is never grabbed. At the first tick of
`attack`, the agent therefore also clicks the attack key, and while `attack` is held it sets the
grab state of the mouse. Without the click the client starts no attack, and without the grab it
continues no dig. The agent takes no keyboard and no mouse input, and works without focus.

`scenarios/live-smoke.txt` is an `INPUT_FILE` for a live test against any server. It starts 400 ticks after the player exists, looks 45 degrees down, presses `pick`, holds `use` for one tick, holds `attack` for two ticks and sends the chat line `hello`. Switch the player to creative mode with the console before tick 400.

## Reports

While a line of the scenario holds `particles`, the agent prints one line for each particle of the
client in each client tick:

```
input: particle <new|live> tick <step tick> <class> x=.. y=.. z=.. xd=.. yd=.. zd=.. age=..
```

`new` is a particle that the client has made and not yet ticked; `live` is one in the particle
engine. The class is the name of the particle class (`EndRodParticle`), and the position and the
motion are the values of the particle in that tick. Ambient particles of the biome also appear;
filter the log by class, for example `grep 'particle .* EndRodParticle'`. A scenario that tests a
particle packet holds `particles` over the tick of the console `particle` command. The report
needs the 26.x agent. The agent of `agent-mapped/` has no report.

## The window

The agent finds the title holder (`Hud` or `Gui`), the open screen and the minimise call (SDL or GLFW) through
reflection, so one source builds for 26.1 to 26.4.

SDL takes two hints from the environment: `SDL_MAC_BACKGROUND_APP=1` and
`SDL_WINDOW_ACTIVATE_WHEN_SHOWN=0`. The client is then a background application, and its window
never takes the focus. Without `MAX_FPS`, the agent minimises the window. A minimised client
draws 10 frames each second; it still runs 20 client ticks each second. `MAX_FPS` keeps the
window open and sets `maxFps` with vsync off. `inactivityFpsLimit:minimized` keeps the frame
rate when nobody touches the keyboard.

`VANILLA_CLIENT_HIDDEN=true` keeps the window hidden from the start to the end. Use it for an
experiment that reads packets and takes no screenshot. It works with each release. The class `Hide`
in `agent-common/` is part of both agents and changes only LWJGL, as follows:

- SDL creates each window as hidden and not focusable, and not full screen.
- GLFW creates each window as not visible, not focused and not full screen.
- The LWJGL methods that show, raise, restore, maximise or flash a window, or put it full screen,
  return at once. The SDL message boxes return at once too, so an error does not show a dialog.

If LWJGL does not have one of these methods, the client stops with exit status 9 when it loads the
class.

The client never moves the cursor, grabs the mouse or starts an input method. This applies to a
hidden window, to a minimised window and to an open window. The class `Mute` in `agent-common/` is
part of both agents. It makes these LWJGL methods return at once, and each method that has a result
reports success:

- SDL mouse: `SDL_WarpMouseInWindow`, `SDL_WarpMouseGlobal`, `SDL_SetWindowRelativeMouseMode`,
  `SDL_CaptureMouse`, `SDL_SetWindowMouseGrab` and `SDL_SetWindowKeyboardGrab`.
- SDL text input: `SDL_StartTextInput`, `SDL_StartTextInputWithProperties`, `SDL_StopTextInput`,
  `SDL_ClearComposition` and `nSDL_SetTextInputArea`.
- GLFW: `glfwSetCursorPos`, `glfwSetInputMode` and, if LWJGL has it, `glfwResetPreeditText`.

A script does not need these methods. A `type` line sends each character directly to the open
screen. If LWJGL does not have one of the other methods, the client stops with exit status 9 when
it loads the class.
