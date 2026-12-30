---
name: bevy-ecs
description: >-
  ECS state design for mcrs on Bevy 0.20, on demand, when designing or
  reviewing ECS state: components, resources, messages, observers, markers,
  caches, Changed<T>, sub-app data, system order. The four kinds of state, the
  classification test, the recurring defects, and the Bevy 0.20 facts file.
  Triggers: component design, derived state, source of truth, cache, marker vs
  enum, Changed<T>, work queue, events vs messages, sub-app, system order,
  schedule graph, Bevy 0.20 API.
metadata:
  bevy: "0.20.1"
---

# ECS state design

The failure this skill targets is hand-synchronized state: one fact changes,
several consequences are stored apart, and every action must remember to update
all of them.

## Four kinds of state

1. **Authoritative truth.** Cannot be rebuilt from other retained state:
   current HP, velocity, inventory, cooldown end time, sampled input. Actions
   mutate only this.
2. **Derived state.** Deterministic and cheap to compute from truth: HP
   fraction, "is dead", "cooldown expired". Compute on read or in one central
   system.
3. **Materialized derived state.** Stored on purpose because recomputation,
   indexing, query selectivity, reuse or replication pays for it: a `Dead`
   marker for `With<Dead>` queries, a navigation cache, a visibility set. It is
   a projection with one derivation path, one owner and a stated update rule,
   never truth.
4. **Temporal facts.** What happened, not what is true now: "A hit B for 25".
   A consumer that needs the history needs a `Message` or an observer event.

## Classification test

Run it on every field, component, resource, cache or event, in order.

- **A.** If I delete the value, can I rebuild it from state whose lifetime I
  guarantee? No: truth or temporal fact. Yes: continue.
- **B.** Is recomputing at each read cheaper and simpler than storing and
  invalidating? Yes: derive it. No: continue.
- **C.** Does storage buy query selectivity, indexing, reuse, replication or a
  better complexity class? Yes: materialize it deliberately. Name the cost
  model: why recomputation is expensive, which consumers reuse it, who owns it.
- **D.** Can every consumer rebuild what it needs from current state? Yes:
  derive or use change detection, not an event. No: the event is a temporal
  fact.

## Recurring defects

- **D1. `Changed<T>` as a work queue.** `Changed<T>` still visits every
  candidate. The producer writes touched ids to a `Message` or a dirty set; the
  consumer uses `iter_many` and is gated by `on_message`.
- **D2. False change from a `&mut` deref.** Write through `set_if_neq` or
  compare first; narrow a `Mut` with `map_unchanged`.
- **D3. Exclusive system as a drain or an I/O step.** Run disk work on
  `IoTaskPool` and collect with `check_ready`.
- **D4. `Old*` twins and hand-kept reverse indices.** The consumer keeps the
  previous value in its own `Local`; a reverse index is a Bevy relationship or
  one resource with one owner.
- **D5. Clone per recipient.** Encode a broadcast once and share it;
  per-recipient work is only what differs.
- **D6. Extract by re-insert.** Keep a version beside the value and copy on a
  version change. A sub-app never advances its own copy of global state.
  A table derived from immutable data has one owner world. Other worlds
  receive it when they are built and never rebuild it.
- **D7. The time of the last event as the start of a state.** A clock that
  restarts on each change event of a resource moves when an unrelated field
  changes. Store the start of the state as `Option<moment>`: set it when the
  state begins, keep it while the state holds, clear it when the state ends.
- **D8. A writer that hides its change from one reader.** Do not use
  `bypass_change_detection` and a later `set_changed` to spare one reader a
  run. Write through `set_if_neq`, or narrow the condition of that reader.
- **D9. A condition that repeats the condition of a set.** A `run_if` that
  calls the same predicate as an existing set is a missing `in_set`. Put the
  set inside that set with `configure_sets`. Do this only when the input of
  the predicate cannot change between the first and the last system of the
  set in one schedule run, by a system of the set or by a system outside it
  that runs between them. Bevy evaluates the condition of a set once per
  run, before the first system of the set. Otherwise keep a separate
  `run_if` on each system.
- **D10. A decision for one tick that is computed twice.** Store the decision
  once. One system writes it at the start of the tick, and every reader reads
  the stored value. A type does not also offer a method that computes the
  decision again from its inputs. A reader in another crate joins the gate
  through a `SystemSet` that the lowest crate with the decision type defines.
  It does not write its own run condition.
- **D11. A fact from a packet that two crates decide.** One observer decides
  a fact that a packet sets on the client, such as the current dimension, and
  writes one component. Other crates react to that component through
  `On<Insert<_>>`, `Discard` or `Changed`. They do not read the packet again
  to decide the same fact.

## Dimension sub-apps

Dimension sub-apps do not use `set_extract`. Main-to-sub data is a field of
`DimInput` and sub-to-main data is a field of `DimOutput`.

## Ambiguity test

Before you add a system to a dimension schedule or change an order, draw the
graph with [`tools/schedule-graph`](../../../tools/schedule-graph/README.md) and
look at the neighbours. Draw it again after the change. Compare the sync points
and the largest parallel group of each phase, which the tool prints. The tool
does not see an access inside a queued command.

Build the real app and run this on the main app and on every `SubApp` before
the first `update()`; a schedule that is already built is not rebuilt. Filter
the conflicts inside Bevy's own crates.

```rust
use bevy_ecs::{
    schedule::{LogLevel, ScheduleBuildSettings, Schedules},
    world::World,
};

fn ambiguous_schedules(world: &mut World) -> Vec<String> {
    let labels: Vec<_> = world.resource::<Schedules>().iter().map(|(_, s)| s.label()).collect();
    labels
        .into_iter()
        .filter_map(|label| {
            world
                .try_schedule_scope(label, |world, schedule| {
                    let lenient = schedule.get_build_settings().clone();
                    schedule.set_build_settings(ScheduleBuildSettings {
                        ambiguity_detection: LogLevel::Error,
                        ..lenient.clone()
                    });
                    let report = schedule
                        .initialize(world)
                        .err()
                        .map(|e| format!("{label:?}: {}", e.to_string(schedule.graph(), world)));
                    schedule.set_build_settings(lenient);
                    report
                })
                .ok()
                .flatten()
        })
        .collect()
}
```

## Bevy 0.20 facts

`references/bevy-0-20-facts.md` lists renamed and removed items and behaviour
that changed since 0.16. Read it before you answer from memory. Its names and
signatures are checked against 0.20.1; its rows on runtime behaviour are not.
