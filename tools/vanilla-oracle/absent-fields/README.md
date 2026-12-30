# Absent fields of the item components

`measure.py` asks each release from 1.21.4 to 26.4 what an absent field of an item component
means. It writes `docs/spec/fixtures/item-component-absent-fields.json`. `docs/spec/item-stack.md`
(STK-SHP-086) states the keys of that fixture.

```sh
python3 tools/vanilla-oracle/absent-fields/measure.py WORK_DIR
```

- `shapes.py` builds the shape table of each protocol from
  `docs/spec/fixtures/item-component-shapes.json` and the deltas of
  `assets/mcrs/protocol_translation/manifest/shapes/`. It writes one full saved value for each
  place that holds a record.
- `measure.py` removes one field at a time. It also writes the field at each candidate for its
  default. The candidate is the default of the table. For a field without a default in the table, it
  is an entry of `CANDIDATES`.
- `AbsentFields.java` runs in the game. It reads each value with the saved codec of the component,
  and then writes it to NBT and to the wire. `../no-registry/run.sh` builds and starts it.

For a field that holds a map, the program also reads `{}`. A necessary field has the meaning
`empty_bare` when `{}` and `{<field>: {}}` are equal.

The absent field has a default when the two values are equal and have equal NBT and an equal wire
form. A field without a known default stops the program. Add a candidate, and start it again.

The program prints each difference from the shape table. `WORK_DIR/held.txt` gives the text of the
held value for each field that has no value when it is absent. Read it after a new release: a field
that holds a value there needs a candidate. The text of some types does not name the field. For such
a type, compare the NBT in `WORK_DIR/out-RELEASE.jsonl`.

Three releases run at the same time. The program takes about one minute when Gradle has each
release.
