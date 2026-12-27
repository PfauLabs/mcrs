# Item components in NBT in a translated session: behavioural specification

Version: see `assets/minecraft/version.json`.

## 0. Provenance and confidence

The labels of `registry.md`, section 0.3, apply. A rule with the label `design` states a
translation choice. The reference has no translation, so such a rule is never a deviation.

## 1. The down hop

### TRN-NBT-002: Values that never change

- **Observer:** the client and a player.
- **Behavior:** no hop changes these values, and no hop looks for a name in them:
  1. the value of `minecraft:custom_data`;
  2. the `payload` of a click event `custom`;
  3. the `payload` of a dialog action `custom`, and the `additions` of a dialog action
     `minecraft:dynamic/custom`;
  4. the words of a text: a literal text, a translation key, and a String of `with`.
- **Removal of the holder:** a hop can remove the full component or the full click event that holds
  the value. An example is a click event `custom` for protocol 770 (`translation-770.md`,
  TR770-TXT-001).
- **Partial predicate:** the value of a partial predicate `minecraft:custom_data` is also such a
  value.

Provenance: `source_suggested` for the reader: no client looks for a name in these values. `design`
for the behaviour. Reason: a plugin writes these values and reads them again from the client. A
String that is equal to a key has no known meaning there. Kind: wire. Confidence: high.
