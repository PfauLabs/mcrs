# RFD 65: Status effects, one component for the server and the client

- Authors: andreypfau
- State: published
- Labels: effects, ecs, architecture

This RFD records the smallest design that keeps status effects on an entity. The server adds,
merges, ticks and removes effects, and the command `effect` drives them. The client holds the
effects of the camera entity, so that the fog and the sky can read blindness, darkness, night
vision and fire resistance. The rules are in `docs/spec/status-effects.md`,
`docs/spec/command-effect.md` and `docs/spec/client-effects.md`.

## Problem

- The player file keeps `active_effects` as strings inside `PlayerFileState`. No system adds,
  ticks or removes an effect. The swing reads the strings and filters the duration by hand.
- The fog needs the effects of the camera entity on the client. No packet of an effect reaches a
  client component.
- `PlayerFileState` mirrors the save file. An effect that lives in it is a fact with no owner
  and no change detection.

## Decision

### One value type and one kernel without Bevy

A new rules crate, `mcrs_minecraft_mob_effect`, is `no_std` with `alloc`. It holds:

- `Effect`: the kind (`MobEffect` of `mcrs_minecraft_mob_effect_key`), the amplifier, the
  duration (a tick count or infinite), the three flags and an optional boxed hidden effect.
- `ActiveEffects`: at most one `Effect` of each kind, in a small vector sorted by kind. With the
  feature `bevy` it is a `Component`. That feature adds no system.
- Pure functions for EFX-ADD-001, EFX-ADD-002, EFX-TCK-002 and EFX-REM-001. Each function writes
  its outcome as data (`EffectChange`: added, updated, removed) into a buffer that the caller
  owns. No function sends a packet.
- The saved form of EFX-SAV-001.

The type is the truth on both sides. The server writes it from the kernel. The client writes it
from the packets `update_mob_effect` and `remove_mob_effect`. The client never holds a hidden
effect, because no packet carries one.

### The server: one engine plugin

A new engine crate, `mcrs_minecraft_engine_mob_effect`, runs in each dimension world:

- The command `EffectEdit { target, action }` is the public plugin point. The action adds one
  effect, removes one kind or clears all effects. A server command, an item or a user plugin queues it
  with `Commands::queue`.
- When the edit applies, it first triggers the entity event `EffectEditReview` one time. An observer
  can change `action` or set `cancelled`. The observers of one event have no order, so the edit reads
  the result after all of them ran. Then it calls the kernel and writes `EffectChanged` for each
  outcome. No edit waits for a later system, so an edit has no call point in the tick.
- `tick_effects` runs once in each entity tick for each entity with `ActiveEffects`.
- `ActiveEffects` exists only while an entity has at least one effect. The tick then visits
  only the entities that have effects. An add inserts the component, and the last removal
  removes it.
- `send_effect_packets` reads `EffectChanged` and sends EFX-NET-002 to EFX-NET-004 to the
  owner of the entity. It sends an added or an updated effect only when the entity still has that
  effect, so the client never shows an effect that a respawn removed in the same tick.
- An `EffectEdit` that applies before a respawn belongs to the old life, and `LifeReset` removes its
  effect. To give an effect at a respawn, queue the `EffectEdit` in an observer of `Revived`. This
  event comes after `LifeReset`, so the effect stays, also when the respawn changes the dimension.
  RFD 58 states the two events.
- The persistence registry keeps `ActiveEffects` under the key `active_effects`. The same
  registration carries the effects through a dimension change. A system sends EFX-NET-007 on
  join, on respawn and on a dimension change.
- `PlayerFileState` loses the field `active_effects`. The swing reads `ActiveEffects`.

The command `effect` lives in `mcrs_minecraft_vanilla_command`. It queues `EffectEdit` through
`EffectQueue`, as the command `gamemode` writes `SetGameMode`.

### The client

A client engine crate applies the two packets to `ActiveEffects` of the entity with that
network id: the local player, or the vehicle that it rides. It clears the component on login,
respawn and disconnect. The fade of blindness and darkness and the strength of night vision are
client-only state, in a separate component next to `ActiveEffects`. The fog reads the
`ActiveEffects` of the camera entity and that component, and passes plain numbers into
`FogInputs`.

## Out of scope

- The action of each effect (section 6 of `status-effects.md`) and the attribute modifiers
  (section 7).
- The entity data that shows effects to other players (EFX-NET-005) and the effects of a
  vehicle on the server side (EFX-NET-006).
- Potions, beacons, milk and other sources of effects.
- The client rendering of effects: HUD icons, particles and the screen overlays.

Each of these adds a reader of `ActiveEffects` or a source of `EffectEdit`. None changes the
shape above.

## Accepted differences

- The command `effect` predicts its result from the state at the start of the tick. When two
  effect commands run in one tick, the second command sees the state before the first edit
  applies. The commands `attribute` and `gamemode` show the same difference.

## Rejected options

- **`EffectEdit` as a message that a system applies later.** The first version did this. An edit for
  the old life could wait until after the respawn and reach the new life. An edit for the new life could
  wait in a world that the player had left. A second apply pass after the respawn does not remove the
  first defect, because a queue does not know which life an edit belongs to.
- **`EffectEdit` as an event that an observer applies.** Observers have no order, so a plugin could not
  cancel an edit.
- **Keep the effects in `PlayerFileState`.** It mixes the save file with live state, and only
  players have it. A mob gets effects too.
- **One component per effect kind.** Each add and each expiry moves the entity to another
  archetype, and the merge rules span all kinds.
- **A separate client type that a system copies into a shared component.** The root
  `CLAUDE.md` calls that a defect. The client writes the shared component.
- **The tick over all living entities.** The work then follows the population, not the
  entities that have effects.
