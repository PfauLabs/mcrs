# Mob entities and entity tracking

Version: see `assets/minecraft/version.json`.

This document states how a mob exists in a dimension world, how the `summon` command makes one,
and how the server sends the entities that are not players to the clients. It states the
selection of the clients that see an entity, the packets that make an entity appear, the entity
data, the position and rotation updates, and the removal.

The motion of a mob is the walker tick of `entity-physics.md` (PHY-ORD-002). The architecture of
the muxer is `replication.md` (REPL). This document states only behaviour and the choices that the
architecture can make. It does not prescribe the code.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla server**, **clientbound**, **serverbound**: as `login.md`,
  section 0.1, defines them.
- **Tick**, **entity**, **living entity**, **position**, **velocity**, **box**, **dimensions**,
  **on-ground flag**, **server-simulated entity**: as `entity-physics.md`, section 0.1, defines
  them.
- **Viewer**, **subject**, **tile**, **delta base**, **spawn bundle**: as `replication.md`,
  section 1, defines them.
- **Mob**: a server-simulated living entity that is not a player and not an armor stand, for
  example a zombified piglin.
- **Entity type**: an entry of the registry `minecraft:entity_type`.
- **Type data**: the values that an entity type gives to each entity of the type (section 1).
- **Network id**: the integer that names an entity on the wire (TRK-ID-001). It names the entity
  only inside its dimension. A player keeps one network id in all dimensions (TRK-ID-003).
- **Tracker**: the state that the server keeps for one subject to send it to viewers. A subject
  has one tracker. All viewers of the subject share it.
- **Tracker tick**: one run of the tracker of a subject. The tracker counts its ticks from 0. The
  first tracker tick is the tick in which the server starts to track the subject. A tracker ticks
  in each tick in which the row of the subject ticks in the entity pass.
- **Update**: a tracker tick in which the tracker sends the state of the subject (TRK-UPD-001).
- **Update interval**: the number of tracker ticks between two updates, as type data gives it.
- **Tracking range**: the largest horizontal distance at which a viewer sees a subject
  (TRK-RNG-001).
- **Pairing**: the state of one viewer that sees one subject. A pairing starts with the spawn
  bundle and ends with the removal.
- **Position base**: the position that the viewers of a subject last received. A relative move
  starts from it.
- **Packed angle**: an angle in one byte, 256 units for a full turn (TRK-WIRE-004).
- **Entity data**: the list of values of an entity that the client shows, for example the health
  and the pose. Each value has an index and a serializer.
- **Serializer**: the codec of one entity data value. Its id is on the wire.
- **Default value**: the value that an entity data entry has when the entity is made.
- **Dirty entry**: an entity data entry that changed after the tracker last sent it.
- **Syncable attribute**: an attribute that the server sends to the client.
- **First spawn setup**: the random setup of a new mob of the type, for example its equipment
  (section 3.1).
- **Hook**: a rule whose input no system of G1 produces. G1 does not implement a hook; the system
  that produces the input implements it.
- **Display name**: as `command-execute.md`, section 0, defines it.
- **Spawnable bounds**: as `command-teleport.md`, section 0, defines them.

### 0.2 Provenance

The labels of `entity-physics.md`, section 0.2, apply. `black_box_confirmed` and
`source_suggested_black_box_confirmed` refer to the experiments of section 13. Each rule
states its kind as `docs/spec/README.md` defines the kinds.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TRK-TYPE` | type data |
| `TRK-LIFE` | the life cycle of a mob |
| `TRK-ID` | the network ids |
| `TRK-SUM` | the `summon` command |
| `TRK-RNG` | the selection of the viewers |
| `TRK-SPN` | the spawn bundle |
| `TRK-DATA` | entity data and attributes |
| `TRK-UPD` | updates |
| `TRK-WIRE` | the encodings of the update packets |
| `TRK-REM` | the removal |
| `TRK-CLI` | the client behaviour that the rules use |
| `TRK-DEV` | intentional deviations |

### 0.4 Scope

This document states:

- a mob in the rows of the entity pass, its type data and its attributes;
- the add of a mob by the `summon` command, and the add and the removal of a mob by another system;
- the network ids of all entities, players included;
- the `summon` command with the forms that section 3 lists;
- the replication of each entity that is not a player: tracking range, spawn bundle, entity data
  of the base entries, of the zombified piglin and of the four farm animals of `mob-animals.md`,
  updates, head rotation and removal;
- the type data, the entity data and the `summon` keys of the pig, the cow, the sheep and the
  chicken. `mob-animals.md` (ANIM) states their behaviour;
- the type data and the entity data layout of the twelve land mobs of TRK-TYPE-006. Their
  behaviour is out of scope;
- the type data, the entity data layout and the tracker of the types that the client simulates:
  item, falling block, primed TNT, experience orb, and the projectiles as classes (section 7.1).

These subjects are out of scope:

| Subject | Reason |
|---------|--------|
| The first spawn setup of a type (equipment, baby, variant, own bonuses) | TRK-SUM-011 states the values of each mob, and it names the document of each type that has more. TRK-DEV-001 lists what a mob of `summon` does not get. |
| A key of the `nbt` argument of `summon` that no rule of TRK-SUM-003 allows | No step needs it. TRK-DEV-002 records the rejection. |
| Health changes, damage, death and the death animation | `entity-damage.md`. TRK-LIFE-004 states only the removal. |
| AI, goals, look control and head turns of a mob | `mob-goals.md`. This document sends the rotations that the row holds. |
| Save and load of mobs, and the removal of a mob when its column unloads | Out of scope, except step 5 of TRK-LIFE-006. A row in a section that is not loaded does not tick. |
| The meaning of the entity data of the types of TRK-TYPE-005, and the behaviour that sets their "needs sync" mark | `item-entity.md` (also PHY-CMP-026), `falling-block.md`, `explosions.md`, `experience.md` and `projectiles.md`. TRK-TYPE-005 gives only the layout. |
| The client simulation of the types of TRK-TYPE-005 | A separate client specification. TRK-CLI-003 and TRK-CLI-004 state only what a player sees of a server rule. |
| The acceleration power of an accelerated projectile, and the projectiles that are not in TRK-TYPE-005 (shulker bullet, fishing bobber, firework rocket, eye of ender) | No step needs them. TRK-UPD-014 has the hook. |
| Passengers, leashes, minecarts on rails, item frames | No mob of the farm uses them. Their packets have hooks in TRK-SPN-001 and TRK-UPD-002. |
| Teams and the team colour of a name | No team exists in the server. |
| The kill of a mob by a command, and mobs as targets of a selector | `command-kill.md` states `kill`. A kill of a mob is a hit and a death (`entity-damage.md`), not a removal request (TRK-LIFE-004). `argument-entity.md`, ARG-ENT-013, states how a selector finds mobs. |
| The move of a mob by `tp` | `command-teleport.md` states it. |
| The difficulty of a world | `difficulty.md`. TRK-SUM-002 states the peaceful check of `summon`. |
| The on-ground flag of the moves of a player subject | `replication.md` owns the player codec. Section 12, U4, records the gap. |

## 1. Type data

**TRK-TYPE-001** (`source_suggested`, semantic, confidence: high). Each entity type has this type
data:

| Field | Meaning |
|-------|---------|
| wire id | the protocol id of the type in `minecraft:entity_type` |
| category of motion | the category of PHY-ORD-005 |
| dimensions | width, height and eye height of the `standing` pose; fixed or scalable |
| client tracking range | in columns; 0 means that the server never tracks the type |
| update interval | in tracker ticks; "none" means no periodic update |
| summonable | false for a type that `summon` must not make (TRK-SUM-009) |
| allowed in peaceful | false for a type that cannot exist in a peaceful world |
| tracks velocity | true when each update compares the velocity (TRK-UPD-007) |
| default attributes | the base value of each attribute that an entity of the type has |
| entity data layout | the entries of section 6, by the chain of the type |

The default values are: client tracking range 5, update interval 3, summonable true, allowed in
peaceful true, tracks velocity true. The types `player` and `fishing_bobber` are not summonable.
These types do not track velocity: `player`, `bat`, `wither`, `llama_spit`,
`end_crystal`, `evoker_fangs`, `item_frame`, `glow_item_frame`, `leash_knot`, `painting` and
`cushion`. The type artefact
(`crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`) states
"summonable" of each type in its field `summonable`, and "allowed in peaceful" in
`allowed_in_peaceful`. For a type that can be a baby, the field `baby` gives the size and the age
scale of its standing baby at scale 1. The size is the width, the height and the eye height. The
baby of an armor stand is a small armor stand. The type data has one more field, "fire immune". G1 does not read "fire immune". G2 adds the fields fire-immune,
the base `armor` and the hit kind (`default_attributes` of the fixture `crates/data/entity/mcrs_minecraft_entity/tests/fixtures/vanilla/attributes.json`); the
zombified piglin is fire-immune, with the armor 2 and the normal hit kind.

**TRK-TYPE-002** (`source_suggested_black_box_confirmed`, wire, confidence: high). The types of
the farm have these values.

| Type | Wire id | Category | Width × height | Eye height | Range | Interval |
|------|---------|----------|----------------|------------|-------|----------|
| `minecraft:zombified_piglin` | 160 | walker | `0.6F × 1.95F`, scalable | `1.79F` | 8 | 3 |
| `minecraft:player` | (registry) | player | `0.6F × 1.8F` | `1.62F` | 32 | 2 |
| `minecraft:pig` | 103 | walker | `0.9F × 0.9F`, scalable | `0.765F` | 10 | 3 |
| `minecraft:cow` | 30 | walker | `0.9F × 1.4F`, scalable | `1.3F` | 10 | 3 |
| `minecraft:sheep` | 116 | walker | `0.9F × 1.3F`, scalable | `1.235F` | 10 | 3 |
| `minecraft:chicken` | 26 | walker | `0.4F × 0.7F`, scalable | `0.644F` | 10 | 3 |
| `minecraft:cat` | 21 | walker | `0.6F × 0.7F`, scalable | `0.35F` | 8 | 3 |

The player is not summonable. The zombified piglin is a walker with these dimensions. Its step
height is the attribute `step_height` with the base of the type, 0.6 (PHY-STP-001). `client-entities.md`,
CENTS-RIDE-010, states the box and the eye height of a baby. `summon` makes no baby zombified piglin
(TRK-DEV-001).

The four farm animals are summonable and are not fire immune. Their step height is the attribute
`step_height` with the base of the type, 0.6 (PHY-STP-001), and their base `armor` is 0. A baby animal has the dimensions of `mob-animals.md`,
ANIM-TYPE-001, not the adult dimensions times an age scale. The type artefact
(`crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`) confirms the width, the
height, the eye height, the range and the interval of the four types. The wire ids come from
`assets/mcrs/reports/registries.json`.

The cat is a tame animal, not a farm animal. It is summonable, not fire immune, and it tracks
velocity. Its eye height is data, not `0.85F` times the height. Its adult passenger attachment point
is `(0, 0.5125F, 0)`. `client-entities.md`, CENTS-RIDE-010, states the box, the eye height and the
passenger attachment point of a baby cat. Each baby dimension is scalable. The wolf is a tame animal
as well, and `mob-wolf.md`, WOLF-TYPE-001, states its row. The type artefact confirms the width, the
height, the eye height, the range and the interval of the cat.

**TRK-TYPE-003** (`source_suggested_black_box_confirmed`, client agreement, confidence: high).
The default attributes of a zombified piglin are the attributes of a living entity with their
attribute defaults, and these values:

| Attribute | Base value |
|-----------|-----------|
| `max_health` | 20 |
| `movement_speed` | `0.23F`, widened: `0.23000000417232513` |
| `follow_range` | 35 |
| `attack_damage` | 5 |
| `armor` | 2 |
| `spawn_reinforcements` | 0 |

The attributes of a living entity are the common set of ATR-BASE-002 of `attributes.md`, with
the attribute defaults of ATR-DEF-001. The client has the same defaults for each type. Thus the client agrees on
each attribute that the server does not send. The walker tick reads the attributes of PHY-ATT-001
of `entity-physics.md`. Of those attributes, only `movement_speed` of a zombified piglin differs
from the attribute default (0.7). In this document, "the base of the type" is the value of this table, and "the
attribute default" is the default of the attribute itself.

`attributes.md` owns these values. ATR-BASE-002 states the list of a living entity, and
ATR-BASE-003 and the fixture `attributes.json` (key `default_attributes`) state the base of each type. This rule and TRK-TYPE-004 repeat
the rows that this document needs.

**TRK-TYPE-004** (`source_suggested_black_box_confirmed`, client agreement, confidence: high). The
default attributes of the four farm animals are the attributes of a living entity with their
attribute defaults, and these values:

| Attribute | `pig` | `cow` | `sheep` | `chicken` |
|-----------|-------|-------|---------|-----------|
| `max_health` | 10 | 10 | 8 | 4 |
| `movement_speed` | 0.25 | `0.2F`, widened: `0.20000000298023224` | `0.23F`, widened: `0.23000000417232513` | 0.25 |
| `follow_range` | 16 | 16 | 16 | 16 |
| `tempt_range` | 10 | 10 | 10 | 10 |

`tempt_range` is not syncable. ANIM-E2 of `mob-animals.md` shows `movement_speed` 0.25 and
`follow_range` 16 in the save of a pig.

**TRK-TYPE-005** (`source_suggested_black_box_confirmed`, wire, confidence: high). The types that
the client simulates (section 7.1) have these values. The range is in columns, and the interval is
in tracker ticks. "Precise mark" is yes when TRK-UPD-012 sets the mark. "Rotation always" is yes
when TRK-UPD-014 sends the position and the rotation at each update.

| Type | Wire id | Width × height | Range | Interval | Tracks velocity | Precise mark | Rotation always |
|------|---------|----------------|-------|----------|-----------------|--------------|-----------------|
| `minecraft:item` | 74 | `0.25F × 0.25F` | 6 | 20 | yes | no; TRK-UPD-013 | no |
| `minecraft:falling_block` | 52 | `0.98F × 0.98F` | 10 | 20 | yes | yes | no |
| `minecraft:tnt` | 138 | `0.98F × 0.98F` | 10 | 10 | yes | yes | no |
| `minecraft:experience_orb` | 50 | `0.5F × 0.5F` | 6 | 20 | yes | no | no |
| `minecraft:arrow` (6), `minecraft:spectral_arrow` (128), `minecraft:trident` (141) | in brackets | the type artefact | 4 | 20 | yes | no | yes |
| `minecraft:snowball` (125), `minecraft:egg` (40), `minecraft:ender_pearl` (45), `minecraft:experience_bottle` (49), `minecraft:splash_potion` (110), `minecraft:lingering_potion` (111) | in brackets | the type artefact | 4 | 10 | yes | no | no |
| `minecraft:llama_spit` (82) | in brackets | the type artefact | 4 | 10 | no | no | no |
| `minecraft:fireball` (53), `minecraft:small_fireball` (123), `minecraft:dragon_fireball` (38), `minecraft:wither_skull` (153), `minecraft:wind_charge` (149), `minecraft:breeze_wind_charge` (18) | in brackets | the type artefact | 4 | 10 | yes | no | no |

Each type of the table is summonable (TRK-SUM-009). The last row is the class "accelerated
projectile" of TRK-UPD-014. None of these types is living,
so each one has the linear path (TRK-UPD-005) and never sends `rotate_head`: its head yaw stays 0.
The entity data of the four first types follows the base entries (indices 0 to 7):

| Type | Index | Serializer | Meaning | Default |
|------|-------|------------|---------|---------|
| `item` | 8 | 7, item stack | the stack (`item-entity.md`) | the empty stack |
| `falling_block` | 8 | 10, block position | the start position (`falling-block.md`) | `(0, 0, 0)` |
| `tnt` | 8 | 1, VarInt | the fuse in ticks (`explosions.md`, EXP-TNT-001) | 80 |
| `tnt` | 9 | 14, block state | the block that the client draws | the default state of `minecraft:tnt` |
| `experience_orb` | 8 | 1, VarInt | the value (`experience.md`) | 0 |

The field "data" of `add_entity` is 0 for an item, a primed TNT and an orb. `falling-block.md`
states it for a falling block and `projectiles.md`, PRJ-NET-001, for a projectile. The type
artefact (`crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`) gives the size,
the range and the interval; `assets/mcrs/reports/registries.json` gives the wire ids.

**TRK-TYPE-006** (`black_box_confirmed`, wire, confidence: high). These land mobs have the category
walker and scalable dimensions:

| Type | Wire id | Width × height | Eye height | Range | Interval |
|------|---------|----------------|------------|-------|----------|
| `minecraft:zombie` | 156 | `0.6F × 1.95F` | `1.74F` | 8 | 3 |
| `minecraft:husk` | 69 | `0.6F × 1.95F` | `1.74F` | 8 | 3 |
| `minecraft:drowned` | 39 | `0.6F × 1.95F` | `1.74F` | 8 | 3 |
| `minecraft:skeleton` | 120 | `0.6F × 1.99F` | `1.74F` | 8 | 3 |
| `minecraft:stray` | 133 | `0.6F × 1.99F` | `1.74F` | 8 | 3 |
| `minecraft:spider` | 129 | `1.4F × 0.9F` | `0.65F` | 8 | 3 |
| `minecraft:cave_spider` | 22 | `0.7F × 0.5F` | `0.45F` | 8 | 3 |
| `minecraft:creeper` | 32 | `0.6F × 1.7F` | `1.445F` | 8 | 3 |
| `minecraft:mooshroom` | 89 | `0.9F × 1.4F` | `1.3F` | 10 | 3 |
| `minecraft:polar_bear` | 107 | `1.4F × 1.4F` | `1.19F` | 10 | 3 |
| `minecraft:villager` | 145 | `0.6F × 1.95F` | `1.62F` | 10 | 3 |
| `minecraft:iron_golem` | 73 | `1.4F × 2.7F` | `2.295F` | 10 | 3 |

Each type is summonable, is not fire immune and tracks velocity. The type artefact gives the
dimensions, the range, the interval and the fire immunity. `assets/mcrs/reports/registries.json`
gives the wire ids. The base attributes are those of ATR-BASE-003 of `attributes.md`: the key
`default_attributes` of the fixture `attributes.json` has a row for each type.

The head turn speed, the pitch limit and the head yaw limit are the defaults of `mob-goals.md`,
GOAL-CTL-011. TRK-E12 confirms them for each of these types, within one packed angle. The turn speed
there is the turn of three ticks.

A baby zombie, husk, drowned, mooshroom, polar bear or villager has the box and the eye height of
CENTS-RIDE-010 of `client-entities.md` (`source_suggested`). Its base scale
(`client-entity-definition.md`, CENT-SCR-004) is 0.5: in `Mojang/bedrock-samples`, the baby group of
each of these types in `behavior_pack/entities/` has the component `minecraft:scale` with this value.
The other six types are never babies (CENTS-DATA-004).

## 2. The life cycle of a mob

**TRK-LIFE-001** (`source_suggested`, semantic, confidence: high). A mob is a row of the entity
pass of its dimension world. The row has:

- the category and the dimensions of TRK-TYPE-001. The step height is the attribute `step_height`
  with the base of the type (PHY-STP-001), not a value of the category;
- the living state with the default attributes of TRK-TYPE-003;
- the UUID of PHY-CMP-013, which is also its order key;
- a network id from the ids of the dimension world (TRK-ID-001);
- the yaw of `Living`, as raw f32 degrees.

The cold state of the mob holds only its entity type. In G1 each entity data value of a mob is a
function of its type (TRK-DATA-003), so G1 stores no entity data value. From G2, the row is the
authority for the health and the dying state (DMG-DTH-005): the entries 6 (pose) and 9 (health)
come from the row, never from the cold state. In G1 the pitch and the
head yaw of a mob are 0 and have no storage; `mob-goals.md` adds them with the look control
(GOAL-CTL-001, GOAL-CTL-004, GOAL-CTL-009). The
walker tick of PHY-ORD-002 moves the mob in each tick. Until `mob-goals.md` gives the mob an AI, the mob has no
steering: its input vector is zero and it does not jump.

**TRK-LIFE-002** (`source_suggested`, semantic, confidence: medium). A system that adds an entity
gives its type and its position. It can also give a UUID, a rotation, a velocity and entity data
values. TRK-LIFE-003 states the values of a mob without them. PHY-CMP-013 states the UUID of an
entity that gets none. These rules apply:

- The first `add_entity` and its bundle already have all these values. No viewer sees the entity
  with a default value first.
- Two entities that one tick makes get their network ids in the order of the commands that made
  them. A viewer that starts to see both in that tick receives their spawn bundles in the same
  order. The type and the UUID of an entity have no effect on the order. A command here is each
  request to add an entity: a run of `summon`, or the work of a system in the tick.
- The success message of TRK-SUM-004 has the UUID of the new entity.
- An entity that a command makes takes its first tick in the same server tick.

The order of two entities that two independent systems make in one tick is unspecified.

For `summon`, the source key of PHY-CMP-013 is the block of the spawn point, then the block of the
command source. The sequence numbers the summons of that pair in the tick, from 0.

**TRK-LIFE-003** (`black_box_confirmed`, semantic, confidence: high). A new mob without a given
rotation has the yaw 0, the pitch 0, the head yaw 0 and the body yaw 0. A new mob without a given
velocity has the velocity 0. A given rotation goes into the mob by PHY-ROT-003, and the head yaw and
the body yaw become its yaw (PHY-ROT-006). TRK-E1 shows these values in `add_entity` for a summoned
zombified piglin, with and without the first spawn setup.

**TRK-LIFE-004** (`source_suggested`, semantic, confidence: medium). Hook. A removal request
names a row and the reason "discarded" (a despawn of `natural-spawning.md`, or TRK-LIFE-006). The
life cycle of `DomainInput` removes the row from its tile, the grid and the cold state. The tracker of the
subject then ends each pairing (TRK-REM-001). A killed mob makes no request: the pass removes its
row in the tick in which its death time reaches 20, on the expiry path of an item, and the tracker
sends `remove_entities` in the same tick (DMG-DTH-003).

**TRK-LIFE-005** (`source_suggested`, semantic, confidence: high). A mob row in a section that is
not loaded does not tick, as PHY-ORD-002 and the pass state now. The row stays until a removal
request names it.

**TRK-LIFE-006** (`source_suggested`, semantic, confidence: high). A `peaceful` world removes each
mob of a type that is not allowed in peaceful (TRK-TYPE-001):

1. The despawn check removes the mob at its step 1 (AIT-VAN-020 of `entity-ai-timing.md`). Thus the
   first check after the difficulty becomes `peaceful` removes it, before the mob ticks.
2. Persistence, a custom name and `NoAI` do not keep the mob. The idle time and the distance to a
   player have no effect. The check needs no player in the dimension.
3. The removal is not a death. The mob has no death animation and no death event. It drops no loot,
   no equipment and no experience. Its viewers receive `remove_entities` (TRK-REM-001).
4. The check also removes a mob in the dying state, and its death does not continue. The loot and
   the experience that the death dropped before stay in the world.
5. A saved mob that loads while the difficulty is `peaceful` does not enter the world. It drops
   nothing. A later change of the difficulty does not bring it back.
6. A mob that no check reaches stays, for example a mob in a column that is not loaded. If the
   difficulty changes again before the mob loads and before a check reaches it, the mob stays.

Experiment: summon a zombie with `{CustomName:"a",PersistenceRequired:1b,NoAI:1b}`. Run
`difficulty peaceful`. The client receives `remove_entities` for the zombie. It receives no
`add_entity` of an item or of an experience orb.

### 2.1 Network ids

**TRK-ID-001** (`design`, semantic, confidence: high). A network id is a positive signed 32-bit
integer. The value 0 names no entity. These conditions apply at each moment:

- Two entities in one dimension have different network ids.
- The network id of a player differs from the network id of each other entity in all dimensions.
  The player takes its network id into each dimension (TRK-ID-003).
- Two entities that are not players can have the same network id when they are in two dimensions.

The network id of a player is odd. The network id of each other entity is even. TRK-LIFE-002 states
the order in which the entities of one tick get their network ids. The numbers themselves are
unspecified. A dimension can start its sequence again, and it can give the network id of a removed
entity to a new entity. A viewer then receives the removal before the spawn bundle.

The reason is that a client has the entities of one dimension at a time. TRK-DEV-008 and
TRK-DEV-009 record the differences from the reference.

**TRK-ID-002** (`source_suggested_black_box_confirmed` for the command `teleport`,
`source_suggested` for a portal; semantic, confidence: medium). An entity that is not a player gets a
new network id when it changes dimension. It keeps its UUID (`dimension-change.md`, DIM-CHG-009).
A portal and the command `teleport` give the same result. The rule applies to each type, for
example a mob, an item and a falling block. It also applies to a passenger that is not a player.
The clients receive these packets:

- Each viewer in the old dimension receives `remove_entities` with the old network id
  (TRK-REM-001).
- Each viewer in the new dimension receives the spawn bundle (TRK-SPN-001). Its `add_entity` has the
  new network id and the same UUID.

No packet connects the old network id with the new one. A player that follows the entity sees a new
client entity with the same UUID. An entity that comes back to its first dimension does not get its
first network id back. The new network id can be the same number as the old one only by chance
(TRK-DEV-008).

Experiment DIM-CHG-E1 of `dimension-change.md`, part 3, shows the new network id and the same UUID
for a pig that the command moves. Experiment for a portal: put one probe client near an `end_portal`
block in the Overworld and one in the End. Let a pig, an item and a falling block go into the
portal. Compare the network id and the UUID of each `add_entity` in the two dimensions.

**TRK-ID-003** (`source_suggested_black_box_confirmed` for a dimension change, `source_suggested`
for a respawn; client agreement, confidence: medium). A player keeps the network id of its `login`
packet until it disconnects. The network id stays the same after each of these events:

- a dimension change (`dimension-change.md`, DIM-CHG-001), by a portal or by a command;
- a respawn after a death, in the same dimension or in another one (`player-death.md`, PLD-RST-001);
- a respawn after the end credits.

The packet `respawn` has no network id. The client of the player gives the network id of its old
local player to the new one. Thus a server that changes the network id breaks each later packet
about that player.

The clients receive these packets:

- The client of the player receives `respawn`. Each later packet about the player has the network
  id of `login`.
- Each viewer that saw the player receives `remove_entities` with that network id
  (DIM-CHG-006, PLD-NET-005).
- Each viewer in the new dimension receives the spawn bundle with the same network id.
- A viewer that sees a respawn in its own dimension receives the removal first, then the spawn
  bundle (PLD-NET-005).

Experiment DIM-CHG-E1, part 1, shows the network id after a dimension change. Experiment for a
respawn: kill a probe client and let it respawn in the same dimension, then in another one. Compare
the network id of its `login`, of its `entity_event` after `respawn`, and of the `add_entity` that a
second client receives.

**TRK-ID-004** (`source_suggested`, semantic, confidence: medium). A network id of an entity that is
not a player must not act on an entity of another dimension. These rules give this result for a
player that changes dimension:

- After the first spawn bundle of the new dimension, the server must not send a packet that names an
  entity of the old dimension. DIM-CHG-007 permits a late `remove_entities` before that bundle.
- A packet can name a second entity, for example the causing entity of `damage_event` or the owner
  in `add_entity`. When that entity is not a player and is in another dimension, the field must
  have its value for "no entity".
- A serverbound packet can name an entity of the old dimension, for example `attack` or
  `interact`. The client sent such a packet before it read `respawn`. The packet must have no
  effect on an entity of the new dimension that is not a player.

The accept of a teleport separates the two dimensions (`teleport-confirmation.md`). The client
sends the accept of a `player_position` that follows `respawn` only after it read `respawn`. Thus
each serverbound network id before that accept belongs to the old dimension. The use of the accept is
`design`. The same rule applies to a respawn in another dimension.

A server that breaks this rule can hit or open the wrong entity. An `attack` on an item then
disconnects the player (`player-attack.md`, ATK-PKT-004).

Experiment: let a probe client attack a pig in the tick in which a command moves the client to the
Nether. Send the `attack` before the accept. No entity in the Nether gets a hit.

## 3. The `summon` command

**TRK-SUM-001** (`source_suggested`, wire, confidence: high). The tree of the command:

```
summon                                       require command_level gamemasters
└── <entity: minecraft:resource>             executable; registry minecraft:entity_type; suggestion type minecraft:summonable_entities
    └── <pos: minecraft:vec3>                executable
        └── <nbt: minecraft:nbt_compound_tag>    executable
```

The argument types are CMD-TIME-004 (`minecraft:resource`), ARG-COORD-003 (`minecraft:vec3`) and
SNBT-ARG-002 (`minecraft:nbt_compound_tag`, parser id 34, no properties). The permission
is PERM-LEVEL-001, level `gamemasters`. The client makes the suggestions of
`minecraft:summonable_entities` itself (CMDP-ARG-002), so the server answers no suggestion request
for `<entity>`.

**TRK-SUM-002** (`source_suggested`, semantic, confidence: high). The behaviour:

1. Let `type` be the entity type of `<entity>`. If `type` is not summonable, fail with
   `entity.not_summonable`, with the identifier of the type.
2. Let `pos` be the value of `<pos>`, or the source position when the node is absent. If the block
   position that contains `pos` is outside the spawnable bounds, fail with
   `commands.summon.invalidPosition`.
3. If the difficulty of the source dimension is `peaceful` and `type` is not allowed in peaceful
   (TRK-TYPE-001), fail with `commands.summon.failed.peaceful`. This check applies to each
   summonable type, also to a type that step 6 cannot make.
4. Let `setup` be true when the `<nbt>` node is absent, and false when it is present. Check the
   compound with TRK-SUM-003.
5. The UUID is the value of the key `UUID`, or a new UUID (PHY-CMP-013). If an entity with the same
   UUID exists in the dimension, fail with `commands.summon.failed.uuid`. When the compound also has
   a key that TRK-SUM-003 does not allow, the choice between the two messages is free.
6. Make the entity of `type` at `pos` in the source dimension, with the values of the keys of the
   compound. The rotation comes only from the key `Rotation`, and the velocity only from the key
   `Motion`. When `setup` is true, the mob also gets the first spawn setup of its type.
7. Send the success message of TRK-SUM-004. The result is 1.

When `type` is not a mob, step 6 makes the entity of the category of the type. TRK-SUM-009 states
the types that `summon` makes. A summonable type that this server does not make fails in step 4 with
`commands.summon.failed` (TRK-DEV-005). CMD-EX-022 uses steps 1 to 6 with `pos` from the source and
`setup` true.

**TRK-SUM-009** (`source_suggested_black_box_confirmed`, semantic, confidence: high). Two types are
not summonable: `minecraft:player` and `minecraft:fishing_bobber`. Each other type of the registry
`minecraft:entity_type` is summonable. No file of the data pack, no report and no artefact holds this
field. Thus an implementation states the two types.

A type is a mob when its default attributes (ATR-BASE-003) hold `follow_range`. The fixture
`attributes.json` (key `default_attributes`) shows this. The three living types without that attribute
are `player`, `armor_stand` and `mannequin`. A type without default attributes is not a living type.

The experiment TRK-E10 shows the two failures, and a success for `cat`, `wolf`, `frog`,
`zombified_piglin` and `warden`.

**TRK-SUM-003** (`source_suggested`, semantic, confidence: medium). The compound of `<nbt>` can
hold only these keys:

- for each mob: `UUID`, `OnGround`, `CustomName` and `Tags`, with the tags of SAVE-PLAYER-001
  (`persistence.md`), and `NoAI`, `Motion`, `Rotation` and `PersistenceRequired`, with the values of
  TRK-SUM-005, and `DeathLootTable` and `DeathLootTableSeed`, with the values of TRK-SUM-010;
- for a type that the column "Types" of TRK-SUM-005 names: the key of that row;
- for a type of TRK-TYPE-005: only the keys that its specification lists (FBK-DAT-004 of
  `falling-block.md`, IEN-DAT-006 of `item-entity.md`). The keys of a mob do not apply to such a
  type by themselves.

A `UUID` with a wrong value counts as absent. A compound with another key fails with
`commands.summon.failed`. TRK-DEV-002 records this. A compound makes the mob without the first spawn
setup, also when it is empty.

**TRK-SUM-005** (`source_suggested_black_box_confirmed`, semantic, confidence: high). The compound of
`<nbt>` can hold these keys. "Mob" is each mob type of TRK-SUM-009. "Ageable" is `pig`, `cow`,
`sheep`, `chicken`, `cat` and `wolf`. A frog is not ageable: its save has no `Age` and no `AgeLocked`.
Each key is optional, and the keys do not depend on each other. `mob-animals.md` (ANIM) states each
animal value.

| Key | Types | Value | Sets | Without the key, or with a wrong value |
|-----|-------|-------|------|------------------------------------------|
| `NoAI` | mob | a Boolean | the mob flag "no AI" (entry 15, bit 0, TRK-DATA-010) | false |
| `Motion` | mob | a list of three numbers | the velocity, by the row of `Motion` of SAVE-PLAYER-002 (`persistence.md`) | the velocity 0 |
| `Rotation` | mob | a list of two numbers: yaw, pitch | the rotation of the mob, by the rows of `Rotation` of SAVE-PLAYER-002 (`persistence.md`). The head yaw and the body yaw become the yaw | yaw 0, pitch 0 |
| `PersistenceRequired` | mob | a Boolean | the save field of ANIM-SAVE-001. TRK-SUM-007 states its effects | false |
| `Age` | ageable | an i32. Each value is allowed | the age (ANIM-AGE-001). Less than 0 makes a baby | 0, an adult |
| `AgeLocked` | ageable | a Boolean | the age lock (ANIM-AGE-002) | false |
| `InLove` | ageable | an i32. Each value is allowed. 0 or less is not in love | the love time (ANIM-LOVE-002). The love cause stays empty | 0 |
| `variant` | `pig`, `cow`, `chicken` | a string: an identifier of the variant registry of the type | the variant (ANIM-VAR-001) | `minecraft:temperate` |
| `sound_variant` | `pig`, `cow`, `chicken` | a string: an identifier of the sound variant registry of the type | the sound variant | `minecraft:classic` |
| `Color` | `sheep` | an i8 from 0 to 15, the colour id | the wool colour | 0, `white` |
| `Sheared` | `sheep` | a Boolean | the sheared state | false |
| `EggLayTime` | `chicken` | an i32. Each value is allowed | the egg timer (ANIM-TICK-001) | the random timer that the chicken gets when the server creates it |
| `equipment` | `pig` | a compound with the key `saddle`. Its value is a saved stack (STK-SAV-001) of `minecraft:saddle` | the saddle slot. The drop chance stays 0.085 | an empty slot |

These facts apply to the values:

- TRK-SUM-008 converts each number and each Boolean.
- An identifier without a namespace has the namespace `minecraft`. A string that is not an identifier,
  and an identifier that is not in its registry, are wrong values.
- A `Color` out of the range from 0 to 15 is a wrong value.
- `equipment` is a wrong value when it is not a compound. `saddle` is a wrong value when it is not a
  valid saved stack, for example without `id` or with an unknown item. A stack without `count` has
  the count 1, and so has a stack with a wrong `count` (STK-CNT-006). A count from 2 to 99 stays.
- A key of `equipment` that is not `saddle` is a key that no rule allows. So is a valid stack of an
  item that is not `minecraft:saddle`. The command fails (TRK-SUM-003, TRK-DEV-002).
- A wrong value never makes the command fail. The mob gets the value of the last column.

The compound skips the first spawn setup, also when it is empty. Thus the last column gives the value
of each key that is absent. The setup never runs for the other values: a `summon pig ~ ~ ~ {Age:0}`
always makes a `minecraft:temperate` pig that is an adult and right handed, with no bonus on
`follow_range` (ANIM-SPAWN-001).

The position of the mob is `<pos>` of the command. The reference applies `Motion` to each entity
type, also to a mob with `NoAI:1b`. For example, `Motion:[20d,0.3d,0d]` gives the velocity
`(0, 0.3, 0)`, and `Motion:[10d,-10d,0d]` gives `(10, −10, 0)`. `Motion:[1d,1d]` and `Motion:"x"`
give the velocity 0, and the command succeeds. The first `add_entity` and its bundle already have
the values of the keys (TRK-LIFE-002).

The array `summon_key` of `docs/spec/fixtures/entity-rotation.json` gives a result for each key, for
the wrong tags and for the values out of range (TRK-E9). ANIM-E1 to ANIM-E8 of `mob-animals.md` use
these keys on a vanilla server.

**TRK-SUM-008** (`source_suggested_black_box_confirmed`, semantic, confidence: high). A key whose value
is a number accepts each numeric tag: byte, short, int, long, float and double. The type of the key
converts the tag:

| Type of the key | From an integer tag | From a float or a double tag |
|-----------------|---------------------|------------------------------|
| i64 | the value | the floor, limited to the range of i64. A NaN gives 0 |
| i32 | the low 32 bits, as a signed value | the floor, limited to the range of i32. A NaN gives 0 |
| i16 | the low 16 bits, as a signed value | the floor, limited to the range of i16. A NaN gives 0 |
| i8 | the low 8 bits, as a signed value | the floor, limited to the range of i8. A NaN gives 0 |
| Boolean | true when the i8 is not 0 | true when the i8 is not 0 |
| f32 | the nearest f32 | the nearest f32 |

A tag that is not a number, for example a string or a list, is a wrong value. For example, `Age:2.9d`
gives 2, `Age:3000000000L` gives −1294967296, `Color:270` gives 14, `NoAI:2` gives true, `NoAI:256`
gives false and `Age:"5"` gives the default 0. The floor rounds a negative fraction down: `Age:-2.5d`
gives −3, `AgeLocked:-0.5d` gives true and `AgeLocked:0.5d` gives false. `Age:1e300d` gives
2147483647. The result for a NaN comes from the reference alone. No text of a command gives a NaN.

**TRK-SUM-010** (`source_suggested_black_box_confirmed`, semantic, confidence: high). Two keys select
the loot of the death of a mob. The keys do not depend on each other.

| Key | Value | Sets | Without the key, or with a wrong value |
|-----|-------|------|------------------------------------------|
| `DeathLootTable` | a string: an identifier | the loot table that replaces the table of the type at the death | the table of the type |
| `DeathLootTableSeed` | an i64 (TRK-SUM-008). 0 is no seed | the seed of the evaluation of that table, or of the table of the type (LOOT-RND-004 of `loot.md`) | 0 |

- An identifier without a namespace has the namespace `minecraft`. A string that is not an identifier,
  and a tag that is not a string, are wrong values of `DeathLootTable`.
- An identifier that names no loot table is not a wrong value. The command succeeds, and the mob drops
  nothing from a loot table.
- The seed is the floor of a fraction, not the part before the point. `7.9d` gives 7, `-7.9d` gives
  −8 and `-0.5d` gives −1. `0.5d` gives 0, thus no seed. `1e300d` gives the largest i64.
- A tag that is not a number is a wrong value of `DeathLootTableSeed`. The seed is then 0.
- A wrong value never makes the command fail.

For example, `summon pig` with `DeathLootTable:"minecraft:entities/cow"` and `DeathLootTableSeed:7L`
drops 1 leather and 3 raw beef at each death by `damage`. The seed `7.9d` gives the same stacks.

The array `summon_loot` of `docs/spec/fixtures/entity-rotation.json` holds the results (TRK-E10).

**TRK-SUM-007** (`source_suggested_black_box_confirmed`, semantic, confidence: high). A mob of
`summon` has the idle time 0 (`mob-goals.md`, GOAL-STR-004). No key of TRK-SUM-005 sets the idle
time, and no key stops its increase, except `NoAI:1b`, which stops the AI. These are the effects
of the key `PersistenceRequired:1b` on a farm animal:

- The save holds the key with the value true. `summon` of mcrs does not keep the value
  (TRK-DEV-011).
- The mob skips the removal steps of the despawn check (AIT-VAN-020). An animal is not removed by
  these steps without the key either (`mob-animals.md`, ANIM-SAVE-001).
- The goals, the idle time, the entity data, the spawn bundle and the tracking do not change. The
  AI work in each tick does not change.

For a mob that is not an animal, for example a zombified piglin, the skipped removal steps are a
visible effect. A warden with the key also does not dig into the ground to leave. These two effects
have the provenance `source_suggested` and the confidence medium.

Thus a pig with `PersistenceRequired:1b` stops its strolls after AI step 99 when no non-spectator
player is near, as a pig without the key does. A benchmark summons each pig with the compound `{}`.
The compound skips the first spawn setup, so the pig is an adult of the default variant.
`mob-goals.md`, GOAL-STR-005 and GOAL-STR-006, state the motion and the reset of the idle time.

**TRK-SUM-004** (`source_suggested`, semantic, confidence: high). The success message is
`commands.summon.success`, with the display name of the new entity, as a success message with the
broadcast flag set. The display name of a mob without a custom name is:

- the translatable text `entity.<namespace>.<path>` of its type, for example
  `entity.minecraft.zombified_piglin`;
- with the hover event `show_entity`: the type, the UUID and the same translatable text as the
  name;
- with the insertion: the UUID in its text form with hyphens.

A custom name replaces the translatable text of the type, in the message and in the hover event.
FBK-DAT-005 of `falling-block.md` states the display name of a falling block, and IEN-DAT-006 of
`item-entity.md` states that of an item entity. The hover event and the insertion stay as in the
list.

Experiment: as an operator, run `summon minecraft:zombified_piglin ~ ~ ~ {}` and capture the
`system_chat` packet. Compare its text with the list above.

**TRK-SUM-006** (`source_suggested`, semantic, confidence: medium). These facts apply to a
sequence of many summons, for example 50,000 runs of `summon pig x y z` from the server console:

- One run makes exactly one mob. The command has no count argument. The server has no limit on the
  number of mobs in a dimension.
- `<pos>` is a `vec3`. An integer x or z gets the centre correction, so `summon pig 10 -60 10`
  puts the pig at `10.5 -60 10.5` (ARG-COORD-003). The y does not change.
- The new mob has the yaw 0, the pitch 0, the head yaw 0 and the body yaw 0 (TRK-LIFE-003). The
  first spawn setup does not change the rotation. Only the key `Rotation` of
  `<nbt>` sets it (TRK-SUM-005).
- Two mobs at the same position overlap. The push of `entity-physics.md` separates them from
  their first tick. The game rule `max_entity_cramming` controls the crowd damage
  (`entity-damage.md`, DMG-CRW-001).
- A summon into a column that does not tick entities still succeeds. The mob does not tick
  (TRK-LIFE-005). In a column that is not loaded, the server also does not track the mob, and a
  selector does not find it. A benchmark must load the area, for example with `forceload`, before
  the summons.
- Each run sends its own success message (TRK-SUM-004) and has the result 1. From the console,
  the message goes to the server log and to the operators (`commands-packet.md`, CMDP-EXEC-004).
- The entities of one tick get their network ids and their spawn bundles in the order of the runs
  (TRK-LIFE-002).

Experiment: on a superflat world, run `summon pig 10 -60 10` from the console. Run
`data get entity @n[type=pig] Pos` and `data get entity @n[type=pig] Rotation`. The values are
`[10.5d, -60.0d, 10.5d]` and `[0.0f, 0.0f]`.

### 3.1 First spawn setup

**TRK-SUM-011** (`source_suggested_black_box_confirmed`, semantic, fidelity: distribution,
confidence: high). The first spawn setup of a mob sets these values. Each value is independent of the
others.

| Value | Rule | Types |
|-------|------|-------|
| follow range bonus | a permanent modifier `minecraft:random_spawn_bonus` on `follow_range`, with the operation `add_multiplied_base`. The amount is `0.11485 × (u1 − u2)`, with two independent uniform values in `[0, 1)`. A mob that already has a modifier with this identifier does not get a second one. | each mob, except `cave_spider` |
| left handed | the bit 1 of the mob flags (TRK-DATA-002), true with the probability 0.05 | each mob, except `cave_spider` |
| the values of the type | the rule below | the types with such a rule |

A `cave_spider` has no first spawn setup. Thus `summon` with the compound `{}` and `summon` without
`<nbt>` give the same cave spider. A type that this document does not name is not an exception.

These rules state the other values of a type:

- the four farm animals: `mob-animals.md`, ANIM-SPAWN-001;
- the wolf: `mob-wolf.md`, WOLF-VAR-003;
- the llama and the trader llama: `mob-llama.md`, LLAMA-SPAWN-001;
- the warden: `mob-warden.md`, WARDEN-SUM-002;
- the zombified piglin, the cat, the frog and the types of TRK-TYPE-006: the table of TRK-DEV-001.

These ways of birth apply the setup:

- `summon` without the `nbt` argument;
- natural spawning, and the spawn of a chunk at its generation;
- a spawner, and a spawn egg that a player uses on a block.

A breed, a spawn egg that a player uses on an animal of its type, a load and `summon` with `nbt` do not
apply it. An `axolotl` that comes out of a bucket does not take it either. Without the setup, a mob has
no follow range bonus and is right handed.

CENTS-E19 of `client-entities.md` summons 200 mobs of each of 22 types. The record is
`tools/vanilla-server/experiments/mob-sizes-and-moves/record/mob_sizes_and_moves.json`.
It confirms the two values for `summon`. The other ways of birth have the label `source_suggested`.

## 4. The viewers of a subject

**TRK-RNG-001** (`source_suggested_black_box_confirmed`, semantic, confidence: high). Let `r` be
the client tracking range of the type, in columns. Let `p` be the server property
`entity-broadcast-range-percentage`, 100 by default. The effective range in blocks is
`floor(p × 16 × r' / 100)`, where `r'` is the largest of `r` and the ranges of the passengers of
the subject, each in columns. Let `d` be the view distance of the viewer: its requested view
distance, clamped to `[2, server view distance]`. The tracking range is
`R = min(effective range, 16 × d)`.

**TRK-RNG-002** (`source_suggested`, semantic, confidence: high). A viewer and a subject pair
when each of these conditions is true:

- the subject is not the own player of the viewer;
- `Δx² + Δz² ≤ R²`, where `Δ` is the position of the viewer minus the position of the subject;
- the client of the viewer has the column of the subject, and the column is not waiting to be
  sent.

The vertical distance does not count. A pairing ends when one condition becomes false.

**TRK-RNG-003** (`source_suggested`, semantic, confidence: medium). The reference checks the
conditions of TRK-RNG-002 again when the subject moves to another section, and for all subjects
when a player moves to another section or joins. A server can check the conditions at another
time. These are valid choices:

- The server pairs at the granularity of tiles (REPL §7.2). A subject whose tile has a nearest
  point at `R` or less from the viewer can pair. The server must pair each subject inside `R`.
- The server must end a pairing at the granularity of tiles when the nearest point of the tile of
  the subject is more than `R + 8` blocks from the viewer. The 8 blocks are the hysteresis of REPL
  §7.4.

Thus a client can see a subject up to one tile diagonal and 8 blocks farther than `R`. A vanilla
client draws such a subject as any other entity. G1 does not implement this rule; it uses the
ranges of TRK-DEV-004.

**TRK-RNG-004** (`source_suggested_black_box_confirmed`, client agreement, confidence: medium).
The spawn bundle of a subject goes to a viewer only after the column of the subject reached that
viewer. G1 does not implement this rule (TRK-DEV-004).

A piglin summoned in a column that waits to be sent gets no spawn bundle when the column arrives. This delay is an accident of the check times (section 11, "Known vanilla quirks"). A
server can pair at the arrival of the column.

## 5. The spawn bundle

**TRK-SPN-001** (`source_suggested_black_box_confirmed`, wire, confidence: high). When a pairing
starts, the viewer receives one bundle: `bundle_delimiter`, then the packets of this list in this
order, then `bundle_delimiter`. A packet with no content is absent.

1. `add_entity` (TRK-SPN-002).
2. `set_entity_data` with each entry whose value is not the default value, in the order of the
   indices (TRK-DATA-002).
3. `update_attributes` with the syncable attributes of TRK-DATA-004, when the list is not empty.
4. `set_equipment` with each slot that is not empty, in the order of the slots.
5. Hooks out of scope: `set_passengers` for a vehicle and for a passenger, and
   `set_entity_link` for a leashed mob.

**TRK-SPN-002** (`source_suggested_black_box_confirmed`, wire, confidence: high). The fields of
`add_entity`:

| Field | Value |
|-------|-------|
| entity id | the network id, a VarInt |
| UUID | the UUID of the entity |
| type | the wire id of the type, a VarInt |
| x, y, z | the position base of the tracker, three f64 values |
| velocity | the last sent velocity of the tracker, in the form of TRK-WIRE-005 |
| pitch, yaw, head yaw | the last sent packed angles of the tracker, one byte each |
| data | 0 for a mob |

A viewer that pairs later gets the base, not the current position. The next update moves it from
the base. Before the first update, the base is the position of the entity when the tracker starts,
and the last sent velocity and angles are its values at that time.

In this server the tracker of a mob starts in `apply` of the codec, with the position, the
velocity and the angles of the `Spawn` event. `Muxer::publish` runs `apply`, then `hold`, then
`finish_tick` in one tick. Thus a spawn bundle of the first tick uses that start state, and
`finish_tick` then runs the tracker tick `c = 0`. The update of `c = 0` also goes to each viewer
that `hold` added in the same tick.

## 6. Entity data

**TRK-DATA-001** (`source_suggested_black_box_confirmed`, wire, confidence: high). The entity data
of a type is a list of entries. Each entry has an index, a serializer and a default value. The
entries of a type are the entries of each part of its chain, in the order of the chain. The
indices count from 0 without a gap. The chain of a zombified piglin is: entity, living entity,
mob, zombie. The parts monster and zombified piglin add no entry.

The serializer ids are:

| Id | Serializer | Id | Serializer |
|----|------------|----|------------|
| 0 | byte | 11 | optional block position |
| 1 | VarInt | 12 | direction |
| 2 | VarLong | 13 | optional living entity reference |
| 3 | f32 | 14 | block state |
| 4 | string | 15 | optional block state |
| 5 | text component | 16 | particle |
| 6 | optional text component | 17 | list of particles |
| 7 | item stack | 18 | villager data |
| 8 | boolean | 19 | optional unsigned int |
| 9 | rotations | 20 | pose |
| 10 | block position | 21 to 43 | the variants and states of `mcrs_minecraft_protocol_game::entity::MetaDataValue`, in its order |

The order of `MetaDataValue` in `crates/data/protocol/mcrs_minecraft_protocol_game/src/entity.rs` agrees with
the vanilla registration order for ids 0 to 43.

**TRK-DATA-002** (`source_suggested_black_box_confirmed`, wire, confidence: high). The entries
of a zombified piglin:

| Index | Part | Meaning | Serializer | Default |
|-------|------|---------|------------|---------|
| 0 | entity | shared flags: bit 0 on fire, bit 1 shift key, bit 3 sprint, bit 4 swim, bit 5 invisible, bit 6 glowing, bit 7 fall flying | 0 | 0 |
| 1 | entity | air supply | 1 | 300 |
| 2 | entity | custom name | 6 | absent |
| 3 | entity | custom name visible | 8 | false |
| 4 | entity | silent | 8 | false |
| 5 | entity | no gravity | 8 | false |
| 6 | entity | pose | 20 | `standing` (0) |
| 7 | entity | ticks frozen | 1 | 0 |
| 8 | living entity | living flags: bit 0 item in use, bit 1 off hand, bit 2 spin attack | 0 | 0 |
| 9 | living entity | health | 3 | 1.0 |
| 10 | living entity | effect particles | 17 | empty list |
| 11 | living entity | effect ambience | 8 | false |
| 12 | living entity | arrows in the body | 1 | 0 |
| 13 | living entity | stingers in the body | 1 | 0 |
| 14 | living entity | sleeping position | 11 | absent |
| 15 | mob | mob flags: bit 0 no AI, bit 1 left handed, bit 2 aggressive | 0 | 0 |
| 16 | zombie | baby | 8 | false |
| 17 | zombie | special type | 1 | 0 |
| 18 | zombie | drowned conversion | 8 | false |
| 19 | zombie | frostbite conversion | 8 | false |

Indices 0 to 7 are the base entries of every entity type. Indices 8 to 14 are the entries of each
living entity. Index 15 is the entry of each mob.

**TRK-DATA-003** (`black_box_confirmed`, wire, confidence: high). A zombified piglin that `summon`
makes with `{}` has the health 20.0, its `max_health`, and the default value in each other entry.
Its spawn bundle thus carries only the entry `(9, 3, 20.0)`. In G1 no entry changes after the spawn,
so the codec derives this entry from the type.

**TRK-DATA-004** (`source_suggested_black_box_confirmed`, client agreement, confidence: medium).
The `update_attributes` of the spawn bundle must hold each syncable attribute whose base value
differs from the base of the type (TRK-TYPE-003), or that has a modifier. It can hold other
syncable attributes. The column "Syncable" of ATR-DEF-001 of `attributes.md` states which
attributes are syncable. The reference holds the attributes that the server read or changed, for
example `movement_speed` of a zombified piglin with its base `0.23F` and no modifier . G1
sends no entry for an instance with the base of the type and no modifier (ATR-NET-003 of
`attributes.md`). Thus the bundle of a summoned zombified piglin has no `update_attributes`
(TRK-SPN-001). Hook: when an attribute changes
later, the next update sends `update_attributes` with the changed attributes, after
`set_entity_data` (ATR-NET-002 and ATR-NET-003 of `attributes.md`).

**TRK-DATA-005** (`source_suggested`, wire, confidence: high). Hook. A dirty entry makes the tracker
tick an update (TRK-UPD-001). The update sends `set_entity_data` with each dirty entry in the
order of the indices, after the move packet. The entry is then clean. A player subject also
receives its own `set_entity_data` (MVC-PKT-031).

**TRK-DATA-006** (`source_suggested_black_box_confirmed`, wire, confidence: high). The chain of a
farm animal is: entity, living entity, mob, ageable mob, then the part of the type. The parts
"pathfinder mob" and "animal" add no entry. Indices 0 to 15 are those of TRK-DATA-002. The other
entries:

| Index | Type | Meaning | Serializer | Default |
|-------|------|---------|------------|---------|
| 16 | each | baby | 8 | false |
| 17 | each | age locked | 8 | false |
| 18 | `pig` | boost length, in ticks | 1 | 0 |
| 19 | `pig` | pig variant | 28 | the id of `minecraft:temperate` |
| 20 | `pig` | pig sound variant | 29 | the id of `minecraft:classic` |
| 18 | `cow` | cow variant | 23 | the id of `minecraft:temperate` |
| 19 | `cow` | cow sound variant | 24 | the id of `minecraft:classic` |
| 18 | `sheep` | wool: bits 0 to 3 the colour id, bit 4 sheared | 0 | 0 |
| 18 | `chicken` | chicken variant | 30 | the id of `minecraft:temperate` |
| 19 | `chicken` | chicken sound variant | 31 | the id of `minecraft:classic` |

A variant id is the position of the entry in the registry data that the server sent, from 0
(`mob-pig.md`, MPIG-DATA-001). When the synced registry has no default entry, the default is one
entry of the registry. The colour ids are: 0 `white`, 1 `orange`, 2 `magenta`, 3 `light_blue`,
4 `yellow`, 5 `lime`, 6 `pink`, 7 `gray`, 8 `light_gray`, 9 `cyan`, 10 `purple`, 11 `blue`,
12 `brown`, 13 `green`, 14 `red`, 15 `black`.

The type artefact confirms each index and each serializer. The values of these entries are state of
the animal (`mob-animals.md`), not a function of the type. Thus TRK-DATA-003 does not apply to them.
The spawn bundle of a summoned pig with `{}` carries only the entry `(9, 3, 10.0)`. A pig with the
variant `cold` also carries the entry 19. Experiment: ANIM-E9 of `mob-animals.md`.

**TRK-DATA-007** (`source_suggested_black_box_confirmed`, wire, confidence: high). The chain of a
cat is: entity, living entity, mob, ageable mob, tame mob, then the cat. The wolf has the same tame
mob part (`mob-wolf.md`, WOLF-DATA-001). The tame mob part comes after the ageable mob part, so it
adds the entries after the two entries of the ageable mob part (16 and 17 of TRK-DATA-006). The
entries 18 and 19 exist only for a type whose chain has the tame mob part. A pig, a cow, a sheep
and a chicken have no entry 18 or 19. Indices 0 to 17 are those of TRK-DATA-002 and
TRK-DATA-006. The tame mob part adds these entries:

| Index | Meaning | Serializer | Default |
|-------|---------|------------|---------|
| 18 | tame flags: bit 0 (mask `0x01`) sitting pose, bit 2 (mask `0x04`) tame | 0 | 0 |
| 19 | owner: an optional UUID of a living entity | 13 | absent |

A cat has the sitting pose when bit 0 of its entry 18 is set. The client reads the sitting pose of
a cat from this entry. For example, a cat that sits on a chest blocks the lid of the chest
(`client-crosshair.md`, CHR-SHOW-002). The type artefact confirms the index and the serializer of
each entry of `minecraft:cat`. The entries from 20 belong to the cat part, not to the tame mob part.

**TRK-DATA-008** (`source_suggested`, wire, confidence: medium). Observer: the vanilla client. These
values of `set_entity_data` are decode errors of the packet, and the client closes the connection:

- a serializer id that is not in the table of TRK-DATA-001;
- a block state (14) with an id out of the block state registry, also a negative id;
- a particle (16) with an unknown particle type or with options that do not decode (PTO-NET-001 and
  PTO-NET-002 of `particle-options.md`);
- a list of particles (17) with one such particle.

An error in one entry is an error of the whole packet. No entry applies. A particle with a Float out
of the range of its file form is not an error (PTO-NET-002). The value of an optional block state (15)
is a VarInt: 0 for no block state, else the block state id.

**TRK-DATA-009** (`source_suggested`, wire, confidence: medium). Observer: the vanilla client. An
optional block state (15) that is not 0 and is out of the block state registry is not a decode error.
The client reads it as air and stays connected.

**TRK-DATA-010** (`source_suggested_black_box_confirmed`, wire, confidence: high). Observer: the
vanilla client. Bit 0 of the entry 15 of a mob is the "no AI" flag. When the flag changes, the
server sends the entry 15 in `set_entity_data` (TRK-DATA-005). These rules apply:

- The value is the whole byte. Bit 1 (left handed) and bit 2 (aggressive) keep their values.
- The server sends the entry also when the new byte is 0, the default value.
- A write that leaves the byte at its value sends nothing.
- A viewer that pairs later gets the entry in the spawn bundle when the byte is not 0 (TRK-SPN-001).

The loss of the AI does not clear bit 2. A mob that was aggressive stays aggressive on the client
until its AI returns and a goal clears the bit (`mob-goals.md`, GOAL-FRM-013). The client does not
move a server-simulated mob in a different way because of bit 0.

Experiment: TRK-E8. The entry 15 of a left-handed zombie in attack goes from 6 to 7, and back to 6.
A client that joins while the zombie has no AI gets 7. The entry of a pig goes from 0 to 1, and back
to 0. A write of the same value sends nothing. The last sentence about the movement on the client
comes from the reference alone.

**TRK-DATA-014** (`black_box_confirmed`, wire, confidence: high). Indices 0 to 15 of each type of
TRK-TYPE-006 are those of TRK-DATA-002. The type artefact gives the index and the serializer of
the other entries:

| Types | Entries after index 15: index (serializer) |
|-------|--------------------------------------------|
| `zombie`, `husk`, `drowned` | 16 to 19 of TRK-DATA-002 |
| `skeleton` | 16 (8) |
| `stray` | none |
| `spider`, `cave_spider`, `iron_golem` | 16 (0) |
| `creeper` | 16 (1), 17 (8), 18 (8) |
| `mooshroom` | 16 and 17 of TRK-DATA-006, 18 (1) |
| `polar_bear` | 16 and 17 of TRK-DATA-006, 18 (8) |
| `villager` | 16 and 17 of TRK-DATA-006, 18 (1), 19 (18), 20 (8) |

TRK-DATA-002 gives the meaning and the default of the entries 16 to 19 of the zombie types. The
entry 17 (special type) has no effect, and the game does not change it. TRK-DATA-006 gives the
entries 16 and 17 of an ageable mob. The other entries have these meanings and defaults.

| Type | Index | Meaning | Default |
|------|-------|---------|---------|
| `skeleton` | 16 | the conversion to a stray is in progress | false |
| `spider`, `cave_spider` | 16 | bit 0: the spider climbs | 0 |
| `creeper` | 16 | swell direction: −1 when the swell decreases, 1 when it increases | −1 |
| `creeper` | 17 | the creeper is charged | false |
| `creeper` | 18 | the creeper is ignited | false |
| `mooshroom` | 18 | variant: 0 `red`, 1 `brown` | 0 |
| `polar_bear` | 18 | the bear stands (CENTS-DATA-007) | false |
| `villager` | 18 | head-shake counter, in ticks. The client shakes the head while it is more than 0 | 0 |
| `villager` | 19 | villager data: type, profession and level | `plains`, `none`, 1 |
| `villager` | 20 | the villager data is chosen. A later first spawn setup does not choose the type again | false |
| `iron_golem` | 16 | bit 0: a player made the golem | 0 |

Provenance of the meanings and the defaults: `source_suggested`. Kind: semantic. Confidence: high.

**TRK-DATA-015** (`black_box_confirmed`, wire, confidence: high). A new mob of TRK-TYPE-006 without the first
spawn setup has its `max_health` in the entry 9 and the default value in each other entry. Thus its
`set_entity_data` carries only the entry 9, as TRK-DATA-003 states for a zombified piglin, and it has no
`set_equipment`. The client draws the default form of the type: an adult with empty hands. TRK-E12 confirms
the bundle of each type. The bundle of the zombie, the husk and the drowned there also has an
`update_attributes` with `movement_speed` at the base of the type and no modifier. TRK-DATA-004 states why
a server can leave it out.

## 7. Updates

**TRK-UPD-001** (`source_suggested_black_box_confirmed`, wire, confidence: high). Let `c` be the
tracker tick counter and `n` the update interval. A tracker tick is an update when one of these
conditions is true:

- `c mod n = 0`;
- an entity data entry is dirty;
- the subject got an impulse or jumped in this tick (the "needs sync" mark).

The counter starts at 0, so the first tracker tick is an update. The counter counts only the
tracker ticks, not the server ticks. In the reference, a tracker ticks only when the subject is in
the entity ticking range, has the "needs sync" mark, or moved to another section. In this server,
the entity ticking range is the set of rows that tick in the pass (TRK-LIFE-005). While a row ticks
in each tick, `c` is the tick minus the tick of the first tracker tick. A type with no update
interval updates only for a dirty entry or the mark.

In G1 only the first condition occurs. The dirty entry (TRK-DATA-005) and the "needs sync" mark are
hooks: no system of G1 changes an entry, gives an impulse to a mob or makes it jump.

Before the test, TRK-UPD-011 moves `c` after a bounce of a subject that is not living. No other
fact makes a tracker tick an update. A change of the position, a change of the on-ground flag and
the precise mark of TRK-UPD-012 only select the packet of an update (TRK-UPD-003).

**TRK-UPD-002** (`source_suggested_black_box_confirmed`, wire, confidence: high). An update of a
subject that is not a passenger sends, in this order:

1. `set_entity_motion`, when TRK-UPD-007 sends the velocity;
2. the move packet of TRK-UPD-003, when there is one;
3. `set_entity_data` of TRK-DATA-005, and `update_attributes` of TRK-DATA-004;
4. `rotate_head`, when TRK-UPD-008 sends the head yaw.

The signals of the subject in the tick (`damage_event`, `entity_event`) come before the update, and
the velocity of a hurt subject after it (`entity-damage.md`, DMG-NET-003, DMG-NET-004).

The order is that of each update in TRK-E1, TRK-E2 and TRK-E7. A passenger and a minecart on rails
have other forms; they are hooks out of scope. TRK-UPD-014 states the arrow and the accelerated
projectile. For a player subject, this server sends `update_attributes` after `rotate_head`
(TRK-DEV-007).

**TRK-UPD-003** (`source_suggested_black_box_confirmed`, wire, confidence: high). Let `P` be the
position at the end of the tick and `B` the position base. Let `yaw'` and `pitch'` be the packed
angles of the row, and `yaw0` and `pitch0` the last sent packed angles.

- The position changed when `|P − B|²` in f64 is at least `7.6293945E-6F` widened.
- The position is due when it changed or when `c mod 60 = 0`.
- The rotation is due when `yaw' ≠ yaw0` or `pitch' ≠ pitch0`.

The tracker selects the packet in this order:

| Condition | Packet |
|-----------|--------|
| the precise mark of TRK-UPD-012 is set, or the update count is more than 400, or the subject stopped a ride, or the on-ground flag differs from the last sent flag | `entity_position_sync` (TRK-WIRE-003); the end of a ride is a hook |
| the position is due, and the path of TRK-UPD-005 does not fit TRK-WIRE-001 | `entity_position_sync` |
| the position is due, the subject is an item, and TRK-UPD-013 is true | `entity_position_sync` |
| the position is due and the rotation is due | `move_entity_pos_rot` |
| the position is due | `move_entity_pos` |
| the rotation is due | `move_entity_rot` |
| none | no move packet |

The update count goes up by 1 at the start of each update, before the selection, also at an update
that sends no move packet. After a packet with a position, `B = P`. After a packet with a rotation,
`yaw0 = yaw'` and `pitch0 = pitch'`. `entity_position_sync` has both. Only a packet of the first
row sets the last sent on-ground flag to the flag of the row and sets the update count to 0. A sync
of the second or the third row changes neither. The last sent on-ground flag starts as the flag of
the subject when the tracker starts. TRK-UPD-014 adds the case of an arrow.

**TRK-UPD-004** (`source_suggested_black_box_confirmed`, wire, confidence: high). Each move
packet and `entity_position_sync` of a subject that is not a player carry the on-ground flag of the
row at the end of the tick. A codec that writes a constant flag for such a subject does not
conform. The flag of a player subject is out of scope (section 12, U4).

**TRK-UPD-005** (`source_suggested_black_box_confirmed`, wire, confidence: high). The path of an
update of a living entity is a list of steps. Each step is a position and the number of tracker
ticks since the step before. The tracker makes the list in this way:

1. `k` is the tick count of the open step. It is 0 at the first tracker tick.
2. Hook: in a tracker tick in which the subject bounced on a block, add a step at the position of
   that tick with `k` ticks, when `k > 0`, and set `k` to 0.
3. At an update, add a step at `P` with `k` ticks, when `k > 0`. This is the path of the update.
   It is a stepped path, or the linear path `P` when the list is empty.
4. At the end of each update, clear the list and set `k` to 0. This also occurs at an update that
   sends no move packet or only a rotation.
5. At the end of each tracker tick, after the update, add 1 to `k`.

The "start now" flag of a stepped path is true when the subject has the "needs sync" mark of
TRK-UPD-001; in G1 it is false. An entity that is not living keeps no list and sends the linear
path `P`; for it, TRK-UPD-011 replaces step 2.

**TRK-UPD-006** (`source_suggested`, semantic, confidence: medium). Hook: a move that the client
also simulates, for example a piston push, adds its displacement to each open step when its
squared length is more than `1.0E-5F`. No system of G1 makes such a move.

**TRK-UPD-007** (`source_suggested_black_box_confirmed`, wire, confidence: high). When the type
tracks velocity (TRK-TYPE-001), or the subject has the "needs sync" mark, an update compares the
velocity `v` with the last sent velocity `v0`. A living subject that flies with an elytra also
compares it; this is a hook. Let `q = |v − v0|²` in f64. The update sends
`set_entity_motion` with `v`, and sets `v0 = v`, when `q > 1.0E-7`, or when `q > 0` and
`|v|² = 0`. Hook: a hurt subject also sends `set_entity_motion` at the end of its tracker tick, to the
viewers and to itself (`entity-damage.md`). The type `llama_spit` sends no velocity at an update without the mark,
and the `bat` and the `wither` are mobs that do not track velocity.

**TRK-UPD-008** (`source_suggested`, wire, confidence: high). In each update, after the move
packet, the tracker compares the packed head yaw with the last sent packed head yaw. When they
differ, it sends `rotate_head` and keeps the new value. The head yaw goes only in an update.

An `entity_position_sync` that the update sends carries the head yaw (TRK-WIRE-003). The tracker
then sets the last sent packed head yaw to the packed value of that field, before the comparison.
Thus an update that sends `entity_position_sync` sends no `rotate_head` for the same head yaw.
The packet has the head yaw of the subject at the end of the tick, so the packed value of the
packet equals the current packed head yaw. A subject that is not living has the head yaw 0.0.

**TRK-UPD-009** (`source_suggested`, semantic, confidence: medium). A living subject that is not a
player has one tracker, which all viewers share. The updates of section 7 go to each
viewer that holds the subject, in the tick of the update. The update interval of a player in
`replication.md` §7.3 does not apply to such a subject. Section 7.1 states the subjects that the client
simulates, with the deviation TRK-DEV-006. The reason is TRK-CLI-001: the
client plays all steps of a path in the update interval, so a slower rate makes the mob move in
jumps.

**TRK-UPD-010** (`unresolved`, unspecified). The tick of the first update, relative to the tick
of the spawn, is a choice of the server. The reference runs the first update in the tick after
`summon`. A parity test must compare updates from the first update on, not by server tick.

### 7.1 Subjects that the client simulates

The vanilla client simulates the types of TRK-TYPE-005 from the last state that the server sent
(TRK-CLI-003). The rules of section 7 apply to them, with the additions of this section. A
subject of this section is never living, so it has the linear path, no step list and no head yaw.

**TRK-UPD-011** (`source_suggested_black_box_confirmed`, wire, confidence: high). Let a subject
that is not living bounce on a block in a tick (PHY-RST-004). At its tracker tick of the same
server tick, which runs after the entity ticks, and before the test of TRK-UPD-001, the tracker sets `c` to `floor(c / n) × n + n`. Thus that tracker tick is an
update. The later periodic updates and the test `c mod 60 = 0` of TRK-UPD-003 use the new `c`. A
type with no update interval sets `c` to 0 instead and gets no update from the bounce. A living
subject uses the bounce for a step (TRK-UPD-005, step 2), and its `c` does not change.

**TRK-UPD-012** (`source_suggested_black_box_confirmed`, wire, confidence: high). A falling block
and a primed TNT set the precise mark at the end of each of their ticks. The mark is true when the
move of that tick had a horizontal or a vertical collision (PHY-FLG-001), and false when it had
none. An update does not clear the mark. The mark only selects the first row of TRK-UPD-003; it
does not make an update. No other type of TRK-TYPE-005 sets the mark.

Thus a primed TNT on a block sends `entity_position_sync` at each update. Its fuse entry
(TRK-TYPE-005) changes in each tick, so each tracker tick is an update. A falling block in the air has no collision and sends relative moves.

**TRK-UPD-013** (`source_suggested_black_box_confirmed`, wire, confidence: high). The item
condition of TRK-UPD-003 applies only to an item, and only when the relative move fits
TRK-WIRE-001. Let `(dx, dy, dz)` be the delta of the move in units, and `x` and `z` the coordinates
of `P`. The coordinate `a` loses precision when `e(a) / 4096` in f64 is not equal to `a`, with `e`
of TRK-WIRE-001. Let `h` and `v` be the horizontal and the vertical collision flags of the last move
of the item (PHY-FLG-001). The condition is true when one of these is true:

- `v` is true, and `dx ≠ 0` and `x` loses precision, or `dz ≠ 0` and `z` loses precision;
- `h` is true, and `dx ≠ 0` and `z` loses precision, or `dz ≠ 0` and `x` loses precision.

The axes of the second case cross: an item that slides along a wall keeps the exact distance to
the wall. Test vectors: `x = 16.158561036770337` gives `e(x) = 66185` and loses precision; `x = 4.5`
does not.

**TRK-UPD-014** (`source_suggested`, wire, confidence: high). An arrow type of TRK-TYPE-005 has the
position and the rotation due at each update, also when they did not change. Thus it sends
`move_entity_pos_rot`, or `entity_position_sync` of the first or the second row of TRK-UPD-003,
at each update, and never `move_entity_rot` or no move packet. The one exception is an arrow at
rest (TRK-UPD-016). An accelerated projectile of
TRK-TYPE-005 sends the velocity of TRK-UPD-007 as one bundle: `bundle_delimiter`,
`set_entity_motion`, `projectile_power`, `bundle_delimiter`. The body of `projectile_power` is
the entity id, a VarInt, then the acceleration power, an f64. The acceleration power is a hook of
the projectile that has it.

**TRK-UPD-015** (`source_suggested_black_box_confirmed`, wire, confidence: high). The spawn bundle
of a type of TRK-TYPE-005 is `add_entity` with the last sent velocity (TRK-SPN-002), then
`set_entity_data` with the entries that are not default (TRK-SPN-001). It has no
`set_entity_motion` and no `update_attributes`. The last sent on-ground flag starts as the flag of
the subject when the tracker starts. A subject that `summon` makes has the flag false, so its first
update on a block is `entity_position_sync`.

**TRK-UPD-016** (`source_suggested_black_box_confirmed`, deviation, confidence: high). A subject
of TRK-TYPE-005 whose state did not change sends nothing (TRK-DEV-006). At an update,
the tracker sends no move packet when all these are true:

- `P` equals `B` on each axis in f64;
- the on-ground flag equals the last sent flag;
- the packed angles equal the last sent angles, also for an arrow;
- the subject did not stop a ride.

Such an update does not add 1 to the update count of TRK-UPD-003. The velocity and the entity data
of the update follow TRK-UPD-007 and TRK-DATA-005, so an equal velocity and a clean entry send
nothing. Otherwise TRK-UPD-003 selects the packet. A viewer of a subject at rest receives this:

| Subject at rest | Packets |
|-----------------|---------|
| item, experience orb, falling block | none |
| primed TNT on a block | `set_entity_data` with the fuse at each tracker tick, and no move packet |
| arrow in a block | none |
| item of a server that keeps the rest cycle velocity of TRK-UPD-017 | the velocity pair of TRK-UPD-017 only |

A falling block that lands leaves the world in that tick (`falling-block.md`), so it is never at
rest. TRK-DEV-006 gives the packets of the reference.

**TRK-UPD-017** (`black_box_confirmed`, unspecified). The item at rest of the reference sends
`set_entity_motion (0, −0.12, 0)` at each periodic update, and `set_entity_motion (0, 0, 0)` at the
next tracker tick. The pair comes from the rest cycle of the item, not from a rule of this
section. The client shows no difference: the item does not move on its block. A server may send
the pair or no velocity at all for an item at rest.

## 8. Wire encodings

**TRK-WIRE-001** (`source_suggested_black_box_confirmed`, wire, confidence: high). A relative
position unit is `1/4096` block. For a coordinate `a`, let `e(a) = floor(a × 4096 + 0.5)` on
the f64 product: a half rounds up, also for a negative value. `f64::round` rounds a negative half
away from zero, so `position_delta` of `delta_base.rs` differs for such a value. The delta of an axis from `B` to `P` is
`e(P) − e(B)`. A delta fits when each axis is in `[−32768, 32767]`. A stepped path fits when the
delta of each step from the step before fits; the first step starts at `B`. The client decodes an
axis with a delta of 0 as the coordinate of its base, without rounding. Test vector: `B = 0` and
`P = −0.5 / 4096` (exact in f64) give `e(P) = 0` and the delta 0; `f64::round` gives −1.

**TRK-WIRE-002** (`source_suggested_black_box_confirmed`, wire, confidence: high). The body of
`move_entity_pos` is:

1. the entity id, a VarInt;
2. the properties, a VarInt: bit 0 is the on-ground flag, and the bits from 1 up hold the step
   count `s`;
3. when `s = 0`: the delta of the linear path, three signed 16-bit integers `x`, `y`, `z`;
4. when `s > 0`: the "start now" flag, a boolean, then `s` steps. A step is the tick count, a
   VarInt, then the delta, three signed 16-bit integers.

`move_entity_pos_rot` has the same body, then the packed yaw and the packed pitch, one byte each.
`move_entity_rot` has the entity id, the on-ground flag as a boolean, the packed yaw and the packed
pitch, in this order. The order of earlier versions
(yaw, pitch, flag) reads the second frame as yaw 0 and pitch 142, which is not a pitch. The client rejects a step count that is more than the remaining bytes divided by 7.

**TRK-WIRE-003** (`source_suggested`, wire, confidence: high). The body of
`entity_position_sync` is:

1. the entity id, a VarInt;
2. the path: the kind, a VarInt, 0 for linear and 1 for stepped;
   - linear: the position, three f64 values;
   - stepped: the step count, a VarInt, then each step as three f64 values and the tick count, a
     VarInt, then the "start now" flag, a boolean;
3. the yaw, the pitch and the head yaw, in this order: three f32 values in degrees, not packed;
4. the on-ground flag, a boolean.

The path is the path of TRK-UPD-005 with absolute positions. The head yaw is the field between
the pitch and the on-ground flag.

**TRK-WIRE-004** (`source_suggested_black_box_confirmed`, wire, confidence: high). The packed angle of an f32 angle
`a` in degrees is the low 8 bits of `floor(f32(f32(a × 256.0F) / 360.0F))`, where the floor
gives a 32-bit integer. The client unpacks a byte `b` as the signed value of `b` times `360 / 256`.
The cast of the f32 floor to a 32-bit integer saturates, and NaN gives 0. The value 2.109375 is 1.5 units exactly:
the floor gives 1, a rounding gives 2. `ByteAngle::from_degrees` of `byte_angle.rs`
rounds to the nearest unit. It gives a different byte for each angle with a fraction of a unit of
0.5 or more, for example 1.0 degree (vanilla 0, `from_degrees` 1). `ByteAngle::to_degrees` unpacks
the byte as unsigned; only `mcrs_minecraft_client` reads it, and an unsigned angle is the same turn.

**TRK-WIRE-005** (`source_suggested_black_box_confirmed`, wire, confidence: high). The velocity of
`add_entity` uses the low-precision vector form of MVC-PKT-022 (`movement-checks.md`). The body of
`set_entity_motion` is the entity id, a VarInt, then the velocity in the same form.

**TRK-WIRE-007** (`source_suggested`, wire, confidence: high). The body of `add_entity_motion`
(clientbound, play) is, in this order:

1. the entity id, a VarInt;
2. the impulse, a vector in the low-precision form of MVC-PKT-022.

The packet has no other field. Its id is the id that follows `add_entity` in the clientbound play
list of `assets/mcrs/reports/packets.json`. The server sends it to the player that controls the
entity (`explosions.md`, EXP-KNB-001).

**TRK-WIRE-006** (`source_suggested`, wire, confidence: high). `remove_entities` holds a list of
network ids, each a VarInt. The reference sends one packet with one id for each removal. A server
can put more ids in one packet; the client removes each id of the list.

## 9. Removal

**TRK-REM-001** (`source_suggested_black_box_confirmed`, wire, confidence: high). When a pairing
ends, the viewer receives `remove_entities` with the network id of the subject. A pairing ends
when TRK-RNG-002 or TRK-RNG-003 ends it, when the subject leaves the world (TRK-LIFE-004), or when
the subject leaves the dimension. The removal of a killed
zombified piglin comes in the tick of DMG-DTH-003, after `entity_event` 60.

## 10. Client behaviour

**TRK-CLI-001** (`source_suggested`, client agreement, confidence: medium). The vanilla client
interpolates a living entity over `m` client ticks. For a player, `m` is 3. For another living
entity, `m` is the update interval of its type. When a move arrives:

- When the "start now" flag is true, the client drops the steps that it did not play.
- It adds the steps of the path. A linear path is one step whose weight is the update interval of
  the type. A step of a stepped path has its tick count as its weight.
- It sets the time that remains to `m`.

In each tick, it plays the share `1 / (time that remains)` of the weight that remains. Thus the
client plays all queued steps within `m` ticks of the last move. A rotation of the move is
spread over the steps in proportion to their tick counts.

**TRK-CLI-002** (`source_suggested`, client agreement, confidence: medium). The client ignores a
move, a data, a motion or a removal packet for a network id that it does not know (REPL C1).

**TRK-CLI-003** (`source_suggested`, client agreement, confidence: medium). The vanilla client
shows a subject of TRK-TYPE-005 in this way:

- It runs its own simulation of the subject in each client tick, from the last position and
  velocity that the server sent.
- A move or a sync sets the position at once, with no interpolation. The orb is the exception: it
  moves to the new position by linear interpolation over 3 client ticks.
- Of a path, it uses only the end position. A stepped path changes only the bytes.
- An `entity_position_sync` sets the position at once when the new position is more than 64
  blocks from the client position (squared distance more than 4096), or when the client does not
  simulate the subject at that time. A relative move has no such check.
- `set_entity_motion` sets the velocity. An arrow also starts its life count again and leaves the
  block that it is in.

**TRK-CLI-004** (`source_suggested`, client agreement, confidence: medium). A server that breaks a
rule of section 7.1 or TRK-UPD-007 for a subject of TRK-TYPE-005 shows this to a player:

| Broken rule | What the vanilla client shows |
|-------------|-------------------------------|
| TRK-UPD-007, no velocity | the subject keeps its old velocity and drifts, then jumps at the next update with a position |
| TRK-UPD-001, no update for the "needs sync" mark | after a push on the server, the subject moves on the old path for up to one interval (1 second for an item), then jumps |
| TRK-UPD-011, no jump of `c` | a bounce that the client did not simulate shows up to one interval late |
| TRK-UPD-012, no sync for the precise mark | the position keeps an error of up to 1/8192 block on an axis; at a block edge the subject can fall on the client and not on the server |
| TRK-UPD-013, no item sync | an item that slides along a block, or rests at its edge, jitters or falls on the client |
| TRK-UPD-003, no zero move of `c mod 60 = 0` (TRK-DEV-006 removes it for a subject at rest) | a drift of the client simulation stays until the next change of the position |
| TRK-UPD-014, no `projectile_power` | an accelerated projectile on the client does not speed up as on the server, and jumps at each update |
| TRK-UPD-015, no velocity in `add_entity` | the subject stands still until the first update, then jumps |
| TRK-UPD-005, a stepped path | nothing; only the bytes change (TRK-CLI-003) |

**TRK-CLI-005** (`source_suggested`, client agreement, confidence: medium). The client applies
`add_entity_motion` to the entity with the network id of the packet. It ignores the packet for an
id that it does not know (TRK-CLI-002). It adds the impulse to the current velocity of the entity,
and then it sets the velocity to the sum as TRK-CLI-003 states for `set_entity_motion`. The packet
adds to the velocity of the client. It does not replace that velocity.

**TRK-CLI-006** (`source_suggested`, client agreement, confidence: medium). The client applies the
head yaw of `entity_position_sync` to a living entity that its own player does not control. The
head turns to the new head yaw in 3 client ticks, as for `rotate_head` (`client-entities.md`). The
step count is the constant 3. It is not a field of a packet. The client ignores the head yaw for
an entity that its own player controls.

## 11. Intentional deviations

### TRK-DEV-001: No first spawn setup

- **Rule:** TRK-SUM-002, step 6, TRK-SUM-011 and ANIM-SPAWN-001, for the types of the table below.
- **Reference:** `summon` without `<nbt>` gives the mob the first spawn setup of its type. The table
  lists the setup. Let `D` be the local difficulty factor of the position. It is 0 for a regional
  difficulty below 2 and 1 above 4. It is linear between them.
- **Visible to the client:** yes. A summoned mob of the table gets no row of its setup. Thus a mob
  holds nothing, wears nothing, rides nothing and has no effect. It is an adult of the default form
  of its type. For example, a wolf has the variant `pale` and the sound variant `classic` in each
  biome. In each biome, a summoned `pig`, `cow` or `chicken` has the variant `temperate`, a `sheep`
  has `white` wool, and a `villager` has the type `plains`.
- **No difference:** the cave spider. It has no setup in the reference: no bonus, no left hand, no
  rider and no effect.
- **No difference:** the baby of a farm animal. A `summon` makes a spawn group of one animal
  (ANIM-SPAWN-002). Thus the first spawn setup never makes a summoned `pig`, `cow`, `sheep` or
  `chicken` a baby, in the reference and in mcrs.
- **Test:** a differential test summons each mob of the table with an empty `<nbt>`. Thus the
  reference applies no first spawn setup.

| Types | Setup of the reference that `summon` does not apply |
|-------|------------------------------------------------------|
| `zombie`, `husk`, `drowned`, `zombified_piglin` | a baby with the probability 0.05; the chicken of a baby; the zombie bonuses |
| `zombie`, `husk` | armor with the probability `0.15 · D`; an item in the main hand with the probability 0.01, or 0.05 on the difficulty `hard`: 1/6 `iron_sword`, 1/6 `iron_spear`, 4/6 `iron_shovel` |
| `drowned` | an item in the main hand with the probability 0.1: 10/16 `trident`, 6/16 `fishing_rod`; a `nautilus_shell` in the off hand with the probability 0.03, which always drops |
| `zombified_piglin` | in the main hand a `golden_sword`, or a `golden_spear` with the probability 1/20 |
| `skeleton`, `stray` | a `bow` in the main hand, always; armor with the probability `0.15 · D`; picks up items with the probability `0.55 · D` |
| `zombie`, `husk`, `drowned`, `zombified_piglin`, `skeleton`, `stray` | random enchantments on the equipment, with a probability that increases with `D`; on 31 October, with an empty head slot, a `carved_pumpkin` with the probability 0.225 or a `jack_o_lantern` with 0.025 |
| `spider` | a `skeleton` rider with the probability 1/100, with its own setup; on the difficulty `hard`, with the probability `0.1 · D`, one infinite effect: `speed` 2/5, `strength` 1/5, `regeneration` 1/5, `invisibility` 1/5 |
| `villager` | the villager type of the biome, and the entry 20 true (TRK-DATA-014) |
| `pig`, `cow`, `chicken` | the variant of the biome (ANIM-VAR-003). `summon` does apply the sound variant (ANIM-VAR-004) |
| `sheep` | the wool colour of the climate class (ANIM-VAR-005) |
| `cat` | a variant from its spawn conditions; a random sound variant |
| `wolf` | a variant of the biome; a random sound variant (WOLF-VAR-003) |
| `frog` | a variant of the biome |

The chicken of a baby: with the probability 0.05, the baby rides a chicken near it that has no
rider. The chicken is within 5 blocks on X and Z and 3 blocks on Y. When no such chicken exists, the
baby rides nothing. In the other cases, with the probability 0.05, it rides a new chicken.

The zombie bonuses, with each `u` an independent uniform value in `[0, 1)`:

- the mob picks up items with the probability `0.55 · D`;
- the mob can break doors with the probability `0.1 · D`;
- the base of the attribute `spawn_reinforcements` is `0.1 · u`, and 0 for a `zombified_piglin`;
- a bonus of `0.05 · u` on `knockback_resistance`;
- a modifier `add_multiplied_total` on `follow_range` with the amount `1.5 · u · D`, only when the
  amount is more than 1;
- with the probability `0.05 · D`, the mob is a leader. A modifier
  `add_multiplied_total` with the amount `1 + 3 · u` multiplies its max health by 2 to 5, and it starts
  with full health. Its `spawn_reinforcements`
  increases by `0.5 + 0.25 · u`, and it can break doors.

Provenance: `source_suggested` for the setup of the reference; `design` for the deviation. Kind:
deviation. Confidence: high.

### TRK-DEV-002: Keys of the `nbt` argument

- **Rule:** TRK-SUM-003 and TRK-SUM-005.
- **Reference:** the reference loads each key of the compound into the new entity, and ignores an
  unknown key.
- **This server:** the keys of TRK-SUM-003 load into an entity, except the keys of TRK-DEV-010. Each
  other key fails. In the compound `equipment`, only the key `saddle` with the item
  `minecraft:saddle` loads.
- **Reason:** a command must not make an entity that differs from its text without a message.
- **Visible to the client:** yes. A command with a key fails with `commands.summon.failed`, and no
  entity appears. The server never gives a different meaning to a key.
- **Bug reference:** none.
- **Test:** a differential test does not summon with a key that this server rejects.

### TRK-DEV-010: Keys of a value that the server does not have

- **Rule:** TRK-SUM-005, the keys `Age`, `InLove`, `EggLayTime` and `equipment`.
- **Reference:** each key sets its value.
- **This server:** the command fails with `commands.summon.failed`, also when the value is the default
  or a wrong value. No entity appears. A key becomes valid together with the component that it sets:

  | Key | Component |
  |-----|-----------|
  | `Age` | the age (ANIM-AGE-001) |
  | `InLove` | the love time (ANIM-LOVE-002) |
  | `EggLayTime` | the egg timer (ANIM-TICK-001) |
  | `equipment` | the saddle slot |

- **Reason:** the server has none of these components. A command must not make an entity that differs
  from its text without a message.
- **Visible to the client:** yes. The operator reads the failure.
- **Bug reference:** none.
- **Test:** a differential test does not use a key of the table before its component exists.

### TRK-DEV-011: `PersistenceRequired` has no effect

- **Rule:** TRK-SUM-005, the key `PersistenceRequired`, and TRK-SUM-007.
- **Reference:** the save holds the value, and a mob with the value true skips the removal steps 3 and
  4 of AIT-VAN-020. A warden with the value true does not dig into the ground.
- **This server:** the command accepts the key with each value and does not keep the value.
- **Reason:** the server does not save a mob, does not do the removal steps, and has no dig of a
  warden. Thus each mob behaves as a mob with the value true. The key becomes effective together with
  the first of these three behaviours.
- **Visible to the client:** no, except for a read of the saved data: `data get` and the selector
  option `nbt` do not find the key.
- **Bug reference:** none.
- **Test:** a differential test does not read the key, and does not wait for the removal of a mob
  without it.

### TRK-DEV-004: Pairing by distance

- **Rule:** TRK-RNG-002 to TRK-RNG-004.
- **Provenance:** `design`, an owner decision of 2026-12-25.
- **Reference:** a viewer sees a subject at a horizontal distance of `R` or less, with `R` of
  TRK-RNG-001, and only after its client has the column of the subject.
- **G1, players:** a viewer sees a player at a horizontal distance of 128 blocks or less, and keeps
  it up to 136 blocks. Each player has the update interval of 2 ticks. The server has no limit of shown
  players.
- **G1, other subjects:** a viewer holds a subject inside the range of its type (REPL §7.4,
  "Subjects with a tracking range").
- **G1, all subjects:** the server does not use the view distance of the viewer or the column of the
  subject.
- **Visible to the client:** yes. When the product of the viewers and the players that are not hidden
  is more than 128 × 128, a new player can appear up to 10 ticks late. A client with a view distance
  of less than 8 sees subjects in columns that it does not have (U2).
- **Test:** a differential test keeps each subject well inside the range of its type and the view
  distance of the viewer. It does not compare a pairing near these limits.

### TRK-DEV-005: Only the mob types and the item

- **Rule:** TRK-SUM-002 and TRK-SUM-009.
- **Reference:** `summon` makes each summonable type.
- **This server:** `summon` makes exactly these types:

  | Class | Types | Property |
  |-------|-------|----------|
  | mob | `pig`, `cow`, `sheep`, `chicken`, `cat`, `wolf`, `frog`, `zombified_piglin`, `warden`, and the types of TRK-TYPE-006 | the server has the type data (TRK-TYPE-001) of the type, and the type is a mob (TRK-SUM-009) |
  | not a mob | `item`, `falling_block` | none; a rule states the state after a summon (IEN-SPN of `item-entity.md`, FBK-DAT-004 of `falling-block.md`) |

  The property gives the first row, so an implementation derives it and keeps no list. A new mob
  type joins with its type data. No data gives the second row: a type joins it with the rule that
  states its keys and its start values.
- **Reason:** a type without type data has no correct tracking, box or attributes. For the other types
  of TRK-TYPE-005 (`tnt`, `experience_orb` and the projectiles), no rule states the state after a
  summon.
- **Visible to the client:** yes. `summon` of another summonable type fails with
  `commands.summon.failed`, and no entity appears.
- **Bug reference:** none.
- **Test:** a differential test summons only the types of the table.

### TRK-DEV-006: A subject at rest sends nothing

- **Rule:** TRK-UPD-016. `replication.md`, principle 6: a field of items at rest costs zero bytes,
  and the work of the tracker is in proportion to change.
- **Reference:** a subject of TRK-TYPE-005 at rest sends a relative move with the delta
  `(0, 0, 0)` at each update of `c mod 60 = 0`, and `entity_position_sync` at the update after the
  update count passes 400. The rest cycle of an item gives the "needs sync" mark each 4 ticks, and
  each of these updates counts. A primed TNT on a block sends `entity_position_sync` at each
  tracker tick, because the precise mark is set (TRK-UPD-012) and the fuse makes each tick an
  update. An arrow in a block sends `move_entity_pos_rot` with a zero delta at each update.
 
- **Visible to the client:** no, while the client simulation agrees with the server. The client
  starts from the last sent state and runs the same model on the same blocks, so the subject stays
  where the server has it. The refresh of the reference corrects only a client whose blocks differ
  from the server, for example a ghost block after a refused block break. Then the subject stays at
  the wrong place on that client until its state changes on the server or the pairing starts
  again. This case is the same for each type of TRK-TYPE-005, so no type keeps the reference rule.
- **Test:** a differential test does not compare the packets of a subject at rest. It compares the
  state of the subject on the client.

### TRK-DEV-007: The order of `update_attributes` for a player subject

- **Rule:** TRK-UPD-002, step 3.
- **Provenance:** `design`, an owner decision of 2026-11-15.
- **Reference:** each update sends `update_attributes` before `rotate_head`, as TRK-UPD-002 orders.
- **This server:** for a player subject, `update_attributes` comes after the `rotate_head` of the
  same tick. A mob subject follows TRK-UPD-002 as written.
- **Reason:** the move and the head turn of a player subject go out together in its update.
  That update does not occur in each tick. A change of an attribute instance goes to each viewer in the tick of the change. The order of TRK-UPD-002 delays the attribute entries
  to the next update of the player.
- **Visible to the client:** no. The two packets change independent state of the client, so the
  result on the client is the same.
- **Test:** a differential test does not compare the order of `update_attributes` and `rotate_head`
  of a player subject.

### TRK-DEV-008: Network ids of one dimension

- **Rule:** TRK-ID-001, TRK-ID-002 and TRK-ID-004.
- **Reference:** all entities of the server, players included, take the next number of one 32-bit
  sequence. Thus two entities in two dimensions have different network ids until the sequence starts
  again. After that, only the entities of one dimension are sure to have different network ids. An
  entity that changes dimension gets a number that differs from its old one. A packet can name an
  owner or a causing entity that is in another dimension.
- **Reason:** a client has the entities of one dimension at a time. A network id that is unique in
  one dimension is sufficient for it. The network id of a player stays unique in all dimensions, also
  after the reference would start its sequence again.
- **Visible to the client:** no, while the server obeys TRK-ID-004. The vanilla client finds
  no entity for the network id of another dimension, so "no entity" gives the same result. A person who
  compares the packets of two clients in two dimensions can see one network id for two entities.
- **Bug reference:** `none`.
- **Test:** a differential test compares network ids only inside one dimension. It pairs the entities
  of two dimensions by their UUID.

### TRK-DEV-009: Even network ids

- **Rule:** TRK-ID-001.
- **Reference:** the network ids of entities that are not players are even or odd, as the sequence
  gives them.
- **Reason:** the odd network ids are free for the players, so a player never meets its own network
  id in another dimension.
- **Visible to the client:** yes, in two cases:
  - The passengers fill all seats of a boat, and one of them is an animal. The client turns the
    animal by 90 degrees from the yaw of the boat for an even network id, and by 270 degrees for an
    odd one. Thus each animal looks to the right side of the boat. In the reference, some animals look
    to the left side.
  - The merge group of an experience orb is its network id modulo 40 (`experience.md`, XP-SPN-002).
    Only 20 of the 40 groups occur. Thus two orbs of one value have equal groups two times as often
    (XP-MRG-001). The experience points do not change.
- **Bug reference:** `none`.
- **Test:** a differential test ignores the side of an animal in a full boat. XP-MRG-001 already
  excludes the selection of the orbs that merge.

### Known vanilla quirks

| Rule | Quirk |
|------|-------|
| TRK-SPN-001 | The first update of the reference sends `set_entity_data` and `update_attributes` again, with the values of the spawn bundle. A server does not need to send them again. |
| TRK-RNG-004 | A subject whose column waits to be sent at its spawn stays hidden until the viewer or the subject moves to another section (TRK-E5). |
| TRK-UPD-001 | Under `/tick freeze`, the reference still runs the trackers in each server tick, and a `/tick step` moves the entity only once. An experiment on the update timing must not freeze the ticks. |
| TRK-UPD-017 | An item at rest sends the velocity `(0, −0.12, 0)` and then `(0, 0, 0)` in two tracker ticks after each periodic update (TRK-E7). |

## 12. Unresolved

- **U1**: no corpus gives the type data of TRK-TYPE-001.
- **U2**: TRK-RNG-004 has no observation of a vanilla client that receives an entity before its
  column. The vanilla server never sends one (TRK-E5).
- **U3**: the exact entry of the effect particle list (serializer 17) and of the custom name
  (serializer 6) have no captured bytes. G1 sends neither.
- **U4**: the player codec writes the on-ground flag `true` in each move of a player subject. The
  accepted state of a player has the flag, but no rule
  states yet whether a change of the flag of a player forces `entity_position_sync`.
- **U5**: the client gives the eight parts of an ender dragon the eight network ids after that of the
  dragon. An `attack` on a part names such an id. No rule states yet how these ids stay different
  from the odd ids of the players and the even ids of the other entities (TRK-ID-001). The type
  tables have no ender dragon (TRK-DEV-005).
- **U6**: the results of TRK-E11 have no recording in the repository.

## 13. Experiments

Each experiment ran against the vanilla server on a flat world with a probe client that decodes the
entity packets. The rules cite them as provenance.

- TRK-E1: summon a zombified piglin, step the ticks, kill it, teleport it away. It gives the spawn bundle and the removal.
- TRK-E2: log the packets of a falling piglin with the times. It gives the update cadence and the entity data layout.
- TRK-E3: summon piglins at distances from the probe, with two view distances. It gives the tracking range.
- TRK-E4: summon with varied yaws and read the angle bytes. It gives the angle encoding.
- TRK-E5: delay the column and summon in it. It gives the pairing delay of a waiting column.
- TRK-E6: summon a piglin that falls in a farm chamber. It gives the fall path of a piglin.
- TRK-E7: log items, falling blocks, TNT, orbs and projectiles. It gives the tracker of the types that the client simulates.
- TRK-E8: join a client near a zombie that attacks a villager, and near a pig. Run `data merge` on each with `NoAI:1b`, then with `NoAI:0b`. It gives the "no AI" flag of the entry 15. Recording: the case `entity_data` of `tools/vanilla-server/experiments/mob-without-ai/recording.json`.
- TRK-E9: summon a farm animal with one key of TRK-SUM-005 and read the key with `data get entity`. Do it for a correct value, each other numeric tag, a wrong tag and a value out of range. Recording: the array `summon_key` of `docs/spec/fixtures/entity-rotation.json`.
- TRK-E10: summon a pig with each form of `DeathLootTable` and `DeathLootTableSeed`, read the key, and kill the pig with `damage`. Read the dropped stacks. Summon with fractions and with numbers out of range. Summon a cat, a wolf, a frog, a zombified piglin and a warden, and read their keys. Summon a player and a fishing bobber. Recording: the arrays `summon_loot`, `summon_number` and `summon_type` of `docs/spec/fixtures/entity-rotation.json`.
- TRK-E11: freeze the ticks. Summon a pig, a zombified piglin, a warden, a TNT, an experience orb, an arrow and an armor stand without `Motion`, then with each value of `Motion` that TRK-SUM-005 names. Read `Motion` with `data get entity` before and after one `tick step 1`. Summon two entities with one `UUID`: the second command gives `commands.summon.failed.uuid`.
- TRK-E12: summon each type of TRK-TYPE-006 with `{}`, then let the mobs look at a player that moves above and below them. It gives the spawn bundle and the head limits of these types. The input and the record are in `tools/vanilla-server/experiments/land-mobs/`.
