# RFD 70: Server metrics

- Authors: andreypfau
- State: published
- Labels: observability, architecture, crate

This RFD states how a server on mcrs reports its health to Prometheus. Read it before you add a
metric, a counter that production code writes, or a second way to export a value.

## Terms

- **Owner**: the crate that has the state that a metric describes.
- **Stat**: a plain `Copy` value that an owner returns or keeps, for example `EdgeStats`.
- **Collector**: a system that reads stats and writes them to the page.
- **Page**: the text in the Prometheus format, version 0.0.4.

## Problem

mcrs runs servers with many short sessions. Such a server had three defects:

- The memory grew with each connection.
- The server translated the same columns again for each player.
- A slow socket held players back.

A profiler or a script outside the server found each of them. The server had counters, but only an
example and the tests read them. An operator could not see a problem before a player reported it.

## Determination

1. **An owner knows nothing of Prometheus.** It returns a stat or keeps a counter. The names, the
   labels and the text are in the collectors.
2. **Metrics are plugins, and each one is removable.** `MetricsExporterPlugin` has the
   endpoint. The tick, the connections, the packets and the dimensions each have a collector
   plugin. An application adds the ones that it wants.
3. **A server without the plugins does no work for them.** The histogram of the server loop, the
   samples of the dimensions and the measurement of the columns exist only when a collector asks for
   them. A dimension measures its load only after a collector reads the last one. The counters of
   the packets and of the connections are always on, because the cost is one addition, or one read
   of the clock for each batch.
4. **An application adds its metrics in the same way.** It adds a system to the set
   `CollectMetrics` of `Last`, and the system writes to the resource `Page`. The engine does not know these
   metrics.
5. **The endpoint has its own thread.** A server loop that hangs still answers, and
   `mcrs_snapshot_age_seconds` then grows, also when the first tick hangs. The page is a copy that the server loop makes once a
   second, so a request never reads the world and never waits for a tick.
6. **A cost that differs by version has the label `version`.** The value is the newest release of
   the protocol of the client. A label never holds a name, a UUID or an address of a player: such a
   label is private data, and it makes one series for each player.
7. **A cause is a value of an enum.** `Tally` counts by an enum, so a new cause appears in the
   metrics without a change of a collector. The macro `labels!` makes the list of the values and
   their names from one table, and a value that the table lacks is a compile error.
   Each end of a connection has a cause. The hook of `ServerSideConnection` counts it, so no caller
   counts.
8. **The endpoint is off by default and has no authentication.** `MCRS_METRICS_ADDRESS` turns it on.
   The operator decides who reaches the address. An endpoint that does not start is an error in the
   log, and the server runs without metrics.

## Why there are two crates

- `mcrs_metrics` is in the base layer. The network crates count the outcomes of a handshake, and the
  engine keeps the histogram of the tick. Neither can depend on a crate with the endpoint. A proxy
  without Bevy uses the same page.
- `mcrs_minecraft_engine_metrics` depends on the bridge, the edge and the cells. None of them depends
  on it.

## Which metric shows which problem

| Problem | Metric |
|---|---|
| The heap grows, or only the file pages do | `mcrs_process_memory_bytes` by `kind` |
| A connection leaves an entity behind | `mcrs_host_entities` grows, and `mcrs_connections` does not |
| A session does not end or does not finish its join | `mcrs_sessions` by `place`, `mcrs_join_seconds` |
| The caches of columns and frames hold too much | `mcrs_column_cache_bytes`, `mcrs_frame_cache_bytes` |
| One version of the client costs too much | `mcrs_packet_write_seconds_total`, `mcrs_framing_seconds_total` |
| The compression waits for a thread of the background pool | `mcrs_column_pack_wait_seconds`, `mcrs_background_frame_wait_seconds`, `mcrs_pool_wait_seconds_total` |
| The compression itself is slow | `mcrs_column_pack_seconds`, `mcrs_background_frame_seconds` |
| Connections stop for a shared frame | `mcrs_frame_waits_total` |
| Large batches of one connection go to the background pool | `mcrs_pooled_bytes_total` against `mcrs_writer_bytes_total` |
| The server encodes the same packet again | `mcrs_shared_frames_sent_total` against `mcrs_shared_packets_total` |
| Slow sockets hold memory | `mcrs_unsent_bytes`, `mcrs_unsent_bytes_max`, `mcrs_connections_behind` |
| A dimension holds too many entities | `mcrs_dimension_minecraft_entities` by `type`, `mcrs_dimension_ecs_entities` |
| The tick is late | `mcrs_loop_seconds`, `mcrs_dimension_tick_seconds`, `mcrs_skipped_ticks_total` |
| Columns do not arrive | `mcrs_awaited_columns`, `mcrs_dimension_wanted_columns`, `mcrs_dimension_failed_columns` |
| The process has no file descriptor for a new player | `process_open_fds` against `process_max_fds` |
| A client sends many small packets | `mcrs_received_frames_total` against `mcrs_received_bytes_total` |
| The operator does not know which versions the players use | `mcrs_join_seconds_count` by `version` |
| Players cannot enter | `mcrs_accepted_connections_total`, `mcrs_disconnects_total` by `cause` |
| A client sends packets that the server cannot read | `mcrs_refused_packets_total` by `state` and `packet` |
| Players lose the connection | `mcrs_disconnects_total` by `cause`, `mcrs_latency_seconds` |

## Options that we did not take

- **A library for metrics with a global registry.** A crate then writes to a global value that it
  does not own, and each user of the crate gets the library.
- **The diagnostics of Bevy.** They keep a history of samples and have no labels and no histograms.
- **Push to a collector, such as OpenTelemetry.** It needs a client, a queue and a retry in the
  server. A collector of OpenTelemetry can read this endpoint.
- **A read of the world for each request.** The request then waits for the tick, and it gets no
  answer when the loop hangs.

## Not built yet

- The memory of the process comes from `/proc`, so the process metrics exist only on Linux.
- The bytes that the allocator holds are not in the metrics. The application selects the allocator,
  so the application adds this metric.
- The store of the region files has no metric. It is on its own thread behind a generic store, and a
  stat needs a new message to that thread.
