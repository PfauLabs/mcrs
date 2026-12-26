# Pets

A server with one plugin that gives goals to single mobs. It runs in offline mode on a flat
world, so a vanilla client of the same version can join.

Every player is an operator, so that you can run commands such as `/damage`. Do not let this
example face the internet.

```sh
cargo run -p mcrs_minecraft_pets -- 25565
```

Three pigs stand in front of the spawn point:

- **Pet** follows the nearest player when that player is more than 4 blocks away. The plugin
  adds a goal of its own to this pig.
- **Stays** does not stroll, but it still looks at players. The plugin removes one goal of this
  pig.
- **Ordinary** is a pig with no change, to compare.

Walk away to see the difference. To see that a panic is more important than the pet goal, run
`/damage @e[type=minecraft:pig,sort=nearest,limit=1] 1 minecraft:cactus`.

`src/pets_plugin.rs` does these steps:

- spawns each pig from a bundle;
- registers a goal with `add_mob_goal`, so that each mob with the component `Pet` gets it;
- writes the wish of the goal with `MobGoals::want`;
- gives a path order with `MobGoals::go` and reads its result with `Navigation::progress`;
- removes a goal of the mind with `remove_goal`.

The goals of one mob have priorities: a smaller number wins. The panic of a pig has 1, the pet
goal has 3 and the stroll has 6.
