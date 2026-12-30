---
paths:
  - "crates/data/protocol/mcrs_minecraft_protocol_translation*/**"
  - "crates/data/protocol/mcrs_minecraft_protocol_layout/**"
  - "tools/mcrs_minecraft_translation_generator/**"
---

# Protocol translation hops

A hop is the difference between two protocols. The data of one protocol, and the steps that
all hops share, live once.

- **A fact of one protocol is a field of `Layouts`.** Shape tables, the entity data table, the
  data component types, the default patches and the particle table are examples. A hop reads
  the fact from `stacks.remaps()` (`from` or `to`) or from its hop context. A hop never names a
  `*_77x` constant for such a fact, and a rules function never takes it as a parameter.
- **The second copy of a step moves it to the rules crate.** When two hops need the same step,
  the change that adds the second copy moves the step to
  `mcrs_minecraft_protocol_translation_rules` and migrates the first hop. A hop keeps only what
  differs between its two protocols.
- **Generated data decides, not a hand list.** A list of keys, registries or sounds that only one
  side has comes from the generated tables (`data_registries`, key orders, source-only rows). A
  hand-written list that the generated data can derive is a defect. A protocol number written
  as a floor or a start in the generator is a defect too; derive it from the schemas. If a version
  has no table, generate the table. Do not add a branch to a walk.
- **A lossy step reports its loss.** A function that maps a value and can degrade it counts the
  degradation through `Stacks` or returns it. A value conversion of an NBT rule returns its loss
  or `Refused`. It does not report a change: the editor compares the bytes. A function that returns
  `()` after a lossy conversion hides the loss from the counters.
- **A reaction of a hop to NBT is data of its `NbtRules` table.** A value row converts one
  component, predicate or sound. A field row runs on a compound that holds a key or a string
  that it names. A rule of one registry body can be a plain function of the hop, which runs before
  the shared walk. A hop does not walk a saved value to find its rows. No list repeats what a row
  matches.
- **`NbtRules::reacts` asks the same table as the walk.** The filter skips the decode of a value
  that no rule can change. It can say yes too often. It must not say no for a value that the walk
  changes.
- **The walk owns a refusal.** It serves both directions. It removes a refused value with its
  smallest holder and counts 1. A conversion does not choose what to remove.
- **A new release adds rows and tables.** It does not add an NBT walk.
- **A hop never takes from the client a value that the server sent.** The client can change its state
  before it answers. When an up hop needs such a value, it gets it as a fact of the reader copy
  (RFD 59, "Facts between the copies of a transform").
- **A hop does not rebuild a value of the client.** The serverbound packets do not report each change
  of the client: a client that rides sends no position. When a rule needs such a value, take it from
  the packet of the client that has it, and hold the accept or the request until that packet.
- **A hop does not judge an accept or a request.** The server decides about an old or a repeated id. A hop
  that drops such a packet hides a check of the server. An exception needs a client that players use,
  and the specification states it.
- **A hop drops only what it already wrote.** The type of a packet does not show that the packet repeats
  an earlier one. Compare the value, and pass a packet that says something new.
- **An exchange of a legit client gives output.** The connection closes after
  `MAX_SOURCES_WITHOUT_OUTPUT` packets with no output. When a rule merges two packets of the client into
  one, no case of the rule drops both.
- **A hop reads a packet by the layout of its own version.** It does not decode a native packet type:
  that type changes with the next release, and the compiler does not find the difference.
- **A held packet has a stated end.** Do not hold a packet when a fact and the kept state already give
  the values that it needs: write it at once. When a hop holds a packet until a later packet comes, the
  specification states these four cases:
  - the later packet never comes;
  - the later packet comes after other packets;
  - a second packet to hold comes first;
  - the game state ends first.

  A held packet that another
  one replaces adds 1 to `dropped`. A held packet that ends with the game state adds nothing.
  For the packets between, the specification cites each server rule that the delay changes.
- **A rewrite that changes nothing passes the frame.** Replace a field only when its bytes
  change, and return `Handled::edited`. It passes the frame when the editor made no edit.
  `Handled::Pass` means that the engine continues with the next step.
- **A hop knows only its two protocols.** A kind, a key or an id that a hop compares is the one of
  its source version. State that all hops share holds the native value. The accessor maps it, as
  `entity_type(hop, session, entity)` does. A hop never compares a native value.
- **The session owns the kept entities.** The session keeps the type of each entity id, with one
  limit and one count. A hop asks `entity_ref` for the type, and it refuses an entity that the
  session does not keep. A hop keeps only the values that it adds for a kept id.
- **A configuration rule reads only the configuration packets.** The server translates the
  registries once for each version, in a copy of the first session of that version. It then copies the
  records and the state to each session that has no registries yet. The rule for a registry or a tags
  packet never reads the level or the player, because those differ between sessions.
- **State of a menu is keyed by its container id.** The server can close or replace a menu without a
  packet of the client. A flag that only `container_close` resets stays set in the next menu.
- **The walker owns the bounds of an entry.** A sink that removes an entry returns `Patch::Drop`.
  A hop never computes the start of an entry from the offset of a field in it.
- **An up hop writes only what the newer decoder accepts.** It calls the check of the crate that
  owns the decoder, for example `is_web_uri` of the text crate. It holds no copy of that check.
- **One iterator reads a block of records.** Read the records only through `record_packets` of
  `mcrs_minecraft_protocol`, in tests too. It returns an error for a truncated record.
  `record_frames` of the core crate splits the packet id from each of them.
- **A new hop joins the allocation test.** Add it to `HOPS` in `tests/it/allocation.rs` of the top
  crate.
