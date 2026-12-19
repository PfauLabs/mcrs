# Capture fixture

`778-empty-known-packs.cap` is a trimmed copy of a session of release 26.4 (protocol 778), in the
format of `tools/mcrs_minecraft_client_recorder/recordings/sessions/README.md`. The bot of
`tools/vanilla-server/experiments/translation-776/bot.py` recorded it on a vanilla server of the
same release, in offline mode, with no compression. The bot answers `select_known_packs` with an
empty list, so each `registry_data` entry has its data. It is the stream that a 26.2 client gets
through the chain, as the hop of 26.3 makes the server send full data.

The command is `MINECRAFT_EULA=true BOT_PORT=25820 BOT_SECONDS=25 VANILLA_CLIENT_NAME=e2e
tools/vanilla-server/experiments/translation-776/run.sh 26.4 COMMANDS OUT_DIR`, with the single line
`JOIN` in `COMMANDS`.

The trim keeps the order of the records and changes no byte of a record. It keeps each record of the
handshake, login and configuration states, except the `update_tags` of the configuration state. In
the play state it keeps the first 3 records of each packet and direction. The file has 123 records
and 243981 bytes.
