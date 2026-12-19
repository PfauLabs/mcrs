# Difficulty

The experiments of `docs/spec/difficulty.md`. Run them from this directory.

## DIFF-E1

    MINECRAFT_EULA=true ./run.sh OUT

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
`python3 -I ../translation-776/decode.py 778 ../../../../assets/mcrs/protocol_translation/778/packets.json <cap> list`
from this directory.

## DIFF-E2

    MINECRAFT_EULA=true ./integrated.sh OUT

The script starts the 26.4 server with `difficulty=hard`, which makes the world `E2`, and stops
it. `level.py` turns the commands of the world on and prints the difficulty of `level.dat`. The
script copies the world to the saves of the vanilla client `Owner` of `tools/vanilla-client`.
The client opens the world two times with its integrated server:

1. `integrated-1.txt`: `difficulty`, `difficulty normal`, `difficulty`, then the client closes
   the world.
2. `integrated-2.txt`: `difficulty`, then the client closes the world.

After each session, the script prints the chat lines of the client and the difficulty of
`level.dat`. The client logs are `OUT/client-<n>.log`.
