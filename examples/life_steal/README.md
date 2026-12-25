# Life steal

A server with one plugin that adds an enchantment. It runs in offline mode on a flat world, so a
vanilla client of the same version can join.

Every player is an operator, so that you can run `/summon` and `/damage`. Do not let this example
face the internet.

```sh
cargo run -p mcrs_minecraft_life_steal -- 25565
```

## In the game

This server cannot give you the enchanted items yet. It has no `/give` or `/enchant`, and its
`/summon` does not read enchantments on an item. You can join and hit mobs, but the plugin does
nothing until a weapon carries `life_steal:life_steal`.

With such a weapon, each hit on a living target gives the attacker a part of the dealt damage as
health. Against a player in Thorns armour, Thorns still damages the attacker, but its own wear of
the armour does not occur.

`src/life_steal_plugin.rs` shows:

- an enchantment that the plugin adds to the registry from a definition in the binary, with empty
  `effects`. The server sends it to the client with the other enchantments;
- a system that reads `Damaged`, takes the attacker and the weapon from the origin of the hit, and
  heals the attacker with a `HealthRequest`;
- a system in `EnchantmentSet::Filter` that removes an action of an enchantment after an attack
  from `PendingActions`.
