# Proxy forwarding: behavioural specification

This document states how a backend server accepts a player that a proxy forwards. There are two
modes:

- In the Velocity mode, the backend gets the profile and the address of the player in a signed
  answer to a LOGIN custom query. The signature proves that the data comes from the proxy.
- In the BungeeCord mode, the backend gets them in the host field of the handshake. The data has
  no signature. A token of BungeeGuard in the data shows that the proxy sent it.

The backend does not authenticate the player. The proxy authenticates the player only when the
proxy runs in online mode. A signature or a token does not prove the identity of the player.

Velocity and BungeeCord are not the game. They are open-source proxies. BungeeGuard is a plugin
for the proxy. The Velocity mode has these sources: the public documentation and the public source
of Velocity, and the public source of the Paper server, which is a backend that Velocity supports.
The BungeeCord mode has these sources: the public documentation of BungeeCord and BungeeGuard, and
the experiment of section 7. No source code is a source of that mode.

This document extends `login.md`. It uses the packets, the wire types and the login sequence of
that document. It states only the differences that forwarding makes.

## 0. Conventions

### 0.1 Terms

- **Proxy**: a Velocity or BungeeCord instance between the player's client and the backend. The
  backend sees the proxy as its client.
- **Backend**: the server behind the proxy. In this document, the backend is mcrs.
- **Forwarding**: the backend takes the profile and the address of the player from the proxy.
  Forwarding is on in the Velocity mode and in the BungeeCord mode.
- **Velocity mode**: the "modern" forwarding mode of Velocity.
- **BungeeCord mode**: the IP forwarding of BungeeCord, with or without a token of BungeeGuard.
- **Secret**: a text that the proxy and the backend share. The proxy configuration calls it the
  forwarding secret.
- **Key**: the UTF-8 bytes of the secret. The key is the HMAC key.
- **Forwarding query**: the `custom_query` that the backend sends to get the forwarded data.
- **Forwarding answer**: the `custom_query_answer` that has the transaction id of the forwarding
  query.
- **Payload**: the bytes of the forwarding answer after its presence Boolean.
- **Signature**: the first 32 bytes of the payload.
- **Signed data**: all the bytes of the payload after the signature.
- **Forwarding version**: the first field of the signed data. It selects the layout of the
  signed data.
- **Requested version**: the highest forwarding version that the backend accepts. The
  forwarding query carries it.
- **Token**: a text that the proxy and the backend share in the BungeeCord mode. BungeeGuard adds
  it to the forwarded data.
- **Token property**: the property that carries the token (FWD-BC-005).
- **Trust**: the input that states how the backend trusts the data of the BungeeCord mode
  (FWD-CFG-003).
- **Forwarded profile**: the profile that forwarding gives: an id, a name and properties.
- **Forwarded address**: the client address in the signed data, or in the host field of the
  BungeeCord mode.
- **Direct client**: a client that connects to the backend without the proxy.

Other terms are as `login.md`, section 0.1, defines them.

### 0.2 Wire types

The wire types are those of `login.md`, section 0.2. In addition:

| Type | Form |
|------|------|
| HMAC-SHA256 | the 32-byte HMAC of RFC 2104 with the hash SHA-256 (FIPS 180-4) |

### 0.3 Provenance and confidence

This document uses the labels of `registry.md`, section 0.3, with one change. For the Velocity
mode, "the reference" is the public source of Velocity and of Paper, not the game. A rule
that only that source supports has the label `source_suggested`.

The BungeeCord mode has no reference. A rule cites the experiment FWD-E1 for the bytes that the
proxy sends. What the backend accepts is a choice of mcrs with the label `design`.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `FWD-CFG` | server inputs |
| `FWD-REQ` | the forwarding query |
| `FWD-ANS` | the layout of the forwarding answer |
| `FWD-CHK` | the checks of the forwarding answer and their results |
| `FWD-USE` | the use of the forwarded data after a successful check |
| `FWD-BC` | the BungeeCord mode: the host field, its checks and the token |

Sections 2 to 4 apply only to the Velocity mode. Sections 6 and 7 apply only to the BungeeCord
mode. Sections 1 and 5 apply to both modes.

### 0.5 Scope

In scope:

- the LOGIN state of a network connection when forwarding is on;
- the forwarding versions 1 and 4 of the Velocity mode;
- the host field of the handshake in the BungeeCord mode.

Out of scope:

- the two modes on one server at the same time;
- the STATUS state, except the host field (FWD-BC-001, FWD-BC-004). A status request through the
  proxy uses the socket address;
- the forwarding versions 2 and 3. The proxy uses them only for clients older than protocol
  `761` (game version 1.19.3). The backend rejects them (FWD-CHK-003).

---

## 1. Server inputs

### FWD-CFG-001: Forwarding mode and secret

- **Inputs:** a forwarding mode: off, Velocity or BungeeCord. The default is off. One server uses
  one mode. The Velocity mode has a secret, as text. The BungeeCord mode has a trust
  (FWD-CFG-003).
- **Behavior:** when the mode is off, the login is that of `login.md`. The backend sends no
  forwarding query.
- **Behavior:** when forwarding is on, every login on a network connection uses it.
- **Behavior:** the key is the UTF-8 bytes of the secret. The backend does not trim the
  secret and does not change it in any other way.
- **Behavior:** in the Velocity mode with an empty secret, the server does not start. The
  library returns a configuration error.
- **Note:** the proxy reads its secret from a file. It joins the lines of the file and removes
  each line terminator. So the secret of the backend must not contain a line terminator.

Provenance: `documentation` for the shared secret, `source_suggested` for the key bytes and the
line terminators. `design` for the empty secret: an empty key lets each party that knows the
format forge a login. Kind: semantic. Confidence: high.

### FWD-CFG-002: Forwarding excludes online mode

- **Behavior:** when forwarding is on, the backend never uses online mode. It never sends the
  key data of `login.md`, LOGIN-SEQ-005 or LOGIN-KEY-001, and it never calls the session server.
- **Behavior:** a configuration that turns on both forwarding and online mode is a
  configuration error. The server does not start.
- **Behavior:** the library has no form for forwarding together with online mode. A server that reads
  text settings refuses the two settings together, and the error names the online mode.
- **Reason:** the proxy, not the backend, authenticates the player when it runs in online
  mode. When a backend sends key data, a Velocity proxy ends the connection to the backend. The
  player cannot join. The documentation of BungeeCord also requires a backend without online mode.
- **Note:** the per-IP accept limit applies in both modes, except to the proxies of FWD-CFG-004.

Provenance: `documentation` (the backend must have online mode off), `source_suggested` for
the result in the proxy. `design` for the configuration error. Kind: semantic. Confidence: high.

### FWD-CFG-003: Trust of the BungeeCord mode

- **Inputs:** the trust has one of these two values. It has no default:
  - a list of one or more tokens, each with one character or more;
  - unverified. The operator must select this value by its name.
- **Behavior:** the library does not trim a token and does not change it in any other way. An empty
  list and an empty token are configuration errors. The library has no form for the unverified
  value together with a token.
- **Behavior:** a server can read the list from one text setting. A comma then separates the
  tokens, and the whitespace around a token is not a part of it. So a token of such a setting
  cannot contain a comma. An empty item is an empty token. A text that is empty or only whitespace
  gives no token.
- **Behavior:** for a server that reads text settings, each of these is a configuration error. The
  server does not start:
  - the BungeeCord mode with no token and without the unverified value;
  - an empty token;
  - a token when forwarding is off, in the Velocity mode or with the unverified value;
  - a secret that is not empty when forwarding is off or in the BungeeCord mode, with each trust.
- **Reason:** an operator who sets a token or a secret but not the mode would otherwise run an open
  server.
- **Behavior:** in the BungeeCord mode, with each trust, the server accepts connections only over
  TCP. It does not start the WebTransport listener. The Velocity mode does not change.
- **Reason:** the proxy does not use WebTransport. That listener uses the same port number over
  UDP. An operator who closes only the TCP port would leave a second entry.
- **Reason:** the data of the BungeeCord mode has no signature. Without a token, a peer can forge a
  profile and an address. It can take the id of an operator or a loopback address.
- **Behavior:** the unverified value is safe only when both conditions are true:
  - a firewall admits the proxy alone;
  - `ip_forward` is on in the proxy. When it is off, a client can forge the data through the proxy
    (FWD-BC-002), and no firewall stops it.
- **Behavior:** with the unverified value, the server logs a warning when it starts. The warning
  names both conditions.

Provenance: `documentation` for the list of tokens, the risk and the firewall. The experiment
FWD-E1 shows the result of `ip_forward`. `design` for the other behaviour. Kind: semantic.
Confidence: high.

### FWD-CFG-004: Addresses of the proxies

- **Inputs:** the proxies that forward, as upstreams without a header (`proxy-protocol.md`,
  PXP-CFG-001). Each one is an exact IP address, or the value "any address". The default is no proxy.
- **Behavior:** the per-IP accept limit does not charge a listed proxy (PXP-USE-002). A proxy with a
  loopback address does not need an entry.
- **Behavior:** the list does not control access. A connection from another address gets the same
  forwarding checks, and the accept limit charges it.
- **Behavior:** a server that reads text settings takes the list from one setting. A comma separates
  the addresses, and the text `any` means any address. An empty text gives no proxy.
- **Behavior:** for such a server, a list with forwarding off is a configuration error. An address that
  does not parse is a configuration error also. The server does not start.
- **Behavior:** when an address is in this list and is also an upstream with a header, the header is
  necessary.
- **Reason:** one proxy opens a connection for each player and for each status request. The limit
  would refuse the players of a proxy that the server does not know.

Provenance: `design`. Kind: semantic. Confidence: high.

## 2. The forwarding query

### FWD-REQ-001: When the backend sends the forwarding query

- **Inputs:** a serverbound `hello`, on a connection with forwarding on.
- **Behavior:** the backend checks the name in `hello` as `login.md`, LOGIN-SEQ-001, states.
  When the name is valid, the backend sends the forwarding query as its next packet.
- **Behavior:** the backend sends no other LOGIN packet before the forwarding answer arrives,
  except `login_disconnect`.
- **Behavior:** the backend does not make the offline profile of LOGIN-SEQ-001. The profile of
  the login is the forwarded profile (FWD-USE-001).
- **Postconditions:** the forwarding query is a plain, uncompressed frame. No layer is on at
  this point.
- **Edge cases:** when the backend does not send the forwarding query before
  `login_finished`, the proxy disconnects the player with this text: "Your server did not send
  a forwarding request to the proxy. Make sure the server is configured for Velocity
  forwarding."

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### FWD-REQ-002: Content of the forwarding query

| Field | Value |
|-------|-------|
| transaction id | a VarInt that the backend selects |
| channel | `velocity:player_info` |
| data | one byte: the requested version, `0x04` |

- **Behavior:** the requested version is `4` for every protocol version that `login.md`,
  LOGIN-VER-001, accepts.
- **Behavior:** the proxy selects the forwarding version from the requested version and the
  protocol version of the player's client. For a client of protocol `761` or later, it
  selects:
  - `4` when the requested version is `4` or more;
  - `1` in all other cases.
- **Reason:** every protocol version that mcrs accepts is later than `761`. So the proxy sends
  version `1` or `4`, and the two layouts are equal (FWD-ANS-001). Version `4` tells the proxy
  that the backend expects the chat session of the player in the PLAY state, and no key data
  in LOGIN. Paper requests the same version, so the proxy uses a path that many servers use.
- **Behavior:** the transaction id value is unspecified. The backend recognizes only the value
  that it sent in this login.
- **Edge cases:** when the data of a query is not exactly one byte, the proxy uses the
  requested version `1`.

Provenance: `source_suggested` for the channel, the data byte and the selection of the proxy.
`design` for the version `4`. Kind: wire, except the transaction id value, which is
unspecified. Confidence: medium.

## 3. The forwarding answer

### FWD-ANS-001: Layout of the payload

The payload of a forwarding answer has this layout for the forwarding versions 1 and 4:

| # | Field | Type | Limit that the backend applies |
|---|-------|------|--------------------------------|
| 1 | signature | 32 bytes | exactly 32 bytes |
| 2 | forwarding version | VarInt | `1` or `4` (FWD-CHK-003) |
| 3 | client address | String | at most 32767 bytes; an IP address literal |
| 4 | profile id | UUID | |
| 5 | profile name | String | String (16) |
| 6 | property count | VarInt | from `0` to `16` |
| 7 | each property: name | String | String (64) |
| 8 | each property: value | String | String (32767) |
| 9 | each property: signature | Optional String | String (1024) |

- **Behavior:** the signature is the HMAC-SHA256 of the signed data, with the key. The signed
  data is fields 2 to 9.
- **Behavior:** a String is a VarInt count of UTF-8 bytes, then the bytes, as in `login.md`,
  section 0.2.
- **Behavior:** the client address is the text form of the IP address of the player's
  connection to the proxy: four decimal numbers with dots for IPv4, or the RFC 5952 or RFC 4291
  text form for IPv6. It is never a host name and has no port.
- **Behavior:** the proxy writes the signature Boolean of a property as false when the
  property has no signature or an empty signature.
- **Behavior:** the payload ends after the last property. The layout of version 4 has no field
  that version 1 does not have.
- **Note:** the limits of rows 5 to 9 are those of the profile in `login_finished`
  (`login.md`, LOGIN-PKT-003). A profile that is in these limits can go to every vanilla
  client.

Provenance: `source_suggested` for the layout. `design` for the limits of rows 5 to 9 and for
the end of the payload: see "Intentional deviations". Kind: wire. Confidence: medium.


## 4. Checks and results

### FWD-CHK-001: Order of the checks

When the backend waits for the forwarding answer and receives a `custom_query_answer`, it
does these checks in this order. The first check that fails gives the result of its row. Then
the backend closes the connection.

| # | Check | Result when the check fails |
|---|-------|-----------------------------|
| 1 | the transaction id is equal to the id of the forwarding query | `login_disconnect` with `multiplayer.disconnect.unexpected_query_response` |
| 2 | the answer has a payload (the presence Boolean is true) | `login_disconnect` with the text "This server requires you to connect with Velocity." |
| 3 | the payload has at least 32 bytes, and the signature is correct (FWD-CHK-002) | `login_disconnect` with the text "Unable to verify player details" |
| 4 | the forwarding version is `1` or `4` (FWD-CHK-003) | `login_disconnect` with the text "Unsupported forwarding version" |
| 5 | the signed data obeys the layout and the limits of FWD-ANS-001 | `login_disconnect` with the text "Malformed player details" |

- **Behavior:** each text in the table is a plain text component with no style. A row with a
  translation key has no argument.
- **Behavior:** when all checks pass, the backend continues as FWD-USE-003 states.
- **Behavior:** the proxy shows the text of the `login_disconnect` to the player. The proxy
  can add its own text around it.

Provenance: `source_suggested` for rows 1 to 3 and their texts. `design` for the texts of rows
4 and 5: see "Intentional deviations". Kind: semantic. Confidence: medium.

### FWD-CHK-002: Signature check

- **Behavior:** the backend computes the HMAC-SHA256 of the signed data with its key. The
  signature is correct when it is equal to the result in all 32 bytes.
- **Behavior:** the backend checks the signature before it decodes a field of the signed
  data. A wrong signature gives row 3 of FWD-CHK-001, also when the signed data is malformed.
- **Behavior:** the time of the comparison does not depend on the position of the first byte
  that is different.

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

### FWD-CHK-003: Forwarding version check

- **Behavior:** the backend accepts the forwarding versions `1` and `4`. It rejects every other
  value with row 4 of FWD-CHK-001. This includes `0`, a negative value, `2`, `3`, and each
  value above the requested version.
- **Reason:** the versions 2 and 3 carry key data that the proxy sends only for clients older
  than protocol `761`. The backend does not accept such a client (`login.md`, LOGIN-HS-003).

Provenance: `source_suggested` for the bound by the requested version. `design` for the
rejection of `2` and `3`. Kind: semantic. Confidence: medium.

### FWD-CHK-004: Direct client

- **Inputs:** a vanilla client that connects to the backend without the proxy, while
  forwarding is on.
- **Behavior:** the vanilla client answers the forwarding query with the same transaction id
  and no payload (`login.md`, LOGIN-OTH-002).
- **Behavior:** the backend sends `login_disconnect` with the text "This server requires you
  to connect with Velocity." (row 2 of FWD-CHK-001). The vanilla client shows this text.
- **Behavior:** a Velocity proxy in a mode other than modern forwarding also answers with no
  payload, with the same result.

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

### FWD-CHK-005: No answer

- **Behavior:** the backend has no separate time limit for the forwarding answer. The login
  timeout of `login.md`, LOGIN-OTH-004, applies. The wait for the answer is a part of the 600
  ticks.
- **Behavior:** at the end of the timeout, the backend sends `login_disconnect` with
  `multiplayer.disconnect.slow_login`, as a plain, uncompressed frame. Then it closes the
  connection.
- **Behavior:** the 30-second read limit of LOGIN-OTH-004 can close the connection first,
  without a packet.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### FWD-CHK-006: Other packets during the wait

- **Behavior:** while the backend waits for the forwarding answer, every other serverbound
  LOGIN packet is an error as in `login.md`, LOGIN-ERR-001.
- **Behavior:** a `custom_query_answer` when the backend does not wait for the forwarding
  answer gives `multiplayer.disconnect.unexpected_query_response` (LOGIN-OTH-002). This
  includes a second forwarding answer.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

## 5. Use of the forwarded data

### FWD-USE-001: Forwarded profile

- **Behavior:** after a successful check, the profile of the player is the forwarded profile:

| Part | Velocity mode | BungeeCord mode |
|------|---------------|-----------------|
| id | the profile id of the payload | the profile id of the host field |
| name | the profile name of the payload | the name of the serverbound `hello` |
| properties | the properties of the payload | the properties of the host field, without the token property |

- **Behavior:** the properties keep their order, their values and their signatures.
- **Behavior:** the backend ignores the profile id of the serverbound `hello`. In the Velocity
  mode, it also ignores the name of `hello` for the profile.
- **Behavior:** the owner profile of `login.md`, LOGIN-CFG-002, does not apply. A forwarded
  login with the owner's name gets the forwarded profile.
- **Behavior:** the refusal of `login.md`, LOGIN-CFG-002, for an offline id equal to the id of
  the owner's profile does not apply to a forwarded login.
- **Behavior:** a property keeps its signature. A property without a signature stays without
  a signature.
- **Behavior:** the backend uses the forwarded profile in `login_finished` and in every later
  use of the player's profile: the ban list, the whitelist, the check for a player with the
  same id (`login.md`, LOGIN-SEQ-002), and the player entries that other clients receive.
- **Postconditions:** the `textures` property reaches each vanilla client unchanged. So each
  client shows the skin of the player.

Provenance: `source_suggested` for the Velocity mode, `design` for the BungeeCord mode. Kind:
semantic. Confidence: high.

### FWD-USE-002: Forwarded address

- **Behavior:** after a successful check, the client address of the connection is the
  forwarded address. The port is the port of the socket.
- **Behavior:** the backend uses the forwarded address in place of the socket address in every
  use of the client address. This includes the address ban check of `bans.md`, BAN-JOIN-005,
  and the address of a player that `ban-ip` with a player name bans.
- **Behavior:** before a successful check, the client address is the socket address. A failed
  check does not change it. In the BungeeCord mode, the check ends before `hello` (FWD-BC-004).

Provenance: `source_suggested` for the Velocity mode, `design` for the BungeeCord mode. Kind:
semantic. Confidence: high.

### FWD-USE-003: Sequence of a forwarded login

This is the sequence of the Velocity mode. FWD-BC-006 states that of the BungeeCord mode.

| # | Direction | Packet | Note |
|---|-----------|--------|------|
| 1 | serverbound | `intention` | |
| 2 | serverbound | `hello` | the proxy sends the player's name |
| 3 | clientbound | `custom_query` | FWD-REQ-002 |
| 4 | serverbound | `custom_query_answer` | FWD-ANS-001 |
| 5 | — | the checks of FWD-CHK-001 | |
| 6 | clientbound | `login_compression` (26.3) or `setup_compression` (26.4) | when compression is on |
| 7 | clientbound | `login_finished` | the forwarded profile |
| 8 | serverbound | `login_acknowledged` | |

- **Behavior:** after step 5, the backend continues with the verification of `login.md`,
  LOGIN-SEQ-002. LOGIN-SEQ-007 of that document states the moment of each step.
- **Behavior:** the cipher layer stays off. In 26.4, the backend sends no `apply_options`.
  The options of `login_finished` are as LOGIN-PKT-004 states for a login without the cipher
  layer.
- **Behavior:** rows 1 to 6 are plain, uncompressed frames. The compression of rows 7 and 8 is
  as `login.md`, LOGIN-SEQ-003, states.

Provenance: `source_suggested`, `design` for the moment of the verification (LOGIN-SEQ-007). Kind:
wire. Confidence: medium.

## 6. The BungeeCord mode

In the BungeeCord mode, the proxy puts the forwarded data in the host field of `intention`
(`login.md`, LOGIN-HS-001). The backend sends no query. This section writes U+0000 as `␀`.

### FWD-BC-001: Limit of the host field

- **Behavior:** in the BungeeCord mode, the host field is a String (4096) for every intent and
  every protocol version. In each other mode, the limits of LOGIN-HS-001 do not change.
- **Behavior:** a longer host field is a decode error. The server closes the connection without a
  packet.
- **Reason:** the host field holds the host of the client and the properties. The value and the
  signature of the `textures` property alone can have more than 1024 characters.

Provenance: `design`. Kind: wire. Confidence: high.

### FWD-BC-002: Layout of the host field

U+0000 separates the fields. The fields have this order:

| # | Field | Presence |
|---|-------|----------|
| 1 | host: the host that the client sent | always |
| 2 | Floodgate field: a field that starts with `^Floodgate^` | optional, only directly after the host |
| 3 | client address | required |
| 4 | profile id | required |
| 5 | properties, as JSON (RFC 8259) | optional |

- **Behavior:** the backend ignores the content of the Floodgate field.
- **Behavior:** an empty field is present. An absent or empty field 5 means no properties.
- **Behavior:** a field after field 5 is malformed.
- **Behavior:** field 5 is one JSON array. Each element is an object with these keys:
  - `name` and `value`: a string, required;
  - `signature`: a string or null, optional. An absent, null or empty signature means that the
    property has no signature.
- **Behavior:** the backend ignores each other key. Each other JSON value, and a second `name`,
  `value` or `signature` in one object, is malformed.
- **Behavior:** the backend decodes the JSON escapes before it compares or limits a string.
- **Behavior:** every other use of the host reads field 1 only. An example is the connection id
  filter of `login.md`, LOGIN-HS-004.
- **Note:** with `ip_forward` on, the proxy cuts the host of the client at its first U+0000. So a
  client cannot add a field through the proxy. With `ip_forward` off, the proxy forwards the host
  unchanged, and a client can forge fields 3 to 5. The token check rejects such a login. The
  unverified trust accepts it.

Provenance: `design` for the accepted forms. The experiment FWD-E1 (section 7.1) shows the form
that the proxy sends, except the Floodgate field. That field comes from the report of an operator
who uses Floodgate, and no experiment covers it (FU-04). Kind: wire. Confidence: high, and medium
for the Floodgate field.

### FWD-BC-003: Values and limits

- **Behavior:** the client address is an IP address literal, as FWD-ANS-001 states. It is never a
  host name. It has no port and no brackets.
- **Behavior:** the backend removes a zone from an IPv6 address: the `%` and the text after it. An
  IPv4-mapped IPv6 address becomes the IPv4 address in its last 32 bits.
- **Behavior:** the profile id is 32 hexadecimal digits, or the form with dashes (8-4-4-4-12
  digits). The case of the digits has no effect.
- **Behavior:** the limits of FWD-ANS-001, rows 6 to 9, apply to the properties after the backend
  removes the token property (FWD-BC-005). So 16 properties and one token property are valid.

Provenance: `design`. The limits are those of the profile that each vanilla client can read. One
form for each address gives one ban match for each player. Kind: semantic. Confidence: high.

### FWD-BC-004: Order of the checks

For the intents `2` and `3`, the backend does these checks in this order. The first check that
fails gives the result of its row: `login_disconnect` with the text. Then the backend closes the
connection.

| # | Check | Text when the check fails |
|---|-------|---------------------------|
| 1 | the host field has a client address and a profile id (fields 3 and 4 of FWD-BC-002) | "This server requires you to connect with BungeeCord." |
| 2 | the fields and the JSON obey FWD-BC-002 | "Malformed player details" |
| 3 | the token is correct (FWD-BC-005). The unverified trust does not do this check | "Unable to verify player details" |
| 4 | the client address, the profile id and the properties obey FWD-BC-003 | "Malformed player details" |

- **Behavior:** the checks come after the transfer check (`login.md`, LOGIN-HS-002) and the
  version check (LOGIN-HS-003).
- **Behavior:** the checks come before the backend reads `hello`. The backend sends the result
  also when `hello` does not arrive.
- **Behavior:** a wrong token gives row 3, also when the client address is malformed.
- **Behavior:** each text is a plain text component with no style. The proxy shows it to the
  player.
- **Behavior:** a direct client sends no U+0000. It gets row 1, and the vanilla client shows the
  text.
- **Behavior:** for the intent `1`, the backend does not look at the forwarded data. It does not
  need the data and does not reject malformed data. A status request without the proxy works.

Provenance: `design`. Row 1 tells a player or an operator what is wrong before a token matters. A
peer without a token learns nothing about the checks of row 4. The experiment FWD-E1 shows that
the proxy shows the text. Kind: semantic. Confidence: high.

### FWD-BC-005: Token check

- **Behavior:** the token property is a property with the name `bungeeguard-token`. The comparison
  of the name is exact and does not ignore case. The backend ignores the signature of the token
  property.
- **Behavior:** the token is correct when both conditions are true:
  - there is exactly one token property;
  - the UTF-8 bytes of its value are equal to the bytes of one configured token.
- **Behavior:** the backend must not reveal a configured token through the time of the comparison.
  The time must not depend on these facts:
  - the content of the two tokens, or the position of the first difference;
  - the length of a configured token, or whether the two lengths are equal;
  - which configured token is equal.
- **Behavior:** with each trust, the backend removes every token property before it uses the
  profile. So no other client, plugin or save file receives a token.
- **Behavior:** no token appears in a log line, an error or a disconnect text. This applies to a
  sent token and to a configured token.
- **Behavior:** the host field as received does not appear there either, for every intent and also
  after a decode error. Field 1 can appear.

Provenance: `documentation` for the token in the handshake and the list of tokens that the backend
accepts. `design` for the other behaviour: a token is a password, and each reader of a token can
forge a login. Kind: semantic. Confidence: high.

### FWD-BC-006: Sequence of a forwarded login

| # | Direction | Packet | Note |
|---|-----------|--------|------|
| 1 | serverbound | `intention` | the host field of FWD-BC-002 |
| 2 | — | the checks of FWD-BC-004 | |
| 3 | serverbound | `hello` | the name of the player |
| 4 | clientbound | `login_compression` (26.3) or `setup_compression` (26.4) | when compression is on |
| 5 | clientbound | `login_finished` | the forwarded profile |
| 6 | serverbound | `login_acknowledged` | |

- **Behavior:** the backend checks the name in `hello` as `login.md`, LOGIN-SEQ-001, states. When
  the name is valid, the backend continues with LOGIN-SEQ-002 at its next tick.
- **Behavior:** the backend sends no `custom_query`. LOGIN-OTH-002 gives the result of a
  `custom_query_answer`.
- **Behavior:** the cipher layer and the frames are as FWD-USE-003 states for the same packets.

Provenance: `design`. The experiment FWD-E1 shows rows 1 and 3. Kind: wire. Confidence: high.

## 7. Experiment and examples of the BungeeCord mode

### 7.1 Experiment FWD-E1: the host field of the proxy

The proxy is an unmodified BungeeCord, version 26.1-R0.1-SNAPSHOT, build 2119, with BungeeGuard
1.4.

1. Start the proxy in offline mode with `ip_forward` on. Put a listener that records the bytes in
   the place of the backend.
2. Join as `Steve` with each of the protocol versions `769`, `771`, `774`, `776`, `777` and `778`.
3. Join from an IPv6 address.
4. Join with a client host of 255 characters, of 300 characters, and `mc.example.com␀FML3␀`.
5. Answer a join with `login_disconnect`.
6. Remove BungeeGuard and set `ip_forward` to off. Join with the protocol version `774` and each of
   these client hosts: `mc.example.com`,
   `mc.example.com␀203.0.113.66␀11111111222243338444555555555555`, and the same with `␀[]` at its
   end.

Observed result with `ip_forward` on:

- The layout is the same for each protocol version. The handshake has the protocol version of the
  client and the intent `2`. The next frame is `hello` with the name and the offline id.
- The host field has fields 1, 3, 4 and 5 of FWD-BC-002. The profile id has no dashes. The token
  property has an empty signature.
- The proxy does not compress an IPv6 address: `::1` arrives as `0:0:0:0:0:0:0:1`.
- The proxy forwards the host of 255 characters whole. It refuses the host of 300 characters.
- Of the client host with U+0000, only `mc.example.com` arrives in field 1.
- The proxy sends no `custom_query_answer`. It shows the text of `login_disconnect` to the player.

Observed result with `ip_forward` off: each of the three hosts arrives unchanged, with every U+0000.

### 7.2 Worked example

The configured tokens are `second-example-token` and this text:

```text
Kq7Vw2ZrT9mXc4LbN8sYh3PdG6fJ1aQeR5uEo0WiB7tMkC2xDvH9zUnS4gApF8yL
```

The host field is one line. `␀` is U+0000, and `\u003d` is a JSON escape of six characters:

```text
mc.example.com␀203.0.113.7␀11111111222243338444555555555555␀[{"name":"textures","value":"c2tpbg\u003d\u003d","signature":"c2lnbmVk"},{"name":"bungeeguard-token","value":"Kq7Vw2ZrT9mXc4LbN8sYh3PdG6fJ1aQeR5uEo0WiB7tMkC2xDvH9zUnS4gApF8yL","signature":""}]
```

The next packet is `hello` with the name `Steve` and the id
`5627dd98-e6be-3c21-b8a8-e92344183641`. The result is an accepted login:

| Value | Result |
|-------|--------|
| profile id | `11111111-2222-4333-8444-555555555555` |
| profile name | `Steve` |
| properties | one: `textures`, value `c2tpbg==`, signature `c2lnbmVk` |
| client address | `203.0.113.7`, with the port of the socket |

### 7.3 Table of cases

These short forms apply to the table:

- `A` is `203.0.113.7`. `I` is `11111111222243338444555555555555`.
- `T` is `{"name":"bungeeguard-token","value":"<the 64-character token of 7.2>","signature":""}`.
- `S` is `{"name":"textures","value":"skin","signature":"signed"}`.
- "Tokens" is a backend with the two tokens of 7.2. "Unverified" is a backend with the unverified
  trust.
- **connect**, **token** and **malformed** are the texts of rows 1, 3 and 4 of FWD-BC-004.
- In all other cases, the login is accepted. The table gives the properties, and the address
  when it is not `A`.

| # | Host field | Tokens | Unverified |
|---|------------|--------|------------|
| 1 | `mc.example.com` | **connect** | **connect** |
| 2 | `mc.example.com␀A` | **connect** | **connect** |
| 3 | `mc.example.com␀^Floodgate^x␀A` | **connect** | **connect** |
| 4 | `mc.example.com␀FML3␀` | **token** | **malformed** |
| 5 | `mc.example.com␀A␀I`, and the same with `␀` at its end | **token** | none |
| 6 | `mc.example.com␀A␀I␀[S]` | **token** | `S` |
| 7 | `mc.example.com␀A␀I␀[T]`, the last letter of the token is `l` | **token** | none |
| 8 | `mc.example.com␀A␀I␀[T,T]` | **token** | none |
| 9 | `mc.example.com␀A␀I␀[T]␀more` | **malformed** | **malformed** |
| 10 | `mc.example.com␀A␀I␀T`, and the same with `[T` | **malformed** | **malformed** |
| 11 | `mc.example.com␀A␀I␀[T,{"name":"textures"}]` | **malformed** | **malformed** |
| 12 | `mc.example.com␀A␀I␀[T,{"name":"textures","value":"skin","signature":1}]` | **malformed** | **malformed** |
| 13 | `mc.example.com␀localhost␀I␀[T]` | **malformed** | **malformed** |
| 14 | `mc.example.com␀localhost␀I␀[S]` | **token** | **malformed** |
| 15 | `mc.example.com␀203.0.113.7:25565␀I␀[T]` | **malformed** | **malformed** |
| 16 | `mc.example.com␀A␀1111␀[T]` | **malformed** | **malformed** |
| 17 | `mc.example.com␀A␀I␀[T, 17 times S]` | **malformed** | **malformed** |
| 18 | `mc.example.com␀A␀I␀[T, 16 times S]` | 16 times `S` | 16 times `S` |
| 19 | `mc.example.com␀A␀11111111-2222-4333-8444-555555555555␀[T]` | none | none |
| 20 | `mc.example.com␀^Floodgate^x␀A␀I␀[S,T]` | `S` | `S` |
| 21 | `mc.example.com␀2001:db8:0:0:0:0:0:7␀I␀[T]` | none, `2001:db8::7` | none, `2001:db8::7` |
| 22 | `mc.example.com␀2001:db8::7%eth0␀I␀[T]` | none, `2001:db8::7` | none, `2001:db8::7` |
| 23 | `mc.example.com␀::ffff:203.0.113.7␀I␀[T]` | none | none |
| 24 | `mc.example.com␀A␀I␀[T]`, with the token `second-example-token` | none | none |
| 25 | `mc.example.com␀A␀I␀[T,{"name":"textures","value":"skin","signature":null,"extra":1}]` | `textures` with no signature | `textures` with no signature |
| 26 | `mc.example.com␀A␀I␀[T]`, the name of the property is `BungeeGuard-Token` | **token** | the property, with no signature |

## 8. Intentional deviations

These entries compare mcrs with Paper as a backend in the Velocity mode. The vanilla game has no
forwarding. The BungeeCord mode has no reference, so it has no entry.

- **Rule:** FWD-CHK-001, row 4, and FWD-CHK-003.
  - **Reference:** Paper rejects only a version above `4`. It signals the error as an internal
    error, and the connection ends with a generic text. It accepts `2` and `3` and ignores
    their key data.
  - **Visible to the client:** no. The proxy never sends such a version for a client that
    mcrs accepts.
  - **Test:** a differential test skips this case.
- **Rule:** FWD-CHK-001, row 5, and FWD-ANS-001, the limits of rows 5 to 9 and the end of the
  payload.
  - **Reference:** Paper reads the property strings with a limit of 32767 characters and the
    property count with no limit. It ignores bytes after the last property. A decode error
    ends the connection with a generic text.
  - **Visible to the client:** no. A proxy that the player uses sends profiles of the session
    server, which are in the limits.
  - **Test:** a differential test skips this case.
- **Rule:** FWD-CFG-002.
  - **Reference:** Paper accepts forwarding together with online mode. It then sends the key
    data, and the proxy ends the connection.
  - **Visible to the client:** yes, at login. With mcrs, the server does not start. With Paper,
    the player cannot join through the proxy.
  - **Test:** none. The difference is in the configuration.

## 9. Unresolved

- **FU-01: name characters.** `login.md`, LOGIN-SEQ-001, rejects a name in `hello` with a
  character of code 32 or less, or 127 or more. It is not decided whether the backend applies
  the same check to the forwarded name of the Velocity mode. Paper does not. A proxy in offline
  mode can forward such a name. Question to the owner.
- **FU-02: IPv6 zone.** The proxy can write an IPv6 address with a zone suffix (`%` and a zone
  name) for a link-local client. It is not decided whether such an address is malformed in the
  Velocity mode. FWD-BC-003 decides the BungeeCord mode.
- **FU-03: texts.** It is not decided whether the texts of FWD-CHK-001 and of FWD-BC-004 must be
  translation keys of mcrs. The proxy shows them to a player in any language.
- **FU-04: Floodgate field.** The form and the position of field 2 of FWD-BC-002 come from the
  report of an operator. An experiment with a real proxy and Floodgate must confirm them. Until
  then, FWD-BC-002 and the cases 3 and 20 of section 7.3 apply.
