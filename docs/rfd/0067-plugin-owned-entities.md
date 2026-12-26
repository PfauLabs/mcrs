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

## Terms

- **Still body**: an entity with a `Body` and an `Orientation`, and with none of the components
  that the motion pass needs. It has a position and it does not move on its own.
- **Entry**: one value of the entity data of an entity, with its index.
- **Viewer**: a player whose client receives the packets of an entity.

## Problem

A plugin can show an entity today, but only as a side effect of the physics. It calls
`spawn_server_body`, adds an `Appearance`, and the replication sends the spawn. Three things are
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
| The motion pass queries `NoGravity`, `Rest`, `Travel` and `StepOutcome` beside `Body`. The body grid queries `Gait` and `Attributes`. An entity without them is in no archetype that these systems visit. | `motion_step.rs`, `body_grid_rebuild.rs` |
| The AI, the knockback and the mob index query `Mob`. | `think_mobs.rs`, `knock_back.rs`, `mob_index.rs` |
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
| `life` | `HeadLimits` for a mob; the rest are functions of the type: `is_living`, `is_mob` and `Tame::of` |
| `variant_indices` | none: `VariantIndices::of(EntityType)` stays until the looks of mobs move |

A value in the spawn bundle wins over the value of the kind, as `TrackingRange(4)` does above. The
codec reads the values at the spawn only, so a later change of `TrackingRange` has no effect. An
override of `EntitySize` changes the selectors of commands, and neither the physics nor the client.
`EntityType` follows from the kind, and a plugin must not override it.

**The class of a type is a fact of its data.** The type table states for each type if it is a mob, a
living type or neither. The default attributes of the game give the class. The class does not
depend on the kinds: a horse is a mob for the client, also before a kind for the horse exists.

**One list declares the kinds.** The macro `for_each_entity_kind` holds the names of the types that
have a kind. The kind components, `has_kind` and the function that inserts the kind all come from
that list, so a new kind is one line. `summon` needs a type that has a kind and is a mob.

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
body, also `Pig`, and the caller does not write an `Appearance`.

**The mob.** A plugin spawns a mob that thinks and moves with `commands.spawn(bundle)`:

```rust
let guard = commands.spawn((
    kind::IronGolem,
    Mob::default(),
    mob_body(uuid, BodyStart::at(position)),
    MyGuard,
)).id();
```

- `mob_body` is the sibling of `still_body`. It returns each component that the motion pass needs.
  `BodyStart` holds the position, the rotation, the ground flag and the gravity. A `travel` of
  `TravelState::Closed` gives a mob that does not think. For such a mob, the caller also sets
  `no_ai` in the looks of `Mob`.
- An observer of `Mob` gives the attributes of the type, and the attributes give the health. Each
  of them stays as it is when the caller inserted it. The AI plugins also observe `Mob`. The order
  of the components in the bundle has no effect.
- `NetworkIdPlugin` has the one system that gives a network id. It runs in `DomainInput` for the
  mobs and in `MotionRelease` for each visible entity. A mob that a command adds thus thinks and
  moves in the tick of the command (TRK-LIFE-002). The new entities of one run get their ids in the
  order of `SpawnOrder` and then of the UUID.
- `EntityIndex` finds each entity of a dimension world by its UUID: a player, a mob, an item or a
  still body. When two entities have one UUID, the first one has the UUID until it goes away.
- The same system refuses an entity that must not appear. Such an entity has a UUID that another
  entity has, or it lacks a UUID, a body or a kind. The system despawns it before it has an id, and
  writes one warning. It runs after the commands that spawned the entity, so an `insert` that
  follows the spawn still finds the entity.
- `first_setup` gives the looks and the attributes of a mob at its first spawn. `summon` without
  data calls it, and a plugin can call it too.
- `summon` gives the same bundle to `insert_kind`, which inserts it together with the kind.
  `VanillaEntityPhysicsPlugin` registers the effect that adds the mob. Without that plugin,
  `summon` of a mob fails with `commands.summon.failed`.

**Superseded.** The first version of this RFD said: "`MobSpawnRequest` stays the request for a mob
that thinks and moves." The message is removed, for these reasons:

- The request existed because an entity could wait for a free network id. This does not occur now.
- A message gives the caller no `Entity`, no way to add components at the spawn and no way to
  cancel.

**The cancel.** The bundle is complete before the first packet. Another plugin can observe `Mob`,
`Still` or the kind and despawn the entity there. The network id comes later in the tick, so no
viewer sees the entity, and the entity takes no id. A test runs this for a mob. An observer of
`Mob` or of the kind sees the complete bundle on each path. A caller that inserts more
components after the spawn uses `try_insert`, because an observer can remove the entity first. The
example `guard` cancels each iron golem that is not its own.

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
    .bits::<(TextShadow, SeeThrough, DefaultBackground, TextAlignment)>(27);
```

- `entry` binds one component to one index. The component converts itself to the wire value.
- `bits` binds several components to one byte. Each one gives its own bits.
- `restart` is an `entry` that goes out on each insert, also with an equal value. Entry 8 of a
  display needs this, because each arrival starts a transition (SED-NET-002).

*Superseded: "The system reads only entities with `Still`. A mob keeps its present path."* The
system now reads each entity with a published tile, because a mob also has values that change, such
as the burning flag. The health, the pose and the looks of a mob keep their present path. The codec
sends the entries of the table beside them. An item and a falling block also keep their present
path, and the codec drops their entries. The custom name moves from `Mob` to the new
component, so that the selectors of commands find a named entity of each kind. The component holds a
styled text, and the selectors compare its plain text.

A component of this table is immutable in the sense of Bevy: a system replaces it with `insert` and
cannot borrow it mutably. An observer then sees each change. It puts the entity and the component
in a queue. One system in `MotionPublish`, before the spawns, reads the queue, looks the pair of
kind and component up, and pushes one `MobReport::Entries` for each entity. The system runs only
when the queue holds something. It comes before the spawns, so that a new entity does not report
the values of its spawn bundle a second time. No system scans the population, and no component
holds a copy of the entries.

- **The spawn reads the current components.** The system drops a change of an entity that has no
  published tile yet, or that is gone.
- **Absent means default.** The spawn bundle holds only the values that the entity has and that
  differ from the default (SED-SPN-003). A viewer that arrives after a `remove` can also get the
  default value (deviation D3 of the specification).
- **`remove` restores the default.** The table sends the default value of the component. The
  `remove` of a `restart` component sends nothing, because its arrival would start a transition
  (SED-NET-002).
- **A component on the wrong kind sends nothing**, because the table has no row for the pair.
- **One component serves several kinds.** The item of an item display and of an item frame is one
  component with two indices.
- **A plugin can add an `entry` row** for a component of its own, or for an entry that has none
  yet. `bits`, `restart` and `spawn_data_from` stay private to the crate of the table until a
  plugin needs one of them. A second row for the same kind and index replaces the first one and
  logs a warning. A plugin adds its rows when it is built, before the first tick.

This pull request adds the rows of the displays, the interaction entity, the item frames and the
armor stand, and three shared entries: the flags (0), the custom name (2) and its visibility (3).
The looks of mobs, such as the variant of a pig, stay in `MobLooks`. They move to components with
the work of each mob.

The codec keeps its comparison with the last sent entries, so an `insert` of an equal value sends
nothing. `MobReport::Entries` and `MobSpawn` mark each `restart` entry, because the codec does not
see the table. The codec changes in three points:

- The tracker keeps a `restart` entry until its next update. The entry makes the update due. A
  failed encode keeps it.
- When no viewer holds the entity, the next spawn bundle holds the values and the tracker forgets
  the restart.
- A viewer that was behind gets all entries again. That packet omits a `restart` entry, because it
  would start the last transition again (SED-DSP-004).

`SpawnLook::Custom` loses its field `entries`, and `MobSpawn` gets a field with the entries. A
system before `publish_motion` reads the components of each entity that got its network id in this
tick, and `publish_motion` moves them into the spawn. An item stack needs the registries for its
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
the name of the plugin. All systems of a plugin share one `BirthSequences`, so that two births in
one tick get two UUIDs.

### 4. What the entity avoids, and how

A still body avoids work because it lacks the component that each system asks for. No flag turns
anything off.

| Work | Is the still body in it |
|---|---|
| Physics, gravity, crowding, expiry | No: it has no `NoGravity`, `Rest`, `Travel`, `StepOutcome` or `Gait`. |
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
- `summon` accepts only a mob or an item. An armor stand is a living entity and not a mob, so the
  command refuses it.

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

### The example

`examples/hologram` is a server with one plugin. It spawns a text display, changes the text each
second and removes the entity after some time.

## Options

**The components (question 1)**

- *A bundle of a still body.* Proposed. The caller has the `Entity` at once.
- *A new spawn message.* A message lets another plugin replace or cancel the spawn. But the caller
  gets no `Entity`, so it needs a token and a second message with the answer. The entity also
  belongs to the plugin that spawns it, and an observer of the kind can still react.
- *A request for a mob with a rotation and entries.* It ties a hologram to `Mob`, to attributes
  and to the AI, and then needs a flag against each.
- *A request for a mob beside the bundle.* It gives two ways to do one thing.
- *A constructor function that takes the entity type.* The kind component and `insert_kind`
  already cover it.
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
