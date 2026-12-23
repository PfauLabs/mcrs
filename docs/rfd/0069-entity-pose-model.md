# RFD 69: The entity pose model

- Authors: andreypfau
- State: discussion
- Labels: rendering, entities, animation, rules

This RFD states how an entity gets its pose, and who computes it. Read this RFD before you add a
source of animation, a state of an animation, or a second place that computes a pose. The
specification `docs/spec/entity-animation.md` states the behaviour. The code is the source of truth
for the fields of each type.

The maintainer made the determinations in section "Decision". The rest is a proposal of the
author, and the maintainer can override each detail.

## Terms

- **Pose**: the local transform of each bone of one entity in one frame.
- **Clip**: one animation of the Bedrock animation format.
- **Controller**: a state machine of the Bedrock format. Each state plays clips and controllers.
- **Property**: a named value that the host declares and sets for an entity. A pack reads it
  through `query.property`.
- **Executor**: a program that computes the pose from the clips and the inputs.
- **Host bone**: a bone whose transform the host sets, and not a clip.
- **Locator**: a named point of a bone, for example the muzzle of a gun.

## Problem

1. **The host had no data path into a pack.** A vehicle has a turret angle, a gun angle and a
   recoil. The engine knew only the queries of the game. A mod had to compute bone matrices in Rust.
2. **Animation controllers did not play.** 87 of the 180 entity files of the vanilla pack name one.
3. **The CPU could not read a pose.** A host that needs the muzzle of a gun had to compute the
   chain of bones a second time.
4. **The model crates were in the rendering layer.** They have no Bevy and no wgpu, and a server
   needs them for a hit test. A server cannot depend on the rendering layer.

## Decision

1. **The Bedrock format is the one language of animation.** The game and a mod use the same
   format, the same compiler and the same executors. A mod gives numbers through properties. The
   pack turns the numbers into motion.
2. **One order of the pose.** The order is the rest pose, the clips, the host bones, the hierarchy,
   the locators. No source of motion has a second place in this order.
3. **Two executors, one result.** The GPU executor is the default. The CPU executor is for a model
   that the GPU cannot pose, and for a query of one bone or one locator. A test compares the two.
4. **The state of a controller is on the CPU.** A transition is an expression with writes to
   variables, and it needs the state of the previous frame. The GPU gets the weights and the times
   of the clips, and the factor of the cross-fade, as inputs.
5. **A cross-fade blends two poses, not two weights.** The states blend after the evaluation of
   each state. For most fades this is equal to a weighted sum of the clips, and the pose program
   uses the sum. `EANIM-CTRL-008` states the condition.
6. **The model, geometry and animation crates are in the rules layer.** They have no Bevy by
   default. The feature `bevy` of the animation crate adds derives only.
7. **The original Bedrock files are the source of a mob.** The client draws the frog, the pig, the
   player and the warden from the files of Mojang, with no edit. No step converts or corrects a
   file. When a file draws a wrong picture, the defect is in the engine or in an input of the host.
   Thus a mob looks and moves as in the Bedrock edition, not as in the Java edition.
8. **The host gives inputs, and the game replaces resources.** The inputs are queries, variables
   and properties. The game replaces the texture or the geometry of one short name of a client
   entity file for a player skin, the slim arms and a variant of a data pack. A host has no such API
   yet.
9. **The client builds the entity assets in a background task.** The result belongs to the
   registries and the resource set of its build. A result for older registries is dropped.

## Not built yet

The glow layers of the warden need the colour and the material of a layer. The client leaves out a
layer that needs them and writes one line to the log.

The CPU executor computes a pose and answers a query of one bone. It does not draw. The drawing of
a pose from the CPU needs a slot in the bone buffer of the GPU, as a host bone does.

## Host bones

The place in decision 2 is reserved, and this version has no API for it. A host bone needs a slot
in the bone buffer of the GPU. The change of that buffer assigns the slot, and it adds the API.

A host bone is only for motion that data cannot state: a ragdoll, inverse kinematics, or the links
of a track. A turret, a wheel and a recoil are properties.

## Where the files come from

The licence of the Bedrock files does not permit a copy in this repository. The client fetches each
file at run time from the public samples repository of Mojang. A list in the repository pins the
tag, the size and the SHA-1 of each file. The update tool writes the list.

When a file does not arrive, the client uses no Bedrock file, draws no mob and writes one line to
the log. The game continues.

## Costs

- The pose programs of the vanilla pack grow from 5.5 MB to 10.8 MB of WGSL, because the clips of
  the controllers are now in them.
- 127 vanilla types need an evaluation in each frame; before, 76 did. A type with a controller that
  changes only on ticks could skip the frames outside a transition. That is not built.
- The first start needs a connection. Without it the client draws no mob.
- The original pig has one more cuboid than the old model, and the texture of the temperate pig
  leaves it invisible. With its faces, the draw of 100,000 pigs took 0.485 ms, against 0.465 ms for
  the old model with the same textures. The expand pass now skips such a cuboid, and the draw takes
  0.424 ms (Apple M4 Max, Metal System Trace, median of three runs).

## Options that we did not take

- **Converted files in the repository.** Each converted file is a second source of the truth. A
  defect of the engine then hides behind an edit of the file, and a pack of another author fails.
- **The look of the Java edition from the Bedrock format.** The files of Mojang differ from the
  Java models, so this needs an edit of each file.
- **Bone matrices from the host as the main path.** Each mod then writes its own animation system,
  and the GPU executor has no use. A pack cannot change the motion.
- **A second format for vehicles and weapons.** It needs a second compiler, and Blockbench does not
  write it.
- **Controllers on the GPU.** The CPU reads the state for sounds and for events. A read back from
  the GPU is late by some frames.
- **A cross-fade as a change of the clip weights only.** It gives a wrong pose when a clip
  overrides the previous pose or reads `this`.
- **An impostor for a model that the GPU cannot pose.** The player sees an image near the camera,
  where a real model is needed.
