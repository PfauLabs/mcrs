# Health, damage, death and respawn: design

Design note for the health of a living entity, the hit pipeline, the death and the respawn.
Behaviour comes from `docs/spec/entity-damage.md` (DMG), `docs/spec/player-death.md` (PLD),
`docs/spec/command-damage.md` and `docs/spec/player-attack.md`.

This note assumes that a mob is an ECS entity. The decision issue #1067 states that
migration.

## 1. Classification of the state

| Value | Kind | Owner |
|-------|------|-------|
| `Health` on a living entity | authoritative truth: `health`, `absorption` | the health crate: `HealthWriter`, `apply_health_requests`, `spawn_health` |
| `HurtTimers` on a living entity | authoritative truth: `last_damage`, `damage_cooldown`, `hurt_time` | the health crate: `HealthWriter`, `apply_health_requests`, `spawn_health`, the three count systems of `HurtTimerCountPlugin` |
| `Dying` on a living entity in the dying state | authoritative truth: `death_time` and a `DyingCause` (`Death` or `NoHealth`) | the health crate: it inserts and removes the component with the health; the count systems advance `death_time` |
| `HitRecord` on a living entity | authoritative truth: the last accepted hit and the strike count | the health crate: `HealthWriter`, `apply_health_requests`, `spawn_health` |
| `Air` on a player | authoritative truth: the air supply in ticks. An entity that is not a player has no air step yet, so it has no `Air` | no single owner: `HurtTimerCountPlugin` of the health crate gives it to each `Player`; the air step of a feature, the respawn of a player and the load of a player replace it with an insert; on the client, the entity data of the own player and its spawn replace it |
| maximum health | derived from the attribute `max_health` on each read | none |
| "has health", "is dying", "died" | derived: `Health::has_health`, `Has<Dying>`, `Dying::died` | none |
| `Defence` of a hit | derived at each hit: armor and toughness from the attributes of the target; no stored component | none: the `SystemParam` `Defences` builds it when `hurt` asks for it; cost: one read of the attributes for each hit that passes the gate |
| `DamageTypeRules` | materialized derived state: one bit row for each damage type id, baked from the tags of the `damage_type` registry | one bake system, gated on a registry change |
| `PendingHits` | work queue of the tick; empty after `DamageSet::Apply` and after `DamageSet::PlayerApply` | each hit source except a command appends; `apply_hits` drains |
| `CommandHits` | work queue of one command; empty after each run of `CommandSettle` | a command appends; `apply_command_hits` drains |
| `Damaged`, `Died` | temporal facts (messages) | `apply_hits` |
| `RespawnRequest` | temporal fact (message, a request) | a client packet handler, a minigame or a bot |
| health bar, death screen, hurt animation | derived on the client from `Health`, `Dying` and the damage event packet | rendering plugins |

A player and a mob carry the same four components, and a player also has `Air`. No second model of a living entity exists.
The crate `mcrs_minecraft_engine_health` is the one owner of these components. Each other crate
reads them, and changes them only through a hit, a `HealthRequest` or `HealthWriter`. `Air` is
the exception: it is an immutable component, and another crate replaces it with an insert. The air
step of a feature copies the value, changes the copy with `Air::breathe` and inserts it. `Living` in
`mcrs_minecraft_motion_state` has no health fields. The motion step reads the dying state from
`Has<Dying>`.

- `Health` requires `HurtTimers` and `HitRecord`. An insert hook of `Health` inserts
  `Dying` with the cause `NoHealth` when the health is 0 or less, and removes `Dying` when the health is more
  than 0. The hook covers each insert and each replace of `Health`. A write in place gives no
  hook: `HealthWriter`, the apply of the health requests and `clamp_health` insert `Dying`
  with the cause `Death`, or remove it, after the write. They compare the health before the write
  with the health after it. They do not read `Dying`, because its insert or its removal can still
  wait in the commands of the same system.
- `HealthPlugin` works without the hit pipeline: health requests, the clamp, the start health, the
  timers, the dying state and the synced values. It adds `MobAttributesPlugin` and
  `HurtTimerCountPlugin` when the app does not have them. `DamagePlugin` adds `HealthPlugin` when
  the app does not have it. `HealthRequestPlugin` adds `HurtTimerCountPlugin` when the app does not
  have it.
- `HealthWriter` is the write of one health state at once. A system that decides a hit reads the
  `HealthSnapshot` of the target with `get`, changes it and stores it with `set`. The next hit of
  the same system then sees the new state. A system that only wants a change sends a
  `HealthRequest`.
- The health crate never writes `Died`. The system that decides the lethal hit writes it, because
  only that system knows the `DamageSource`. `apply_hits` is that system in the hit pipeline.
- An observer of `HealthPlugin` gives the start health to an entity when its `Attributes` arrive.
  The start health is the maximum health of the attributes. The observer uses `insert_if_new`, so
  a restored health stays.
- `spawn_health(entity, InitialHealth)` inserts the components with loaded values. Persistence
  passes the values of the save. A loaded player in the dying state gets the cause `Death`.
- An insert of `HurtTimers` adds the entity to the timer work list through a component hook, when
  a timer is above 0 or the health is 0 or less.
- `Dying::died` is true only for the cause `Death`: the entity died (DMG-DTH-001, DMG-DTH-005).
  An entity spawned with a health of 0 is in the dying state, but it did not die. The pose
  `dying` follows `died` (DMG-DTH-006).
- A `HealthRequest` holds one `HealthWrite`. The writes are these:
  - `Reset` sets the maximum health, and clears the timers and `HitRecord`. The client sends it at a
    login, and at a respawn that keeps no entity data. It does not change `Air`: the system that
    sends it inserts a full `Air`. A respawn on the server does not send it: an observer of
    `LifeReset` sets the same values in place.
  - `Set` sets the health and keeps the timers.
  - `Received` sets the health, and sets the damage cooldown when the health changes. A lower
    health sets the hurt cooldown, and a higher health sets the heal cooldown.
  - `SetAbsorption` sets the absorption.
  - `SetDamageCooldown` sets the damage cooldown. A damage event packet sets the hurt cooldown.
- `HealthRequest::reset`, `set`, `received`, `set_absorption`, `set_damage_cooldown` and
  `damage_event` make the requests. A request holds no order tag. `apply_health_requests` sorts
  the requests by target with a stable sort, so the requests of one target keep their order of
  arrival. It applies the writes of one target in that order and writes one result for each
  target.
- On the client, the first health of the own player after a login or a respawn is a `Set`. Each
  later health is a `Received`. A login packet that decodes sends a `Reset` with the health of a
  new player and sets the food of a new player. A login packet that does not decode changes
  nothing. A respawn packet that keeps no entity data does the same as a login. A respawn packet
  that keeps the entity data sets the food of a new player and sends a `SetDamageCooldown` of 0.
- `HealthWriter::set` and `apply_health_requests` call one function after the write of the health.
  It inserts `Dying` with the cause `Death` when the health becomes 0 or less, and removes it when
  the health becomes more than 0. It adds the entity to the timer work list when a timer is above 0
  or the health is 0 or less.

## 2. Crate map

| Crate | Layer | Content |
|-------|-------|---------|
| `mcrs_minecraft_entity_key` (`no_std`) | 3, data | `EntityUuid`, `WriterKey`, `Cause { causing, direct }` |
| `mcrs_minecraft_damage` (`no_std`, feature `bevy` for derives only) | 3, rules | `HealthState`, `HurtTimersState`, `DyingState`, `HitRecordState`, `HitResult`, `HitGate`, `Hit`, `DamageSource`, `Defence`, `DamageTypeRules`, `HurtRules`, `HitReport`, `HitOutcome`, `hurt`, `preview`, `knockback`, `Footing`, `fall_damage`, `Air`, `Breath`, `AirStep` |
| `mcrs_minecraft_engine_health` | 4 | `HealthPlugin`, `HealthRequestPlugin`, `HurtTimerCountPlugin`, `HealthSet`, `HealthWriter`, `HealthSnapshot`, `Died`, `RespawnRequest`; the components `Health`, `HurtTimers`, `Dying` (with `DyingCause`) and `HitRecord`; the start health observer; `spawn_health`, `InitialHealth`, `HealthRequest`, `HealthWrite`; the synced health, air and dying pose; no vanilla behaviour |
| `mcrs_minecraft_engine_damage` | 4 | `DamagePlugin`, `DamageSet`, `PendingHits`, `CommandHits`, `DamageRequest`, `Damaged`, `Defences`; the crowd counts; the attackers; the bake of the damage types; `damage_type_id`; no vanilla behaviour |
| `mcrs_minecraft_engine_player_death` (new) | 4 | `PlayerDeathPlugin`, `DeathMessage`, `PlayerDeathSet`; adds `MobAttributesPlugin` when the app does not have it; sends the health packet, the hit and death packets and the kill packet; removes a dead player from its viewers at death time 20; restores the player from a `RespawnRequest` |
| `mcrs_minecraft_vanilla_player_attack` (new) | 5 | the attack packet becomes a `DamageRequest` and a knockback |
| `mcrs_minecraft_vanilla_death` (new) | 5 | death drops and death messages, two plugins |
| `mcrs_minecraft_vanilla_respawn` (new) | 5 | the respawn packet becomes a `RespawnRequest`; the respawn position rules |
| `mcrs_minecraft_vanilla_command` | 5 | `/damage` and `/kill` write a `DamageRequest` |
| `mcrs_minecraft_client_player` | 4 | adds `HealthRequestPlugin` and `HurtTimerCountPlugin`; the health, absorption and damage event packets of the own player send a `HealthRequest`; a login and a respawn send a reset or a damage cooldown of 0, and set the food of a new player |
| `mcrs_minecraft_gui_in_world` | 6 | death screen plugin |

`mcrs_minecraft_damage` stops its dependency on `mcrs_minecraft_motion_state`. A balance tool takes
`mcrs_minecraft_damage` and `mcrs_minecraft_entity_key` only.

## 3. The kernel

```rust
pub fn hurt(
    health: &mut HealthState,
    timers: &mut HurtTimersState,
    gate: HitGate,
    defence: impl FnOnce() -> Defence,
    types: &DamageTypeRules,
    hit: Hit,
) -> HitResult
```

- `HitResult` is `Blocked` for a hit that the gate rejects, or `Struck` with the `HitReport`.
  The caller keeps the hit record: it calls `strike` for a struck hit and `accept` for a hit that
  the cooldown does not reject.
- `Defences` builds the `HitGate`. For a player, it adds the tags `is_fall`, `is_fire`, `is_drowning`
  and `is_freezing` to the immunity when the game rule of the tag is false (DMG-PLR-001). A hit
  source does not read these game rules.
- `defence` runs only for a hit that the gate and the timers accept. `Defences::defence` gives it
  in the engine.
- `Hit { amount: f32, source: DamageSource }`.
- `DamageSource { damage_type: u32, cause: Cause, position: Option<DVec3> }`.
- `HitReport { outcome: HitOutcome, armor: f32, absorption: f32, health: f32, died: bool }`. The
  three amounts state where the hit went.
- `HurtRules` holds the rules `mcrs:dying_entities_targetable` and `mcrs:totem_covers_whole_hit`
  and the Java or Bedrock parity switches. An edge passes its own value; no fork of the kernel.
- `knockback(velocity, direction, strength, resistance, Footing, &KeyedStream) -> DVec3` and
  `fall_damage(distance, multiplier, safe_distance) -> f32` are pure functions.

The kernel reads no registry and no world. A custom damage type from a data pack gets its row in
`DamageTypeRules` from its tags, with no code change.

## 4. The hit pipeline in the tick

`DamageSet` has two chains of hit sets in `FixedUpdate`. Each chain is one apply point of
ATK-ORD-002. `HealthSet` holds the health requests and the counts. `DamagePlugin` orders its sets
between them. The text about the counters below states them. Both chains write a `DamageRequest { target: HitTarget, hit: Hit, key: HitKey,
follows: Option<HitKey> }` to `PendingHits`. `HitKey` holds its hit list, the `WriterKey` and a
sequence. The hit list is `PendingHits` or `CommandHits`, so a key names one hit of the dimension.
The sequence is the order of the writes to that list, and it never starts again. The apply stamps the tick of the hit record at its call point: the packet
chain and the command stamp the tick before the current one while the tick runs normally, and
`WorldWrite` stamps the current tick.

- The packet chain: `PacketCollect`, `PacketFilter`, `PacketApply`, `PacketReport`. It runs in
  `TickSet::ClientInput`, after the packet handlers of the tick. The motion pass comes later. The
  chain applies its requests in the order of the queue. No sync point is between its sets. Thus a
  system of a later phase sees the `Dying` that the chain inserts, and a system of the chain does not.
- The pass chain: `Collect`, `Filter`, `Apply`, the sets of the player tick, `Report`. It runs in `TickSet::WorldWrite`, after
  the motion pass. It takes the hits of the entities of the pass and the own hits of DMG-ORD-002.
  It applies them in the sorted order.

The packet chain:

1. The packet handlers write the requests. The packets of the tick reach the handlers in the order
   of their arrival, with a stable tie break by the session (PHY-ORD-018). The handler of an attack
   packet does its checks: the attacker, the target, the reach. It resets the attack counter. Then
   it appends its hits to `PendingHits` and the data of their knockback to `AttackKnockbacks`. It
   applies no hit. `PacketCollect` takes a source that writes a request after the handlers. The
   engine adds no system to it. A source of `TickSet::ClientInput` that is not in this set has no
   order with the chain.
2. `PacketFilter`. A user system takes `ResMut<PendingHits>`. It changes an amount or removes a
   request. It sees the hits of all packets of the tick as one batch, in the order of the packets.
   The engine adds no system to this set.
3. `PacketApply`. `apply_hits` applies the requests in the order of the queue, that is the order of
   arrival. Each hit applies after the earlier hits. Thus the health, the damage cooldown, the
   death and `HitRecord` compose in the order of the packets, as ATK-ORD-004 states.
4. `PacketReport`. `apply_hits` has written `Damaged` and `Died` in the order of the queue.
   `knock_back` of the attack plugin reads `Damaged` in that order. It composes the knockback of
   the hits on one mob and writes it before the motion pass, so the target moves by it in the same
   tick (ATK-KB-005). It sends the velocity packet of a target player (ATK-KB-004). It slows the
   attacker and sets its sprint state to off, unless a later packet of the tick changed that state.

The checks of a handler read the state from before the hits of the same tick. Another packet of
the tick does not see the hits of the earlier attack packets. ATK-DEV-006 states this difference
from the reference and its reason. Cost: one run of the chain for each tick with a packet hit.

The pass chain:

1. `Collect`. Each source of the pass appends its requests. The motion step appends the own hits of an entity (step action,
   inside actions, freezing, fall, crowd; DMG-ORD-002) through a per-thread queue.
2. `Filter`. A user system takes `ResMut<PendingHits>`. It changes an amount or removes a request.
   It sees the hits of the pass as one batch. The engine adds no system to this set.
3. `Apply`. `apply_hits` sorts the queue by (`EntityUuid` of the target, `WriterKey`,
   sequence). A hit with `follows` takes the place of its primary hit and applies directly after it.
   The follow-up hits of one primary hit apply in the order of (`EntityUuid` of the target,
   sequence). `apply_hits` calls `hurt` for each request. It writes `Health`, `HurtTimers` and `HitRecord`
   only on a real change, and inserts `Dying` at a death.
4. `Report`. `apply_hits` has written one `Damaged { target, hit, source, report }` for each accepted
   hit, where `hit` is the `HitKey` of the request,
   and one `Died { target, position, source }` for each death. Consumers run here. `position` is
   the position of the target when the hit that kills it applies (DMG-DTH-002). The hit request
   holds it, and the caller of the push function gives it (RFD 58, section "The write queue"). A
   consumer in more than one report set reads through one `MessageCursor` of its crate.

Each apply point of `PendingHits` in the tick has its own filter set: `PacketFilter`, `Filter` and
`PlayerFilter`. The own hits of the base entity tick of a player, for example the drowning hit, go
only through `PlayerFilter`. A system that must see each hit is in all three sets. The filter sets take
a mutable queue, not an observer: the order is stable, each set gives one batch, and no dispatch runs
for each hit.

The attack writes the sweep hits of ATK-SWP-002 together with its primary hit, and `PacketFilter`
sees them as other requests. `PendingHits::push` returns the `HitKey` of the hit.
`PendingHits::push_follow_up` takes that key, so each sweep hit names its primary hit in the field
`follows`. It returns `None` and adds nothing when the key names no primary hit of the list. `apply_hits` applies the primary hit first. When it is accepted, `apply_hits` then applies
its sweep hits, in the order of PHY-CMP-015 (ATK-ORD-003). It drops the sweep hits of a primary hit
that a filter removes or that the target rejects. `Damaged` holds the `HitKey` of its hit. The attack
plugin finds the knockback of a hit by that key.

Each of the three counters has one function: the decrease of `damage_cooldown`, the decrease of
`hurt_time`, and the advance of `death_time`. Three systems call them. `HurtTimerCountPlugin` owns
the three systems, the timer work list and the gates of their sets. `HealthPlugin` adds it on the
server, and `ClientPlayerPlugin` adds it on the client. Each plugin adds it only when the app does
not have it, so an app counts each tick one time. On the client, the own player has no engine
`Player` component, so `count_timers` counts it in `HealthSet::Count`.

- `count_timers` counts for an entity that is not a player. It runs in `HealthSet::Count` of
  `TickSet::Decide`, before the AI and the motion pass. It is the base entity tick of
  that entity (DMG-HIT-006, DMG-DTH-003). It skips an entity with `MotionHold`.
- A player counts in two parts of each server tick (DMG-PLR-002). The own hits of the player apply
  between the two parts. `HealthSet::PlayerTick` runs in `TickSet::WorldWrite`, between
  `DamageSet::Apply` and `DamageSet::Report`. It holds these sets, in this order:
  1. `HealthSet::PlayerCooldown`: `cool_players` decreases the `damage_cooldown`.
  2. `DamageSet::PlayerCollect`, `DamageSet::PlayerFilter` and `DamageSet::PlayerApply`: the hits
     of the base entity tick of a player, for example the drowning hit.
  3. `HealthSet::PlayerCount`: `count_player_timers` decreases the `hurt_time` and advances the
     `death_time`. The effect tick of a player follows this set, inside `HealthSet::PlayerTick`.
- In `DamageSet::Report`, the readers of `Damaged` and `Died` see the hits of both runs.
  `PlayerDeathSet::Describe` follows this set. A reader never names one run of the hits.
- The commands of both runs apply one time, before `HealthSet::PlayerCount`. `DamageSet::Report` then
  sees `Dying` of each death. A system between `DamageSet::Apply` and `HealthSet::PlayerCount` tests
  `Health::has_health`, because `Dying` is not there yet.
- `PlayerDropSet` follows `DamageSet::Report`. There the open menu of a dead player closes and gives
  its items back. Then the inventory drops. A system that must run after these drops orders itself
  after `PlayerDropSet` in `TickSet::WorldWrite`, not in `DamageSet::Report`.
- `PlayerDeathSet::Notify` sends `player_combat_kill`. It follows the close of the menu (PLD-DTH-008)
  and runs before `PlayerDeathSet::Respawn`. Thus the client always gets this packet before `respawn`,
  and `respawn` closes the death screen.
- `PlayerDeathSet::Respawn` follows `PlayerDropSet`. There a `RespawnRequest` applies. It triggers
  `LifeReset`, where the engine resets the values of the old life, and then `Revived`. Thus a plugin
  can write the request in `DamageSet::Report` of the tick of the death: the old inventory drops
  first, and the items that an observer of `Revived` gives stay with the player.
- `LifeReset` resets the health in place and drops each `HealthRequest` of the old life. It also removes
  `HurtBy`. A health that an observer of `Revived` writes thus stays, through `HealthWriter` and
  through a `HealthRequest`.
- The place of a respawn is `RespawnRequest.transform`. It applies after `Revived`, so a placement
  that an observer of `Revived` requests does not stay.
- A hit that a source pushes after the last apply of the tick of the death belongs to the old life.
  `LifeReset` removes it from `PendingHits` (PLD-RST-002). A hit that an observer of `Revived` pushes
  applies in the next tick. When the respawn changes the dimension, this hit does not follow the player.
- A game mode that a system of `DamageSet::Report` changes applies before the drops. A
  spectator keeps the inventory (PLD-DRP-006). To drop the inventory first, change the game mode in an
  observer of `Revived`.
- The stacks on the cursor and in the crafting grid are not part of the inventory. They drop in each
  game mode, also with `keep_inventory`. When a menu other than the inventory menu is open, it closes
  at the death and the cursor stack drops then (PLD-DTH-008). All other stacks of the cursor and the
  grid drop when the corpse is removed, at the respawn, or when the dead player leaves (PLD-DRP-005).
- `HealthSet::Requests` follows `PlayerDeathSet::Respawn`. There `apply_health_requests` applies the
  requests of the observers of `Revived`.

Each system visits only its part of a work list, not the population. The list holds the entities
with a timer above 0 or with `Dying`. The apply of a hit, `apply_health_requests` and the hook
on `HurtTimers` add an entity to the list. The list stays sorted and without duplicates across
ticks. Before they count, the count systems sort only the entries added since the last count and
merge them into the list.

Two gates stop the counters. `tick_runs_normally` is the gate of the tick command: it is false in
a frozen tick. `GameTickSystems` is the gate of the pause of an integrated server. In a frozen
tick, a player counts in both places, because the player sets have no freeze gate. An entity
that does not tick keeps its counters, because `HealthSet::Count` has the freeze gate
(CMD-TICK-012). All count sets are in `GameTickSystems`, so no entity counts while the game
is paused.
`DamageSet::Report` is not in `GameTickSystems`. A command can kill a player in a pause, and the
readers of that death must see it. Each system of the set runs only when its message is present.
RFD 58 states the systems and their sets.

Rules:

- Two apply points exist in each tick for the hits of other entities: `PacketApply` and `Apply`.
  The hits of the client packets of a tick apply in `PacketApply`, in the order of the packets,
  before the motion pass. A hit of the pass applies in `Apply`, in the same tick.
- A hit of a command applies in the run of `CommandSettle` after that command, before the next
  command (DMG-ORD-004). A command writes its hit with `CommandHits::push` to its own hit list, and that run
  applies only this list. The run starts when the outbox of a command had an effect, and it names no damage type.
- A `kill` of a player in another dimension goes to that dimension as `PlayerOrder::Hit`. That
  dimension pushes the hit to `PendingHits`, and it applies in the next `PacketApply`
  (`docs/spec/command-execute.md`, CMD-EX-072).
- The handlers of the client packets run in the order of PHY-ORD-018. A handler of one packet kind
  must not run for all packets of that kind before the packets of another kind.
- Every hit source writes a request to a hit list. A command writes to `CommandHits` for a target in its
  own dimension. Each other
  source, also a hit of the base entity tick, writes to `PendingHits`. No source calls `hurt`
  directly.
- The hits of the base entity tick are the exception to the two apply points. The hits of a player
  apply in `DamageSet::PlayerApply`. DMG-ORD-002 applies the hits
  of another entity at their step. `mcrs` does not: these hits go to `PendingHits` in
  `DamageSet::Collect`, so `Filter` sees them and `Apply` applies them, after the motion pass.
- `FireDamagePlugin` owns the hits of burning, fire and lava. The resource `BlockContacts` is the
  request for the block contacts. Without it, no pass collects them. The motion pass gives the
  contacts of a mob. `touch_player_blocks` gives the contacts of a player, from the path that
  `AcceptedPath` keeps. The fluid contact of a path is in `FluidContact`. For a player, the handler
  of a move packet writes it. The plugin runs before `DamageSet::CollectCrowds`. For a player,
  `burn_players` runs before the air supply and `touch_players` runs after it (ENV-ORD-001).
- The component `FireTicks` holds the fire ticks. Each player has it. A mob gets it when it starts
  to burn, and can keep it for one tick after the fire goes out. Thus `FireTicks::is_burning()` is
  the test for a burning entity, not the presence of the component. `OnFire` is derived from it after the burning hit. A plugin cancels or changes an ignition
  through the event `Ignition`.
- A hit builds its `Defence` from the attributes at the time of the hit. The hit comes before
  the effect tick of its step (ENV-ORD-001, EFX-TCK-001), so no later change of the same tick
  reaches it in the reference either.
- The order of the queue does not depend on the thread order or on the spawn order.
- A death removes nothing by itself. The motion pass appends the removal of an entity that is not a
  player when its death time is 20 or more, before its step. The drain of the pass despawns the
  removed entities in key order (DMG-DTH-003; RFD 58, section "The health and the
  timers"). No other plugin removes a dead mob. A dead player keeps its entity and its connection.
  When its death time reaches 20, the server removes it from its viewers, also in a frozen game
  (PLD-DTH-002, CMD-TICK-012). It respawns only from a `RespawnRequest`.
- A respawn starts only from a `RespawnRequest`. The engine never writes one.
- The owner of a player gets the health packet when the health, the food level or the state "the
  saturation is 0" changes (DMG-NET-005), on players only. Viewers get
  the damage event from `Damaged` through the tile events, encoded once.
- Knockback is a velocity packet for a player and an entity write for a mob. `apply_hits` writes
  no velocity. The server does not track when a player applied its knockback yet (#93).

## 5. Use cases

| User | How the design serves it |
|------|--------------------------|
| PvP minigame | A system in `DamageSet::PacketFilter` removes lobby hits and friendly fire. The kill feed reads `Died` with `Cause`. It omits the death screen plugin and the respawn plugin, and writes `RespawnRequest` in `DamageSet::Report`. An observer of `Revived` gives the kit or sets spectator mode. |
| Creative or build server | It adds no environment damage plugin. `/kill` still writes a `DamageRequest`. |
| RPG server | A data pack adds damage types. Damage indicators and lifesteal read `HitReport` in `Damaged`. |
| Headless bot | It reads `Health` and `Dying` on its own player. The damage event packet gives the `Cause`. |
| Anticheat or proxy | It reads `DamageRequest` in `PacketFilter`: the reach (#95), the attack rate, the `Cause`. |
| Online map or statistics | It reads `Died` in `DamageSet::Report`: the `DamageSource` and the position. |
| Balance calculator | It calls `hurt` in a loop with a `Defence` value. No Bevy. |
| Bedrock edge (#655) | `HurtRules` holds the differences. |

## 6. Open points

- The reach check of the player attack uses the baseline. Reach against what the client saw is
  #95; `docs/lag-compensation.md` states the scheme and its open points.
- The hits of a client packet apply after the last packet of the tick, not before the next packet
  (ATK-DEV-006). The apply for each packet waits for the rework of the command and packet phase
  (#1099, #1101).
- The save of `Health`, `HurtTimers` and `Dying` of a player goes through the persisted registry
  (#159). The load calls `spawn_health` with the values of the save. No rule states the save of a
  mob. The codec of the health stays in the save plugin of the player, because a persisted form
  maps one component and the save holds three (RFD 58, open question 11). The forms of
  `Attributes` are in `mcrs_minecraft_engine_mob_attributes`, and the save plugin registers them
  before the codec of the health.
- Fire does not yet go out in rain (ENV-FIR-007 step 2). A cauldron does not yet lose a level when
  a burning entity touches it. A contact with fire or lava and an ignition do not yet set the frozen
  ticks to 0 (ENV-FRZ-006).
