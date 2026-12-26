# RFD 84: Block outlines as entities

- Authors: andreypfau
- State: published
- Labels: client, render

This RFD states how a program draws, restyles, replaces or removes the outline of a block. Read it
before you change the outline renderer, the outline of the aimed block or the rule that shows it.
`docs/spec/client-block-visuals.md` states the result that a player sees.

## Terms

- **Outline**: a set of line segments at a block position, drawn in the world.
- **Target outline**: the outline of the block that the player aims at.
- **Stroke**: the colour and the width of one line.

## Problem

The first design kept one outline in a resource. The plugins were private, and other plugins added
them. This shape had four defects:

- A program could not remove the outline.
- The colours and the widths were private constants.
- A second outline was not possible, because its colour and position were in the frame uniform.
- The rule that shows the target outline was in the application, so another client could not take it.

## Determinations

1. **An outline is an entity.** `Outline` holds the position, the edges and the surface behind them.
   The renderer draws each such entity and knows nothing about a player.
2. **Three parts are independent: the rule, the geometry and the draw.** Each part is one plugin, and
   no part adds another part. `VanillaOutlineRulePlugin` decides, `BlockOutlinePlugin` makes the edges,
   and `OutlineRenderPlugin` draws. `TargetOutline` is the seam between the rule and the geometry. It
   holds the position and the state of the block to outline, or nothing. `examples/block_outline` shows
   a style and a second outline.
   - To replace the rule, a program leaves out `VanillaOutlineRulePlugin`. It writes `TargetOutline`
     from its own system in `TargetOutlineSystems`.
   - To replace the geometry, a program leaves out `BlockOutlinePlugin`. It spawns an entity with
     `TargetOutline`, and it writes `Outline` from its own system after `TargetOutlineSystems`.
3. **Each component has one writer.** The rule writes `TargetOutline`. `BlockOutlinePlugin` writes the
   `Outline` of each entity that has a `TargetOutline`. The user owns `OutlineStyle` and `Visibility`.
   The plugins never reset them.
4. **An outline that the rule refuses has no edges.** Thus a change of the style or of `Visibility`
   cannot show it.
5. **The style holds the normal look and the high-contrast look.** The renderer selects one by the
   option. A program that changes the normal colour keeps the accessible look.
6. **A program removes the outline when it does not add `BlockOutlinePlugin`.** No other plugin adds it.
7. **`OutlineSurface` is a fact, not an order.** The renderer selects the place of an outline in the
   forward pass from the surface and the option.
8. **The renderer keeps one list of all outlines.** The edges share one buffer, and each stroke has its
   own slot. A change of a style writes only slots.
9. **`BlockOutlinePlugin` is in `mcrs_minecraft_client_terrain`.** That crate already knows which blocks
   are translucent, and a client takes it without the application.
10. **A fact that several client crates read lives in the session crate.** `HudVisibility` and
    `hud_hidden` are in `mcrs_minecraft_client_session`. Only `HudVisibilityPlugin` initialises the
    resource. The rule of the target outline and the name tags read it, and no crate keeps a copy. An
    absent resource means that the HUD is shown. This supersedes the resource of the name tags in RFD 33.
11. **The outlines draw inside the forward pass of the world.** `CBV-OUT-006` states the order of the
    draws. mcrs adds one fact: it draws the clouds after the outlines only if the cloud image does not
    hold them. A small overlay draws inside this pass, not in a separate pass. The separate pass drew
    before the texts and left gaps in them. It also cost one more load and store of the attachments.

## Consequences

- `TargetOutlineSystems` is the set of the systems that write `TargetOutline`. It is in `PostUpdate`
  after `FrameTargetSystems`. A system that reads `TargetOutline` runs after this set.
- A system that writes `Visibility` runs in `PostUpdate` before `VisibilityPropagate`.
- The rule and the geometry apply to each entity that has a `TargetOutline`. A second such entity with
  another `OutlineStyle` outlines the same block in that style.
- Two plugins that both restyle the target outline need one system that decides. The application writes
  that system.
- A change of any geometry packs and uploads all edges again. A program with a large selection measures
  this cost first.
- The draw needs `TerrainPlugin`, which owns the image and the depth of the world.
- A debug view of the renderer that does not run the forward pass shows no world text, no name tags
  and no outlines.

## Options that were rejected

- **An event that a listener cancels.** A listener that wants another colour must cancel the outline and
  draw it again. The event is also a second mechanism beside the components.
- **A system set in which users change the style after the plugin.** The style then has two writers, and
  a change of an option removes the change of the user.
- **A resource with the default style.** It is a second way to set the same value, and no user needs it.
- **High contrast as a mode of the renderer.** Each outline then takes the same colours, so two regions
  of an editor look the same.
- **A buffer for each outline.** Each buffer then needs an owner when an entity goes away or the device
  is lost.
- **A new crate.** No user takes the target outline without the terrain.

## What would reopen this

- Two released plugins restyle the target outline and cannot share one system.
- A measurement shows that the upload of all edges costs too much in a real editor.
