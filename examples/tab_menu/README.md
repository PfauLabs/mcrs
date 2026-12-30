# Tab menu

A server with one plugin that owns the tab list. It runs in offline mode on a flat world, so
a vanilla client of the same version can join.

```sh
cargo run -p mcrs_minecraft_tab_menu -- 25565
```

Press Tab. The default list has three columns, a header and a footer: a clock of your own,
the players of your dimension and all players.

| Command | What it does |
|---|---|
| `/arena` | Shows you the list of the arena, or the default list again. |
| `/vanish` | Hides you from each player who is not staff, or shows you again. |
| `/staff` | Makes you staff: you see vanished players and you have a rank. Or ends this. |

A vanished player has no entity for anybody yet, not even for staff. Join with two clients
to see the difference in the list.
