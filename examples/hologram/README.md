# Hologram

A server with one plugin that owns entities which do not think or move. It runs in offline
mode on a flat world, so a vanilla client of the same version can join.

Every player is an operator, so that you can run commands such as `/kill`. Do not let this
example face the internet.

```sh
cargo run -p mcrs_minecraft_hologram -- 25565
```

The player joins at the spawn point and sees:

- a text display that counts the seconds, and that the plugin despawns after 60 seconds from
  the start of the server;
- a block display that grows and shrinks;
- an item display, and an item frame on the floor;
- an armor stand with arms, and a pig that shakes with cold, each with a name;
- an interaction, which is not visible, under the text. A right-click on it shows a line above the
  hotbar.

`src/hologram_plugin.rs` spawns each entity from components, changes a value with `insert`,
adds one entry of its own with `EntryValue`, and logs when somebody else removes an entity,
for example with `/kill`. `src/clicks.rs` denies the use of the blocks around the hologram, claims the click on the
interaction, puts the held item on a cooldown, logs a click on the pig, and holds a bow that is drawn until its release or its cancel. Each dimension world gets the same entities.
