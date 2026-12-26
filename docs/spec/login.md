# The LOGIN protocol: behavioural specification

Version: see `assets/minecraft/version.json`.

| Field | 1.21.7 to 26.3 | 26.4 |
|-------|----------------|------|
| Switch mode | immediate switch | acknowledged switch |
| Key form | RSA form | X25519 form |

This document states the LOGIN state of the game protocol for two forms, the form
of 26.3 and the form of 26.4. The protocol versions from 769 (1.21.4) to 777 (26.3)
use the form of 26.3, with the differences of LOGIN-VER-004. The protocol version
in the handshake selects the packet table, the switch mode and the key form
(LOGIN-VER-002, LOGIN-VER-003).

This document also states the handshake that leads to LOGIN. The frame format,
compression and the cipher layer are in `compression.md`. This document states
when each side switches them on.

This document states only what a client, a server or a packet capture can see.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**: the two sides of one connection.
- **Vanilla server**, **vanilla client**: the game's own server and client.
- **Direction**, **clientbound**, **serverbound**, **VarInt**, **frame**,
  **threshold**, **compression**, **cipher layer**: as `compression.md`, section
  0.1, defines them.
- **State**: the packet table that applies to a direction. The states in this
  document are HANDSHAKE, LOGIN, CONFIGURATION and PLAY.
- **Handshake**: the first serverbound packet of a connection, `intention`, in the
  HANDSHAKE state.
- **Intent**: the field of `intention` that selects the next state.
- **Online mode**: a login in which the server authenticates the player with the
  session server. It switches the cipher layer on.
- **Offline mode**: a login in which the server does not authenticate the player.
  It does not switch the cipher layer on.
- **Session server**: the public web service that authenticates a player's
  session. The client calls it to join a server. The server calls it to check
  that join.
- **Embedder**: the program or the person that starts a client or a server and gives it
  its inputs.
- **Account**: the name, the profile id and the access token of the player of a client
  (LOGIN-SES-010).
- **Access token**: an opaque text that the session server accepts as proof of an account.
  The embedder gives it to the client.
- **Server hash**: the text that identifies one login to the session server (LOGIN-SES-002).
- **Join request**: the HTTP request in which the client tells the session server that it
  joins a server (LOGIN-SES-003).
- **Has-joined request**: the HTTP request in which the server asks the session server
  whether the client joined (LOGIN-SES-005).
- **Client address**: as `connection-limits.md`, section 0.1, defines it.
- **LAN world**: a world that the client found in a LAN announcement and shows in its
  server list as a LAN world.
- **In-process connection**: a connection between a client and a server in one
  process. It has no socket. The integrated server of single-player uses it for
  the host player.
- **Integrated server**: the server that runs inside a client, for single-player
  and for a world open to LAN.
- **Owner**: the player of the client that runs the integrated server.
- **Key form**: the way in which the two sides get the keys of the cipher layer in
  online mode. The key form is the RSA form or the X25519 form.
- **RSA form**: the key form of 26.3. The server sends an RSA public key. The client
  sends a random key that it encrypts with that public key.
- **X25519 form**: the key form of 26.4. Each side makes an X25519 key pair. Both sides
  derive the keys from the shared result of the two pairs (LOGIN-KEY-001 to LOGIN-KEY-007).
- **Shared secret**: in the RSA form, a random 16-byte key that the client makes in
  online mode.
- **Agreed secret**: in the X25519 form, the 32-byte result of the key agreement
  (LOGIN-KEY-002).
- **Key data**: the clientbound packet that starts the key exchange, `hello` (26.3) or
  `key` (26.4), and its fields.
- **Salt**: the Long that the server sends in the 26.4 `key`. It is new for each login.
- **Side A**, **side B**: the two roles of the X25519 form. The server is side A. The
  client is side B.
- **Encoded key**: an X25519 public key in the X.509 SubjectPublicKeyInfo form of
  LOGIN-PKT-006.
- **Name of a side**: the text that names a side in the key derivation. The name of side A
  is the server id of `key`. The name of side B is the name in `hello`.
- **Connection parameters**: the text `a=<name of A>;b=<name of B>;protocol=<protocol
  version>`, in decimal digits.
- **Authentication parameters**: the text `a=<name of A>;b=<name of B>`.
- **Key set**: the four keys that LOGIN-KEY-003 derives: two stream keys, the
  authentication key and the integrity key.
- **Signature**: the 32-byte integrity digest that the client sends in the serverbound
  `key` (LOGIN-KEY-004).
- **Authentication digest**: the text that both sides send to the session server in the
  X25519 form (LOGIN-KEY-005).
- **Initial vector pair**: the two 16-byte initial vectors of the cipher layer, one for
  each direction (LOGIN-KEY-006).
- **Digest separator**: the byte `0x2B`, the character `+` in ASCII.
- **Announcement**: a packet that tells the client about a new layer state:
  `login_compression` (26.3), `hello` with key data (26.3), `setup_compression`,
  `apply_options` or `login_finished` (26.4).
- **Acknowledgement**: a packet that the client sends after it applies an
  announcement in 26.4: `options_applied` or `login_acknowledged`.
- **Switch mode**: the rule that sets when each side switches compression and the
  cipher layer on.
- **Immediate switch**: the switch mode of 26.3. Each side switches a layer on for
  both directions directly when it sends or receives the related packet.
- **Acknowledged switch**: the switch mode of 26.4. The server announces a layer.
  The client switches its inbound direction, sends an acknowledgement, and then
  switches its outbound direction. The server switches both directions when it
  receives the acknowledgement.
- **Option flags**: the one-byte bit set of 26.4 that names layers (LOGIN-PKT-004).
- **Last plain frame**, **first encrypted frame**: the frames on the two sides of
  the cipher switch point in one direction.
- **Last uncompressed frame**, **first compressed frame**: the frames on the two
  sides of the compression switch point in one direction.
- **Terminal packet**: a packet after which the receiver decodes no more frames
  in the current state (LOGIN-PKT-005).
- **Entry**: the step in which a connection goes from CONFIGURATION to PLAY and the player comes
  into the world (LOGIN-JOIN-004).
- **Spawn preparation**: the step of CONFIGURATION in which the server finds the position of the
  player and loads the entry columns (LOGIN-JOIN-002).
- **Prepared position**, **prepared dimension**, **prepared rotation**: the results of the spawn
  preparation.
- **Entry columns**: the columns near the prepared position that LOGIN-JOIN-002 states.
- **Join distance**: a setting of the server, in columns (LOGIN-JOIN-002).
- **Column**: as `generation-stages.md`, section 0.1, defines it.
- **Online player**: as `command-list.md` defines it.
- **Tick**: one step of the server game loop. A server that is not overloaded runs
  20 ticks in one second.
- **Unit**: a group of actions that the server does with no other action between them. No tick, no
  command, no change of a list and no step of another connection comes inside a unit
  (LOGIN-SEQ-007).

### 0.2 Wire types

| Type | Form |
|------|------|
| VarInt | `compression.md`, section 0.1 |
| String (n) | a VarInt byte count, then UTF-8 bytes. The byte count is at most `3 × n`. The text holds at most `n` UTF-16 code units |
| Identifier | a String (32767) that holds `namespace:path` |
| UUID | 16 bytes: the high 64 bits, then the low 64 bits, both big-endian |
| Boolean | 1 byte: `0x00` false, `0x01` true. A writer writes only these two bytes. A reader takes each other byte as true, as `item-stack.md`, STK-SHP-002, states and experiment E46 there confirms |
| Byte | 1 signed byte |
| Unsigned Short | 2 bytes, big-endian |
| Long | 8 bytes, signed, big-endian |
| Byte Array | a VarInt byte count, then the bytes. The count is at most the number of bytes that remain in the packet |
| Byte Array (n) | a Byte Array whose count is at most `n` |
| Fixed bytes (n) | exactly `n` bytes, with no count |
| Optional X | a Boolean, then an X when the Boolean is true |
| Rest | all the bytes that remain in the packet |

### 0.3 Provenance and confidence

This document uses the provenance labels of `registry.md`, section 0.3.

### 0.4 Artefacts cited

- `assets/mcrs/reports/packets.json`: the packet id report. Its LOGIN section gives
  the packet ids of the 26.4 table (LOGIN-PKT-001, LOGIN-PKT-002). No artefact in
  the repository gives the 26.3 table.

### 0.5 ID prefixes

| Prefix | Subject |
|--------|---------|
| `LOGIN-VER` | protocol versions and the switch mode of a connection |
| `LOGIN-HS` | the handshake that leads to LOGIN |
| `LOGIN-PKT` | packet ids and field layouts |
| `LOGIN-CFG` | server inputs |
| `LOGIN-KEY` | the key exchange of the X25519 form |
| `LOGIN-SEQ` | the order of packets in a login |
| `LOGIN-SW` | the switch points of compression and the cipher layer |
| `LOGIN-OTH` | disconnect, custom queries, cookies, timeouts |
| `LOGIN-ERR` | errors and edge cases |
| `LOGIN-SES` | the HTTP calls to the session server, and the account of the client |
| `LOGIN-JOIN` | the steps of CONFIGURATION and the entry to PLAY |
| `LOGIN-SES-DEV` | intentional deviations from the rules of the session calls |
| `LOGIN-HS-DEV` | intentional deviations from the rules of the handshake |
| `LOGIN-JOIN-DEV` | intentional deviations from the rules of the entry to PLAY |
| `LOGIN-JOIN-E` | the experiments of section 14 |

### 0.6 Scope

In scope:

- the handshake for intents 2 and 3;
- all LOGIN packets in both directions;
- the login sequences and the switch points;
- the server inputs that change them;
- the key exchange of both key forms, with the keys, the digests and the failures;
- the join request and the has-joined request, and the source of the access token;
- the texts of a close by the server, in each state (LOGIN-OTH-005);
- the order of the steps of CONFIGURATION, the spawn preparation and the entry to PLAY, up to the
  `login` packet.

Out of scope:

- the STATUS state;
- the content of the registry packets of CONFIGURATION (`registry.md`, section 8);
- the fields and the order of the PLAY packets that follow `login`;
- the way in which an embedder gets or renews an access token, for example the launcher
  sign-in;
- the other calls to the session server and to the web services of the game, for example the
  lookup of a profile by id;
- the content of a custom query.

### 0.7 Names that appear in this document

The document names data, never code. It uses these names of the game:

- packet names from the packet report, for example `login_finished`;
- protocol type names (`VarInt`);
- keys of `server.properties`, for example `network-compression-threshold`;
- names of public algorithms and their standards, for example X25519 (RFC 7748),
  HKDF (RFC 5869), HMAC-SHA256 and AES in CFB8 mode;
- translation keys of disconnect reasons, for example
  `multiplayer.disconnect.slow_login`;
- the names of the HTTP interface of the session server: the members of the JSON bodies, the
  keys of the query, the header names and the values of the member `error`, for example
  `serverId` and `ForbiddenOperationException`.

---

## 1. Versions and switch modes

### LOGIN-VER-001: Protocol versions

| Version | Protocol version | Hexadecimal |
|---------|------------------|-------------|
| 1.21.4 | `769` | `0x00000301` |
| 1.21.5 | `770` | `0x00000302` |
| 1.21.6 | `771` | `0x00000303` |
| 1.21.7, 1.21.8 | `772` | `0x00000304` |
| 1.21.9, 1.21.10 | `773` | `0x00000305` |
| 1.21.11 | `774` | `0x00000306` |
| 26.1, 26.1.1, 26.1.2 | `775` | `0x00000307` |
| 26.2 | `776` | `0x00000308` |
| 26.3 | `777` | `0x00000309` |
| 26.4 | `778` | `0x0000030A` |

- **Behavior:** the client writes its protocol version in the handshake
  (LOGIN-HS-001).
- **Behavior:** the value of 26.4 is the field `protocol_version` of
  `assets/minecraft/version.json`. The table gives the values of the older versions,
  which that file does not hold.
- **Behavior:** the name of a protocol version is the first version name of its row.
  The name of the protocol version `778` is `26.4`.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-VER-002: Switch mode of a connection

- **Inputs:** the protocol version in the handshake.
- **Behavior:**
  - For each value from `769` to `777`, the connection uses the 26.3 packet table,
    the immediate switch and the RSA form, with the differences of LOGIN-VER-004.
  - For the protocol version of 26.4, the connection uses the 26.4 packet table, the
    acknowledged switch and the X25519 form.
  - For another value, the server rejects the login (LOGIN-HS-003).
- **Behavior:** the server selects the mode one time, when it reads the handshake.
  The mode does not change for the life of the connection.
- **Behavior:** a client uses the mode of the protocol version that it sent.
- **Invariants:** a vanilla server accepts only its own protocol version. A server
  that accepts more than one version selects the mode per connection.
- **Translated session:** after LOGIN, a session of a version below `778` uses the
  translation hops of `translation-777.md` and the documents of the lower hops.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-VER-003: Key form of a connection

- **Inputs:** the protocol version in the handshake.
- **Behavior:** the key form follows the protocol version, as this table shows. The
  server and the client use the same table:

| Protocol version | Key form | Rules of the key exchange |
|------------------|----------|---------------------------|
| `769` to `777` | RSA form | LOGIN-PKT-003, LOGIN-SEQ-005, LOGIN-SW-001 |
| the version of 26.4 | X25519 form | LOGIN-PKT-006, LOGIN-KEY-001 to LOGIN-KEY-007, LOGIN-SW-003 |

- **Behavior:** the server finds the row for the protocol version of the handshake. It
  does not compare the version with another version by order. The 26.4 server uses the
  value of the handshake for the `protocol` text of LOGIN-KEY-003 and for the
  signature of LOGIN-KEY-004. It does not use its own newest version there.
- **Behavior:** the key form does not depend on the threshold, on the transfer mark or
  on the property `online-mode`. A connection in offline mode has no key exchange.
- **Behavior:** the packet ids of the key packets are the same in both forms
  (LOGIN-PKT-001, LOGIN-PKT-002). The layouts differ (LOGIN-PKT-003). A key packet that
  has the layout of the other form is a decode error.
- **Invariants:** a vanilla server accepts only its own protocol version, and so it has
  only its own key form. A server that accepts both forms has both forms at the
  same time. The two forms share no key and no state.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### LOGIN-VER-004: The protocol versions from 769 to 777

- **Observer:** a client of each version from 1.21.4 to 26.3.
- **Behavior:** each rule of this document that names 26.3 applies to each protocol
  version from `769` to `777`. The differences are in this list.
- **Equal in each version from `769` to `777`:** the packet names and ids of
  LOGIN-PKT-001 and LOGIN-PKT-002, and the layouts of LOGIN-PKT-003 except
  `login_finished`. This includes the cookie packets, the RSA form, the profile layout
  and the host limit of 255 in the handshake.
- **Layout of `login_finished`:**

| Protocol version | Fields |
|------------------|--------|
| `769` to `775` | profile |
| `776`, `777` | profile; session id: UUID |
| `778` | profile; session id: UUID; options: Byte (LOGIN-PKT-004) |

- **Behavior:** the client receives `login_finished` in the layout of its protocol
  version. For `769` to `775`, the client receives no session id.
- **Switch order:** each version from `769` to `777` uses the immediate switch. The
  order of the packets is that of LOGIN-SEQ-004, LOGIN-SEQ-005, LOGIN-SW-001 and
  LOGIN-SW-002.
- **Text of `login_disconnect`:** the reason is a JSON text in each version. Its
  content follows the text rules of the hop of each version, for example
  `translation-772.md`, TR772-TXT-001.

Provenance: `source_suggested`. Reason: the packet tables of these versions have the
same LOGIN packets, and only `login_finished` changes. Kind: wire. Confidence: medium.

## 2. Handshake

### LOGIN-HS-001: The `intention` packet

The handshake is the serverbound packet `intention`, id `0x00`, in the HANDSHAKE
state.

| Field | Type | 769 to 777 | 26.4 |
|-------|------|------------|------|
| protocol version | VarInt | | |
| host | String | at most 255 on read | at most 1024 |
| port | Unsigned Short | | |
| intent | VarInt | `1`, `2` or `3` | `1`, `2` or `3` |

- **Behavior:** the intent values are the same in both versions:

| Value | Intent | Next state |
|-------|--------|------------|
| `1` | status | STATUS |
| `2` | login | LOGIN |
| `3` | transfer | LOGIN, with the transfer mark |

- **Edge cases:**
  - Another intent value is a decode error. The server closes the connection.
  - A server of a version from 1.21.4 to 26.3 rejects a host of more than 255
    characters. A 26.4 server accepts up to 1024 characters.
- **Behavior:** in the BungeeCord mode of proxy forwarding, the limit of the host is 4096
  characters for every protocol version (`proxy-forwarding.md`, FWD-BC-001).

Provenance: `source_suggested`, `design` for the BungeeCord mode. Kind: wire. Confidence: high.

### LOGIN-HS-002: Transfer intent

- **Behavior:** for intent `3`, the server first checks the `accepts-transfers`
  property.
  - When it is false, the server sends `login_disconnect` in the LOGIN state with
    the reason `multiplayer.disconnect.transfers_disabled`. Then it closes the
    connection.
  - When it is true, the server continues as for intent `2`, with the transfer
    mark.
- **Behavior:** the transfer mark does not change the LOGIN packets or the switch
  points.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-HS-003: Version check

- **Behavior:** for intent `2` or `3`, the server enters the LOGIN state for the
  clientbound direction. Then it checks the protocol version.
- **Behavior:** when the server does not accept the version, it sends
  `login_disconnect` and closes the connection. The reason is:
  - `multiplayer.disconnect.outdated_client` when the version is less than `754`;
  - `multiplayer.disconnect.incompatible` in all other cases.
- **Behavior:** both reasons have one argument, a text that names the versions that
  the server accepts. The text is the name of the lowest version, the word `to`, and
  the name of the highest version. When the server accepts one version, the text is
  its name.
- **Example:** a server that accepts the versions of LOGIN-VER-001 sends
  `1.21.4 to 26.4`. The name of each version is that of LOGIN-VER-001.
- **Example:** such a server rejects a client of the protocol version `768`. The reason is
  `multiplayer.disconnect.incompatible` with the argument `1.21.4 to 26.4`.
- **Behavior:** when the server accepts the version, the serverbound direction
  also enters the LOGIN state.

Provenance: `source_suggested` for the keys, `design` for the argument. Reason: an
owner decision names the range, because the server accepts more than one version.
Kind: deviation (LOGIN-HS-DEV-001). Confidence: high.

### LOGIN-HS-004: Connection id filter (26.4 only)

- **Inputs:** the host field, and the server property `allowed-connection-ids`.
- **Behavior:** in 26.4, the host field can hold a query part after the first
  `?`. The query part is a list of `key=value` items, with `&` between them. Keys
  and values use URL form escapes in UTF-8. An item without `=` has an empty value.
- **Behavior:** the 26.4 client adds these keys:
  - `_id`, when the player writes the server address as `id@host`;
  - `_o`, with the text `host:port` that the player wrote, when name resolution
    gives a different host or port.
- **Behavior:** when `allowed-connection-ids` is not empty, the 26.4 server splits
  it at `,`, trims each item, and ignores empty items. It accepts the connection only
  when the value of `_id` is equal to one of these items.
- **Behavior:** when it does not accept the connection, it closes the connection
  without a packet. The server applies this check before it acts on the intent.
  So it applies to every intent.
- **Edge cases:** a 26.3 server treats the query part as a part of the host. A
  26.3 client never sends a query part.

Provenance: `source_suggested`. Confidence: medium.

## 3. Packets

### LOGIN-PKT-001: Clientbound packet ids

| Id | 769 to 777 | 26.4 |
|----|------------|------|
| `0x00` | `login_disconnect` | `login_disconnect` |
| `0x01` | `hello` | `key` |
| `0x02` | `login_finished` | `login_finished` (with `options`) |
| `0x03` | `login_compression` | `setup_compression` |
| `0x04` | `custom_query` | `custom_query` |
| `0x05` | `cookie_request` | `cookie_request` |
| `0x06` | — | `apply_options` |

- **Invariants:** the 26.4 `setup_compression` has the layout of the 26.3
  `login_compression`. Only the names changed.
- **Invariants:** the 26.4 clientbound `key` has the same id as the 26.3 `hello`, and a
  different layout (LOGIN-PKT-003, LOGIN-PKT-006). The same is true for the
  serverbound `key`.

Provenance: 26.4 ids `source_suggested_black_box_confirmed`
(`assets/mcrs/reports/packets.json`).
26.3 ids `source_suggested`. Confidence: high.

### LOGIN-PKT-002: Serverbound packet ids

| Id | 769 to 777 | 26.4 |
|----|------------|------|
| `0x00` | `hello` | `hello` |
| `0x01` | `key` | `key` |
| `0x02` | `custom_query_answer` | `custom_query_answer` |
| `0x03` | `login_acknowledged` | `login_acknowledged` |
| `0x04` | `cookie_response` | `cookie_response` |
| `0x05` | — | `options_applied` |

Provenance: as LOGIN-PKT-001. Confidence: high.

### LOGIN-PKT-003: Field layouts

The layouts are the same in both versions, except where a row names a version.

| Packet | Direction | Fields |
|--------|-----------|--------|
| `login_disconnect` | clientbound | reason: String (262144) that holds a JSON text component |
| `hello` (26.3) | clientbound | server id: String (20); public key: Byte Array; challenge: Byte Array; authenticate: Boolean |
| `key` (26.4) | clientbound | salt: Long; server id: String (20); server key: Byte Array (384); authenticate: Boolean |
| `login_finished` 769 to 775 | clientbound | profile |
| `login_finished` 776, 777 | clientbound | profile; session id: UUID |
| `login_finished` 26.4 | clientbound | profile; session id: UUID; options: Byte (LOGIN-PKT-004) |
| `login_compression` (26.3), `setup_compression` (26.4) | clientbound | threshold: VarInt |
| `custom_query` | clientbound | transaction id: VarInt; channel: Identifier; data: Rest, at most 1048576 bytes |
| `cookie_request` | clientbound | key: Identifier |
| `apply_options` (26.4) | clientbound | options: Byte (LOGIN-PKT-004) |
| `hello` | serverbound | name: String (16); profile id: UUID |
| `key` (26.3) | serverbound | encrypted shared secret: Byte Array; encrypted challenge: Byte Array |
| `key` (26.4) | serverbound | client key: Byte Array (384); signature: Fixed bytes (32) |
| `custom_query_answer` | serverbound | transaction id: VarInt; answer: Optional Rest |
| `login_acknowledged` | serverbound | no field |
| `cookie_response` | serverbound | key: Identifier; payload: Optional Byte Array of at most 5120 bytes |
| `options_applied` (26.4) | serverbound | no field |

The profile in `login_finished` has this layout:

| Field | Type |
|-------|------|
| id | UUID |
| name | String (16) |
| property count | VarInt, at most 16 |
| each property: name | String (64) |
| each property: value | String (32767) |
| each property: signature | Optional String (1024) |

- **Edge cases:**
  - A vanilla server reads the answer of `custom_query_answer` as opaque bytes
    after the transaction id. The presence Boolean is one of these bytes. More than
    1048576 such bytes is a decode error.
  - A vanilla client reads the data of `custom_query` as opaque bytes and discards
    them.
  - A vanilla server ignores the profile id of the serverbound `hello`.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-PKT-004: Option flags (26.4)

The `options` field of `apply_options` and of `login_finished` is a bit set in one
byte.

| Bit | Value | Layer |
|-----|-------|-------|
| 0 | `1` | the cipher layer |
| 1 | `2` | compression |

- **Behavior:** the vanilla client ignores bits 2 to 7.
- **Behavior:** a vanilla server sends only these values:
  - `apply_options`: always `1`;
  - `login_finished`: `2` when it sent `setup_compression` in this login, and `0`
    in all other cases. It never sets bit 0 in `login_finished`.
- **Conformance:** a server that conforms sends only the values of the vanilla
  server.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-PKT-005: Terminal packets

- **Behavior:** `login_finished` is the last clientbound LOGIN packet.
  `login_acknowledged` is the last serverbound LOGIN packet.
- **Behavior:** after it receives a terminal packet, a receiver decodes no
  more frames of that direction in the LOGIN state. It keeps the bytes and decodes
  them in the CONFIGURATION state.
- **Behavior:** after it sends a terminal packet, a sender sends no more LOGIN
  packets in that direction. A disconnect after this point closes the connection
  without a packet.

Provenance: `source_suggested`. Confidence: medium.

### LOGIN-PKT-006: Key packets of the X25519 form (26.4)

- **Behavior:** the clientbound `key` has these fields, in this order:
  1. salt: Long;
  2. server id: String (20);
  3. server key: the encoded key of the server, in a Byte Array (384);
  4. authenticate: Boolean.
- **Behavior:** the serverbound `key` has these fields, in this order:
  1. client key: the encoded key of the client, in a Byte Array (384);
  2. signature: Fixed bytes (32). The field has no VarInt count.
- **Behavior:** an encoded key is a DER structure of RFC 8410 for the algorithm X25519
  (the object id `1.3.101.110`). A key that the vanilla sides send has exactly 44 bytes:
  - the 12 bytes `30 2a 30 05 06 03 2b 65 6e 03 21 00`;
  - the 32 bytes of the public value `u`, in the byte order of RFC 7748.
- **Behavior:** the receiver of a key packet decodes the key. Each of these cases is a
  decode error:
  - the key has more than 384 bytes;
  - the bytes are not an X.509 public key of the algorithm X25519 or X448;
  - the public value of an X25519 key has more or fewer than 32 bytes, or the DER
    structure has bytes after its end.
- **Behavior:** a vanilla receiver also accepts the same structure with an algorithm
  identifier that has a NULL parameter, 46 bytes in all. The digests use the 44-byte
  form of the same key (LOGIN-KEY-004, LOGIN-KEY-005). A vanilla side never sends the
  longer form, so a server can reject it.
- **Behavior:** the key of the algorithm X448 passes the decode checks. It fails the
  curve check of LOGIN-KEY-002. The server sends the same disconnect for a decode error and for
  a curve check failure (LOGIN-ERR-005). The step that rejects an X448 key is thus not
  observable, and a server can reject it at the decode or at the curve check.
- **Behavior:** the digests use the bytes of `u` as the sender wrote them, with bit 7 of
  the last byte unchanged. The key agreement ignores that bit (RFC 7748).
- **Edge cases:**
  - The server sends the server id `server` and `authenticate` set to true
    (LOGIN-KEY-001).
  - A client that reads `authenticate` set to false makes no join call to the session
    server (LOGIN-KEY-005). A vanilla server never sends it.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

## 4. Server inputs

### LOGIN-CFG-001: Compression threshold

- **Behavior:** a dedicated server reads the threshold from the property
  `network-compression-threshold`. The default is `256`.
- **Behavior:** an integrated server uses `256`.
- **Behavior:** the server turns compression on for a login when both conditions
  are true:
  - the threshold is `0` or more;
  - the connection is not an in-process connection.
- **Behavior:** a negative threshold turns compression off. The server then sends
  no `login_compression` or `setup_compression`.
- **Behavior:** a 26.4 server reads the threshold one time, when the login starts.
  A 26.3 server reads it when it sends `login_compression`.

Provenance: `source_suggested`, `documentation` for the property and its default.
Confidence: high.

### LOGIN-CFG-002: Online mode

- **Behavior:** a login is an owner login when all these conditions are true:
  - the server is an integrated server;
  - proxy forwarding is off;
  - the name in `hello` is equal to the owner's name. The comparison ignores case;
  - the connection is an in-process connection, or the client address is a loopback
    address. A loopback address is as `loopback-operators.md`, section 0.1, defines it.
    The check reads the client address after the PROXY protocol header, not the address of
    the socket. So a proxy on the same machine does not make a remote client an owner login.
- **Behavior:** the server uses online mode for a login when all these conditions
  are true:
  - the property `online-mode` is true (the default);
  - the connection is not an in-process connection;
  - the login is not an owner login.
- **Behavior:** in all other cases, the server uses offline mode.
- **Behavior:** when proxy forwarding is on, the server never uses online mode
  (`proxy-forwarding.md`, FWD-CFG-002).
- **Behavior:** an owner login uses the owner's profile. Otherwise, offline mode uses an
  offline profile (LOGIN-SEQ-001).
  When proxy forwarding is on, the forwarded profile replaces both
  (`proxy-forwarding.md`, FWD-USE-001).
- **Behavior:** a login from another address with the owner's name is not an owner login. It
  uses online mode when the conditions above are true. After a successful check it gets the
  profile that the session server returns.
- **Behavior:** the server refuses a login when all these conditions are true:
  - the server is an integrated server;
  - proxy forwarding is off. A forwarded login gets the forwarded profile and no offline
    profile (`proxy-forwarding.md`, FWD-USE-001), so the refusal does not apply to it;
  - the login uses offline mode, or the session server does not confirm the join, or the
    session server is not available (LOGIN-ERR-005);
  - the connection is not an in-process connection, and the client address is not a
    loopback address;
  - the name in `hello` is equal to the owner's name. The comparison ignores case.
- **Behavior:** the reason of this refusal is `multiplayer.disconnect.unverified_username`.
  The server sends it in `login_disconnect` before LOGIN-SEQ-002, step 1.
  - In offline mode, the frame is plain.
  - After a failure of the session server, the frame is the frame of the row "the session
    server does not confirm the join" of LOGIN-ERR-005: encrypted in 26.3, plain in 26.4. In
    26.4 the server sends no `apply_options` for this login.
- **Postconditions:** a player who has an offline profile and the owner's name is the owner. The
  comparison ignores case. Thus a command that names the owner cannot act on an unverified guest.

Provenance: `source_suggested`, `documentation` for the property, `design` for the loopback
condition and the refusal. Kind: semantic, and deviation for the loopback condition and the
refusal (LOGIN-CFG-DEV-001). Confidence: high.

### LOGIN-CFG-003: In-process connection

- **Behavior:** an in-process connection uses no compression and no cipher layer.
- **Behavior:** in 26.4, `login_finished.options` is `0` on an in-process connection.
- **Behavior:** a 26.3 client ignores `login_compression` on an in-process
  connection. A vanilla server does not send it there.

Provenance: `source_suggested`. Confidence: medium.

### LOGIN-CFG-004: Key rotation period (X25519 form)

- **Behavior:** a dedicated server reads the key rotation period from the property
  `key-rotation-period-seconds`. The value is an integer in seconds. The default is
  `60`.
- **Behavior:** an integrated server uses `60`.
- **Behavior:** the period sets when the server replaces its key pair (LOGIN-KEY-007).
  The RSA form has no such input.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

## 5. Sequences

### LOGIN-SEQ-001: Start of a login

- **Behavior:** the client sends `hello` as its first LOGIN packet.
- **Behavior:** the server checks the name. A name with more than 16 characters is an
  error (LOGIN-ERR-001). A character of code 32 or less, or of code 127 or more,
  is also an error.
- **Behavior:** in offline mode, the server makes the offline profile:
  - the id is the version 3 UUID of the UTF-8 bytes of `OfflinePlayer:` and the
    name;
  - the name is the name from `hello`;
  - the profile has no properties.
- **Behavior:** in online mode, the server sends the key data (LOGIN-SEQ-005 for 26.3,
  LOGIN-KEY-001 for 26.4).

Provenance: `source_suggested`, `documentation` for the offline UUID.
Confidence: high.

### LOGIN-SEQ-002: Verification and the end of LOGIN

- **Behavior:** after the server knows the profile, it does these steps in this order.
  LOGIN-SEQ-007 states the moment of each step:
  1. It checks whether the player can join: ban lists, the whitelist and the
     player limit. On a failure, it sends `login_disconnect` with the reason of
     that check, and closes the connection.
  2. When compression is on (LOGIN-CFG-001), it sends `login_compression` (26.3)
     or `setup_compression` (26.4) with the threshold.
  3. When a player with the same profile id is already on the server, the server
     disconnects that player. It waits until that player has left.
  4. It sends `login_finished` with the profile and its session id.
- **Behavior:** the client answers `login_finished` with `login_acknowledged`.
  Then both directions enter the CONFIGURATION state (LOGIN-PKT-005).
- **Invariants:** the compression packet comes before `login_finished`. Step 3
  can put a delay between them.

Provenance: `source_suggested` for the steps and their order, `design` for the moment
(LOGIN-SEQ-007). Kind: wire for the order of the packets, semantic for the other lines.
Confidence: high.

### LOGIN-SEQ-003: Offline login

The table shows a login with compression on. The 26.3 and the 26.4 columns give
the state of each frame. "P" is plain, "C" is compressed, "U" is uncompressed.

| # | Direction | Packet | 26.3 | 26.4 |
|---|-----------|--------|------|------|
| 1 | serverbound | `intention` (HANDSHAKE) | P, U | P, U |
| 2 | serverbound | `hello` | P, U | P, U |
| 3 | clientbound | `login_compression` / `setup_compression` | P, U | P, U |
| 4 | clientbound | `login_finished` | P, **C** | P, U |
| 5 | serverbound | `login_acknowledged` | P, **C** | P, U |
| 6 | both | first CONFIGURATION packets | P, C | P, **C** |

- **Behavior:** with compression off, rows 3 to 6 are all U. Row 3 is absent.
  In 26.4, `login_finished.options` is `0`.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-SEQ-004: Online login, 26.3

| # | Direction | Packet | Frame state |
|---|-----------|--------|-------------|
| 1 | serverbound | `intention` | plain, uncompressed |
| 2 | serverbound | `hello` | plain, uncompressed |
| 3 | clientbound | `hello` (key data) | plain, uncompressed |
| 4 | — | the client calls the session server to join | — |
| 5 | serverbound | `key` | plain, uncompressed |
| 6 | — | the server checks the challenge, then calls the session server | — |
| 7 | clientbound | `login_compression` | **encrypted**, uncompressed |
| 8 | clientbound | `login_finished` | encrypted, **compressed** |
| 9 | serverbound | `login_acknowledged` | encrypted, compressed |

- **Behavior:** the cipher layer is on before step 6. The session server check
  occurs while the connection is encrypted.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-SEQ-005: Key exchange, RSA form (26.3)

- **Behavior:** the server sends the key data in `hello`:
  - server id: the empty string;
  - public key: the server's RSA public key of 1024 bits, as a DER
    SubjectPublicKeyInfo structure;
  - challenge: 4 random bytes, new for each login;
  - authenticate: true.
- **Behavior:** the client makes a shared secret. It encrypts the secret and the
  challenge with the public key, with the RSA scheme `RSAES-PKCS1-v1_5`. It sends both
  in the serverbound `key` (26.3).
- **Behavior:** when authenticate is true, the client calls the session server to
  join before it sends `key`. The hash is the SHA-1 digest of these bytes, in
  this order:
  1. the server id, in ISO 8859-1;
  2. the shared secret;
  3. the public key in DER form.
- **Behavior:** the hash text is the digest as a signed two's complement
  integer in lower-case hexadecimal. A negative value has a `-` sign.
- **Behavior:** the server decrypts both values. When the challenge is not equal
  to its own challenge, or when a decryption fails, the login fails
  (LOGIN-ERR-005).
- **Behavior:** the server calls the session server with the name from `hello`
  and the same hash. When `prevent-proxy-connections` is true, it also sends the
  client's IP address.
- **Behavior:** the cipher layer uses the shared secret as the AES key and as the
  initial vector, for both directions (`compression.md`, FRAME-010).
- **Edge cases:** when the client's join call fails and the server is a LAN
  world, the client logs a message and continues. For other servers, the client
  closes the connection.
- **Invariants:** the RSA form applies to the protocol version `777` only
  (LOGIN-VER-003). The X25519 form has its own rules, LOGIN-KEY-001 to LOGIN-KEY-008.

Provenance: `documentation`, `source_suggested`. Confidence: high.

### LOGIN-SEQ-006: Online login, 26.4

| # | Direction | Packet | Frame state |
|---|-----------|--------|-------------|
| 1 | serverbound | `intention` | plain, uncompressed |
| 2 | serverbound | `hello` | plain, uncompressed |
| 3 | clientbound | `key` | plain, uncompressed |
| 4 | — | the client calls the session server to join | — |
| 5 | serverbound | `key` | plain, uncompressed |
| 6 | — | the server checks the signature, then calls the session server | — |
| 7 | clientbound | `apply_options` (`0x01`) | plain, uncompressed |
| 8 | serverbound | `options_applied` | plain, uncompressed |
| 9 | clientbound | `setup_compression` | **encrypted**, uncompressed |
| 10 | clientbound | `login_finished` (`0x02`) | encrypted, uncompressed |
| 11 | serverbound | `login_acknowledged` | **encrypted**, uncompressed |
| 12 | both | first CONFIGURATION packets | encrypted, **compressed** |

- **Behavior:** the client does not switch the cipher layer on after it sends
  `key`. It keeps the key set and the initial vector pair until `apply_options`
  arrives.
- **Behavior:** the session server check occurs while the connection is plain.
- **Behavior:** rows 3 to 6 follow LOGIN-KEY-001 to LOGIN-KEY-005. The server checks
  the signature before it calls the session server.
- **Behavior:** the server sends `apply_options` only after a successful
  session server check. Then it waits for `options_applied`. It sends no other
  packet while it waits, except `login_disconnect` (LOGIN-ERR-003).
- **Behavior:** after `options_applied`, the server continues with the
  verification of LOGIN-SEQ-002.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-SEQ-007: Moment of the steps before the entry

- **Observer:** the client, through the time between its packet and the answer. No client can see
  whether a step occurs in a tick or between two ticks. A user of the library that adds a check to
  a login or to an entry gets the call at the moment of the step.
- **Behavior:** a step is ready when the step before it has ended and the server has its input. The
  input is a packet that the server took from the connection, the answer to a has-joined request or
  a result of a tick.
- **Behavior:** the server can do a step that is ready at each moment, also between two ticks. It
  starts the step at the latest in the next tick. This permission covers these steps:
  - the forwarding query and the checks of its answer (`proxy-forwarding.md`, FWD-USE-003);
  - the key exchange, the start of the has-joined request and the use of its answer;
  - the steps 1 to 4 of LOGIN-SEQ-002, and the change to CONFIGURATION at `login_acknowledged`;
  - the steps 1 to 4 of LOGIN-JOIN-001;
  - the start of the spawn preparation and the read of the player file (LOGIN-JOIN-002, step 1);
  - the steps 1 to 3 of LOGIN-JOIN-004, and the read of the player file for step 4.
- **Behavior:** the permission also covers the answers of the STATUS state. `status.md` states no
  tick for them.
- **Behavior:** these actions must occur in a tick:
  - the departure of the older player of LOGIN-SEQ-002, step 3, from the world. The `disconnect`
    packet to that player and the close of its connection can come before that tick;
  - the spawn placement (LOGIN-JOIN-002, step 2);
  - each change of a column: the server adds a column to the world, applies its light and releases
    it only in a tick. The read and the generation of the column data can run at each moment;
  - the steps 4 and 5 of LOGIN-JOIN-004;
  - the disconnect of the login timeout (LOGIN-OTH-004).
- **Invariants:** the permission changes no order. The server handles the packets of one connection
  in the order of their arrival. The order of the steps and the switch points of section 6 stay
  exact.
- **Invariants:** each of these groups of actions is one unit:
  1. The checks of LOGIN-SEQ-002, step 1. On a success, the connection becomes a joined connection
     (`connection-limits.md`, section 0.1), and an older player gets the disconnect of step 3. The
     wait of step 3 and step 4 are not a part of the unit.
  2. The checks of LOGIN-JOIN-006 and the decision that the player enters.
- **Invariants:** between two ticks, a check reads the state after the last completed tick, with the
  changes of each unit and each close of a connection after that tick. Two logins that arrive
  together thus cannot take the same last slot or the same last token.
- **Postconditions:** step 4 of LOGIN-JOIN-004 can come after unit 2, in a later tick. From the end of
  unit 2, these events handle the player as an online player:
  - a login or an entry with the same profile id;
  - a ban;
  - a change of the whitelist.
- **Edge cases:** when such an event disconnects the player before step 4 of LOGIN-JOIN-004, the
  packet is the `disconnect` of PLAY. LOGIN-JOIN-008 states the other results.
- **Edge cases:** two logins with the same profile id can both pass unit 1 when no such player is
  online. LOGIN-JOIN-006, row 1, refuses the second entry.
- **Conformance:** a test must not depend on the moment of a step, or on the number of ticks between
  two packets of a login. A parity test does not compare them.

Provenance: `design`. Reason: a login is a sequence of answers, and a wait for a tick at each answer
makes the join longer with no result for the player. The world changes only in a tick, so the world
does not depend on the moment at which a result arrives. The vanilla server does the steps of
LOGIN-SEQ-002 in its tick (`source_suggested`). No client can see this difference, so section 13 has
no entry for it. Kind: unspecified for the moment, semantic for the other lines. Confidence: high.

## 6. Switch points

### LOGIN-SW-001: Immediate switch, cipher layer (26.3)

- **Behavior:** the client switches the cipher layer on for both directions after
  it writes the serverbound `key`, and before it writes the next frame.
- **Behavior:** the server switches the cipher layer on for both directions when
  it reads `key`. It does this before it reads or writes the next frame.
- **Postconditions:** in each direction, `key` and the clientbound `hello` are the
  last plain frames. Every later frame is encrypted.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-SW-002: Immediate switch, compression (26.3)

- **Behavior:** the server switches compression on for both directions after it
  writes `login_compression`, and before it writes the next frame.
- **Behavior:** the client switches compression on for both directions when it
  reads `login_compression`. It does this before it reads or writes the next
  frame.
- **Postconditions:** `login_compression` is the last uncompressed clientbound
  frame. `login_finished` is compressed. `login_acknowledged` is compressed.
- **Note:** the vanilla server switches when the socket write of
  `login_compression` completes. When the socket is slow, the next frame can
  pass the compression step before that moment. A server that conforms must switch
  at the frame boundary, with no such race.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-SW-003: Acknowledged switch, cipher layer (26.4)

- **Behavior:** the server sends `apply_options` with bit 0 set, as a plain frame.
- **Behavior:** when the client reads `apply_options`, it does these steps in
  this order:
  1. It switches the cipher layer on for the clientbound direction.
  2. It writes `options_applied` as a plain frame.
  3. It switches the cipher layer on for the serverbound direction.
- **Behavior:** the server switches the cipher layer on for both directions when
  it reads `options_applied`. It does this before it reads or writes the next
  frame.
- **Postconditions:** `apply_options` is the last plain clientbound frame.
  `options_applied` is the last plain serverbound frame.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-SW-004: Acknowledged switch, compression (26.4)

- **Behavior:** the client stores the threshold of `setup_compression`. It does
  not switch compression on.
- **Behavior:** the server sends `login_finished` with bit 1 set, as an
  uncompressed frame.
- **Behavior:** when the client reads `login_finished`, it does these steps in
  this order:
  1. It switches compression on for the clientbound direction, with the stored
     threshold.
  2. It writes `login_acknowledged` as an uncompressed frame.
  3. It switches compression on for the serverbound direction, with the stored
     threshold.
- **Behavior:** the server switches compression on for both directions when it
  reads `login_acknowledged`. It does this before it reads or writes the next
  frame.
- **Postconditions:** `login_finished` is the last uncompressed clientbound frame.
  `login_acknowledged` is the last uncompressed serverbound frame. The first
  CONFIGURATION frame in each direction is compressed.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-SW-005: Summary of the switch points

| Version | Layer | Direction | Last frame without the layer | Client switches | Server switches |
|---------|-------|-----------|------------------------------|-----------------|-----------------|
| 26.3 | cipher | clientbound | `hello` | after it writes `key` | when it reads `key` |
| 26.3 | cipher | serverbound | `key` | after it writes `key` | when it reads `key` |
| 26.3 | compression | clientbound | `login_compression` | when it reads `login_compression` | after it writes `login_compression` |
| 26.3 | compression | serverbound | the last frame before the client reads `login_compression` | when it reads `login_compression` | after it writes `login_compression` |
| 26.4 | cipher | clientbound | `apply_options` | when it reads `apply_options` | when it reads `options_applied` |
| 26.4 | cipher | serverbound | `options_applied` | after it writes `options_applied` | when it reads `options_applied` |
| 26.4 | compression | clientbound | `login_finished` | when it reads `login_finished` | when it reads `login_acknowledged` |
| 26.4 | compression | serverbound | `login_acknowledged` | after it writes `login_acknowledged` | when it reads `login_acknowledged` |

Provenance: `source_suggested`. Confidence: high.

### LOGIN-SW-006: What the 26.4 client accepts

- **Behavior:** the client applies the option flags of `apply_options` and of
  `login_finished` with the same three steps. For each set bit, it switches the
  clientbound direction first. Then it writes its acknowledgement. Then it
  switches the serverbound direction.
- **Behavior:** the client applies compression with the last threshold that it
  stored. When no `setup_compression` arrived, that threshold is `0`.
- **Behavior:** the client treats a compressed clientbound frame with the lenient
  check of `compression.md`, FRAME-008. The server uses the strict check,
  FRAME-007.
- **Edge cases:**
  - Bit 0 without a key set, for example in offline mode, is an error. The
    client closes the connection.
  - Bit 0 when the cipher layer is already on is an error on the vanilla client.
- **Conformance:** a server that conforms never sends these cases (LOGIN-PKT-004).

Provenance: `source_suggested`. Confidence: medium.

## 7. Other LOGIN packets

These rules are the same in both versions.

### LOGIN-OTH-001: `login_disconnect`

- **Behavior:** the server sends `login_disconnect` with a reason, and then closes
  the connection. The client shows the reason and closes the connection.
- **Behavior:** the frame of `login_disconnect` uses the layers that are on for
  the clientbound direction at that moment.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-OTH-002: Custom query

- **Behavior:** a server can send `custom_query` with a transaction id, a channel
  and data. The vanilla server never sends it.
- **Behavior:** the vanilla client answers each `custom_query` with
  `custom_query_answer`. The answer has the same transaction id and no data (the
  Boolean is false).
- **Behavior:** when the vanilla server receives `custom_query_answer`, it sends
  `login_disconnect` with `multiplayer.disconnect.unexpected_query_response`.
- **Behavior:** in the Velocity mode of proxy forwarding, the server sends one
  `custom_query` and accepts its answer. `proxy-forwarding.md` states this exception.

Provenance: `source_suggested`. Kind: wire. Confidence: high.

### LOGIN-OTH-003: Cookies

- **Behavior:** a server can send `cookie_request` with a key. The vanilla server
  never sends it in LOGIN.
- **Behavior:** the vanilla client answers with `cookie_response`. The payload is
  the cookie that the client stored for that key in an earlier transfer. When it
  has no such cookie, the payload is absent.
- **Behavior:** when the vanilla server receives `cookie_response` in LOGIN, it
  sends `login_disconnect` with `multiplayer.disconnect.unexpected_query_response`.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-OTH-004: Login timeout

- **Behavior:** the server counts its ticks from the start of the LOGIN state.
  At tick 600, when the login has not ended, it sends `login_disconnect` with
  `multiplayer.disconnect.slow_login`. Then it closes the connection.
- **Behavior:** the count includes the time of the session server check and of the
  wait for a duplicate player.
- **Behavior:** independent of this count, each side closes the connection when it
  reads no byte for 30 seconds. It sends no packet in that case. The reason is
  `disconnect.timeout`.
- **Note:** 600 ticks is 30 seconds when the server is not overloaded.

Provenance: `source_suggested`. Confidence: high.

### LOGIN-OTH-005: Close texts

- **Observer:** a player, through the text of the disconnect screen.
- **Behavior:** when the server closes a session, it sends one disconnect packet with
  a text, and then closes the connection. In LOGIN, the packet is `login_disconnect`.
  In CONFIGURATION and PLAY, it is the `disconnect` packet of the state.
- **Protocol close:** the client sends a frame or a packet that does not decode, or a
  packet that the state does not have. Other rules give the text: LOGIN-ERR-001,
  `compression.md` FRAME-009 and `nbt-quota.md` NBQ-REF-002.
- **Overload close:** the client does not read the bytes of the server fast enough. The
  text is the literal text `The connection could not keep up with the server.`
- **Internal close:** the server cannot make a packet for the client. An example is a
  value that the translation for the version of the client cannot map. The text is the
  literal text `An internal error of the server closed the connection.`
- **Configuration:** a user of the library can replace the text of the overload close
  and of the internal close.
- **Other closes:** the texts of the other closes are in the rules that state them. For
  example, see LOGIN-HS-003, LOGIN-OTH-004 and `connection-limits.md` LIM-PKT-002.

Provenance: `design`. Reason: the game has no translation key for these two causes. A
short literal text tells the player the cause and shows no details of the server. Kind:
semantic. Confidence: medium.

### LOGIN-OTH-006: Text with no registries

- **Observer:** a player, through the text of the disconnect screen.
- **Scope:** each protocol version from `769` to `778`. This rule applies to the client of 26.4 also,
  not only to a translated session.
- **Packets:** the client decodes the text of these packets with no registries. It also uses no
  static registry there, for example that of the blocks.

| Packet | State | Form | Protocol version |
|--------|-------|------|------------------|
| `disconnect`: the reason | CONFIGURATION, PLAY | NBT | each |
| `resource_pack_push`: the prompt | CONFIGURATION, PLAY | NBT | each |
| `server_links`: the text of a link | CONFIGURATION, PLAY | NBT | each |
| `server_data`: the description | PLAY | NBT | each |
| `show_dialog`: the inline dialog | CONFIGURATION | NBT | `771` and later |
| `login_disconnect`: the reason | LOGIN | JSON | each |
| `status_response`: the description | STATUS | JSON | each |

- **Other packets:** each other packet with a text or a dialog decodes with the registries. An
  example is `show_dialog` in PLAY.
- **Values that fail:** a value fails when it holds a key or a tag that the client must read through a
  registry. The key can be correct. The table lists each component type with such a value. "From"
  is the first protocol version in which the client rejects it.

| From | Component types |
|------|-----------------|
| `769` | `enchantments`, `stored_enchantments`, `can_break`, `can_place_on`, `tool`, `equippable`, `repairable`, `consumable`, `death_protection`, `instrument`, `trim`, `banner_patterns`, `jukebox_playable`, `lock` |
| `770` | `break_sound`, `blocks_attacks`, `provides_trim_material`, `painting/variant`, `villager/variant`, `wolf/variant`, `wolf/sound_variant`, `pig/variant`, `cow/variant`, `chicken/variant`, `frog/variant`, `cat/variant` |
| `774` | `damage_type`, `piercing_weapon`, `kinetic_weapon`, `zombie_nautilus/variant` |
| `775` | `damage_resistant`, `provides_banner_patterns`, `cat/sound_variant`, `chicken/sound_variant`, `cow/sound_variant`, `pig/sound_variant` |
| `777` | `mob_visibility`, `block_transformer`, `provides_pottery_pattern` |
| `778` | `dispense_behavior` |

- **Values that decode:** these values decode in each packet of the first table:
  - a value of a type of the table with no key and no tag, for example `consumable` `{}`;
  - each type that is not in the table, for example `custom_name`, `attribute_modifiers` and
    `potion_contents`;
  - a removed type with the prefix `!`, and a hover `show_item` with no components;
  - a hover `show_entity`, a click event `custom`, a key binding, and an object content from `773`.
- **Nested values:** a component with a stack or with a text fails only through its content: the
  inner stack or the inner hover has a value that fails. Examples are `container`, `bundle_contents` and
  `custom_name`. A hover in `extra`, in `with` or in the text of `show_text` fails in the same way.
- **Click event `show_dialog`:** a dialog key fails in each packet. In JSON, an inline dialog fails
  from `771` to `776`.
- **Client, failed decode:** the client closes the session. The player sees a decode error in place of
  the reason. In STATUS, the client shows an empty description, and the other fields stay.
- **Client, hover before the registries:** from `775`, an item has its default components only from
  the end of the first CONFIGURATION. The client cannot make the stack of a hover `show_item` before
  that time. The packet decodes, but the tooltip of the disconnect screen fails.
- **Server:** the server changes a text of the first table before it encodes the packet:
  1. In STATUS, LOGIN and CONFIGURATION, it removes each hover `show_item`. The text and its other
     fields stay.
  2. In PLAY, it removes each type of the table from the `components` of each hover `show_item`. It
     removes the type also when the value has no key. The hover stays.
  3. In each state, it removes each click event `show_dialog`.
- **Depth:** the three steps apply at each depth: in `extra`, in `with` and in a separator. They apply
  also in the text of a `show_text` hover and in the name of a `show_entity` hover. In PLAY, they apply also in a
  stack and in a text of a component.
- **One list:** the server uses the full table for each protocol version. It makes the change before
  the first translation hop.
- **Hop:** a hop does not add a type of the table to a text of the first table. An example is the
  default value that `translation-769.md`, TR769-ITEM-004, step 4, adds. A hop of a version from
  `769` to `777` has no other work for this rule.
- **Count:** the change adds to no counter of `translation-777.md`, TR777-GEN-004.
- **Dialog:** `dialog.md`, DLG-SRV-002, states the inline dialog of CONFIGURATION.
- **Result for a player:** the disconnect screen shows the full reason. In PLAY, the tooltip of an
  item shows its name and its lore, but not its enchantments.
- **Experiment, no registry:** run `tools/vanilla-oracle/no-registry/run.sh` for each of the ten
  releases from 1.21.4 to 26.4. Give it `cases.json` of the same directory, and then
  `tools/item-component-samples/cases.json`. A row fails with no registry when `registries` is `ok`
  and `nbt` or `json` is not. Result: the two tables above.
- **Experiment, no registry texts:** run
  `tools/vanilla-server/experiments/no-registry-texts/run.sh` for 26.1.2 and for 26.4 with the cases
  `configuration-plain` and `configuration-enchanted`. Result: the client reports a decode error
  only for the hover with an enchantment.

Provenance: `black_box_confirmed` (no registry, no registry texts) for the values and the closed
session. `source_suggested` for the list of the packets, for the description of STATUS and for the
hover before the registries. `design` for the server. Reason: a lost tooltip line costs less than a
lost reason. One list for each version keeps the texts equal, and a value with no key is rare. Kind:
wire. Confidence: high.

## 8. Errors and edge cases

### LOGIN-ERR-001: Packet in the wrong state

- **Behavior:** the vanilla server accepts each serverbound LOGIN packet only at
  one point of the login:

| Packet | Accepted when |
|--------|---------------|
| `hello` | it is the first LOGIN packet |
| `key` | the server sent the key data and waits for `key` |
| `options_applied` (26.4) | the server sent `apply_options` and waits for the acknowledgement |
| `login_acknowledged` | the server sent `login_finished` |
| `custom_query_answer` | never (LOGIN-OTH-002), except the forwarding answer of `proxy-forwarding.md` |
| `cookie_response` | never (LOGIN-OTH-003) |

- **Behavior:** an answer that this table does not accept, `custom_query_answer` or
  `cookie_response`, gives `multiplayer.disconnect.unexpected_query_response`
  (LOGIN-OTH-002, LOGIN-OTH-003). This includes a `custom_query_answer` with a
  transaction id that is not that of the forwarding query (`proxy-forwarding.md`,
  FWD-CHK-001).
- **Behavior:** at any other point, another packet is an error. The server sends
  `login_disconnect` with `disconnect.genericReason` and one argument. Then it
  closes the connection.
- **Behavior:** an invalid name in `hello` (LOGIN-SEQ-001) has the same result.
- **Edge cases:** the 26.4 server switches compression on before it checks
  `login_acknowledged` (LOGIN-ERR-002).

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

### LOGIN-ERR-002: Premature `login_acknowledged` (26.4)

- **Behavior:** when the 26.4 server receives `login_acknowledged`, it first
  applies the compression bit of its `login_finished` options. This occurs before
  it checks the point of the login. The value of the bit does not depend on
  whether it sent `login_finished`.
- **Behavior:** so, when compression is on for this login and `login_finished` is
  not sent yet, the server does these steps:
  1. It switches compression on for both directions, with the server threshold.
  2. It finds the error of LOGIN-ERR-001.
  3. It sends `login_disconnect` as a compressed frame.
  4. It closes the connection.
- **Postconditions:** the client did not switch compression on. It cannot read the
  `login_disconnect` correctly. It sees an error or a closed connection.
- **Edge cases:** when compression is off for the login, the server switches
  nothing. The result is that of LOGIN-ERR-001. A 26.3 server switches nothing
  either.
- **Conformance:** a server that conforms must check the point of the login first. It
  must reject a premature `login_acknowledged` as in LOGIN-ERR-001, with a frame
  that the client can read. The client cannot see the difference, except for a
  readable reason.

Provenance: `source_suggested`. Confidence: medium.

### LOGIN-ERR-003: Absent `options_applied` (26.4)

- **Behavior:** after `apply_options`, the server waits for `options_applied`. It
  does not verify the player and does not send `setup_compression` or
  `login_finished` in this time.
- **Behavior:** when `options_applied` does not arrive, the login timeout of
  LOGIN-OTH-004 ends the login. The server sends `login_disconnect` as a plain
  frame, because its cipher layer is still off.
- **Edge cases:** a client that already switched its clientbound cipher layer on
  cannot read this `login_disconnect`. It sees an error or a closed connection.
- **Edge cases:** the 30-second read limit of LOGIN-OTH-004 can close the
  connection first, without a packet.

Provenance: `source_suggested`. Confidence: medium.

### LOGIN-ERR-004: Disconnect between the sides of a switch (26.4)

- **Behavior:** between `apply_options` and `options_applied`, the server sends a
  `login_disconnect` plain (LOGIN-ERR-003).
- **Behavior:** after the server sends `login_finished`, it sends no more LOGIN
  packets (LOGIN-PKT-005). A timeout in this time closes the connection without
  a packet.
- **Postconditions:** in 26.4, no compressed frame reaches a client that did not
  switch compression on, except in LOGIN-ERR-002.

Provenance: `source_suggested`. Confidence: medium.

### LOGIN-ERR-005: Key and authentication failures

| Failure | Reason in `login_disconnect` | 26.3 frame | 26.4 frame |
|---------|------------------------------|------------|------------|
| the challenge does not match, or a decryption fails | `disconnect.genericReason` | encrypted | not applicable |
| the signature does not match (LOGIN-KEY-004) | `disconnect.genericReason` | not applicable | plain |
| the client key does not decode, is not on the curve X25519, or gives an agreed secret of zero (LOGIN-PKT-006, LOGIN-KEY-002) | `disconnect.genericReason` | not applicable | plain |
| the session server does not confirm the join | `multiplayer.disconnect.unverified_username` | encrypted | plain |
| the session server is not available | `multiplayer.disconnect.authservers_down` | encrypted | plain |

- **Behavior:** the reason `disconnect.genericReason` has one argument. It is a text that
  starts with `Internal Exception: `. The rest of the text is not specified.
- **Behavior:** in the X25519 form, the server makes no call to the session server after
  the signature failure or the client key failure of this table. It sends no
  `apply_options`.

- **Behavior:** an integrated server does not reject the last two failures. It
  continues with the offline profile of the name from `hello` (LOGIN-SEQ-001).
- **Behavior:** this applies to each login that reaches the call to the session server,
  whatever its name and its client address. An owner login does not reach the call
  (LOGIN-CFG-002), so this rule does not apply to it.
- **Behavior:** in 26.4, the integrated server then sends `apply_options` as for a
  successful check.
- **Behavior:** the integrated server does not continue when LOGIN-CFG-002 refuses the login.
  The name is then equal to the owner's name, and the client address is not a loopback address.
- **Behavior:** a dedicated server rejects the last two failures with the reasons of the
  table.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. The scope of the
integrated server fallback has confidence high: the condition is that the server is an
integrated server, not the name or the address of the client.

---

## 9. Key exchange of the X25519 form (26.4)

These rules apply to a connection with the protocol version of 26.4 in online mode
(LOGIN-VER-003). The names of the packet fields are in LOGIN-PKT-006. The sequence of the
packets and the frame states are in LOGIN-SEQ-006.

### LOGIN-KEY-001: Key data of the server

- **Inputs:** online mode (LOGIN-CFG-002), the name from `hello`, and the key pair of the
  server (LOGIN-KEY-007).
- **Behavior:** the server answers `hello` with the clientbound `key`. These are its
  fields:
  - salt: a Long that the server makes for this login;
  - server id: the text `server`;
  - server key: the encoded key of the public key of the server;
  - authenticate: true.
- **Behavior:** the salt is a new random value for each login. The server must make it with
  a source of random numbers that a client cannot predict.
- **Behavior:** the server waits for the serverbound `key`. It keeps the salt for this
  login until it reads that packet.
- **Invariants:** the server uses the protocol version of the handshake as the protocol
  version of this login.

Provenance: `source_suggested` for the fields, `design` for the source of the salt. Kind:
wire. Confidence: medium.

### LOGIN-KEY-002: Key pairs and key agreement

- **Behavior:** the client makes a new X25519 key pair for each login. It makes the
  pair after it reads `key`. The server uses the key pair of LOGIN-KEY-007.
- **Behavior:** each side computes the agreed secret from its private key and the key of
  the peer. The computation is the function X25519 of RFC 7748, section 5. The result has
  32 bytes.
- **Behavior:** the key agreement fails in these cases:
  - the key of the peer is not on the curve X25519, for example a key of X448;
  - the agreed secret is 32 bytes of zero. A key of small order gives that result.
- **Behavior:** the agreed secret is an input of LOGIN-KEY-003 only. No side sends it.
- **Edge cases:** when the agreement fails on the server, the login fails (LOGIN-ERR-005).
  When it fails on the client, the client closes the connection and shows the reason
  `disconnect.genericReason`.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### LOGIN-KEY-003: Key derivation

- **Inputs:** the agreed secret, the salt, the name of side A, the name of side B and the
  protocol version.
- **Behavior:** both sides derive the keys with HKDF with HMAC-SHA256 (RFC 5869).
- **Behavior:** the extract step uses these inputs:
  - the input key material is the agreed secret;
  - the salt of HKDF is 32 bytes: the 8 bytes of the salt Long, in big-endian order, and
    then these 24 fixed bytes, in hexadecimal: `2c57d311d9daf287` `73382f892c0a48fc`
    `5e4ac355533c9a90`. They are the three Longs `3195254534265565831`,
    `8302438179253405948` and `6794457759077931664`.
- **Behavior:** the expand step runs four times from the same pseudo-random key. Each
  `info` is the UTF-8 text in the table. Each output is 32 bytes or fewer, so each is the
  first bytes of the first block of the expand step.

| Key | `info` | Length | Use |
|-----|--------|--------|-----|
| stream key A to B | `a_to_b;` and the connection parameters | 16 bytes | AES key, server to client |
| stream key B to A | `b_to_a;` and the connection parameters | 16 bytes | AES key, client to server |
| authentication key | `authenticate;` and the authentication parameters | 32 bytes | HMAC-SHA256 key of LOGIN-KEY-005 |
| integrity key | `verify;` and the authentication parameters | 32 bytes | HMAC-SHA256 key of LOGIN-KEY-004 |

- **Behavior:** the name of side A is the server id of `key`. A vanilla server sends
  `server`. The client uses the text that it reads. The server uses `server`.
- **Behavior:** the name of side B is the name in `hello`. A vanilla client uses the same
  text as the name of its account.
- **Behavior:** the protocol version in the connection parameters is the protocol version of
  the handshake, as decimal digits, with no sign and no leading zero.
- **Behavior:** both sides use the names as UTF-8 bytes, with no length and no separator
  other than the text of `info`.
- **Edge cases:** when the two sides use another input, they derive other keys. The check of
  LOGIN-KEY-004 then fails.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### LOGIN-KEY-004: Signature

- **Behavior:** the signature is the HMAC-SHA256, with the integrity key, of these bytes in
  this order:
  1. the protocol version, as 4 bytes, big-endian;
  2. the digest separator;
  3. the salt, as 8 bytes, big-endian;
  4. the digest separator;
  5. one byte: `1` when `authenticate` is true, `2` when it is false;
  6. the digest separator;
  7. the name of side A, as UTF-8 bytes;
  8. the digest separator;
  9. the encoded key of side A, 44 bytes;
  10. the digest separator;
  11. the name of side B, as UTF-8 bytes;
  12. the digest separator;
  13. the encoded key of side B, 44 bytes.
- **Behavior:** the field `signature` of the serverbound `key` holds these 32 bytes.
- **Behavior:** the client computes the signature after it derives the key set. It sends the
  signature in `key`, after the join call of LOGIN-KEY-005 when that call occurs.
- **Behavior:** the server computes the same value and compares it with the field. The
  comparison takes the same time for each value. A value that is not equal fails the login
  (LOGIN-ERR-005).
- **Behavior:** the server checks the signature before it calls the session server.
- **Note:** the field is named `signature`, but the value is a message authentication code.
  It proves that both sides derived the same key set. The server has no public key that
  signs it.
- **Edge cases:** the encoded keys in this input have the 44-byte form, also when the peer
  sent the 46-byte form (LOGIN-PKT-006).

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### LOGIN-KEY-005: Authentication digest and the session server

- **Behavior:** the authentication digest is a text that both sides compute in this way:
  1. compute the HMAC-SHA256, with the authentication key, of the encoded key of side A,
     the digest separator and the encoded key of side B;
  2. keep the first 25 bytes of the result;
  3. encode these bytes in Base32 with the extended hexadecimal alphabet of RFC 4648,
     section 7, in upper case. The text has 40 characters and no padding.
- **Behavior:** the client uses the authentication digest as the server hash for the join
  call to the session server. It makes that call before it sends the serverbound `key`,
  when `authenticate` is true. The 26.4 client does not use the SHA-1 text of LOGIN-SEQ-005.
- **Behavior:** the server calls the session server with the name from `hello`, the same
  digest and, when `prevent-proxy-connections` is true, the IP address of the client.
- **Behavior:** the result of these calls has the failures of LOGIN-ERR-005 and the
  join failure of LOGIN-SEQ-005 for the client, in the same form.
- **Behavior:** when `authenticate` is false, the client makes no join call. The server
  does not send that value (LOGIN-PKT-006).

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### LOGIN-KEY-006: Stream keys and initial vectors

- **Behavior:** both directions use AES with a 128-bit key in CFB8 mode, with no padding.
  This is the cipher of `compression.md`, FRAME-010, with a key and an initial vector for
  each direction.
- **Behavior:** the direction from the server to the client uses the stream key A to B. The
  direction from the client to the server uses the stream key B to A.
- **Behavior:** both sides get the initial vector pair from the signature of LOGIN-KEY-004,
  as the 32 bytes of the value. The steps are:
  1. Start with `h` as the 32-bit integer 1. For each byte `b` of the signature, as a
     signed byte, set `h` to `31 * h + b`, modulo 2^32, as a signed 32-bit integer.
  2. Set `state` to `(h XOR 0x5DEECE66D) AND (2^48 - 1)`. The integer `h` extends its
     sign to 64 bits before the XOR.
  3. Make a 32-bit word in this way: set `state` to
     `(state * 0x5DEECE66D + 0xB) AND (2^48 - 1)`. The word is the bits 47 to 16 of
     `state`.
  4. Make 8 words in this way. Each word gives 4 bytes, the least significant byte first.
     This gives 32 bytes.
  5. The first 16 bytes are the initial vector for the direction from the server to the
     client. The last 16 bytes are the initial vector for the direction from the client to
     the server.
- **Behavior:** the server does step 1 to 5 when it reads `key`. The client does them when
  it sends `key`. Both use the value that they computed. The values are equal when the check
  of LOGIN-KEY-004 passes.
- **Behavior:** each direction has one cipher state, from the first encrypted byte until the
  connection closes. The two states are independent.
- **Behavior:** the switch of the cipher layer follows LOGIN-SW-003. Until then, both sides
  keep the key set and the initial vectors. Both sides use the keys of this login only.
- **Invariants:** the initial vector is not the key. The two directions use different keys
  and different initial vectors.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### LOGIN-KEY-007: Key pair of the server

- **Behavior:** the server makes one X25519 key pair when it starts. The server uses that
  pair for the key data of each login (LOGIN-KEY-001).
- **Behavior:** at the start of each login that sends key data, the server compares the time
  since it made the current pair with the period of LOGIN-CFG-004:
  - when the time is more than the period, the server makes a new pair, and the login uses
    it;
  - when the period is `0` or less, each login gets a new pair;
  - in all other cases, the login uses the current pair.
- **Behavior:** a login that already has its key data keeps its pair. A later replacement
  does not change it.
- **Invariants:** all logins within one period get the same server key. The salt and the
  client key are different for each login.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### LOGIN-KEY-008: Worked example

All values are in hexadecimal, except the text and the numbers in decimal. The two private
keys are the 32-byte scalars of RFC 7748. The input is:

| Input | Value |
|-------|-------|
| private key of side A | `0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20` |
| private key of side B | `a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebf` |
| salt | `0123456789abcdef` |
| protocol version | `778` |
| name of side A | `server` |
| name of side B | `Steve` |
| authenticate | true |

The result is:

| Value | Bytes |
|-------|-------|
| encoded key of side A | `302a300506032b656e03210007a37cbc142093c8b755dc1b10e86cb426374ad16aa853ed0bdfc0b2b86d1c7c` |
| encoded key of side B | `302a300506032b656e032100605a725d2a4adfeeb1a29e17edd621c1b7593ee8cdbc44ac6c4ab6e2f805d23c` |
| agreed secret | `caa14fedd7bf6bb2504b5c4df39c84b9c8e6848b6e06d9d0fbbc5eabcaaa1759` |
| stream key A to B | `fd8116715b0c0b734804ac5ccb8d67df` |
| stream key B to A | `0793f75f237cc299bfad7bee5f3168ff` |
| authentication key | `4218531e5d2efa6a469fff441c0cecee4386b4df25fa5242c825c23991c7bfe0` |
| integrity key | `6efc2049184dcaeabd5a6339f5f6b1fdcfef4427cd0a2f87d850d1e916a58da3` |
| signature | `afbaaeeb898b92dbecb2ba4724246d64c4ffc72d2b449bf302c4d565f641d9e7` |
| authentication digest | `4NNH76AUPOTOBNEANNHRID3QOHQUEPLUTD2CQ6BE` |
| initial vector, server to client | `dc41585d1ae16fa8c8e832f5e109a150` |
| initial vector, client to server | `22266c92acf6337a210f12278e81e699` |
| the 16 bytes `00` to `0f`, encrypted server to client | `b7fd5374a0910c92f0a34aff4995ca92` |

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Each value follows from
LOGIN-KEY-002 to LOGIN-KEY-006.

---

## 10. Calls to the session server

These rules state the two HTTP requests of an online login. The key form does not change
them. Only the server hash differs (LOGIN-SES-002). The sequence and the frame states are in
LOGIN-SEQ-004, LOGIN-SEQ-005 and LOGIN-SEQ-006.

### LOGIN-SES-001: Endpoints

- **Inputs:** two URLs, the join URL and the has-joined URL.
- **Behavior:** the defaults are:
  - join URL: `https://sessionserver.mojang.com/session/minecraft/join`;
  - has-joined URL: `https://sessionserver.mojang.com/session/minecraft/hasJoined`.
- **Behavior:** the embedder can replace each URL, for example to use a private session
  service.
- **Behavior:** for a URL with the scheme `https`, a request verifies the certificate chain
  and the host name of the remote server.
- **Note:** the vanilla game does not hold the two URLs. It reads them from a discovery
  document at `https://discovery.minecraftservices.com/minecraft/client`. The members
  `join` and `verify` of the group `session` hold them. Their values are the defaults above.
- **Behavior:** an implementation can read the discovery document or can use the defaults. A
  player cannot see the difference while the two values are the same.

Provenance: `documentation`, `design` for the replacement and for the certificate check.
Reason for the design: a private session service needs its own URLs. A request that sends an
access token over an unverified connection can give the token to any host on the path. Kind:
unspecified for the source of the defaults, wire for their values. Confidence: high.
Experiment: send a GET request to the discovery URL. The group `session` names both URLs.

### LOGIN-SES-002: Server hash

- **Inputs:** the key form of the connection (LOGIN-VER-003) and its key material.
- **Behavior:** the server hash is a text. The client and the server compute it with the same
  rule, and they send the same text to the session server:

| Key form | Server hash | Rule |
|----------|-------------|------|
| RSA form | the SHA-1 text of the server id, the shared secret and the public key | LOGIN-SEQ-005 |
| X25519 form | the authentication digest | LOGIN-KEY-005 |

- **Behavior:** the SHA-1 text is the digest as a signed two's complement integer, in
  lower-case hexadecimal. It has no zero at its start. A negative value has a `-` sign. The
  text has at most 41 characters.
- **Behavior:** the authentication digest has 40 characters. They are the digits and the
  upper-case letters `A` to `V`.
- **Behavior:** a request carries the server hash without a change. The characters of a server
  hash need no escape in a URL.
- **Behavior:** the server id of the SHA-1 text is the empty text, as LOGIN-SEQ-005 states.

The SHA-1 text of these ASCII texts shows the form of the text:

| Input text | SHA-1 text |
|------------|------------|
| `Notch` | `4ed1f46bbe04bc756bcb17c0c7ce3e4632f06a48` |
| `jeb_` | `-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1` |
| `simon` | `88e16a1019277b15d58faf0541e11910eb756f6` |

The text of `simon` has 39 characters, because the first digit of its digest is zero.

Provenance: `documentation`, `source_suggested`. Kind: wire. Confidence: high. The authentication
digest has its worked example in LOGIN-KEY-008.

### LOGIN-SES-003: Join request

- **Inputs:** the account (LOGIN-SES-010), the server hash and the join URL.
- **Behavior:** the client sends the join request when `authenticate` is true. It sends the
  request before the serverbound `key` (LOGIN-SEQ-005, LOGIN-KEY-005).
- **Behavior:** the request is an HTTP POST to the join URL with these parts:
  - the header `Content-Type` with the value `application/json; charset=utf-8`;
  - the header `X-Client-Version` with the version id of the game (the member `id` of
    `assets/minecraft/version.json`, for example `26.4`);
  - a body that is one JSON object with three members. Each member is a JSON string.
- **Behavior:** the members of the body are:

| Member | Value |
|--------|-------|
| `accessToken` | the access token |
| `selectedProfile` | the profile id: 32 lower-case hexadecimal digits, with no dash |
| `serverId` | the server hash |

- **Behavior:** the request has no header `Authorization`. The access token is in the body
  only.
- **Postconditions:** the join succeeds when the status of the answer is less than 400. The
  client ignores the body of the answer. The normal answer has the status 204 and no body.
- **Edge cases:** when the join succeeds, the client sends the serverbound `key`.

Provenance: `source_suggested` for 26.4, `documentation` for 26.3. Kind: wire. Confidence:
medium. Experiment, not run: point the client at a local HTTP server as the join URL, and
record the request that arrives.

### LOGIN-SES-004: Join failure

- **Inputs:** the answer to the join request, or the failure of the request.
- **Behavior:** the client puts the failure in the first row of this table that matches. The
  comparison of the value of `error` ignores ASCII case. The body of an error answer is a
  JSON object. It can have the members `error` and `errorMessage`.

| # | Condition | Argument of `disconnect.loginFailedInfo` |
|---|-----------|------------------------------------------|
| 1 | `error` is `ForbiddenOperationException` | `disconnect.loginFailedInfo.invalidSession` |
| 2 | `error` is `multiplayer.access.banned` or `FORCED_USERNAME_CHANGE` | `disconnect.loginFailedInfo.userBanned` |
| 3 | `error` is `InsufficientPrivilegesException` | `disconnect.loginFailedInfo.insufficientPrivileges` |
| 4 | the status is 401 | `disconnect.loginFailedInfo.invalidSession` |
| 5 | the status is 500 or more | `disconnect.loginFailedInfo.serversUnavailable` |
| 6 | the request did not complete (LOGIN-SES-007) | `disconnect.loginFailedInfo.serversUnavailable` |
| 7 | all other failures | a text that describes the failure |

- **Behavior:** the argument of row 7 is not specified. It does not hold the access token
  (LOGIN-SES-011).
- **Behavior:** when the server is not a LAN world, the client closes the connection. It shows
  the reason `disconnect.loginFailedInfo` with the argument of the table. It sends no `key`.
- **Behavior:** when the server is a LAN world, the client writes a message to its log. Then it
  sends the serverbound `key`, as LOGIN-SEQ-005 states.

Provenance: `source_suggested` for 26.4, `documentation` for 26.3. Kind: semantic. Confidence:
medium. Experiment, not run: answer the join request of the client from a local HTTP server.
Use each condition of the table. Record the reason that the client shows.

### LOGIN-SES-005: Has-joined request

- **Inputs:** the name from `hello`, the server hash, the client address and the property
  `prevent-proxy-connections`.
- **Behavior:** the server sends the has-joined request after it checks the key data of the
  client (LOGIN-SEQ-004, LOGIN-SEQ-006). It sends the request only in online mode
  (LOGIN-CFG-002).
- **Behavior:** the request is an HTTP GET to the has-joined URL, with the header
  `X-Client-Version` and with this query. The value of the header is the version id of the
  server game, as LOGIN-SES-003 states:

| Key | Value | Present |
|-----|-------|---------|
| `username` | the name from `hello` | always |
| `serverId` | the server hash | always |
| `ip` | the IP address of the client address, with no port | only when `prevent-proxy-connections` is true and the client address is known (PXP-USE-003 of `proxy-protocol.md`) |

- **Behavior:** the server writes the name as the client sent it. It does not change its case.
  The session server decides how it compares names.
- **Behavior:** the query uses the escape form of an HTML form, in UTF-8. The characters `A`
  to `Z`, `a` to `z`, `0` to `9`, `.`, `-`, `*` and `_` stay as they are. A space is `+`. Each
  other byte is a `%` and two upper-case hexadecimal digits.
- **Behavior:** the request has no header `Authorization`.
- **Edge cases:** the text form of an IPv6 address in `ip` is not decided (LQ-04).

Provenance: `source_suggested` for 26.4, `documentation` for 26.3. Kind: wire. Confidence:
medium. Experiment, not run: point the server at a local HTTP server as the has-joined URL,
and record the request that arrives.

### LOGIN-SES-006: Result of the has-joined request

- **Behavior:** the server puts the result in one of three classes. It uses the first row of
  this table that matches. The comparison of the value of `error` ignores ASCII case:

| # | Condition | Class |
|---|-----------|-------|
| 1 | the status is less than 400, and the body is a JSON object with a member `id` that is a UUID text | verified |
| 2 | the status is less than 400, the body has such an `id`, and the profile exceeds a limit of LOGIN-PKT-003 | not verified |
| 3 | the status is less than 400, and the body is empty or has no such `id` | not verified |
| 4 | `error` is one of the four values of LOGIN-SES-004, rows 1 to 3 | not verified |
| 5 | the status is 500 or more | unavailable |
| 6 | the request did not complete (LOGIN-SES-007) | unavailable |
| 7 | all other failures | not verified |

- **Behavior:** the member `id` is a UUID of 32 hexadecimal digits with no dash. The server
  also accepts the form with dashes. The answer for a join that did not occur has the status
  204 and no body.
- **Behavior:** when the class is verified, the profile of the player is:
  - the id is the `id` of the body;
  - the name is the name from `hello`, as the client sent it. The server does not take a name
    from the body;
  - the properties are the elements of the array `properties` of the body. Each element has
    the members `name` and `value`, and it can have the member `signature`. When the array is
    absent, the profile has no property.
- **Behavior:** the server ignores each other member of the body.
- **Behavior:** row 2 applies in two cases. The array `properties` has more than 16 elements,
  or a name or a value is longer than the limit of its field in `login_finished`. The server
  does not cut a property and does not drop one. A profile that the server cannot send to every
  client is not a verified profile. This follows `proxy-forwarding.md`, FWD-CHK-001 row 5, which
  rejects the same profile from a proxy.
- **Behavior:** the class has these results:
  - verified: the login continues with the profile. In 26.4 the server sends `apply_options`
    (LOGIN-SEQ-006). In 26.3 it continues with LOGIN-SEQ-002;
  - not verified: the reason is `multiplayer.disconnect.unverified_username`;
  - unavailable: the reason is `multiplayer.disconnect.authservers_down`.
- **Behavior:** an integrated server does not reject the last two classes. This applies to
  each login that calls the session server, and LOGIN-CFG-002 states the one exception
  (LOGIN-ERR-005).

Provenance: `source_suggested` for 26.4, `documentation` for 26.3, `design` for row 2. Reason for
row 2: a cut or a dropped property changes what the player is, and `login_finished` cannot
carry such a profile. Kind: semantic. Confidence: medium.

### LOGIN-SES-007: Limits of a request

- **Behavior:** a request has a limit of 5 seconds to connect. After the connection, it has a
  limit of 5 seconds for each wait for bytes of the answer. When a limit ends, the request did
  not complete.
- **Behavior:** a request also did not complete in each of these cases:
  - the side cannot resolve the host name, connect or finish the TLS handshake;
  - the connection resets or closes before the answer ends;
  - the side cannot use the endpoint URL.
- **Behavior:** a side sends each request one time in one login. It does not repeat a request
  that did not complete.
- **Behavior:** while a request is open, the server and the client continue their other work.
  The ticks of the server do not wait for the answer. The login timeout of LOGIN-OTH-004
  counts the time of an open request.
- **Behavior:** when the connection closes while a has-joined request is open, the server drops
  the answer. It sends no packet and it does not continue the login. An answer that comes after
  the login timeout has the same result.

Provenance: `source_suggested` for the limits, `design` for the other lines. Reason for the
design: a session server that does not answer must not hold a tick or a login slot. An
answer for a closed connection must not have an effect. Kind: semantic. Confidence: medium.

## 11. The account of the client

### LOGIN-SES-010: Account input

- **Inputs:** the name, the profile id and the access token. The embedder gives them to the
  client before a connection starts.
- **Behavior:** the client uses the account in these places:
  - the name is the name of `hello` (LOGIN-SEQ-001) and the name of side B (LOGIN-KEY-003);
  - the profile id is the profile id of `hello`;
  - the profile id and the access token are in the join request (LOGIN-SES-003).
- **Behavior:** the client library does not read an account from an environment variable. It does
  not read one from a file in the working directory or from the network. A process that sets
  such a variable or file, and gives the client no account, gives the client no account.
- **Behavior:** an embedder that is an application can read the account from its own
  configuration, for example from an environment variable or a file. The application then gives
  the values to the client as the inputs of this rule. The client cannot see the source of the
  values.
- **Behavior:** the client does not sign in. It does not renew the access token.
- **Behavior:** the client does not check the form of the access token. A token that the session
  server does not accept gives the failure of LOGIN-SES-004.
- **Behavior:** when the embedder gives no profile id, the client uses the offline profile id
  of LOGIN-SEQ-001 for the name.
- **Behavior:** the embedder can give a new account before each connection. A connection keeps
  the account that it had when it sent `hello`.
- **Edge cases:** when the embedder gives no access token and the server asks for
  authentication, the client sends no join request. It treats this case as row 1 of
  LOGIN-SES-004.
- **Edge cases:** a server in offline mode needs the name and the profile id only. The client
  does not use the access token in that case.

Provenance: `source_suggested` for the use of the fields, `design` for the other lines. Reason
for the design: the game gets its account from a launcher, and a library has no launcher. The
embedder is the only source that the client can trust. A library that reads the environment has
a hidden input that a second embedder in the same process cannot change. Kind: semantic.
Confidence: medium.

### LOGIN-SES-011: Secrecy of the access token

- **Behavior:** the client sends the access token only in the body of the join request, to the
  join URL.
- **Behavior:** the client does not write the access token to a log, to a packet or to a
  disconnect reason. It writes it to no other text that a player or an operator can read.
- **Behavior:** the access token is never a field of a LOGIN packet.

Provenance: `design`. Reason: an access token is a credential for the account of the player. A
log, a packet or a disconnect reason can reach other people. Kind: semantic. Confidence: high.

---

## 12. From CONFIGURATION to PLAY

A client that ends LOGIN enters CONFIGURATION. The server finds the position of the player and
loads the columns near it before the end of CONFIGURATION. The rules of this section state the
order of the steps, the wait and the entry to PLAY.

### LOGIN-JOIN-001: Steps of CONFIGURATION

- **Observer:** the vanilla client and a packet capture, through the order of the packets.
- **Behavior:** after LOGIN, the server does the steps of this table in this order. A step starts
  only after the end of the step before it.

| # | Step | Packets of the server | End of the step |
|---|------|-----------------------|-----------------|
| 1 | server data | `custom_payload` on the channel `minecraft:brand`, then `server_links` when the server has links | at once |
| 2 | registries | the packets of `registry.md`, REG-NET-001. The server waits for `select_known_packs` in this step | after `update_tags` |
| 3 | code of conduct, only when the server has one | `code_of_conduct` with the text | `accept_code_of_conduct` from the client |
| 4 | resource pack, only when the server has one | `resource_pack_push` | a final `resource_pack` answer from the client |
| 5 | spawn preparation | none | LOGIN-JOIN-002 |
| 6 | entry | `finish_configuration` | `finish_configuration` from the client (LOGIN-JOIN-004) |

- **Behavior:** the results `accepted` and `downloaded` of a `resource_pack` answer are not final.
  Each other result is final. When the server requires the pack and the client declines it, the
  server sends `disconnect` with `multiplayer.requiredTexturePrompt.disconnect`.
- **Behavior:** the server can start the spawn preparation before the end of steps 1 to 4. No
  observer can see this start, so its time has the kind unspecified. The server sends
  `finish_configuration` only after the end of all the steps 1 to 5.
- **Behavior:** LOGIN-SEQ-007 states the moment of each step. The server does not need to wait for a
  tick before it sends the packets of a step.
- **Behavior:** the server sends `keep_alive` in each step before step 6 (LOGIN-JOIN-005).

Provenance: `source_suggested_black_box_confirmed` for the order: experiments LOGIN-JOIN-E1 and
LOGIN-JOIN-E2. `source_suggested` for `server_links` and for the disconnect of step 4. Kind: wire.
Confidence: high.

### LOGIN-JOIN-002: Spawn preparation

- **Observer:** the player, through the position at the entry and the time before the entry. A
  console command also sees the columns that are loaded.
- **Behavior:** the server does the spawn preparation for each join. A player with a saved
  position also gets it.
- **Behavior:** the spawn preparation has these steps:
  1. The server reads the player file. SAVE-PLAYER-001 of `persistence.md`, paragraph "Default
     position", gives the prepared dimension and the prepared rotation.
  2. The server finds the prepared position. It is `Pos` of the player file. When `Pos` is
     absent, it is the result of the spawn placement (`player-death.md`, PLD-RSP-005).
  3. The server loads the entry columns from the save. It generates each entry column that the
     save does not hold.
  4. The spawn preparation ends when each entry column has the status `minecraft:full`
     (`generation-stages.md`) and has its light.
- **Behavior:** a saved `Pos` is the prepared position with no change. The server does not test
  it against the blocks or the world border.
- **Behavior:** the entry columns are a square of 7 by 7 columns. The column of the prepared
  position is its centre. The view distance does not change the size.
- **Extension:** the join distance `N` sets the size of the square. The square has `2N + 1` by
  `2N + 1` columns. `N` is a whole number from 0 to 32. The default is 3, which gives the square of
  the game.
- **Behavior:** the wait has no time limit. The server continues to answer the other connections
  and to run its ticks during the wait.
- **Edge cases:** a dimension of an embedder can have no world generator. A column that the save does
  not hold is then a column of air (`persistence.md`, SAVE-COLUMN-002), so the wait ends. When `Pos`
  is absent in such a dimension, the prepared position is the result of the spawn placement.
  PLD-DEV-010 of `player-death.md` states the result when the world spawn has no block.

Provenance: `source_suggested_black_box_confirmed` for the saved position, the absent `Pos` and the
size of the square: experiments LOGIN-JOIN-E1, LOGIN-JOIN-E2 and LOGIN-JOIN-E3. `source_suggested`
for the light and the time limit. `design` for the edge case. Reason: no later event gives a column
to a dimension with no world generator, so a wait for a generated column would not end. Kind: semantic. Confidence: high.

### LOGIN-JOIN-003: Entry columns stay loaded

- **Observer:** a console command that reads a block, and the player, through the ground at the
  entry.
- **Behavior:** the server keeps each entry column loaded from step 3 of LOGIN-JOIN-002 until the
  player is in the world. This includes the wait for `finish_configuration` from the client.
- **Behavior:** after the entry, the view of the player keeps the columns loaded. No entry column
  leaves memory between the two.
- **Behavior:** the spawn preparation does not make a column tick. An entity or a block of an entry
  column ticks only when another cause makes the column tick, for example another player.
- **Behavior:** while the spawn placement tests candidates, the server can release the columns of a
  candidate that it refused.
- **Behavior:** when the connection closes before the entry, the server no longer keeps the
  entry columns. The time of this release has the kind unspecified. It is at most 20 ticks after the
  close.

Provenance: `source_suggested_black_box_confirmed` for the wait and the release: experiments
LOGIN-JOIN-E2, LOGIN-JOIN-E3, LOGIN-JOIN-E4 and LOGIN-JOIN-E9. `source_suggested` for the ticks of
a column. Kind: semantic. Confidence: medium.

### LOGIN-JOIN-004: Entry to PLAY

- **Observer:** the vanilla client, through the first packets of PLAY. The client makes its world
  from `login`, and no packet of PLAY before `login` has a world.
- **Behavior:** the entry has these steps:
  1. When all the steps before it have ended, the server sends `finish_configuration`.
  2. The server sends no other packet until the client answers with `finish_configuration`. This
     includes `keep_alive`.
  3. The server does the checks of LOGIN-JOIN-006.
  4. The server puts the player into the world, at the prepared position, dimension and rotation.
  5. The server sends `login` as the first PLAY packet. The other packets of a join follow it.
- **Behavior:** no PLAY packet comes before `login`, with one exception: the `disconnect` packet
  of LOGIN-SEQ-007, LOGIN-JOIN-006, LOGIN-JOIN-007 or LOGIN-JOIN-008, or of a dimension that
  closes. A packet for all the players, for example a chat message or a `player_info_update`, does
  not go to a connection before its `login`.
- **Behavior:** the first `player_position` after `login` holds the prepared position.
- **Behavior:** the other data of the player, for example the inventory, is the content of the
  player file after the checks of step 3, not at the spawn preparation. Another connection of the
  same player can enter and leave between the spawn preparation and step 3. A stale inventory would
  then double the items. After step 3, no other session of the same player can write the file before
  step 4. The prepared position, dimension and rotation replace those of the player file.
- **Behavior:** the player becomes an online player in step 4. Before step 4, the player list, the
  join message, the player count of the status and the selectors do not include it.
- **Behavior:** the server does not find the position again in step 4. A change of these values
  after the spawn preparation has no effect on the prepared position:
  - the blocks at the position;
  - `spawn`;
  - the game rule `respawn_radius`;
  - the world border.
- **Behavior:** the time from `finish_configuration` of the client to `login` has the kind
  unspecified. It is at most 20 ticks.
- **Edge cases:** when the client does not answer `finish_configuration`, the server closes the
  connection. It does this 15 seconds or more after its own `finish_configuration`, and at the
  latest after 30 seconds. The time in which the server takes no packet from the full queue of the
  connection counts too, because the client can keep that queue full. A packet of the
  server before this close has the kind unspecified.
- **Extension:** a dimension of mcrs can close while the server runs. When the prepared dimension
  closes before step 4, the server does the spawn preparation again in another dimension. It does
  not send `finish_configuration` again. A client that gave its answer waits for step 4. The limit
  of 20 ticks does not apply to this wait. The limit of 30 seconds applies.
- **Extension:** when the dimension of a player closes after step 4, the server sends `disconnect`
  with the literal text `The dimension closed.` Then it closes the connection. The `disconnect` can
  come before `login`. The player leaves the dimension as at each other leave (INV-CLS-003). The
  server saves the player at its position in that dimension. A player that changes to the dimension
  when it closes arrives in it first. Another connection of the player cannot enter before the
  server wrote the player file. Then the other players get the leave message of the player.

Provenance: `source_suggested_black_box_confirmed` for the order, the prepared position, and the
close with no answer: experiments LOGIN-JOIN-E1 to LOGIN-JOIN-E4. `source_suggested` for the game
rule, the world border and the player file at step 4. `design` for the limit of 20 ticks: a longer
wait would be a second wait that the spawn preparation is there to prevent. `design` for the
dimension that closes: the vanilla game does not close a dimension. Kind: wire for the
order, semantic for the other lines. Confidence: high.

### LOGIN-JOIN-005: `keep_alive` before the entry

- **Observer:** the vanilla client. It closes a connection that gives no byte for 30 seconds
  (LOGIN-OTH-004), so a long spawn preparation needs `keep_alive`.
- **Behavior:** the server starts a timer when the connection enters CONFIGURATION. Each time
  the timer gets to 15 seconds, the server does one of these actions and starts the timer again:
  - when the client answered the last `keep_alive`, or when there was none, it sends `keep_alive`
    with a new id;
  - when the last `keep_alive` has no answer, it sends `disconnect` with `disconnect.timeout`.
- **Behavior:** the client answers with a `keep_alive` that holds the same id. For an answer with
  another id, and for an answer to no `keep_alive`, the server sends `disconnect` with
  `disconnect.timeout`.
- **Behavior:** the timer runs in each step before the entry, and also during the spawn
  preparation.
- **Behavior:** the timer of PLAY starts at the entry. The first `keep_alive` of PLAY comes 15
  seconds after `login`.

Provenance: `source_suggested_black_box_confirmed` for the times and the two closes: experiments
LOGIN-JOIN-E3 and LOGIN-JOIN-E5. `source_suggested` for an answer to no `keep_alive` and for the
timer in the spawn preparation. Kind: semantic. Confidence: high.

### LOGIN-JOIN-006: Checks at the entry

- **Observer:** a player, through the text of the disconnect screen.
- **Behavior:** LOGIN-SEQ-002 does the checks of a login. CONFIGURATION can be long, and the lists
  can change in that time. The server thus does these checks again after it receives
  `finish_configuration` from the client. The first check that fails refuses the player. The checks
  are a part of unit 2 of LOGIN-SEQ-007.

| # | The player is refused when | Reason |
|---|----------------------------|--------|
| 1 | a player with the same profile id is online | `multiplayer.disconnect.duplicate_login` |
| 2 | the player has a ban | `bans.md`, BAN-JOIN-002 and BAN-JOIN-003 |
| 3 | the whitelist check refuses the player | `whitelist.md`, WL-JOIN-002 |
| 4 | the client address has a ban | `bans.md`, BAN-JOIN-005 |

- **Behavior:** a refusal is the `disconnect` packet of PLAY, with no `login` before it. The server
  then closes the connection.
- **Behavior:** two connections with the same profile id can be in CONFIGURATION at the same time.
  The first one that enters PLAY stays. The other one gets the refusal of row 1.
- **Behavior:** a ban or a change of the whitelist does not close a connection in CONFIGURATION.
  The connection gets the refusal at the entry.
- **Behavior:** the server does not check the player limit again. The connection holds its slot
  from the login (`connection-limits.md`, LIM-FULL-001 and section 7).

Provenance: `source_suggested_black_box_confirmed` for rows 1 to 3 and the packet: experiment
LOGIN-JOIN-E6. `source_suggested` for row 4. `design` for the player limit
(`connection-limits.md`). Kind: semantic. Confidence: high.

### LOGIN-JOIN-007: Failures before the entry

- **Observer:** a player, through the text of the disconnect screen.
- **Behavior:** in each case of this table, the server sends `disconnect` with the reason, and then
  closes the connection.

| Case | Packet of the state | Reason |
|------|---------------------|--------|
| a step of LOGIN-JOIN-001 fails, for example the load of an entry column | CONFIGURATION | `multiplayer.disconnect.configuration_error` |
| the client sends the answer of a step that is not the current step, before the server sent `finish_configuration` | CONFIGURATION | `disconnect.packetError` |
| the client sends the answer of a step that is not the current step, after the server sent `finish_configuration` | PLAY | `disconnect.packetError` |
| the server cannot put the player into the world | PLAY | `multiplayer.disconnect.invalid_player_data` |

- **Edge cases:** an unreadable player file is not a failure. It gives the default player
  (`persistence.md`, SAVE-PLAYER-001).

Provenance: `source_suggested_black_box_confirmed` for the second row: experiment LOGIN-JOIN-E8.
`design` for the third row: the client reads PLAY packets after it receives `finish_configuration`,
so it could not read a packet of CONFIGURATION. `source_suggested` for the other rows. Kind:
semantic. Confidence: medium.

### LOGIN-JOIN-008: Close before the entry

- **Observer:** the other players, a console command, and the save.
- **Behavior:** when the connection closes before step 4 of LOGIN-JOIN-004, the server stops the
  spawn preparation. The player was never in the world, so these are true:
  - no player gets a join message or a leave message;
  - the server writes no player file. A player file that exists keeps its content;
  - the server releases the entry columns (LOGIN-JOIN-003).
- **Behavior:** a column that the spawn preparation generated can stay in the save.
- **Behavior:** a later join of the same player does a new spawn preparation.
- **Behavior:** when the server stops, it closes each connection in CONFIGURATION with the reason
  of `persistence.md`, SAVE-SHUTDOWN-001, step 1. It does not wait for the end of a spawn
  preparation. When the server already sent `finish_configuration`, the packet is the `disconnect`
  of PLAY. This packet and the packet of the third row of LOGIN-JOIN-007 are the exceptions to
  step 2 of LOGIN-JOIN-004. LOGIN-JOIN-DEV-001 records the difference from the game.

Provenance: `source_suggested_black_box_confirmed` for the player file, the messages and the
columns: experiments LOGIN-JOIN-E4 and LOGIN-JOIN-E9. `design` for the reason at a server stop.
Kind: semantic. Confidence: high.

### LOGIN-JOIN-009: Return from PLAY to CONFIGURATION

- **Observer:** the vanilla client. It leaves its world at `start_configuration` and makes a new
  world at the next `login`.
- **Inputs:** a user of the library asks the server to move a player from PLAY to CONFIGURATION.
- **Behavior:** the server does these steps:
  1. It removes the player from the world, as for a player that leaves. It saves the player.
  2. It sends `start_configuration` as the last PLAY packet.
  3. It waits for `configuration_acknowledged`. It then does the steps of LOGIN-JOIN-001.
- **Behavior:** the spawn preparation runs again. It uses the player data of step 1, so the
  prepared position is the position at the departure.
- **Behavior:** LOGIN-JOIN-004 to LOGIN-JOIN-008 apply again. The client gets a new `login`, and
  the checks at the entry run again.

Provenance: `source_suggested`. `registry.md`, REG-NET-001, states the repeat of the registry
packets. Kind: semantic. Confidence: medium. The game has no command in a release that starts this
return, so section 14 has no experiment for it.

---

## 13. Intentional deviations

### LOGIN-SES-DEV-001: One limit for the whole answer body

- **Rule:** LOGIN-SES-007.
- **Rule text:** after the connection, a request has a limit of 5 seconds for each wait for bytes
  of the answer.
- **Implementation:** the HTTP client of the session calls, `ureq` 3.4, has no limit for each
  wait for bytes of the body. It has one limit for the whole body. The implementation sets 5
  seconds for the name resolution, the connect, the send of the request, the wait for the answer
  head and the whole body. It also sets 30 seconds for the whole call and 2 MiB for the body.
- **Reason:** no setting of `ureq` 3.4 limits one wait for bytes inside the body. The answers of
  the session server are small, so the body ends in one wait or in a few waits.
- **Visible to the client:** no. The call is stricter than the rule: it ends as not completed
  (LOGIN-SES-004, row 6) when the whole body takes more than 5 seconds, even when each wait is
  shorter than 5 seconds.
- **Test:** a stalled connection and a closed connection end as not completed, and no request
  repeats. A test of a slow body is not written.

### LOGIN-CFG-DEV-001: Owner login only from the same machine

- **Rule:** LOGIN-CFG-002.
- **Reference:** an integrated server gives the owner's profile to each login whose name is
  equal to the owner's name, with case ignored. The client address has no effect. The server
  makes no key exchange and no call to the session server for that login. The reference
  accepts each login with an offline profile, in offline mode and after the fallback of
  LOGIN-ERR-005. It also accepts such a login when its id is equal to the id of the owner's
  profile.
- **Reason:** a world open to LAN accepts logins from other machines. A player on another
  machine who sends the owner's name must not get the identity of the owner, the operator
  entry of the owner or the owner rights of `difficulty.md`, DIFF-REQ-001 and DIFF-REQ-002.
  A second player with the owner's name is also not safe. A command such as `op` or `kick`
  finds a player by name, so it can act on the wrong one of the two players.
  A process on the same machine connects from a loopback address. The server trusts it as it
  trusts the owner's client.
- **Visible to the client:** yes. A client on another machine with the owner's name gets the key
  exchange in online mode, and its own profile after a successful check. In each other case, its
  disconnect screen shows the text of `multiplayer.disconnect.unverified_username`.
- **Bug reference:** none.
- **Test:** a differential test does not compare a login under the owner's name from an
  address that is not a loopback address.

### LOGIN-HS-DEV-001: Supported range in the version check

- **Rule:** LOGIN-HS-003.
- **Reference:** the argument of the reason is the name of the one game version of the
  server.
- **Reason:** the server accepts more than one version. The name of one version does not
  tell the player which versions work.
- **Visible to the client:** yes. The disconnect screen names a range, for example
  `Incompatible client! Please use 1.21.4 to 26.4`.
- **Bug reference:** none.
- **Test:** a differential test ignores the argument of the reason.

### LOGIN-JOIN-DEV-001: A server stop sends a reason in CONFIGURATION

- **Rule:** LOGIN-JOIN-008.
- **Reference:** a server that stops sends `disconnect` only to the players in PLAY. A connection in
  CONFIGURATION gets no packet. It closes when the process ends. A stop in a spawn preparation can
  also fail with an internal error that keeps the process alive. Experiment LOGIN-JOIN-E10 shows
  both cases.
- **Reason:** a player who waits for a join must see why the connection ended. A stop must always end
  the process (`persistence.md`, SAVE-SHUTDOWN-001).
- **Visible to the client:** yes. The disconnect screen shows "Server closed" in place of a text
  about a lost connection.
- **Bug reference:** none.
- **Test:** a differential test does not compare a connection in CONFIGURATION at a server stop.

### LOGIN-JOIN-DEV-002: An unreadable entry column does not stop the join

- **Rule:** LOGIN-JOIN-007, first row.
- **Reference:** a failure to load an entry column ends the connection with
  `multiplayer.disconnect.configuration_error`.
- **Behavior:** the spawn preparation does not wait for a column whose saved data the server refuses
  to read, also while the server reads the column again. The player enters, and the client gets no
  data for that column. PLD-DEV-010 states the position of a player whose spawn column is such a
  column.
- **Reason:** the server never replaces a column that it cannot read (`persistence.md`,
  SAVE-QUARANTINE-002), so the failure can stay until an operator repairs the save. A disconnect
  would lock the player out of the server for that time.
- **Visible to the client:** yes. The client shows an empty column in place of the disconnect screen.
- **Bug reference:** none.
- **Test:** a differential test does not use a save with an unreadable column near the player.

### LOGIN-JOIN-DEV-003: No return to CONFIGURATION

- **Rule:** LOGIN-JOIN-009.
- **Reference:** the server removes the player from the world before CONFIGURATION, and the client
  gets a new `login` at the next entry.
- **Behavior:** the server never starts this return, and a user of the library cannot start it. A
  client that sends `configuration_acknowledged` in PLAY gets the PLAY `disconnect` with
  `disconnect.packetError`. The server then closes the connection, and the player leaves the world.
- **Reason:** no part of the server needs the return. Each `configuration_acknowledged` is thus an
  answer to no request. No experiment recorded the reason that the game sends for such an answer.
- **Visible to the client:** yes, when the client sends `configuration_acknowledged`.
- **Bug reference:** none.
- **Test:** no test can compare it, because the game has no command that starts the return.

### LOGIN-OTH-DEV-001: The hover of a disconnect reason

- **Rule:** LOGIN-OTH-006, item "Server".
- **Reference:** the server does not change the text of a disconnect packet. It cannot encode most of
  the values of the table, and the player then gets no reason. It encodes some other values, for
  example the key of an instrument or of a song. The client then rejects the packet.
- **Reason:** a player must always see why the session ended.
- **Visible to the client:** yes. The client shows the reason in place of a decode error or a lost
  connection. The hover of the item shows fewer lines.
- **Bug reference:** none.
- **Test:** a differential test does not use a disconnect reason with an item hover.

---

## 14. Experiments

`tools/vanilla-server/experiments/configuration-join/join.py` runs these experiments on one vanilla
server. The server generates a new world with the seed `42` and the view distance `4`. It has a code
of conduct, a resource pack that is not required, and a player limit of 1. The clients are scripted.
A probe reads one block with `execute if block` in the column of a position. It also reads one block
in each of the columns that are 3, 4 and 5 columns away from it on both axes.

| Id | Actions | Result | Rules |
|----|---------|--------|-------|
| LOGIN-JOIN-E1 | A new player joins. The client waits 3 seconds before it answers `code_of_conduct`, and 3 seconds before it declines the resource pack. | The server sends `custom_payload`, `update_enabled_features` and `select_known_packs`. After the answer, it sends the registry packets, `update_tags` and `code_of_conduct`. It sends `resource_pack_push` only after `accept_code_of_conduct`. It sends `finish_configuration` about one second after the answer to the resource pack. After the answer of the client, the first PLAY packet is `login`. `player_position` follows with a surface position. | LOGIN-JOIN-001, LOGIN-JOIN-002, LOGIN-JOIN-004 |
| LOGIN-JOIN-E2 | Move the player of E1 to `200000 200 200000`, and kick it. The player joins again. The client answers `finish_configuration` after 6 seconds. Probe the position before the answer. | The order is the same as in E1. `finish_configuration` comes about one second after the answer to the resource pack. The probe finds the columns at the distances 0 and 3 loaded, and the columns at the distances 4 and 5 not loaded. The first PLAY packet is `login`, and `player_position` holds the saved position. | LOGIN-JOIN-001 to LOGIN-JOIN-004 |
| LOGIN-JOIN-E3 | Set `respawn_radius` to 0 and the world spawn to `100000 100 100000`. A new player joins. The client answers `finish_configuration` after 6 seconds. Before the answer, probe the position, fill the columns of the position with stone, and set the world spawn to `0 100 0`. | The probe gives the result of E2. The player enters inside the stone at `100000.5 63 100000.5`, the position from before the changes. The first `keep_alive` of PLAY comes 15 seconds after `login`. | LOGIN-JOIN-002 to LOGIN-JOIN-005 |
| LOGIN-JOIN-E4 | Set the world spawn to `300000 100 300000`. A new player joins, and the client does not answer `finish_configuration`. Probe the position 4 seconds after the close. | The server closes the connection 15 seconds after `finish_configuration`. The client gets no packet between the two. The probe finds no column loaded. There is no player file and no join message. | LOGIN-JOIN-003, LOGIN-JOIN-004, LOGIN-JOIN-008 |
| LOGIN-JOIN-E5 | Three clients do not answer `select_known_packs`. The first one answers no `keep_alive`, and sends a `custom_payload` after 8 seconds. The second one answers each `keep_alive`. The third one answers with another id. | Each client gets the first `keep_alive` 15 seconds after the start of CONFIGURATION. The first client gets `disconnect` with `disconnect.timeout` 15 seconds later. The second client gets a `keep_alive` each 15 seconds and stays. The third client gets `disconnect` with `disconnect.timeout` directly after its answer. | LOGIN-JOIN-005 |
| LOGIN-JOIN-E6 | Four clients get to `finish_configuration` and wait. Two of them have the same name. Ban the first client, and let it answer. Set the whitelist on, let the second client answer, and set the whitelist off. Let the two clients with the same name answer, one after the other. | No client gets a packet from the ban or from the whitelist change. The first client gets the PLAY `disconnect` with `multiplayer.disconnect.banned.reason`. The second client gets it with `multiplayer.disconnect.not_whitelisted`. The third client gets `login`. The fourth client gets the PLAY `disconnect` with `multiplayer.disconnect.duplicate_login`, and the third client stays. No refused client gets `login`. | LOGIN-JOIN-006 |
| LOGIN-JOIN-E7 | Two clients get to `finish_configuration` and wait. Let them answer one after the other. | The first client enters. The second client gets the PLAY `disconnect` with `multiplayer.disconnect.server_full`. | `connection-limits.md`, section 7 |
| LOGIN-JOIN-E8 | A client sends `finish_configuration` in place of the answer to `select_known_packs`. | The client gets the CONFIGURATION `disconnect` with `disconnect.packetError`. | LOGIN-JOIN-007 |
| LOGIN-JOIN-E9 | Set the world spawn to `400000 100 400000`. A new player joins. The client closes the connection 0.3 seconds after its answer to the resource pack, before `finish_configuration`. Probe the position 4 seconds later. | The probe finds no column loaded. There is no player file, no join message and no leave message. | LOGIN-JOIN-003, LOGIN-JOIN-008 |
| LOGIN-JOIN-E10 | One client does not answer `select_known_packs`. Set the world spawn to `500000 100 500000`. A second client joins and is in the spawn preparation. Run `stop`. | The two clients get no packet. In one run, the server saves the world and exits, and the connections close when the process ends. In another run, the stop fails with an internal error, and the process still runs 30 seconds later. | LOGIN-JOIN-DEV-001 |

---

## 15. Unresolved

- **LQ-02: Handshake decode errors in 26.3** (LOGIN-HS-001). It is not confirmed
  whether a 26.3 server sends any bytes before it closes the connection on an
  unknown intent. A 26.4 server sends none.
- **LQ-04: Text form of an IPv6 address in the has-joined request** (LOGIN-SES-005). It is not
  decided which text form of an IPv6 address the session server accepts in `ip`. The
  sources read for this document do not state it. An IPv4 address is four decimal numbers
  with dots.
- **LQ-06: Item tooltip before the first CONFIGURATION ends** (LOGIN-OTH-006). Start a vanilla client
  of 26.1.2 and of 26.4. Send `login_disconnect` with a hover `show_item` of a stone and no
  components. Move the pointer over the text of the disconnect screen. It is not known whether the
  client shows no tooltip or stops with a crash report.
- **LQ-05: Failed secret decryption in 26.3** (LOGIN-ERR-005). The first row says that the
  frame is encrypted when a decryption fails. The server has no shared secret when the
  decryption of the secret fails or gives a wrong length. It is not stated which frame the
  server sends then. The server sends a plain frame until this is answered.
