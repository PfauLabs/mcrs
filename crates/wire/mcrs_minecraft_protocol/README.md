# mcrs_minecraft_protocol

A protocol library for _Minecraft: Java Edition_.

`mcrs_minecraft_protocol` defines the framing of Minecraft's network packets, the process for encoding and decoding them, and the packets that carry no game data: handshake, status, login, configuration, and the play packets that keep the connection alive or change its state. The play packets with game data are in `mcrs_minecraft_protocol_game`. To encode and decode packets, use the [`PacketEncoder`] and [`PacketDecoder`] types.

The `Encode` and `Decode` traits, the variable-length integers and the codecs for primitives come from `mcrs_minecraft_wire`, and this crate re-exports them. Each vocabulary crate implements the traits for its own types, so a crate that needs only the codec does not depend on this crate.

```rust
use mcrs_minecraft_protocol::login::LoginCompression;
use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::{
    CompressionThreshold, Decode, Packet, PacketDecoder, PacketEncoder, VarInt,
};

let uncompressed = CompressionThreshold::default();

let mut encoder = PacketEncoder::new();

let packet = LoginCompression {
    threshold: VarInt(256),
};

encoder.append_packet(&packet, uncompressed).unwrap();

let mut decoder = PacketDecoder::new();

decoder.queue_bytes(BytesMut::from(encoder.framed()));

// Get the next packet "frame" from the decoder. A frame holds the packet's id and the
// bytes after it, so it can be thought of as a type-erased packet.
let frame = decoder.try_next_packet(uncompressed).unwrap().unwrap();
assert_eq!(frame.id, LoginCompression::ID);

let decoded = LoginCompression::decode(&mut &frame.body[..]).unwrap();
assert_eq!(decoded.threshold, packet.threshold);
```

## Differences from the game

A frame is compressed when its packet is at or above the compression threshold, a length prefix has at most three bytes, a zero length is refused, and an uncompressed frame may be longer than the threshold. These rules are shared with the game. Where MCRS differs, it differs on purpose:

- A compressed frame is checked on both sides. One whose declared size is below the threshold or above 8,388,608 bytes is refused whether MCRS is the server or the client. The game checks this on the server only, so MCRS as a client is stricter than a vanilla client.
- A compressed frame whose data inflates to more than its declared size, or which carries bytes after the end of its stream, is refused. The game inflates the declared count and ignores the rest.
- A server can write its own bytes between the data length and the zlib stream of a compressed frame, for a proxy that reads them. `PacketEncoder::with_compressed_header` takes the function that writes them. Without a function the frame is that of the game.
- An empty packet is refused on write. With compression on, the game would write a frame that holds only a data length of zero; MCRS writes no such frame, because every packet starts with its id.
