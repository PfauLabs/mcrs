# RFD 77: Projectiles

- Authors: dsudomoin
- State: prediscussion
- Labels: engine, entity, library

This RFD proposes how a projectile flies, hits and tells who hit what. Read it before you add a thrown
item, a bow or a turret. It implements the flight and the arrow hit of `docs/spec/projectiles.md` and
the rules of its section 9. The author of the change is an outside contributor, and each choice here is
a proposal.

## Problem

Nothing in the server flies along a line and hits. The motion pass moves an item or a falling block
with its box and stops at blocks. It does not test bodies, and an owner or a hit has no place in it.

## What is known

The first four rows were read in the code at `f8fb518ba`.

| Fact | Where |
|---|---|
| The motion pass skips a body whose type has no motion row, and an arrow has none | `motion_row.rs` |
| The grid of the bodies holds each living mob and each player, and it is rebuilt before the steps of a tick | `body_grid_rebuild.rs` |
| The replication sends each entity with `Body` and `Appearance` | `assign_ids.rs`, `publish_motion.rs` |
| A change of an entity data value reaches the viewers only for a still body | `publish_entity_data.rs` |
| Recordings of the server 26.4 confirm the flight, the bounce and the arrow in a block, and parts of the hit test and of the damage. The launch with a bow, the pickup and the save have no recording | `projectiles.md` |

## Proposal

**Three crates.** `mcrs_minecraft_projectile` holds the rules without Bevy: the order of the move and the
forces, the rotation, the margin and the test of one box. `mcrs_minecraft_engine_projectile` flies the
projectiles of a dimension world and has no vanilla effect. `mcrs_minecraft_vanilla_arrow` observes the
hit event for the damage and the arrow in a block. The profile "Minigame server" of RFD 51 takes the
engine crate without the vanilla crate, and the profile "Kernel caller" takes the rules alone.

**A projectile is a bundle, as a still body is (RFD 67).** The plugin spawns the kind, the bundle
`projectile_body` and its own marker, and it keeps the `Entity`. `LaunchedBy` is a Bevy relationship, so
`despawn_related::<Launched>` on the owner removes all its projectiles, and an owner that is gone
leaves no stale entity. The projectile copies the key of the owner and whether it is a player at the launch,
so a hit names its author after the owner has left.

**One system flies all projectiles in parallel.** Each one writes only itself. It clips the segment of
the tick at the first block, and then it tests the rows of the body grid along the rest. The segment
covers the whole move, so no speed skips a body. A serial system sorts the hits by the key of the
projectile and triggers the events.

**The hit has a check, a claim and a report**, as RFD 76 (pull request 1526) proposes for each action that a
plugin can stop or take over. An observer of the check can only deny, and one denial wins in each order of the plugins. The projectile
then flies on through that body in the same tick, so a team mate in the line of fire costs a shot nothing. The first
observer that claims acts in place of the vanilla effect, which acts on an open hit only. A hit on a block has no
check: a projectile that ignores a wall has no next point to go to. The projectile stops at each hit that
nobody denied. The one who acts on the hit removes it or calls `resume` with the velocity to fly on with. The
projectile remembers each body that it struck, not only the last one: two mobs that touch would take turns
otherwise.

**The flight is a plugin of its own.** `ProjectilePlugin` is a host plugin that adds a private half to each
dimension world. It is a member of the server group beside the vanilla arrow, so a server without the vanilla
arrow keeps the flight.

**`Body::step` and `Orientation::step` become public.** Two crates now move bodies, each with its own
entities. A `BodyRequest` for each projectile and tick is the other option. It copies each step through
one serial queue.

## Options not taken

- **A category of the motion pass.** The pass resolves a box against blocks and has no owner, no target
  and no rows of other bodies for an entity that is not living.
- **A hit as a message.** A reader in a later set cannot stop the vanilla effect without an order between
  two plugins.
- **A claim that also refuses.** A plugin that protects a team mate would race with the plugin that owns the shot, and
  it would have to decide what a foreign projectile does next.
- **An engine that removes the projectile after each hit.** The bounce of a rejected arrow
  (PRJ-ENT-005) and an arrow in a block need the entity.

## Open questions

1. A body without a gait, such as a static NPC of `still_body`, is not in the body grid, so a projectile
   passes it. Does the grid take a still body that opts in? The rows of the grid also drive the push of the
   crowd, the collision of the moving mobs and their targets, so each of these readers needs an answer for
   a body that nothing moves.
2. The client of mcrs replays an arrow from its packets. The vanilla client simulates it. Does the mcrs
   client use the same flight kernel?
