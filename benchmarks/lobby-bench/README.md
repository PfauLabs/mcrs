# Lobby benchmark

`lobby-bench` loads a lobby server with bots, as a lobby is loaded after a restart. It starts
the real server in its own process. The bots join it over TCP from the load generator process.

The code is in `tools/lobby-bench`, `tools/lobby-crowd`, `tools/lobby-server` and
`tools/lobby-scenario`.

## What it measures

- The time of each tick of the server, and the time between ticks.
- The time of each stage of a join, for each bot.
- The queues of the server: packets that wait, bytes that are not sent, columns that wait.
- The CPU, the memory, the threads and the open files of the server.
- The bytes that the bots receive.
- The time that the server takes to answer a request of a player.

## What it does not measure

- A real network. The default is the loopback interface. `--mbit`, `--round-trip` and similar
  options delay what the bots read. They do not drop packets.
- A real client. A bot does not render and does not parse most packets. It reads the id and the
  sizes of each packet. It decompresses only the start of a compressed packet. The server sends
  many equal packets to all bots, so the bots decompress the start of each of them once. A bot
  does not check the checksum of a compressed packet.
- Authentication and encryption. The bots log in without them.
- A proxy in front of the server.
- Gameplay. The default world is flat. The bots walk, look, jump and swing.

The load generator and the server share one machine unless you use two machines. The generator
then takes CPU time from the server.

## Build and run

```sh
cargo build --profile profiling -p mcrs_minecraft_lobby_bench
./target/profiling/lobby-bench run --preset lobby
```

Only one run at a time can use a machine. A second run stops with an error.

The commands are:

| Command | What it does |
| --- | --- |
| `run [options]` | Runs a scenario and writes the result. |
| `setup [options]` | Prints the server part of the scenario that `run` uses with the same options, as JSON. |
| `server [options]` | Runs the server process only. |
| `compare <before> <after> [--fail-on <metric>]...` | Compares two sets of results. |
| `presets` | Lists the presets. |
| `--help` | Prints the usage. |

## Presets

`--preset <name>` selects a whole scenario. It replaces every option before it, so put it first.
Without it, the run uses `restart`.

| Preset | Content |
| --- | --- |
| `lobby` | 60 players are online. 2500 more join in 5 s in batches of 150. Client versions are mixed. Each observer sees 40 players. View distance 4. No link limit. |
| `lobby-even` | `lobby` with joins spread evenly. |
| `restart` | 64 players. 2090 joins in 6 s with a peak. 900 Mbit/s. The crowd falls to 77 players. |
| `burst-2300` | 2300 joins in 5 s. |
| `burst-5000` | 5000 joins in 5 s. |
| `spike-5000` | 5000 joins in 1 s. |
| `churn` | 1000 joins in 10 s. Then 10 minutes in which 20 % of the players rejoin each minute. |
| `smoke` | 100 joins in 2 s and short phases. It checks the tool. |

## Options of `run`

The defaults are those of the `restart` preset. Another preset can change them. The options
apply in the order that you give them.

### Scenario

| Option | Default | Meaning |
| --- | --- | --- |
| `--preset <name>` | `restart` | The preset. |
| `--scenario <file>` | none | A scenario in JSON. It replaces the scenario. The `scenario` object of a `report.json` has this form. A field that the file omits has its default. |
| `--timeline <file>` | none | Replaces the burst with rows `at_ms,joins,leaves`. |
| `--seed <n>` | 1 | The seed of the schedule and the bots. |
| `--players <n>` | 2090 | The number of joins of the burst. A recorded burst does not accept it. |
| `--steady <seconds>` | 60 | The length of the steady phase. |
| `--clients <value>` | native | `mixed` (1.21.11 55 %, 1.21.4 33 %, 26.1 12 %), `native`, or one protocol number. |
| `--view <n>` | 8 | The view distance that each bot asks for. |
| `--moving <share>` | 0.7 | The share of bots that walk, from 0 to 1. |
| `--still` | off | The bots do not walk, look, jump or swing. A bot that is far from its home still walks back. |

### Server

| Option | Default | Meaning |
| --- | --- | --- |
| `--visible <n>` | all | The number of players that are shown. See "Visibility". |
| `--visible-turn <seconds>` | never | How often the shown players change. |
| `--shown-limit <n>` | no limits | The most players that one viewer sees, the nearest first. It turns on `DimensionWorldsPlugin::crowd_limits` with this `shown` and the default `full_rate`. Then far players also update less often. The report has it as `server.shown_limit`, only when you give the option. |
| `--listed <n>` | all | The number of players in the tab list. |
| `--full-views <per second>` | off | The rate of the queue of full views. See below. |
| `--compression <bytes>` | 256 | The compression threshold. |
| `--no-join-messages` | messages on | The server sends no join message. |
| `--log <filter>` | `error` | The log filter of the server. |

### Link

| Option | Default | Meaning |
| --- | --- | --- |
| `--mbit <n>` | 900 | The speed that all bots share. `lobby` has no limit. |
| `--client-mbit <n>` | none | The speed of each bot. |
| `--round-trip <ms>` | 0 | A delay on what each bot reads, and on the start of its connection. |
| `--jitter <ms>` | 0 | A random extra delay. |

### Run

| Option | Default | Meaning |
| --- | --- | --- |
| `--repeat <n>` | 1 | The number of runs. The tool also prints the medians of the valid runs. |
| `--out <folder>` | `target/lobby-bench/<time>-<name>` | Where the result goes. |
| `--profiler <name>` | none | `samply` or `perf`. It records the server process. |
| `--server <file>` | this program | The program that runs the server. |
| `--bind <address>` | `127.0.0.1:0` | Where the started server listens. |
| `--proxy <ip>` | none | An address that the server trusts as a proxy. Repeat it for more. |
| `--remote <game> <control>` | none | Load a server that already runs. |

Options of `server`: `--setup <file>` (the server part of a scenario in JSON, default: the
server part of `restart`), `--bind <address>` and `--control <address>` (default
`127.0.0.1:0`), and `--proxy <ip>`. The server prints the control address on its first line.

## The queue of full views

A production network sends what a player needs to join first. It sends the rest of the world
through a queue. `--full-views <per second>` models this. The scenario field is
`server.full_views_per_second`.

With the option, a new player starts with a view distance of 2. A plugin of the lobby server
keeps the players in the order of arrival. It gives each one the view distance that the client
asked for, at the stated rate. It applies the rate tick by tick at 20 ticks per second. This
applies to every join: baseline, burst and rejoin. A player whose view distance is 2 or less
does not wait.

A client that sends its settings again while it waits gets its full view immediately. The bots
do not do this.

`join.loaded_ms` still means the full view. It then includes the wait in the queue. If the
queue is slower than `seconds.drain_limit` (60 s) allows, joins do not finish and the run is
`INVALID`.

## Two machines

Write the server part of the scenario, with the options of the run:

```sh
./target/profiling/lobby-bench setup --preset lobby > server.json
```

Start the server on one machine:

```sh
./target/profiling/lobby-bench server --bind 0.0.0.0:25565 --control 0.0.0.0:25566 \
    --proxy <address of the load generator> --setup server.json
```

Run the load on the other machine:

```sh
./target/profiling/lobby-bench run --preset lobby \
    --remote <server ip>:25565 <server ip>:25566
```

- The server settings come from `--setup` on the server machine. The server options of `run`
  do not reach a remote server. The run stops with an error when the settings of the server
  differ from the scenario. A server of an older build does not report its settings. The run
  then prints a warning and does not check them.
- `--proxy` is necessary. Without it, the server limits the rate of connections from one
  address that is not the loopback address.
- The control port has no authentication. Do not open it to a network that you do not trust.
- The environment and the "other processes" check in the report describe the load generator
  machine.

## Phases

| Phase | What happens |
| --- | --- |
| `warmup` | The tool waits until the server is quiet. Then the baseline players join at 30 per second. |
| `baseline` | No change. |
| `burst` | The bots join on the schedule of the scenario. |
| `drain` | The tool waits until no packet waits, no byte is unsent and every join ended. The limit is 60 s. |
| `steady` | The crowd stays. Players rejoin at the churn rate of the scenario. |
| `disconnect` | The players leave at random times until the final number of players stays. The observers leave last. |
| `recovery` | No change. |

## Metrics

A metric has the name `<phase>.<name>`. A series gives `.mean`, `.p50`, `.p90`, `.p95`, `.p99`,
`.p99.9` and `.max`. A percentile is absent when the series has too few values for it: `.p95`
needs 20 values and `.p99` needs 100. A `.over_N` metric counts the ticks above N ms.

### Ticks (ms)

| Name | Definition |
| --- | --- |
| `update` | The time of the update of the main app. |
| `between_ticks` | The work after the update and before the first pass: the tool takes what the dimensions produced, and removes and adds dimensions. |
| `mspt` | `update` + `between_ticks`. It does not include the flush. |
| `flush` | The time of the passes between ticks. These passes send the packets and run the pre-game work. |
| `work` | `mspt` + `flush`. This is the whole work of a tick. |
| `dimensions` | The sum of the tick times of the dimensions. |
| `interval` | The time from the start of one tick to the start of the next one. |
| `late` | How long after its planned time a tick started. |
| `catch_up_ticks` | The ticks that started more than 50 ms late. |
| `skipped_ticks` | The ticks that the server did not run. |
| `hidden_stalls` | The ticks with an `interval` above 100 ms and an `mspt` below 100 ms. A long flush or a long wait shows here. |
| `tps` | Ticks per second of the phase. `tps_1s.min` is the count of the worst whole second. |
| `probe` | The time that the recorder of the tool takes in a tick. It is not part of `work`. |

### Queues and resources

- `queued_packets.max`, `unsent_kb.max`, `unsent_kb.max_one`, `awaited_columns.max`,
  `connections_behind.max` and `in_game.max`: the highest value at the end of an update.
- `muxer_lag_ticks`: the ticks that the server sent to the Muxer and that the Muxer did not
  answer, sampled at the end of each tick. It is a series. 0 means that the Muxer keeps up. A
  value that grows means that one pass of the Muxer costs more than a tick. A run whose lag
  still grows at the end of `steady` prints a `WARNING`. The warning does not make it invalid.
- `framing_cpu_ms`: the CPU time of packet framing in the phase.
- `server_packets.<kind>`: the packets of each kind that the server sent.
- `server_cores`, `server_cpu_ms`, `server_rss_mb`, `server_private_mb`, `server_threads` and
  `server_open_files`: values of the server process, sampled every 100 ms. Threads and files
  are sampled every second.

### Bots

- `egress_mbit`, `egress_mb` and `egress_mbit_1s.max`: the bytes that the bots read from their
  sockets.
- `packets.<name>` and `packet_kb.<name>`: the count and the payload size of each packet.
- `online.end`, `shown_players.mean` and `shown_players.max`: the values at the end of the
  phase. A shown player is a player entity that a bot holds.
- `answer_ms`: the time from the planned tick of an observer to the answer of the server to its
  request for command suggestions. A request without an answer is not in the series.
- `generator_cores` and `late_bot_ticks_percent`: the cost of the generator, and the share of
  bot ticks that started more than 50 ms late.

### Joins

`join.*` describes the joins of the burst. `rejoin.*` describes the rejoins. `planned`,
`loaded` and `failed_attempts` are counts. Every stage is in milliseconds from the time that
the schedule planned, not from the time that the bot started.

| Stage | The bot reaches it when |
| --- | --- |
| `start_lag_ms` | it starts the join. |
| `connected_ms` | its TCP connection is open. |
| `login_ms` | the login ends. |
| `configured_ms` | the configuration ends. |
| `play_ms` | it receives the play login. |
| `position_ms` | it receives its first position. |
| `spawn_ms` | it has a position and the spawn columns: 25 columns, or fewer for a view distance below 2. |
| `loaded_ms` | it holds as many columns as its view distance covers, and the view radius of the server is that distance or more. |

A stage includes only the bots that reached it.

## Coordinated omission

A slow server must not slow down the load. The schedule of joins is fixed before the burst. Each
bot starts at its own planned time and does not wait for another bot. Each stage is measured
from the planned time, so a delay of the generator or a retry counts. `start_lag_ms` shows a
late generator. A bot keeps its 50 ms tick schedule and makes up for late ticks. `answer_ms`
is measured from the planned tick.

## The INVALID mark

A run that prints `INVALID` does not count in medians and in `compare`. The causes are:

- `join.start_lag_ms.p99` is above 25 ms.
- In `burst`, `drain` or `steady`, `late_bot_ticks_percent` is above 1.
- In `burst`, `drain` or `steady`, `probe.p99` is above 2 ms.
- A join of the burst did not finish.
- A bot lost its session.
- Other processes used more than 4 cores of the generator machine.
- The server is a debug build.

## Failed connection attempts

A bot tries to join 3 times, with 1 s between the attempts. A failed attempt does not lose the
bot. The result counts the attempts by error, with the step that failed, in `failed_attempts`.

A burst can fill the listen queue of the server. The server asks for a queue of 1024, and the
operating system can cap it. On macOS the cap is `kern.ipc.somaxconn`. When the queue is full,
macOS resets a new loopback connection. The bot then reports `connect: Connection reset by
peer` or `login: Broken pipe`. The server logs nothing, because it never saw the connection. The
server takes a connection from the queue only when it has a free handshake slot, so a burst
waits in the queue of the operating system. `environment.accept_backlog` in `report.json`
records the cap of the generator machine. Compare runs only between machines with the same cap.

## Files of a result

`--out` holds one folder `run-<n>` for each run:

| File | Content |
| --- | --- |
| `report.json` | The scenario, the environment, the load of the machine, the phases, the INVALID reasons, the warnings, the lost bots, the failed attempts and all metrics. |
| `server.json`, `server.log` | The settings and the log of a started server. |
| `ticks.jsonl` | One row for each tick. |
| `resources.jsonl`, `threads.jsonl` | Samples of the server process. |
| `clients.jsonl` | Samples of the generator. |
| `joins.jsonl` | One row for each join. |
| `losses.jsonl` | One row for each lost bot. |
| `probes.jsonl` | One row for each request of an observer. |
| `packets.jsonl` | The packet counts of each phase. |
| `spans.jsonl`, `long-spans.jsonl` | Span times, only in a build with `spans`. |
| `server-profile.json.gz`, `server-perf.data` | The profile, only with `--profiler`. |

The tool does not write a file that would be empty. Times are microseconds on the clock of the
load generator. `clock_error_us` states the error of the server times.

## Compare two runs

Run each side at least 3 times:

```sh
./target/profiling/lobby-bench run --preset lobby --repeat 5 --out target/lobby-bench/before
./target/profiling/lobby-bench run --preset lobby --repeat 5 --out target/lobby-bench/after
./target/profiling/lobby-bench compare target/lobby-bench/before target/lobby-bench/after \
    --fail-on burst.work.p99 --fail-on join.loaded_ms.p95
```

A side is a `report.json`, a run folder, or a folder of run folders. For each metric the command
prints the median and the range of each side, and a verdict:

- `same`: the medians differ by 3 % or less.
- `lower` or `HIGHER`: the ranges of the two sides do not overlap.
- `within the noise`: any other difference.
- `too few runs`: a side has fewer than 3 valid runs.

To use it as a regression gate, name each metric with `--fail-on`. The command fails when such a
metric is `HIGHER`. Name only metrics for which higher is worse. A side with too few valid runs
never fails the gate, so check the number of valid runs that the command prints. The command
prints a note when the scenarios differ. It does not check the machine or the build features.

## Profiling and instrumented builds

`--profiler samply` and `--profiler perf` run the started server under the profiler. Use the
`profiling` profile, which keeps the debug information.

Features of the bench add more data:

| Feature | What it adds |
| --- | --- |
| `spans` | The span times of the server. |
| `tracy` | `spans`, and a connection to the Tracy profiler. |
| `count-allocations` | A counting allocator: `loop_allocations`, `allocations_per_s` and `allocated_mb_per_s`. |

```sh
cargo build --profile profiling -p mcrs_minecraft_lobby_bench --features spans
```

Keep these numbers apart from plain numbers. Spans and counting add work to each tick. The
counting allocator replaces the allocator of the plain build, which is jemalloc on x86-64
Linux. A profiler also costs time. `environment.features` in `report.json` states the features
of the build.

## Visibility

`--visible K` shows one global set of K players. The first players that join are in the set. A
player that leaves makes room for another. `--visible-turn` changes the whole set at an
interval. The set is the same for every viewer. It is not the K players nearest to each viewer.
The other players are hidden bodies. They still cost the server their own join and movement.

By default, the engine gives each viewer all players in its tracking range. `--shown-limit` limits a
viewer to its nearest players. It applies to the players that `--visible` leaves in view.
