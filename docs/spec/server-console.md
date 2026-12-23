# The server console

Version: see `assets/minecraft/version.json`.

This document states which messages the server console receives, and the text of each message.
It does not prescribe an architecture. The commands that the console runs are in the documents
of each command.

## 0. Conventions

- **Console**: the command source and message receiver of the operator of a dedicated server.
  Its output is a stream of text lines.
- **Console line**: one line of the console output.
- **Message**: a text component, as `text-component.md` defines it.
- **Plain string**: as `text-component.md`, TXT-DSP-018, defines it. The language table is the
  table of the server (TXT-DSP-003), which is `en_us`.
- **Broadcast to all players**: one message that the server sends as `system_chat` to each
  online player.
- **Chat broadcast**: one `player_chat` or `disguised_chat` that the server sends to each online
  player, for example the result of `chat` or of `say` (`command-say.md`).
- **Broadcast flag**, **feedback**: as `commands-packet.md`, CMDP-EXEC-004, states them.
- Provenance labels: `registry.md`, section 0.3. ID prefix: `CON`. The experiments are in
  section 3.

## 1. Scope

This document states the console of a dedicated server. The remote console, the management
protocol and a command block are out of scope. A log line that is not a message, for example
the line of a login or of a lost connection, is out of scope.

---

## 2. Rules

### CON-OUT-001: Messages that the console receives

- **Observer:** the operator who reads the console, and a tool that reads the console output.
- **Behavior:** the console receives a message in each of these cases, and in no other case:
  1. **Feedback of a console command.** The console receives each success message and each
     error message of a command that it runs (`commands-packet.md`, CMDP-EXEC-003 to
     CMDP-EXEC-005). The game rule `send_command_feedback` does not change this. The console
     also receives each message that such a command sends to its source, only while the source
     is the console. Example: the outgoing message of `msg A hi` (`command-msg.md`, MSG-005).
     After `execute as A`, the source is the entity `A`, so `execute as A run msg B hi` sends
     the outgoing message to `A`, and the console prints no line for it (MSG-005).
  2. **Admin broadcast of a player command.** A command with the broadcast flag runs, and its
     receiver (CMDP-EXEC-004) is a player. The console receives the `chat.type.admin` message
     of CMDP-EXEC-004 when the game rule `log_admin_commands` is true. Its sender name is the
     display name of the source. A command block as the receiver is out of scope of this rule,
     as in CMDP-EXEC-004.
  3. **Broadcast to all players.** The console receives each broadcast to all players, also
     when no player is online. These messages are broadcasts to all players:
     - the join message `multiplayer.player.joined` or `multiplayer.player.joined.renamed`;
     - the leave message `multiplayer.player.left`;
     - the death message of a player, when all players receive it (`player-death.md`,
       PLD-MSG-006);
     - the advancement message of a player, when the game rule `show_advancement_messages` is true;
     - the result of `random roll` with the announcement to all players.
  4. **Chat broadcast.** The console receives the decoration of the chat type around the
     content, as `command-say.md`, CMD-SAY-010, states it.
  5. **Audience that names the console** (`design`). A plugin of mcrs sends a message to a set
     of receivers, and the set names the console. The console receives the message once, also
     when the set names players.
- **Postconditions:**
  - A message to one player or to a set of players is not a broadcast to all players. The
    console does not receive it, unless case 5 applies. Examples: `tellraw`, `title`,
    the incoming message of `msg`,
    and the feedback of a command that a player runs. When the console runs `msg`, it receives
    only the outgoing message (case 1).
  - When the console runs a command with the broadcast flag, the console receives the feedback
    once. It does not also receive the `chat.type.admin` message. A modifier of `execute`, such
    as `as`, does not change this.
  - A diagnostic line of the server is not a message. Whether the server writes such a line,
    and its text, are unspecified. Example: the vanilla server writes one line at the level
    `ERROR` for argument signatures that do not match the parse (`client-chat.md`,
    CHAT-CHK-001, step 3).
  - A death message that only some players receive, because of the death message visibility
    of a team, does not reach the console.

Provenance: `source_suggested_black_box_confirmed`, except case 5, which is `design`: a plugin
can then keep a join line or a leave line in the console only.
The experiment of `commands-packet.md`,
CMDP-EXEC-004, observes the game rule `send_command_feedback` false in case 1 and
`log_admin_commands` false in case 2. These parts are `source_suggested`, because no experiment
observes them:
- a broadcast when no player is online, and the message `multiplayer.player.joined.renamed`;
- the result of `random roll`, and the death message for a team visibility other than
  `always`;
- the examples `tellraw`, `title` and `msg` of the first postcondition.

Kind: semantic. Confidence: high. Experiments CON-E1 and CON-E2.

### CON-OUT-002: Form of a console line

- **Behavior:**
  1. The console writes each message of CON-OUT-001 as one console line.
  2. The text of the message in that line is its plain string. Each translation uses the
     language table `en_us`. The line has no style, no colour, no click event and no hover
     event.
  3. A chat broadcast has a mark of "not secure" in its line when one of these is true at the
     time of the broadcast:
     - the message has no signature;
     - the timestamp of the message is more than 5 minutes before the current time of the
       server. Such a message passes CHAT-CHK-004 of `client-chat.md`.
  4. The console does not escape a line feed of the plain string. Thus a console line with a
     line feed covers more than one physical line of the output. The text before the message
     (edge cases) occurs only before the first physical line.
- **Postconditions:**
  - The error of a console command keeps its text and loses its red colour. The context line of
    a parse error ends with `<--[HERE]` (`command-give.md`).
  - The admin message of the player `Steve` for `give @s minecraft:stone 5` is
    `[Steve: Gave 5 [Stone] to Steve]`.
  - The join message of `Steve` is `Steve joined the game`.
  - The console runs `item replace entity Steve hotbar.0 with stone[custom_name="a\nb"]`. SNBT
    gives a name with a line feed between `a` and `b`. The feedback keeps that line feed, so it
    covers two physical lines. The second physical line starts with `b`.
- **Edge cases:** the prefix, the time and the thread name around the text are unspecified.
  The vanilla server writes `System chat: ` before a message of cases 1 to 3 of CON-OUT-001,
  and `[Not Secure] ` before a chat broadcast with a mark of "not secure".

Provenance: `black_box_confirmed`, except the mark for a message older than 5 minutes and
step 4, which are `source_suggested`. Kind: semantic; unspecified for the frame of the line.
Confidence: high. Experiments CON-E1 and CON-E2.

---

## 3. Experiments

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| CON-E1 | Set `MINECRAFT_EULA=true` to accept the EULA, and run `tools/vanilla-server/experiments/chat-command-checks/run.sh <dir>`. The script writes the console to `<dir>/server.log`. The console runs `difficulty peaceful`. The raw client `chatrespawner`, an operator, runs `gamerule keep_inventory true`, `give @s minecraft:stone 5`, `say`, `kill @s`, a respawn, and `tp` to the nether and back. The raw client `chatcrafter` runs `list` and `say`, and connects again after each disconnect. | The console has `The difficulty has been set to Peaceful`, `chatrespawner joined the game`, `[chatrespawner: Game rule keep_inventory is now set to true]`, `[chatrespawner: Gave 5 [Stone] to chatrespawner]`, `chatrespawner was killed`, `[chatrespawner: Killed chatrespawner]`, `chatrespawner has made the advancement [We Need to Go Deeper]`, `[chatrespawner: Teleported chatrespawner to 0.500000, 100.000000, 0.500000]` and `chatrespawner left the game`, each after `System chat: `. Each `say` of `chatrespawner` and of `chatcrafter` gives a line `[Not Secure] [<name>] …` with the name of its sender. The success message of `list` gives no console line. A `list` with an argument signature gives one diagnostic line at the level `ERROR`. The file `console.log` in the folder `record` of that experiment holds the lines of the server thread of one run. | CON-OUT-001, CON-OUT-002 |
| CON-E2 | Run the probe scenario of `command-give.md`, CMD-GIVE-006, with its console steps `error_precedence` and `console_precedence`. | The console prints the error text of each failed line. A parse error adds the context line that ends with `<--[HERE]`. A runtime error adds no context line. | CON-OUT-001 case 1, CON-OUT-002 |
