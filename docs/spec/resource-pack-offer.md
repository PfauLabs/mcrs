# The offer of a resource pack: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states how a server offers resource packs to a client, how the client answers, and
how the server takes an offer back. It states the packets of CONFIGURATION and PLAY and the effect
of an answer on the join. `login.md`, LOGIN-JOIN-001, states the place of the offer in the join.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla client**, **CONFIGURATION**, **PLAY**, **entry**: as
  `login.md`, section 0.1, defines them.
- **Pack**: a resource pack that a client can download from a URL.
- **Pack id**: the UUID that names a pack in one session. The server selects it.
- **Push**: the packet `resource_pack_push`. It offers one pack.
- **Pop**: the packet `resource_pack_pop`. It takes back one pack or all packs.
- **Answer**: the serverbound packet `resource_pack`. It holds a pack id and a result.
- **Result**: the state of a pack on the client (RPO-WIRE-004).
- **Final result**: a result that ends the wait of the server for a pack (RPO-ANS-001).
- **Pack step**: step 4 of `login.md`, LOGIN-JOIN-001.
- **Pending pack**: a pushed pack of the pack step with no final result.
- **Hold**: as `login.md`, LOGIN-JOIN-010, defines it.
- **Plugin**: code of a user of the library that runs in the server.

### 0.2 Provenance

The labels of `registry.md`, section 0.3, apply. The kinds are those of `README.md`, section
"Semantics, not accidents". The author of this document did not read the reference. No rule has the
label `source_suggested`. Section 6 lists each claim that no artefact confirms.

### 0.3 Artefacts cited

- `assets/mcrs/reports/packets.json` and
  `assets/mcrs/protocol_translation/<protocol>/packets.json`: the packet names and ids.
- `login.md`, experiment LOGIN-JOIN-E1: one push of a vanilla server and one answer.
- `tools/vanilla-server/experiments/resource-packs/record/`: the answers of a vanilla client and the
  packets of the vanilla servers (section 6).
- `docs/spec/translation-<protocol>.md`: the changes of a text for an older client.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `RPO-WIRE` | the layouts of the packets |
| `RPO-ANS` | the results and their order |
| `RPO-CFG` | the pack step |
| `RPO-PLAY` | an offer in PLAY |
| `RPO-SRV` | what a plugin sees and decides |
| `RPO-DEV` | intentional deviations |
| `RPO-E` | experiments |

### 0.5 Scope

Out of scope: the server that hosts the file, the content of a pack, the order in which the client
applies packs, the screens of the client, and the behaviour of the client of mcrs.

---

## 1. Packets

### RPO-WIRE-001: States and ids

- **Behavior:** the push, the pop and the answer exist in CONFIGURATION and in PLAY. The layout of
  each is the same in the two states. Only the packet id differs.
- **Behavior:** the packets exist in each protocol version from `769` to `778`.

Provenance: `black_box_confirmed`: `assets/mcrs/reports/packets.json` and the `packets.json` of each
protocol, for the names and the ids. `black_box_confirmed` for the layouts of `778` in the two states
(RPO-E1, RPO-E3, RPO-E4), and for the push in CONFIGURATION and the answer in the two states of each
protocol (RPO-E8). `unresolved` for the push and the pop in PLAY of the older protocols (RPQ-04). Kind:
wire. Confidence: high.

### RPO-WIRE-002: Layout of the push

| Field | Type | Meaning |
|-------|------|---------|
| pack id | UUID | names the pack in the pop and in the answer |
| URL | String (32767) | where the client downloads the pack |
| hash | String (40) | the SHA-1 of the file in hexadecimal, or the empty text when the server states none |
| required | Boolean | `true` when the client must not decline the pack |
| prompt | Optional text component | the text that the client shows with its question |

- **Behavior:** the types are those of `login.md`, section 0.2. The text component is network NBT.
- **Edge cases:** a push with a hash of more than 40 characters is not valid. The server must not
  send it.

Provenance: `documentation` for the meaning of the fields. `black_box_confirmed` for the fields and
their order (RPO-E1) and for the limit of the hash: the vanilla client loads a pack with a hash of 40
characters and closes the connection at a hash of 41 (RPO-E5). Kind: wire. Confidence: high.

### RPO-WIRE-003: Layout of the pop

| Field | Type | Meaning |
|-------|------|---------|
| pack id | Optional UUID | the pack to remove |

- **Behavior:** a pop with a pack id removes that pack. A pop with no pack id removes each pack that
  the server pushed.

Provenance: `documentation` and `black_box_confirmed`: RPO-E4. Kind: wire. Confidence: high.

### RPO-WIRE-004: Layout of the answer

| Field | Type |
|-------|------|
| pack id | UUID |
| result | VarInt |

| Value | Result | Meaning |
|-------|--------|---------|
| `0` | `successfully_loaded` | the client uses the pack |
| `1` | `declined` | the player refused the pack |
| `2` | `failed_download` | the download failed, or the file does not have the hash |
| `3` | `accepted` | the player accepted the pack |
| `4` | `downloaded` | the client has the file |
| `5` | `invalid_url` | the client cannot use the URL |
| `6` | `failed_reload` | the client has the file and cannot load it |
| `7` | `discarded` | the client dropped the pack |

- **Edge cases:** another value is a decode error. The server closes the connection as for each other
  packet that it cannot decode.

Provenance: `documentation`. `black_box_confirmed` for the values `0` to `6`: RPO-E1, RPO-E2 and
RPO-E7. No client of the experiments sent `discarded`. Kind: wire. Confidence: high.

## 2. Answers

### RPO-ANS-001: Final results

- **Behavior:** `accepted` and `downloaded` are not final. Each other result is final.

Provenance: that of `login.md`, LOGIN-JOIN-001. Kind: semantic. Confidence: high.

### RPO-ANS-002: The order of the answers of one pack

- **Behavior:** a pack that the player accepts and that loads gives `accepted`, then `downloaded`,
  then `successfully_loaded`.
- **Behavior:** a pack that the player refuses gives only `declined`. A URL that is not valid gives
  only `invalid_url`. A pack that fails later gives `accepted` first, and `failed_reload` comes after
  `downloaded`.
- **Behavior:** the vanilla client answers more than one push together. It sends `accepted` for each
  push at once. It sends `downloaded` for all of them when the last file is there, and then
  `successfully_loaded` for all of them.
- **Behavior:** each time the client loads its packs again, it sends `successfully_loaded` for each
  pack in use. This also occurs after the push, the pop or the failure of another pack. The answer
  names a pack that already has a final result.
- **Behavior:** the client sends no answer that names the pack of a pop, also when the pack still
  loads. The wait of a server for that pack would not end.
- **Behavior:** the server must not depend on this order. A client can send a final result with no
  earlier answer, and an answer after a final result.

Provenance: `black_box_confirmed` for the vanilla client 26.4: RPO-E1 to RPO-E4, RPO-E6 and RPO-E7.
`design` for the last line. Reason: a client that is not the vanilla client selects its own order.
Kind: semantic. Confidence: high.

## 3. The pack step

### RPO-CFG-001: The offers of the step

- **Observer:** the client, through the packets of CONFIGURATION, and a plugin.
- **Inputs:** a list of packs that plugins give for one connection. Each connection has its own list.
- **Behavior:** the pack step starts after `update_tags`. The server sends one push for each pack, in
  the order of their priority, from the lowest to the highest. Packs of one priority go in the order
  of their pack ids. The order in which the plugins run has no effect. The server does not wait for
  an answer between two pushes.
- **Behavior:** with no push and no hold, the step ends at once.
- **Edge cases:** when two packs of the list have the same pack id, the server sends only the one
  with the higher priority. An answer could not tell which of the two it names. With an equal
  priority, the server sends one of the two, and no rule states which.
- **Edge cases:** a push that the server cannot encode is not sent, and the step does not wait for
  it. A plugin learns of each pack that is not sent (RPO-SRV-003).

Provenance: `design` for more than one pack and for the priority. Reason: the game offers one pack
that its operator sets, and a library has more than one source of packs. The client can prefer one
of two packs that overlap by their order, so the order must not change between two runs. `login.md`, LOGIN-JOIN-001, gives the place of the
step. Kind: semantic. Confidence: high.

### RPO-CFG-002: The end of the step

- **Observer:** the client, through the time of `finish_configuration`.
- **Behavior:** the pack step ends when no pack is pending and the connection has no hold. The
  results can arrive in each order.
- **Behavior:** the server sends no `finish_configuration` before the end of the step. A player thus
  never enters the world with a pending pack.
- **Behavior:** a final result ends the wait for its pack, also when it is a refusal or a failure
  (RPO-SRV-002).

Provenance: that of `login.md`, LOGIN-JOIN-001, for one pack. `design` for more than one pack.
Kind: semantic. Confidence: high.

### RPO-CFG-003: No time limit

- **Behavior:** the wait for an answer has no time limit. The player can read the question of the
  client for a long time. `keep_alive` runs during the wait (`login.md`, LOGIN-JOIN-005).
- **Behavior:** a plugin that wants a limit closes the connection itself.

Provenance: `design`. Reason: `keep_alive` already closes a connection that does not live. Kind:
semantic. Confidence: medium.

### RPO-CFG-004: An answer that names no pending pack

- **Behavior:** an answer whose pack id is not that of a pending pack does not change the step. The
  server does not close the connection. A plugin gets the answer (RPO-SRV-001).
- **Behavior:** the same applies to an answer that names a pack before its push. A later push of that
  pack id is pending until a final result that comes after the push.
- **Behavior:** this applies in each step of CONFIGURATION. It is an exception to `login.md`,
  LOGIN-JOIN-007, rows 2 and 3.

Provenance: `design`. Reason: a proxy moves a player between servers with one connection of the
client. An answer to a push of the proxy or of the earlier server can then arrive at this server.
Kind: deviation (RPO-DEV-002). Confidence: medium.

### RPO-CFG-005: An offer after the start of the step

- **Observer:** the client, through the time of the push, and a plugin.
- **Behavior:** a plugin can offer one more pack to one connection at each moment of the pack step.
  The server sends the push at once, after the earlier pushes. The pack is then a pending pack.
- **Behavior:** a plugin that does not have its pack at the start of the step puts a hold on the
  connection. It offers the pack and ends the hold in each order in one tick. The step then waits for
  the final result of the pack.
- **Behavior:** a plugin can offer a pack while it reads a final result, also with the pack id of
  that result. The step then waits for the new pack.
- **Behavior:** the step does not end while the plugins still read an event of the step. A plugin
  that ends its hold there does not end the step for another plugin.
- **Edge cases:** an offer that does not encode ends no hold. The end of a hold does not end the wait
  for a pending pack.
- **Edge cases:** when the server pushes a pack id again before a final result, the first final
  result ends the wait for the two pushes. An answer cannot tell which push it names. A vanilla
  client that takes the pack gives one final result for the two pushes (RPO-E6), so a server that
  waits for two results waits without end. A client that refuses gives `declined` for each push, and
  the second one names no pending pack (RPO-CFG-004).
- **Edge cases:** the server sends no pop in the pack step, because a client gives no final result for
  the pack of a pop (RPO-ANS-002).
- **Edge cases:** an offer to a connection that is not in the pack step and not in PLAY is not sent
  (RPO-SRV-003).

Provenance: `design`. Reason: a plugin that reads a database, or that offers a second address after
`failed_download`, does not have the pack at the start of the step. Kind: semantic. Confidence:
high.

## 4. PLAY

### RPO-PLAY-001: Push and pop in PLAY

- **Behavior:** after the entry, a plugin can push a pack to one player, to some players or to all
  players. It can also send a pop. The packets keep their order with the other packets of PLAY.
- **Behavior:** the server does not wait for the answer. The player stays in the world.

Provenance: `documentation` for the packets, `design` for the choice of the players. Kind: semantic.
Confidence: high.

### RPO-PLAY-002: Translated sessions

- **Behavior:** a client of a version from `769` to `777` gets the push and the pop with the ids of
  its version, in CONFIGURATION and in PLAY. The pack id, the URL, the hash and the flag do not
  change.
- **Behavior:** the prompt follows the text rules of each hop, for example `translation-769.md`,
  TR769-TXT-001.
- **Behavior:** an answer of such a client arrives with the same pack id and the same result.

Provenance: `black_box_confirmed` for the ids. `design` for the text. Kind: wire. Confidence: high.

## 5. What a plugin sees

### RPO-SRV-001: One event for each answer

- **Observer:** a plugin.
- **Behavior:** the server raises one public event for each answer, in CONFIGURATION and in PLAY. The
  event holds the player, the pack id, the result and the state of the connection.
- **Behavior:** the server raises the event before the answer can end the pack step. When a
  plugin closes the connection in the event, the player does not enter the world.
- **Edge cases:** after a plugin closes the connection, the server raises no event for a later
  answer of that connection, also when the answer arrived before the close.

Provenance: `design`. Reason: a plugin must be able to refuse a player before the entry. Kind:
semantic. Confidence: high.

### RPO-SRV-002: The engine has no policy

- **Behavior:** the server sends no push when no plugin gives a pack.
- **Behavior:** the server never closes a connection because of a result, also for a required pack.
  A plugin decides what a refusal means.

Provenance: `design`. Reason: an owner decision (issue #1418). Kind: deviation (RPO-DEV-001).
Confidence: high.

### RPO-SRV-003: One event for each pack that is not sent

- **Observer:** a plugin.
- **Behavior:** the server raises one public event for each offered pack that it does not send. The
  event holds the player, the pack id and the reason. In the pack step, the event comes before the
  end of the step, so a plugin can close the connection or offer another pack.

| Reason | Condition |
|--------|-----------|
| invalid | the push does not encode, for example because of the length of the hash |
| same id | another offer of the list has the same pack id (RPO-CFG-001) |
| no open step | the connection is not in the pack step and not in PLAY (RPO-CFG-005) |

Provenance: `design`. Reason: without the event, a player enters without a required pack and no
plugin knows it. Kind: semantic. Confidence: high.

### RPO-DEV-001: A refusal of a required pack does not close the connection

- **Rule:** RPO-SRV-002.
- **Reference:** `login.md`, LOGIN-JOIN-001: the server sends `disconnect` with
  `multiplayer.requiredTexturePrompt.disconnect`.
- **Reason:** an owner decision (issue #1418) gives the choice to the plugin.
- **Visible to the client:** yes, when no plugin closes the connection. The player enters the world
  without the pack.
- **Bug reference:** none.
- **Test:** a differential test does not decline a required pack.

### RPO-DEV-002: An answer that names no pending pack does not close the connection

- **Rule:** RPO-CFG-004.
- **Reference:** `login.md`, LOGIN-JOIN-007, states a close for the answer of a step that is not the
  current step. Its experiment does not send an answer to a pack.
- **Reason:** a player behind a proxy must not lose the connection because of a pack of another
  server.
- **Visible to the client:** only for a client that sends such an answer.
- **Bug reference:** none.
- **Test:** a differential test does not send such an answer.

## 6. Experiments and unresolved items

`tools/vanilla-server/experiments/resource-packs/README.md` states how to run each experiment. The records
are in its directory `record/`. The runs with a client use the vanilla client 26.4.

| Id | Actions | Observed result | Rules |
|----|---------|-----------------|-------|
| RPO-E1 | Set `resource-pack` on a vanilla server. Join with a vanilla client that takes the packs of this server. | One push with the fields of RPO-WIRE-002. The answers are `accepted`, `downloaded` and `successfully_loaded`, and then the server sends `finish_configuration`. | RPO-WIRE-002, RPO-WIRE-004, RPO-ANS-002 |
| RPO-E2 | As RPO-E1, but the client refuses the packs of this server. Repeat with a scripted client and `require-resource-pack` set to `true`. | The only answer is `declined`. The server that does not require the pack goes on. The server that requires it sends `disconnect` with `multiplayer.requiredTexturePrompt.disconnect`. | RPO-ANS-002, RPO-DEV-001 |
| RPO-E3 | In PLAY, push two packs and do not wait. The file of the first one is slow. | The two answers `accepted` come at once. The two answers `downloaded` come together after the slow file, and then the two answers `successfully_loaded`. | RPO-CFG-001, RPO-CFG-002, RPO-ANS-002 |
| RPO-E4 | In PLAY, send a pop with the id of a pack in use, again with that id, and with no id. Send a pop directly after a push. | No answer names the pack of a pop. The other packs in use give `successfully_loaded` again. The pack of the push gives only `accepted`. | RPO-WIRE-003, RPO-ANS-002 |
| RPO-E5 | Send a push with a hash of 40 characters, and one with 41. | The client loads the first pack. It closes the connection at the second push. | RPO-WIRE-002 |
| RPO-E6 | Push one pack id two times with two URLs. Do not wait for an answer between them. | Two answers `accepted`, one `downloaded` and one `successfully_loaded`. A client that refuses the packs of the server gives two answers `declined`. | RPO-CFG-005 |
| RPO-E7 | Push a pack whose file does not exist, one whose URL is not valid, one with the hash of another file, and one whose file is not a pack. | `accepted` and `failed_download`; `invalid_url`; `accepted` and `failed_download`; `accepted`, `downloaded` and `failed_reload`. | RPO-WIRE-004, RPO-ANS-002 |
| RPO-E8 | On a vanilla server of each protocol from `769` to `778` that requires a pack, take the pack. Then send an answer with each result in PLAY. Repeat with one byte too many in each answer. | The push in CONFIGURATION has the fields of RPO-WIRE-002 in each protocol. The server reads `declined` in PLAY and closes the connection for it. The answer with one more byte is a decode error. | RPO-WIRE-001, RPO-WIRE-004, RPO-PLAY-002 |

- **RPQ-04:** the layout of the push and the pop in PLAY for a client from `769` to `777` (RPO-WIRE-001).
  A vanilla server sends no push in PLAY, so only a client of that version can confirm it.
