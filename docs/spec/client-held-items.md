# Held items, armour layers, and item visuals of the client: behavioural specification

Version: see `assets/minecraft/version.json`. Wire packet IDs: `assets/mcrs/reports/packets.json`.
Component IDs: `assets/mcrs/reports/registries.json`.

This document states how the client draws first-person arms and held items, third-person held items
and arm poses, humanoid armour layers, `minecraft:special` item models, potion colour mixing, and
enchantment glint selection. It complements `client-player-render.md`, `item-model.md`,
`arm-swing.md`, and `client-camera.md`. It does not prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Main hand** and **off hand**: the two held-item slots of a living entity (`equipment.md`,
  section 0).
- **Main arm**: `right` or `left`, as selected by the player option and sent in
  `client_information`. The main hand maps to the main arm; the off hand maps to the opposite arm.
- **Arm sign** (`s`): `+1` for the right arm and `−1` for the left arm.
- **Display context**: the context string passed to item model resolution. Held items use
  `firstperson_righthand`, `firstperson_lefthand`, `thirdperson_righthand`, and
  `thirdperson_lefthand`.
- **Equip height** (`h`): a `f32` value in `[0, 1]` for each hand. `1` places the arm or item at
  its resting position; `0` lowers it out of view.
- **Inverse arm height** (`q`): `swap_animation_scale × (1 − lerp(pt, h', h))`, where `h'` is the
  previous tick value and `pt` is the partial tick (`client-entities.md`, section 0.1).
- **Swing progress** (`a`): the normalized progress in `[0, 1]` of the active swing animation
  (`arm-swing.md`, `SWG-PKT-001`).
- **Use duration** (`u_max`): the total use duration in ticks of the active stack.
- **Use remaining** (`u_rem`): the remaining use ticks of the active stack.
- **Elapsed use ticks** (`t`): `u_max − (u_rem − pt + 1)`, the interpolated ticks elapsed since
  the current item use began.
- **Special model**: an item model of type `minecraft:special` that delegates rendering to a named
  special renderer instead of static baked cuboid quads.
- **Foil**: the animated enchantment glint overlay drawn over an item or armour layer.
- **Trim**: the decorative armour pattern and material pair in component `minecraft:trim`.

### 0.2 Provenance and kinds

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". Facts verified from `assets/mcrs/reports/registries.json` or
`assets/mcrs/reports/packets.json` carry `black_box_confirmed`. Behaviour read from the reference
without a live client run carries `source_suggested`.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CHI-1P` | first-person arm, held item, equip transition, and suppression |
| `CHI-3P` | third-person held item placement and arm poses |
| `CHI-ARM` | humanoid armour layers, leather dye, trim overlay, and glint |
| `CHI-SPC` | `minecraft:special` item model wrapper and registered types |
| `CHI-COL` | potion colour mixing and tint source |
| `CHI-FOIL` | enchantment glint override, enchantment check, and foil type |
| `CHI-DEV` | intentional deviations |
| `CHI-EXP` | verification experiments |

### 0.4 Component and packet IDs cited

All IDs below come from `assets/mcrs/reports/registries.json` and
`assets/mcrs/reports/packets.json`.

| Kind | Identifier | Protocol ID |
|------|------------|-------------|
| Component | `minecraft:enchantments` | `13` |
| Component | `minecraft:enchantment_glint_override` | `21` |
| Component | `minecraft:equippable` | `32` |
| Component | `minecraft:kinetic_weapon` | `39` |
| Component | `minecraft:stored_enchantments` | `46` |
| Component | `minecraft:dyed_color` | `48` |
| Component | `minecraft:map_id` | `49` |
| Component | `minecraft:potion_contents` | `54` |
| Component | `minecraft:trim` | `59` |
| Component | `minecraft:lodestone_tracker` | `70` |
| Component | `minecraft:profile` | `73` |
| Component | `minecraft:banner_patterns` | `75` |
| Component | `minecraft:base_color` | `76` |
| Component | `minecraft:pot_decorations` | `77` |
| Packet (clientbound) | `minecraft:set_equipment` | `105` |
| Packet (clientbound) | `minecraft:swing_animation` | `124` |

Provenance: `black_box_confirmed` (`assets/mcrs/reports/registries.json`,
`assets/mcrs/reports/packets.json`). Kind: wire. Confidence: high.

### 0.5 Scope

In scope: first-person hands and held items, third-person held items and humanoid arm poses,
humanoid armour layers (including dye tint, trims, and glint), `minecraft:special` item model
definitions, potion colour mixing, and enchantment glint selection.

Out of scope:
- player base body geometry, skin download, crouch base offsets, and inventory figure
  (`client-player-render.md`);
- server-side swing packet scheduling and cooldowns (`arm-swing.md`);
- camera placement, FOV, and mode switching (`client-camera.md`);
- `minecraft:component` condition and select models (`item-model.md`);
- wings/elytra layer geometry and worn-head/skull layer placement (boundaries stated in
  `CHI-ARM-006`).

---

## 1. First-person arms and held items

### CHI-1P-001: Visibility and suppression gates

- **Observer:** a player in first person.
- **Inputs:** camera mode (`client-camera.md`, `CCAM-VIEW-002`); HUD hidden state (F1 toggle);
  local player game mode; camera entity sleeping state; panoramic capture mode; scoping state
  (spyglass use in first person); invisibility state.
- **Behavior:**
  1. The client draws first-person hands and held items only when all of these conditions hold:
     - the client is not in panoramic mode;
     - the camera mode is first person;
     - the camera entity is not sleeping;
     - the HUD is not hidden (F1 off);
     - the local player game mode is not `spectator`.
  2. When the local player is scoping with a spyglass, neither hand nor item draws.
  3. An empty off hand never draws an arm.
  4. An empty main hand draws the bare player arm only when the local player is not invisible.
  5. When a player holds a map with `minecraft:map_id` (`49`), the hands holding the map draw only
     when the local player is not invisible; the map sheet itself still draws.
- **Postconditions:** toggling F1 hides both first-person arms and items immediately. In
  `spectator` mode, in third person, or while sleeping, zero first-person hands or items draw.

Provenance: `source_suggested_black_box_confirmed` (live `26.4`: right-hand sword, F1 hidden, spectator hidden, and bed sleeping hidden verified; spyglass scoping, empty invisible hand, and map rules remain `source_suggested`). Kind: semantic. Confidence: high. Experiment: `CHI-EXP-001`.

### CHI-1P-002: Display contexts and hand selection

- **Observer:** a player in first person holding items or resource packs with per-context display
  transforms.
- **Inputs:** `main_arm`; main-hand and off-hand stacks; active use state and used hand.
- **Behavior:**
  1. When `main_arm` is `right`, the main hand resolves with `firstperson_righthand` and the off
     hand resolves with `firstperson_lefthand`. When `main_arm` is `left`, the two contexts swap.
  2. Which hands draw follows these rules in order:
     - If neither hand holds `minecraft:bow` or `minecraft:crossbow`, draw both hands.
     - Else if the local player is not using an item: draw only the main hand when the main hand
       holds a charged `minecraft:crossbow`; otherwise draw both hands.
     - Else if the used item is `minecraft:bow` or `minecraft:crossbow`: draw only the used hand.
     - Else (using another item while a bow or crossbow is held): draw only the main hand when the
       used hand is `main` and the off hand holds a charged `minecraft:crossbow`; otherwise draw
       both hands.
  3. Before placing either hand, the client applies view-bob sway lag about X by
     `(view_pitch − x_bob) × 0.1` degrees and about Y by `(view_yaw − y_bob) × 0.1` degrees.
- **Postconditions:** drawing a bow or charging a crossbow hides the opposite hand in first person.
  A charged crossbow in the main hand hides the off hand while idle.

Provenance: `source_suggested_black_box_confirmed` (live `26.4`: right/left main arm contexts and bow-draw off-hand hiding verified). Kind: semantic. Confidence: high. Experiment: `CHI-EXP-001`.

### CHI-1P-003: Equip height transition and item swap

- **Observer:** a player switching slots, replacing stacks, or using an item in first person.
- **Inputs:** previous visible stack and current inventory stack for each hand; busy-hands state
  (for example paddling a boat); item swap scale (from attack cooldown, `1.0` for off hand);
  item model properties `hand_animation_on_swap` (default `true`) and `swap_animation_scale`
  (default `1.0`).
- **Behavior:**
  1. At each client tick, save `h' = h` for both hands.
  2. A visible stack is replaced immediately without a dip when the two stacks match while
     ignoring components marked to ignore swap animation (such as damage counters), or when the
     target item sets `hand_animation_on_swap` to `false`.
  3. If the hands are busy, clamp both heights to `[0, 1]` after subtracting `0.4`.
  4. Otherwise compute target height:
     - For the main hand: `0.0` if the visible stack differs from the current stack, else
       `swap_scale³`.
     - For the off hand: `0.0` if the visible stack differs from the current stack, else `1.0`.
     Move each height toward its target by at most `0.4` per tick (`clamp(target − h, −0.4, 0.4)`).
  5. After updating heights, if a hand height is strictly less than `0.1`, replace that visible
     stack with the current inventory stack.
  6. When an item finishes an action that triggers a reset in a hand, that hand height is set to
     `0.0`.
  7. In each frame, the hand transform receives inverse arm height
     `q = swap_animation_scale × (1 − lerp(pt, h', h))`.
- **Postconditions:** switching between two different items dips the old item down, swaps below
  `h = 0.1`, and raises the new item over 3 ticks at `0.4` per tick. Setting
  `hand_animation_on_swap` to `false` replaces the visual stack with no dip.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CHI-EXP-002`.

### CHI-1P-004: First-person empty arm and resting item transforms

- **Observer:** a player in first person.
- **Inputs:** arm sign `s` (`+1` right, `−1` left); inverse arm height `q`; active swing progress
  `a` and swing animation type (`whack`, `stab`, or `none`) from `arm-swing.md`, `SWG-PKT-001`.
- **Behavior:**
  1. **Empty main-hand arm:**
     - Define swing offsets `(tx, ty, tz)` before positioning the arm:
       - For `whack` swing: let `u = sqrt(a)`, `tx = −0.3 × sin(u × π)`,
         `ty = 0.4 × sin(u × 2π)`, `tz = −0.4 × sin(a × π)`.
       - For `stab` swing, `none` swing, or no swing: `tx = 0`, `ty = 0`, `tz = 0`.
     - Pre-swing translation: `(s × (tx + 0.64000005), ty − 0.6 − 0.6 × q, tz − 0.71999997)` and
       rotate Y by `s × 45°`.
     - After the pre-swing transform, for `whack` swing rotate Y by `s × sin(u × π) × 70°` and Z
       by `s × sin(a² × π) × (−20°)`; for `stab` swing apply the first-person stab transform of
       item 4.
     - After the swing step, translate `(−s × 1.0, 3.6, 3.5)`, rotate Z by `s × 120°`, X by `200°`,
       Y by `−s × 135°`, and translate `(s × 5.6, 0.0, 0.0)`.
     - Draw the right or left arm box with sleeve visibility taken from player skin state.
  2. **Resting held item:** translate `(s × 0.56, −0.52 − 0.6 × q, −0.72)`.
  3. **Held item `whack` swing:** let `u = sqrt(a)`. Translate
     `(s × (−0.4 × sin(u × π)), 0.2 × sin(u × 2π), −0.2 × sin(a × π))`. Rotate Y by
     `s × (45° − 20° × sin(a² × π))`, Z by `s × (−20° × sin(u × π))`, X by `−80° × sin(u × π)`,
     and Y by `−s × 45°`.
  4. **First-person `stab` swing:** let `p0 = ease_in_out_sine(clamp(a / 0.05, 0, 1))`,
     `p1 = ease_out_back(clamp((a − 0.05) / 0.15, 0, 1))`, and
     `p2 = ease_in_out_expo(clamp((a − 0.4) / 0.6, 0, 1))`. Translate
     `(s × 0.1 × (p0 − p1), −0.075 × (p0 − p2) + y_off, 0.65 × (p0 − p1))`. If rotation is enabled,
     rotate X by `−70° × (p0 − p2)`. Translate `(0, −y_off, −0.25 × (p2 − p1))`.
     Default arm and item stabs use `y_off = 0.0` with rotation enabled.
- **Postconditions:** `whack` sweeps across the view; `stab` thrusts forward along negative Z and
  retracts smoothly; `none` keeps the arm or item at its resting pose.

Provenance: `source_suggested_black_box_confirmed` (live `26.4`: sword whack sweep, diamond spear forward stab, and empty-hand swing trajectories verified qualitatively; exact angles remain from the reference). Kind: semantic. Confidence: high. Experiment: `CHI-EXP-001`.

### CHI-1P-005: First-person item use, maps, and spin attack

- **Observer:** a player in first person using an item, holding a map, or performing a riptide spin
  attack.
- **Inputs:** stack item and use animation; `u_max`; `u_rem`; elapsed use ticks `t` (section 0.1);
  `pt`; crossbow charge duration; camera pitch `x_rot`; off-hand emptiness (for maps).
- **Behavior:**
  1. **Map (`minecraft:map_id` present):**
     - If in the main hand with an empty off hand, draw the two-handed map tilted by
       `tilt = −cos(clamp(1 − x_rot / 45 + 0.1, 0, 1) × π) × 0.5 + 0.5`, translated
       `(0, 0.04 − 1.2 × q − 0.5 × tilt, −0.72)` and rotated X by `−85° × tilt`, with both bare
       arms if not invisible. Scale map by `2.0` before drawing the 128×128 surface with 7-unit
       border (`scale 0.38`, translate `(−0.5, −0.5, 0)`, scale `1/128`).
     - Otherwise draw the one-handed map offset `(s × 0.125, −0.125, 0)` with one bare arm (if not
       invisible) rotated Z by `s × 10°`, and the map translated `(s × 0.51, −0.08 − 1.2 × q, −0.75)`.
     - Use the checkerboard background when map pixel data is present, else the plain background.
  2. **Crossbow:** apply resting item transform. While charging (using and not charged), pull back
     along Z by `power × 0.04`, scale Z by `1 + power × 0.2`, and apply shake
     `sin((t − 0.1) × 1.3) × (power − 0.1) × 0.004` on Y when `power > 0.1` (`power = min(t /
     charge_duration, 1)`). When charged and idle in the main hand (`a < 0.001`), translate
     `(−s × 0.641864, 0, 0)` and rotate Y by `s × 10°`.
  3. **Eat or drink:** compute `curr = u_rem − pt + 1`, `scaled = curr / u_max`. If `scaled < 0.8`,
     translate Y by `|cos(curr / 4 × π) × 0.1|`. Compute `j = 1 − scaled²⁷`, translate
     `(s × 0.6 × j, −0.5 × j, 0)`, rotate Y by `s × 90° × j`, X by `10° × j`, Z by `s × 30° × j`,
     then apply resting item transform.
  4. **Block:** apply resting item transform. If the item is not a shield, translate
     `(−s × 0.14142136, 0.08, 0.14142136)` and rotate X `−102.25°`, Y `s × 13.365°`, Z `s × 78.05°`.
     A shield uses its own item model display transform with no extra block tilt.
  5. **Bow:** apply resting item transform, rotate into draw pose, compute
     `p = (t / 20)² / 3 + 2 × (t / 20) / 3` clamped to `[0, 1]`, apply shake above `0.1`, translate
     Z by `0.04 × p`, and scale Z by `1 + 0.2 × p`.
  6. **Trident:** apply resting item transform, raise into throw pose, compute `p = min(t / 10, 1)`,
     apply shake above `0.1`, translate Z by `0.2 × p`, and scale Z by `1 + 0.2 × p`.
  7. **Brush:** compute `scaled = 1 − ((u_rem % 10) − pt + 1) / 10` and swipe angle
     `−15° + 75° × cos(scaled × 2π)` around X.
  8. **Bundle:** apply resting item transform and the item `whack` swing transform.
  9. **Spear:** translate `(s × 0.56, −0.52, −0.72)` and apply kinetic weapon raise, sway, lower,
     raise-back, and hit-feedback offsets driven by `minecraft:kinetic_weapon`.
  10. **Riptide spin attack (not using item):** apply resting item transform, translate
      `(−s × 0.4, 0.8, 0.3)`, rotate Y by `s × 65°`, Z by `−s × 85°`.
- **Postconditions:** each active use animation replaces the idle swing transform for the used hand.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CHI-EXP-001`.

---

## 2. Third-person held items and arm poses

### CHI-3P-001: Display contexts and hand attachment

- **Observer:** a player viewing any humanoid entity or player in third person.
- **Inputs:** entity type, baby state, arm (`right` or `left`), held item stack (synchronized for
  remote players via `minecraft:set_equipment`, `105`), active swing, active use state, parent
  humanoid arm transform.
- **Behavior:**
  1. Resolve the right-arm item with `thirdperson_righthand` and the left-arm item with
     `thirdperson_lefthand`.
  2. When the arm item is empty, draw nothing.
  3. **Held-to-eye exception (players only):** if the player is using the item in that arm,
     `a < 1e-5`, and a head-held model exists (spyglass), attach the model to the clamped head
     bone (pitch clamped to `[−30°, +90°]`) offset by `(s × 2.5 / 16, −0.0625, 0)` instead of the
     arm.
  4. **Standard hand attachment:** apply the model transform to the arm bone (`right_arm` or
     `left_arm`), rotate X by `−90°`, rotate Y by `180°`, then translate by
     `(s × ox / 16, oy / 16, oz / 16)`:
     - Adult (and baby armour stand): `ox = 1.0`, `oy = 2.0`, `oz = −10.0`.
     - Baby (non-armour-stand): `ox = 0.0`, `oy = 1.0`, `oz = −4.5`.
  5. If the active swing matches this arm and its animation type is `stab`, apply the third-person
     spear stab item transform.
  6. If the arm has non-zero use ticks, apply the active arm pose item-use transform (spears apply
     kinetic weapon third-person motion).
- **Postconditions:** third-person held items follow arm rotation and crouching offsets.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CHI-EXP-003`.

### CHI-3P-002: Third-person arm pose selection for players

- **Observer:** a player viewing another player or the local player in third person.
- **Inputs:** main-hand and off-hand stacks; swinging state; used hand and remaining use ticks;
  main arm; item tag `minecraft:spears`.
- **Behavior:**
  1. Determine a candidate pose for each hand independently:
     - Empty stack: `empty`.
     - Not swinging, item is `minecraft:crossbow`, and crossbow is charged: `crossbow_hold`.
     - Hand is the actively used hand and `u_rem > 0`: map item use animation `block` → `block`,
       `bow` → `bow_and_arrow`, `trident` → `throw_trident`, `crossbow` → `crossbow_charge`,
       `spyglass` → `spyglass`, `toot_horn` → `toot_horn`, `brush` → `brush`, `spear` → `spear`.
     - Active `stab` swing on this arm, or item is in `#minecraft:spears`: `spear`.
     - Otherwise: `item`.
  2. If the main-hand pose is two-handed (`bow_and_arrow`, `crossbow_charge`, or `crossbow_hold`),
     override the off-hand pose to `empty` when the off hand is empty, else `item`.
  3. Map main-hand pose to the main arm and off-hand pose to the opposite arm.
- **Postconditions:** a charging crossbow or drawn bow suppresses an independent off-hand pose.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CHI-EXP-003`.

### CHI-3P-003: Arm pose rotations and body crouch/attack order

- **Observer:** a player viewing a humanoid model in third person.
- **Inputs:** head pitch/yaw (radians); arm walk rotations; crouching state; passenger state;
  active swing progress `a` and type; right/left arm poses.
- **Behavior:**
  1. Prioritize the actively used arm. Otherwise prioritize the main arm when the off-hand pose is
     two-handed; else prioritize the off-hand arm. Apply the prioritized arm pose first; apply the
     other arm pose only when the prioritized pose does not affect the off-hand pose
     (`bow_and_arrow`, `throw_trident`, `crossbow_charge`, `crossbow_hold` affect the off-hand pose).
  2. Apply arm pose rotations (angles in radians, `s = +1` right / `−1` left; `rx`, `ry`, `rz` are
     rotations about X, Y, Z):

| Pose | Two-handed | Affects off-hand | Arm rotation |
|------|------------|------------------|--------------|
| `empty` | no | no | `arm.ry = 0` |
| `item` | no | no | `arm.rx = arm.rx × 0.5 − π/10`; `arm.ry = 0` |
| `block` | no | no | `arm.rx = arm.rx × 0.5 − 0.9424779 + clamp(head.rx, −4π/9, 0.43633232)`; `arm.ry = −s × π/6 + clamp(head.ry, −π/6, π/6)` |
| `bow_and_arrow` | yes | yes | Both arms `rx = −π/2 + head.rx`; holding arm `ry = −0.1 × s + head.ry`; other arm `ry = 0.1 × s + head.ry + 0.4 × s` |
| `throw_trident` | no | yes | `arm.rx = arm.rx × 0.5 − π`; `arm.ry = 0` |
| `crossbow_charge` | yes | yes | Both arms pulled forward and inward by charge fraction |
| `crossbow_hold` | yes | yes | Both arms raised to aim with head yaw and pitch |
| `spyglass` | no | no | `arm.rx = clamp(head.rx − 1.9198622 − (crouch ? π/12 : 0), −2.4, 3.3)`; `arm.ry = head.ry − s × π/12` |
| `toot_horn` | no | no | `arm.rx = clamp(head.rx, −1.2, 1.2) − 1.4835298`; `arm.ry = head.ry − s × π/6` |
| `brush` | no | no | `arm.rx = arm.rx × 0.5 − π/5`; `arm.ry = 0` |
| `spear` | no | no | Aimed forward along head rotation clamped to yaw `[−60°, 60°]`, pitch `[−120°, 30°]`, plus kinetic use raise/sway when using |

  3. Apply third-person attack animation when `a > 0`: twist body Y by
     `(swing_arm == left ? −1 : 1) × 0.2 × sin(sqrt(a) × 2π)`, orbit arm shoulder pivots around the
     twisted torso, and add `body.ry` to both arm Y rotations and `left_arm.rx`. For `whack`,
     subtract `sin(ease_out_quart(a) × π) × 1.2 + sin(a × π) × −(head.rx − 0.7) × 0.75` from the
     swinging arm X rotation, add `2 × body.ry` to its Y rotation, and add
     `sin(a × π) × (−0.4)` to its Z rotation. For `stab`, apply the third-person stab swing curve.
  4. Apply crouching adjustments after attack animation: `body.rx = 0.5`, both arms
     `rx += 0.4` and `y += 3.2`, legs `z += 4.0`, `head.y += 4.2`, `body.y += 3.2`.
     These offsets are in Y-down model units (radians for angles). `client-player-render.md`
     (`CPR-POSE-003`, provenance `design`) expresses the equivalent pose in Y-up file-space degrees
     and units and folds the 2-unit crouch drop into the part offsets (`head`: `−6.2`, `body`/arms:
     `−5.2`, legs: `−2.0`), whereas `CHI-3P-003` uses the base model coordinates prior to the
     separate 2-unit crouch translation.
  5. Apply idle breathing bob to each arm whose pose is not `spyglass`.
- **Postconditions:** each arm pose matches the visible third-person stance for standing, sneaking,
  attacking, and item use.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CHI-EXP-003`.

---

## 3. Armour layers

### CHI-ARM-001: Slot eligibility and render suppression

- **Observer:** a player viewing a player or humanoid entity wearing armour.
- **Inputs:** stacks in slots `chest`, `legs`, `feet`, and `head` (synchronized for remote players
  via `minecraft:set_equipment`, `105`); entity `spectator` state.
- **Behavior:**
  1. For a player whose state is `spectator`, no entity layers (armour, held items, cape, elytra,
     custom head) draw (`client-camera.md`, `CCAM-VIEW-002`).
  2. For each slot in order `chest`, `legs`, `feet`, `head`, the armour layer draws a stack only
     when both conditions hold:
     - the stack has component `minecraft:equippable` (`32`) with a present `asset_id`;
     - `equippable.slot` equals the slot being drawn.
- **Postconditions:** an item without `asset_id` (such as a carved pumpkin or skull) does not draw
  in the humanoid armour layer.

Provenance: `source_suggested_black_box_confirmed` (live `26.4`: spectator suppression verified). Kind: semantic. Confidence: high. Experiment: `CHI-EXP-004`.

### CHI-ARM-002: Inner, outer, and baby layer selection

- **Observer:** a player viewing armour worn by an adult or baby humanoid.
- **Inputs:** equipment slot; entity baby state and entity type; `equippable.asset_id`.
- **Behavior:**
  1. Select the equipment layer type:
     - If the entity is a baby and not an armour stand: `humanoid_baby`.
     - Else if the slot is `legs`: `humanoid_leggings` (inner armour layer).
     - Else (`head`, `chest`, `feet`): `humanoid` (outer armour layer).
  2. Retain only the body parts assigned to the slot:
     - Adult `head`: `head` (and its child `hat`).
     - Adult `chest`: `body`, `left_arm`, `right_arm`.
     - Adult `legs`: `body`, `left_leg`, `right_leg`.
     - Adult `feet`: `left_leg`, `right_leg`.
     - Baby `legs`: `waist`, `left_leg`, `right_leg`; baby `feet`: `left_foot`, `right_foot`.
  3. Look up the equipment asset definition for `asset_id` and fetch its layer list for the
     selected layer type. If the list is empty, draw nothing for that slot.
  4. Resolve each layer texture path as
     `textures/entity/equipment/<layer_type>/<layer_texture_id>.png`.
- **Postconditions:** leggings draw with the inner model under outer boots and chestplates.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CHI-EXP-004`.

### CHI-ARM-003: Leather dye tint

- **Observer:** a player viewing dyeable armour (such as leather armour).
- **Inputs:** layer dyeability descriptor (optional `color_when_undyed`); stack component
  `minecraft:dyed_color` (`48`).
- **Behavior:**
  1. If a layer is not dyeable, draw it with untinted white (`0xFFFFFFFF`).
  2. If a layer is dyeable:
     - Read the dye colour from `minecraft:dyed_color` (default `0` when absent).
     - If the stack has a non-zero dye colour, tint the layer with that opaque colour.
     - Else if the layer specifies `color_when_undyed`, tint with that opaque colour. The vanilla
       leather default is `0xFFA06540` (decimal `-6265536`).
     - Else skip drawing that layer (used for dye-only overlay layers).
- **Postconditions:** undyed leather armour displays brown (`0xFFA06540`), and dyed leather armour
  displays its exact `minecraft:dyed_color` RGB value with opaque alpha.

Provenance: `source_suggested_black_box_confirmed` (live `26.4`: undyed brown leather and `0xFF0000` dyed red leather verified). Kind: semantic. Confidence: high. Experiment: `CHI-EXP-004`.

### CHI-ARM-004: Trim overlay

- **Observer:** a player viewing trimmed armour.
- **Inputs:** stack component `minecraft:trim` (`59`) containing `pattern` and `material`; layer
  type; equipment asset `trim_overrides` list.
- **Behavior:**
  1. Trim overlays apply when `minecraft:trim` is present and the layer type is not `humanoid_baby`.
  2. Start with `texture_id = pattern.asset_id` and `palette_id = material.palette_id`.
  3. Check `trim_overrides` in order; on the first matching predicate, replace `texture_id` if
     specified and replace `palette_id` with the override value (or none if absent).
  4. Build the base texture path `trims/entity/<layer_type>/<texture_id>`.
  5. If a palette ID is present, apply the paletted trim texture manager; otherwise load
     `textures/trims/entity/<layer_type>/<texture_id>.png` directly without palette remapping.
  6. Draw the trim layer after all base armour layers with untinted white (`0xFFFFFFFF`) and the
     pattern decal setting.
- **Postconditions:** matching trim overrides (such as matching material on the same armour set)
  select darker or alternate trim textures instead of the default palette lookup.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CHI-EXP-004`.

### CHI-ARM-005: Armour foil glint

- **Observer:** a player viewing enchanted armour.
- **Inputs:** foil flag from `CHI-FOIL-001`; presence of a rendered trim (`has_trim`).
- **Behavior:**
  1. If `has_foil` is true and `has_trim` is false, draw the first rendered base armour layer with
     the armour cutout glint shader and draw all subsequent base layers without glint.
  2. If `has_foil` is true and `has_trim` is true, draw all base layers and the trim layer without
     the base glint shader, then draw one final trimmed-armour glint pass over the model after the
     trim layer.
- **Postconditions:** enchanted trimmed armour shows glint over both armour and trim without
  doubling glint intensity on the base layers.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CHI-EXP-004`.

### CHI-ARM-006: Boundaries with elytra and worn skulls

- **Observer:** a contributor or player checking which wearable items belong to this specification.
- **Inputs:** wearable items in `chest` and `head`.
- **Behavior:**
  1. **Elytra / wings:** elytra render in a dedicated wings layer using equipment layer type `wings`
     rather than `humanoid`. Wing geometry and glide animation are out of scope of this document.
  2. **Worn skulls and custom heads:** blocks/items worn in the `head` slot without a humanoid
     armour `asset_id` (player heads, mob skulls, carved pumpkins) render in the custom head layer
     attached to the head bone. That layer is out of scope of this document.
  3. **Cape:** player capes render in the dedicated cape layer and are out of scope.
- **Postconditions:** `CHI-ARM-001` through `CHI-ARM-005` govern only humanoid armour layers.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CHI-EXP-004`.

---

## 4. Special item models (`minecraft:special`)

### CHI-SPC-001: Wrapper fields and missing-model fallback

- **Observer:** a player holding a special item, or a resource pack defining `minecraft:special`.
- **Inputs:** an item model JSON object with `"type": "minecraft:special"`.
- **Behavior:**
  1. The wrapper accepts these fields:
     - `base` (required): identifier of a model supplying display transforms and particle metadata;
     - `transformation` (optional): affine transform composed onto the model transform;
     - `model` (required): special model definition object containing `type` and its type fields.
  2. On bake, if the special model type cannot bake (for example an unknown kind or missing
     required resource), the client substitutes the missing item model (`item-model.md`, section
     0.1; `block-model-resolution.md`, `BMR-MODEL-007`) with the composed transform.
  3. On resolve, if the stack has foil (`CHI-FOIL-001`), the wrapper sets the layer foil type to
     `standard` (`CHI-FOIL-002`) and marks the item render state as animated.
  4. The special model extracts any dynamic per-stack argument (table in `CHI-SPC-002`) and passes
     it to the special renderer together with the composed transform, light, overlay, foil flag,
     and outline colour.
- **Postconditions:** invalid or unbakeable special definitions degrade to the missing item model
  instead of crashing the client.

Provenance: `source_suggested_black_box_confirmed` (live `26.4`: unrecognized special type logged a parse error and rendered the missing purple-black cube fallback). Kind: semantic. Confidence: high. Experiment: `CHI-EXP-005`.

### CHI-SPC-002: Registered `minecraft:special` types

- **Observer:** a player or resource pack using any `minecraft:special` item model type.
- **Inputs:** the `model` object inside a `minecraft:special` wrapper and the rendered item stack.
- **Behavior:** the special model type registry defines these types:

| Special type | JSON fields (with defaults) | Dynamic stack component | Notes |
|--------------|-----------------------------|-------------------------|-------|
| `minecraft:banner` | `color` (required, dye colour); `attachment` (optional, `"ground"` or `"wall"`, default `"ground"`) | `minecraft:banner_patterns` (`75`) | Defaults missing patterns to empty |
| `minecraft:bell` | none | none | Static bell model |
| `minecraft:book` | `open_angle` (float, required); `page1` (float, required); `page2` (float, required) | none | Open book pose parameters |
| `minecraft:chest` | `texture` (identifier, required); `openness` (float, default `0.0`); `chest_type` (optional, default `"single"`) | none | Supports single/left/right chest shapes; draws no foil overlay even when the item has foil |
| `minecraft:conduit` | none | none | Renders conduit shell model; ignores foil flag |
| `minecraft:copper_golem_statue` | `texture` (identifier, required); `pose` (`"standing"`, `"sitting"`, `"running"`, or `"star"`, required) | none | Copper golem statue item model |
| `minecraft:decorated_pot` | none | `minecraft:pot_decorations` (`77`) | Defaults missing decorations to empty |
| `minecraft:end_cube` | `effect` (`"portal"` or `"gateway"`, required) | none | Uses end portal or end gateway surface effect |
| `minecraft:head` | `kind` (`"skeleton"`, `"wither_skeleton"`, `"player"`, `"zombie"`, `"creeper"`, `"piglin"`, or `"dragon"`, required); `texture` (identifier, optional); `animation` (float, default `0.0`) | none | Returns missing model fallback when skull model cannot be created |
| `minecraft:player_head` | none | `minecraft:profile` (`73`) | Uses cached skin for the profile, or default skin when absent |
| `minecraft:shield` | none | `minecraft:banner_patterns` (`75`), `minecraft:base_color` (`76`) | Uses patterned shield base when patterns are non-empty or `base_color` is present; defaults pattern base colour to `white`; supports solid and patterned glint |
| `minecraft:shulker_box` | `texture` (identifier, required); `openness` (float, default `0.0`) | none | Renders shulker box model with lid openness; ignores foil flag |
| `minecraft:trident` | none | none | Renders trident model with foil support |

  - **Bed note:** beds do not use a `minecraft:special` type in this version. Bed item models use
    `minecraft:composite` combining `minecraft:block/<color>_bed_head` and
    `minecraft:block/<color>_bed_foot` with translation `[0.0, 0.0, 1.0]`.
  - **Fallback behaviour:** an unrecognized `type` in `model` fails item model decoding and the
    item draws the missing item model (`item-model.md`, `IMD-COND-004`). An unbakeable instance
    falls back per `CHI-SPC-001`, item 2.
- **Postconditions:** chest, shield, banner, head/player head, trident, conduit, decorated pot, and
  shulker box items all derive geometry and textures from data-driven item model JSON and stack
  components.

Provenance: `source_suggested_black_box_confirmed` (live `26.4`: chest, patterned shield, banner, skeleton skull, player head, trident, conduit, decorated pot with `pot_decorations` side map, shulker box, red bed, and missing-model fallback verified; `CHIQ-001` no-glint confirmed on enchanted chest, conduit, and shulker box). Kind: semantic. Confidence: high. Experiment: `CHI-EXP-005`.

---

## 5. Potion colour mixing

### CHI-COL-001: Potion contents colour formula

- **Observer:** a player viewing a potion, splash potion, lingering potion, or tipped arrow.
- **Inputs:** stack component `minecraft:potion_contents` (`54`) with optional `potion`, optional
  `custom_color`, and `custom_effects` list; caller default RGB colour.
- **Behavior:**
  1. If `custom_color` is present, return `custom_color`.
  2. Otherwise gather all effects: the effects of `potion` (if present) followed by all entries of
     `custom_effects`.
  3. Filter to visible effects only. Initialize `r = g = b = total_weight = 0`.
  4. For each visible effect:
     - Let `w = amplifier + 1`.
     - Let `c` be the RGB colour of the effect type.
     - Add `w × red(c)` to `r`, `w × green(c)` to `g`, `w × blue(c)` to `b`, and `w` to
       `total_weight`.
  5. If `total_weight == 0`, return the caller default colour.
  6. Otherwise return opaque RGB `(r / total_weight, g / total_weight, b / total_weight)` using
     truncating integer division per channel.
  7. The base potion default colour when none is supplied is `0xFF385DC6` (decimal `-13083194`).
- **Postconditions:** water bottles and potions with no visible effects display `0xFF385DC6`.
  Custom colours always override effect mixing. Hidden effects contribute zero weight.

Provenance: `source_suggested_black_box_confirmed` (live `26.4` framebuffer RGB samples: water `#385DC6`, `custom_color` red `#FF0000`, mixed speed amplifier 0 + strength amplifier 2 + hidden invisibility `#CCD03F`). Kind: semantic. Confidence: high. Experiment: `CHI-EXP-006`.

### CHI-COL-002: `minecraft:potion` item tint source

- **Observer:** a player or resource pack tinting an item layer with tint source `minecraft:potion`.
- **Inputs:** tint source field `default` (required RGB integer in JSON; `0xFF385DC6` when no
  default is configured); item stack.
- **Behavior:**
  1. If the stack has `minecraft:potion_contents` (`54`), evaluate `CHI-COL-001` with `default` and
     force alpha to `0xFF` (opaque).
  2. If the stack lacks `minecraft:potion_contents`, return `default` with alpha forced to `0xFF`.
- **Postconditions:** potion tint values always output opaque ARGB colours with alpha `255`.

Provenance: `source_suggested_black_box_confirmed` (live `26.4` framebuffer RGB samples match `#385DC6`, `#FF0000`, and `#CCD03F`). Kind: semantic. Confidence: high. Experiment: `CHI-EXP-006`.

---

## 6. Enchantment glint and foil

### CHI-FOIL-001: Foil presence rule

- **Observer:** a player viewing an item in first person, third person, inventory, or as armour.
- **Inputs:** stack component `minecraft:enchantment_glint_override` (`21`); stack component
  `minecraft:enchantments` (`13`); stack item type and `minecraft:lodestone_tracker` (`70`).
- **Behavior:**
  1. If `minecraft:enchantment_glint_override` is present, its boolean value decides foil
     presence directly (`true` enables foil, `false` disables foil).
  2. Otherwise, foil is present if the item default is true:
     - For `minecraft:compass`: `minecraft:lodestone_tracker` is present OR `minecraft:enchantments`
       is non-empty.
     - For every other item: `minecraft:enchantments` is non-empty.
  3. `minecraft:stored_enchantments` alone does not trigger foil; enchanted books carry
     `enchantment_glint_override: true` in their item prototype components.
- **Postconditions:** an item with `enchantment_glint_override: false` suppresses glint even when
  enchanted. A non-compass item with `enchantments` non-empty shows glint without any hardcoded
  item-ID list.

Provenance: `source_suggested_black_box_confirmed` (live `26.4`: plain compass without glint, lodestone compass with glint, enchanted sword with glint, `enchantment_glint_override: false` suppressing glint, and `enchantment_glint_override: true` adding glint to a stick verified). Kind: semantic. Confidence: high. Experiment: `CHI-EXP-007`.

### CHI-FOIL-002: Foil type selection

- **Observer:** a player viewing an item that passes `CHI-FOIL-001`.
- **Inputs:** resolved item model type (cuboid vs special); item tags and ID.
- **Behavior:**
  1. On cuboid item models, select `special` foil when the item is in item tag
     `#minecraft:compasses` or is `minecraft:clock`; otherwise select `standard` foil.
  2. On `minecraft:special` item models, always select `standard` foil.
  3. Whenever a layer receives a foil type other than `none`, mark the item render state as
     animated.
- **Postconditions:** glint animation uses the specialized UV transform on compasses and clocks,
  and the standard glint shader on all other items.

Provenance: `source_suggested_black_box_confirmed` (live `26.4`: compass and standard item foil behaviour verified; clock UV transform and special-model foil omission match `CHIQ-001`). Kind: semantic. Confidence: high. Experiment: `CHI-EXP-007`.

---

## 7. Known vanilla quirks

- **CHIQ-001: Foil ignored by some special item renderers.** In `CHI-SPC-002`, `chest`, `conduit`,
  and `shulker_box` accept the foil boolean during special submission but do not emit a glint pass.
  **Observer:** a player holding an enchanted chest, conduit, or shulker box. **Decision:** none
  yet (tracked as open question in section 10). **Bug reference:** none.

---

## 8. Intentional deviations

None.

---

## 9. Experiments

All experiments below ran on a live client of the version in `assets/minecraft/version.json` with a
local flat-world server and a small test resource pack (overriding `minecraft:paper` with
`"hand_animation_on_swap": false` and `minecraft:poppy` with an unknown `minecraft:special` type):

- **CHI-EXP-001** (first-person suppression, hand selection, and swing) — **partially confirmed**:
  1. Right-hand diamond sword visible in first person; F1 hides HUD and held item; `spectator` hides
     HUD and held item; sleeping in a bed hides first-person hands and held items.
  2. Holding a bow idle keeps the off-hand stone visible; drawing the bow hides the off hand.
  3. Diamond sword produces a sweeping whack motion, diamond spear thrusts forward, empty hand
     swings, and setting `mainHand` to `left` draws the sword on the left side.
  4. Not captured in this run: spyglass scoping, empty-hand invisibility, and map holding.
- **CHI-EXP-002** (equip height transition) — **observed discrepancy (`CHI-U4`)**:
  1. Switching `diamond_sword` → `emerald` dips the item down and raises it back.
  2. Switching between two differently-named stacks of `paper` (`hand_animation_on_swap: false`)
     keeps the item at rest with no dip.
  3. Switching `diamond_sword` (`hand_animation_on_swap: true`) → `paper`
     (`hand_animation_on_swap: false`) still dipped, indicating the swap check compares against the
     replaced item or requires matching items before skipping the animation. Kept as
     `source_suggested` pending follow-up (`CHI-U4`).
- **CHI-EXP-003** (third-person arm poses) — **qualitatively observed**:
  1. Third-person front captures show empty, stick, shield block, bow draw, crossbow
     charge/charged, trident raise, spyglass, goat horn, brush, spear, and crouch poses.
  2. System screenshot chat text overlapped the lower torso on those frames; exact per-frame angles
     remain tracked under `CHI-U2`.
- **CHI-EXP-004** (armour layers, dye, trim, glint) — **partially confirmed**:
  1. Undyed leather displays brown (`#A06540`), dyed leather (`0xFF0000`) displays red, trimmed
     enchanted diamond armour displays gold trim and glint, and `spectator` hides all armour layers.
  2. Inner-legging overlap and baby armour remain `source_suggested` pending unobstructed captures.
- **CHI-EXP-005** (special item models) — **confirmed**:
  1. Chest, patterned shield (red base, white cross), red banner (yellow circle), skeleton skull,
     player head, trident, conduit, decorated pot (with `pot_decorations` encoded as a side map of
     item stacks in `26.4`), blue shulker box, and red bed all render as expected.
  2. The invalid `minecraft:special` type on `minecraft:poppy` logged a parse error and rendered
     the missing purple-black cube fallback.
- **CHI-EXP-006** (potion colour mixing) — **confirmed**:
  1. Direct framebuffer RGB samples from the scaled GUI liquid pixels matched exactly: water bottle
     `#385DC6`, `custom_color: 16711680` `#FF0000`, and mixed `speed` (amplifier `0`) + `strength`
     (amplifier `2`) + hidden `invisibility` (`show_particles: false`) `#CCD03F`.
- **CHI-EXP-007** (enchantment glint override and foil) — **confirmed**:
  1. Plain compass has no glint; lodestone compass shows glint; enchanted diamond sword shows glint;
     enchanted sword with `enchantment_glint_override: false` has no glint; plain stick with
     `enchantment_glint_override: true` shows glint.
  2. Enchanted chest, conduit, and shulker box show no glint, confirming `CHIQ-001`.

---

## 10. Unresolved

1. **CHI-U1: `CHIQ-001` quirk decision.** Live `26.4` confirmed that enchanted `chest`, `conduit`,
   and `shulker_box` special items omit glint. Decide whether to keep vanilla parity or apply glint
   as a deviation.
2. **CHI-U2: Crossbow charge arm pose constants.** Exact per-frame angles for third-person
   crossbow charging and holding poses are summarized qualitatively in `CHI-3P-003`; record exact
   radians if parity screenshots diverge.
3. **CHI-U3: Remaining sub-cases.** `CHI-EXP-001` (spyglass scope, empty invisible hand, maps),
   `CHI-EXP-003` (unobstructed side/front angles), `CHI-EXP-004` (inner-legging order and baby
   armour), and `CHI-1P-005` (all active item-use animations) have not been measured pixel-for-pixel
   on a live client yet.
4. **CHI-U4: `hand_animation_on_swap: false` cross-item swap.** In live `26.4`, switching
   `paper[A]` → `paper[B]` skipped the dip, while switching `diamond_sword` → `paper[A]` still
   dipped. Clarify whether the swap skip requires matching item IDs or reads the outgoing item's
   flag, and update `CHI-1P-003` accordingly.
