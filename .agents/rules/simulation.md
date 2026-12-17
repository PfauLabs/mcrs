---
paths:
  - "crates/**/mcrs_engine_*/**"
  - "crates/**/mcrs_minecraft_engine*/**"
  - "crates/rules/world/mcrs_minecraft_random_tick/**"
  - "crates/rules/world/mcrs_minecraft_simulation/**"
  - "crates/rules/world/mcrs_minecraft_simulation_queue/**"
  - "crates/rules/physics/**"
  - "crates/rules/mob/mcrs_minecraft_mob_ai/**"
  - "crates/vanilla/world/mcrs_minecraft_vanilla_mob_ai/**"
  - "crates/rules/mob/mcrs_minecraft_goals/**"
  - "crates/rules/mob/mcrs_minecraft_mob_control/**"
  - "crates/rules/mob/mcrs_minecraft_mob_view/**"
  - "crates/engine/entity/mcrs_minecraft_replication/**"
  - "crates/engine/entity/mcrs_minecraft_replication_codec/**"
  - "crates/rules/world/mcrs_minecraft_light_engine/**"
  - "crates/vanilla/world/mcrs_minecraft_vanilla_light/**"
  - "crates/rules/entity/mcrs_minecraft_move_predict/**"
  - "crates/network/mcrs_minecraft_move_validate/**"
  - "crates/vanilla/server/mcrs_minecraft_server/**"
---

# Simulation: determinism, shards, dimensions

## Dimension sub-apps

`WorldClocks` reaches dimension systems as a field of `DimInput`.

## Determinism

`docs/minecraft-bevy-sharding-architecture.md` is the one home of the compatibility levels
(section 2) and of determinism (section 18). Simulation schedules are tested with ambiguity
detection set to error.

## Ticks and budgets

- **Generation and light results apply at the start of a tick, never between ticks.** Applying
  them at a wall-clock moment makes the starting world depend on thread timing.
- **Syncing an unchanged inventory costs at most 3 us per player.** The sync compares slots in
  place and builds a stack value only to send it.
