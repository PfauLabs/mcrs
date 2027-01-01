# Chunk prune

Remove the chunks that players used least from a world. The measure is
`InhabitedTime`: the number of ticks that a chunk was near a player. The server
generates a removed chunk again when a player comes to it.

```sh
cargo run --release -p mcrs_minecraft_chunk_prune -- path/to/world
cargo run --release -p mcrs_minecraft_chunk_prune -- path/to/world --apply
```

The first command only prints a report. The second command removes the chunks.

The arguments:

- The world: the directory that holds `dimensions/`. Each directory
  `dimensions/<namespace>/<path>` with a `region` directory is a dimension.
- `--max-ticks`: remove a chunk only when its `InhabitedTime` is at most this
  number of ticks. The default is 0.
- `--radius`: keep each chunk that is at most this number of chunks away from a
  kept chunk, on the two axes. The range is 0 to 255, and the default is 1.
- `--apply`: remove the chunks. Without it, the example writes nothing.

These chunks always stay:

- A forced chunk of `data/minecraft/chunk_tickets.dat`.
- A chunk with no `InhabitedTime` at its root, with a negative value or with a
  value that is not a long.
- A chunk whose `InhabitedTime` cannot be read. The example does not see damage
  after this field.
- Each chunk of a region whose region, entities or poi file has a damaged
  header or is shorter than its header. The report gives the damage.
- Each chunk that is within the radius of a region whose region file has such
  damage. The example counts the whole area of that region as kept chunks.

A removed chunk also leaves the files of `entities/` and `poi/`, and its `.mcc`
files are deleted. The example also deletes each `.mcc` file whose chunk is in no
region file. The other records keep their compressed bytes. A region file with no
chunk left is deleted.

The report has one line for each dimension: the regions, the chunks, the chunks
to remove and the bytes to free.

The exit status tells the result:

- 0: each dimension is complete. A region with damage does not change the
  status.
- 1: a wrong argument, a world with no dimension, a world that another process
  uses, a read or write error, or a `chunk_tickets.dat` that the example cannot
  read or that has another `DataVersion`. The reason is on the standard error.
  After such a `chunk_tickets.dat` the example does not change that dimension,
  and it continues with the next one. Each other error stops the run.

The example works on one dimension at a time, in this order. It changes the
files of `entities/` and `poi/` and forces them to the disk. Then it changes the
region files and forces them to the disk. It deletes the `.mcc` files last.

A stop at any point leaves each file old or new, never in part. Run the same
command again to finish the work. A stop can leave files that end in `.tmp`;
delete them.

The limits:

- Make a backup of the world first. A removed chunk does not come back.
- Stop the server first. The example takes `session.lock`, and it does not start
  while a server holds it.
- Run it as the user that owns the world, because the example makes new files.
- The disk needs free space for the new region files that wait for their rename.
- A chunk that a player visited but that did not change can still hold
  `InhabitedTime` 0 on the disk. The example removes it, and the server
  generates it again.
- The example does not look at blocks. It removes a build when the
  `InhabitedTime` of its chunks is low.
- The example does not protect structures beyond the radius. When it removes
  only a part of a structure, the server generates that part again.
- A Paper server with mob spawning off does not raise `InhabitedTime`. In such a
  world the value does not show where the players were.
