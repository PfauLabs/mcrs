# RFD 87: How the server reads the sockets of the players

- Authors: andreypfau
- State: discussion
- Labels: network, server, performance

This RFD states how the server reads the bytes that the players send. Read it before you change
`mcrs_socket_recv`, `mcrs_minecraft_network_readers` or the setting `MCRS_NETWORK_READ_MODE`.

## Terms

- **Read mode**: the method that the server uses to read the sockets of the players.
- **Backend**: a kernel interface that reads many sockets on one thread: io_uring or epoll.
- **Pass**: one read of all sockets that have data.
- **Minimum gap**: the shortest time between the starts of two passes. It is 1 ms.
- **Buffer group**: a set of buffers that the kernel fills for io_uring.
- **Flooder**: a connection that sends more data in one pass than a player can need.
- **Quiet connection**: a connection that sends a few small packets each second.

## Problem

A player that stands still sends small packets all the time. With one tokio task for each
connection, each packet wakes a task and makes at least one read call. With thousands of players,
this is a large part of the processor time of a lobby. A wake for each packet gives no benefit,
because the tick reads the packets one time in 50 ms.

## Result

The measurement used a lobby hub with 2000 standing players and `release` builds. It compares the
change with the commit of `main` below it. Each row has two runs, and a cell gives both values.
The machine was shared with other work, and these are few runs. The values show the direction,
not an exact gain. This RFD does not record the command that produced these values.

| Version | Processor time in 20 s | Processor time of the join | Resident memory, mean |
|---|---|---|---|
| `main`, one task for each connection | 10.9 s, 10.4 s | 10.0 s, 9.7 s | 159.1 MB |
| epoll, gap of 1 ms | 10.1 s, 9.8 s | 8.7 s, 9.5 s | 158.3 MB |
| io_uring, gap of 1 ms | 8.7 s, 9.1 s | 8.6 s, 8.3 s | 159.7 MB |

The memory of epoll and io_uring is the mean of four runs, with gaps of 1 ms and 5 ms. No run in
the table lost a player or had a tick of more than 50 ms.

A second series compared the mode `tokio` of the new version with the same commit of `main`. The
runs alternated, and the load of the machine was between 7 and 17 at the start and the end of each.

| Version | Processor time in 20 s | Processor time of the join | Resident memory |
|---|---|---|---|
| new version, mode `tokio` | 11.4 s, 10.7 s | 10.0 s, 9.9 s | 160.7 MB, 160.0 MB |
| `main`, one task for each connection | 11.0 s, 12.8 s | 10.0 s, 10.4 s | 156.9 MB, 158.3 MB |
| new version, mode `io_uring` | 8.2 s | 9.3 s | 159.8 MB |

The values of `tokio` and `main` overlap, so this series shows no extra processor time for the mode
`tokio`. Two runs cannot exclude a difference of a few percent. The run of `main` with 12.8 s had one
tick of more than 50 ms. The mode `tokio` used 1.7 MB to 3.8 MB more memory than `main` in this
series. This RFD does not know the cause. The two binaries also differ in size.

## Decision

### 1. Three read modes

| Mode | Reader |
|---|---|
| `io_uring` | one thread for all connections, through io_uring |
| `epoll` | one thread for all connections, through epoll |
| `tokio` | one task for each connection |

`auto` is the default. It tries the modes in a fixed order and takes the first mode that works.
The maintainer decided the order: io_uring, then epoll, then tokio. `Readers::start` of
`mcrs_minecraft_network_readers` is the only place in the code that holds this order.

A backend works when it reads a test socket at the start, stops, reads again and closes it. The
log names the chosen mode. It also names each mode that `auto` did not take, and the error.

If a server names io_uring or epoll and the backend does not work, the server does not start. It
does not take another mode silently.

The two backends exist only on Linux. On another system, `auto` takes tokio. io_uring needs Linux
6.1 or newer, because an older kernel does not have all the setup flags that the ring uses.

### 2. A minimum gap, not a fixed period

The thread blocks until a socket has data. If the last pass started 1 ms ago or earlier, the
thread reads at once. If not, it waits for the rest of that time and then reads all sockets that
have data.

A server with few players thus reads each packet without a delay. A server with many players gets
at most 1000 passes in one second, and the packets of one pass cost one wake. Both backends use
this rule. `Receiver::collect` of `mcrs_socket_recv` holds it.

The maintainer decided the value of 1 ms. This table gives the processor time in 20 s of standing
for each gap. Each value is one run on the shared machine.

| Gap | epoll | io_uring |
|---|---|---|
| 0 ms | 10.7 s | not measured in this series |
| 1 ms | 9.5 s, 10.1 s, 9.8 s, 8.8 s | 8.1 s, 8.7 s, 9.1 s |
| 2 ms | 9.0 s, 8.8 s | 9.4 s, 8.0 s |
| 5 ms | 8.5 s, 8.5 s, 9.0 s | 9.1 s, 8.9 s, 8.2 s |

io_uring shows no difference between 1 ms and 5 ms. epoll costs about 10 % more at 1 ms than at
5 ms. `auto` takes epoll only when io_uring does not work, and the shorter delay is worth this
cost. Between 0 ms and 1 ms, a shorter series showed for io_uring 10.2 s and 9.4 s, and 8085 and
942 wakes in one second.

### 3. One state machine for the frames

`Reading::advance` of `mcrs_minecraft_network` decrypts, decodes and queues the packets. It
does not wait and it does not read a socket. The tokio task and the reader thread both call it.
A read mode thus changes only when the bytes arrive, not what the server does with them.

When the inbound queue of a player is full, the thread stops the read of that socket. The same
occurs while the server holds the packets of a player during a change of state. The thread tries
again after 5 ms at the latest, so the packets of that player can be up to 5 ms late. The other
players do not wait.

A socket can fail while its player waits. The thread keeps the error, delivers the packets that it
has, and then ends the session with that error.

### 4. A socket moves after the handshake

The tokio runtime accepts the connection, reads the handshake and answers a status request. When
the client starts a login, the socket moves to the reader thread. The writer stays a tokio task. A
connection that is not a TCP socket, such as WebTransport, stays with tokio in each mode.

### 5. A flooder cannot take the buffers of a quiet connection

This rule covers buffers only. The thread also decodes the packets of all players, so the decode
work of a flooder delays the other players. The section "What gets worse" names this cost.

epoll reads at most 64 KiB from each socket in one pass.

io_uring cannot use such a limit. The kernel receives the data before the thread sees it. One
flooder could empty the only buffer group, and a quiet connection then waited for some passes.

io_uring thus has two buffer groups:

| Group | Buffers | Size |
|---|---|---|
| Common | 2048 | 1 MiB |
| Flood | 256 | 128 KiB |

A connection starts in the common group. When it fills more than 32 buffers in one pass, it moves
to the flood group for the rest of its life. All flooders together then use only the flood group,
and they share no buffer with the quiet connections. The limit counts buffers, not bytes, because
a small read also uses a full buffer.

A flooder can still empty the common group in the pass in which it starts. The quiet connections
then get their data one pass later. This can occur one time for each connection.

A separate test program produced the values below. It is not in the repository. It opens TCP
connections on one machine and calls `Receiver` of `mcrs_socket_recv` directly. Each quiet socket
sends its clock time, and each flooder writes without a pause for 4 s. The program does not decode
packets. The gap is 1 ms, and each value is the longest wait of one run. All packets arrived.

| Quiet sockets | Flooders | epoll | io_uring |
|---|---|---|---|
| 5 | 0 | 0.09 ms | 0.12 ms |
| 200 | 0 | 1.1 ms | 1.9 ms |
| 200 | 1 | 1.1 ms | 1.7 ms |
| 200 | 8 | 2.1 ms | 1.9 ms |

With only one buffer group and a fixed period of 5 ms, the longest wait of io_uring was about
17 ms.

### 6. The players leave when the backend fails

A kernel without memory can refuse a request to io_uring for a short time. The thread then waits
for 1 ms and tries again. When epoll cannot take back one socket after a pause, only that
connection ends.

If the kernel returns another error for the backend itself, the thread writes an error to the log. It
ends each of its connections with that error. A connection that moves to the thread after that
also ends. The server does not change the read mode while it runs.

## The seams between threads

| Seam | Why it is necessary |
|---|---|
| A channel that carries a socket and its frame reader to the thread | The handshake runs on tokio. The value moves, and the sender keeps nothing. |
| A channel that carries the result of the start | io_uring permits only one thread to submit. That thread must thus open the backend, and the start of the server needs the result. |
| A channel that carries the token of a dropped connection | The owner of the connection is on another thread. A socket without an owner must not stay open. |
| An event descriptor that wakes the thread | The thread blocks in the kernel. A new socket or a dropped connection must end that wait. |
| The inbound queue of each player and its credits | The queue existed before this RFD. The tick reads it. |
| The shared handle of the socket | The thread reads and a tokio task writes. The last handle that drops closes the socket. |

The event descriptor also has shared ownership, in the type `Wake`. The thread waits on it. The
readers and each connection that the thread holds can write to it. No holder is always the last
one, and a number of a closed descriptor can belong to another file. The last `Wake` that drops
thus closes the descriptor.

The drop of the write half closes the write side of the connection. The player then sees the end
of the connection while the thread still reads.

A token has an index and a turn. A late message about an old connection thus cannot reach a new
connection in the same slot.

The buffers of io_uring are the only memory that the kernel writes. The thread frees them only
after the kernel has canceled each read. If the kernel does not confirm this in one second, the
thread leaks them. All `unsafe` code for this memory is in `mcrs_socket_recv`.

## What gets worse

- The time of arrival of a packet is the time of its pass. It can be up to 1 ms late, but only when
  packets come faster than one in each gap.
- The packets of a player with a full queue, or of a player that the server holds, can be up to 5 ms
  late.
- One thread now decrypts and decodes the packets of all players. Before, tokio divided this work
  between its threads. A player whose packets cost much decode work delays the other players.
- The server sees no order between the packets of two players in the same pass. The order of one
  player does not change.
- One thread holds the reads of all players. A failure of that thread ends all of them.
- The mode `tokio` used about 3 MB more memory than `main` with 2000 players, in two runs of each.
- io_uring needs `unsafe` code and about 1.1 MiB of buffers.

## Options that were rejected

- **epoll first in `auto`.** It needs no `unsafe` code. The default seccomp profile of Docker does
  not block it. The maintainer preferred the lower processor time of io_uring. A system that
  blocks io_uring gets epoll without a setting.
- **A fixed period of 5 ms.** Each packet waited for the end of the period, also on a server with
  few players. The time from the connection to the spawn was about 7 ms longer.
- **No gap.** Each packet then wakes the thread. It cost more processor time with both backends.
- **The io_uring support of tokio.** In tokio 1.55 it is an unstable feature. It covers only
  operations on files: open, read, write, rename and stat. It does not read sockets.
- **One tokio task for each connection as the only mode.** It costs more processor time with many
  players. It stays as a mode, because it works on each system.
- **A limit of bytes that acts after the kernel receives.** This was the first form for io_uring.
  The buffers are then already in use.
- **The byte limit of the kernel for one io_uring read.** It exists only from Linux 6.17. An older
  kernel refuses the request.

## What reopens this decision

- The reader thread needs most of a core. With 2000 players it used about 0.25 of a core.
- A measurement shows that 1 ms of delay changes the game for a player.
- epoll becomes the usual mode, for example because containers block io_uring. A gap of 2 ms then
  needs a new measurement.
- tokio gets stable io_uring support for sockets.
- More than about 100 connections start a flood in the same pass and empty the common group again
  and again.

## Objections

A review of the change read the code and this text. Its findings and the answers:

1. **A temporary kernel error stopped the reader for all players.** Correct. Section 6 has the new
   rule.
2. **A dropped write half left the connection open.** Correct. The drop now closes the write side,
   and a reset connection is not an error there. The tokio mode does the same.
3. **io_uring lost the error of a socket that failed during a pause.** Correct. Section 3 has the
   new rule.
4. **The rings of io_uring had an alignment of 4096 bytes.** Correct. Some arm64 kernels have larger
   pages. The kernel now maps the rings, so their alignment is its own page size.
5. **An idle connection kept its last receive buffer.** Correct for io_uring and epoll. All modes
   now free an empty buffer before the wait for more bytes.
6. **Section 5 promised too much, and the source of its values was not clear.** Correct. The section
   now covers buffers only and names the test program.

Two objections from the author:

1. **A new connection starts in the common group.** This stands. A client that opens many
   connections and floods each of them can delay the quiet connections by one pass each time. The
   limit on new connections from one address applies before that.
2. **A connection never leaves the flood group.** This stands. The group is large enough for a
   normal client, and a return would let a flooder empty the common group again.
