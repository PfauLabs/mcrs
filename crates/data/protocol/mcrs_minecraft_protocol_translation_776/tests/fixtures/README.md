# Capture fixture

`776.cap` is a trimmed copy of a recorded session of release 26.2 (protocol 776). A vanilla client
connected to a vanilla server of the same release, in offline mode, with the compression
threshold 256. The raw frame tee of `tools/mcrs_minecraft_client_recorder` recorded it.

The command is `MINECRAFT_EULA=true tools/mcrs_minecraft_client_recorder/capture.sh 26.2 FILE`.
The input agent looks around at the client ticks 10, 30, 50 and 70, opens the inventory at tick 80,
clicks slot 36 at tick 100, closes the inventory at tick 120 and disconnects at tick 140. The game
mode is creative, the seed is 42 and the view distance is 6.

## Format

As `tools/mcrs_minecraft_client_recorder/recordings/sessions/README.md` states.

## Trim

The trim keeps each serverbound record in its order and changes no byte of a record. It drops each
clientbound record. The file has 287 records.

## Chunk fixture

`chunks.cap` holds 4 `level_chunk_with_light` records of the 26.3 and 26.2 sessions (protocols 777
and 776), in the same format. The sessions use the settings above. Two chunks of 26.3 come with the
chunk of 26.2 at the same coordinates, `(1, 7)` and `(-8, 2)`. The second pair has 3 block
entities. The trim keeps these records in the order of the pairs and changes no byte of a record.
The file has 124420 bytes.
