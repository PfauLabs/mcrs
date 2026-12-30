# Forms of `damage_type` and of the other component types

The input of the experiment "Component sweep" of `docs/spec/translation-774.md`. The script of
`../translation-776` runs it for 1.21.11 (the files with `774`) and for 26.1.2 (the files with
`775`). Run one server at a time.

    MINECRAFT_EULA=true BOT_SECONDS=240 ../translation-776/run.sh RELEASE commands-values.txt OUT
    MINECRAFT_EULA=true BOT_SECONDS=60 ../translation-776/run.sh 1.21.11 commands-trade.txt OUT actions-774.txt
    MINECRAFT_EULA=true BOT_SECONDS=60 ../translation-776/run.sh 26.1.2 commands-trade.txt OUT actions-775.txt

- `commands-values.txt` puts one stone in a slot for each value of a component type, and reads the
  inventory. A chat line `case <n>` comes before each value.
- `commands-trade.txt` summons a villager with a trade. It then changes the count of each stack that
  the bot sent, and copies default components to a stone.
- `actions-774.txt` and `actions-775.txt` hold the creative stacks of the bot. The last line uses
  the villager. The word `@139` is the entity of that villager.

`OUT/session.cap` holds the stacks of `container_set_slot` and the bodies of `merchant_offers`.
`OUT/server/server.log` holds the answers of `data get`. `../translation-776/decode.py` reads the
capture. Compare the values with the same `case <n>` of the two releases.
