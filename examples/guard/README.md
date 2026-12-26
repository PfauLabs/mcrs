# Guard

A server with one plugin that owns a mob. The mob has an AI that the plugin gives it, and the
vanilla mob AI is off. The server runs in offline mode on a flat world, so a vanilla client of
the same version can join.

```sh
cargo run -p mcrs_minecraft_guard -- 25565
```

The player joins at the spawn point and sees an iron golem that turns its head to the nearest
player.

`src/guard_plugin.rs` spawns the golem from a bundle, gets its `Entity` at once, and adds an AI
for the iron golem with `MobAiPlugin` and one goal of the vanilla AI. Each dimension world gets
its own guard.

An observer of `Mob` despawns each iron golem that is not a guard. This cancels the spawn before
a viewer sees the golem.
