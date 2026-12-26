# Texts with no registries

The inputs of the experiment "no registry" of `docs/spec/login.md`, LOGIN-OTH-006, and of
`docs/spec/translation-nbt.md`, TRN-EXP-002.

    ./run.sh RELEASE cases.json OUT.jsonl [PROGRAM.java]

The script makes a separate Gradle project in `TMPDIR` for the release, for example `1.21.4` or
`26.4`. The project starts no server and no window. `PROGRAM.java` replaces the program of this
directory, with the same arguments. `../absent-fields` uses it.

`cases.json` has a list `values`. The field `kind` is a component type without its namespace, `text`
or `dialog`. The field `input` is the value as JSON text. The program puts a component value into the hover of an item in a text. The file
`tools/item-component-samples/cases.json` has the same format.

Each row of the output has the `kind`, the `input` and these results. A result is `ok` or the error:

| Field | Decode or encode |
|-------|------------------|
| `registries` | decode with the registries of the vanilla data pack: the control |
| `nbt` | decode of the network text in a packet of the configuration and play states with no registries |
| `json` | decode of the reason of `login_disconnect` |
| `send` | encode of the text by a server for a packet with no registries |
| `tooltip` | the item stack of the hover before the default components of the items exist |
