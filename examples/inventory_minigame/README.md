# Inventory minigame

One headless app with no window. It links neither the packet edge of the inventory
(`mcrs_minecraft_inventory_server` and its sync and decode crates) nor the click and client view crates. The engine
still links the network crates today. Each feature of the minigame is one plugin in
its own file, and `src/main.rs` adds the plugins.

- `KitPlugin`: at `EnterGame`, the plugin keeps the items of the player in a
  `KitSnapshot` and gives the player the kit. At `LeaveGame`, the player gets the
  items of the snapshot back, and the snapshot goes away.
- `ShopPlugin`: at `OpenShop`, the player gets a shop menu. Pressing an offer entry gives the
  player the offered stack. The shop has a menu layout of its own: a shift-click moves a stack of
  the player between the main inventory and the hotbar, and never into the shop.

```sh
cargo run -p mcrs_minecraft_inventory_minigame
```

The app uses the engine item and vanilla inventory crates, and no server, client or
inventory packet crate. The integration test has one case for each plugin.

```sh
cargo nextest run -p mcrs_minecraft_inventory_minigame
```
