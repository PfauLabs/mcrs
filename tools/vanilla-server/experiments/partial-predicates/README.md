# Forms of the partial predicates of a lock

The experiment "Partial predicates" of `docs/spec/translation-769.md`. Run one release at a time.

    VANILLA_RELEASE=1.21.4 MINECRAFT_EULA=true VANILLA_PORT=25585 python3 run.py cases.json OUT.jsonl
    VANILLA_RELEASE=1.21.5 MINECRAFT_EULA=true VANILLA_PORT=25585 python3 run.py cases.json OUT.jsonl

`make_cases.py` writes `cases.json`. Each case puts a stone with a lock in a chest. The lock has one
value of `predicates`. Some cases also put an item in the chest and test it with the same value.

Each row of `OUT.jsonl` has the value `test` and the answer `lock`. The answer is the lock as the
release writes it, or the error of the release. `match` is the answer of the test of the item.
