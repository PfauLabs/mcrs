# Arm swing replication: design

Design note for server-side arm-swing state, cooldowns, item animations, and the `/swing` command.
Behaviour comes from `docs/spec/arm-swing.md` (SWG), `docs/spec/block-placing.md` (PLC), and
`docs/spec/command-swing.md` (CMD-SWG).

## 1. Classification of the state

| Value | Kind | Owner |
|-------|------|-------|
| `PlayerSwing(SwingTracker)` on a player | authoritative truth (`started_at`, `scaled_duration`) | `start_swing` in `mcrs_minecraft_engine`; preserved across dimension changes |
| `UnloadedClient(u8)` on a player | authoritative truth (transient `SparseSet` component removed once loaded) | `on_player_loaded` and `tick_loaded_clients` in `mcrs_minecraft_engine`; reset on dimension change |
| `MobSwing(SwingTracker)` on a `Mob` entity | authoritative truth (`started_at`, `scaled_duration`) | `take_mob_news` in `mcrs_minecraft_engine_entity_motion_replication`; required on `Mob` |
| `SwingPlayer` event | temporal fact (request to start a player swing, with its cause `SwingSource`; the cause gives the recipients and the eligibility) | emitted by gameplay plugins (`vanilla_swing`, `vanilla_block_place`, `vanilla_inventory`), `player_order::swing`, or user plugins; handled at once by the observer `start_swing`, and by the observer `reset_on_swing` of `vanilla_player_attack` for the causes `Interaction` and `Drop` (`ATK-STR-002`) |
| `MobSwung` message | temporal fact (request to start a mob swing) | written by a gameplay plugin; `take_mob_news` applies the cooldown and drops a refused swing |
| `PendingPlayerSwings` / `MobNews` | per-tick replication outbox | drained into `TileEvents` once per tick (`publish_player_swings` / `take_mob_news` + `publish_motion`); `EntityCodec` encodes one `ClientboundSwingAnimation` `Bytes` buffer and share it across recipients |

## 2. Crate map

| Crate | Layer | Content |
|-------|-------|---------|
| `mcrs_minecraft_swing` (`no_std`) | 3, rules | `SwingModifiers`, `SwingTracker`, `SwingKind`, `SwingAnimation` |
| `mcrs_minecraft_protocol_game` | 3, data | `ClientboundSwingAnimation`, `ClientboundAnimate` |
| `mcrs_minecraft_replication` | 3, data | `Recipients`, `PlayerData::Swing`, and `MobSignal::Swing` encoded once and delivered without backlog replay |
| `mcrs_minecraft_engine` | 4 | `LoadedClientPlugin`, `UnloadedClient`, `PlayerSwingPlugin`, `PlayerSwingBroadcastPlugin`, `SwingPlayer`, `SwingSource`, `PlayerOrder::Swing`, `MuxerStage` ordering (`views_out` -> `Entities` -> `changes_out`) |
| `mcrs_minecraft_engine_mob`, `mcrs_minecraft_engine_entity_motion_replication` | 4 | `MobSwing`, `MobSwung`, `take_mob_news` and `publish_motion` swing forwarding |
| `mcrs_minecraft_vanilla_swing`, `mcrs_minecraft_vanilla_block_place`, `mcrs_minecraft_vanilla_inventory`; planned `mcrs_minecraft_command_argument` & `mcrs_minecraft_vanilla_command` swing additions | 6 | `SwingPlugin` (`punch` and `stab`), the views `AttackAnimation`, `InteractAnimation` and `PiercingWeapon` over the stack, placement swing (`PLC-PLA-007`), hand-drop swing; planned `/swing` command (`SwingEntity`, with `SwingAnimationArgument` in layer 4 `mcrs_minecraft_command_argument`) |
| `mcrs_minecraft_server` | 7 | `VanillaSwingPlugin` and `PlayerSwingBroadcastPlugin` in `MinecraftServerPlugins` |

Reason for `mcrs_minecraft_swing`: bots, proxies, and dimension plugins share the cooldown
arithmetic and effect scaling without taking Bevy, tokio, item codecs, or engine registries.

## 3. Use cases

| User | Takes | Does not take |
|------|-------|---------------|
| proxy, replay viewer | `mcrs_minecraft_protocol_game`, `mcrs_minecraft_swing` | physics, Bevy, server engine |
| minigame server | `mcrs_minecraft_engine` with `PlayerSwingBroadcastPlugin`; triggers `SwingPlayer` directly or replaces `VanillaSwingPlugin` | vanilla `punch`/`stab` rules |
| headless bot | `mcrs_minecraft_swing` cooldown and `SwingModifiers` math | rendering, server engine |

## 4. Server tick

The observers `on_punch` and `on_player_action` handle `ServerboundPunch` and `PlayerAction::Stab` when the packet arrives. They read the held item at that moment and trigger `SwingPlayer`.

An accepted hand drop triggers `RequestResult` when its packet is handled, and the observer `swing_on_hand_drop` triggers `SwingPlayer`.

1. The observer `request_placement` reads `InteractAnimation` before the turn of the placement. The answer of the turn, `answer_placement`, triggers `SwingPlayer` when the placement changed the world.
2. `TickSet::ClientInput`: `tick_loaded_clients` advances unloaded players toward the 60-tick fallback.
3. At each `SwingPlayer`, `start_swing` checks the cause, the `BirthClock` cooldown (`SWG-STA-003`, `SWG-STA-004`, `SWG-STA-005`), and the status-effect scaling (`SWG-STA-002`), then queues `PendingPlayerSwings`. `reset_on_swing` resets the attack counter before the next packet (`ATK-STR-002`). In `TickSet::Project`, `take_mob_news` applies the same cooldown and scaling to each `MobSwung` message, and `publish_motion` forwards the swings that start into `TileEvents`.
4. `FixedPostUpdate`, `dim_outputs::receive`, and `MuxerStage`: `publish_player_swings` emits player `TileEvents`; `MuxerStage` buffers `Dim` and `Entities` calls and flushes view packets, entity packets (`ClientboundSwingAnimation`), and block updates (`BlockUpdate`) in order at each `Send`/`Flush` batch boundary (`SWG-DST-003`).
