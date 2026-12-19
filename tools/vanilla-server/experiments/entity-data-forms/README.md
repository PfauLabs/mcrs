# entity-data-forms

Runs a vanilla server in creative mode with online mode off. A vanilla client joins through the
frame tee of `tools/mcrs_minecraft_client_recorder`, runs `input.txt`, and the console lines of
`commands.txt` run on the server.

## Usage

    MINECRAFT_EULA=true run.sh OUT_DIR

- `MINECRAFT_EULA=true` is required. The script stops without it.
- `OUT_DIR`: the output directory. The server runs in `OUT_DIR/server`. The script writes
  `session.cap`, `tee.out`, `client.out` and `server.log` to `OUT_DIR`.

## Environment

- `VANILLA_RELEASE`: the release that the server runs. The script reads it through
  `tools/vanilla-server/run.sh fetch`. When it is unset, the release is `26.4`, the release in
  `crates/data/registry/mcrs_minecraft_client_jar/src/release.json`.
