# RFD 64: Inventory sync by change, one owner for sync state

- Authors: andreypfau
- State: published
- Labels: inventory, ecs, architecture

This RFD records how the Java edge syncs menus and how the inventory crates own their sync
state. Read it before you change `mcrs_minecraft_inventory_server`,
`mcrs_minecraft_inventory_server_sync`, `mcrs_minecraft_engine_inventory_menu` or the client
inventory crates. `docs/inventory-design.md` holds the current shape. This RFD holds the
reasons.

The maintainer decided these points:

- Menu sync work is proportional to the changed slots, not to the open menus.
- Each sync component has one writer.
- The position copy of a dropped stack is out of scope. A later change handles it.

## Problem

An audit of the inventory crates found these defects:

- `sync_menus` compared each entry of each open menu and the cursor in each tick. The
  `SlotChanged` message existed, and the sync did not read it.
- `MenuSync` held the sync view, the state id, a fixed container id and a one-shot close
  origin. Seven sites in two crates wrote it.
- `SentSelected` had writers in two crates. The client `Selected` had writers in three crates.
- `close_on_holder_removal` scanned all menus on each removal of `Slots`.
- `MenuOpened`, `MenuClosed` and `RequestResult` were each a message and an observer event.
- The creative drop limiter had two shapes: a countdown system on the client and a lazy
  counter on the server.
- A slot packet that changed more than the count despawned the client stack and spawned a
  new one.
- `Equipped` was inserted and removed on each hotbar change. It had no consumer.

## Decisions

### Sync by change

`sync_menus` runs only when a `SlotChanged` or a `SyncWork` message is pending. It collects
pairs of a menu and an entry into a reused buffer, sorts them and removes duplicates. Then it
compares only those entries with the client view.

These sources mark an entry:

- `SlotChanged` of a holder. The `HolderMenus` resource gives the menus that show the holder.
  A scan of the layout of each menu gives the entry. The cursor holder is a child of the
  player, so `ChildOf` gives the viewer, and the viewer gives the open menu.
- The claims of a click and of a creative set.
- The two hand slots of a rejected hand swap.
- A full resend: a stale state id, or a click of a dead player.
- The close of a container. This marks the whole first menu, because the sync skips a menu
  that is not open.

A change to a menu that is not open is dropped. The close rule covers it.

The input side applies a claim at the time of the input, not in the sync phase. A click and
a container close can arrive in one tick. If the claim waits for the sync phase, the close
copies the view of the closed menu before the claim reaches it.

### One owner for each sync component

| Component | Writer | Kind |
|---|---|---|
| `MenuSync`: state id and client view | the sync crate | authoritative truth of the edge |
| `ContainerId` | the sync crate, once at open | immutable truth |
| close origin | the closer, in `MenuClosed` | temporal fact |
| `SentSelected` | the sync crate | authoritative truth of the edge |
| `HolderMenus` | the hooks of `MenuParts` | materialized derived index |
| client `Selected` | `select_slot` | authoritative truth of the client |

The input side sends facts: the `MenuViewChange` event and the `SyncWork` message. The sync
crate applies them. The sync crate reads the `SelectSlot` input to send no echo of a slot
that the client selected.

`HolderMenus` is one resource with one owner. The hooks of the immutable `MenuParts` keep it.
It allocates only when a menu opens or closes. `close_on_holder_removal` reads it.

### One form for each event

`MenuOpened` and `MenuClosed` are observer events only. All their consumers react at once.
`RequestResult` is a message only. Its consumers read it in a schedule.

### The client

- One lazy model, `CreativeDrops`, limits creative drops on both sides. The two limits stay
  different, because the specifications give 1280 for the client and 1480 for the server.
  The client tick comes from the elapsed time of `Time<Fixed>` divided by its timestep.
- A slot packet with the same item updates the count and the patch of the existing stack.
  A packet with a different item spawns a new stack, because the kind of a stack does not
  change in its life.
- Keys, the wheel, the control socket, the login and `SetHeldSlot` send a `SelectSlot`
  message. `select_slot` applies the messages before the fixed loop of the frame.
- `Equipped` and the empty `ItemSet` are removed.

## Inputs that stay exclusive

A click, a hand action, a creative input and a close each stay one queued command with world
access. Each of them commits a request, or reads a slot that the input before it commits.
The commit is a world transaction by design. A plain system would read the slots before the
commit of the input before it. The order of the outbound packets would change too.

The audit asked for inputs without world access. That goal needs a commit without world
access. This RFD does not change the commit.

## Rejected options

- Apply the claims in the sync phase. A close in the same tick reads the old view.
- Forget all hotbar slots after a rejected swap. The edge then sends ten slot packets, and
  the game sends two.
- A reverse index as a component on each holder. That is a hand-kept reverse index spread over
  many entities. One resource with one owner replaces it.
