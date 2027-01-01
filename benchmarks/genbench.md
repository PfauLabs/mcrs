# World generation benchmark

```bash
cargo run -p genbench --release -- --radius 64 --reps 3 --json genbench.json
```

The tool lives in `tools/genbench`. It builds the release `mcrs`, or takes `--bin`. For each
repetition it starts a server on a fresh world with a fixed seed and waits until the server is quiet. It then sends
`tick freeze` and `forceload add` for every 16 by 16 chunk slice of the square from `-R` to `R`
chunks. Generation ends at the first one-second window with less than 0.1 CPU-seconds after
activity, sampled every 25 ms from the CPU time of the process. The server then stops with
SIGTERM, and the tool reads the region files of the square.

A result is valid only when every chunk of the square has the status `minecraft:full` and the
server stopped cleanly. The tool reports columns per second, CPU-milliseconds per column,
average busy cores, peak RSS, the tick time p50 and p99 that `tick query` reports, and the page faults on Linux.
It also reads the `column_supply` lines of the server log and writes their sums and maximums to
the JSON:

- for the generator: `generator_lines`, `interval_us`, `busy_us`, `receive_us`, `finish_us`,
  `dispatch_us`, `pack_tasks`, `pack_work_us`, `in_flight_max`, `queued_max`, `ready_max`,
  `parked_max`, `staged_bytes_max`, `staged_max`, `staged_bytes_per_entry`, `fill_columns`,
  `refills` and `evicted`;
- for the cells: `cell_lines`, `cell_landed`, `cell_landed_max`, `cell_held_gets_max` and
  `cell_deferred_max`.

The server writes these lines at the level `DEBUG`; the tool turns them on with `RUST_LOG`.

`--cpus 0-3` pins the server with `taskset` on Linux.
