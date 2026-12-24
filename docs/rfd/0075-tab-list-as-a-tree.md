# RFD 75: The tab list as a tree of entities

- Authors: andreypfau
- State: discussion
- Labels: engine, player, architecture, plugin

This RFD states how a plugin controls the tab list and hides a player. Read it before you add a
component, a packet or a crossing for the tab list, or a second way to hide a player.

## Terms

- **Client table**: what one client holds for the tab list: rows, a header and a footer.
- **Row**: one line of a client table.
- **List**: an entity with `TabList`. Its children, in order, give the rows.
- **Source**: a child of a list that gives one row for each player of a set.
- **Viewer**: a player whose client shows a list.
- **Reason**: a Rust type of a plugin that says why a player is hidden.

## Problem

A plugin has one control today: `UnlistedPlayer` removes a player from the list of each other
client. A plugin cannot set a name, an order, a heading, a list for an arena, or a row without a
player. It cannot hide a player from some viewers only. A plugin must also combine
`UnlistedPlayer` with `HiddenPlayer`, and two plugins that use the same marker undo each other.

The other platforms do not give a model to copy:

- Paper and Velocity store pairs of a viewer and a player. Each plugin has a loop over all players
  and one more loop at each join.
- Sponge gives each viewer its own mutable list. With 1000 players this is one million entries.
- No platform has a list that several viewers share, although the boss bar of Adventure has this
  shape.

## Determination

1. **Three questions have three answers.** The tree says what a list holds. `ViewsList` says who
   looks at it. `Hidden` and `Sees` say who can know of a player. No component answers two of them.
2. **A list is an entity, and its children are its rows from top to bottom.** A plugin builds it as
   it builds a UI tree. A despawn of the list or of a child is the cleanup.
3. **A child is one of three things.**

   | Child | Rows |
   |---|---|
   | `TabText(text)` | one row without a player |
   | `TabPlayer(uuid)` | the row of one player in any dimension; with a `TabName`, also when the player is offline |
   | `TabPlayers::{Everyone, Dimension, Viewers}` | one row for each player of the set |

4. **The look is a component.** `TabName`, `TabPrefix`, `TabOrder`, `TabSkin`, `TabPing` and
   `TabGameMode` go on a player, for each list, or on a child, for that place only. The child wins
   over the player, and the player wins over its profile. `TabHeader` and `TabFooter` go on a list, or
   on a viewer. The viewer wins, for each of the two alone.
5. **A column is an entity.** The children of `TabColumn` fill one column, and a list has at most four
   columns. The client has no columns of its own: it sorts all rows and wraps them
   (CPL-FILL-002). Thus the engine pads all columns with blank rows to one height (CPL-FILL-003), and it
   cuts a column at 20 rows. An author never counts rows. A list has columns or rows, not both.
   `TabLimit(n)` cuts one source.
6. **The engine owns the list order.** Each child gets its own range of the field "list order", with
   gaps, so a new child does not move the others. Inside a source, a larger `TabOrder` is higher.
   Players with an equal `TabOrder` have the order of the client: spectators last, then the team, then the
   profile name (CPL-ORD-001). Each row without a player gets its own value, because the client
   draws equal rows in any order (CPL-ORD-002). Its profile name is empty, so the client does not suggest it.
7. **A server without a list has the vanilla list.** `DefaultTabList` marks the list of a world. The
   list of a viewer is the first that exists of: its `ViewsList` in the dimension, the `ViewsList` of
   its session, the default of the dimension, the default of the host, the vanilla list.
8. **`Hidden<R>` hides a player from each viewer without `Sees<R>`.** `R` is a type of the
   plugin. A player is hidden while it has at least one reason that the viewer does not see through.
   A plugin removes only its own reason. A player always sees itself. `Unlisted<R>` hides only the
   row, and `HiddenBody<R>` hides only the body.
9. **A plugin registers nothing.** The engine writes the hooks of these components. The hooks keep
   one private component of the engine on the player: for each reason its `TypeId` and two `fn`
   pointers that insert and remove the typed component. The set goes to the next dimension as a
   whole, so an absent reason stays absent. It is never saved.
10. **Only types of the engine cross to the host.** `DimOutput` gets one field with the lists, the
    children and the players that changed in the tick. The host knows an entity of a dimension by
    the pair of the dimension and the `Entity`. The field replaces `listings` and `game_modes`. The
    host copy has one writer, the engine.
11. **The host sends the difference.** It computes the wanted table of a list, applies `OnlyFor`,
    `Hidden` and the header for each viewer, compares the result with what the client holds, and sends
    only the changes. Viewers of one list share the encoded packets.
12. **One UUID has one row.** The first place of a player in a table uses its UUID. Each other place,
    and each `TabText`, uses a UUID that the engine makes from the child. An entry with the UUID of a
    player also carries the skin of its body, so the server keeps it, not listed, while the client
    can see the body.

Any client table can be written as a list with only `TabText` children. Thus the model has no case
that needs a raw packet. The sources and the look on a player are the short form for common cases.

## Plugin code

```rust
// One list for the server
commands.spawn((TabList, DefaultTabList, TabHeader(title), children![
    (TabColumn, children![TabText(friends), (TabPlayer(friend), TabPrefix(star))]),
    (TabColumn, children![TabText(world), TabPlayers::Dimension]),
    (TabColumn, children![TabText(everyone), TabPlayers::Everyone]),
]));

// A rank
commands.entity(player).insert((TabName(name), TabOrder(10)));

// A list for an arena. The despawn returns each viewer to the default list
let arena = commands.spawn((TabList, TabHeader(title), children![TabPlayers::Viewers])).id();
commands.entity(fighter).insert(ViewsList(arena));

// A guest that the fighters do not see
commands.entity(guest).insert((ViewsList(arena), Hidden(Spectate), Sees(Spectate)));

// A cell for one viewer
commands.spawn((TabText(coins), OnlyFor(player), ChildOf(list)));

// A vanished admin that only the staff sees
commands.entity(admin).insert(Hidden(Vanish));
commands.entity(moderator).insert(Sees(Vanish));

// A crowd that is hidden from the join on
fn hide(joined: On<Add<Player>>, mut commands: Commands) {
    commands.entity(joined.entity).insert(Hidden(Crowd));
}
```

## What was rejected

- **A string key for a reason.** Two equal strings of two plugins merge without an error. A type is
  the identity that Rust has already.
- **A registration on `App`**, such as `app.hide::<Vanished>()`. When a plugin forgets it, the admin is
  visible and nothing reports it. The insert of `Hidden` is the act itself.
- **Facts on the session entity of the host.** A plugin works in the dimension. The body is there
  too, so a fact on the host makes a round trip.
- **One room entity for the list and for the bodies.** A lobby that lists the fighters and a guest that
  only watches need two answers. A room can still separate the bodies later.
- **A row entity for each player.** With 1000 players and several lists the entities are a copy of the
  players. A source gives the same rows.

- **A number of rows for each section**, such as `min` and `max`. The author then has to know that a
  column has 20 rows and that the last section also needs blank rows. One missing row moves all headings.

## Limits

- The client draws 80 rows (CPL-FILL-001). It gives no sign for the others.
- Each row has a latency icon, a blank row too. In online mode each row also has a head. Only a signed skin
  of one colour hides the head, so `TabSkin` takes a signed property.
- All columns have the width of the longest name. The engine does not cut a name.

- The bodies follow `Hidden` and `Sees` for each viewer only after step 3 of RFD 57. Before it, a
  reason hides the body from everyone, and `Sees` shows only the row.
- When two plugins write the same `TabName` or the same `ViewsList`, the last one wins.
- A list of a dimension ends for a viewer that leaves the dimension. A list for several dimensions
  is an entity of the host.
- A list for each viewer costs one table for each viewer. `OnlyFor` avoids it for single rows.
- The join message and the leave message of a hidden player still go to everyone.

## Open questions

1. The cost for 1000 players with real packets is not measured. Step 3 brings the benchmark.
2. The latency icon of a blank row: five green bars or a red cross. The client has no empty icon.

## Steps

The steps are the commits of one pull request. The workspace builds after each of them.

1. `Hidden<R>` and `Unlisted<R>` replace `HiddenPlayer` and `UnlistedPlayer`. The set travels as a whole.
2. The field of the changed players, and `TabName`, `TabPrefix`, `TabOrder`, `TabPing`, `TabHeader` and `TabFooter` on a player.
3. The table of a client and the difference. `TabList`, `DefaultTabList`, `TabText` and `TabPlayers`.
4. `ViewsList`, `TabColumn`, `TabPlayer`, `TabLimit`, `OnlyFor`, `TabSkin` and `TabGameMode`.
5. `Sees<R>` for the rows. The bodies follow with the pairs of RFD 57.
