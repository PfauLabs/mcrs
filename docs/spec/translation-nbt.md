# Item components in NBT in a translated session: behavioural specification

Version: see `assets/minecraft/version.json`.

A text, a dialog, a lock and a block entity can hold item components in NBT. A client that decodes
such a component with an unknown name can close the session. This document states one rule for each
translated session, from protocol 769 to protocol 777. Each translation hop states only its own
differences, and cites this document.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **down hop**, **up hop**, **substitute**, **body** and **counter**: as
  `translation-777.md`, section 0.1, defines them.
- **Hop**, **lower version** and **upper version**: as `translation-claims.md`, section 0.1, defines
  them. **Persistent form** has the definition of the same section.
- **Component compound**: a compound `components` in NBT. Each key is a component type, and each
  value is the persistent form of a value of that type. A key with the prefix `!` is a removed type.
- **Carrier**: the value of a packet that holds the NBT. The carriers are a hover, a dialog, block
  entity data, the NBT of an entity, a lock, a partial predicate and a body.
- **Text**, **style** and **dialog**: as `translation-775.md`, TR775-SUB-016, states their forms.
- **Test**: an item predicate, a block predicate or a partial predicate. An **entry of a test** is
  as `translation-775.md`, TR775-SUB-009, item "Entries of a test", defines it.
- **Unknown name**: a key of a static registry of the upper version that the lower version does not
  have in the same registry.
- **Map by value**: a map that finds a reference by the value of a String, and not by its field.
  `translation-777.md`, TR777-CFG-006, states it.
- **Short key** and **full key**: a short key is a String with no `:`, or with `:` as its first
  character. Its namespace is `minecraft` (`registry.md`, REG-ID-001). Its full key is the key with
  the namespace. The full key of `pig` and of `:pig` is `minecraft:pig`.
- **Id position**: a place in NBT whose field gives the registry of the String in it. TRN-NBT-007
  lists the id positions.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. A rule with the label `design` states a
translation choice. The reference has no translation, so such a rule is never a deviation.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TRN-NBT` | the map of a component in NBT in a hop |
| `TRN-CLS` | the result of an unknown name in the client |
| `TRN-HOP` | the differences of each hop |
| `TRN-EXP` | the experiments |

### 0.4 Scope

In scope: each item component in NBT that a down hop sends to a client, and each text, dialog and
item predicate that holds one. In scope also: the same values in a stack from the client.

Out of scope: the network form of a component, the substitutes and the forms of each version. The
hop documents state them. `translation-claims.md` states the claims of a container click.

---

## 1. The map of a component

### TRN-NBT-001: Map by shape

- **Observer:** the client and a player.
- **Behavior:** the down hop finds each value of a component compound by its field. The component
  type gives the shape of its value, and the shape gives the registry of each name.
- **Same map in each carrier:** a component gets the same map in each carrier and at each depth. The
  hop applies the rule of the same component in the patch of an item stack to the persistent form.
- **Places:** these places hold a component compound:
  1. the item of a hover `show_item`, in each text and in each style of TR775-SUB-016;
  2. the `item` of each `item` element of a dialog. The dialog can be a body, an inline dialog of
     `show_dialog` or an inline dialog of a click event;
  3. each item stack in block entity data and in the NBT of an entity. TRN-HOP-001 gives the hops
     that keep this NBT when it is in a component of a stack;
  4. the block entity itself, in its own key `components`;
  5. the exact components of an item predicate or of a block predicate. Examples are the predicate
     of `minecraft:lock` and that of a partial predicate `minecraft:container`;
  6. each nested stack in a component, for example a stack of `minecraft:container`.
- **Texts in a component:** the value of `minecraft:custom_name` and each other text of a component
  maps as a text. The hover of such a text is place 1 again.
- **Partial predicates:** an item predicate and a block predicate can have a compound `predicates`.
  It maps as the list of partial predicates in the network form. The hop document states its forms.
  For the hop 769, `translation-769.md`, TR769-ITEM-008, states each of them.
- **Texts of a block entity:** in block entity data and in the NBT of an entity, a text maps by its
  shape. `translation-770.md`, TR770-TXT-001, item "Text fields of a block entity", lists the
  fields. A field that only a newer version has is also such a field.
- **Item stack in a block entity:** a compound is an item stack when its String `id` is an item key.
  It must also have a numeric `count` or a compound `components`. The `id` can be a short key
  (TRN-NBT-007).
- **Map by value:** the map by value applies only to the other Strings of a body, a block entity and
  the NBT of an entity. It never applies in a text, a component compound or an item
  predicate. For the NBT of an entity in a component, TRN-HOP-001 states which hop applies it. It
  finds only a full key. TRN-NBT-007 states the places of a short key.

Provenance: `design`. Reason: the field of a name gives its registry. A map by value changes the
words that a player reads, and a key with a conflict has one meaning only by its field. One map for
each carrier keeps equal stacks equal. Kind: wire. Confidence: high.

### TRN-NBT-002: Values that never change

- **Observer:** the client and a player.
- **Behavior:** no hop changes these values, and no hop looks for a name in them:
  1. the value of `minecraft:custom_data`;
  2. the `payload` of a click event `custom`;
  3. the `payload` of a dialog action `custom`, and the `additions` of a dialog action
     `minecraft:dynamic/custom`;
  4. the words of a text: a literal text, a translation key, and a String of `with`.
- **Removal of the holder:** a hop can remove the full component or the full click event that holds
  the value. An example is a click event `custom` for protocol 770 (`translation-770.md`,
  TR770-TXT-001).
- **Free NBT of a test:** the value of a partial predicate `minecraft:custom_data` and the `nbt` of a
  block predicate are also such values. Their form in a component compound is a String of SNBT or a
  Compound. The hop 769 changes the form and keeps the value (`translation-769.md`,
  TR769-ITEM-008).

Provenance: `source_suggested` for the reader: no client looks for a name in these values. `design`
for the behaviour. Reason: a plugin writes these values and reads them again from the client. A
String that is equal to a key has no known meaning there. Kind: wire. Confidence: high.

### TRN-NBT-003: Unknown name

- **Observer:** the client, a player and a user of the library.
- **Scope:** an unknown name in each static registry of TRN-CLS-002. Examples are an item, a block, a
  sound, an entity type, an attribute and a component type. A name that neither version has is out of
  this scope: the translator does not check it, because a client of the upper version rejects it too.
- **Behavior:** the down hop applies the wire rule of the hop to the name:
  1. A name with a substitute becomes the substitute. It adds to no counter (TR777-GEN-004, step 5).
  2. A sound with no substitute becomes the compound `{sound_id: <key>}`. In a list, each sound of
     that list gets this form. It adds to no counter.
  3. A name with no substitute goes away with the value that the wire rule removes. For an
     attribute, it is the modifier. For a component type, it is the key with its value. For a type in
     `hidden_components` of `minecraft:tooltip_display`, it is the entry of the list. The hop
     removes this entry also in the network form of a stack.
- **List with no entry:** the list or the set stays when its last entry goes away. An empty set
  matches nothing, and an absent field can match each value.
- **Exception:** a block key of `minecraft:debug_stick_state` follows TRN-NBT-005, not step 1.
- **Count:** each removal of step 3 adds 1 to `degraded`. The exceptions are the cases of
  TR777-GEN-004, item "Same meaning". Examples are a removed type of a patch for which the item has
  no default, and an entry of `hidden_components`.
- **Test:** the removal of an entry of a test always adds 1 to `degraded`.
- **Two names with one substitute:** a list can then hold the same key two times. The hop keeps both.
- **Tag name:** a tag name stays. The hop keeps each tag of the server in the update tags packet.
- **Synchronized registry:** a key of a synchronized registry stays, because the client gets its
  entries from the server. TRN-HOP-001 lists the types whose registry the client does not have.

Provenance: `design`. Reason: a stack in a hover and the same stack in a slot then show the same
values, and one table of substitutes serves both. Kind: wire. Confidence: high.

### TRN-NBT-004: Component with no valid value

- **Observer:** the client, a player and a user of the library.
- **Directions:** the rule applies in the down hop and in the up hop. The **receiver** is the lower
  version for the down hop and the upper version for the up hop.
- **Valid value:** a value of a component is valid when it has the persistent form of its type in
  the receiver. The hop tests it after each map of the hop. These values are not valid:
  - a value with a wrong tag type or with no required field;
  - a number out of the range of its field;
  - a component type or a partial predicate type that the receiver does not have, when TRN-NBT-003
    did not remove it.
- **Absent field:** a field is required only when `item-stack.md`, STK-SHP-086, states it for the
  receiver. A value with another absent field is valid, and so is a value in a bare form. The
  hop keeps such a value.
- **Not tested:** the hop does not test a tag name or a key of a synchronized registry. A session
  with no translation gives the same result for such a key.
- **Hover of an entity:** the `id` of `show_entity` is valid when it is a String with the form of an
  identifier. The `uuid` is valid when it has a saved form of `text-component.md`, TXT-HOV-003. The
  direction gives the places of the test:
  - The up hop tests the two fields in each text of a stack from the client.
  - The down hop tests them in each text of a component compound (TRN-NBT-001, item "Places"). It
    also tests them in each text of an inline dialog, in `show_dialog` and in a click event.
  - The down hop does not test them in another text. Examples are a chat message, a style, a text of
    a stack in the network form and a text of a block entity. There, the hover stays as the server
    sent it, and the maps of the hop apply to it.
- **Behavior:** the hop removes a value that is not valid, with the smallest holder of this list. An
  exception is a value in a lenient field, for which item "Lenient field" gives the result.
  1. **Component:** the hop removes the nearest key of a component compound that holds the value.
     For a nested stack, it is the key in the compound of the nested stack. The `id` and the `count`
     of a nested stack are in the value of the outer component.
  2. **Partial predicate:** the value can have a key of a compound `predicates` around it that is
     nearer than the key of step 1. The hop then removes that key of `predicates`. The `items`, the
     `count`, the `components` and the other keys of `predicates` stay.
  3. **Network form:** a value in NBT in the network form of a component can have no key of step 1 or
     step 2 around it. An example is the `items` of `minecraft:lock`. The hop then removes the
     component. For the NBT of a partial predicate in a list, it removes the entry of the list.
  4. **Hover:** for the `id` or the `count` of `show_item`, or the `id` or the `uuid` of
     `show_entity`, the hop removes `hover_event`. The text and its other fields stay.
  5. **Dialog:** for the `id` or the `count` of the item of an `item` element, the hop removes that
     element from `body`. When `body` is one element and not a list, it removes `body`.
  6. **Lock of a block entity:** a value of `lock` can have no key of step 1 or step 2 around it.
     The hop then removes the key `lock`.
- **Lenient field:** `item-stack.md`, section 8.8, gives the fields with the key `read: lenient`.
  When the value of such a field is not valid, the hop removes only that field. The map around the
  field and its other fields stay. This applies in both directions. Examples are:
  - a `filtered_messages` with three texts, or with one element that is not a text;
  - a `range` of an inline sound event that is a String;
  - a `duration` of a stew effect that is a String.
- **Order:** the hop tests the inner value first. The holder stays when it is valid with no inner
  value. This applies also to a lenient field. An example is a component that is not valid in a hover
  of a `filtered_messages`. The hop removes that component by step 1, and the field stays.
- **Stack of a block entity:** a stack with an `id` or a `count` that is not valid stays. The
  receiver loses only that stack (TRN-CLS-001, TRN-EXP-003).
- **Compound that stays:** TRN-HOP-001 marks some compounds with "stays". The rule applies there only
  to the values that the hop document names.
- **Count:** each removal of steps 1 to 6 adds 1 to `degraded` in the down hop and 1 to `pruned` in
  the up hop. The values that go away with the holder add nothing.
- **Count of a lenient field:** the removal of a lenient field adds 0 to `degraded` and 0 to
  `pruned`. It is case 1, "Implied value", of TR777-GEN-004, item "Same meaning". For the up hop, it
  is an exception to step 3 of TR777-GEN-004.
- **Session:** the hop delivers the packet and does not close the session. This rule is an exception
  to the item "Untranslatable value" of each hop document. For the up hop, it is an exception for a
  value in NBT only. A stack whose network form does not decode closes the session, as each hop
  document states.
- **Result for a lenient field:** the receiver uses the default of the field, or no value when the
  field has no default. It gives the same result for the value that is not valid. Thus a session with
  no translation shows the same sign, plays the same sound and gives the same effect.
- **Result in the down hop:** a tooltip does not show the removed value. A test with a removed entry
  is true for more stacks or more blocks. The server tests its own stack, so the result of the game
  does not change.
- **Result in the up hop:** the server holds the stack with no removed value.
  - A lock in the `block_entity_data` of a chest has no effect on the placed chest. The placed chest
    is open to each player, with a valid lock and with a lock that is not valid. Thus the removal
    changes nothing for a player.
  - A server with no translation refuses a stack whose own component `minecraft:lock` is not valid,
    and it closes the session. Here the session stays. The placed chest accepts more items than the
    lock that the client sent, or it has no lock.

Provenance: `black_box_confirmed` (TRN-EXP-003) for the results of a server with no translation.
`design` for the removal. Reason: an owner decision prefers a lost value to a closed session. The
nearest key is the smallest part that the receiver can lose, and a lock keeps each other test. One
rule for both directions gives one result for one value.

`design` for the removal of a lenient field and its count. `item-stack.md`, STK-SHP-029, STK-SHP-044
and STK-SHP-071, give the provenance of its reader. Reason: the reader of each version ignores the
value, so no side loses a value. The hop removes the field because it cannot map the names in such a
value. A counter of a loss must not show a removal that no side can see.

`design` for the places of the hover of an entity. Reason: the writer of a text always writes a valid
`id` and a valid `uuid` (`text-component.md`, TXT-HOV-001 and TXT-HOV-003). A component compound and an
inline dialog can hold each NBT value, and one that is not valid closes the session (TRN-CLS-001). A
text of a block entity costs only its own value. The client can send each value, so the up hop tests
each text. Kind: wire. Confidence: high.

### TRN-NBT-005: State of a debug stick

- **Observer:** the client, and a player in creative mode.
- **Form:** the value of `minecraft:debug_stick_state` is one Compound in NBT. The network form and
  the persistent form are equal. Each key is a block key. Its value is a String, the name of a
  property of that block.
- **Client:** each client from protocol 769 to protocol 778 checks each entry against its own blocks.
  An unknown block key or an unknown property name makes the full component fail, also when another
  entry is correct. An empty Compound decodes. TRN-CLS-001 gives the result in each carrier. In a
  stack in the network form, the session closes.
- **Down hop:** the hop makes these changes to each entry, in this order:
  1. A block that has another key in the lower version gets that key. The property name stays.
  2. A property that has another name in the lower version gets that name.
  3. An entry whose block the lower version does not have goes away. The hop does not write the
     substitute of the block.
  4. An entry whose property the block of the lower version does not have goes away.
  5. An empty Compound stays as an empty Compound.
- **Renames:** the hop document lists each rename of a block or of a property. A block with a
  substitute is not a rename.
- **Where:** the rule applies in each hop from 769 to 777, in the network form and in each carrier, at
  each depth. This includes an exact component list and the compound `components` of an item
  predicate.
- **Count:** each entry that goes away adds 1 to `degraded`. A rename adds to no counter.
- **Up hop:** in a stack from the client, the hop applies the inverse of each rename. Each other entry
  stays, because each block of the lower version is also in the upper version.
- **Result for a player:** the debug stick has no selected property for a block that the client does
  not have. The server uses its own stack for the click. In creative mode, the client can send its
  stack back, and the stack of the server then loses the entry.

Provenance: `black_box_confirmed` (TRN-EXP-002) for the form and the client of each release.
`design` for the changes. Reason: a substitute block can lack the property of the source block, and
two source keys can have one substitute. A lost entry costs less than a closed session. Kind: wire.
Confidence: high.

### TRN-NBT-006: Group of a cooldown

- **Observer:** a player.
- **Group of a stack:** the group is the `cooldown_group` of its component `minecraft:use_cooldown`.
  When the stack has no such value, the group is the key of its item.
- **Client:** the packet `cooldown` names a group by a String. The client shows the cooldown on each
  stack of that group, and it starts no use of such a stack.
- **Down hop:** a group that is a source-only key of `minecraft:item` becomes the substitute of that
  item. Each hop document gives the substitutes in its rule for items. Each other group stays.
- **Where:** the rule applies in each hop from 769 to 777, in these places:
  1. the group of the packet `cooldown`;
  2. the `cooldown_group` in the network form of `minecraft:use_cooldown`, at each depth;
  3. the `cooldown_group` in each component compound of TRN-NBT-001.
- **Up hop:** the group stays. The stack of a creative player keeps the substitute group, as it keeps
  the substitute item.
- **Count:** the change adds to no counter (TR777-GEN-004, step 5).
- **Result for a player:** the source item and its substitute share one cooldown on the client. Two
  source items with one substitute also share it. The server still uses its own groups.

Provenance: `source_suggested` for the group of a stack and for the client. `design` for the map.
Reason: a stack with no `cooldown_group` has the substitute item on the client, so its group there is
the key of the substitute. The packet must thus carry that key. A `cooldown_group` with the source key
must then change too, or the packet does not name its stack. A component has one map in each carrier
(TRN-NBT-001), so the persistent form follows the network form. Kind: semantic. Confidence: high.

### TRN-NBT-007: Key with no namespace

- **Observer:** the client and a player.
- **Reader:** in an id position, the client reads a short key as its full key. A client that does not
  have the full key gives the same result for the two forms.
- **Behavior:** in an id position, the hop gives a short key the result of its full key. This
  applies to the substitute, to each changed property, to each removal and to each counter.
- **Form:** when the hop changes the key, it writes the new key as a full key. When the hop does
  not change the key, the short key stays as it is.
- **Id positions:** the table gives each id position of block entity data and of the NBT of an
  entity.

| Registry | Id position |
|----------|-------------|
| entity type | the `id` of an entity compound |
| block | in a block state field of `translation-776.md`, TR776-CFG-006: a String, or the `Name` or the `id` of a compound |
| item | the `id` of an item stack (TRN-NBT-001, item "Item stack in a block entity") |
| item | the `id` of the compound in a field `Item`, `item` or `FireworksItem`, or in a value of `equipment`, also with no `count` |
| item | in `sherds`: a String element of the list, or the `id` of a value of the compound |
| block entity type | the `id` of the block entity itself |

- **Entity compound:** these compounds are entity compounds, at each depth:
  1. the compound `entity` of spawn data. The fields `SpawnData` and `spawn_data` hold spawn data,
     and so does the `data` of each element of `SpawnPotentials` and `spawn_potentials`;
  2. each element of the list `Passengers` of an entity compound;
  3. the NBT of an entity in a component of a stack.
- **Shapes:** in a component compound, an item predicate, a text and a dialog, the shape gives the
  registry of each name (TRN-NBT-001). Each such name is an id position too.
- **Each other String:** a short String out of an id position stays, also when its full key is a
  source-only key. Such a String can be a text of a player. Examples are `final_state` of a jigsaw
  block, `metadata` and `author` of a structure block, `message` of a test block and `Command`.
- **Bodies:** the map by value does not change a short String of a body. The server writes the full
  key of each reference in a body, so such a String is a text.
- **Where:** the rule applies where the hop maps the NBT. A compound that TRN-HOP-001 marks with
  "stays" does not change.
- **Up hop:** the rule applies in the same positions. An example is the short key `potion` of an
  entity type in the hop 769. It becomes `minecraft:splash_potion`.
- **Source of a short key:** a command, a structure of a data pack and a save file can hold a short
  key. The server writes the full key for each value that it decodes. It sends these values as it
  got them:
  1. each key of the compound `entity` of spawn data other than its `id`. Examples are the `id` of a
     passenger, a block state and the `id` of a stack;
  2. each key of `entity_data` and of `block_entity_data` in a stack, other than its `id`. An
     example is `SpawnData.entity.id` of a spawner item.
- **Result for a player:** the spawner shows the substitute of a source-only passenger and of a
  source-only block. With no map, the client does not show the passenger or the block. The session
  stays open in both cases.

Provenance: `black_box_confirmed` (TRN-EXP-004,
`docs/spec/fixtures/translation-nbt/short_keys_server.jsonl`) for the forms that the server sends.
`black_box_confirmed` (TRN-EXP-005, `docs/spec/fixtures/translation-nbt/short_keys_client.jsonl`)
for the reader of an entity type, a block and an item of an entity. `black_box_confirmed` (TRN-EXP-006,
`docs/spec/fixtures/translation-nbt/short_keys_shapes.jsonl`) for the reader of a shape. `design` for
the map and for the closed table.

Reason: the client gives the two forms one meaning, so the hop must do the same. A word such as `egg`
or `bush` is also a text, and only its field can give it the meaning of a key. The full key is the
form that the server writes. Kind: wire. Confidence: high.

---

## 2. The client

### TRN-CLS-001: Result of a value that does not decode

- **Observer:** a player.
- **Strict decode:** the persistent form of a component has no partial result. One value that does
  not decode makes the component, the component compound and the stack fail.
- **Behavior:** the carrier gives the result:

| Carrier | Client decodes it | Result |
|---------|-------------------|--------|
| hover of a text or a style in a packet | with the packet | the session closes |
| text in a component of a stack in the network form | with the packet | the session closes |
| `minecraft:lock` and the NBT of a partial predicate in a stack in the network form | with the packet | the session closes |
| inline dialog, in `show_dialog` and in a click event | with the packet | the session closes |
| dialog in the registry data | at the end of CONFIGURATION | the session closes |
| block entity data, in a chunk and in `block_entity_data` | when it loads the block entity | the session stays |
| NBT of an entity in a stack | only its `id`, with the packet | TRN-CLS-002 |

- **Block entity data:** the client writes an error to its log and loses the value. The other fields
  of the block entity stay. In a list of stacks, the other stacks stay. `block-entity-sync.md`,
  BES-NET-006, states the part of a value that stays.

Provenance: `black_box_confirmed` (TR775-SUB-015 and TR775-SUB-016, hover injection and carrier
injection; TR776-SUB-013; TR777-SUB-011; `translation-772.md`, TR772-ITEM-005, lock injection) for
the hover, the texts, the inline dialog and the lock. `black_box_confirmed` (`translation-771.md`,
TR771-CFG-005, pot injection) for block entity data at 771. `source_suggested` for a dialog in the registry data and for block
entity data at the other versions. Kind: semantic. Confidence: medium.

### TRN-CLS-002: Result for each registry

- **Observer:** a player.
- **Behavior:** the table gives the result of a key that the client does not have. It is that of a
  client of 26.1, 26.2 or 26.3. "Closes" is the result in a hover and in a dialog. "Lost" is the
  result in block entity data (TRN-CLS-001).

| Registry | Place in a component | Hover | Dialog | Block entity data |
|----------|----------------------|-------|--------|-------------------|
| component type | a key of a component compound, `tooltip_display` | closes | closes | lost |
| partial predicate type | a key of `predicates` | closes | closes | lost |
| item | the `id` of a stack, `repairable`, `pot_decorations`, an item predicate | closes | closes | lost |
| block | `can_break`, `can_place_on`, `tool`, `debug_stick_state` | closes | closes | lost |
| entity type | the `id` of `entity_data` and of an occupant of `bees`, `equippable` | closes | closes | lost |
| block entity type | the `id` of `block_entity_data` | closes | closes | lost |
| sound event | `break_sound`, `equippable`, `blocks_attacks`, `consumable`, a consume effect, an inline instrument, `kinetic_weapon`, `piercing_weapon` | closes | closes | lost |
| attribute | `attribute_modifiers` and its partial predicate | closes | closes | lost |
| status effect | `potion_contents`, `suspicious_stew_effects`, a consume effect | closes | closes | lost |
| potion | `potion_contents` and its partial predicate | closes | closes | lost |
| map decoration type | `map_decorations` | closes | closes | lost |
| consume effect type | `consumable`, `death_protection` | closes | closes | lost |
| enchantment | `enchantments`, `stored_enchantments` and their partial predicates | closes | closes | lost |
| damage type | `damage_type`, `damage_resistant`, `blocks_attacks` | closes | closes | lost |
| song, instrument, trim material, trim pattern, banner pattern | the component of the same subject | closes | closes | lost |
| villager type, variants of an entity, sound variants of an entity | the variant components | closes | closes | lost |
| block transformer, decorated pot pattern (26.3) | `block_transformer`, `provides_pottery_pattern` | closes | closes | lost |
| tag of each registry above | each field that accepts a tag | closes | closes | lost |
| recipe, loot table | `recipes`, `container_loot` | stays | stays | stays |
| equipment asset, dimension | `equippable`, `lodestone_tracker` | stays | stays | stays |
| no registry | `item_model`, `tooltip_style`, `note_block_sound`, the `sound_id` of a direct sound, the group of `use_cooldown`, `block_state` | stays | stays | stays |
| no registry | `custom_data`, `bucket_entity_data`, and each key other than `id` of `entity_data` and of `block_entity_data` | stays | stays | stays |

- **Particle type:** no component names a particle type.
- **Older clients:** a client of 772 or older does not check three `id` values. They are those of
  `entity_data`, `block_entity_data` and an occupant of `bees` (`translation-770.md`,
  TR770-ITEM-004). A client of 773 or newer checks them.
- **Cost:** an unknown name in a hover, a dialog or a lock costs the session. An unknown name in block
  entity data costs one value.

Provenance: `black_box_confirmed` (TRN-EXP-001; TRN-EXP-002 for `debug_stick_state` in each release)
for the decode of each row, except the two
components of 26.3, `kinetic_weapon`, `piercing_weapon` and the inline instrument, with the label
`source_suggested`. TRN-CLS-001 gives the provenance of each column. `source_suggested` for the
clients of 770 to 774, where no run gives each row. Kind: semantic. Confidence: high for 26.1 to
26.3, medium for the older clients.

---

## 3. The hops

### TRN-HOP-001: Differences of each hop

- **Observer:** the client and a player.
- **Behavior:** the rules of section 1 apply to each hop. A hop has only these differences. The hop
  document states each of them.

| Hop | Removed or changed forms | NBT of `entity_data` and `block_entity_data` |
|-----|--------------------------|------------------------------------------|
| 777 | `dispense_behavior` goes away; two meanings of `freezing` | maps by value |
| 776 | 12 component types go away; `attack_animation` has another name; the potion predicate, `pot_decorations`, the direct trim material, the direct instrument and each block state field have another form | maps by value |
| 775 | `sulfur_cube_content` goes away; `block_entity_data` of `potent_sulfur` goes away | maps by value |
| 774 | six component types go away; the partial predicate `villager/variant` goes away; an entry set with a list becomes no tag key | stays |
| 773 | eight component types go away; a component type as a key of `predicates` goes away; the animation `trident` has another name | maps by value |
| 772 | the skin patch of `profile` goes away; the key `iron_chain` of `debug_stick_state` becomes `chain`; a text with an object content changes | stays, and `id` keeps the key of the upper version; the up hop changes the component compounds in it |
| 771 | none; one item has a substitute, and one sound has the direct form | stays |
| 770 | a click event `show_dialog` or `custom` goes away; a partial predicate of an unknown attribute goes away; the client has no dialogs | stays |
| 769 | each type of the table of TR769-ITEM-006 has another form; a text in NBT is a JSON text, and its hover goes away with no count; the tests in a block predicate go away; a page test has the 1.21.4 names of the two events; a test of free NBT becomes a Compound; a property of `creaking_heart` in `debug_stick_state` has another name | stays |

- **Bucket:** `minecraft:bucket_entity_data` stays in each hop. It names no registry that the client
  reads (TRN-CLS-002).
- **Bees:** the entity data of each occupant of `minecraft:bees` follows the column of `entity_data`.
- **Up hop:** the persistent form of a stack from the client changes back in the same places. The
  rules are TR777-SB-005, TR776-SB-005, TR773-ITEM-006, TR772-ITEM-003, TR770-ITEM-006,
  TR769-ITEM-006 and TR769-ITEM-008.
- **"Stays":** the hop does not map the compound. The client does not close the session for a name in
  it. The clients of the hops 773 to 777 check the `id` of the compound, so the `id` maps in these
  hops.

Provenance: `design`. The rules of the hop documents have the provenance of each form. Kind: wire.
Confidence: medium.

---

## 4. Experiments

### TRN-EXP-001: Key decode

1. Run the golden `item_plain` of `tools/vanilla-oracle/older-release/run.sh` for 26.1.2, for 26.2
   and for 26.3. Give it `cases-nbt-keys.json` of the same directory.
2. Read each row. A row with a `failure` is a value that the release does not decode.

Each row has the persistent form of one component with the key `mcrs:none`, or with one of the two
forms of a potion predicate. Some rows have the component in the hover of a `custom_name`.

Result: the three releases reject each row of TRN-CLS-002 with "closes" that the input holds. They
accept each row with "stays". A stone with the unknown key in `custom_data` decodes in a hover.
26.1.2 and 26.2 reject the 26.3 form of a potion predicate in `can_break`, in `lock`, in a hover and
in a lock of a hover. They accept the 26.2 form there, and 26.3 rejects it.

### TRN-EXP-002: State of a debug stick

1. Run `tools/vanilla-oracle/no-registry/run.sh` for each release: 1.21.4, 1.21.5, 1.21.6, 1.21.8,
   1.21.10, 1.21.11, 26.1.2, 26.2, 26.3 and 26.4. Give it `cases.json` of the same directory.
2. Read the field `registries` of each row of `debug_stick_state`.

Result: each release accepts `{"minecraft:oak_log": "axis"}` and `{}`. Each release rejects an unknown
property of `minecraft:oak_log`, the block key `mcrs:none`, and a Compound with a correct entry and
the key `mcrs:none`. The errors name the unknown key and the unknown property.

---

### TRN-EXP-003: Creative stack with NBT that is not valid

1. Run `tools/vanilla-server/experiments/creative-invalid-nbt/run.py` for 26.4.
2. For each case, a creative player sends one stack, places it and clicks on the block.
3. Read the session, the stack in the inventory, the placed block and the answer to the click.

The control cases have no lock and a valid lock. Each other lock has one of these values that are not
valid:

- an unknown component type, or a wrong value of a component;
- an unknown partial predicate type, or a wrong value of a partial predicate;
- an unknown item;
- an Int or a String in place of the Compound.

Result for a chest item:

- **Lock in `block_entity_data`:** the server accepts the stack and keeps the compound as the client
  sent it. The placed chest has no lock, with a valid lock and with each lock that is not valid. A
  click opens the chest. The stacks of `Items` in `block_entity_data` also have no effect.
- **Own component `minecraft:lock`:** with a valid lock, the placed chest is locked. With each lock
  that is not valid, the packet does not decode and the session closes. The same is true for a hover
  in `minecraft:custom_name` with a component that is not valid.

Result for a stack in the data of a block entity that the server applies. An example is the
`RecordItem` in the `block_entity_data` of a jukebox. The server loses only the component that is not
valid. The stack, its other components and the other stacks stay.

Result for a chest that the console places with the lock: the server loses only the entry that is not
valid. The `items` of the same lock stay, and the chest stays locked. When no test stays, the chest
opens.

### TRN-EXP-004: Short keys from the server

1. Run `docs/spec/fixtures/translation-nbt/short_keys_server.py` for 26.4.
2. The console and a structure of a data pack place the same block entities with short keys.
3. The data pack also adds a song and an enchantment that name their entries with short keys.
4. The script stops the server, changes one entity type in the save to a short key, and starts it.
5. Read the data that the client gets, in `short_keys_server.jsonl` of the same directory.

Result: the three sources give the same forms.

| Value | Form for the client |
|-------|---------------------|
| the `id` of the entity of a spawner and of a trial spawner | full key |
| the `id` of a passenger, a block state and the `id` of a stack in that entity | short key |
| the entity type in the spawn data of a spawner minecart in that entity | short key |
| the entity type in the `block_entity_data` of a spawner item | short key |
| the `id` of `block_entity_data`, a stack, a sherd, the effect of a beacon, the block of a piston | full key |
| a sound and an item in the bodies of the song and the enchantment | full key |
| the `final_state` of a jigsaw block, the texts of a structure block and of a test block | no change |

### TRN-EXP-005: Short keys in the client

1. Run `docs/spec/fixtures/translation-nbt/short_keys_client.py` for 1.21.4,
   1.21.5, 1.21.6, 1.21.8, 1.21.10, 1.21.11, 26.1.2, 26.2 and 26.3.
2. The console summons entities with short keys and reads each value back.
3. A client looks at a row of spawners. It gets one injected `block_entity_data` for each spawner.
4. Read the values and the keys that the log of the client names, in `short_keys_client.jsonl` of the
   same directory.

Result, in each release:

- The server reads the short key of a passenger, of a block state and of a stack as the full key. A
  stack with no `count` gives the count 1.
- An unknown passenger and an unknown stack go away. An unknown block becomes `minecraft:air` in a
  block display.
- 26.3 reads the form with `id` and the form of a String for a block state. Each older release reads
  only the form with `Name`.
- The log of the client names no key for `minecraft:pig`, `pig`, `:pig` and the passenger `cow`.
- For an unknown entity type, passenger, block or item, the log names the unknown key. A short key
  gives the full key in the log. The two exceptions are in 1.21.4, where the log names a passenger by
  its short key and names no block.
- The session stays open after each injection.

### TRN-EXP-006: Short keys in a shape

1. Run the golden `item_plain` of `tools/vanilla-oracle/older-release/run.sh` for 26.1.2, for 26.2
   and for 26.3. Give it `docs/spec/fixtures/translation-nbt/short_keys_shapes_cases.json`.
2. Read each row in `short_keys_shapes.jsonl` of the same directory.

Result: each release reads a short key in a hover `show_item`, a hover `show_entity`, a lock, a block
predicate, an entity data and a stack of a container. It writes the full key. It rejects the short key
`mcrs_none` in each of these places.

---

## 5. Degradations

| Result | Rule |
|--------|------|
| the client does not get a component with no valid value | TRN-NBT-004 |
| a creative stack with a value in NBT that is not valid loses the value on the server, and its lock or its test can then accept more items | TRN-NBT-004 |
| the client does not get a value with an unknown name that has no substitute | TRN-NBT-003 |
| a test is true for more stacks in the client | TRN-NBT-003, TRN-NBT-004 |
| a debug stick in a creative inventory loses its selected property for a block that the client does not have | TRN-NBT-005 |
| the client shows one cooldown on a source-only item and on its substitute | TRN-NBT-006 |

## 6. Intentional deviations

None.

## 7. Unresolved

- **TRN-Q-01: Item of a dialog** (TRN-CLS-001). Give a client of 26.1.2, 26.2 and 26.3 an inline
  dialog with an `item` element whose item has the component `mcrs:none`. Give each client the same
  dialog in the registry data.
- **TRN-Q-02: Block entity data** (TRN-CLS-001). Give the same clients a decorated pot whose item has
  the component `mcrs:none`, and a shelf with one valid stack and one such stack. Read the log of the
  client.
- **TRN-Q-03: Key form of the older clients** (TRN-CLS-002). In 774 and older, the network form of
  `jukebox_playable`, `instrument`, `provides_trim_material`, `damage_type`, `chicken/variant` and
  `zombie_nautilus/variant` accepts a key with no entry. The fields `damage_resistant`,
  `provides_banner_patterns` and `bypassed_by` hold the key of a tag. Give a client of 774, 773 and
  772 each of them with `mcrs:none` in a hover. The session can stay open for these values.
