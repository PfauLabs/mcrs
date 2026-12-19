# RFD 62: Field edits for the translation rules

- Authors: andreypfau
- State: published
- Labels: protocol, translation, refactor
- Amends: RFD 61. This RFD replaces the positional part of the cursor of RFD 61.

This RFD changes the public interface of `Cursor` in `mcrs_minecraft_protocol_translation_core`. A
hop rule reads a field, gets a `Part`, and decides what happens to it: keep, replace or remove. The
rule can also insert a value. The cursor stores each decision as an edit in input coordinates.
`finish` applies all edits in one forward pass. The rule never sees an output position. Read it
before you write the first rule of a hop below 775, or before you change the cursor.

The maintainer decided these points:

- The cursor becomes a field editor. Edits use input coordinates, and `finish` applies them.
- An outer edit absorbs the edits inside it.
- This RFD comes before the first code of the field editor. The hops 774, 773 and 772 wait for it.
- If the finding of a shallow module stays after the last step, the work stops, and the maintainer
  decides the next model.
- The chain runner moves from the top crate to the core. This RFD does not describe that move. A
  later section or RFD describes it.

The text marks each other choice as "proposed". All five steps of the migration are built.
Amendment 1 gives the names and the changes of that build. The code has no positional cursor.

## Problem

The cursor of RFD 61 is a positional byte editor. A rule decides about a field, but it must express
that decision as operations on positions. It takes an input position with `at`, reads, and cuts
with `cut`. It takes an output position with `mark`, and later moves bytes with `insert` or patches
a count with `set_var_int`. So each rule must know three details of the cursor:

- when the cursor copies the bytes that a rule read to the output;
- that a mark moves when an insert happens before it;
- that patches of counts must run from the end to the start.

The pair "take a position, read, cut" drops one field. The hop crates 777, 776 and 775 use it about
50 times. The hop crates 777, 776 and 775 also build a second layer of spans on top of the cursor,
in their item stack adapters. A change of the order of one insert and two count patches in the
default patch of 776 corrupts the item stack.

## What is known

Each statement says how it is known.

- The rules of the hop crates 777, 776 and 775 use the positional cursor of RFD 61. Read in the
  code.
- Each hop crate has an item stack adapter with its own methods that replace and skip spans. Read
  in the code.
- The hops 774, 773 and 772 have their specifications and their layout tables, and no code. Read in
  `docs/spec/` and in the layout crate.

## The model

### Interface (proposed)

`Part<'a, T>` holds the decoded value, the bytes of the field and the range of edits that a
sub-rule added inside it.

- `read::<T>` decodes one value with the `Decode` of the wire crate and returns its field. The bound
  `T: Decode<'a> + Copy` keeps each read free of allocation.
- `length` reads a var-int and returns `Malformed` when it is negative.
- `bytes` reads a run whose length the rule knows only at run time.
- `here` returns the empty field at the read position.
- `read_to` moves the read position to a suffix and returns the field of the bytes between.
- `span` runs a sub-rule and returns the field of all bytes that the sub-rule read.
- `replace`, `remove` and `insert` add an edit.
- `check` adds a check of the output bytes of a field. `finish` runs it. It is not built yet.
- `map_var_int` reads a var-int, maps it, and replaces it only when the target id differs.
- `stash` and `settle` keep their meaning from RFD 61.

### Edits

- `replace(field, value)` writes the encoded value in place of the bytes of the field.
- `remove(field)` writes nothing in place of the bytes of the field.
- `insert(after, value)` writes the encoded value at the end of `after`.

**Absorption.** A replace or a remove absorbs another edit in two cases:

1. By scope: its field comes from `span`, and the sub-rule of that `span` added the other edit.
2. By content: the other field is inside its field and not equal to it. An empty field is inside
   when its offset is strictly between the two ends.

`finish` does not apply an absorbed edit.

**Errors of an edit.** `finish` returns `Internal` when two edits that are not empty have equal
fields and neither absorbs the other by scope. It also returns `Internal` when two edits overlap in
part. A correct rule causes neither.

**Inserts at a boundary.** An insert at the start of a replaced field comes before the replacement.
An insert at the end comes after it. Two inserts at one offset keep the order in which the rule
added them.

### Length prefixes

The core never computes a prefix. A count prefix is a field, and a rule that removes or inserts
elements replaces the count. A rule that changes bytes inside a region with a byte-length prefix
builds the new region in a scratch buffer. Then it replaces the prefix and the region as one field.

### Rules that read the output

A rule that checks the bytes it wrote adds a `check` instead. The check is a `fn` pointer, so the
cursor stores no closure and no trait object. A drop after a decision becomes a `remove` of the
field.

## Allocation (proposed)

The editor owns no buffer. `SessionState` owns two buffers, and `Records::edit` lends them to each
editor: the edit list and the replacement buffer. `Editor::new` clears both before each body. `finish` sorts the
edit list in place, which does not allocate. The sort key holds the index in which the rule added
each edit, so inserts at one offset keep their order. The full key, with the rule for inserts at
the ends of a replaced field, is part of step 2. Then `finish` walks the input once.

A replacement goes to the output in two copies. The section data of a chunk is the large case. The
conversion of 776 measures the chunk rule.

## Errors

The cursor returns `TranslateError` and decides no policy, as in RFD 61. A failed `check` gives the
error that the check returns. A field outside the input, a partial overlap or two edits of one field
give `Internal`. An error stops the packet, and `Records` truncates the output to the start of the
record.

## Relation to RFD 61

This RFD removes these items of RFD 61:

- the positional methods `at`, `cut`, `seek`, `put`, `put_encoded`, `mark`, `insert`,
  `set_var_int`, `discard`, `remove_marker`, `written_since` and `put_sound_holder`;
- `source`, which writes to the output at once;
- the reads `var_int`, `array`, `string` and `nbt`, which `read` replaces;
- the public free decoders `read_var_int`, `take`, `read_array` and `read_i32`;
- the types `At` and `Mark`;
- the methods of the item stack adapters of the hop crates that replace and skip spans.

This RFD does not yet give a form for these items of RFD 61: `nbt_strings`, `holder_set`,
`trim_pattern_holder`, `rest`, the free function `entry` and `Records::packet`. Open question 3 asks
about them.

RFD 61 keeps the lazy copy of unread bytes, `length`, the body over an empty input, the scratch
buffer rule, the allocation rule and the error model. `Records::edit` replaces `Records::rewrite`.

## Migration (proposed)

The whole migration is one pull request, and each step is one commit. Each commit keeps the tests
of the core, 775, 776, 777 and the top crate green. A positional write goes to the output at once, and an edit goes to the output at
`finish`. So one body cannot use both. A step converts each function that a converted body calls.

1. **Wire crate.** Add a borrowed NBT type with `Decode<'a>`.
2. **Two hard rules first.** Add `Part`, the methods above and the two buffers. Convert the
   explosion and the default patch of 776, with their call tree. The gates: the same bytes as
   before, a property test against the positional cursor, and zero allocations in the warm test. If
   a gate fails, the work stops and goes to the maintainer.
3. **777.** Convert the rules and the stack adapter.
4. **776.** Convert the other rules, and measure the chunk rule.
5. **775, and delete the positional path.** If the finding of a shallow module stays, the work
   stops, and the maintainer decides.

The hops 774, 773 and 772 get no code before step 5 merges. Each of them on the positional cursor
would add about 150 call sites for a second conversion.

## Tests (proposed)

- A property test in `tests/it/editor.rs` of the core adds a set of edits in each order. The output
  is the same for each order, except the order of inserts at one offset. Until step 5, the output
  for disjoint edits also equals the output of the positional cursor.
- One table test covers absorption by scope and by content, inserts at the ends of a replaced
  field, two inserts at one offset, a partial overlap and two edits of one field.
- `a_warm_chain_translates_without_allocating` gets an explosion and a stack with a default patch.

## Options not chosen

- **Keep the positional cursor with an exception to the finding.** The maintainer refused it.
- **Edits in output coordinates.** Each edit moves the later output positions, so the edits depend
  on their order again.
- **Forbid an edit inside a replaced field.** Then each hop must know which inner edits a later
  decision cancels.
- **A depth count to order equal fields.** It cannot tell two sibling sub-rules apart.
- **A typed value for each packet.** RFD 59 refused an owned decode on each hop. Item stacks and
  particles have no value form.
- **A tree walker for each packet layout.** The explosion sound and the default patch are not
  local to one node, and the layouts are the oracle of the tests.

## What would reopen this

- A gate of step 2 fails.
- A rule needs a byte-length prefix that the core computes from the edits inside it.
- The second copy of the chunk section data costs more time than the maintainer accepts.
- The finding of a shallow module stays after step 5.

## Open questions

1. **A second source.** What is the interface of a cursor over a scratch input whose output
   replaces an outer field? The agent proposes that the sub-cursor applies its edits into the
   replacement buffer, and the outer rule replaces the outer field with that range.
2. **The size of step 2.** Converting one body converts its call tree, which in 776 is much more
   than two rules. A spike branch that does not merge, or `cut` and `put` as edits in step 2, are
   the two other choices.
3. **The other methods.** What is the form of `nbt_strings`, `holder_set`, `trim_pattern_holder`,
   `rest`, `entry` and `Records::packet` in the field editor?
4. **The name `Field`.** `mcrs_minecraft_item_shape` has a public `Field` already, and the hop
   crates use both crates. Another name or a path prefix at each use are the two choices.

## Objections

- The edit list and the replacement buffer add state to `Records`. It stands, because the buffers
  replace the marks of RFD 61 and the warm test counts zero allocations.
- Absorption by scope and by content is a new rule that each reader must learn. It stands, because
  a rule no longer orders its patches.
- A replacement goes to the output in two copies. It stands until the measurement of the chunk rule
  in step 4.

## Amendment 1

The agent built steps 1 and 2 with these changes. The maintainer decided points 1, 2 and 6.

1. **One pull request.** The migration is one pull request, and each step is one commit.
2. **Names.** The field editor is the public type `Editor`, beside `Cursor`. A field is `Part`,
   because the hop crates also import the `Field` of `mcrs_minecraft_item_shape`. The two buffers
   are the public type `Edits`. A body uses `Editor` or `Cursor`, never both. `Cursor` goes away in
   step 5. This answers open questions 2 and 4.
3. **Buffers.** `SessionState` owns the `Edits`, not `Records`. `Records::edit` borrows them for one
   body, and `Editor::new` clears them. So each literal of `Records` stays valid.
4. **Walker tokens.** `between(at, rest)` returns the field between two suffixes of the input. The
   item stack walker gives its tokens as suffixes, so its sink adds edits without a move of the
   read position. `read_to` moves the read position after the walk.
5. **Not built.** `check` and the second source of open question 1 are not built. Steps 1 and 2 need
   neither. The default patch inserts its values after the count fields, so it needs no scratch
   input.
6. **Twins.** Step 2 converts the clientbound path of 776 from the explosion: the particle, the
   sound and the item stack with its default patch. The positional forms stay for the other bodies
   of 776 and for 775, which calls them. Step 4 deletes the positional forms of 776 that only 776
   calls. Step 5 deletes the rest.
7. **Sound holders.** `sound_holder` returns a `SoundHolder` value, and a rule replaces the holder
   field with it. The positional cursor writes the same value.
8. **Wire crate.** The borrowed NBT type is `WireNbt` in `mcrs_minecraft_nbt`.
9. **Open question 3.** `rest` stays a method of `Editor`. `entry` becomes the free function
   `edit_entry`. A text component is a field that the rule gives to `Hovers::edit_text`, which
   replaces the field when a hover changes. So `nbt_strings` has no method form. Step 3 gives the
   forms of `holder_set`, `trim_pattern_holder` and `Records::packet` in point 10.

The agent built step 3 with these additions. They answer open questions 1 and 3.

10. **Reads of RFD 61.** `Editor::holder_set` and `Editor::trim_pattern_holder` read the same bytes
    as the methods of `Cursor`. `holder_set` maps each listed id with `map_var_int`. A rule that
    builds a body from values, with no input, uses `Records::edit` over the empty input. It inserts
    each value after `here`. So `Records::packet` gets no field form, and step 5 deletes it.
11. **Counts.** `Editor::recount(count, value)` replaces a count field only when its value changes.
    The function `recount` of 776 moves to the core. A walker can hold a count that it never changes,
    and a later edit of that field then gives no second edit.
12. **Second source.** `Editor::replace_source(field, input, rule)` runs `rule` on a sub-editor over
    a scratch input. The sub-editor adds its edits after the edits of the outer rule. Then
    `replace_source` applies them into the replacement buffer, removes them from the edit list, and
    replaces `field` with that range. A check in the sub-editor gives `Internal`. This answers open
    question 1. The cost of an item in 777 uses it, because the walker needs a count of removals
    that the cost does not have.
13. **Check.** `Editor::check(field, test)` stores a `fn` pointer with the field. After the forward
    pass, `finish` finds the output bytes of the field and runs `test` on them. The output bytes
    start after the edits that start before the field, and end before the edits that start at its
    end. So an insert at an end of the field is outside it, as for a replacement. A check whose end
    is strictly inside an applied replacement gives `Internal`.
14. **Text.** `Hovers::edit_text` takes a field of each value type, so a rule can give it the field of
    a `WireNbt` read. `Hovers::edit_optional_text` reads the presence byte and the text.
15. **Section updates.** `edit_section_updates` is the field form of `map_section_updates`. It
    replaces an entry only when the state changes.
16. **Text packets.** `Hovers::rewrite` still runs the positional cursor inside the core for each
    hop. The hop crates call it with a body and no cursor. Step 4 or step 5 converts it.

The agent built step 4 with these additions.

17. **Text packets, field form.** `Hovers::edit` is the field form of `Hovers::rewrite`, and
    `Hovers::edit_packet` is the field form of `Hovers::packet`. `edit` borrows the `Edits` and
    writes the record. When the rule adds no edit, `edit` removes the record and returns `None`.
    The crate-private `Editor::changed` tells `edit` whether the rule added an edit.
    `edit_player_chat` and `edit_map_item_data` take the filter and the decoration as a rule on
    the editor. The hops 777 and 776 call the field forms. The positional forms stay for 775 until
    step 5. This answers point 16.
18. **Claims.** `edit_map_claim_with` is the field form of `map_claim_with`. It replaces an id
    only when the target id differs. `map_claim_with` is private now: only `map_claim` calls it,
    and hop 775 calls `map_claim`.
19. **A rule into a buffer.** `Edits::apply(input, out, rule)` runs `rule` on an editor over
    `input` and appends the output to `out`, with no record around it. A burst of particle packets
    of 776 uses it: it translates the particle once and copies it into each packet.
20. **Inserts at the end of a check.** A check leaves out an insert at the end of its field, as
    point 13 says. The stack walk of 776 in the up direction adds values at the end of a field in
    two places. It inserts the pot sides at the start of the removed field. It writes the flag of a
    teleport effect as a replacement of the fields of the effect. So the check of the whole stack
    sees both.
21. **Twins of step 4.** Hop 775 imports these positional items of 776: `StackRules`,
    `StackSplice`, `splice_stack`, `splice_required`, the item rules of the clientbound packets,
    `command_nodes`, `argument_properties`, `entity_value`, `particle_options` and `map_sound`.
    The positional `close` of the default patches stays for `splice_stack`.
    They stay, and no rule of 776 calls them. Step 5 deletes them with the positional cursor.
22. **Chunk measurement.** The chunk rule of 776 builds the section data in a scratch buffer and
    replaces the length prefix and the data as one field. The result of the measurement is in
    point 23.
23. **Chunk numbers.** The measurement runs the chunk rule of 776 over the two chunks of the
    capture, 62032 bytes, for 200 rounds in a release build. The best time per chunk is 6.09 µs on
    the positional cursor and 6.87 µs on the field editor. The field form is about 13 % slower.
    The machine was not idle, so the numbers are noisy. The warm allocation tests stay at zero.

The agent built step 5 with these additions.

24. **Hop 775.** Hop 775 runs each rule on the field editor. A packet that the rule builds from
    values is a record over an empty input. The rule inserts each value after `here`.
25. **Deleted items.** Step 5 deletes `Cursor`, `At`, `Mark`, the free decoders of the core,
    `Records::packet` and `Records::rewrite`. It also deletes the positional forms of `Hovers`,
    `map_claim`, `map_section_updates` and the twins of point 21. `Records::copy` stays. It writes
    the id and the body with no cursor.
26. **Names.** Each field form takes the name of its deleted twin. The core has `Hovers::rewrite`,
    `Hovers::packet`, `Hovers::text`, `Hovers::optional_text`, `Hovers::map_item_data`,
    `Hovers::player_chat`, `entry`, `map_claim_with` and `map_section_updates`. Hop 776 has the
    item rules of the clientbound packets, `command_nodes`, `argument_properties`, `entity_value`,
    `particle_options` and `map_sound`. No `edit_` prefix stays.
27. **Stack rules.** `StackRules` holds the field forms of the stack walks, the component map, the
    tag form, the position of the advancement display and the `Hovers` of the hop. Hop 776 gives
    `RULES_776`. The stack walk of 775 makes a `StackSplice` over its editor. It calls
    `splice_stack` and `splice_required` of 776 with the shapes of 775.
28. **Decoders.** A rule that reads a value outside the editor uses `Decode` of the wire crate. It
    changes the decode error to `MALFORMED`.
29. **Tests.** The property test compares the field editor with a sequential model of the edits.
    The stack test of 776 asserts again that a missing mapping truncates the record.

## Amendment 2

The hops 773 and 772 remove a component entry after the walk translates its value
(TR772-ITEM-002, TR773-ITEM-003, TR772-ITEM-005). They also map the keys of saved NBT by field
(TR772-ITEM-004, TR772-ITEM-005, TR772-TXT-002). The code of Amendment 1 cannot do either. The
agent proposes points 30 to 49. The maintainer has not decided them.

### Removal of a component entry

30. **Hook.** `WireSink::walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError>`
    has a default body that returns `Patch::Keep`. `WireCheck::patch` calls it once for each entry
    of a patch. It calls it after the walk of a value, and after `component` keeps a removal.
    `keyed_map` does not call it, so a component map of a predicate or a container keeps each entry.
31. **Entry.** `PatchEntry` holds `section`, `item`, `component`, `id` and `end`. `section` is
    `Section::Values` or `Section::Removals`. `id` is the `Token` of the type id. The entry field is
    `id.at` to `end`, and the value field is `id.rest` to `end`.
32. **Item.** `ShapeTable::patch` and `WireCheck::patch` take the source item id of the stack.
    `stack` and `wire_stack` give the item id that they read. A nested stack gives its own item id,
    so a sink keeps no stack of items.
33. **Count.** When `walked` returns `Patch::Drop`, the walk leaves the entry out of the kept count.
    The `recount` of the patch then writes the new count. The walk does not call `cut` for this
    entry, because the sink removes the entry itself (point 35).
34. **Collapse.** `Editor::collapse(field) -> Result<Collapsed<'a, '_>, TranslateError>` replaces
    a field with its output. It takes the run of edits at the end of the edit list that lie inside
    the field. The ends of the field are inside. It applies the run into the replacement buffer,
    removes the run from the list, and adds one replacement of the field. When the run is empty,
    it adds no edit. `Collapsed::output` gives the bytes that the field writes, and
    `Collapsed::field` gives the field with the scope of the replacement. A check in the run gives
    `Internal`. An earlier edit that overlaps the field also gives `Internal`. The stack rules of
    772 to 776 add their check of the whole stack after the walk, so no run holds that check.
35. **Removal.** A sink removes an entry in two steps. It collapses the entry field, and then it
    removes the field that `Collapsed::field` gives. The removal absorbs the replacement by scope.
    So an edit of the type id or of the value never stays after the removal of its entry, also
    when the value field is empty. A part that the sink made before the collapse can name a scope
    that the collapse removed, so the sink uses only the field of `Collapsed` after it.
36. **Base of a sub-editor.** The sub-editor of `replace_source` records the index of its first
    edit. `collapse` never takes an edit below that index. So a run never takes an edit of the
    outer rule.
37. **Type id.** Each sink replaces the type id in `component`, in each hop. `component` is the
    only hook of a list of component types, of a map of components and of a partial predicate.
    `walked` runs only for a patch. So `walked` cannot be the one place. The removal of point 35
    absorbs the replacement of the type id also for a unit value. Hop 772 deletes
    `Splice::component` and `Splice::dropped`. Its typed walk of the up direction removes an entry
    in `walked`.

### Item defaults of the target

38. **Tables.** The step `translation-remap` of `mcrs_minecraft_update` writes two tables into
    `generated/tables.rs` of the hops 773 and 772. `ITEM_DEFAULTS` is a slice of
    `ItemDefault { item, component, value }`, sorted by `item` and then `component`. `item` is the
    source item id, `component` is the target type id, and `value` indexes `DEFAULT_VALUES`.
    `DEFAULT_VALUES` holds each distinct default once, as target wire bytes. The source item comes
    from the join, the rename and the substitute of `default_patches`.
39. **Generator.** The generator reads each default of `item_defaults.json` with `SavedSeed` and
    the target shape table. It writes the wire bytes with `write_wire`. Its `NameLookup` reads the
    registries of the reports and the tag names of the defaults file. So `mcrs_minecraft_update`
    depends on `mcrs_minecraft_item_shape` and `mcrs_minecraft_item_shape_codec`. `ItemDefault`
    and its lookup live in the core, beside `ComponentDefaults`.
    The keys generator writes `SHAPES_773` to `SHAPES_777`, and `SHAPES_772` is a source file of
    the shape crate. The step `translation-remap` runs in a later process of its own, and cargo
    builds the shape crate from these files first. So the defaults come from the tables of that
    build, never from an earlier `generated/tables.rs`. The tool links the shape crate, and the
    shape crate includes the output of the keys generator. So a broken `historical_shapes.rs`
    stops the build of the tool. A run of `translation-remap` alone after a change of a shape delta
    reads the shapes of the last run of the keys generator.
40. **Equality.** `ValueRef::wire(table, component, bytes)` views a value in wire form. Text and
    saved NBT are network NBT. `same_nbt` compares them as trees with no decode. It ignores the
    key order and compares a number with its tag type. A tag of an entry set compares by name. A
    position compares as one long. Each other kind compares as in the value form.
    `ValueView::same_saved` compares the two views. The view needs no `NameLookup`.
41. **Order of the down hop.** `walked` finds the row of the item and the component first. When a
    row exists, `walked` collapses the entry and compares its value with the default. An equal
    value removes the entry. When no row exists, `walked` does not collapse a value entry. A
    removal with no row removes the entry as point 35 states. These removals add to no counter,
    as step 7 of TR777-GEN-004 says.

### Saved NBT by field

42. **Walk.** `walk_saved(table, node, tag, names, sink) -> Result<(), ShapeError>` in
    `mcrs_minecraft_item_shape` walks a decoded `NbtTag` by the saved form of `node`. It gives each
    entry name to `SavedSink::entry`, each text to `SavedSink::text`, and each key of a component
    map to `SavedSink::component`. The sink can change the tag. The walk skips a key that starts
    with `!`. The walk reads a choice tag through `names`. `Nbt` and `TypedNbt` are leaves, so the
    `id` of entity data keeps its key. A wrong tag type, an unknown record key and an unknown key of
    a map or a choice give an error. Each method of `SavedSink` has a default body.
43. **Names.** Hop 772 gives one `NameLookup` for 773 and one for 772. Both read the `KEYS` of
    `registry_ids`. The generator adds `minecraft:consume_effect_type` to `ID_REGISTRIES`.
44. **Wire hook.** `WireSink::saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<(), ShapeError>`
    has a default body that returns `Ok(())`. An error stops the walk. The walk calls it after it splits the NBT of a `SavedNbt` shape, with the inner node. It
    also calls it after it splits a partial predicate, with the root of the predicate.
    `WireCheck` holds the roots of the predicates instead of `predicate_count`.
45. **Decode.** A sink decodes the NBT only when `split_wire_strings` finds a string that a rule of
    the hop can change. This scan is a filter, not a decision. The sink replaces the field only when
    the walk changes the tree. The decode allocates, as `Hovers` and `predicate_keys` do now. The
    filter keeps the warm path at zero allocations, and `collapse` writes into the replacement
    buffer.
46. **Three places.** One walk replaces the value walk `body::keys` in the three places.
    - The lock (TR772-ITEM-005) walks in `saved`. When the walk fails, `saved` returns `Ok(())` and
      keeps the start of the NBT field in the sink. The `walked` call whose value field holds that
      start takes it. It collapses and removes the entry, and counts one in `degraded`. When the
      stack walk ends and the sink still keeps a start, the rule gives `Untranslatable`. So a failed
      lock in a predicate or in another map never removes an unrelated entry. The up hop walks over the shapes of 772 and
      joins by key.
    - The partial predicate (TR772-ITEM-004) walks in `saved`. `predicate_keys` and its call in
      `entry` go away. `saved` returns the error, and the rule gives `Untranslatable`.
    - The hover (TR772-TXT-002, item 2) walks each component of the tree by the root of its key.
      `Hovers` gives a public entry for a tree. The exceptions for saved entity data and `same_key`
      in `hover_components` go away.

    `body::keys` stays for the NBT of a block entity in a chunk and for the data of a registry in
    the configuration. No shape describes them.

### Counters of a removal

47. **No new counter.** The caller binds the counter of a stack walk by direction. The down hop
    binds `degraded`, and the up hop binds `pruned`. The items of 772 do this now. A bee that the up
    hop removes counts in `pruned`. No stack walk adds to `dropped`.
48. **Names.** `Stacks::dropped` becomes `Stacks::counter`. `count_drop` and `count_drops` become
    `count`. The reason is the name: `SessionState::count_drop` adds to `dropped`, but the
    counter of a stack walk is never `dropped` (point 47).
49. **One place to count.** Only the method that decides a loss counts it: `component`, `walked`,
    `value` or a method of `SavedSink`. The `cut` of 772 counts nothing. A removal of
    TR772-ITEM-002 or TR773-ITEM-003 counts nothing, and a substitute counts nothing. A walk that
    needs two counters reopens this point.

### Options not taken

- A marker type in `WireSink` that removes by scope. It needs an associated type with no default,
  or a stack in each sink, which allocates when stacks nest.
- A comparison in source form against a default mapped up. The substitutes are not injective.
- Defaults in value form. A lookup of target tag ids at run time needs a target `NameLookup`.
- A read through `SavedSeed` in the hop. It needs each name of 773 at run time.
- A walk of saved NBT on `WireNbt` bytes. The hover holds a tree, so it needs a second walker.

### Open questions

1. When the walk of a hover component fails, does the hop keep the partial tree or the source
   value? The specification gives no rule.
2. A lock with no form in 772 can be in the exact list of a predicate or inside the components of a
   lock. TR772-ITEM-005 removes it only from a patch. The agent proposes `Untranslatable`.
3. Some defaults hold an id of a synchronized registry: `jukebox_playable`, `instrument`,
   `provides_trim_material` and `chicken/variant`. The id comes from the registry data of the
   session, as the holders of the default patch of 776 do. Static wire bytes (point 38) hold the
   ids of the reports, so a data pack makes a wrong result. A row cannot go away, because the
   removal side reads that the row exists. Does a row hold a key that the hop resolves through
   the session, or does a value with such an id never compare equal?
4. The wire form of a value is not the value form in more kinds than point 40 names. A field
   with `Held::No` is on the wire. A defaulted optional field is absent or present on the wire.
   A set can hold a duplicate, and a multimap is not grouped. A byte is not clamped. Is a wire
   value with an absent defaulted field equal to one that holds the default value? Point 40
   must list each kind before the view is built.

## References

- RFD 2: Mission, principles and values.
- RFD 30: Item components as shapes, with no closed sum of value types.
- RFD 51: Crate boundaries by capability.
- RFD 59: Versions and protocol compatibility.
- RFD 61: One pass-through cursor for the translation rules.
