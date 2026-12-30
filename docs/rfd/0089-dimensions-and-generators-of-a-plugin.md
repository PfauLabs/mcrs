# RFD 89: Dimensions and generators of a plugin

- Authors: andreypfau
- State: committed
- Labels: engine, worldgen, plugin, persistence, architecture

This RFD gives a plugin one way to make, open and close a dimension, at the start and while the
server runs. It also lets a plugin add its own type of chunk generator beside the vanilla types.
Read it before you add a way to open a dimension, a generator type, or a file that describes a
dimension.

It answers [issue 1444](https://github.com/PfauLabs/mcrs/issues/1444).

## Terms

- **Dimension**: one world of blocks and entities, with a key. The API never calls it a "world".
- **World**: the whole save, with one seed and many dimensions.
- **Generator type**: the id in the field `type` of a generator, such as `minecraft:noise`.
- **Recipe**: the facts that decide the terrain of a dimension. They are the dimension type, the
  generator, the seed and the structure option. A recipe does not change after the dimension is made.
- **Plan**: the tables that a generator computes from its recipe before the first column.
- **Start list**: the dimensions that the server opens at its start.

## Problem

A server wants vanilla terrain in one dimension and the terrain of a plugin in another. The engine can
run such a generator today, because `claim_generation` accepts each plugin. But a world preset or a
dimension file cannot name it. Its author must write `minecraft:debug` and has no place for settings.

The same author also cannot make a dimension while the server runs. A request to open a dimension
holds a key and a dimension type, but no generator. Thus the new dimension has only air.

Both defects have one cause. The execution of a generator is open, but its selection and its
description are closed:

- The enum `ChunkGenerator` has three variants, and a static registry of three names selects them.
- The generators are a table that is indexed by the start list.
- The vanilla plugins build their plans one time, for the start list only.

A new variant alone removes the first symptom. The dimension of a running server stays impossible,
and each plugin must build its own path for it.

## What is known

These facts were read in this repository at commit `e97957f146`. No code was run.

- `DimensionWorldgen::build` already builds the plan of one dimension. `TerrainTables` and
  `BlockSupport` do not depend on a dimension. `TerrainTables` also needs the heightmap predicates.
- A dimension opens in three phases: collect, build and land (RFD 79). The build runs on the
  compute pool.
- A new world writes its generators to the save before any plan exists. Thus bad settings of a flat
  dimension get into the save, and the next start fails again.
- A command runs in the world of a dimension, not on the host.
- A plugin can declare a new registry. It cannot add an entry to a static registry.
- The local server of the client builds its own registries, so it does not know the types of a plugin.

These facts were read in the sources, documents and trackers of other platforms. They were not
reproduced.

- **Sponge** separates the recipe of a world from its live state. An older version had one template
  for both. Users could not edit the state, and that template was
  [removed](https://github.com/SpongePowered/SpongeAPI/pull/2582). It is not proven that one caused
  the other.
- **Sponge** accepted a seed for each world, but the generation used the seed of the overworld
  ([issue 4315](https://github.com/SpongePowered/Sponge/issues/4315)). A deleted world also returns
  after a restart ([pull request 4342](https://github.com/SpongePowered/Sponge/pull/4342)).
- **Paper** makes a world with one call and picks the folder. It ignores the arguments with no
  message when the world exists. It does not save which plugin generated the world. When that plugin
  is absent, a world of the server configuration continues with vanilla terrain.
- **Paper** builds a world on the main thread. A maintainer
  [refused](https://github.com/PaperMC/Paper/issues/2270) an asynchronous form. The search for a
  spawn took most of the time, from about 1 s to 20 ms
  ([pull request 13407](https://github.com/PaperMC/Paper/pull/13407)).
- **Fabric** lets a mod register a generator type by id, and data then names it. It has no API for a
  dimension of a running server. When a type is absent, it logs the dimension and drops it, and the
  rest loads ([pull request 2856](https://github.com/FabricMC/fabric-api/pull/2856)).
- **Fantasy**, a library for Fabric, opens dimensions on a running server. The caller must give the
  settings again after each restart
  ([issue 33](https://github.com/NucleoidMC/fantasy/issues/33)).

The cost of a noise plan was measured at commit `e97957f146`. A temporary program, which is not in the
repository, called the build functions 10 times for the preset `minecraft:normal`. It used the
profile `profiling` with the JIT on an Apple M4 Max. The machine was busy, so the CPU time is more reliable than
the wall time. The table shows medians for one more plan with a new seed, structures on, and shared
structure tables that hold only the structures of that dimension.

| Dimension | CPU time | Wall time | Live heap |
|---|---|---|---|
| overworld | 494 ms | 175 ms | 15.5 MiB |
| the nether | 40 ms | 44 ms | 2.5 MiB |
| the end | 40 ms | 46 ms | 2.2 MiB |

- The search for the rings of strongholds takes about 400 ms of the CPU time of the overworld.
- The structure tables of the three dimensions take 203 ms of CPU time and 14.4 MiB. They do not depend
  on the seed. A separate table for each overworld adds 154 ms and 11.2 MiB.
- With one table for the three dimensions, as today, a plan of the nether or the end takes about 5.2 MiB.
  A plan compiles each element of the table, also the elements that it cannot place.
- `WorldTables` takes 3.6 ms for the three dimensions, and no plan keeps it.

## Determination

The maintainer decided these points on 2026-12-26:

1. **One API serves the start and the running server.** Its subject is a dimension, not a world.
2. **The call is flat.** It has no nested entry, and it has no lifetime of the kind "kept" or
   "temporary". The engine picks the folder, a parameter can name another one, and a flag controls
   the periodic save.
3. **The order of inspiration is Sponge, Paper, Fabric, NeoForge.** The data and its meaning stay
   those of the game.
4. **A dimension that a plugin made does not open at the next start by default.** This is the
   behaviour of Paper. The flag `open_at_start` changes it.
5. **An absent generator type closes one dimension, not the server.** Section "Failures" gives the
   rule.

6. **A player whose last dimension is closed joins at the world spawn.** A point before the join, where a
   plugin can open the dimension first, can come later. It does not change this API.
7. **The design in the sections that follow is accepted.** An agent proposed it. Three designs were made
   independently, and each was then argued against the other two.

## The call

```rust
fn island(mut dimensions: Dimensions) {
    dimensions
        .open_or_create(key, DimensionTemplate::new(SkyIsland { radius: 12 }))
        .observe(enter_island);
}

dimensions.create(key, DimensionTemplate {
    seed: Some(WorldSeed(42)),
    structures: Some(StructureGeneration::Off),
    storage: DimensionStorage::Memory,
    ..DimensionTemplate::new(SkyIsland { radius: 12 })
});
```

`Dimensions` is a system parameter. It holds no state and only queues plain data. It works in a system
of the host and in a system of a dimension. An order from a dimension crosses in a field of
`DimOutput`, and its answer returns in a field of `DimInput`.

| Call | Result | Refuses |
|---|---|---|
| `create(key, template)` | a new dimension is open | a key that is open or saved |
| `open(key)` | the saved dimension is open | a key with no recipe; an evicted dimension |
| `open_or_create(key, template)` | the dimension is open | another storage than that of the open or saved dimension; an evicted dimension |
| `save(key)` | the changes are on the disk | a dimension that is not open or has no write right |
| `evict(key)` | no player is inside, and no player can enter | a dimension that is not open; the dimension of the world spawn; a server with no world spawn (`NoWorldSpawn`) |
| `close(key)` | the dimension is saved and closed | a dimension that is not open; players inside; the dimension of the world spawn |
| `delete(key)` | the dimension is closed and its files are gone | players inside; the dimension of the world spawn; a key with no `dimension.dat`; a data folder that holds a different dimension; a read-only world |

`open` and `open_or_create` succeed when the dimension is already open. Thus two visitors of one
island need no special code. For an open dimension, `open_or_create` compares the storage only. It does
not compare the recipes.

The host has one ordered list of calls for all dimensions. A call of the host joins the list at the end
of the frame. A call of a dimension joins it when the host takes the output of that dimension.
Dimensions tick in parallel, so the host sorts the calls that arrive together by the key of the calling
dimension, and then by the order of the calls. Thus the result does not depend on the threads. When the
calling dimension closes before the answer, the answer is dropped.

A call starts only when no earlier call for its key is left. Calls for different keys run at the same
time. When two calls ask for one folder, the call that started first gets it. A call that waits behind
its own key has not started, so it does not hold a folder back from a later call. When a dimension on
the folder still closes, the opening waits for the end of its flush. The other calls continue.

When the server saves for the last time, it settles the whole list before it releases the world lock.
From then on, no call starts. A call that waits, or that only reads, gets the error `ServerStops` and
changes nothing. When a call already writes files, the server waits for the end of the write. A finished
change of a live setting gets its usual answer. `save` and `close` get the result of the last save.

An opening that has not started its files writes none of them. When an opening already writes its files,
the dimension does not open, and its files stay in the save. The folder is released before the answer. A
`delete` that has only removed its entry from the start list does not continue. The files of its
dimension stay.

`ServerStops` states if the call changed the files of the dimension: `Unchanged` or `Written`. When the
write failed, the answer is the error of the write.

`evict` closes the door first: a player who travels or joins to the dimension goes to the world spawn. Then
the dimension orders a `DepartureRequest` for each of its players. The door stays closed until the
dimension closes. `open` and `open_or_create` answer the error `Evicted` until then. Thus no player can
enter between `evict` and `close`. `close` with no `evict` counts a player who arrives as a player inside.

`set_autosave(key, ..)` and `set_open_at_start(key, ..)` change the two live settings later.
`set_autosave` needs an open dimension. `set_open_at_start` also accepts a closed dimension that has a
`dimension.dat`. It refuses a dimension of a pack, of the server list or of `world_gen_settings.dat`
(`NoFileToOpenAtStart`), and a world with no write right.

The field `dimensions` of `DimensionWorldsPlugin` gives the list of the server plugin as
`DimensionTemplate` values. Each dimension of this list opens at the start, with the autosave setting of
its template. The list refuses a storage other than `World`, and a template that states a seed.

`template(preset, dimension)` gives the template of a dimension of a world preset. A plugin changes a
field of it, for example the seed, and passes it to `create`.

### The template

| Field | Default | Part of the recipe |
|---|---|---|
| `dimension_type` | `minecraft:overworld` | yes |
| `generator` | the argument of `new` | yes |
| `seed` | `None`: the seed of the world | yes |
| `structures` | `None`: the option of the world | yes |
| `storage` | `World` | no |
| `autosave` | on | no |
| `open_at_start` | off | no |

The author sees one flat value. The engine divides it into the recipe, the storage and the live
state. The host replaces `None` in the recipe with the value of the world and saves the result.

The seed of the recipe becomes the `WorldSeed` of the dimension. Each system in the dimension then reads the
same seed as the generator. Today the host copies its own seed into each dimension.

`autosave` and `open_at_start` are not in the recipe. Thus `open_or_create` also applies them to a saved
dimension. `open` starts with `autosave` on.

### The answer

Each call makes a request entity. The author can add components and an observer to it. The engine
triggers `DimensionAnswer { request, key, result }` on it, and then despawns it. The successful
results are `Created`, `Loaded`, `LoadedOther(field)`, `AlreadyOpen` and `Done`. An error is a typed
`DimensionError`. The engine also logs each error.

### A saved recipe wins

An author changes `radius` from 12 to 16. The old islands open with 12, and the new islands get 16.
A new recipe beside old columns would make a seam in the terrain. The answer is `LoadedOther` and
names the first field that differs. The engine writes one log line for each generator type and
start. The row of the generator type reads both settings into its type and writes them again before the
comparison. Thus the format of the file and a new field with a default make no difference.

To move an old island to the new recipe, the plugin deletes it and creates it again.

### An open dimension is an entity

The host entity of an open dimension shows its key, its recipe and its autosave setting. A plugin
queries it to list the open dimensions. A plugin does not spawn or despawn it. A call asks, and a
component states what is true.

## Storage

| Value | Reads from | Writes to |
|---|---|---|
| `World` | the folder of the key in the save | the same folder |
| `Folder(path)` | the folder that the plugin names | the same folder |
| `ReadOnly(path)` | the folder that the plugin names | memory only |
| `Memory` | nothing | memory only |

These values select the `Backing` of RFD 80. Many keys can use one `ReadOnly` folder, so many arenas
can use one map.

A path names the folder of one dimension, which holds `region`. The lock is a `session.lock` in that
folder. `Folder` makes the file and takes the exclusive lock, so two keys cannot write to one folder.
`ReadOnly` takes the shared lock, or logs a warning when the file does not exist (SAVE-LOCK-003). A path
inside the save of the server is an error, because the save already has a lock and an owner. When the path is
inside another save, the engine also takes the lock of that save, of the same kind. The game and each
server lock a save at its root, so the lock of the folder alone would not stop them.

The host holds one lock for each such save, and all its dimensions from that save use it. It releases the lock
after the last of them has closed and saved. `Folder` and `ReadOnly` dimensions of one save at the same time
are an error.

The template states the generator for the columns that a named folder does not have. A named folder needs no
recipe file.

`autosave` off stops only the periodic save. A close and a stop still save, as on Paper. To discard
the changes is a storage value and not a flag.

`Memory` and `ReadOnly` write no file, so `open_at_start` with them is an error. When their key has a
saved recipe, `create` and `open_or_create` answer an error. A silent open of the saved dimension
would write changes that the author wanted to discard. Each other difference between the saved storage and
the storage of the template is the same error, and it names both.

A dimension key can contain `/`, so the folder of `a:island/cave` is inside the folder of `a:island`. Thus
`delete` moves only the folders `region`, `entities`, `poi` and `data`, never the folder of the key.
`create` refuses a key with one of these four names as a part of its path.

`delete` first removes the key from the start list. Then it moves the columns into a folder for deleted
data in the save, and it moves the recipe last. A crash thus leaves a recipe, and a second `delete`
works. Each delete uses a new name in the folder for deleted data, and the next start empties that
folder. `delete` never removes a folder that a plugin named.

In a world with no write right, `World` keeps its changes in memory, and no recipe is written. `Folder`,
`save`, `delete` and `open_at_start` are errors there.

### Files

| File | Content | Written |
|---|---|---|
| `data/minecraft/world_gen_settings.dat` | the dimensions of the preset, as in the game | once, for a new world |
| `dimensions/<namespace>/<path>/data/mcrs/dimension.dat` | the recipe of a created dimension, and the path of `Folder` | once, after a good build |
| `data/mcrs/start_dimensions.dat` | the keys that open at the start, each with its autosave setting | when the list changes |

The start reads the list and the recipe of each listed dimension. A closed dimension that is not
listed costs nothing, so a thousand closed islands cost nothing. The world spawn falls back to the
overworld when its dimension is not in the start list. A start list with no overworld, as in a lobby server,
uses its first dimension.

The recipe of a key comes from the first source that has it:

1. `dimension.dat` of a created dimension;
2. a dimension file of a pack;
3. the list that the server plugin gives;
4. `world_gen_settings.dat`.

The order of 2 to 4 is that of today, and the order of 2 and 4 is the rule DIM-GEN-002. A pack
can later add the key of a created dimension. The saved recipe then wins, because its columns exist, and
the log names the conflict. `create` refuses a key of the sources 2 to 4. `delete` works for each key that has a `dimension.dat`, also when a pack names it.

With `World`, a folder with columns and no recipe gives the error `ColumnsWithoutRecipe`, because nothing
says what made them.

## The generator type

A pack, a preset and a save name the type of a plugin in the same place as a vanilla type:

```json
{ "type": "minecraft:overworld",
  "generator": { "type": "plots:grid", "plot_size": 42, "road": "minecraft:stone" } }
```

The settings type of the plugin is the generator. It needs no Bevy, so a tool can run it.

```rust
#[derive(Serialize, Deserialize)]
struct PlotGrid { plot_size: u8, road: ResourceLocationBuf }

impl GeneratorSettings for PlotGrid {
    const TYPE: ResourceLocation<'static> = rl!("plots:grid");
}

impl ColumnGenerator for PlotGrid {
    type Plan = PlotPlan;
    type Error = UnknownName;

    fn plan(&self, inputs: &PlanInputs<'_>) -> Result<PlotPlan, UnknownName>;
    fn column(plan: &PlotPlan, at: ColumnPos, out: &mut ColumnDraft);
}

app.add_generator::<PlotGrid>();
```

- `GeneratorSettings` holds `TYPE` and requires `Serialize` and `DeserializeOwned`. `ColumnGenerator`
  has it as a supertrait and holds `Plan`, `Error`, `plan`, `spawn` and `column`.
- `DimensionTemplate::new` takes a `GeneratorSettings`, and `DimensionTemplate::from_generator` takes a
  `ChunkGenerator`. Settings that do not serialize give an error in the answer. A template needs only the
  type name and the serialized settings. Thus the engine does not link a world generation crate.
- `plan` runs once for each open, on the compute pool. It receives the seed, the height of the dimension,
  the blocks, the heightmap predicates and the registries. It turns names into ids and returns a typed
  error.
- `spawn` runs after the plan. It returns `GeneratorSpawn`: the start column of the search and the spawn
  height. The default body returns the column `0 0` and the height 64. The engine calls it on the main
  thread for the dimension of the world spawn at a first start, for the column and the height. It also
  calls it in the build of each dimension whose type has a ceiling, for the height.
- `column` runs on the pool for each column. The engine lends the `ColumnDraft` and uses it again. A
  write outside the column makes the column fail, and the log names its position. A generator whose
  columns are all equal makes one column in `plan` and copies it. A column that has a copy and a write
  fails.

`column` sees only its own column. A generator that needs neighbours or its own scheduler uses the lower
door, `add_generator_type`. It takes a row of `fn` pointers for one type id: read the settings, build
the plan, give the spawn, attach the state. The noise generator uses this door, and `add_generator` fills the same row. Both
doors end in one table, so the engine has one path for vanilla and for plugins.

`add_generator_type` also adds the plugin that routes the column requests and delivers the columns.
Thus no host adds a plugin for generation. No dimension has its own asset server. A generator reads
files through the asset server of the host, and the noise plugin keeps a clone of it in its tables.
`PlanInputs` gives no asset server.

The columns of a generator of `add_generator` are generated in the order of the requests. Each dimension
runs at most two tasks for each thread of the pool. A task stops after it has used 4 ms, but it always
makes at least one column. No column has a priority by distance to a player. The maintainer accepted
this.

The table needs no erased type. `add_generator::<G>` compiles the functions and the systems for `G`. Its
build function makes the plan of `G` in the background. When the dimension lands, the plan moves to the host
entity of the dimension, beside `ColumnRequests` and `ColumnAnswers`. The systems of `G` read it there. An error
of a plugin is an open set, so the engine keeps the type id and the text of it.

`ChunkGenerator` keeps the typed variants `Noise`, `Flat` and `Debug`. It gets one open variant, with
a type id and a `DataValue` (RFD 78). The engine selects a row by the id and never matches a
variant. The `read` of the row is the typed reader that the codec rule demands. The `Flat` variant
holds typed `FlatSettings`, so a preset or a save with an unknown block fails when it loads. An unknown
biome becomes plains, with an error in the log. Two rows with one id
stop the start in `Plugin::finish`. An unknown type in the namespace `minecraft` stays a load error.

A known consequence: the vanilla game cannot open a save whose `world_gen_settings.dat` names the type
of a plugin. A created dimension is not in that file, so it does not cause this.

The engine looks for a row only when a dimension opens. Thus a server without the noise plugin still loads
the presets that name `minecraft:noise`. No plugin generates `minecraft:debug` today, so it has no row.
A dimension that names it is a dimension with an absent type.

## One path to an open dimension

The start list and each call go through the same steps:

1. **Resolve.** The host finds the recipe. The read of a file runs on the I/O pool.
2. **Collect.** The host takes what the build needs.
3. **Build.** The pool makes the plan and the dimension.
4. **Write.** A successful build of a created dimension writes its recipe. Bad settings thus leave no file.
5. **Land.** The dimension joins the server, and the row attaches the generator. The world spawn
   dimension is decided over the start list only.
6. **Answer.** The answer goes to the world of the call.

A first start has two steps more, because it chooses the world spawn (`persistence.md`, SAVE-NEW-004).
The resource `FirstStart` holds the current step on the host, and it is absent after the first start:

1. **`Opening`.** The dimensions of the start list build. Then the server writes
   `world_gen_settings.dat`, and the dimensions land.
2. **`Choosing`.** The `spawn` function of the generator gives a position or a start column. For a start
   column, the host sends `ChooseSpawn` to the dimension. The respawn plugin searches the columns there
   and answers with `SpawnChosen`. With no respawn plugin, the host takes the fallback position.
3. The host writes `level.dat` with the spawn, removes `FirstStart`, and lets the joins in.

No other file of the world state is written before these two. The dimension holds the columns that the
search generates in memory until then. Before this RFD, the writer of the world state and the reserve of
birth ticks could write earlier.

The simulation stands still while `FirstStart` exists: each dimension gets the pause of the game. The
columns still load and generate, because that work is outside the pause.

A stop during the first start leaves a folder that starts again. In the step `Opening`, the stop cancels
the openings and leaves only `session.lock`. In the step `Choosing`, it also leaves
`world_gen_settings.dat`. The next start then reads the same seed and chooses the same spawn. The client makes the two files of its
world before its local server starts. When the first start then fails, these files stay, and the next
start tries again.

These parts go away: `DimensionList`, `DimensionGenerators`, the maps of plans, `DimSpawnQueue` and
`DimDespawnQueue`, and the public claim. A dimension that nobody generates is no longer a silent
dimension of air. Air is a flat generator with no layer, and somebody wrote it. `TerrainTables` and
`BlockSupport` move to `Plugin::finish`, and so do the heightmap predicates that `TerrainTables` needs.

`StructuresPlugin` still makes the structure tables, and a server without it has no structures. It makes
them one time in `Plugin::finish`, for all structures of the registries, when the noise plugin is added. An error in one structure fails only a dimension
that can place it. A plan compiles only the elements that its biomes can place. Before this RFD, a plan compiled
each element of the table, and the table held the structures of the start list only. `WorldTables` is
cheap, so each build makes its own.

### Failures

| World | Dimension that fails | Result |
|---|---|---|
| at its first start | any of the start list | the server stops and writes nothing |
| existing | it holds the world spawn | the server stops |
| existing | any other, for each reason | it stays closed, and its files do not change |
| running | the dimension of a call | the call gets the error |

The reasons include an absent type, settings that a new version of the plugin refuses, and a damaged
recipe. A key of the start list with no recipe is also such a failure.

An operator who removes a plugin still gets a server that runs. The dimension returns with its plugin.
Nothing generates vanilla terrain beside the columns of the plugin. This differs from DIM-GEN-001,
where an unknown type stops the load. The specification records the difference.

A pack file that does not decode for another reason, such as a missing field, stays a load error.

## Crates

| Item | Crate | Layer |
|---|---|---|
| the open variant of `ChunkGenerator` | `mcrs_minecraft_world_preset` | 4, data |
| the file `dimension.dat` | the crate of the other world files | 4, data |
| `GeneratorSettings` | `mcrs_minecraft_world_preset` | 4, data |
| `ColumnGenerator`, `PlanInputs`, `ColumnDraft` | `mcrs_minecraft_worldgen_column`, new | 4, rules |
| `Dimensions`, `DimensionTemplate`, `DimensionStorage`, `DimensionAnswer` | `mcrs_minecraft_engine_dimensions` | 5 |
| `add_generator`, `add_generator_type` | `mcrs_minecraft_engine_generation` | 5 |
| `GeneratorType`, `GeneratorTypes` | `mcrs_minecraft_engine_dimensions` | 5 |

The flat generator implements `ColumnGenerator`, so the trait has a production user from its first
commit. The alias `Dimensions` of `mcrs_minecraft_world_preset` becomes `DimensionEntries`. The skeleton
commit can change this table.

## Use cases

| Case | State | How |
|---|---|---|
| Empty lobby | yes | a flat generator with no layer |
| Plot grid with settings | yes | `ColumnGenerator` |
| Terrain with an own scheduler | yes | `add_generator_type` |
| Pocket dimension | yes | `create`, with `Memory` when nothing stays |
| Vanilla beside a plugin | yes | one row for each type |
| Data pack only | yes | a dimension file, also with the type of a plugin |
| Terrain from a height map or a schematic | yes | the settings name the file, and the plan reads it and holds its data |
| An island for each player | yes | `open_or_create`, and `close` when it is empty |
| Arenas from one map | yes | `ReadOnly`; then `evict`, `close`, `create` |
| Resource dimension with a new seed | yes | `evict`, `close`, `delete`, `create` |
| A plugin is removed | yes | the dimension stays closed |
| A tool without Bevy | yes | the recipe and `ColumnGenerator` need no Bevy |
| Singleplayer | partly | the client decodes the type, but the plugin must also be in the local server |
| Vanilla terrain with own changes | partly | noise settings and features in a pack; no code after a vanilla column |
| Pregeneration | partly | the dimension opens; a request for columns is a different API |

## Options

- **A custom variant with raw settings, and nothing more** (option 1 of the issue). Nobody checks the
  settings, and a running server still cannot make such a dimension. Rejected as the whole answer; the
  variant is a part of this design.
- **A set of overrides on the host** (option 2 of the issue). The generator is then not in the data. When
  the plugin is absent, vanilla terrain grows beside its columns, as on Paper. Rejected.
- **A lifetime `Kept` or `Temporary`.** It mixes the storage, the periodic save and the reopen.
  Rejected by the maintainer.
- **A nested entry in the call**, or the chain of option, archetype and archetype type of Sponge. The
  separation is right, but the author pays for it in each call. The engine makes it inside. Rejected by
  the maintainer.
- **A public spawn and despawn of the dimension entity.** A command runs in a dimension world. A spawn
  there makes an entity that nobody reads. Rejected.
- **`create` that also opens an equal recipe and refuses a different one.** Each change of a default setting
  then locks each old island. Rejected.
- **Arguments that are ignored in silence.** This is the behaviour of Paper. Rejected; `LoadedOther`
  reports the difference.
- **Held data for each generator type, vanilla too.** A wrong biome in a preset is then not a load
  error, and each reader must decode again. Rejected.
- **A second trait for shared tables.** Each author pays for a cost that nobody has measured. Rejected.
- **Five kinds of save behaviour, as on Sponge.** Two independent facts, the place and the periodic save,
  give each useful combination. Rejected.
- **An autosave flag that also discards changes at the stop.** One flag then loses a build. Rejected.
- **Methods that switch each vanilla stage on and off**, as on Paper. They bind a plugin to the stages of the
  noise generator. Rejected.
- **Open again by default.** One forgotten flag opens each island at the next start. RFD 79 measured
  4152 MiB for 1000 open dimensions. Rejected by the maintainer.
- **A flag in the folder of each dimension.** The start must then read each folder. Rejected.

## Not in this RFD

- **A spawn for each dimension.** A plugin gives the position when it moves a player.
- **A dimension type at run time.** The client gets the dimension types at its login.
- **A copy or a move of a dimension.** No case needs it.
- **A public way for the host to move a player.** `EntityTeleportRequest` works inside a dimension only.
- **`/locate` for the generator of a plugin.** Only the noise generator fills the seed map.

## Changes to other documents

- **RFD 43:** this RFD answers open question 3. It replaces the rule that an unclaimed dimension is air.
- **RFD 79:** this RFD replaces the proposed messages of step 5. The plugin still decides when a
  dimension closes. The event for a dimension with no player stays in RFD 79.
- **RFD 80:** its condition "one process must open several maps" is met. The source and the write
  right can now belong to one dimension.
- **`dimension-generator.md`:** the open types, the difference from DIM-GEN-001, and the two new sources of
  a recipe: `dimension.dat` and the list of the server plugin.
- **`persistence.md`:** the two new files, the locks of a named folder, and the moment of the first write in
  SAVE-NEW-003. SAVE-NEW-004 states the choice of the first world spawn.
- **RFD 84:** this RFD removes `DimensionAssetsPlugin`.

## Objections

A second agent read the first text and looked for errors. These were its strongest objections.

1. **`delete` removes nested dimensions.** Correct. `delete` now moves only four named folders.
2. **The arena map is a folder with columns and no recipe.** Correct. The error now applies to `World` only, and
   the text defines the path and its lock.
3. **A failed first start leaves `level.dat` alone, and no later start works.** Correct. Both files now
   wait for the builds.
4. **A check of each `minecraft` type refuses the shipped debug preset.** Correct. The check now occurs when
   a dimension opens.
5. **The seed reaches the plan only, as on Sponge.** Correct. It is now the seed of the whole dimension.
6. **A comparison of held data gives false differences.** Correct. The row now normalizes both values.
7. **A pack can change the generator of a created dimension.** Correct. The saved recipe now comes first.
8. **A player can enter between `evict` and `close`.** Correct. `evict` now closes the door.
9. **The order of calls from two dimensions is undefined.** Correct. The host now sorts them.
10. **`autosave` is lost after a close.** It stands. The caller states it at each open, and the start list
    keeps it for a restart.

A second pass read the changed text. It found these points, and the text now answers each of them:

- the lock of a folder inside another save;
- the home of the plan;
- an `open` between `evict` and `close`;
- the other writers of the first start;
- the owner of the structure tables;
- a different storage for a saved key.

## Open questions

None. `Plugin::finish` of `StructuresPlugin` makes the structure tables. Their size for all structures of
the registries is not measured.

## What would reopen this

- A server must hold hundreds of open dimensions with overworld terrain. At 15.5 MiB for each plan, 1000 of
  them need about 15 GiB. Plans of different seeds must then share their parts without a seed.
- Several plugins need the columns next to their own. Then `column` is too small.
- A plugin needs its own blocks after a vanilla column, and features in a pack cannot give them.
- Operators do not see that a dimension stayed closed. Then the log line is not enough.
- A measurement shows a slow generator whose columns near a player arrive too late. Then the order of the
  columns needs a priority by distance.
