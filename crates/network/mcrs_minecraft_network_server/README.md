# mcrs_minecraft_network_server

## Environment flags

The `mcrs` server binary reads each flag below in any case. An on flag is `on`, `1`, `true` or `yes`. An off flag is `off`, `0`, `false` or `no`. An empty or unrecognised value keeps the default.

## LAN announcement

A server that listens beyond loopback announces itself on the local network, so a vanilla client lists it under its LAN worlds. The announcement is the game's datagram, `[MOTD]<motd>[/MOTD][AD]<port>[/AD]`, sent to the multicast group `224.0.2.60` on port `4445` every 1.5 seconds, the first one at once. The MOTD is the one the status response carries and the port is the one the server listens on. The sending socket is bound to the IPv4 address the server listens on, or to any IPv4 address when it listens on every interface. The game announces over IPv4 only and its client joins the address the datagram came from, so a server listening on one IPv6 address does not announce, and logs that once at startup.

`ListenSettings::announce_on_lan` turns the announcement off; no socket is opened then. The `mcrs` server binary sets it from `MCRS_LAN_ANNOUNCE`, an off flag. A server that listens on loopback never announces, whatever the setting says. The announcement ends when the server is dropped.

It differs from the game on purpose:

- The game announces only a singleplayer world that was opened to LAN. A dedicated MCRS server announces itself by default.
- The game stops announcing for good after one failed send. This server keeps trying on every interval, and logs once when sending starts to fail and once when it recovers.
- A MOTD that the client's parser cannot read, one that contains `[/MOTD]`, is not sent. The reason is logged once. The datagram length is not checked: the MOTD is a constant far below the 1024 bytes the client reads.

## Upstreams

`ListenSettings::upstreams` lists the proxies in front of the server by their exact IP address. `Upstream::any` matches every address, for a server whose port only proxies can reach. `Upstream::with_proxy_header` makes the listener read a PROXY protocol header, as [docs/spec/proxy-protocol.md](../../../docs/spec/proxy-protocol.md) states. PXP-CFG-001 there states which entry applies.

A connection from an upstream that gives no address of the player is `Peer::BehindProxy`. The limits for one address, the loopback rights and the session request then use no address. A PROXY header or player forwarding makes the peer `Peer::Known`.

`Upstream::with_frame_hook` takes a function that lays out each compressed frame for a proxy with its own format. [examples/proxy_frames](../../../examples/proxy_frames) is a complete server with such a function.

The listener writes the length of the frame. A shared frame stays one allocation for all recipients when the connection has no cipher. With a cipher, each connection copies the frame, with or without a hook. A frame for one connection is copied once more when that connection has a hook. A connection from another address and a WebTransport session get the frames of the game. The rule is FRAME-012 in [docs/spec/compression.md](../../../docs/spec/compression.md).

## Player forwarding

`ListenSettings::forwarding` names the proxy that forwards the players, as [docs/spec/proxy-forwarding.md](../../../docs/spec/proxy-forwarding.md) states. The accept limit still charges each connection of an address, and every connection comes from the proxy. So list the proxy in `ListenSettings::upstreams`, unless it connects from a loopback address.

- `Forwarding::Velocity` leaves the listener as it is. The login sends `forwarding_query` and gives the answer to `ForwardingSecret::check`.
- `Forwarding::BungeeCord` makes the listener check the host field of the handshake. `AcceptedConnection::identity` then holds the id and the properties of the player. The listener opens no WebTransport endpoint in this mode, so `Listening::webtransport` is `None`.

## Transfers

A client that a transfer packet sends to the server opens its connection with the transfer intent. `ListenSettings::accepts_transfers` lets such a connection log in as a direct one, with the same version check. When it is off, which is the default, the client gets `multiplayer.disconnect.transfers_disabled`. The `mcrs` server binary turns it on from `MCRS_ACCEPT_TRANSFERS`, an on flag.

## Status

The status response follows [docs/spec/status.md](../../../docs/spec/status.md). `ListenSettings::hide_online_players` leaves the sample of online players out of it, while the online and maximum counts stay. It is off by default, and the `mcrs` server binary turns it on from `MCRS_HIDE_ONLINE_PLAYERS`, an on flag. With `enable_status` off, the server closes a status connection after the handshake without sending a packet; a login is not affected. It is on by default, and the binary turns it off from `MCRS_ENABLE_STATUS`, an off flag.

The response document is built on the Bevy side and handed to the connections through a watch channel, so every status exchange in a period of 5 seconds gets the same document. The next tick after `StatusPublisher::publish` of `mcrs_minecraft_engine_connection` builds a new one and starts a new period. A system that publishes the online players orders itself before `NetworkSet::RefreshStatus` to have its change in the same tick.
