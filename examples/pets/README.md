# Pets

A server with one plugin that gives goals to single mobs. It runs in offline mode on a flat
world, so a vanilla client of the same version can join.

Every player is an operator, so that you can run commands such as `/damage`. Do not let this
example face the internet.

```sh
cargo run -p mcrs_minecraft_pets -- 25565
```

Four pigs stand in front of the spawn point:

- **Pet** follows the nearest player when that player is more than 4 blocks away. The plugin
  adds a goal of its own to this pig.
- **Stays** does not stroll, but it still looks at players. The plugin removes one goal of this
  pig. Each 200 ticks a second plugin turns the AI of this pig off or on again. At the normal
  tick rate, 200 ticks are 10 seconds.
- **Ordinary** is a pig with no change, to compare.
- **Unafraid** has a mind of the plugin. The mind uses the idle goals of the vanilla mobs and
  has no panic.

**Pet** also watches for zombies. Run `/summon minecraft:zombie ~ ~ ~` near it. When it sees a
zombie that has no attack target of its own, it takes the zombie as its attack target. While it
holds the zombie, it alerts the other pigs at each search. When it loses the zombie, the server clears that target. A target that another
writer set stays. A pig has no attack. The goal `pets:watch_zombies` runs in the debug screen of the
goals while the pig watches a zombie. The screen does not show which zombie that is.

Walk away to see the difference. To see that a panic is more important than the pet goal, run
`/damage @e[type=minecraft:pig,sort=nearest,limit=1] 1 minecraft:cactus`.

`src/pets_plugin.rs` and `src/unafraid_mind.rs` do these steps:

- registers a goal with `add_mob_goal`, so that each mob with the component `Pet` gets it;
- writes the wish of the goal with `MobGoals::want`;
- gives a path order with `MobGoals::go` and reads its result with `Navigation::progress`;
- removes a goal of the mind with `remove_goal`;
- gives one pig its own mind with `set_mind`, built from `IdleGoals` and `IDLE_RESET_RANGE`;
- searches each 10th tick for the nearest valid target with `MobTargets::nearest`;
- holds an attack target with `MobGoals::want_target` and raises an alert with `TargetAlert`.

No mob walks to a block more than 16 blocks from the spawn point. `src/pasture_plugin.rs` changes
such an order in `PathOrderRequest`, and the mob walks to the spawn point.

`src/nap_plugin.rs` turns the AI of a mob off with an insert of `NoAi(true)` and on with `NoAi(false)`.

`src/scout_plugin.rs` asks for each mob that can walk whether it has a way to the spawn point. It
sends a `PathQuery` and logs the `PathAnswer`. No mob moves for this.

The goals of one mob have priorities: a smaller number wins. The panic of a pig has 1, the pet
goal has 3 and the stroll has 6.
The zombie watch is in the list of target goals, so it does not compete with these goals.
