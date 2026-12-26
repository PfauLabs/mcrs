# RFD 80: Read-only worlds and the place for other world formats

- Authors: andreypfau
- State: published
- Labels: persistence, engine, plugin, architecture
- Extended by: RFD 84 (the source and the write right can belong to one dimension)

This RFD states how a server opens a saved world and never writes to it. It also states where a
crate outside the repository will add its own world format. Read it before you add a way to open a
world, a second store of columns, or a trait for the storage of a world.

## Terms

- **Source**: the place that a world is read from.
- **Write right**: the right to change the files of a world. Code has it when the resource
  `WorldSave` exists.
- **Backing**: what a column store has below its memory: nothing, a disk that it only reads, or a
  disk that it reads and writes.
- **World format**: a layout of the columns of a world, such as Anvil.

## Problem

A lobby or an arena must be the same after each start. `WorldSave` holds a path, and it means three
things: read from here, write to here, and this process holds the lock. Thus a server that knows
where the world is also writes to it. The server of a user copies the world to a temporary
directory at each start, and it removes `GameProfile` from a player before the despawn.

The writes do not come only from the autosave and the stop. The lock writes `session.lock`. The
open renames `level.dat_old` and writes `level.dat`. The start reserves birth ticks. A read of a
damaged column copies its region into the save directory.

A second need comes later. Forks and other servers use their own world formats, and a plugin must
be able to add one.

## What is known

The first two facts were read in this repository at commit `0a425830e9`. The other facts were read
in documents and issue trackers, and they were not reproduced.

- `StoreStage` answers from its unwritten columns before it reads the disk. The writers of the
  world state and of the player files do nothing without `WorldSave`.
- `DiskStore` is a public trait with no type of a format. The private enum `ColumnDisk` of
  `mcrs_minecraft_engine_cells` closes the set of its implementations.
- AdvancedSlimePaper had a read-only flag, and such worlds were saved
  ([issue 40](https://github.com/InfernalSuite/AdvancedSlimePaper/issues/40),
  [issue 44](https://github.com/InfernalSuite/AdvancedSlimePaper/issues/44)). A read-only load
  also took the lock ([issue 11](https://github.com/InfernalSuite/AdvancedSlimePaper/issues/11)).
- The formats have different units. Anvil writes one column. Linear writes a file of 32 by 32
  columns. Slime and Polar write a whole world. LevelDB of Bedrock Edition writes many keys for
  one column.
- The most frequent use in the trackers is a set of arenas that one process makes from one map and
  resets. A lobby that is the same after each start comes next.
- On macOS, two shared `flock` locks of one file hold at the same time. An exclusive `flock` lock
  and a POSIX record lock of another process then fail. A script with `fcntl` showed this.

## Determination

The maintainer accepted these points on 2026-12-25.

1. **Read-only means that no writer exists.** `WorldSource` is the source, and `WorldSave` is the
   write right. A read-only world has `WorldSource` and no `WorldSave`. No code tests a mode.
2. **The column store owns the changes.** `Backing` is `None`, `ReadOnly(D)` or `ReadWrite(D)`.
   The store calls a write method of the disk only in `ReadWrite`. In the other two cases it keeps
   each changed column in memory. A world without a folder is the case `None`, so it needs no
   disk in memory.
3. **`WorldFolder` names the folder of the game only.** It is `Save(path)` or `ReadOnly(path)`. It
   gets no variant for another format.
4. **A read-only server holds a shared lock** (SAVE-LOCK-003). Many readers can share one map, and
   no writer can open it.
5. **A dimension that closes loses its changes** when its world is read-only. A new open reads
   the source again. This resets an arena without a restart.
6. **Player files belong to the write right, not to the map.** A read-only world reads no player
   file.
7. **`DiskStore` is the place for another world format.** A plugin will claim the store of one
   dimension with its own disk, in the form of `claim_generation`. The claim is not built until
   a user of it exists, as RFD 51 defines a user.
   **Superseded in part** by [RFD 84](0084-dimensions-and-generators-of-a-plugin.md): `claim_generation` goes away, so the form of the store claim is
   open.
8. **No trait covers the whole storage of a world.** The columns, the world state, the player files
   and the lock have different keys, owners and lifetimes.

## What a format plugin must settle

These questions are open. The first format that writes must answer them.

- The periodic save sends no flush request. A format that writes a whole world in one file must
  still limit what a crash loses.
- Each dimension has its own store thread. A file with several dimensions needs one owner.
- A new store waits for the flush of a closed store. A disk must open its files at the first read,
  not in its constructor.
- A disk must return the version that it wrote last, and it must refuse an older one. No text
  states this contract today.
- `StoredColumn` holds runtime ids and four heightmaps. A format must map names to ids and compute
  the heightmaps that it does not store. A format that drops a field must say so.
- `SharedStore` names the type of its disk. A `Link` on a thread carries only messages, so the
  type can end there with no trait object.

## Options

- **A mode beside the path.** Each writer must read the mode. One that does not read it writes to
  the map. Rejected.
- **A copy of the world at each start.** The start is slow, each server uses the space of the
  world, and the player files are still written. Rejected.
- **No write and no memory of the change.** A broken block comes back when its column loads again.
  Rejected.
- **A disk in memory over a region disk, inside `ColumnDisk`.** Each new format repeats it.
  Rejected.
- **A generic wrapper `Overlay<D>`.** The end of a decode names the type of its disk, so the
  wrapper cannot start a decode of the inner disk. Rejected.
- **A temporary file for the changes.** It bounds the memory, and it is a second mechanism with no
  user. Rejected until a user exists.
- **An enum of formats in the engine.** A crate outside the repository cannot add a variant.
  Rejected.
- **No lock.** A writer can replace a region while the server reads it, and nobody sees it.
  Rejected.

## What would reopen this

- A server runs out of memory because players explore a read-only world. Then the changes need a
  bound or a place on a disk.
- A crate outside the repository, or an accepted issue, needs a world format. Then the claim of
  determination 7 is built.
- One process must open several maps, or several dimensions from one map. Then the source belongs
  to a dimension and not to the server. This condition is met:
  [RFD 84](0084-dimensions-and-generators-of-a-plugin.md), section "Storage", gives each created
  dimension its own source and write right.

## Notes

2026-12-26, RFD 84 meets the last condition of "What would reopen this" and extends this RFD. The
storage of a created dimension selects its `Backing`. The determinations of this RFD stay for the
world of the server.
