# RFD 53: Network crates by capability

- Authors: andreypfau
- State: discussion
- Labels: crate, network, engine

This RFD cuts `mcrs_minecraft_network` into a core without Bevy and four new crates. One new
crate is the server listener in layer 3. Three new crates are in layer 5: the packet events, the
server connection and the client connection. The RFD gives the names, the layers, the reason of
RFD 51 for each new crate with its evidence, and the path of migration. Read it before you add a
module to the network crate, or before you move code between the five crates.

The maintainer decided two points on 2026-12-13:

- The crate map: the core, the four new crates and their layers.
- This RFD lands in the same pull request as its code, as RFD 52 does.

The maintainer answered the open questions on the same day:

- The names of the four new crates and the order of steps 4 to 8 stand.
- The profile "Bot" of RFD 51 refuses `wtransport`.
- One pull request holds the whole change. The split rule of `AGENTS.md` does not apply to it.

The text marks each other choice as "proposed". The author proposes it from the facts in section
"What is known". Names of crates that exist today drop the prefix `mcrs_minecraft_`. The new
crates have their full names.

## Problem

`network` is in layer 3, Network. `AGENTS.md` allows a `bevy` feature below layer 5 to add
derives, at most one resource and one message, and no system. The `bevy` feature of `network`
holds a whole Bevy edge. It holds `NetworkPlugin`, systems, an event loop, observers, the packet
events and the client plugin.

The modules `connect`, `intent`, `webtransport`, `lan` and `proxy_header` use no Bevy. They are
behind `bevy` only because their settings and their channels are in a Bevy resource,
`SharedNetworkState`. That resource is in the file of the plugin, `server.rs`. One struct holds
the runtime, the channel of new connections, the status data and the accept policy. That struct
causes a module cycle and a tangle:

- The module cycle has six members: `connect`, `event`, `intent`, `metrics`, `server` and
  `webtransport`. For example, `connect` calls `intent`, `intent` reads the shared state of
  `server`, and `server` starts the accept loop of `connect`.
- The tangle has four members. `SharedNetworkState` holds its inner struct, which holds the
  sender of `RawConnection`. `RawConnection` holds `WriterWakes`, and `impl FromWorld for
  WriterWakes` in `server.rs` reads `SharedNetworkState`.
- `TableCounts::deferred` is a field leak. `PacketDispatcher::set_play` takes the field out with
  `mem::take` and puts it back.

`src/` holds 23 entries. The check of the commit does not see the findings above, because it
reads the default features, and 11 modules are behind `cfg`.

Four crates use items behind `bevy`, and their manifests do not turn on the feature. They are
`vanilla_access`, `vanilla_swing`, `vanilla_player_attack` and `chat_server`. Each one builds only
because another crate of its own tree turns on `bevy`. A change in that other crate breaks the
build of the four.

Each user pays for the whole crate. The bot and each client crate that builds for a native
target take the server listener and `wtransport`. Each server crate takes the client plugin.

## What is known

The author measured these facts at commit `f41f00b1d5`. The trees ran on the host
`aarch64-apple-darwin`. "The stand-alone tree" is the command of RFD 51, section "The checks",
with `resolver.feature-unification="selected"`.

| Fact | Value | Command |
|---|---|---|
| entries of `network/src` | 23 | `ls crates/network/mcrs_minecraft_network/src \| wc -l` |
| entries behind `cfg` on Linux with default features | 11: ten behind `bevy`, and `browser` behind wasm | `crates/network/mcrs_minecraft_network/src/lib.rs` |
| findings of the check | none | `deslop-please mcrs_minecraft_network --lang rust --target x86_64-unknown-linux-gnu` |
| findings with every feature | 4: `module-cycle` (6 modules), `tangle` (4 items), `field-leak` (`TableCounts::deferred`), `wide-directory` (22) | the same command with `--all-features` |
| manifests that name `network`, outside the crate | 49: 43 under `crates/`, 6 under `examples/` and `tools/` | `rg -l "^mcrs_minecraft_network\b" --glob Cargo.toml crates examples tools` |
| crates whose `src/` uses `event` or `metrics` | 27 crates, 63 files | the search below |
| the same, with tests, examples and tools | 95 files | the search below, without `--glob` |
| imports of `client::offline_player_uuid` | 9: 5 production files in 4 crates, 3 test files, 1 tool | `rg -lU "use mcrs_minecraft_network::(client::)?\{[^;]*offline_player_uuid\|client::offline_player_uuid" crates tools examples` |
| bevy crates in the stand-alone tree of `network` | 0 | the stand-alone tree, `grep -c '^bevy'` |
| bevy crates in the unified tree of `network` | 50 | the same, without the `--config` |
| packages in the stand-alone tree of `client_headless` | 457 | the stand-alone tree, `cut -d' ' -f1,2 \| sort -u \| wc -l` |
| the same, with `wtransport` pruned | 389 | the same, with `--prune wtransport` |
| direct parents of `wtransport` in that tree | `network` only | the same, with `-i wtransport --depth 1` |
| direct parents of `socket2` in that tree | `network`, `quinn`, `quinn-udp`, `tokio`, `wtransport` | the same, with `-i socket2 --depth 1` |

The search for packet events is
`rg -lU "mcrs_minecraft_network::(\{[^}]*\b(event|metrics)\b|event::|metrics::)" crates --glob '**/src/**/*.rs'`,
without the crate itself. It counts each user of the modules `event` and `metrics`. That
includes the users of `BridgeTelemetry`, which goes to the server connection, not to the packet
events.

The 11 entries behind `cfg` are `client`, `connect`, `event`, `inbound_rate`, `intent`, `lan`,
`metrics`, `proxy_header`, `server`, `webtransport` and `browser`. The lint counts 22, not 23,
because `browser` does not compile for the Linux target. RFD 51 counts the entries of `ls`.

The four crates and the crate that turns on `bevy` for each, by
`cargo tree -p <crate> -e features -i mcrs_minecraft_network` with the selected unification:

| Crate | Items behind `bevy` that it uses | The crate that turns on `bevy` |
|---|---|---|
| `vanilla_access` | `ServerSideConnection`, `client::offline_player_uuid` | `engine_access` |
| `vanilla_swing` | `event::Received` | `engine_player_state` |
| `vanilla_player_attack` | `event::Received` | `engine_block` |
| `chat_server` | `event::Received` | `engine_player_state` |

The users of each capability, by a search of the `use` lines:

- **The connection core.** `packet_io`, `inbound`, `outbound`, `shared_frames`, `writer_signal`
  and `writer_wakes`. Each crate that talks to a peer uses it.
- **The client login.** `join`, `browser`, `identity` and `offline_player_uuid`. The function
  `offline_player_uuid` uses no Bevy, but it is in `client.rs`. Its users are `engine_login`,
  `engine_access`, `vanilla_access` and `client_local_server`.
- **The server listener.** `connect`, `webtransport`, `intent`, the status frame, `proxy_header`,
  `lan`, `forwarding_secret`, `play_pings` and `ping_limits`. Only `server.rs`, `connect.rs` and
  `webtransport.rs` use `socket2`, `wtransport` or `base64`. The users outside the crate are
  `engine_bridge` (`PlayPings`, `PingLimits`), `engine_login` and `engine_server` (the
  forwarding secret), and `server`.
- **The packet events.** `Received`, `Trigger`, `Triggers`, `PacketDispatcher`, `PlayTable`,
  `TableCounts` and `Malformed`. The 27 crates of the table use them, on the server side and on
  the client side.
- **The server edge.** `NetworkPlugin`, `ServerSideConnection`, the event loop, `inbound_rate`,
  `BridgeTelemetry`, `StatusPublisher` and `NetworkSet`. The users are `engine_bridge`,
  `engine_edge`, `engine_login`, `engine_server`, `command_engine`, `vanilla_access` and
  `server`.
- **The client edge.** `ClientNetworkPlugin`, `ClientConnection`, `ClientNetworkSystems`,
  `JoinRequest`, `ConnectionEnded` and the rest of `client.rs`. 21 crates use it. Three more
  crates use only `offline_player_uuid` from `client.rs`.
  `inventory_predict` and `gui_slots` use it, and their trees do not hold `client_session`.

## Proposal

The crates, their names and their layers in the table below are the determination of the
maintainer of 2026-12-13. The order of the steps and the profile rows are also determinations.
The file lists and the dependencies are proposed.

| Crate | Layer | Directory | Content | Predicted `ls src` |
|---|---|---|---|---|
| `mcrs_minecraft_network` | 3, Network | `crates/network/` | the connection core and the client login, with tokio; it builds for wasm32 | 10 |
| `mcrs_minecraft_network_server` | 3, Network | `crates/network/` | the server listener, native only | 11 |
| `mcrs_minecraft_engine_packet_events` | 5, Engine | `crates/engine/core/` | the packet events and the dispatch table | 4 |
| `mcrs_minecraft_engine_connection` | 5, Engine | `crates/engine/host/` | the Bevy edge of a server connection | 7 |
| `mcrs_minecraft_client_connection` | 5, Engine | `crates/engine/client/` | the Bevy edge of a client connection; it builds for wasm32 | about 5 |

### The files of each crate

Proposed:

- `network`: `lib`, `packet_io`, `inbound`, `outbound`, `shared_frames`, `writer_signal`,
  `writer_wakes`, `join`, `identity` and `browser`. `join` gets `offline_player_uuid`. The
  `bevy` feature keeps only the two `Component` derives in `join`.
- `network_server`: `lib`, `listen`, `accept`, `webtransport`, `intent`, `status`,
  `proxy_header`, `lan` and `forwarding_secret`. `accept` is today
  `connect`. `listen::start` takes the settings and a runtime `Handle`. It returns a handle with
  the bound addresses, the certificate hash, the receiver of `RawConnection` and the sender of
  the status frame. The caller owns the runtime. A `bevy` feature adds one `Component` derive, on
  `ForwardedIdentity`. The play pings and `PingLimits` are in `mcrs_minecraft_move_validate`,
  because they give the acknowledged tick that its move guard reads.
- `engine_packet_events`: `lib`, `received`, `dispatcher` and `table_counts`. `received` holds
  `Received`, `Trigger` and `Triggers`. `dispatcher` holds `PacketDispatcher`, `PlayTable` and
  `Malformed`.
- `engine_connection`: `lib`, `network_plugin`, `connection`, `event_loop`, `inbound_rate`,
  `status_publisher` and `telemetry`.
- `client_connection`: `client.rs` of today, divided into files by concept.

The four directories then hold these crates: `crates/network/` 4, `crates/engine/core/` 13,
`crates/engine/host/` 9 and `crates/engine/client/` 12. The counts of `engine_bridge` (11),
`engine_login` (15), `engine_server` (12), `client_session` (14) and `engine_shared` (14) do not
change.

### The dependencies

Proposed:

| Crate | It depends on | What leaves the tree of a user |
|---|---|---|
| `network` | the crates of today, without `bevy_app`, `socket2`, `wtransport` and `base64`; `bevy_ecs` only for the optional derives | `bevy_app`, `socket2`, `wtransport` and `base64` leave its manifest. `wtransport` and 67 more packages leave the tree of the bot. |
| `network_server` | `network`, tokio, `socket2`, `wtransport`, `base64` | A client crate does not take it. |
| `engine_packet_events` | `bevy_ecs`, `bytes`, `tracing`, `protocol`, `nbt`, `text`; `web-time` on wasm | A crate that reads packets takes no edge, no listener and no tokio. |
| `engine_connection` | `bevy_app`, `bevy_ecs`, `network`, `network_server`, `engine_packet_events` | A client crate does not take the server edge. |
| `client_connection` | `bevy_app`, `bevy_ecs`, `network`, `engine_packet_events` | A server crate does not take the client edge. |

### How the cycle and the tangle break

Proposed:

- Each module of the listener owns the settings that it reads. `accept` owns the limit for each
  address, the proxy upstreams and the send buffer. `intent` owns the status flag, the flag of
  transfers, the receiver of the status frame and the sender of new connections. `status` owns
  the message of the day, the favicon, the player limit and the flag that hides the players.
- `listen` builds these settings. The plugin in layer 5 calls down only.
- The event loop leaves `event.rs` and `metrics.rs`. The dispatcher then uses `Received`, and
  `Received` does not use the dispatcher.
- `impl FromWorld for WriterWakes` is deleted. The orphan rule does not allow its move to layer
  5. The two systems of the bridge hold `Local<Option<WriterWakes>>`. They build it once from a
  resource that holds the runtime handle. The plugin inserts that resource.
- `SharedNetworkState` and its `Arc` end.

### The field leak

Proposed. `deferred` routes a packet. It does not count one. It moves to `PacketDispatcher` as
`Vec<(ConnectionState, i32, Trigger)>`. The dispatcher reads it before `TableCounts::record`.
`set_play` then replaces `TableCounts` and does not take and restore a field. No getter is added.

## The reason for each new crate

Each row names a reason of the table of RFD 51, section "The reasons that are allowed". Each
witness below is measured now, from the `use` lines and the stand-alone trees at
`f41f00b1d5`. The pull request checks each one again on the tree after the cut.

### `mcrs_minecraft_network_server`

- **The cut keeps a dependency out of a user.** Today the stand-alone tree of `client_headless`,
  the root of the bot row, holds `wtransport`, and `network` is its only parent. After the cut,
  the tree loses `wtransport` and 67 more packages: 457 become 389. No crate of that tree uses a
  server item today. Since 2026-12-13, the profile "Bot" of RFD 51 refuses `wtransport`. The
  body of the pull request gives a measurement of compile time as support. It is not the
  evidence.
- **A user takes a capability without the rest.** `client_headless`, `inventory_predict` and
  `gui_slots` take the core and no item of the listener.
- **The code builds for a target that the rest does not.** The core builds for wasm32, and the web
  client needs it. The listener builds only for a native target. Today 14 lines of `lib.rs`
  name `not(target_family = "wasm")`.
- This is the Java edge. The refusal of the profile "Second edge" does not apply. RFD 7 says that
  #1111 can move the listener. This cut is that move.

### `mcrs_minecraft_engine_packet_events`

- **Several crates share a contract.** At most 27 crates that exist use the packet events, on
  the server side and on the client side. Each edge uses them, and so do `vanilla_swing` and
  `chat_server`. The contract holds its invariants without their code. Each frame
  is checked against the table of its state and login version before its event fires. A frame
  that does not decode, or that has bytes left, is counted and gives `Malformed`.
- **A user takes a capability without the rest.** `vanilla_swing`, `vanilla_player_attack` and
  `chat_server` use only `Received`. Their stand-alone trees hold no crate that uses the server
  edge or the client edge.
- **The cut keeps the direction of the layers.** The code is Bevy code: entity events, commands
  and a resource. `AGENTS.md` does not allow it in layer 3. The server edge and the client edge
  both use it, and neither edge depends on the other. Thus it cannot live in one of the edges.

### `mcrs_minecraft_engine_connection`

- **The cut keeps the direction of the layers.** The code is a plugin, systems and observers.
  `AGENTS.md` allows none of them in a `bevy` feature below layer 5. RFD 51 says that the
  witness of this reason is the layer rule. The check after the move is the stand-alone tree of
  `network` and `network_server`: no `bevy` crate. The proxy row of section "The profile rows"
  keeps it true.
- **A user takes a capability without the rest.** `engine_bridge` and `engine_edge` use the
  server edge and no item of the client edge. Today their trees hold `engine_access` only for
  `offline_player_uuid`. Step 2 moves that function to the core, and then the trees hold no user
  of the client edge.

### `mcrs_minecraft_client_connection`

- **The cut keeps the direction of the layers.** The same reason as for the server connection.
- **A user takes a capability without the rest.** `inventory_predict` and `gui_slots` use the
  client edge. Their trees hold no crate that uses the server edge.
- **The code builds for a target that the rest does not.** The client edge builds for wasm32,
  and the web client needs it. The server connection does not build for wasm32, because it
  takes the listener.

## Migration

Each step is one commit. Each commit runs the checks of `AGENTS.md`. The pull request holds this
RFD and the eight steps. Steps 4 to 8 are one migration of `AGENTS.md`, and it closes inside the
pull request. No re-export stays at an old path. Thus the body of the pull request lists each
public path that moves, for users outside the repository. The body also gives the evidence of
each step.

### Steps that make no new crate

These three steps change no crate boundary. They are in progress on the branch of this pull
request. Today `connect`, `intent` and `webtransport` name `SharedNetworkState`, its inner struct
and `StatusPlayers` of `server.rs`. They name no item of `event.rs` or `metrics.rs`. Step 3
removes the two structs and moves `StatusPlayers` to `status`. Then the files of the listener
name no item of the Bevy files, as condition 2 of the layer test of RFD 51 asks. Thus these steps
come first.

1. Fix the field leak in place, as section "The field leak" says. The tests of `metrics` that
   exist cover it.
2. Move `offline_player_uuid` to `join.rs`, and change its 9 imports.
3. Divide `SharedNetworkState` into the settings of each module, and move `StatusPlayers` beside
   the status frame. Delete `impl FromWorld for WriterWakes`, and change the `Local` of the
   bridge. The module cycle and the tangle end in
   this step.

### Steps that make the new crates

The maintainer confirmed this order. A crate of layer 3 cannot depend on a crate of layer 5. Also,
`network_server` depends on `network`. Thus the Bevy code leaves `network` first, then the packet
events, then the listener. A cut of the listener first makes a crate cycle: `server.rs` stays in
`network` and starts the accept loops in `network_server`, which depends on `network`.

4. Cut `engine_connection`. Move `server.rs`, the event loop, `inbound_rate`, the telemetry,
   the status publisher and `NetworkSet`. It depends on `network` with the feature `bevy` until
   step 6, and takes the listener from `network` until step 7.
5. Cut `client_connection`. Move `client.rs`, divided by concept.
6. Cut `engine_packet_events`. Move `event.rs` and the dispatcher of `metrics.rs`. Take
   `Instant` from `std`, and from `web-time` on wasm, as the core does. Change the imports: 63 files under `src/` in 27 crates, and the tests, examples and tools. The four
   crates of section "Problem" name the new crate in their manifests.
7. Cut `network_server`. Move the files of the listener. Move `socket2`, `wtransport` and
   `base64` out of the manifest of `network`.
8. Reduce the feature `bevy` of `network` to the derives. Move `tests/it`, which needs `bevy`, to
   the crate whose code each test drives. Add the profile rows. Write the notes of section
   "Supersedes and amends". Update `docs/crates.md`.

After step 8, run the stand-alone tree of `network` and of `network_server`, and grep for
`^bevy`. Both give 0 lines. The unified tree is not the evidence, because it holds the features of
the whole workspace.

## The profile rows

Step 8 adds two rows to `crates/profiles.json`.

| Profile | Root crate | It refuses | It keeps true |
|---|---|---|---|
| bot | `mcrs_minecraft_client_headless` | `wtransport` | the listener stays out of the client |
| proxy | `mcrs_minecraft_network_server` | `bevy*` | the core and the listener stay without Bevy |

The maintainer added `wtransport` to the row "Bot" of the table "The profiles" of RFD 51 on
2026-12-13. The bot row names `wtransport` and not
`socket2`, because `tokio` and `quinn` also take `socket2`. The proxy row names
`network_server`, because its tree holds `network`. A row on `network` alone already passes today
and shows nothing new.

## Supersedes and amends

This RFD supersedes no RFD as a whole. RFD 1 has no partial supersession. Thus step 8 adds a dated
note to each published RFD below. It does not change their text.

- **RFD 51, section "The crates above 15 today".** The redesign of `network` is this RFD. The
  note gives the new count, 10. It also corrects a number of section "What is known": ten
  modules of `network` are behind a feature, not four.
- **RFD 50, section "Two crates beside the three".** RFD 50 gave a count as one reason for
  `key_exchange` and `session`. RFD 51 does not accept a count as a reason. This RFD does not
  reopen the two crates. `session` keeps `ureq` out of a user that only relays frames, as RFD 50
  says. The note also says where the pieces of RFD 50 go. The client side in `join.rs` and the
  cipher in `packet_io` stay in the core. The forwarding secret moves to `network_server`.
- **RFD 7, the split of `engine_login`.** RFD 7 says that the list of `engine_login` is final only
  after #1111, because #1111 can move the listener. RFD 7 is in prediscussion, so step 8 corrects
  its text. The listener moves to `network_server`, and the Bevy server edge to
  `engine_connection`. `engine_login` keeps its 15 entries.

This RFD is step 0 of #1111 for its crates. It differs from the first Decision of #1111 in four
points. On 2026-12-13, the Decision and step 4 of #1111 were changed to point at this RFD.

- #1111 names two crates, `engine_network` and `client_network`. This RFD names four crates. The
  listener and the packet events are crates of their own, for the reasons above.
- The names are `engine_connection` and `client_connection`. A user then reads `network` as one
  crate of layer 3 only.
- #1111 drops the feature `bevy`. This RFD keeps it for the derives, as `AGENTS.md` allows.
- #1111 asks for a plain `serve::accept(stream, config)`, the twin of `join`. This RFD puts the
  accept path in `network_server` and gives `listen::start`. The public accept of one stream for
  a proxy stays step 3 of #1111.

## Options not chosen

- **Keep the Bevy code behind `bevy` and divide the files.** It breaks the feature limit of
  `AGENTS.md`. A module behind a feature counts as an entry (RFD 51).
- **A subdirectory of `src/`, or a merge of `connect`, `webtransport` and `intent`.** RFD 51 names
  both as evasions.
- **Move only the Bevy code out.** `network` then holds 18 entries, and `wtransport` stays in the
  tree of each client.
- **A dispatcher without Bevy in layer 3.** It is an abstraction without a user. No proxy validates
  frames today.
- **The server edge in `engine_server` or `engine_bridge`.** `engine_server` depends on
  `engine_login`, `engine_bridge` and `engine_edge`, which use the edge. Thus the move makes a
  cycle, and `engine_server` gets 18 entries. `engine_bridge` gets 17 entries. Each is a 16th
  entry, and RFD 51, determination 5, asks for a redesign.
- **The client edge in `client_session`.** It gets 18 entries, a 16th entry. `inventory_predict` and
  `gui_slots` take the edge without the session.
- **One crate of layer 5 for both edges.** It puts the native listener into the wasm build and
  into the bot.
- **Keep `impl FromWorld for WriterWakes` behind the feature.** It is Bevy logic, and it is the
  back edge of the tangle.
- **The names of the first text of #1111, `engine_network` and `client_network`.** Rejected. The
  crates hold the Bevy edge of a connection, and their main types are `ServerSideConnection` and
  `ClientConnection`.
- **`mcrs_minecraft_packet_events`, without `engine_`.** Rejected. The crate is in
  layer 5, and `engine_` marks that layer, as in `engine_shared`.

## Risks

- About 50 manifests change. A feature of one crate can hide Bevy in layer 3 through the unified
  tree. The stand-alone trees and the proxy row are the check.
- The order of drop. The resource of the plugin must keep the runtime alive. Today the shared
  state holds the runtime only for this reason.
- Steps 5 and 6 need a build for wasm32.
- `AGENTS.md` asks for a split of a pull request above about 3k added lines, or across more than
  one crate group. This pull request crosses the groups `network` and `engine`. Most of its lines
  are moves. The maintainer decided that one pull request holds the change. The body of the pull
  request gives the evidence of each step.

## Out of scope

- The reader that carries the decode limits, the duplicate types and the codec traits for Java
  and Bedrock. They stay steps of #1111.
- The findings of time in tests. `AcceptGate` and `TokenBucket` take `now` as a parameter.
  `packet_io`, `join` and the integration tests need their own issue.
- The `Mutex` and the `Arc` of the accept gate in `connect.rs`.

## Open questions

None. The maintainer answered the three questions of the first text on 2026-12-13. Section
"Status" records the answers.

## What would reopen this

- A proxy or a second edge that needs the dispatch table without Bevy.
- A user that takes the server connection and the client connection together in each build.
- A measurement that shows no gain for the bot when `wtransport` leaves its tree.
- A `src/` of one of the five crates above 15 entries.

## Objections

The review pass of RFD 1 has not run. A second reader that did not write this RFD reads it before
the maintainer publishes it. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 2: Mission, principles and values, principle "Architecture before metrics".
- RFD 7: Crate map of the engine layer. `docs/rfd/0007-engine-crate-map.md`.
- RFD 50: The crates of the online login. `docs/rfd/0050-online-login-crates.md`.
- RFD 51: Crate boundaries by capability. `docs/rfd/0051-crate-boundaries.md`.
- RFD 52: Text model with natural recursion. `docs/rfd/0052-text-model.md`.
- #1111, #566.
- `crates/profiles.json`, `docs/crates.md`.

## Status

2026-12-13: the author proposes this RFD. The maintainer approved the crate map on the same day.
The state is discussion.

2026-12-13: the maintainer answered the three open questions of the first text.

1. The question whether the profile "Bot" refuses `wtransport`: yes. The maintainer added
   `wtransport` to the row "Bot" of RFD 51. A compile timing in the body of the pull request is
   support, not the evidence. The refusal ends when a native client dials a server over
   WebTransport.
2. The question whether one pull request covers the split rule of `AGENTS.md` for this change:
   yes, by the word of the maintainer. The body of the pull request lists each public path that
   moves and gives the evidence of each step.
3. The question on the names and the order of the steps of the new crates: the names
   `network_server`, `engine_packet_events`, `engine_connection` and `client_connection` stand.
   The order of steps 4 to 8 stands, because a crate of layer 3 cannot depend on a crate of
   layer 5 in any commit. The feature `bevy` of `network` keeps only the derives.

2026-12-13: steps 1 to 8 are done on the branch of the pull request. The entries of `src/` match
the prediction: `network` 10, `network_server` 11, `engine_packet_events` 4 and
`engine_connection` 7. `client_connection` holds 6. The stand-alone trees of `network` and
`network_server` hold no `bevy` crate. The stand-alone tree of `client_headless` holds 386
packages and no `wtransport`, not the 389 of the prediction. The cause of the difference is not
measured. The test `tests/it` of `network` drives only `join`, so it
stays in `network` and no longer needs the feature `bevy`. The state stays discussion until the
review pass of RFD 1 runs and the maintainer publishes this RFD.
