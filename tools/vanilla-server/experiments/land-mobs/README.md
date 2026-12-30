# land-mobs

The experiment TRK-E12 of `docs/spec/entity-tracking.md`: the spawn bundle and the head limits of the land
mobs of TRK-TYPE-006. The script of `../translation-776` runs it. A bot joins; no vanilla client runs.

    python3 -I commands.py >COMMANDS
    MINECRAFT_EULA=true BOT_PORT=25947 BOT_SECONDS=250 ../translation-776/run.sh 26.4 COMMANDS OUT
    python3 -I report.py ROOT OUT/session.cap... >record/land_mobs.json

Each type spawns one time with `summon <type> <pos> {}`. The first bundle of the type goes to the record.

Then the mobs stand in a room, and the server runs at 100 ticks per second. The bot moves every 0.35
seconds between two places above the mobs and a shaft below them. A mob that looks at the bot turns its
head by the head turn speed, and its pitch stops at the pitch limit. A mob that walks and looks at the bot
holds its head at the head yaw limit.

`record/land_mobs.json` has the bundles and the angles of two runs. The text at the start of `report.py`
describes the fields. The frog is the control. Its head yaw limit is 5 degrees, so the report must show 3
or 4 angle steps for a frog that walks, and 53 or 54 for the other types.

Three ticks at 10 degrees are 30 degrees, or 21.33 angle steps. The error stream of `report.py` shows this
too: a mob that turns gives 21 steps two times as often as 22 steps.
