# RFD 82: How the effects of an enchantment act

- Authors: andreypfau
- State: published
- Labels: enchantment, damage, rules, plugin, architecture

This RFD states where the effects of an enchantment are evaluated, where their results enter the
damage of a hit, and how a plugin changes them. `docs/spec/enchantment-effects.md` states the
behaviour. Read this RFD before you add a point of play, or a plugin point for enchantments.

## Terms

- **Effect component**: one key of the field `effects` of an enchantment, for example `damage`.
- **Point of play**: a place in the game where one effect component acts, for example the damage of
  an item.
- **Fold**: the loop over the enchantments of a stack and over the conditional effects of each one.

## Problem

An enchantment has 31 effect components. Each one has its own input, its own conditions and its own
place in the tick. Without one design, each consumer writes its own loop, tests the conditions in
its own way, and forgets a rule of the slots.

The damage of a hit adds a second problem. The damage applies at four points of the tick, and
`/damage` also has a preview of the result. A step that lives at only one of these points makes the
preview and the hit disagree.

## What is known

These facts were read in this repository.

- The damage cooldown compares the amount of a hit with the last amount, before the reductions.
- `hurt` reads the defence of the victim only for a hit that it accepts.
- `Defences` of `mcrs_minecraft_engine_damage` gives the defence at each point where the damage
  applies, and in the preview of `/damage`.
- Three plugins test for `DamagePlugin` and add it when it is absent.
- The requirements of `damage_protection` and of `damage` in the vanilla data pack read only the tags
  of the damage source and the types of the entities.

## Determination

The maintainer accepted these points on 2026-12-25.

1. **One kernel.** `mcrs_minecraft_enchantment_effects` holds the evaluation and has no Bevy. It has
   one public function for each point of play. The function fixes its effect component and the
   context of its conditions. The fold is private.
2. **The stack is the truth.** Each caller reads the equipment at the moment of use. No component and
   no table copies the levels of the worn enchantments.
3. **The bonus of a weapon enters the amount before the hit goes into the queue.** The cooldown then
   compares the correct amount.
4. **The protection enters `Defences`,** inside the lazy defence. Each hit and each preview gets it
   from the same code, and a rejected hit costs nothing.
5. **A condition that the point of play cannot answer is not false.** Such an effect is not baked,
   and the server logs it one time at the start. A silent false is wrong, because `inverted` makes it
   true.
6. **The draws come from a stream** of the entity, the tick and the number of the event. They do not
   come from the random source that the dimension shares.
7. **A plugin does not get a hook inside the kernel.** It changes a hit in the filter sets of the
   damage. A new behaviour is an enchantment of a data pack with empty `effects`, and a system of the
   plugin that looks for it.
8. **Each hit states its origin.** `HitOrigin` is `Attack` with the attacker and the stack of the
   weapon, `Reaction`, or `Other`. It is a necessary argument, so no producer of a hit can forget it.
   The weapon is the one of the moment of the attack, also when the player changes the slot later in
   the tick. Only an attack triggers `post_attack`. Thus an answer never causes an answer.
9. **The actions of `post_attack` go through one queue.** One system reads `Damaged` and fills
   `PendingActions`. A plugin changes or removes an action in `EnchantmentSet::Filter`. One serial
   system then runs the actions. All of this occurs before the hits of the tick are collected, so the
   answer to the attack of a player applies in the same tick.
10. **An action without a system is named one time at the start.** Damage, wear and status effects act.
    Fire, explosions, lightning and sounds wait for their subsystems.

## Rejected options

- **A key type for each effect component**, with one generic query. It adds 31 types. A function for
  each point of play prevents the same error, a component with the wrong context.
- **A component on the player with the levels of the worn enchantments.** It copies the stacks, and it
  needs an update at each change of a slot. No measurement shows that the fold is too slow.
- **A list of named damage steps** that plugins extend. The game has two sources of steps here, and
  both are constant.
- **A generic parameter on `DamagePlugin` for the protection.** Three plugins add the plugin. With two
  different parameters, the systems register two times.
- **The protection computed when the hit enters the queue.** It misses the hits of `/damage`, and it
  can be old when the hit applies.
- **One reader of `Damaged` at each point where the damage applies.** Each reader has its own cursor, so
  one hit gets several answers.
- **`run_function` as the hook for plugins.** It changes the meaning of vanilla data.

## Consequences

- `mcrs_minecraft_engine_damage` depends on the crates of slots, stacks and enchantments.
- A plugin cannot change only the protection. It changes the hit.
- An enchantment of a data pack whose protection depends on the weather, the place or the state of an
  entity does not protect. The server names it in the log.
- The equipment of the victim is read when the hits of the tick are reported, and not at the attack. A
  change of the equipment later in the same tick counts. The protection does the same.
- The answer gives no knockback and no exhaustion yet, although ENCH-ACT-002 states both. Only the
  attack of a player gives them now. They come with the knockback and the exhaustion of all damage.
- The answers to the hits of a sweep apply after all its hits, and not between them.
- With a `random_chance` in the requirements of a protection, the preview of `/damage` and the hit can
  differ, because each takes its own draw.
