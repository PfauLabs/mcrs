# Life steal

A server with one plugin that adds an enchantment. It runs in offline mode on a flat world, so a
vanilla client of the same version can join.

Every player is an operator, so that you can run `/summon` and `/damage`. Do not let this example
face the internet.

```sh
cargo run -p mcrs_minecraft_life_steal -- 25565
```

## In the game

1. Run `/lifesteal`. You get a sword with Life Steal III and a chestplate with Thorns III.
2. Run `/summon cow`, then `/damage @s 10` to lose some health.
3. Hit the cow with the sword. You get back 60 % of the damage that the cow takes, up to your full
   health.
4. With a second player, let one wear the chestplate and the other hit. Thorns still damages the
   attacker at times, but the chestplate loses no durability for it.

`src/life_steal_plugin.rs` shows:

- an enchantment that the plugin adds to the registry from a definition in the binary, with empty
  `effects`. The server sends it to the client with the other enchantments;
- a system that reads `Damaged`, takes the attacker and the weapon from the origin of the hit, and
  heals the attacker with a `HealthRequest`;
- a system in `EnchantmentSet::Filter` that removes an action of an enchantment after an attack
  from `PendingActions`.

`src/kit_command.rs` shows a command that makes a stack with an enchantment and puts it into the
inventory of the player.
