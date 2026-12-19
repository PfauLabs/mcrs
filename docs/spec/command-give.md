# /give Command

| Field | Value |
| --- | --- |
| Version | see `assets/minecraft/version.json` |
| Permission requirement | `gamemasters` ([command-permissions.md](command-permissions.md), `PERM-CMD-001`) |
| Parser ids | `minecraft:integer` (`24`), `minecraft:entity` (`12`), `minecraft:item_stack` (`28`) ([registries.json](../../assets/mcrs/reports/registries.json)) |
| Clientbound packets | `add_entity` (`1`), `commands` (`17`), `container_set_content` (`19`), `container_set_slot` (`21`), `remove_entities` (`79`), `set_entity_data` (`102`), `sound` (`120`), `system_chat` (`125`), `take_item_entity` (`128`) ([packets.json](../../assets/mcrs/reports/packets.json)) |

This document specifies wire behavior, client agreement, and execution semantics of `/give`.

---

## 0. Conventions

### 0.1 Terms

- **Operator**: A connected player whose permission level satisfies the `gamemasters` requirement (`PERM-CMD-001`).
- **Viewer**: A connected player client in the `play` state who observes packets or chat broadcasts.
- **Target**: Each online player entity selected by the `targets` argument.
- **Empty stack**: An item stack with item id `minecraft:air`, count `0`, or no non-empty item value ([item-stack.md](item-stack.md)).
- **Stack size**: Effective `minecraft:max_stack_size` (`1..99`), `1` when removed (`!minecraft:max_stack_size`), or `1` for `minecraft:air`.
- **Strict validation**: The checks of STK-VAL-001. STK-CMD-006 states their command error.
- **Display name**: The display name of the source or target, as defined in [command-execute.md](command-execute.md).
- **Item text**: The `chat.square_brackets` text component built for an item stack in feedback and errors (`CMD-GIVE-013`).
- **Result** and **success**: The values of a command run, as defined in [command-execute.md](command-execute.md).
- **Broadcast flag**: Source feedback and admin broadcast controls defined by command execution rules ([commands-packet.md](commands-packet.md), `CMDP-EXEC-004`).

### 0.2 Evidence

Primary evidence sources for this specification are:

- Registry reports in [registries.json](../../assets/mcrs/reports/registries.json) and packet reports in [packets.json](../../assets/mcrs/reports/packets.json).
- The probe traces `tools/mcrs_minecraft_probe/traces/give.json`, `tools/mcrs_minecraft_probe/traces/give_item_form.json` and `tools/mcrs_minecraft_probe/traces/give_checks.json`.
  A step name in a provenance line names a step of the trace that the line cites.

### 0.3 Provenance and kinds

Every rule carries `Provenance`, `Kind`, and `Confidence` tags per [README.md](README.md).

- The labels of `registry.md`, section 0.3, apply.
- A reference to a shared rule inherits the provenance and confidence of that rule.
- **Kind**: `wire`, `client agreement`, `semantic`, or `unspecified`.

### 0.4 ID prefixes

- `CMD-GIVE-001` .. `CMD-GIVE-014`: `/give` command syntax, validation, execution, sound, and text rules.
- `D6`: Intentional deviation shared with [item-entity.md](item-entity.md).

---

## 1. Command Syntax and Permissions

### `CMD-GIVE-001` Command tree and syntax

The command uses this syntax:

```text
give <targets> <item> [<count>]
```

In the `commands` (`17`) packet, the server publishes one subtree under root for operators:

| Node | Type | Flags | Executable | Parser (`id`) | Wire properties |
| --- | --- | --- | --- | --- | --- |
| `give` | literal | `33` (`0x21`) | no | none | none |
| `targets` | argument | `2` (`0x02`) | no | `minecraft:entity` (`12`) | `2` (`players_only = true`, `single = false`) |
| `item` | argument | `6` (`0x06`) | yes | `minecraft:item_stack` (`28`) | none |
| `count` | argument | `6` (`0x06`) | yes | `minecraft:integer` (`24`) | `flags = 1` (`has_min = true`), `min = 1` |

When `<count>` is absent, the command uses `count = 1`.
The `item` node has no custom suggestions in the captured tree (flags `6`, no `0x10` bit).
The client builds the item and component suggestions locally, and the server sends no suggestion data for `/give`.

- **Provenance**: `black_box_confirmed` (`give.json`: `join-GiveProbeA`, `join-GiveProbeB`, `promote` and `client.single-default`; `registries.json`). The trace shows the node kind, `restricted`, `executable`, the parser and its properties, and no suggestions. The flag bytes follow from them.
- **Kind**: `wire`, `client agreement`.
- **Confidence**: high.

---

### `CMD-GIVE-002` Operator permission gate

The `give` root node sets the `restricted` bit (`0x20`) on operator trees.
A player who cannot use `give` receives a tree without that subtree.
After the player gains permission, the server sends a tree that includes it.

If a non-operator sends `chat_command` with `give ...`, the server rejects execution as a parse error.
The server sends two red `system_chat` packets: `command.unknown.command` and `command.context.here` (`reply_count: 2`).
This permission check also runs when a client sends raw commands with stale local trees.

- **Provenance**: `black_box_confirmed` (`give.json`: `join-GiveProbeB`, `promote` and `client.no-permission`). The steps show each statement of this rule for `give`. PERM-CMD-001 keeps its own provenance for the other commands.
- **Kind**: `wire`, `client agreement`, `semantic`.
- **Confidence**: high.

---

## 2. Argument Parse, Validation, and Precedence

### `CMD-GIVE-003` Target resolution

The `targets` node uses the `players_only` (`0x02`) multi-target `minecraft:entity` parser ([argument-entity.md](argument-entity.md)).
A selector able to match non-player entities, such as `@e`, fails parse with `argument.player.entities` and `command.context.here`.
The selectors resolve online players under ARG-ENT-014 and ARG-ENT-018.
A world-limited `@p`, `@a` or `@r` searches the source dimension.
A world-limited `@s` selects the source entity if it is a player and passes all tests.
The source entity can be in a different dimension (ARG-ENT-014 and ARG-ENT-018).

Dead players whose respawn screen stays open (`immediate_respawn = false`) stay online and match `@a` or explicit name.
A dead player fails the selector tests of `targets` before the sort and the limit (`player-death.md`, PLD-DTH-007).
If zero online players match `targets`, runtime fails with `argument.entity.notfound.player` and no `command.context.here`.
Console execution with `@s` has no player source and fails with `argument.entity.notfound.player`, not `permissions.requires.player`.

- **Provenance**: `black_box_confirmed` (`give.json`: `client.non-player-selector`, `client.offline-before-limit`). Also `black_box_confirmed` (`give.json`: `multiple`, `cross_dimension`, `argument_errors`, `console_precedence`, `dead_target`). The world-limited selectors are `black_box_confirmed` (`give_checks.json`: `self-other-dimension`, `self-not-player`, `self-test-fails` and `self-test-passes`). In `self-other-dimension`, the source is in `minecraft:the_nether` and the player is in `minecraft:overworld`. There, `@s[distance=0..]` and `@s[distance=..1]` give the item to the player, and `@a` with the same options gives nothing. The cited shared rules keep their own provenance (section 0.3).
- **Kind**: `semantic`, `wire`.
- **Confidence**: high.

---

### `CMD-GIVE-004` Item syntax, empty brackets, and strict validation

The `<item>` argument accepts an item identifier and an optional component patch (STK-CMD-001).
An identifier without a namespace uses `minecraft` (STK-CMD-002).
Empty brackets (`stone[]` or `air[]`) parse as an empty component patch equal to the bare item id.
Parse checks reject unknown ids (`argument.item.id.invalid`) and unknown component keys (`arguments.item.component.unknown`).
Parse checks also reject invalid values such as `damage=-1` or `max_stack_size=100` (`arguments.item.component.malformed`).

After target lookup succeeds, the server validates the item components (STK-VAL-001 and STK-CMD-006).
For a non-empty item, the checks act as if the stack has count 1, not the requested `<count>`.
This specifies the observable result; it does not require a particular internal stack or order of parts.
Incompatible pairs like `diamond_sword[max_stack_size=16]` fail at runtime with `arguments.item.malformed` (`"Item cannot be both damageable and stackable"`).
Runtime strict errors send one `system_chat` packet with no `command.context.here`.
The check always uses count 1 and `S >= 1`, so `/give` never reports `arguments.item.overstacked`.
This holds for each item and each component patch.

Each item of the item registry is a valid `<item>`. The item registry is static, so a data pack does not add or remove an item.
No item of this version needs a feature flag other than `vanilla`, and each world enables `vanilla`.
Thus the feature flags of a world do not change the set of valid items.
CMD-GIVE-014 states the parse of the rarer forms of the component patch.

- **Provenance**: `black_box_confirmed` (`give.json`: `client.malformed-component`, `client.empty-brackets`, `client.unknown-item`, `client.malformed-strict`). The valid items are `black_box_confirmed` (`give_item_form.json`, step `each-item`: the console gives each of the 1686 items of `registries.json` to an absent player, and each line replies `argument.entity.notfound.player`, not a parse error). Also `black_box_confirmed` (`give.json`: `empty_brackets`, `invalid_component`, `console_precedence`, `per_target_limit`, `limit_inclusive`) The runtime checks are `black_box_confirmed` for `/give` (`give_checks.json`: `overstack-unstackable`, `overstack-sixteen`, `overstack-patched`, `strict-broken`, `strict-not-broken`, `strict-container`, `strict-bundle`, `strict-charged` and `strict-container-valid`). In these steps, `diamond_sword 2`, `ender_pearl 17` and `stone[max_stack_size=1] 100` succeed. The step `overstack-other-command` shows that `item replace` with `diamond_sword 2` gives `arguments.item.overstacked`, so the stack size check exists and `/give` does not reach it. The statement for each item and each component patch is `source_suggested_black_box_confirmed`. The cited shared rules ([item-stack.md](item-stack.md), `STK-CMD-001..006`, `STK-VAL-001`) keep their own provenance (section 0.3).
- **Kind**: `semantic`, `wire`.
- **Confidence**: high.

---

### `CMD-GIVE-005` Count bounds and per-target limit

Parse checks enforce `count >= 1` (`argument.integer.low`, with `command.context.here`).
Let `S` denote the stack size (`1..99` from `minecraft:max_stack_size`, or `1` when `!minecraft:max_stack_size` removes it).
When the item id is `minecraft:air`, `S` stays `1` even when a `max_stack_size` patch appears.

The inclusive limit is `100 * S` items per target, compared against `count` per individual target.
A requested count larger than `S` does not by itself cause validation to fail (CMD-GIVE-004).
The number of targets does not multiply the count for either check.
For two targets, `/give @a stone[max_stack_size=1] 60` succeeds.
The captured `/give GiveProbeA stone[max_stack_size=4] 400` also succeeds.
If `count > 100 * S`, execution fails at runtime with `commands.give.failed.toomanyitems` (`(100 * S, item_text)`).
On limit failure, no inventory changes, no item entities spawn, no sounds play, `#result = 0`, and `#success = 0`.

- **Provenance**: `black_box_confirmed` (`give.json`: `client.zero`, `client.over-limit-tool`, `client.over-limit-patched`, `client.toomanyitems-epic`, `client.air-over-limit`). Also `black_box_confirmed` (`give.json`: `limit`, `per_target_limit`, `limit_inclusive`, `removed_max_stack_size`, `modified_air`, `console_precedence`).
- **Kind**: `semantic`, `wire`.
- **Confidence**: high for the captured cases; medium for inherited or general rules.

---

### `CMD-GIVE-006` Error classification and evaluation precedence

Parse errors follow `CMDP-EXEC-003` and runtime errors follow `CMD-ERR-001` and `CMDP-EXEC-004` ([command-parser.md](command-parser.md), [commands-packet.md](commands-packet.md)):

1. **Left-to-right parse**: Runs first; stops at the earliest syntax, unknown-item, invalid-component-value, or `count < 1` error.
   Client receives two `system_chat` packets (`error` + `command.context.here`); console prints `<--[HERE]`.
2. **Target resolution**: Runs first at runtime; fails with `argument.entity.notfound.player` before strict checks or count limits.
3. **Strict stack validation**: Runs before the `100 * S` limit; `diamond_sword[max_stack_size=16] 1601` fails with `arguments.item.malformed`.
4. **Per-target count limit**: Fails with `commands.give.failed.toomanyitems` when `count > 100 * S`.

The strict check never reports `arguments.item.overstacked` (`CMD-GIVE-004`).

All runtime errors (steps 2 to 4) send one red `system_chat` packet with no `command.context.here`.
Runtime errors also omit `<--[HERE]` from console output.

- **Provenance**: `black_box_confirmed` (`give.json`: `client.zero`, `client.malformed-component`, `client.unknown-item`, `client.malformed-strict`, `client.offline-before-limit`, `client.over-limit-patched`). Also `black_box_confirmed` (`give.json`: `error_precedence`, `invalid_component`, `console_precedence`).
- **Kind**: `wire`, `semantic`.
- **Confidence**: high.

---

### `CMD-GIVE-014` Rare forms of the component patch

The `<item>` argument of `/give` parses the component patch as this table states.
The vanilla client parses the same argument, so the server must agree with it on each row (`CMDP-EXEC-003`).
"Accepted" means that the command runs with the patch of the other entries.
In the column "Position", the error position is after the text that the column shows.
A row with no position gives one red `system_chat` packet and no `command.context.here`.

| `<item>` text | Result | Position |
| --- | --- | --- |
| `stone[` | `parsing.expected` with `]` | `stone[` |
| `stone[damage` | `parsing.expected` with `=` | `stone[damage` |
| `stone[damage=` | `snbt.parser.expected_unquoted_string` | `stone[damage=` |
| `stone[damage=1` | `parsing.expected` with `]` | `stone[damage=1` |
| `stone[damage=1,` | `arguments.item.component.expected` | `stone[damage=1,` |
| `stone[damage=1,]` | accepted, equal to `stone[damage=1]` | none |
| `stone[damage=1 , ]` | accepted, equal to `stone[damage=1]` | none |
| `stone[ damage = 1 , !food ]` | accepted | none |
| `stone[!damage]` | accepted; the removal of a component that the item does not have | none |
| `stone[,]` | `arguments.item.component.unknown` with `minecraft:` | `stone[` |
| `stone[ ]` | `arguments.item.component.unknown` with `minecraft:` | `stone[ ` |
| `stone[Damage=1]` | `arguments.item.component.unknown` with `minecraft:` | `stone[` |
| `stone[!foo:bar]` | `arguments.item.component.unknown` with `foo:bar` | `stone[!` |
| `stone[creative_slot_lock={}]` | `arguments.item.component.unknown` with `minecraft:creative_slot_lock` | `stone[` |
| `stone[!map_post_processing]` | `arguments.item.component.unknown` with `minecraft:map_post_processing` | `stone[!` |
| `stone[damage=1 damage=2]` | `parsing.expected` with `]` | `stone[damage=1 d` |
| `stone[damage=1,damage=2]` | `arguments.item.component.repeated` with `minecraft:damage` | none |
| `stone[!damage,damage=1]` | `arguments.item.component.repeated` with `minecraft:damage` | none |
| `stone[!damage,!damage]` | `arguments.item.component.repeated` with `minecraft:damage` | none |
| `stone[damage=1,damage=x]` | `arguments.item.component.repeated` with `minecraft:damage` | none |
| `stone[damage=1,!damage]` | `arguments.item.component.repeated` with `minecraft:damage` | none |
| `stone[damage=1,damage]` | `arguments.item.component.repeated` with `minecraft:damage` | none |
| `stone[damage=1,damage` | `arguments.item.component.repeated` with `minecraft:damage` | none |
| `stone[damage=x,damage=1]` | `arguments.item.component.malformed` with `minecraft:damage` | `stone[damage=` |
| `Stone` | `argument.item.id.invalid` with `minecraft:` | before `Stone` |
| `minecraft:` | `argument.item.id.invalid` with `minecraft:` | before `minecraft:` |
| `Minecraft:stone` | `argument.item.id.invalid` with `minecraft:` | before `Minecraft:stone` |
| `minecraft:Stone` | `argument.item.id.invalid` with `minecraft:` | before `minecraft:Stone` |
| `stoneX` | `command.expected.separator` | `stone` |
| `minecraft:stoneX` | `command.expected.separator` | `minecraft:stone` |
| `stone[damageX=1]` | `parsing.expected` with `=` | `stone[damage` |
| `stone [damage=1]` | `parsing.int.expected`: `[` starts the `<count>` argument | `stone ` |
| `stone[damage=1]x` | `command.expected.separator` | `stone[damage=1]` |
| `stone[damage=1]]` | `command.expected.separator` | `stone[damage=1]` |

A component type that the saved form does not have is an unknown component, also in a removal entry.
`minecraft:creative_slot_lock` and `minecraft:map_post_processing` are two such types.
An identifier ends before the first character that is not an identifier character
(`argument-resource.md`, ARG-RES-001). An upper-case letter is such a character. When the
identifier before it is empty or ends with `:`, its path is empty, and no item has that
identifier. When the identifier before it names an item, the item argument ends there, and the
next character is not a separator.

- **Provenance**: `black_box_confirmed` (`give_item_form.json`, one step for each row: `open-bracket`, `no-equals`, `no-value`, `no-close`, `comma-at-end`, `comma-before-close`, `comma-space-before-close`, `spaces`, `removal-absent`, `only-comma`, `only-space`, `upper-component`, `removal-unknown`, `transient`, `transient-removal`, `no-comma`, `repeated-value`, `repeated-mixed`, `repeated-removal`, `repeated-before-value`, `repeated-value-removal`, `repeated-no-equals`, `repeated-at-end`, `malformed-before-repeated`, `upper-item`, `empty-path`, `space-before-bracket`, `trailing-text`, `double-close`; `identifier_case.json`: `namespace-upper-first`, `path-upper-after-namespace`, `path-upper-after-prefix`, `namespaced-path-upper-after-prefix`, `component-upper-after-prefix`).
- **Kind**: `client agreement`.
- **Confidence**: high.

---

## 3. Inventory Mutation, Entities, and Client State

### `CMD-GIVE-007` Behavior for `minecraft:air`

Any stack with item id `minecraft:air` (bare `air`, `air[]`, or patched `air[custom_name=...]`, `air[max_stack_size=N]`) acts as an empty stack.
Parse checks (`CMD-GIVE-004`) and the `100` limit (`CMD-GIVE-005`) still run on modified and bare `minecraft:air`.

When `count <= 100`, execution skips inventory mutation, spawns no item entity, and emits no pickup sound.
The command still succeeds (`#result = target_count`, `#success = 1`) and outputs `[Air]` (`CMD-GIVE-013`).

This rule and the rules that it cites state each result of `/give` with `minecraft:air`.
The `air` form of other commands is not in the scope of this document.

- **Provenance**: `black_box_confirmed` (`give.json`: `client.air`, `client.empty-brackets`, `client.modified-air`, `client.air-over-limit`). Also `black_box_confirmed` (`give.json`: `air`, `empty_brackets`, `modified_air`).
- **Kind**: `semantic`, `wire`.
- **Confidence**: high.

---

### `CMD-GIVE-008` Greedy split, insertion, overflow, and target modes

For each target in order, `/give` splits a non-empty `count` greedily into parts `k = min(remaining, S)`.
Each part enters the inventory under INV-INS-001. That rule sets the slot order.
It includes the selected slot, the off-hand slot and the main slots.
A compatible stack with room takes items before an empty main slot:

- **Complete insertion (`inserted == k`)**: The server spawns one `count: 1` display item entity (`IEN-SPN-004`) and emits one pickup sound (`CMD-GIVE-010`).
- **Partial or zero insertion (`0 <= inserted < k`)**: The leftover `k - inserted` items spawn on the ground (`IEN-SPN-004`). No pickup sound plays for that part.

Suppose `hotbar.0` holds `63` stone and all other slots hold `64` dirt.
Then `give GiveProbeA stone 100` fills `hotbar.0` to `64`, drops two ground entities (`63` and `36`), and plays `0` sounds.
Suppose `hotbar.0` is empty and all other slots hold `64` dirt.
Then `give GiveProbeA stone 100` fills `hotbar.0` to `64`, plays `1` sound, spawns a `count: 1` display entity, and drops a `36` ground entity.

Mixed multi-target commands evaluate each target separately with no rollback (`mixed_multi_target`).
The captured spectator target receives items and overflow drops (`spectator_target`).
A dead target receives no items and gets no overflow drops (`player-death.md`, PLD-DTH-007).
The captures `dead_target` and `dead_target_full` show the result of the reference (`player-death.md`, PLD-DEV-009).

**Intentional deviation (`D6`)**: For a creative target with no room, `mcrs` drops the uninserted items.
The reference and the reason are in [D6](item-entity.md#111-intentional-deviations).
Whether `IEN-PCK-006` changes too is [Q6](item-entity.md#113-open-questions).

- **Provenance**: `black_box_confirmed` for the cited captures (`give.json`: `split`, `partial_survival`, `full_survival`, `greedy_split_partial`, `greedy_split_one_slot`, `mixed_multi_target`, `spectator_target`, `dead_target`, `dead_target_full`; the `sounds` of the same steps). The creative overflow rule is `design` (D6). The shared rules keep their own provenance.
- **Kind**: `semantic`.
- **Confidence**: high for the captured cases and D6.

---

### `CMD-GIVE-009` Client inventory sync, statistics, and advancements

Targets receive inventory updates under INV-SYN-003 through INV-SYN-008 in [inventory.md](inventory.md).
Item entities follow the rules in `item-entity.md`.
In particular, a display item does not send `take_item_entity` (IEN-SPN-004).
A later pickup of a drop follows section 5 of that document, including its statistic.

The capture reads `minecraft.picked_up:minecraft.stone` before and after a give of five `stone`.
The value stays at 0.
A `cobblestone` inserted by `give` triggers the `Stone Age` advancement.
Insertion by `/give` never increments `minecraft.picked_up`.
That statistic counts only the pickup of an item entity.
The inventory-change advancement triggers fire on the insertion.

- **Provenance**: `black_box_confirmed` (`give.json`: `stats_and_advancement`; the step sets the score to `0` first). Also `black_box_confirmed` (`give_checks.json`: `statistic-insert`, `statistic-insert-sword`, `statistic-insert-console` and `statistic-read`). These steps give `stone`, `diamond_sword`, `ender_pearl` and `dirt`, and each `minecraft.picked_up` score stays `0`. Each changed slot reaches the target as one `container_set_slot` packet. In `self-other-dimension`, a `cobblestone` that `/give` inserts triggers the `Stone Age` advancement before the success message. The statement for each item is `source_suggested_black_box_confirmed`. The cited shared rules ([inventory.md](inventory.md), `INV-SYN-003..008`; [item-entity.md](item-entity.md), `IEN-SPN-004`) keep their own provenance (section 0.3).
- **Kind**: `wire`, `semantic`.
- **Confidence**: high.

---

## 4. Sound, Output, Feedback, and Text Format

### `CMD-GIVE-010` Pickup sound broadcast

For each part where `inserted == k` on a non-air item, the server sends `sound` (`120`) with:

- `sound_id = 654` (`minecraft:entity.item.pickup`, VarInt `655` on the wire),
- `source = 7` (`players`),
- fixed-point `x, y, z` for the feet position of the target (the entity position, not the eye position): multiply each coordinate by 8 and truncate toward zero,
- `volume = 0.2` (`f32`),
- `pitch` (`f32`), identical for all viewers of that event,
- `seed` (`i64`), the last field of the packet.

The display item entity of the same part starts at the eye height minus `0.3` (hand form, `IEN-SPN-001`). The sound does not use that height.

The server draws the pitch once for each sound event.
Let `a` and `b` be two independent uniform values in `[0, 1)` from the random source of the target.
Then `pitch = ((a - b) * 0.7 + 1) * 2`, with range `(0.6, 3.4)`.
The captured pitch `2.3423` (`give.json`, step `default`) is in this range.

The server draws the `seed` once for each sound event from the random source of the world.
All viewers of that event get the same value.
The client uses it to choose the sound variant.
The trace records the seed decoded, in the field `seed`. In `default`, both viewers show the same `seed`. In `split`, the two events show different values.

Recipients are connected players in the **same dimension** as the target.
The server measures the Euclidean distance from the exact feet position of the target to the position of the viewer.
It does not use the encoded packet position.
The distance must be strictly below `16.0` blocks (`distance < 16.0`).
In traces, a viewer at `dx = 14.0` receives the packet (`sound_in_range`).
A viewer at exact `dx = 16.0` or in `minecraft:the_nether` receives no packet (`sound_at_boundary`, `sound_other_dimension`).
A target at `x = 0.06` encodes as `x = 0.0`. A viewer at `x = 16.05` receives the packet (`sound_boundary_fraction`).
A command that inserts `m` full parts emits `m` `sound` packets per viewer (`split`: `2` sounds).

- **Provenance**: `source_suggested_black_box_confirmed` for the pitch formula and the seed (`give.json`, step `default`, fields `pitch` and `seed`). `black_box_confirmed` for the other fields (`give.json`: the `sounds` of `default`, `limit`, `air`, `partial_survival`, `full_survival`, `empty_brackets`, `modified_air`, `split`, `greedy_split_partial`, `greedy_split_one_slot`, `sound_in_range`, `sound_at_boundary`, `sound_boundary_fraction`, `sound_other_dimension`, `sound_fraction_positive` and `sound_fraction_negative`). The packet and sound ids come from the registry and packet reports.
- **Kind**: `wire`, `semantic`.
- **Confidence**: high.

---

### `CMD-GIVE-011` Result and success output values

A command that fails during target resolution, strict validation or the limit check returns result 0 and success 0.
A parse error prevents the command run. It does not write the targets of `execute store`.
When `/give` succeeds, the result is the resolved target count (`N >= 1`). The success is 1.
This holds when inventories are full or the item is `minecraft:air`.
It also holds for the captured spectator targets. A dead player is not a target (`player-death.md`, PLD-DTH-007).

- **Provenance**: `black_box_confirmed` (`give.json`: `default`, `multiple`, `limit`, `per_target_limit`, `limit_inclusive`, `air`, `invalid_component`, `partial_survival`, `full_survival`, `cross_dimension`, `mixed_multi_target`, `dead_target`, `dead_target_full` and `parse_error_store`).
- **Kind**: `semantic`.
- **Confidence**: high.

---

### `CMD-GIVE-012` Success feedback and admin broadcast

The command reports one success message with the broadcast flag set.
For one target, the translation is `commands.give.success.single`.
Its arguments are the requested count, item text and target display name, in that order.
For more than one target, the translation is `commands.give.success.multiple`.
Its arguments are the requested count, item text and number of targets, in that order.

Delivery to the source and other operators follows CMDP-EXEC-004.
In particular, player feedback depends on `send_command_feedback`.
The target display name follows the shared text rules.
A console run shows the broadcast to an operator client as `chat.type.admin` (gray, italic).
Its arguments are `Server` and the success message.

- **Provenance**: `black_box_confirmed` (`give.json`: `client.single-default`, `client.multiple-targets`; the `chat` of the console steps `default` and `per_target_limit`). Also `black_box_confirmed` (`give_checks.json`: `feedback-on`, `feedback-off`, `feedback-off-console`). With `send_command_feedback` set to `false`, a player run sends no success message to the source and no `chat.type.admin` to the other operator. The console run then prints the success message on the console only. The cited shared rule ([commands-packet.md](commands-packet.md), `CMDP-EXEC-004`) keeps its own provenance (section 0.3).
- **Kind**: `wire`, `client agreement`.
- **Confidence**: high.

---

### `CMD-GIVE-013` `Item text` chat component format

Both success and count-limit messages use the item text. Its observable content is:

- The item name appears in brackets. A custom name or item name replaces the default name.
- A custom name has an italic parent style. An explicit style on the name can override it.
- For a non-air item, the effective rarity sets the bracket colour. It is white for common,
  yellow for uncommon, aqua for rare, and light purple for epic.
- When the player hovers over a non-air item, the client shows the item and its component patch.
  The item template and text form follow TXT-HOV-002 and `text-component.md`.
- The captured `air` messages show the air name without a colour or item hover event.

The capture records the text structure for each listed example. It does not require one
particular arrangement of text nodes when the same visible content and hover data result.

- **Provenance**: `black_box_confirmed` (`give.json`: `client.single-default`, `client.rarity-uncommon`, `client.rarity-rare`, `client.rarity-epic`, `client.custom-name`, `client.custom-name-styled`, `client.item-name`, `client.lore-mixed`).
  Also `black_box_confirmed` (`give.json`: `client.tooltip-hidden`, `client.removed-component`, `client.empty-brackets`, `client.modified-air`, `client.air-over-limit`, `client.toomanyitems-epic`).
  Also `source_suggested_black_box_confirmed` (inherited) ([item-stack.md](item-stack.md), `STK-SHP-010..014`; [text-component.md](text-component.md), `TXT-HOV-001..003`, `TXT-NBT-002`).
- **Kind**: `semantic`.
- **Confidence**: high for the captured cases; medium for inherited or general rules.

---

## 5. Intentional Deviations

This command has one intentional deviation, `D6` (creative overflow).
Its rule, reference behaviour, reason and test are in [D6](item-entity.md#111-intentional-deviations); `CMD-GIVE-008` applies it.

---

## 7. Unresolved

None.
