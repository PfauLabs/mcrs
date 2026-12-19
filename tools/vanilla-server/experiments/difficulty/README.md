# Difficulty

The experiment of `docs/spec/difficulty.md`:

    MINECRAFT_EULA=true run.sh OUT

The script starts the 26.4 server three times with the scripted clients of
`../translation-776/bot.py`.

1. A new world with no `difficulty` line in `server.properties`. `Obs` is not an operator. It
   sends `change_difficulty` (hard) and `lock_difficulty` (false), through `actions-obs.txt`.
   The operator `Bot` sends, through `actions-bot.txt`: `change_difficulty` (normal),
   `lock_difficulty` (true), `change_difficulty` (hard), `lock_difficulty` (false) and
   `lock_difficulty` (true). The console runs `difficulty` with and without a value, and
   stores the results in a score.
2. The same world again, with the same settings. The console runs `difficulty`.
3. A new world with `difficulty=peaceful` and `hardcore=true`. The console runs `difficulty`,
   `difficulty easy` and `difficulty` again.

The logs are `OUT/server/server-<n>.log`. The packets are in `OUT/obs-1.cap` and
`OUT/bot-<n>.cap`. List them with
`../translation-776/decode.py 778 assets/mcrs/protocol_translation/778/packets.json <cap> list`.
