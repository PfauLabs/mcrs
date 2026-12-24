# Health names

A server with one plugin that changes mobs which move. It runs in offline mode on a flat world, so
a vanilla client of the same version can join.

Every player is an operator, so that you can run commands such as `/summon`. Do not let this
example face the internet.

```sh
cargo run -p mcrs_minecraft_health_names -- 25565
```

Run `/summon minecraft:pig` a few times, then `/gamemode survival` and hit the pigs. Each pig shows its
health as its name, and a sweep attack does half of its damage to the other pigs.

`src/health_names_plugin.rs` inserts `CustomName` into a mob for each new value. It changes the amount
of a hit with `PendingHits::map_amounts` in a filter set of the damage plugin. The name follows hits only:
the example does not see a health that another plugin sets or heals.

`CustomName` is the name of the mob for the whole server, not only the text above it. The selector
`@e[name=...]`, the replies of commands and the death messages show the health too. The example names
mobs only: `CustomName` does nothing on a player yet.
