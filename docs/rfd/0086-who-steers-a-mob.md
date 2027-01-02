# RFD 86: Who steers a mob

- Authors: dsudomoin, andreypfau
- State: published
- Labels: engine, entity, library

This RFD states where the navigation of a mob lives, who can steer a mob, how the result of an order
is read, and how a plugin adds or removes one goal of one mob. Read it before you write a behaviour
of a mob or change the mob crates. It answers issue #1203.

The maintainer decided these points:

- the navigation is a component of the mob;
- a plugin adds and removes single goals of one mob, in the first version;
- the debug views of the vanilla client show the paths and the goals of a mob from the start.

The rules are in `docs/spec/pathfinding.md` (PATH-ORD), `docs/spec/mob-goals.md` (GOAL-PLG) and
`docs/spec/debug-views.md`. This RFD holds the reasons.

## Terms

- **Mind**: the part that evaluates the vanilla goals of one mob and gives its orders.
- **Order**: an instruction to a mob to go to a block or to an entity.
- **Goal of a plugin**: a goal that a plugin adds beside the goals of the mind.
- **Control**: `move`, `look`, `target` or `jump`. A goal holds the controls that it uses.

## Problem

The state "where does this mob go, and how did the walk end" had no owner. The movement lived in the
private memory of the mind. Thus only a mind could send a mob, and it did not learn why a walk failed.

A component for the navigation is not sufficient. When the mind and a plugin write the same
component and the last writer wins, two faults follow:

1. The mind starts a random stroll and replaces the order of the plugin. The plugin then reads
   "arrived" for a walk that is not its own.
2. The plugin sends a mob that strolls. The stroll reads the walk of the plugin as its own. When the
   walk ends, the stroll stops and erases the result before the plugin reads it.

A plugin could prevent this only when it removed the full mind, also the panic and the look goals.

## Proposal

### The navigation is a component of the mob

The component has two parts. `Navigation` is for each system: the order and its result. `PathWalk` is
for the engine: the path, the search request and the timers. A plugin that sends a mob cannot break the
walk.

### The path flags are a component of the mob

`PathFlags` says which ways the path search of one mob accepts: open doors, closed wooden doors, the
surface of water and fences. A mob without the component passes open doors only. The flags change
the path, not the body. No goal opens a door. A plugin that sets the door flags does that work itself.

The float goal of a mind keeps a mob afloat. `KindMindPlugin` gives the surface flag with the mind of
a kind (`with_path_flags`). Thus a plugin that removes the goal or adds it also writes `PathFlags`.

The flags act at the next search, the same as the path costs (PATH-MAL-002). `WATER_SURFACE` also acts
on the walk along the path, in each tick (PATH-FOL-001). A change does not start a search, so no system
watches the component.

### The goal selector is the only arbiter

The selector already has priorities and controls. It moves from the mind to the component `MobGoals`
of the mob, and a goal of a plugin takes a place in the same list. A mob that follows its owner with
the priority 2 stops for a panic with the priority 1, and no stroll starts while it follows.

The start and continue conditions of a goal of a plugin are one value, its wish. An ordinary system
of the plugin writes the wish and gives the orders while the goal runs. No code of a plugin runs in the
kernel, so the kernel needs no trait object.

A component of the plugin carries the goal. To insert the component adds the goal, and to remove it
removes the goal. A goal thus cannot outlive the state that it needs.

### A goal can tick in each game tick

The full evaluation runs each other tick (GOAL-FRM-002). The float goal asks for a jump for one tick.
Thus it must act in each tick. A goal of a mind states this in its `KeyedGoal`, and the selector
ticks such a running goal also between the evaluations. The mind gets these ticks through
`MobAi::tick`, which does nothing unless a mind implements it. A goal of a plugin cannot state this.

The jump is a request of one tick in `Intents`. The control that writes `Steering` consumes it. No
system must clear it. A goal of a plugin that holds `jump` drops the jump of the mind.

### An order has an identity

`go` returns an identity, and the progress is read for it. An order that another order or a stop took
away reads "dropped". The goals of one mind share one identity, because each of them reads the one
path of the mob (GOAL-NAV-005).

### A change of the mind ends what the old mind did

The goals and the order of the old mind end at once. The goals of plugins stay. A mob without a mind
has an empty mind, so its plugin goals run.

### A mob without AI keeps its mind

The component `NoAi` of the mob is the only statement that its AI is off. It holds a boolean, because
a plugin can turn the AI off and on often. A summon with `NoAI` inserts `NoAi(true)`, and a plugin
inserts either value. A mob without the component thinks. Each mob gets its mind at the spawn, also
with `NoAi(true)`. The mind does not think while the value is true, and the navigation and the travel
wait. The goals, the path order and the attack target stay. So the mob goes on where it was.
A command beside the component would be a second way to write the same fact. The motion reads no
steering of such a mob, and the decay of the input clears its jump input. Thus a plugin has no second
step (PHY-DEV-017).

### What stays open to a plugin

A plugin can give an order without a goal. The last order of a tick wins, also over a panic. This is for a
single walk. A plugin that steers a mob for longer adds a goal with `move`.

### A plugin can refuse or change an order

The event `PathOrderRequest` asks about each new order that needs a search, whoever gave it. A refused
order ends as `Unreachable(Refused)`, and the mob stops its earlier walk, so no walk stays without an
owner. An observer can also change the order in the event: the changed order takes the place of the
given one under the same identity, so the orderer reads the result of the walk that the mob does. A
refusal wins over a change. A stop, a repeat of the held order and a new search of an accepted order do not ask. The server
keeps no memory of a refusal.

One serial system asks, after `MobSet::Override` and before `MobSet::Walk`, in the order of the mob
UUIDs. It runs only while an observer of the event exists. Orders belong in `MobSet::Order` or
`MobSet::Override`: an order that is written after the check is not checked.
An order that the observer itself gives is not checked.

### A plugin can ask for a path without a walk

A query is an entity with `PathQuery`, and the answer is the component `PathAnswer` on it. A query is
not an order. It takes no order from the orderer of the mob, asks no observer and records no trace.
Thus a plugin can test a way while another orderer drives the mob. A query is an entity and not a
component of the mob, so two plugins can ask about one mob, and each one owns its answer. An observer
of `On<Add<PathAnswer>>` reads the answer without polling. The answer uses the search of a walk, and
the walks take the node budget first.

### The attack target is a component, not a part of the mind

The attack target of a mob is the component `AttackTarget`. Only a mob with a target has the
component. A mind states how long its mob stays angry. The default states nothing. A mob
gets the anger state with a mind that states a duration.
A new mind removes the anger state of the old mind and asks for no target. The first mind keeps both. The target is outside the mind
because other code reads it and writes it: an attack goal, the navigation, a plugin, an alert of
another mob. A mind that does not use the selector has the same target.

The component has one writer, the command `AttackTargetRequest`. A goal, an alert, the anger state
and a plugin each queue it. The minds of one type queue their requests in the order of the mob UUIDs.
The mind types run in the order of their registration. Thus the order of the requests is
deterministic. Each request of a mind changes only its own mob, so the server does not sort the
requests of all types together. A request can state the target that it replaces. The command does
nothing when the component has a different value. An alert uses this.
One system asks for no target when the stored target of a mob fails the valid target test: the
entity does not exist, is dead, or the mob cannot attack it. It states the target that it replaces.
It runs directly after the anger update. Thus an invalid target normally stays for at most the tick in
which it became invalid. The clear of a lost target leaves the anger state unchanged.
Each change triggers the event `AttackTargetChange`. An observer can cancel it, or write a different
target to `to`. The command reads `to` after the observers. When `to` is the old target, nothing
changes. The valid target test reads the new target the same as a requested one. A goal that asked for
a different target stops, and it does not clear the new one. The anger state follows the stored target.
An alert of the old attacker reaches no mob. An observer that
cancels the change of an invalid target keeps that target in the component. Thus a goal tests the
target with the same rule in each evaluation. The path search does not test the target. It reads only
that a target is present, and then it selects the fall limit.

The cause of a request of a goal names the target goal that asks: the hurt-by goal or a nearest
target goal. The goal states it when it writes its request, also when it stops and clears its
target. Thus an observer of the change can tell a revenge from a hunt. A mind that writes the
request itself also states one of the two.

A target goal keeps the target that it asked for. It reads the component at its next evaluation. When
the two differ, the goal stops: a plugin refused the change, or another writer changed the target.
The goal does not keep a refused target. A nearest target goal can ask for it again when its interval
draw next passes.

The non-tame variant of the nearest target goal is the exception (CGOAL-NEAR-007). It reads the
component at its first evaluation after its start. A plugin refused the change when the mob does not
hold the target then, and the goal stops. After an accepted change, the goal does not read the
component again. It continues while it can attack and see its candidate.

A refusal of a change is for one time. To keep a mob off a prey for good, a plugin removes the goal
of the mind and adds its own goal, which gives `MobTargets` its condition. The names of the target
goals of the wolf are public for this.

The target goals are in `mcrs_minecraft_mob_ai`. A passive mob does not take them.

A plugin calms a mob with the command `calm`. The command removes the anger and the hurt-by
record. It asks for no attack target with the cause of a plugin. An observer can cancel this
change. The mob then keeps its target. When its mind states an anger duration (`MobAi::anger`) and
the target is valid, the anger update makes the mob angry at that target again. A player in creative
mode, for example, is not a valid target. A mind states no duration by default, and its mob has no
anger. The anger update and the universal anger use the same command code, with the
cause of the anger state.

A plugin makes a mob angry at an entity with one `AttackTargetRequest` for that entity, when the
mind of the mob states an anger duration. The anger update reads the target and starts the anger if
the target is valid.
No second command is necessary.

A death of a player ends the anger of the mobs near the death. This notice has its own area. The
area of an alert has a different meaning, although the two areas have the same height.

A plugin can also hold a target. It registers a goal of the target list with the control `target`,
and states the target with `MobGoals::want_target`. The wish and its target are one value. No target
ends the wish. The server ignores a target for a goal of the action list and for a goal without the
control `target`. While the goal runs, a goal of the mind with the same or a larger priority number
cannot take the target.

The server queues `AttackTargetRequest` with the cause of a plugin when the goal starts and when its
wanted target changes. When the goal stops for any reason, the server clears the target. It states
the target that the goal took. The command then keeps a target that another writer set. The server
also clears a target that another writer set when it is the same entity that the goal wants, as the
target goals of the vanilla mobs do. The server does this at the next full evaluation of the mob. A
change of the wanted target is a clear and then a new request, so a refused change leaves no target.
The server keeps one taken target for each mob, because one goal holds the control `target` at a
time.

The server reads `AttackTarget` at the next evaluation, as a target goal of a mind does. When the
component has a different value from the taken target, the server drops a wish that still states the
taken target. Thus a refused change does not make a request in each tick. A wish for another target
stays. A plugin that also wants to remove the anger and the hurt-by record uses `calm`, which
removes each attack target.

A plugin searches for a target with `MobTargets`. The search applies the rules of the nearest
target goal: the entity types, a condition of the caller, the range, the visibility and the line of
sight. The goal calls the same function. The condition of the caller gets the entity with the
candidate, so it can read a component of the plugin. A search passes over the entities near the
mob. Thus the caller chooses how often it searches.

A plugin raises an alert with the message `TargetAlert`. The message has an effect only while the
mob holds the attacker as its target. The alerts apply in the set `MobSet::Alert`, between
`MobSet::Think` and `MobSet::Order`. An alert that a system writes before this set takes effect in
the same tick. An alert that a system writes later takes effect in the next tick. The set does not
run while the ticks are frozen, and an alert of that time can be lost.

The universal anger of a mind is not an alert about one target. It has its own message inside the
engine. In one tick, the alerts apply first and the universal anger applies after them. Each of the
two applies in the order of the mob UUIDs.

### The idle goals are vanilla behaviour

The stroll, the look at a player and the look around are vanilla behaviour. Thus they stay in the
vanilla layer. `IdleGoals` is public there, so a mind of a plugin can use them without the vanilla
mobs. `IdleGoal::keyed` gives the name and the flags of one idle goal, and `IDLE_RESET_RANGE` gives the
idle reset range of a mind that has these goals. A plugin does not add the vanilla mobs for this.

## Costs

- A goal of a plugin starts at the next full evaluation, 1 or 2 ticks after its wish.
- A plugin that leaves its wish true and stops its system holds the control until the component goes.
- A mind that does not use the selector, such as a brain, has no priority to compare. A goal of a
  plugin that holds `move` wins over it.

## Alternatives

**Where the navigation lives**

- *Fields inside the mind.* The first form of the change. A system that sends a mob then writes into a
  mailbox of the mind and keeps its own copy of the progress.
- *A table by entity id in a resource.* It needs a hook for each mob that goes away, and it is a second
  home for the state of an entity.

**Who steers**

- *Identities alone, and the last order wins.* A plugin learns that it lost its order but cannot keep it.
  The stroll and the plugin replace each other's order for as long as the mob lives.
- *A claim on a control, beside the selector.* It gives the same priorities through a second arbiter. The
  two must agree in each tick, and a claim that nobody releases stops the mob.
- *Each goal is a component with its own systems.* The selection tests one goal after the other
  (GOAL-FRM-002). Separate systems must compute each start condition before the selection, or run in one
  chain. Four goals need about ten passes over the mobs in place of one.

**How a plugin goal ends**

- *A wish that ends when it is not repeated.* It needs no component. But a plugin that decides each 20
  ticks then stops its mob between two decisions.
- *Refuse a direct order while another goal holds `move`.* It protects a panic. But a plugin that sends
  a mob one time then needs a goal or a retry.

## What would reopen this

- Brains arrive and need a priority against the goals of plugins.
- Plugins need a start condition that needs a path search.
- A plugin wants to give a mob a vanilla goal that its type does not have.
