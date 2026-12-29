# schedule-graph

This tool draws the systems of one dimension world of the server.
It shows the order of the systems of a tick and the freedom that the executor has.

```
cargo run -p mcrs_minecraft_schedule_graph -- [--schedule FixedUpdate] [--phase Simulate] [--crate <text>] [--out <dir>]
```

| Option | Effect |
| --- | --- |
| `--schedule` | Writes one schedule. Without it, the tool writes each schedule of the dimension. |
| `--phase` | Writes one column of the overview, by its name: a `TickSet` variant such as `Simulate`, or a place such as `"between ClientInput and Simulate"`. |
| `--crate` | Shows only the systems of the crates that contain the text. |
| `--out` | The output directory. The default is `target/schedule-graph/`. |

The tool writes DOT and SVG files and one `index.html`. It prints the path of the page.
SVG files and the page need Graphviz `dot` on `PATH`. Without it, the tool writes only the DOT files.

The app is `MinecraftServerPlugins::embedded()` with the `minecraft:debug_all_block_states` world preset. The pictures show the overworld dimension.
A plugin that another application adds does not show.

## How to read the page

The `overview` has one column for each phase. A numbered row holds the systems at one depth of the order.
Systems in one row have no order between them inside the phase.

A system in no `TickSet` gets its column from the order edges.
The column `between ClientInput and Simulate` holds the systems that run after all of `ClientInput` and before all of `Simulate`.
A system that runs between two systems of one phase is in the column of that phase.
A system that has an order on one side only is in a column `before` or `after` a phase.
The column `NoPhase` holds the systems without an order to a whole phase.

A phase graph runs from top to bottom. An arrow means "runs before", after transitive reduction.
An order through a system of another phase or crate also counts.

| Mark | Meaning |
| --- | --- |
| Fill colour | The crate of the system. The side panel has the list. |
| Red octagon or red cell | A sync point, `apply_deferred`. |
| Double border | An exclusive system. |
| Thick green border | One largest group that can run at the same time. |

Click a system. The page then shows these relations:

| Colour of the border | Meaning |
| --- | --- |
| Blue | Runs before the system. |
| Purple | Runs after the system. |
| Orange | No order, and one queues commands: what the other sees can depend on timing. |
| Green | In the same phase, no order: they can run at the same time. |

Drag to move. Use the wheel to zoom. The search field finds a system by its name.

The test `no_simulation_schedule_has_an_unordered_conflicting_pair` of `mcrs_minecraft_server`
orders each pair of systems with a data conflict. Thus the page does not show data conflicts.
The test does not see the commands that a system queues. A sync point applies the commands of the systems
that are complete. An orange pair has no order, and a sync point can run between the two systems.
The pair is a possible hazard, not a proven one: the other system can read nothing that the commands change.

A sync point that the build inserts is in no set. The tool places it by the same rule as a system in no `TickSet`.

## How the tool reads the schedules

The tool adds a plugin to the overworld with `add_dimension_plugin_to`.
The `cleanup` of the plugin runs after each plugin of the dimension is finished, and before the first tick.
There it builds each schedule and sends the result to the tool.
A system that something adds during a tick does not show.
