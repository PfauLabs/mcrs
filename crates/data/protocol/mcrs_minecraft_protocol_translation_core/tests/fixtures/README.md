# Capture fixtures

`772.cap` and `778.cap` are trimmed copies of two recorded sessions. In each session, a vanilla
client connects to a vanilla server of the same release, in offline mode, with the compression
threshold 256. The raw frame tee of `tools/mcrs_minecraft_client_recorder` recorded them.

| File | Release | Protocol | Server jar SHA-1 | Client jar SHA-1 |
| - | - | - | - | - |
| `772.cap` | 1.21.8 | 772 | 6bce4ef400e4efaa63a13d5e6f6b500be969ef81 | a19d9badbea944a4369fd0059e53bf7286597576 |
| `778.cap` | 26.4 | 778 | 61082a6d523bb729ae1e775a0c3c74bdee576c27 | 4c2bf9e253762186ec9d85a4583ace96caa2a82e |

The command is `MINECRAFT_EULA=true tools/mcrs_minecraft_client_recorder/capture.sh RELEASE FILE`.
The input agent looks around at the client ticks 10, 30, 50 and 70. It opens the inventory at
tick 80, clicks slot 36 at tick 100, closes the inventory at tick 120 and disconnects at tick
140. The game mode is creative, the seed is 42 and the view distance is 6.

The only reader is the test `tests/it/layouts.rs` of this crate. It decodes each record with the
packet layouts. The specifications that cite these sessions name this folder.

## Format

The file starts with the magic `MCRSCAP\x01`. Each record then has these fields, big-endian:
a u64 time, a u8 direction (0 serverbound, 1 clientbound), a u8 state (0 handshake, 1 status,
2 login, 3 configuration, 4 play), a u32 protocol, a u32 length, and the uncompressed packet:
the VarInt id and the body.

## Trim

The trim keeps the order of the records and changes no byte of a record. It keeps the first 32
records of each packet of each state and direction. For `level_chunk_with_light`,
`light_update` and `chunks_biomes`, it keeps the first 3. In `778.cap`, it also keeps the
first 2 `level_chunk_with_light` records with a block entity whose data is the End tag.

| File | Records of the session | Records kept | Bytes |
| - | - | - | - |
| `772.cap` | 13417 | 580 | 181338 |
| `778.cap` | 18324 | 628 | 302202 |
