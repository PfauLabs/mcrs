# Proxy frames

A server behind a proxy that has its own layout of a compressed frame. The proxy reads the
packet id in front of the zlib stream and does not inflate the packet.

```sh
cargo run -p mcrs_minecraft_proxy_frames -- 192.0.2.1
```

The argument is the IP address of the proxy, or `any` when the addresses of the proxies change.
Use `any` only when no one but the proxies can reach the port. The proxy starts each connection with a PROXY
protocol header, so the server knows the address of the player. The login limits then apply to
each player.

A compressed frame to the address of the proxy has this body:

| Field | Type |
|---|---|
| version of the layout | one byte, `1` |
| packet id | VarInt |
| data length | VarInt |
| packet | the zlib stream of the game |

The layout is an invention of this example. The proxy removes the first two fields before it
sends the frame to a client. A connection from another address gets the frames of the game, so
a vanilla client can also join directly. The server runs in offline mode. Do not let this example
face the internet.
