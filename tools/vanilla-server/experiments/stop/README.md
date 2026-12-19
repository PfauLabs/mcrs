# Stop

The experiment of `docs/spec/command-stop.md`. Run it from this directory:

    MINECRAFT_EULA=true ./run.sh OUT console
    MINECRAFT_EULA=true ./run.sh OUT player

The script starts the 26.4 server with the scripted clients `Obs` and `Bot` of
`../translation-776/bot.py`. `Bot` becomes an operator. The console puts a gold block at
`5 -60 5` and moves `Bot` to `5 -59 7`. Then the console (`console`) or `Bot` (`player`, through
`actions-stop.txt`) runs `stop`.

The script then starts the server again on the same world. `Bot` joins, and the console reads
the position of `Bot` and tests the gold block. The logs are `OUT/server/server-1.log` and
`OUT/server/server-2.log`. The packets of the clients are in `OUT/*.cap`.
