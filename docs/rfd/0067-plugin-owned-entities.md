# RFD 67: Entities that a plugin owns

- Authors: andreypfau
- State: published
- Labels: engine, entity, library

This RFD proposes how a plugin places an entity in a dimension world, changes how it looks and
removes it. Read it before you write a hologram, a marker or a static NPC, or before you add
the vanilla behaviour of displays (#255) or item frames (#254). It answers the five questions of
issue #1416.

The maintainer decided two points: each value of an entity is one component, and `EntityTypeData`
goes away. The other choices are proposals of the author, and the maintainer accepted the direction.

**Superseded in part**: the body grid and `body_grid_rebuild.rs` no longer exist. See
[RFD 58](0058-entity-physics-pass.md), "The push neighbours".

## Terms

- **Still body**: an entity with a `Body` and an `Orientation`, and with none of the components
  that the motion pass needs. It has a position and it does not move on its own.
- **Entry**: one value of the entity data of an entity, with its index.
- **Viewer**: a player whose client receives the packets of an entity.

## Problem

A plugin can show an entity today, but only as a side effect of the physics. It calls
`spawn_server_entity`, adds an `Appearance`, and the replication sends the spawn. Three things are
missing:

1. A change of an entry after the spawn reaches no viewer.
2. The body takes part in the motion pass. The plugin has to turn off each part of the
   simulation that it does not want.
3. A display, an interaction entity, an item frame and an armor stand have no row in
   `EntityTypeData`.

## What is known

All of this was read in the code at `d185a4968a`. Nothing in this section is a measurement.

| Fact | Where |
|---|---|
| The codec already accepts a change of entries for an entity with the look `Custom`, and drops it for the other looks. `MobReport::Entries` merges into the tracker, and the tracker sends one `set_entity_data` with only the entries that differ from the last sent ones. No system writes that report. | `mob_tracker.rs`, `mob_bundle.rs`, `entity_codec.rs` of `mcrs_minecraft_replication_codec` |
| A change of entries does not wait for the update interval of the kind. | `MobTracker::tick` |
| A viewer that arrives later gets the merged entries, not the ones of the spawn. | `MobTrackers::gain` |
| The replication gives a network id to each entity with `Body` and `Appearance`, and reads `Appearance` once, for the spawn. | `assign_ids.rs`, `publish_motion.rs` |
| A despawn already reaches the viewers, through an observer of the removal of `Body`. | `departures.rs` |
| The motion pass queries `NoGravity`, `Rest` and `StepOutcome` beside `Body`. The body grid queries `Gait` and `Attributes`. An entity without them is in no archetype that these systems visit. | `motion_step.rs`, `body_grid_rebuild.rs` |
| The AI and the knockback query `Mob`. | `think_mobs.rs`, `knock_back.rs` |
| `mcrs` has no mob cap and saves no entity other than a player. | search of `crates/engine` and `crates/vanilla` |
| The commands find an entity through `Body`, `MotionId`, `EntityUuid` and `EntityType`, when the type has a row in `EntityTypeData`. | `set.rs` of `mcrs_minecraft_vanilla_command_set` |
| `Orientation` exists only on kinds that move as living entities, and `kill` uses its presence to decide if the target is living. | `body.rs`, `body_view.rs` |
| A teleport computes a rotation and does not store it. | `teleported` in `body_requests.rs` |
| The type artefact `entity_types` holds the size, the tracking range, the update interval and the fire immunity of each kind. A test compares each row of `EntityTypeData` with it. | `type_data_parity.rs` |

## What other platforms do

The maintainer asked for a comparison with SpongeAPI, the Paper API, Fabric API and Minestom. It
used their public APIs and documentation, and the data providers of the Sponge implementation.

| Platform | Spawn | Change of the look | After the removal |
|---|---|---|---|
| SpongeAPI | create, set up, then spawn; other plugins get an event with the cause | typed keys on one holder, with a result object | the object must not be stored; the UUID is the reference |
| Paper API | a callback sets up the entity before it enters the world | a typed interface for each kind | the object says that it is not valid; a task gets a callback |
| Fabric API | no spawn API found | not for entity data; typed attachments sync the data of a mod | attachments must not refer to their target |
| Minestom | construct, set up, then place | a typed class for each kind over a holder of typed entry definitions; several edits form one packet | the object says that it is removed |

This RFD takes five ideas:

- **A typed value for each datum, bound in one table** (SpongeAPI and its providers, Minestom). A
  bare index is easy to get wrong: 17 is one entry on an ageable mob and another one on a player.
- **Set up before the first packet** (Paper API, SpongeAPI, Minestom). The bundle gives this.
- **Several edits, one packet** (Minestom). One system for each tick gives this.
- **Ownership that notices the removal** (Paper API). A marker component and an observer give
  this.
- **Saving is a choice** (SpongeAPI and Fabric API, for custom data).

It leaves out four:

- **Result objects, snapshots and undo** of SpongeAPI. Queries and components cover the access.
- **A cancellable event for each change of data** of SpongeAPI. It costs a dispatch on each write.
- **An object for each entity with setters that notify** of Minestom. The project rules forbid
  this shape.
- **Switches for gravity and AI** of Paper API and Minestom. The absence of a component does it.

## Proposal

This RFD uses the names `Body`, `Orientation`, `still_body`, `apply_body_requests` and
`BodyRequest`. The text about these names is superseded in each section, because the types and
functions no longer exist. The term "still body" now means a still entity.

- `still_entity` of `mcrs_minecraft_engine_entity_motion` makes it: `Transform`, `BodyRotation`,
  `Contacts`, `EntityUuid` and `Still`.
- A mob comes from a bundle with `Mob`. See "A spawn is a bundle".
- The replication gives a `MotionId` to each entity with `Appearance` and motion. It publishes the
  removal when `Contacts` is removed, for example by a despawn.
- A plugin writes the motion components with a plain write. The teleport command writes them too.
  See RFD 58, "Writes of the motion components".

```rust
let hologram = commands
    .spawn((
        Hologram,
        TextDisplay,
        still_body(uuid, position, orientation),
        DisplayText("Lobby".into_text()),
        Billboard::Center,
        TextShadow(true),
        TrackingRange(4),
    ))
    .id();

commands.entity(hologram).insert(DisplayText(text));
commands.entity(hologram).remove::<TextShadow>();
```

`Hologram` is a marker of the plugin. All other names are components of the library.

Each value of an entity is one component. The maintainer asked for this and named the data
providers of Sponge as the model. A provider there ties one key to a getter and a setter for a
class of entities. Here the component is the key and the value, and a table ties it to the wire.

### 1. The components: a kind, a place and values

**The kind is a component, and it brings the data of the kind.** `EntityTypeData` goes away. Each
of its fields becomes a component, and the kind requires them with its own values:

```rust
#[derive(Component, Default)]
#[require(TrackingRange(10), UpdateInterval::ticks(1), TracksVelocity(true))]
pub struct Display;

#[derive(Component, Default)]
#[require(
    Display,
    EntityType = EntityType::TextDisplay,
    EntitySize = EntitySize::of(EntityType::TextDisplay),
)]
pub struct TextDisplay;
```

| Field today | Component |
|---|---|
| `entity_type` | `EntityType`, which is a component already |
| `width`, `height`, `eye_height` | `EntitySize` |
| `tracking_range`, `update_interval`, `tracks_velocity` | `TrackingRange`, `UpdateInterval`, `TracksVelocity` |
| `client_motion`, `fire_immune` | `ClientMotion`, `FireImmune` |
| `baby_scale`, `walk_target_factor` | none: `BabyBaseScale::of(EntityType)` and `WalkTargetFactor::of(EntityType)`, because no system reads them from an entity |
| `life` | `HeadLimits` for a mob and `BlocksPlacement`; the rest are functions of the type: `is_living`, `is_mob` and `is_tame` |
| `variant_indices` | none: `VariantIndices::of(EntityType)` stays until the looks of mobs move |

Superseded: the text of this section that makes `EntitySize` a component that a plugin overrides.
This is the `EntitySize` line of the block above, its row of the table, and the sentence below about
its override. `EntitySize` is not a component. It states the size of a type, and
`EntitySize::of(EntityType)` gives it. A server reader of the size of an entity computes the size
from the type and the attributes.

A value in the spawn bundle wins over the value of the kind, as `TrackingRange(4)` does above. The
codec reads the values at the spawn only, so a later change of `TrackingRange` has no effect.
(Superseded: an override of `EntitySize` changes the selectors of commands, and neither the physics
nor the client.) `EntityType` follows from the kind, and a plugin must not override it.

**The class of a type is a fact of its data.** The type table states for each type if it is a mob, a
living type or neither. The default attributes of the game give the class. The class does not
depend on the kinds: a horse is a mob for the client, also before a kind for the horse exists.

**One list declares the kinds.** The macro `for_each_entity_kind` holds the names of the types that
have a kind, in groups. The kind components, `has_kind` and the function that inserts the kind all
come from that list, so a new kind is one line. The type table states for each type if a peaceful
world allows it. `/summon` makes a mob only of a type that has a kind and is a mob.

**The constants of a type stay functions.** Some callers have a type and no entity: the bake of the
damage types, the motion row before a spawn, and the client when it loads its models. They call
`const` functions such as `EntitySize::of(EntityType)`. The `require` lines call the same
functions, so each constant has one home. The component is the value of one entity.

The kinds live in `mcrs_minecraft_entity_kind`, behind a `bevy` feature that adds only derives. The
server and the client insert the same kind. The replication codec lives in the host, so `MobSpawn`
carries the values that the codec uses.

A new crate, `mcrs_minecraft_engine_entity_data`, holds the values of section 2, their conversion
to the wire and the table. The values are in this crate because they are next to the table that
converts them. The new crate also has the function that inserts the kind for an
`EntityType`, for `summon` and for the spawn packet of the client.

**The place.** `mcrs_minecraft_engine_entity_motion` gets one function, `still_body`. It returns a
bundle of `Body`, `Orientation`, `EntityUuid` and the marker `Still`. The replication plugin makes
`Appearance` with the look `Custom` a required component of `Still`. So each kind works as a still
body, also `Pig`, and the caller does not write an `Appearance`. The request for a mob that thinks
and moves is superseded by the section "A spawn is a bundle".

The bundle is complete before the first packet. Another plugin can observe the kind and despawn the
entity there. The spawn is published later in the tick, so no viewer sees the entity. This follows
from the schedule and has not been run.

A still body of a living kind, such as `Pig`, is a static NPC. Its type is living, but it has no health,
so a hit does nothing. `kill` changes its test from "has an orientation" to "has health", and
removes an entity without health.

### 2. A change of a value: insert the component

One table says which component is which entry of which kind:

```rust
app.entity_data(&DISPLAYS)
    .restart::<InterpolationStart>(8)
    .entry::<InterpolationDuration>(9)
    .entry::<Billboard>(15)
    .entry::<Brightness>(16);
app.entity_data(&[EntityType::TextDisplay])
    .entry::<DisplayText>(23)
    .entry::<LineWidth>(24)
    .bit::<TextShadow>(27)
    .bit::<SeeThrough>(27)
    .bit::<DefaultBackground>(27)
    .bit::<TextAlignment>(27);
```

- `entry` binds one component to one index. The component converts itself to the wire value.
- `bit` binds one component to its bits of a byte. Several components, also of different crates,
  can bind to one index. The table merges their bits, and a change of one of them sends the merged
  byte.
- `over` binds a component that hides the value of the `entry` row while it has a value. The dead
  pose of a player lies over its selected pose in this way.
- `restart` is an `entry` that goes out on each insert, also with an equal value. Entry 8 of a
  display needs this, because each arrival starts a transition (SED-NET-002).

The table serves entities with `Still`, mobs and players. An item and a falling block keep their
present path, and the table does not change what they send. A new viewer gets an entry only when
its value differs from the default. The custom name moves from `Mob` to the new component, so
that the selectors of commands find a named entity of each kind. The component holds a
styled text, and the selectors compare its plain text.

A component of this table is immutable in the sense of Bevy: a system replaces it with `insert` and
cannot borrow it mutably. An observer then sees each change. It puts the entity and the component
in a queue: `PlayerEntryChanges` for a player, `EntryChanges` for each other entity. The plugin
that reads a queue creates it, so a queue without a reader does not exist. One system in
`MotionPublish`, before the spawns, reads `EntryChanges`, looks the pair of kind and component up,
and pushes one `MobReport::Entries` for each entity. The system runs only when the queue holds
something. It comes before the spawns, so that a new entity does not report the values of its spawn
bundle a second time. No system scans the population, and no component holds a copy of the entries.

- **Each plugin that reads a queue adds the rows.** It adds `EntityDataPlugin` when the app does not
  have it. The flags and the name of a player thus work on a server without the motion plugin.
- **The spawn reads the current components.** The system drops a change of an entity that has no
  published tile yet, or that is gone.
- **Absent means default.** The spawn bundle holds only the values that the entity has and that
  differ from the default (SED-SPN-003).
- **`remove` restores the default.** The table sends the default value of the component. The
  `remove` of a `restart` component sends nothing, because its arrival would start a transition
  (SED-NET-002).
- **A component on the wrong kind sends nothing**, because the table has no row for the pair.
- **One component serves several kinds.** The item of an item display and of an item frame is one
  component with two indices.
- **A plugin can add an `entry` row** for a component of its own, or for an entry that has none
  yet. It can also add a `bit` or an `over` row. `restart` and `spawn_data_from` stay private to
  the crate of the table until a plugin needs one of them. A second `entry` row for the same kind
  and index replaces the first one and logs a warning. A plugin adds its rows when it is built, before the first tick.

**Players.** `publish_player_data` in the set `PublishPlayerEntries` reads the queue of the
players. It runs only when the queue holds something or when a player enters a world. The query of
a player system declares only the rows of its kind.

- Each player with a change makes one `PlayerData::Reported` for the viewers and one packet for its
  own client. Both hold only the changed entries, in the order of the index.
- The report also holds the entries that a new viewer needs. The codec keeps these bytes and puts
  them into the spawn bundle. It keeps no other copy of the entries.
- A player that enters a world gets all entries of the components that it has, defaults included.
- The own client never gets the pose (CK-SET-003). It selects the pose itself.
- An absent component makes no entry. A server without health sends no health.
- `EntryBytes` holds the encoded entries. Up to 22 bytes need no allocation. The entries of a
  player without extra rows fit while its air is zero or more. Below zero, the air takes 5 bytes
  instead of at most 2, and the held entries can take 25 bytes. The report of a player that drowns
  can thus allocate. Space for 25 bytes adds 8 bytes to the state that a codec keeps
  for each player.
- The codec does not compare the entries of a player. A value that changes and returns in one tick
  can thus send one redundant entry.

The crate that owns a component binds its row. The health crate binds the health, the air and the
dead pose. The player state crate binds the two bits of the flags, the main arm and the skin parts.

This pull request adds the rows of the displays, the interaction entity, the item frames and the
armor stand, and three shared entries: the flags (0), the custom name (2) and its visibility (3).
The looks of mobs, such as the variant of a pig, stay in `MobLooks`. They move to components with
the work of each mob.

For a mob, the codec keeps its comparison with the last sent entries, so an `insert` of an equal
value sends nothing. `MobReport::Entries` and `MobSpawn` mark each `restart` entry, because the
codec does not see the table. The codec changes in three points:

- The tracker keeps a `restart` entry until its next update. The entry makes the update due. A
  failed encode keeps it.
- When no viewer holds the entity, the next spawn bundle holds the values and the tracker forgets
  the restart.
- A viewer that was behind gets all entries again. That packet omits a `restart` entry, because it
  would start the last transition again (SED-DSP-004).

`SpawnLook::Custom` loses its field `entries`, and `MobSpawn` gets a field with the entries. A
system before `publish_motion` reads the components of each entity whose spawn is published in
this tick, and `publish_motion` moves them into the spawn. An item stack needs the registries for its
conversion, so `ShownItem` holds the `WireStack`. `spawn_data_from(index)` names the row whose
value is the field "data" of the spawn packet, and the item frames name the row of `Front`. Only a
direction, a VarInt and a block state convert. Another value gives 0 and a warning at registration,
so the row must exist first. Without the component, the field has the value of the default. A kind
without such a binding keeps the "data" of its `Appearance`.

**What was tried.** A prototype outside the repository used `bevy_ecs` 0.20.1. The inheritance and
the override of a required component, `entry`, `bits`, `remove` and the wrong kind worked as
written. With 10 000 entities, one run on the machine of the author gave 1.25 µs for a tick without
a change and 0.48 ms for a change of one value on each. A `Changed` scan of four components added
about 8 µs. The prototype had no codec and no viewers. It also showed that a query of all
components conflicts with every `ResMut`. In the dimension schedule, such a query also conflicts
with each system that writes a component. The reading systems therefore declare access only to
the components of the table. Bevy builds that access when the schedule first runs.

### 3. The handle: a marker component and the ECS `Entity`

A plugin marks its entities with its own component and finds them with a query. It can also keep
the `Entity` that `spawn` returns. It removes an entity with `despawn`. When `kill` or another
plugin removes the entity, an observer of the removal of the marker tells the owner.

An `Entity` is valid only in its dimension world. The systems of the plugin therefore run in the
dimension, through `add_dimension_plugin`.

The UUID is the identity on the wire and in commands, and not a handle. An entity is not saved, so
after a restart the plugin spawns it again. A plugin that needs the same UUID each time stores one
and passes it to `still_body`. In all other cases `EntityBirths` derives one. No variant of
`BirthSource` fits a plugin, because the variant of a block gives the UUID of a falling block at
that position in that tick. `BirthSource` gets the variant `Plugin`, which holds a 64-bit hash of
the name of the plugin. Each dimension world has one resource `BirthSequences`, and only
`EntityBirths` numbers a birth with it. Thus two births of one source in one tick get two UUIDs,
also when two systems name the source.

### 4. What the entity avoids, and how

A still body avoids work because it lacks the component that each system asks for. No flag turns
anything off.

| Work | Is the still body in it |
|---|---|
| Physics, gravity, crowding, expiry | No: it has no `NoGravity`, `Rest`, `StepOutcome` or `Gait`. |
| AI, knockback | No: it has no `Mob`. |
| Mob caps, natural despawn | Neither exists today. A cap counts `Mob`. |
| Saves | Entities are not saved today. An entity save must be opt-in. |
| Replication | Yes. The codec visits each entity that a viewer holds in each tick, as it does for a mob. |

The rows on caps and saves bind later work. The engine must not save the entity and load it beside
the one that the plugin spawns again.

The plugin owns the cleanup. An entity stays when its column unloads, until the plugin despawns it
or the dimension world ends.

These systems change so that a still body works in them:

- `publish_motion` takes `StepOutcome` as optional.
- `UpdateInterval` has a value for "never", and the artefact value 2147483647 reads as it. Only a
  new position, a new rotation or an entry then makes an update due. With the present tracker a
  moved item frame would stay at its old place for each viewer (SED-TRK-002, SED-FRM-004).
- `apply_body_requests` takes `NoGravity` and `Rest` as optional, and writes the rotation of a
  teleport into the `Orientation` of a still body, the yaw of the head included (SED-ARM-003). It
  ignores a velocity and an impulse for a still body, also the velocity of a teleport.
- Superseded: the request of a mob accepts only a mob. No request exists.

A plugin then moves its entity through `BodyRequest`. The command `tp` moves only players today,
and this RFD does not change that.

### 5. The data of the new kinds

The 14 kinds of `EntityTypeData` become kind components. New ones are the block, item and text
display, the interaction entity, the item frame, the glow item frame and the armor stand.

- The size, the tracking range, the update interval and the fire immunity come from the type
  artefact. The existing test reads them from an entity of each kind.
- The artefact does not say if the server sends the velocity, how the client moves the kind, or if
  the kind is living. `docs/spec/still-entity-data.md` states these, the entries, their defaults
  and the spawn data. A kind must set them.

The mcrs client uses the same kinds, so the new ones change it. An armor stand becomes a living
entity there. The client takes the length of a movement from the update interval of most kinds. It
follows CENTS-INTERP-005 for the new kinds: an interaction and an item frame move at once, and a
display uses its entry 10. A display and an item frame are not targets of the crosshair. The pull
request needs a run of the client.

### A spawn is a bundle

This section supersedes each spawn request of the engine and of the vanilla plugins. A request is
a message, so its caller gets no `Entity` and cannot add a component. The caller of a bundle can:

```rust
commands.spawn((
    Mob,
    EntityType::Pig,
    births.born(&source),
    Transform::from_translation(position),
    NoAi(true),
));
commands.spawn((
    Falling { fall, start_age: 0 },
    births.born(&source),
    Transform::from_translation(position),
));
```

- An item is a stack with a place: `commands.spawn_stack(stack)`, then `drop_at(position)`.
- `#[require]` lists only what the entity cannot exist without.
- A value that depends on the entity type comes from one observer: of `Mob` in
  `mcrs_minecraft_engine_physics`, and of `Falling` in `mcrs_minecraft_vanilla_falling_block`. The
  observer keeps each component that the caller gave. It runs in the same flush of the commands, so
  no system sees an entity without its motion.
- The caller inserts the marker together with its values or after them.
- An optional value is a component that exists only on an entity that has it. An absent component is
  the default. A component of a plugin that is absent has no effect.
- `EntityIndex` of `mcrs_minecraft_engine_entity` tells which entity has a UUID. A caller that takes
  a UUID from a user checks it there before the spawn.
- The entities of one tick get their network ids in the order of the commands, not in the order of
  their UUIDs. The order of the commands is deterministic too.

### The example

`examples/hologram` is a server with one plugin. It spawns a text display, changes the text each
second and removes the entity after some time.

## Options

**The components (question 1)**

- *A bundle of a still body.* Proposed. The caller has the `Entity` at once.
- *A new spawn message.* A message lets another plugin replace or cancel the spawn. But the caller
  gets no `Entity`, so it needs a token and a second message with the answer. The entity also
  belongs to the plugin that spawns it, and an observer of the kind can still react.
- *`MobSpawnRequest` with a rotation and entries.* It ties a hologram to `Mob`, to attributes and
  to the AI, and then needs a flag against each.
- *A normal body with no gravity.* This is the strongest alternative. It needs the fewest changes,
  and there is only one kind of body, so no later system can forget the still one. But the motion
  pass visits each hologram in each tick, and a pig or an armor stand also joins the crowding. The
  cost of that visit is an assumption, not a measurement.
- *A new component for the position instead of `Body`.* It gives the same freedom from physics, but
  a position then has two homes. The commands, the ids and the departures each need a second query.

**The data of a kind (questions 1 and 5)**

- *A component for each value, required by the kind.* Proposed.
- *Keep `EntityTypeData` as a static table.* It needs no memory for each entity and no migration.
  But a plugin cannot change one value for one entity, a system cannot query by a value, and a new
  kind needs an edit of the table.
- *Keep the table, and add components beside it.* Each system then has two places to read one
  value.

**A change of a value (question 2)**

- *An immutable component for each value, an observer and one table.* Proposed.
- *A mutable component for each value, and `Changed`.* A system can then write in place. But an
  equal write that restarts a transition looks like any other write.
- *One component `EntityEntries` with typed keys.* It is a map inside a component: a query cannot
  ask for one value, a key does not check the kind, and the map repeats what #255 later stores in
  components.
- *One component for each kind, such as `TextDisplayData`.* It has fewer types. But a change of one
  field marks all of them, and two systems cannot own two fields.
- *A message for each edit.* The entity then does not hold its own look, and a plugin that wants to
  read the current text keeps a copy.

**The handle (question 3)**

- *A marker component and the `Entity`.* Proposed.
- *The UUID.* SpongeAPI and the Paper API need it because their objects go stale. An `Entity` has a
  generation, so a stale one finds nothing.


## What would reopen this

- Many plugins change a value on thousands of entities in each tick. Each `insert` is a command and
  runs an observer. If a benchmark with the codec shows that this costs more than the encoding, the
  components become mutable and the table scans with `Changed`.
- RFD 57 moves the last-sent state into the dimension world, and proposes a component with the
  wire-ready entries of each subject. The table of this RFD can replace that component. The
  determination of RFD 57 must settle it.
- A plugin needs the reason of a spawn or of a removal, and the marker of the owner is not enough.

## Objections

A second agent read three versions of this RFD to find what is wrong. Its errors are corrected in
the text. These objections remain:

- *There are now two kinds of body, and each later system that queries `Body` must remember the
  still one.* It stands. A normal body avoids this, at the cost of the motion pass and the
  crowding.
- *An optional `StepOutcome` hides a mob that lost the component by mistake.* It stands. The body
  functions insert the components together, so this needs a removal by hand.
- *The tick cost of a normal body is not measured, so the main reason against it is an assumption.*
  It stands in part. The issue asks for an entity outside the physics, and that reason does not
  need a number.
- *Constants of a kind now take memory on each entity.* It stands. It is the price of an override
  and of a query by value.
- *The removal of `EntityTypeData` touches about 33 source files of the server and the client,
  which the issue does not ask for.* It stands. The maintainer asked for it. It comes first, in
  commits that change no behaviour.

## Out of scope

- The vanilla behaviour of displays, interaction entities and item frames: #255 and #254.
- Visibility for each viewer: #156.
- Equipment, and player entities: #1421.
- The drawing of these kinds in the mcrs client: #135.
