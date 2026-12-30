# Creative stacks with NBT that is not valid

Two specifications use this script: `docs/spec/translation-nbt.md`, TRN-EXP-003, with the release 26.4,
and `docs/spec/translation-769.md`, experiment "SNBT test", with 1.21.4 and 1.21.5.

    MINECRAFT_EULA=true VANILLA_PORT=25585 python3 run.py OUT.jsonl [RELEASE]

A new creative player joins for each case. The player sends one stack, places it and clicks on the
block with an empty hand. In a case `setblock`, the console places the block with the same NBT.

Each row of `OUT.jsonl` has these fields:

- `session`: `open`, or `closed` when the server closes the session;
- `inventory`: the stack that the server holds;
- `block`: the data of the block after the placement;
- `click`: the packets after the click. `open_screen` means that the block is not locked;
- `log`: the errors of the server.
