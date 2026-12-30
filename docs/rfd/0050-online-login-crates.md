# RFD 50: The crates of the online login and the table of login packets

- Authors: andreypfau
- State: published
- Labels: crate, protocol, network

This RFD proposes the crates, the dependencies and the packet table that an online login needs
for the protocol versions 26.3 and 26.4. It also says who runs the login sequence and where the
cipher sits. It says how the call to the session server leaves the library. Read it in these
cases:

- before you add a crate that holds a key, a cipher or a digest of the login;
- before you add a dependency to a wire crate;
- before you add a protocol version to the LOGIN state.

The maintainer approved the dependencies `x25519-dalek`, `aes`, `cfb8`, `rsa` and `sha1`, which
can enter the workspace, and `hmac` and `sha2`, which stay. The maintainer also approved the
design of this RFD and answered its four questions. The section "Determination" lists the
decisions. Names of the crates that exist today drop the
prefix `mcrs_minecraft_`. The three new crates have their full names.

## Problem

`docs/spec/login.md` states the online login of both versions: the RSA form of 26.3, the X25519
form of 26.4, and the two calls to the session server. The code does not follow it.

- The server accepts only a login in offline mode. The cipher layer does not exist. The key
  exchange of both forms and the session calls do not exist (LOGIN-CFG-002, LOGIN-KEY-001 to
  LOGIN-KEY-007, LOGIN-SES-001 to LOGIN-SES-007).
- The client cannot join a server in online mode (LOGIN-SES-003, LOGIN-SES-010).
- The table of LOGIN packets mixes the two versions. The base table types the key packets with
  the layout of 26.3 and the names of 26.4. `SwitchMode::of` selects the switch mode with a
  `match` on the protocol version. A third version, or a fix of one row, touches both.

A proxy, a bot or a minigame server must be able to take the login without the rest. A proxy
needs the X25519 form and the cipher, and it does not need RSA. A bot needs the client side, and
it can run in a browser, where no session call exists.

## What is known

The author read these facts at commit `5ceec758d`. Each number comes from the command next to
it.

- These crates have these newest stable versions on crates.io. The command is
  `curl -sS https://crates.io/api/v1/crates/<crate>`, then the field `max_stable_version`:
  `aes` 0.9.4, `cfb8` 0.9.1, `x25519-dalek` 3.0.0, `rsa` 0.10.0, `sha1` 0.11.0, `hmac` 0.13.0,
  `sha2` 0.11.3 and `ureq` 3.6.0.
- The requirements of these versions come from `.../crates/<crate>/<version>/dependencies`.
  `aes` and `cfb8` need `cipher` 0.5. `x25519-dalek` needs `rand_core` 0.10 and
  `curve25519-dalek` 5. `rsa` needs `rand_core` 0.10 and `digest` 0.11, and it has `sha1`
  as an optional dependency. `sha1` and `hmac` need `digest` 0.11.
- `Cargo.lock` holds `rand_core` 0.6.4, 0.9.5 and 0.10.0, `digest` 0.11.3, `hmac` 0.13.0,
  `sha1` 0.11.0 and `sha2` 0.11.0. The command is `grep -n 'name = "rand_core"' -A1 Cargo.lock`.
  The workspace `rand` 0.10.0 uses `rand_core` 0.10.0.
- `ureq` 3.4 is a workspace dependency. Its default features are `rustls` and `gzip`. The
  command is `curl -sS https://crates.io/api/v1/crates/ureq/3.4.0`, then `features`. Two crates
  use it, `client_jar` and `client_entity_view`, and the second one outside wasm only. The
  command is `grep -rn ureq --include=Cargo.toml crates`.
- `extend_packet_table!` in `protocol` builds a table that extends a base table. The two
  game tables use it. The LOGIN tables do not. The base LOGIN tables type their rows with the
  layouts of 26.3 for the key packets and for `login_finished`.
- `SwitchMode::of` and `PROTOCOL_26_3` are in the `network` crate. The callers are `join.rs`,
  `intent.rs`, `packet_io.rs`, and tests and tools of other crates.
- `docs/spec/login.md` states the rules that the crates implement: LOGIN-KEY-001 to
  LOGIN-KEY-008, LOGIN-SEQ-004 to LOGIN-SEQ-006, LOGIN-SW-001 to LOGIN-SW-006 and
  LOGIN-SES-001 to LOGIN-SES-011. `docs/spec/compression.md` states FRAME-010 and FRAME-011.
- No fact here is a measurement of time or memory. The statements about cost below are
  assumptions.

## The proposal

### Three wire crates

Each crate is in the layer Wire. It has no Bevy, no tokio and no file access. It is `no_std`
with `alloc`, unless a dependency forbids it. The commit message of the crate names the
dependency that forbids it. Each crate takes the random source and the time from its caller.

| Crate | Content | Dependencies |
|---|---|---|
| `mcrs_minecraft_cipher` | One AES-128 CFB8 state for one direction, and the pair of a key and an initial vector. It encrypts and decrypts a slice in place. FRAME-010. | `aes`, `cfb8` |
| `mcrs_minecraft_login_x25519` | The encoded keys, the key agreement, the key derivation, the signature, the authentication digest and the initial vectors. LOGIN-PKT-006, LOGIN-KEY-002 to LOGIN-KEY-006. | `x25519-dalek`, `hmac`, `sha2` |
| `mcrs_minecraft_login_rsa` | The RSA key pair of the server, the decryption of the two values of `key`, and the SHA-1 text. LOGIN-SEQ-005, LOGIN-SES-002. | `rsa`, `sha1` |

The reasons for each cut:

- The cipher is its own crate because both forms use it, and a user that relays frames needs
  neither key exchange. A recorder or a relay that reads frames takes `protocol` and not the
  cipher.
- The two key forms are two crates because they share no key and no state (LOGIN-VER-003). A
  proxy for 26.4 does not take `rsa`, a large dependency with big-integer code.
- The crates hold no packet struct. The packets stay in `protocol`, with bytes in their fields.
  The three crates give meaning to those bytes.

### Two crates beside the three

The `network` crate would hold too many entries with the key exchange and the session call. So
two more crates take them out of `network`.

| Crate | Layer | Content | Dependencies |
|---|---|---|---|
| `mcrs_minecraft_key_exchange` | Wire | The exchanges of both forms for the server and the client, and the cipher keys that they establish. It is `no_std` with `alloc`. | `cipher`, `login_x25519`, `login_rsa`, `rand` |
| `mcrs_minecraft_session` | Network | The requests of the two session calls and of the services keys, the classification of the answers, and the blocking call outside wasm. | `protocol`, `profile_key`, `serde`, `serde_json`, `ureq` |

`key_exchange` has its own users, an engine that runs the server side and a client that runs the
other side. `session` owns `ureq`, so `network` does not take it. A user that only relays frames
takes neither crate.

### Dependencies that the proposal does not add

- No `hkdf`. LOGIN-KEY-003 uses a salt of fixed length and four outputs of at most 32 bytes. Each
  output is the first block of the expand step. So the key derivation is two calls of HMAC for
  each key, with the `hmac` crate that the workspace already holds. A crate would add a
  dependency for a few lines.
- No `ed25519` and no signature crate. The field `signature` of the 26.4 `key` is an HMAC. No
  side signs with a public key (LOGIN-KEY-004). The check is the constant-time verify of HMAC.
- No Base32 crate. LOGIN-KEY-005 encodes 25 bytes, which are five groups of five bytes, with the
  alphabet of RFC 4648 section 7 and no padding. The encoder is about fifteen lines in
  `login_x25519`.
- No ASN.1 crate for the key of LOGIN-PKT-006. The 44-byte form is a fixed prefix of 12 bytes and
  32 bytes of the public value. The decoder compares the prefix, and it knows the prefix of the
  46-byte form and of the X448 key. The 26.3 public key in DER is made by `rsa`, with its feature `encoding`. That feature brings
  `pkcs1`, `pkcs8` and `spki`.
- No `openssl` and no `rustls` for the cipher layer. The cipher layer is not TLS.

### The generation of `rand_core`

`x25519-dalek` 3.0.0 and `rsa` 0.10.0 both need `rand_core` 0.10. The workspace already holds
that generation through `rand` 0.10. The proposal uses no older version of either crate,
because `x25519-dalek` 2 and `rsa` 0.9 bring `rand_core` 0.6 as a second copy. A caller of
`login_x25519` and `login_rsa` passes a cryptographic random source of `rand_core` 0.10. The salt
of LOGIN-KEY-001, the key pairs and the shared secret of the client come from it.
`x25519-dalek` has the feature `getrandom`, and the proposal leaves it off.

The server key pair of LOGIN-KEY-007 serves many logins. So `login_x25519` uses the static
secret type of `x25519-dalek`, with its feature `static_secrets`, and not the one-use type.
Only the static type can be built from fixed bytes, so the known-answer vectors run through the
same agreement as a login.
The client generates the same key pair type and uses it for one login. The one-use type would
need a second key pair type for no gain.

### Who runs the sequence

The engine runs the login sequence, in the crate `engine_login`, at the tick. The reasons are
in the rules:

- The verification of LOGIN-SEQ-002 runs "at its next tick", and it needs the world: the ban
  lists, the whitelist and the player count.
- The timeout of LOGIN-OTH-004 counts ticks, and it includes the time of the session call.
- The server replaces its key pair at the start of a login (LOGIN-KEY-007). The period is in
  seconds, so the system passes the time of the tick to the call, and `login_x25519` reads no
  clock.

The crates `network`, `key_exchange` and `session` give the pieces and no sequence:

- the state of one key exchange, as a value that the engine owns for each connection;
- the request of LOGIN-SES-003 or LOGIN-SES-005 as a value, and a function that classifies
  the answer (LOGIN-SES-004, LOGIN-SES-006), both without I/O;
- the call to the session server, as a task that a system polls with `check_ready`. The tick
  never waits for it (LOGIN-SES-007);
- the client side of both forms in `join.rs`.

The RSA decryption of 26.3 and the key agreement of 26.4 run in a task, not in the tick. This
is an assumption about cost. No measurement exists yet. In 26.3 the order of the steps is fixed:

1. The reader of the connection stops after the frame `key` (see the next section).
2. A task decrypts the two values of `key`.
3. The engine gives the keys to the reader and to the writer of the connection. The cipher is
   now on, as LOGIN-SEQ-004 requires for the has-joined check and its `login_disconnect`.
4. Only then a second task makes the has-joined call.

So in 26.3 the decryption and the session call are two tasks, and the call never starts before
the cipher is on. In 26.4 the session call comes first, while the connection is plain
(LOGIN-SEQ-006), and the keys are ready at that time.

### The cipher at the frame boundary

The cipher sits after the framing and the compression of the writer, and before the framing of
the reader (FRAME-010). The `packet_io` loops of the reader and of the writer each own one
cipher state for their direction.

A switch applies at a frame boundary (FRAME-011, LOGIN-SW-001, LOGIN-SW-003). The first byte
after the last byte of the switch frame is the first byte that uses the new state. This
includes bytes that the reader already holds in its buffer. The announcement of compression in
`packet_io` is a message from the engine to the reader and to the writer. The engine knows the
value when it sends the message. The cipher of 26.3 differs in one point. The reader must
switch when it reads `key`, and the key arrives later, from the decryption. So the reader holds
after the frame `key`. It does not decode the next byte until the engine gives the key. This is a second kind of switch, a hold, and the compression path does not have it.
In 26.4 the check of the session server runs while the connection is plain, and the
switch frame is `options_applied` (LOGIN-SW-003). The keys exist long before that frame. So
26.4 needs no hold, and it uses the path of compression with its two switch modes.

### Configuration

The login settings enter through the plugin (LOGIN-CFG-002, LOGIN-CFG-004, LOGIN-SES-001):

- the login mode: online, offline or forwarded, with the default of LOGIN-CFG-002;
- the property `prevent-proxy-connections`;
- the key rotation period (LOGIN-CFG-004);
- the has-joined URL of the session server; the join URL is a setting of the client join;
- the source of the services keys: a URL, off or the default. With the default, the server asks the
  Minecraft services only when the has-joined URL is the default one. The keys of the Minecraft
  services do not sign the profile keys of another session server. A server with no services keys
  ignores each chat session (CHAT-SES-002, step 3).

The plugin does not read an environment variable or a file. The server binary maps three
properties of `server.properties` to these settings. A configuration that turns on both
forwarding and online mode is an error (FWD-CFG-002). `LoginMode` is one value, so the plugin has no
form for that configuration. The server binary finds it when it reads its settings, before it opens a
port. `NetworkPlugin` owns the login mode and publishes it as a resource, and the login reads it.

### The session call and the web client

The proposal makes the call with `ureq`, on the task pool. Its default TLS is `rustls`, so the
call needs no C library. `ureq` is a workspace dependency. The maintainer approved it for
`mcrs_minecraft_session` (determination 1).

On wasm the library has no session call. A client for wasm treats the join as a request that did
not complete. Then the reason is `disconnect.loginFailedInfo.serversUnavailable` (LOGIN-SES-004,
row 6). A web client joins a server in offline mode. The keys, the cipher and the digests compile
for wasm, because they are pure code. An embedder that replaces the join URL (LOGIN-SES-001) does
not change this, because the HTTP client is absent, not the URL.

### The table of login packets

The proposal gives LOGIN a base table. It adds one table for each version, and that table extends the base.

- The base table types the rows that both versions share, with one layout: `login_disconnect`,
  `setup_compression`, `custom_query`, `cookie_request`, `hello`, `custom_query_answer`,
  `login_acknowledged` and `cookie_response`. The packet report of the pinned version gives its
  names and ids.
- The table of each version types only the rows that depend on the version. These are
  the key packet in both directions and `login_finished`. The table of 26.4 also types
  `apply_options` and `options_applied`.
- `extend_packet_table!` gets an `absent` list. The list names rows of the base names that a
  version does not have. In 26.3 the list holds `apply_options` and `options_applied`. A row in
  the list decodes as an unknown id. A build error shows a name in the list that is not a row,
  or that a table also types.
- A value `LoginVersion` holds one row for each version: the protocol version, the tables, the
  switch mode and the key form. `LoginVersion::of(protocol_version)` finds the row by equality.
  It never compares two versions by order (LOGIN-VER-002, LOGIN-VER-003). `switch_mode()` and
  `key_form()` read the row. The constant `PROTOCOL_26_3` moves into the row of 26.3. The row
  of the own version reads the protocol version from `mcrs_minecraft_core::VERSION`.
- `SwitchMode` and the new `KeyForm` live with `LoginVersion`. `SwitchMode::of` goes. The
  pull request that moves its last caller deletes it. The table of 26.4 types the
  `login_finished` with options directly, so no second packet type repeats its id.

## Options that the proposal rules out

- **One crate for login.** It is simple. It makes a user of the X25519 form take `rsa`. It
  also joins two forms that share no state.
- **The cipher in `protocol`.** It saves one crate. It makes every reader of frames depend on
  `aes`, and a relay does not decrypt.
- **The sequence in the network task.** The async task could run the whole login. LOGIN-SEQ-002
  needs the world, and LOGIN-OTH-004 counts ticks. The task would need a second channel into
  the world for each check.
- **A `match` on the protocol version, or a test with `>=`.** It is the present code. Each new
  version adds an arm in several files, and LOGIN-VER-003 forbids the order test.
- **A full copy of the LOGIN table for each version.** The 13 rows of LOGIN-PKT-001 and LOGIN-PKT-002 repeat. A fix of one
  row can miss the other copy.
- **`openssl` or the platform crypto.** It adds a C dependency and does not build for wasm.
- **A custom RSA and AES.** The cost of a mistake in a cipher is high, and the crates exist.
- **`reqwest` for the session call.** It is async and heavy, and the workspace does not hold it.
  It is a candidate if the maintainer does not approve `ureq`.

The proposal does not rule out one option. The request and the answer of the session call are
plain values (see "Who runs the sequence"). A host with its own HTTP stack can run the call and
give the answer back to the same function. A browser with `fetch` is such a host. This needs no
change to the crates above. The proposal does not build it.

## Migration path

Each step is one pull request. The three crate steps do not touch each other.

1. This RFD, then the specification `docs/spec/login.md` with the rules LOGIN-SES-001 to
   LOGIN-SES-011.
2. `mcrs_minecraft_cipher`, with its test on the encrypted vector of LOGIN-KEY-008, and the
   cipher in the `packet_io` loops. No caller turns it on yet.
3. `mcrs_minecraft_login_x25519`, with the whole vector of LOGIN-KEY-008 in a fixture file.
4. `mcrs_minecraft_login_rsa`, with the SHA-1 vectors of LOGIN-SES-002.
5. The table: `LoginVersion`, the tables of the versions and `absent`. This pull request deletes
   `SwitchMode::of`. It runs alone in `protocol` and
   `network`, and no other change to these two crates is open at the same time.
6. The session call, the client side of both forms in `join.rs`, the login sequences in
   `engine_login`, the three properties and the startup error. This step can split by side.
   The client comes first, and the server second.

At most three migrations are open at once. This one adds code and deletes the old path in step 5.

## Questions for the maintainer

1. Does `ureq` enter `mcrs_minecraft_session`, for the session call outside wasm? The other option is `reqwest`.
   Answer: `ureq` enters the crate (determination 1).
2. Does mcrs read the discovery document of LOGIN-SES-001? The other choice is the two default
   URLs. The proposal uses the defaults, with a setting to replace each.
   Answer: two constant URLs, each with a setting (determination 2).
3. What is the default of the online mode in the plugin? LOGIN-CFG-002 says true for the server
   property. A test or an example then needs the session service, unless it turns the mode off.
   The proposal gives the plugin the default of the property and lets the fixtures set false.
   Answer: online mode is on by default, and `LoginMode::Offline` turns it off
   (determination 3).
4. Does a login flood need a cap on open session calls? Each open call holds a pool thread for
   up to about ten seconds (LOGIN-SES-007). The proposal adds a cap as a setting of the plugin.
   No measurement exists.
   Answer: the plugin has a cap with the default 4, and the has-joined stage enforces it
   (determination 4).

## What would reopen this

- A measurement that shows one of two results. The RSA decryption or the key agreement does not
  fit in a task, or the open session calls starve the task pool.
- A third protocol version whose key form fits neither of the two forms.
- A decision that the web client must join online servers.
- A change of the session service that makes the discovery document necessary.
- A new version of `x25519-dalek` or `rsa` that changes the generation of `rand_core` again.

## Objections

The pass of a second agent, as RFD 1 requires, has not run yet. These are the objections of the
author. Each one stands.

- Three small crates are three entries in `docs/crates.md` for about a thousand lines. It stands.
  The reasons for the cuts are above, and each crate has a different set of users.
- The `absent` list adds a new feature to a macro for two names. It stands. A hand-written
  `Unknown` check for 26.3 would be the order test that the specification forbids, in another
  place.
- The statement that the key crates are `no_std` is not checked for `rsa` 0.10.0. The commit of
  the crate states what a dependency forbids.

## Determination

The maintainer approved the dependencies and the design in conversation, and decided these
points.

1. **`ureq` is the HTTP client of `mcrs_minecraft_session`.** The crate uses it outside wasm.
   `reqwest` stays ruled out.
2. **The session server has two constant URLs.** They are the join URL and the has-joined URL.
   The client holds the join URL in its join input. The server holds the has-joined URL in its
   login settings. Each has a setting that replaces it. mcrs does not read the discovery
   document.
3. **Online mode is on by default.** The plugin takes the default of the server property.
   `LoginMode::Offline` turns it off, and the fixtures and embedded servers use it.
4. **The cap on open session calls is 4 by default.** The has-joined stage enforces the cap.
   A call above the cap waits in the stage. The call runs on its own thread, not on the task
   pool, so a stalled call does not starve the pool.
5. **The caller owns the HTTP agent.** The server stage and the client join input hold the agent
   of the session calls. The library has no global agent.
6. **The network plugin asks for the services keys, and joins do not wait for them.** The server
   ignores a chat session that arrives before the keys (CHAT-SES-002, step 3). The first retry
   comes after one second, so a short fault costs few players their session. A gate on the joins
   stays ruled out: an outage of the services would then close the server.

   A later change that relays chat sessions must keep such a session and check it when the keys
   arrive. These conditions then apply:
   - The state of CHAT-CHK-004 runs from the arrival of the session. The client counts its
     signatures from that moment, so a state that starts later refuses each later message.
   - Until the check, the server sends the messages of the player with no signature and does not
     relay the session (CHAT-SES-006).
   - The check runs when the keys change and when a player with such a session enters a dimension.

The second-agent pass of RFD 1 did not run before this determination. The maintainer decided
without it.

## References

- `docs/spec/login.md`, sections 9, 10 and 11.
- `docs/spec/compression.md`, FRAME-010 and FRAME-011.
- `docs/spec/proxy-forwarding.md`, FWD-CFG-002.
- RFD 14, the crate rule.

## Status

2026-12-13: a note of RFD 53 (`docs/rfd/0053-network-crates.md`) on section "Two crates beside
the three". That section gives a count of entries as one reason for `key_exchange` and
`session`. RFD 51 does not accept a count as a reason. RFD 53 does not reopen the two crates:
`session` keeps `ureq` out of a user that only relays frames, as this RFD says. After RFD 53, the
client side in `join.rs` and the cipher in `packet_io` stay in `mcrs_minecraft_network`. The
forwarding secret moves to `mcrs_minecraft_network_server`.
