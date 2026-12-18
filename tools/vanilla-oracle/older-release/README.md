# older-release

Runs a golden of this oracle against an older release. The release is 26.1.2, 26.2 or 26.3.

## Usage

    older-release/run.sh RELEASE GOLDEN INPUT OUT_DIR

- `RELEASE`: the older release, `26.1.2`, `26.2` or `26.3`. The script needs `RELEASE.patch` in
  this directory.
- `GOLDEN`: the golden to run.
- `INPUT`: the input file of the golden.
- `OUT_DIR`: the output directory. The script creates it when it is missing.

## What the script does

The script copies the oracle to a temporary project under `$TMPDIR`. It keeps the codec goldens
`CodecGoldens`, `ItemGoldens` and `NbtGoldens`, and it adds `BlockFacts.java` from this directory.
It then applies `RELEASE.patch` to the copy.

The patch sets the registry layer of the release. It records a row of `item_plain` that does not
decode as `failure`. It adds the golden `registry_bodies` and the golden `block_facts`.

## Input and output

- For `registry_bodies`, the input has one line `<registry> <key> <NBT as hex>` for each body. The
  output tells for each line `ok` or the error of the decode. For release 26.1.2, `ok` is followed
  by the body that the release encodes again from the decoded value.
- For `block_facts`, the input has one block state on each line. A line can end with
  ` @x,y,z`, the block position of the state. The default position is `(0, 0, 0)`. The output gives
  the hardness, the tool requirement, the friction, the speed factor, the jump factor, the
  collision boxes and the outline boxes in pixels of each state, relative to its block position.
- For `item_plain`, the input has the arrays `values`, `errors`, `decodes` and `decode_errors`.
  Each array must be present, also when it is empty. `cases-entity-data.json` has samples of
  `minecraft:entity_data` and `minecraft:bucket_entity_data` in the forms of both releases.
- `OUT_DIR` receives the file that `dumpGolden` writes for `INPUT`.

To compare two releases, compare their outputs row by row.
