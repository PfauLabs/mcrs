# RFD 62: Field edits for the translation rules

- Authors: andreypfau
- State: published
- Labels: protocol, translation, refactor
- Amends: RFD 61. This RFD replaces the positional part of the cursor of RFD 61.
- Amended by: RFD 65 (Amendment 3, point 54: the rules crate takes the other shared walks, and the
  stack walks go to `mcrs_minecraft_protocol_translation_stack`)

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
8. **Wire crate.** Superseded by RFD 91: `WireNbt` is deleted, and the borrowed NBT type is
   `EncodedTag` in `mcrs_minecraft_nbt`. This also applies to the other places of this RFD that
   name `WireNbt`.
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

The hop 772 removes a component entry after the walk translates its value (TR772-ITEM-005). It
also maps the keys of saved NBT by field (TR772-ITEM-004, TR772-ITEM-005, TR772-TXT-002). The
code of Amendment 1 cannot do either. The agent proposes points 30 to 49. The maintainer has not
decided them.

### Removal of a component entry

30. **Hook.** `WireSink::walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError>`
    has a default body that returns `Patch::Keep`. `WireCheck::patch` calls it once for each entry
    of a patch. It calls it after the walk of a value, and after `component` keeps a removal.
    `keyed_map` calls it for each entry of a map of components, after the walk of the value. An
    exact component list of a block predicate is such a map (TR772-ITEM-005, holder 1). A partial
    predicate is not an entry of this kind, and a list of component types has no value.
31. **Entry.** `PatchEntry` holds `section`, `component`, `id` and `end`. `section` is
    `Section::Values` or `Section::Removals`. An entry of a map of components is in
    `Section::Values`. `id` is the `Token` of the type id. The entry field is `id.at` to `end`, and
    the value field is `id.rest` to `end`.
32. **Item.** Withdrawn. Only the default tables of point 38 read the item of a stack, so
    `ShapeTable::patch` keeps its signature.
33. **Count.** When `walked` returns `Patch::Drop`, the walk leaves the entry out of the kept count.
    The `recount` of the patch or of the map then writes the new count. The walk does not call
    `cut` for this entry, because the sink removes the entry itself (point 35).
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
    `walked` runs only for a patch and a map of components. So `walked` cannot be the one place.
    The removal of point 35 absorbs the replacement of the type id also for a unit value. Hop 772
    deletes `Splice::component` and `Splice::dropped`. Its typed walk of the up direction removes
    an entry in `walked`.

### Item defaults of the target

38. to 41. **Withdrawn.** The specification no longer compares an entry with the item defaults
    (TR772-ITEM-002 and TR773-ITEM-003, as of the commit "leave the comparison with the item
    defaults to the 772 and 773 clients"). Both clients drop an entry that is equal to the default
    and a removal with no default, so the stack of the client is the same. The tables
    `ITEM_DEFAULTS` and `DEFAULT_VALUES`, the type `ItemDefault` and the view `ValueRef::wire` go
    away with these points. The update tool keeps its dependencies.

### Saved NBT by field

42. **Walk.** `walk_saved(table, node, tag, names, sink) -> Result<(), ShapeError>` in
    `mcrs_minecraft_item_shape` walks a decoded `NbtTag` by the saved form of `node`. It gives each
    entry name to `SavedSink::entry`, each text to `SavedSink::text`, and each value of a key of a
    component map to `SavedSink::component` before the walk of that value. The sink can change the
    tag. `entry` gets the tag of the name, so that a sink can write the direct form of a sound
    event (TR772-SUB-005, step 3). The walk reads a choice tag, a key of a component map and a key
    of a predicate map through `names`. `Nbt` and `TypedNbt` are leaves, so the `id` of entity
    data keeps its key. A wrong tag type, a missing required key and an unknown key of a map or a
    choice give an error. The walk ignores an unknown record key, as the reader of the saved form
    does. `walk_stack` walks the persistent form of a stack, with no node. Each method of
    `SavedSink` has a default body.

    **Recovery.** When the walk of the value of a key of a component map fails, the walk calls
    `SavedSink::rejected(key, error)`. `key` is `Rejected::Value(component)`,
    `Rejected::Removal` for a key with `!` whose type is not in the table, or `Rejected::Unknown`
    for another key that is not a component type. When `rejected` returns `Ok`, the walk removes
    the key and goes on. Its default body returns the error, so the failure goes up to the next
    component map. Thus the walk removes an inner key before it checks the key that holds it. A
    key with `!` and a known type has no value to walk.
43. **Names.** Hop 772 gives one `NameIds` and `IdNames` host for 772. It reads the `KEYS` of `registry_ids`. The
    generator adds `minecraft:consume_effect_type` to `ID_REGISTRIES`.
44. **Wire hook.** `WireSink::saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<(), ShapeError>`
    has a default body that returns `Ok(())`. An error stops the walk. The walk calls it after it
    splits the NBT of a `SavedNbt` shape, with the inner node. It also calls it after it splits a
    partial predicate, with the root of the predicate. `WireCheck` holds the roots of the
    predicates instead of `predicate_count`.
45. **Decode.** A sink decodes the NBT of each lock and each partial predicate. A scan of the
    strings cannot find a lock with no 772 form, because a wrong tag type holds no string that a
    rule changes. The decode allocates, as `Hovers` and `predicate_keys` do now. The sink replaces
    the field only when the walk changes the tree. The warm path is a stack with no saved NBT: the
    stack walk of such a stack allocates nothing, and a test with a counting allocator shows it.
46. **Three places.** One walk replaces the value walk `body::keys` in the three places. The down
    hop walks by the shapes of 772, because the specification asks for the 772 form. The walk
    does not check that a name is in a registry, so a key of 773 passes before `entry` maps it.
    `SavedSink::component` removes the skin patch of `minecraft:profile` before the walk of its
    value. The other persistent forms that differ, as `minecraft:map_color` as a list of channels,
    have no 772 form.
    `saved` walks only the lock and the partial predicates. The other components of the
    `SavedNbt` shape keep their value, as before this amendment.
    - The lock (TR772-ITEM-005) walks in `saved`. Its `rejected` removes only a key
      `minecraft:lock`, and counts one in `degraded`. When the walk of the lock fails, `saved`
      returns `Ok(())` and keeps the start of the NBT field in the sink. The `walked` call whose
      value field holds that start takes it. It collapses and removes the entry, and counts one in
      `degraded`. Each holder of a lock in the network form is a patch or a map of components, so
      a start that the sink keeps after the stack walk gives `Internal`.
    - The partial predicate (TR772-ITEM-004) walks in `saved`. Its `rejected` is the one of the
      lock. `predicate_keys` and its call in `entry` go away. Another failure makes `saved` return
      the error, and the rule gives `Untranslatable`.
    - The hover (TR772-TXT-002, item 2) walks the item with `walk_stack`. Its `rejected` removes
      each key: a value or an unknown key counts one in `degraded`, and a key with `!` counts
      nothing. The callback of `Hovers` becomes `item: fn(&mut NbtCompound) -> HoverItem`, and it
      gets the whole item before the map of `id`. When `id` or `count` of the item has no 772
      form, the callback gives `HoverItem::Removed`. `Hovers` then removes `hover_event` from the
      style and counts one, and the counts of the values of that hover are lost.
      `HoverItem::components` keeps the callbacks of the hops 773 to 777 as they were. `Hovers`
      gives `tree` as the public entry for a text tree. The exceptions for saved entity data and
      `same_key` in `hover_components` go away. An item of a dialog element has no `hover_event`,
      so `Removed` changes nothing there.

    `body::keys` stays for the NBT of a block entity in a chunk and for the data of a registry in
    the configuration. No shape describes them.
    - **Up hop.** The up hop of 772 walks the lock and the partial predicates of a stack from the
      client in `saved` (TR772-ITEM-005, item "Up hop", and TR772-SB-003). It walks by the shapes
      of 773, with a `NameIds` host that reads the 773 `KEYS` of `registry_ids`. `Place::of` takes
      the table of the input and the table of the walk. `entry` maps a key by a join by key: a key
      that the manifest of renames names becomes its 773 key, and each other key stays. The
      generator writes the renames of a hop as `KEY_RENAMES`, a list of `KeySubstitute` from the
      older key to the newer key, only for a hop that has renames. `text` and `component` change
      nothing in the up hop.
    - **Failure in the up hop.** The recovery is the one of the down hop. A lock that does not walk
      goes away from its direct holder, and the holder stays. Each removed lock counts one in
      `pruned` (point 47), as an entity data with no 773 type does (TR772-ITEM-003). Another
      failure of a partial predicate gives `Untranslatable`.
    - **Shared pieces.** `Layouts` of `mcrs_minecraft_protocol_layout` is the `NameIds` and `IdNames` host
      of a hop, beside `NoNames`. It holds the key lists of one version.
      `saved_root(input, walk, node)` of `mcrs_minecraft_item_shape_codec`
      finds a lock or a partial predicate by the table of the input, and gives the node of the walk table. `StackSplice` of 776 decodes the
      NBT of a `saved` token, and it holds the start of a lock that goes away. Its `walked`
      removes that entry and counts one, and `settled` gives `Internal` for a start that stays.
      `substitute_entry` of `mcrs_minecraft_protocol_translation_core` gives the down hop form
      of one entry name: `Kept`, `Substituted` by `KEY_SUBSTITUTES`, or `Direct` for a sound
      with no registry key; `full_key` adds the default namespace.
      The hops 772 and 773 use these pieces and keep no copy.
    - **State of a debug stick.** Hop 772 changes `minecraft:debug_stick_state` before any walk
      (TR772-ITEM-007). The down hop writes the 772 key of each rename and removes each other
      source-only block key, with one count per removed entry. The up hop writes the 773 key of
      each rename. `saved` does this for the network form, where it finds the node by the
      component root of the input table. `SavedSink::component` does this for the persistent
      form. The change comes before the walk, because a substitute in `entry` can make two equal
      keys.
    - **Entity of a hover.** `Hovers` holds `uuid: fn(Option<&NbtTag>) -> bool`. A `show_entity`
      hover whose `uuid` fails it gives `HoverItem::Removed` (TR772-TXT-002). Hop 772 checks the
      form of 772. The hops 773 to 777 give `any_uuid` of the core, which accepts each value.
    - **Hop 773, down.** The down hop of 773 walks the lock and the partial predicates of a network
      stack in `saved` (TR773-ITEM-004). A walk by the shapes of 773 cannot tell a source-only key
      of 774 from a key that is in no registry, so the hop walks two times:
      1. By the shapes of 774, with the 774 `KEYS`. The walk proves that the value has a 774 form.
         Its `rejected` removes only an inner lock, and counts one in `degraded`.
      2. By the shapes of 773, with the 773 `KEYS`. `entry` writes the substitute of a key by its
         field. `component` writes the 773 name of the animation of `minecraft:consumable`
         (TR773-ITEM-002). `text` maps a text by `Hovers`. `rejected` removes an unknown key of a
         component map and a component type key of a predicate map, and counts one for each. A
         key with `!` goes away and counts nothing.

      A lock that fails a walk goes away from its direct holder, and counts one in `degraded`.
      Another failure of a partial predicate gives `Untranslatable`.
    - **Predicate key.** `Rejected::Check(component)` names a key of a `PredicateOnly` map that is
      a component type and not a predicate type. The walk gives it to `rejected`, and removes the
      key when `rejected` returns `Ok`. Its default body returns the error, as before.
    - **Hop 773, up.** The up hop of 773 walks the lock and the partial predicates of a stack from
      the client by the shapes of 774, with the 774 `KEYS`. `component` writes the 774 name
      `trident` for the animation `spear`. A failure gives `Untranslatable` (TR773-GEN-004, item
      "Untranslatable value").
    - **Lock in NBT of 773.** The components of a hover and the NBT of a block entity keep the
      value walk `body::keys`, except for a lock. The value walk gives each key `minecraft:lock`
      to the down walk of a lock, with the 774 and 773 roots of an item predicate, and does not
      walk its value again. A lock with no 773 form leaves the compound that holds it, and it
      adds 1 to `degraded` (TR773-ITEM-004, item "Other places").

### Counters of a removal

47. **No new counter.** The caller binds the counter of a stack walk by direction. The down hop
    binds `degraded`, and the up hop binds `pruned`. The items of 772 do this now. A bee that the up
    hop removes counts in `pruned`. No stack walk adds to `dropped`.
48. **Names.** `Stacks::dropped` becomes `Stacks::counter`. `count_drop` and `count_drops` become
    `count`. The reason is the name: `SessionState::count_drop` adds to `dropped`, but the
    counter of a stack walk is never `dropped` (point 47).
49. **One place to count.** Only the method that decides a loss counts it: `component`, `walked`,
    `value` or a method of `SavedSink`. The `cut` of 772 counts nothing, and a substitute counts
    nothing. A walk that needs two counters reopens this point.

### Options not taken

- A marker type in `WireSink` that removes by scope. It needs an associated type with no default,
  or a stack in each sink, which allocates when stacks nest.
- A read through `SavedSeed` in the hop. It needs each name of 773 at run time.
- A walk of saved NBT on `WireNbt` bytes. The hover holds a tree, so it needs a second walker.
- A scan of strings before the decode of a lock. It lets a lock with no 772 form through.

### Answers

1. A failed walk of a hover component removes the nearest key of a compound `components`
   (TR772-TXT-002, item "Removal"). A failure of `id` or `count` removes the hover. The session
   stays open.
2. A lock with no 772 form in another place goes away from its direct holder, and the holder
   stays (TR772-ITEM-005, item "Lock in other places"). It is not `Untranslatable`.

## Amendment 3

The maintainer decided two points on 2026-12-20. The saved walks of 772 and 773 recurse through a
callback that the caller gives. The core is split by the rules of RFD 51, and this amendment
proposes the split before the code. The agent proposes points 50 to 57. Each point that says
"proposed" waits for a ruling.

### The callback of a hover item

50. **Callback.** The callback of `Hovers` becomes `item: fn(&Hovers, &mut NbtCompound) ->
    HoverItem`. `Hovers` gives itself to the callback. The saved walks of 772 and 773 map a text
    inside a hover item with that `Hovers`, not with the static of the hop. The walk of a hover
    item, of a lock and of a saved text thus does not name its own entry point. The hops 774 to
    777 ignore the argument. This replaces the signature of point 46, item "The hover". The
    behaviour does not change, and the warm stack walk allocates nothing.

### The split of the core

51. **Problem.** `mcrs_minecraft_protocol_translation_core` has 20 entries in `src/`, and the limit
    of RFD 51 is 15. The hops 772 and 773 added `editor`, `facts`, `npc`, `object_content`,
    `saved_entry` and `sound_holder`. The answer is the redesign of RFD 51, section "A 16th entry".
52. **Capability.** The core gives two capabilities. The chain of the top crate uses the first:
    schema identity, id remaps, plans, the record sink, the field editor, the session state with
    its facts, and the error type. Only the hops use the second: the rules that two or more hops
    share over the field editor and over decoded NBT.
53. **Steps 2 to 4.** Each item of the core has a user. No two files hold code that a reader
    follows together. Each concept belongs to the translation, so no other crate owns it.
54. **Cut (proposed).** A new crate `mcrs_minecraft_protocol_translation_rules` in
    `crates/data/protocol/`, in layer 4, takes these modules. The core keeps the rest.

    | Module | What it holds | Users |
    |---|---|---|
    | `block_rule` | the block state rules of a block entity and `child_mut` | 772 to 777 |
    | `hashed` | the bounds of a hashed patch and the claim map of 775 and 776 | 775 to 777 |
    | `key_substitute` | `Hovers`, the key substitutes, the component defaults and the text packets | 772 to 777 |
    | `object_content` | the literal form of an object text | 772 to 777, through `Hovers` |
    | `saved_entry` | the down form of one entry name of saved NBT | 772, 773 |
    | `section` | the block states and biomes of a chunk section | 772, 774 to 777 |
    | `tag_join` | the join of a tag by key and the fluid tags | 772 to 777 |

    - **Reason.** Row 1 of the table of RFD 51: a user takes a capability without the rest. The
      witness is `mcrs_minecraft_protocol_translation` with its default features. It compiles no
      hop, as RFD 59 says in section "Features", and it uses no item of the modules above. Row
      "Several crates share a contract" also holds: the six hop crates use the moved items.
    - **Evidence.** After the cut, the stand-alone tree of the witness holds the core and does
      not hold the new crate. The command is `cargo tree -p mcrs_minecraft_protocol_translation
      -e normal --prefix none --config 'resolver.feature-unification="selected"'`.
    - **Direction.** The new crate depends on the core for `Editor`, `Edits`, `Part`, `Records`,
      `Remap`, `Schema`, `SessionState` and `TranslateError`. No module of the core uses a moved
      module. Each hop depends on both crates.
    - **Dependencies.** Only `section` uses `mcrs_minecraft_chunk`, so the core loses that
      dependency. `mcrs_minecraft_text` and `mcrs_minecraft_nbt_serde` stay in the tree of the
      core through `mcrs_minecraft_protocol` and `mcrs_minecraft_item_shape`. No profile refuses
      `mcrs_minecraft_chunk`, and no measurement exists, so this is not a second reason.
    - **Cost.** `Hovers::rewrite` calls `Editor::changed`, which is private to the core today.
      The cut makes it public. RFD 51 names this a signal for a merge, and it changes point 17.
      The method only tells whether the rule added an edit.
    - **Target.** The new crate is `#![no_std]` with `alloc`, because the moved code uses no
      `std`. The core keeps `std` for `std::io::Write` and `HashMap`.
    - **Counts.** The core gets 13 entries, and the new crate gets 8. `crates/data/protocol/`
      gets 15 crates.
    - **No re-export.** The moved items leave the core. Each hop imports them from the new crate.
55. **The cut not taken.** A crate for the field editor apart from a crate for the session state
    has no witness. `SessionState` owns the `Edits` (point 3), and `Records::edit` takes an
    `Editor`. The top crate and each hop use both.

### The hop 773

56. **Problem.** `mcrs_minecraft_protocol_translation_773` has 18 entries in `src/`. It must lose
    three. The agent tested each module by ownership, not by the count.
    1. **`climate`.** It folds the modifiers of `environment-attributes.md`, as TR773-CFG-005
       asks. `mcrs_minecraft_environment_attribute` implements the same modifiers. The two differ: the crate keeps the sign of a zero in `minimum` and `maximum`,
       and it refuses an `alpha`, a `brightness` or a `factor` outside 0 to 1 at the read. The
       crate uses `std` and depends on `mcrs_minecraft_registries`, and RFD 59 says that no
       translation crate depends on the registries. So the one home is a new `no_std` crate below
       both, with the arithmetic of `Operation` on plain values. This needs a ruling on the form
       that a 773 client sees, from the specification author. It also changes
       `mcrs_minecraft_environment_attribute` and the users of its `Operation`. It removes one
       entry.
    2. **`items`.** The dispatch of the item packets is the same in 772, 773 and 775, except the
       ids and the stack rules. 774 adds three lines. Its home is the stack rules of 776, with a
       table of packet ids for each hop. It removes one entry from each of the four hops.
    3. **`biome` and `dimension`.** Each is a step of the registry rule of `configuration`, and
       `dimension` reads `biome::READ`. A merge into one file is possible by cohesion. The agent
       cannot show that the merge happens without the count, so it does not propose it.
    4. **The other modules.** Each one holds the rules of the hop for one packet family. No other
       crate owns them.
57. **Stop (proposed).** Options 1 and 2 give 16 entries by `ls`, one above the limit. Option 1
    also waits for a ruling of the specification. The agent thus does not change 773 and gives the
    maintainer these options:
    1. Options 1 and 2, and an exception for one entry until a later hop moves a module.
    2. Options 1, 2 and 3.
    3. An exception for 773 as it is, until the next hop below 772 changes its rules.

## References

- RFD 2: Mission, principles and values.
- RFD 30: Item components as shapes, with no closed sum of value types.
- RFD 51: Crate boundaries by capability.
- RFD 59: Versions and protocol compatibility.
- RFD 61: One pass-through cursor for the translation rules.

## Status

2026-12-20: RFD 65 amends Amendment 3, point 54. `mcrs_minecraft_protocol_translation_rules` also
takes the walks over text, NBT keys, chunk sections, block entity data, entity data, particles and
the command tree, `award_stats` and the claims of a container click. The stack walks, the slot
display walks, the item packet walks and the default patch go to a new crate,
`mcrs_minecraft_protocol_translation_stack`. The rules crate depends on the stack crate.
