# RFD 2: Mission, principles and values

- Authors: andreypfau
- State: published
- Labels: process

This page says what mcrs is for, what it does not do under any pressure, and what it prefers
when two good things pull apart. An agent or a contributor who meets a choice that no rule
covers decides from this page. The form follows
[Oxide's RFD 2](https://rfd.shared.oxide.computer/rfd/0002): a mission, then principles, which
are constraints, then values, which are preferences and can conflict.

## Mission

To be the crates that everyone builds Minecraft software from.

The mission is met when other people's projects depend on these crates. Today each proxy, bot
and map renderer writes its own protocol, its own NBT and its own idea of a chunk. Success is
the day they stop, because taking a crate from mcrs is easier than writing one. Large servers
that run mcrs, and Java mods that call into its crates for speed, follow from that. They are
welcome results and they are not the goal. Adoption measures the mission, and the number of
crates does not. A crate that claims reuse has a user that RFD 51 accepts as evidence.

So the first user of mcrs is a developer who builds on its crates. The server and the client
in this repository are two such programs, and they prove that the crates are enough. When a
server owner or a player wants something that would make the crates worse to build on, the
developer's need wins.

Three choices follow from the mission.

Redesigned. A server that keeps the design of the Java server, one thread and objects that
share mutable state, keeps its limit in any language. mcrs
keeps what a player sees and builds the engine again on an ECS, so that the tick is spread
over every core by what each piece of work touches.

A set of libraries. The server and the client are two programs assembled from the same crates.
A proxy, a bot, a lobby, a minigame server, an anti-cheat, a live map, a skin viewer and a save
editor are such programs too. Each one takes the capabilities that it needs, and it pays for
nothing that it does not use. The cost is dependencies, compile time and concepts to learn. The
number of crates is not the measure, but each crate adds concepts. Vanilla gameplay is one more
module, and a server can run without it.

In parallel. The design target is ten thousand players in one dimension with an unmodified
vanilla client, and a hundred thousand or more simulated entities at twenty ticks per second.
It is a target and not a measurement. The first measurement against it names the machine.

## Principles

A principle holds when it is expensive, slow or inconvenient. A change that breaks one is
wrong, whatever else it achieves.

Clean room. A specification fixes the result and leaves the method free. It states what a
player, a client or a save file observes, and nothing about how the game arrives there. The
implementer builds from the specification and never reads the game's code. That code is a
reference: a specification author can read it, as `docs/clean-room.md` says, and nobody takes a
design from it. The design is worked out with the maintainer.

The rule gives legal cover, but it exists for the freedom. Nearly every idea of how Minecraft is
built comes from the single-threaded game and the object-oriented habits of its code, and a
person who has read that code designs inside its limits without noticing. Once the result is
fixed and the method is open, the method can be anything. World generation in mcrs follows a
different algorithm from the game's and produces the same world wherever the seed decides the
game's result. Where the game's result depends on the order in which columns were generated, as
trees at the border of two columns do, that is a defect of the game
([MC-55596](https://bugs.mojang.com/browse/MC/issues/MC-55596) is one), and mcrs decides by
coordinates alone. One seed gives one world. Light spreads over all cores at once. The game
moves entities one after another, each seeing what the earlier ones did (PHY-ORD-010 of
`docs/spec/entity-physics.md` states that order). In mcrs an entity
moves, collides and pushes its neighbours from a snapshot taken at the start of the tick and
writes only its own state. Where the result of the game depends on the order inside a tick, as
with explosions and with entities that collide, mcrs runs a sequential group in a fixed order of
keys, so that TNT cannons work as in the game (`docs/physics-architecture.md`). Either way, the
result is the same on any number of threads.

Sometimes a mechanic turns out to be one case of a wider idea, the way water and lava can be
described as one fluid with two sets of numbers. When that generalisation offers itself, the
specification states the wider idea. It is not sought for its own sake.

The game decides behaviour and data, and never the shape of the code. Layouts, constants,
ordering and what the player observes come from the game. Its object graph does not.

Independent capabilities, cohesive implementation. A user takes a capability without the
capabilities that it does not need. A crate keeps its dependency tree small. Logic lives in
crates that do not need Bevy, and that rule does not ask for one crate for each operation.
Modules separate the responsibilities inside a crate. A type and the operations that keep its
invariants stay together. A cut between two crates needs a reason that RFD 51 accepts. Code that
moves across a cut and keeps its coupling is not a decomposition. A library crate does not
choose a path, read a configuration file or read an environment variable, and it does not panic
on input that a caller can get wrong.

Nothing in the design stands in the way of scale. The result of the simulation does not depend
on the number of threads. Authoritative state has one owner. Derived state has one function that
builds it from the truth, and nothing else writes it.

The tick never waits. It does not sleep, spin or take a lock. It does not block on I/O, on a send
or on a receive, or join a task that is not finished. A kernel does not read the wall clock. The
tick takes the work that is ready and continues. A barrier is the end of a schedule phase that
Bevy runs.

A claim is something that somebody can check. "Works" needs a test, or a run that a person can
watch. A goal is labelled as a goal. A number has the command that produced it, and a
comparison with another server waits until the compared feature is complete. A metric is
evidence about a goal. A change that moves the metric and not the goal makes a false claim.

Architecture before metrics. A lint or a count constrains a design. It does not define a good
design. A change that removes a finding and keeps the problem is not a fix. Nobody adds a trait,
a wrapper, a module, a crate, a callback or an intermediate representation only to satisfy a
lint. When no check reports a finding, the code complies with the checks that exist, and nothing
more is shown.

An agent never disables or bypasses a check. It adds no allow entry, changes no configuration of
a check, and moves no code to a place that the check does not read. It runs every check before a
push. An agent adds an `#[expect]` only where a published rule allows it, and it states the
reason there.

When a rule and a correct design conflict, the conflict is investigated and never hidden. The
procedure has six steps.

1. Find the root cause of the conflict.
2. Check that the rule applies to this case.
3. Find the design that is correct for the semantics of the code.
4. Make a minimal reproducer of the conflict.
5. Propose a correction of the rule or of the lint.
6. Give each conflict that stays to the maintainer, with the evidence. The maintainer judges
   the design.

A person answers for what carries their name. Agents write most of the code and the text. The
person who merges a change answers for its result and for every consequence of every line in it.
Evidence is how the person knows the result; the lines remain the person's. A contributor's pull
request stays the contributor's. An agent can make a choice inside a published determination. A
new determination, a change to a determination and an exception to a rule belong to the
maintainer, as RFD 1 says.

## Values

Values are in tension with one another, and each of them turns harmful when it is followed to
the end.

Less code. The goal is fewer concepts and fewer paths for a reader, not fewer lines or files.
Less code has fewer defects and costs the reader less. A shared helper comes before a second copy
of one concept. Two fragments are one concept when a change to the rule that they encode changes
both. A deletion is a result when the code does not return in another place.

Simplicity that can grow. The design is the simplest one that is correct today, shaped so that
the scalable version is a change to it and not a replacement. A correct design satisfies its
requirements. Modularity keeps a design correct while it changes. It does not make a design
correct.

Cohesion. Code that people understand, use and change together stays together. The cost to
understand code includes the whole path that a reader follows through files and crates. Neither
the number of files nor the number of crates measures quality.

Correctness in the types. A function that can fail says so in its signature. A visible error
is better than a silent wrong value.

One model at the boundary. A developer who uses a crate holds one model of it in mind, and that
model is the one the rest of the project already uses. Entity rows were faster than components
at one million entities (issue #97), but they were a second way to store an entity. They grew
workarounds that rebuilt the ECS the project stands on, and anyone who touched entities would
have had to know both. They were removed.

Simple where people build, complex where they swap. Some parts of mcrs are taken whole or
replaced whole. A developer uses the vanilla world generator or writes another one, and nobody
reaches inside it, so its graph optimiser can be as intricate as the speed requires. Other
parts are material that people build with. Entity physics is touched by every minigame and
every custom mechanic that somebody invents, and there each extra concept is a cost that every
one of those developers pays. Such a part stays simple even when a more complicated version
would be faster. The light engine, the protocol and NBT codecs and the Anvil reader are of the
first kind. Items and inventories, block simulation, commands and player events are of the
second. A part that people take whole is one capability. It becomes more than one crate only for
a reason that RFD 51 accepts, and never because of the size of its parts.

One way to do one thing. A second mechanism for one requirement stays only when a second user
exists and a measurement shows that the first mechanism cannot serve it. Otherwise one of them
goes. A user is a user as section "Terms" of RFD 51 defines it. A test and a planned user are
not users here. A migration ends with the old path deleted, and a re-export of the old path is
not a deletion.

Vanilla by default. The game is evidence of what a player expects, so mcrs does what the game
does until someone shows that the behaviour is a defect. The evidence decides, and Mojang's
resolution of a report is one part of it. The other parts are the comments and votes on the
report, whether Bedrock Edition has the same behaviour, and what the players who build on the
behaviour agree on. When Mojang contradicts itself between editions or versions, its
resolution does not decide. A defect whose result depends on order, timing, loading or the
number of threads is not carried over, and neither is an exploit that a later version fixed. A
defect that stays open for years with no fix, such as the duplication of TNT, shows a flaw in
the design, and mcrs fixes it. A behaviour that is part of the game but that the project would
rather drop, such as quasi-connectivity, can be switched by a game rule, and the default of
that rule is what the game does. The maintainer decides each case from the evidence. The
protocol and the player's own physics match exactly, because a client depends on them. World
generation matches exactly, except where the game depends on the order of generation. The rest
matches in meaning. A deliberate difference is proposed with options, chosen by the
maintainer, and written down.

Code that reads without help. Code has no comments, because a comment lets a poor design stay.
An API is obvious to a person who has not read the rest of the code. Text is plain and short. A
reason that the code cannot show lives in a place that a reader finds from the code.

- A constraint of behaviour is a rule of a specification. The name of the test that checks the
  rule holds the rule id in snake case, for example `..._chb_hud_003`. A search for the id finds
  the rule.
- A reason of design is in an RFD. The commit that makes the design names the RFD in its
  message, so `git log` on the file finds the RFD.
- A local invariant is in a type or a name that makes it hold, or in the name of the test that
  checks it.
- The reason for a lint expectation is the `reason` string of its `#[expect]`.

Rust code follows the Google Rust Style Guide. The skill `rust-style` states where mcrs differs.

Show it. A running client, a screenshot, a video or a measurement comes before the claim.

The maintainer's attention. It is the scarcest resource of the project. An agent finds out by
itself what can be found out, and brings a decision as options with a recommendation. A local
saving that raises the complexity of the whole is not a saving. The cost of a change includes
future review, navigation, diagnosis, refactoring and the work of the users of the crates. A
rule that blocks a good design comes to the maintainer as a question about the rule.

Momentum. The part that gives most of the result ships first. A feature can be minimal. Its
design cannot be wrong.

When these conflict, correctness comes first, then clarity, then speed of delivery. A numeric
limit or a rule of file layout yields to a principle or a value only by the procedure of
"Architecture before metrics". The maintainer decides each such case.

## Options

The maintainer considered these other missions and rejected them.

- A server first, and crates later. A playable server comes sooner. The crates would take the
  shape of the one server, and a proxy or a bot could not take them on their own.
- The design of the Java server, written again in Rust. The design is known, and parity is
  easier to reach. The limit of one thread would stay.
- A mod or a plugin for the Java server. It runs with the real game and its plugins. The tick
  would stay on one thread, and no part could be taken alone.

## What would reopen this

- The crates are released, and no project outside this repository depends on them. Then the
  mission does not hold.
- A measurement shows that the tick on an ECS does not scale on the target machine. Then the
  choice "In parallel" does not hold.

## Objections

These are the strongest objections that the text does not already answer.

- The rules that keep TNT cannons are read from the reference and not yet confirmed by an
  experiment. Within a sequential group the order key is the UUID, and in the game it is the
  order of the ticks, so a cannon that depends on the order of its charges can still differ. It
  stands until a differential test of a real cannon runs.
- "Simple where people build" asks entity physics to stay simple even when a faster form
  exists, and entity physics is the hot path of the scale target. The answer is that scale
  comes from the engine around a simple kernel, not from inside the kernel.

The review pass of RFD 1 read the amendment of 2026-12-12. Its strongest objection is that RFD 1
records a change to a determination in a note and never overwrites it. It stands. The author amends
the text in place, and the maintainer rules on that choice in the review of the pull request. The
note in section "Status" quotes each old paragraph whole, so no old text is lost.

A second pass read the revised text on 2026-12-12. Its objections are below, each with its
answer.

- The first text of the tick rule let a task, a lock or a full channel block the tick, and it
  named no sleep and no wall clock. The answer: the paragraph "Nothing in the design stands in
  the way of scale" names each wait.
- The sentence on conflicts ranked an undefined organisational rule below each principle and each
  value, so "Momentum" could outrank a rule of layout. The answer: a numeric limit or a rule of
  file layout yields only by the procedure of "Architecture before metrics", and the maintainer
  decides.
- "An agent adds no exception by its own decision" contradicted a rule that allows an `#[expect]`
  with a reason. The answer: an agent adds an `#[expect]` only where a published rule allows it.
- The note in section "Status" credited the amendments to the maintainer before a ruling. The
  answer: the note says that the author proposed them.
- An agent could pass a check with an allow entry, or move code out of the reach of the check.
  The answer: "Architecture before metrics" names each of these as a bypass.

## Status

2026-12-12: the author proposed the amendments below. The maintainer rules on each one in the
review of the pull request, before the merge. The amendments change two paragraphs of the
mission, four principles, six values and the sentence on conflicts. They also add the principle
"Architecture before metrics" and the value "Cohesion". The text above is the new text. The cause
was an audit of the crate cuts of 2026-12-06 to 2026-12-11. In those cuts the count of RFD 14
took the force of a principle, and agents moved code to satisfy counts. RFD 51 supersedes RFD 14
and RFD 26 in the same change. Each item below quotes the old paragraph whole and gives the reason.

- Mission, second paragraph. The old text:

  > The mission is met when other people's projects depend on these crates. Today each proxy, bot
  > and map renderer writes its own protocol, its own NBT and its own idea of a chunk. Success is
  > the day they stop, because taking a crate from mcrs is easier than writing one. Large servers
  > that run mcrs, and Java mods that call into its crates for speed, follow from that. They are
  > welcome results and they are not the goal.

  Reason: The cuts of crates were read as a service to the mission, also when no user existed. The
  new sentences tie a claim of reuse to the evidence of RFD 51.

- "A set of libraries". The old text:

  > A set of libraries. The server and the client are two programs assembled from the same crates.
  > A proxy, a bot, a lobby, a minigame server, an anti-cheat, a live map, a skin viewer or a save
  > editor takes the crates it needs and nothing else. Vanilla gameplay is one more module, and a
  > server can run without it.

  Reason: "The crates it needs and nothing else" was read as "the smallest crate that can exist".
  The new text names the cost that a user pays.

- "Every part can be taken alone", now "Independent capabilities, cohesive implementation". The
  old text:

  > Every part can be taken alone. A crate has one job and a small dependency tree. Logic lives in
  > crates that do not need Bevy. A library crate does not choose a path, read a configuration file
  > or read an environment variable, and it does not panic on input that a caller can get wrong.

  Reason: "One job" had no measure, so the count of 15 entries of RFD 14 stood in for it. The new
  text keeps the small dependency tree and the crates without Bevy, and asks for a reason of RFD
  51 for each cut.

- "Nothing in the design stands in the way of scale". The old text:

  > Nothing in the design stands in the way of scale. The result of the simulation does not depend
  > on the number of threads. State has one owner. The tick never waits.

  Reason: The old text did not tell a copy of state from a second owner. It also did not tell a
  barrier between phases from a call that blocks. The new text names each kind of wait.

- "A claim is something that somebody can check". The old text:

  > A claim is something that somebody can check. "Works" needs a test, or a run that a person can
  > watch. A goal is labelled as a goal. A number has the command that produced it, and a
  > comparison with another server waits until the compared feature is complete.

  Reason: Changes lowered the count of a lint and kept the problem that the lint looks for. The
  new sentences call such a change a false claim.

- "A person answers for what carries their name". The old text:

  > A person answers for what carries their name. Agents write most of the code and the text. The
  > person who merges a change answers for its result and for every consequence of every line in it.
  > Evidence is how the person knows the result; the lines remain the person's. A contributor's pull
  > request stays the contributor's.

  Reason: RFD 14 and RFD 48 recorded determinations that a coordinator agent made for the
  maintainer. RFD 1 does not allow that. The new sentences say what an agent can decide.

- "Less code". The old text:

  > Less code. Less code has fewer defects and costs the reader less. A shared helper comes before
  > a second copy, and a deletion is a result.

  Reason: "Less code" was read as fewer lines, and "a second copy" had no test. Code that moved to
  another crate was counted as a deletion. The new text gives the test of one concept and the
  condition of a deletion.

- "Simplicity that can grow". The old text:

  > Simplicity that can grow. The design is the simplest one that works today, shaped so that the
  > scalable version is a change to it and not a replacement. A design that is modular and easy to
  > change is already correct.

  Reason: "A design that is modular and easy to change is already correct" let a cut of crates
  count as a correct design. "Works" is replaced by "is correct", because a design can work and
  break a requirement.

- "Simple where people build, complex where they swap". The old text:

  > Simple where people build, complex where they swap. Some parts of mcrs are taken whole or
  > replaced whole. A developer uses the vanilla world generator or writes another one, and nobody
  > reaches inside it, so its graph optimiser can be as intricate as the speed requires. Other
  > parts are material that people build with. Entity physics is touched by every minigame and
  > every custom mechanic that somebody invents, and there each extra concept is a cost that every
  > one of those developers pays. Such a part stays simple even when a more complicated version
  > would be faster. The light engine, the protocol and NBT codecs and the Anvil reader are of the
  > first kind. Items and inventories, block simulation, commands and player events are of the
  > second.

  Reason: The world generator was cut into crates by the count, although no user takes a part of
  it. The new sentences make such a part one capability.

- "One way to do one thing". The old text:

  > One way to do one thing. A second mechanism beside a first one needs a second consumer and a
  > measurement. A migration ends with the old path deleted.

  Reason: A test was counted as a second consumer, and a migration ended with a re-export of the
  old path. The new text says what a user is and what ends a migration.

- "Code that reads without help". The old text:

  > Code that reads without help. Code has no comments, because a comment lets a poor design stay.
  > An API is obvious to a person who has not read the rest of the code. Text is plain and short.

  Reason: No text said where a reason goes when the code cannot show it. The ban on comments
  stays. The new text gives each kind of reason a place that a search from the code finds, and
  adopts the Rust style by reference.

- "The maintainer's attention". The old text:

  > The maintainer's attention. It is the scarcest resource of the project. An agent finds out by
  > itself what can be found out, and brings a decision as options with a recommendation.

  Reason: Cuts by count saved a finding in one crate and gave the cost to each reader of the
  workspace. The new sentences count that cost.

- The sentence on conflicts. The old text:

  > When these conflict, correctness comes first, then clarity, then speed of delivery.

  Reason: The old sentence ranked the values, but no rule of layout. A count could thus take the
  force of a principle, or an agent could set it aside by its own decision. The new sentences give
  one path, and the maintainer decides.

The clean room, the redesign on an ECS, the scale target, determinism and the compatibility
policy of "Vanilla by default" do not change. The other paragraphs also stay.
