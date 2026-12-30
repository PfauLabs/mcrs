# RFD 74: The command API of a plugin

- Authors: andreypfau
- State: published
- Labels: engine, commands, library

This RFD states how a plugin declares a command, reads its arguments, suggests values, adds an
argument type and uses data that loads later. Read it before you write a command or change the
command crates. It answers issue #1509.

The maintainer decided these points:

- the typed form, with its helper traits and its tuple macro;
- a wrong command tree stops the start of the server;
- argument types of a plugin and data that comes later are part of the first version;
- a handler can wait for a load, as a suggestion source can;
- the example plugin is the production user that RFD 51 asks for `CustomArgument` and `Load`;
- the change is one pull request, and the old form goes in it.

The other choices are proposals of the author.

## Terms

- **Path**: the arguments from the root of a command to a node.
- **Handler**: a system that runs for a complete command line.
- **Source**: a system that suggests values for one argument.
- **Native type**: the vanilla argument type that the client uses for an argument.
- **Pass**: the part of a line from the root of the tree to the next redirect to the root.

## Problem

A server answers a suggestion request from the static tree and from one closed set of argument
types. A plugin that completes warps, homes or profiles has two ways, and both are poor. It can
write each value as a literal, which goes to each player and is old at once. Or it can replace the
full command set of the server.

The handler has a second problem. It reads an argument through a handle. A handle of another branch
or of another command has the correct type, and the read fails only when a player runs that line.

## What is known

| Fact | How it is known |
|---|---|
| The argument enum and the lookup belong to the command set, and one set serves the server. A separate plugin can add neither a type nor a source. | read in the code at `cdbf28ffcf` |
| The kernel asks each child for its suggestions during the walk. A source that is a system needs the world, so the walk and the call of the source are two steps. | read in the code |
| With handles, an option loop below an argument breaks a valid line: `x bob h` runs and `x bob opt 1 h` fails, because the read looks only at the stage of the call. | run of a prototype |
| In a source, such a failed read looks the same as "no filter", so the list can hold the homes of all players. | run of a prototype |
| Values that borrow from the line work with the real entity selectors, block predicates and loot values. | run on a copy of the repository |
| A handler that decides on a kept value can pay twice: a balance of -60. | run of a prototype |
| A wait tick has no parse, no run of a source and no list of players. | counters of a prototype, 100 ticks |
| An example with 105 commands builds in 6.2 s, and one with a single command in 1.2 s. | one measurement on a machine with load |

The prototypes use stubs for the world, the players and the network. No vanilla handler and no real
client was part of them.

## Proposal

### One rule

A node knows the values of its path. A closure at the node makes the input of a system from them.
The engine reads the values, ends the borrow of the world and runs the system. Handlers, modifiers
and sources follow this rule.

```rust
app.add_command("home", |mut home| {
    home.arg("player", PlayerNameArgument::Online)
        .arg("home", StringArgument::Phrase)
        .suggests_with(homes, |(owner,), _| owner)
        .runs_with(go_home, |(owner, home), _| Home { owner, home });
    home.alias("h");
});
```

`homes` names no path. Another command can use it with the owner in another place. The path is a
type only at the registration, so no function signature contains it.

A second `add_command` with the same name extends the tree, in any order of the plugins.

Each registration makes its own instance of the system. Two nodes that run the same function have two
instances, so a `Local` is not shared between the branches of a command. A `Local` can hold a scratch
buffer. State that the branches share is a resource. This rule comes from a fault: a counter in a
`Local` of `/summon` gave two entities one UUID in one tick.

The definitions of the systems and the command tree exist once for the server, and all dimensions
read them. A dimension makes the instance of a system when a source runs or asks it there for the
first time.

A handler gets `Call<T>`: the input, the invocation and the full command line.

### Which value counts

An argument can occur more than once on a line, as in `as red run as blue run`. A read gives the
last occurrence at or before the stage of the call, and it does not look past the start of the
pass. Thus an option of one `/shop` does not reach a second `/shop` on the same line.

### Suggestions

A source is a system with the parameter `Ask<T>`. It replaces the suggestions of the argument type
(CMD-SUG-004). It returns `Suggested::OfType` when it wants the suggestions of the type. The engine
filters by the typed prefix and adds quotes. The client gets `minecraft:ask_server` for the node.
Fixed strings go to the client with the tree, and no request follows.

### An argument type of a plugin

A plugin type is a native type that accepts less. The native type reads first, so the client and
the server agree on the end of the argument. The plugin type then gives a value or a refusal with a
position. Its fields can come from a file. Its `Param` reads live state and cannot write.

The graph holds an index. The value of the type is in a typed resource of the dimension, and the
component id of that resource is the identity of the type. No trait object and no `TypeId` is
necessary.

A plugin type must select its suggestions with the same methods that a node has. A type without that
choice does not compile.

### Data that comes later

`Loads<L>` is a system parameter that loads a value by a key. `loads.get(key)?` ends the run when
the value is not there. The engine polls the task and runs that system again when the load is over.
Equal keys share one load in a dimension.

- A source gets a value that is not older than `keep`. After 2 s, the reply holds what the other
  sources have, and the load continues for the next request.
- A handler gets only a value whose load started after its line. So a load costs a handler at least
  one tick. The part before the `?` runs again: a handler loads first and writes second.
- The later lines of a player wait for the earlier one, at most 64. A load ends after 30 s.
- A run that waits leaves nothing behind: its messages and its typed effects are dropped with one
  warning, and the next run writes them again. A write through `Commands` stays.
- A value is kept for at least 2 s, so that the request that waited can read it. A failed load also
  counts for 2 s, and after that the next request starts a new load.
- When a player changes the dimension, the open request gets an empty reply and each held line fails
  with a message. A line that `/execute in` sends to another dimension waits there and holds no other
  line. The lines of the console hold no other line. CMDP-EXEC-006 states these rules.
- The limits count real time and not ticks, so `/tick rate` does not change them.
- `CommandAnswer` stays for a handler that waits for the result of its own write.

The table is one for each dimension. This RFD adds no channel between dimensions (RFD 6). Two values
cross the existing boundary. A dimension with an open wait is not idle, so its loads end also without
a player there. When a load ends, the dimension asks for the list of the players of the other
dimensions (`DimOutput`), and the command continues in the next tick with that list.

### Errors

The compiler finds a value of a wrong type, a value that the node does not have, an optional value
used as present, a source that needs a later argument, and a redirect to another command. A path has
at most 12 values.

`finish` reports the other errors of the tree in one list, with file and line, and the server does
not start. Examples are two handlers on one node, a child below a greedy argument, and a `Param` that
can write.

The error replaces the rollback of the registrar: a command with a node that clashes no longer leaves
the rest of the server running.

Not found: two values of one type that change places in a closure, a typing error in a literal, and
a handler that writes before it loads.

### Crates

No crate is new. The sources of a node and the rule for occurrences are in the kernel crates. `Load`
and `Loads` are in `mcrs_minecraft_command_context`. The builder and `CustomArgument` are in
`mcrs_minecraft_command_effects`. The requests and lines that wait are in
`mcrs_minecraft_command_engine`. The client crates get no plugin type.

The registrar, `Call<B, C>`, `context.arg`, `context.opt`, `add_modifying_command`, `RunningCommand`
and the clock inside the time arguments go.

## Differences from the library of the game

`docs/spec/command-parser.md` and `docs/spec/commands-packet.md` state each one as a deviation: a
second handler on one node is an error, a pass starts at the root, a reply can wait, and a later line
of a player waits.

## Options

| Option | For | Against |
|---|---|---|
| Handles that a system reads, as before | the smallest migration | a read can fail although the node knows the answer; see the two runs above |
| Handles that select the values at the registration | no type of a path | a wrong handle is an error at the start and not at compile time. This is the way back if the vanilla commands do not fit |
| Commands as structs with a derive | the fewest lines | the hard trees need a second form; a node cannot get data of the host |
| Names, as in the library of the game | known to plugin authors | a wrong name fails when a player types |
| A change for sources only | small | it publishes a signature that the next step deletes |
| Owned values | no trait `Input` | six vanilla values need a second type, and a fork copies strings |
| A plugin type as an enum of the server binary | no table | each server writes the enum, and each command becomes generic |
| A plugin type with constant parameters | no table | a maximum from a file is not a constant |
| A source that runs in each tick until it is ready | no new type | work for each request and tick |
| A source that returns a task | short | each key press starts a load |
| A plugin that wakes a request by its id | no cost during the wait | a wake that a plugin forgets |

## What would reopen this

- `/time`, `/execute` or `/effect` needs a form that this text does not have, or gets clearly longer.
- The build of the vanilla command crates gets clearly slower.
- A line that waits and then goes to another dimension needs a new channel.
- Plugin authors ask for a derive again and again.

## Objections

A critique by a second agent found these points. The strongest ones that stay are:

- The design is much larger than issue #1509 needs. It stands. The maintainer chose the full version,
  because a small first version would publish an API that the next one deletes.
- A handler that waits runs its first part twice. In a run of the prototype, a message went out two
  times. The engine now drops the messages and the typed effects of the run that waits. A write
  through `Commands` stands as a rule for authors: load first, write second.
- Two traits have no user among the vanilla commands. The maintainer accepts the example plugin.
- The limits of 2 s and 30 s rest on no measurement. They are private to the engine, so a change of
  them breaks nobody.
- Two dimensions can hold different values for one key. It stands until a channel for data of the
  server exists.
