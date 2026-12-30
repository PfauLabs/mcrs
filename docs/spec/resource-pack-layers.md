# Layers of resource packs: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states how the client combines the files of several resource packs that are active
at the same time. Most files replace each other as whole files. Some file kinds combine: the
client reads the file of each pack and joins the contents. The document does not prescribe an
architecture.

## 0. Conventions

### 0.1 Terms

- **Pack**: a resource pack. Its files are under `assets/<namespace>/`.
- **Pack order**: the order of the active packs, from the lowest to the highest. A pack is
  **above** another pack when it is higher in this order.
- **Base pack**: the pack with the files that the game ships: the client jar and the asset index
  of the game version. It is the lowest pack.
- **Path**: the namespace and the path of a file in a pack, for example
  `assets/minecraft/lang/en_us.json`.
- **Winning file**: for a path, the file of the highest pack that holds the path.
- **File stack**: for a path, the files of all packs that hold the path, from the lowest to the
  highest pack.
- **Content error**: an error in the text of a file, for example text that is not JSON or a field
  that is not valid.
- **Language table**: the map from a translation key to a template, as `text-component.md`,
  section 0, defines it. An **entry** is one key with its template.
- **Selected language**: the language that the player selects, by its code, for example `de_de`.
- **Texture metadata**: the file with the path of a texture and the extra extension `.mcmeta`.
- **Atlas definition**: a file `assets/<namespace>/atlases/<path>.json`. It has the list
  `sources`.
- **Source**: one object of `sources`. It adds sprites to the atlas or removes sprites from it.
- **Sprite name**: the identifier under which an atlas holds a sprite.
- **Missing texture**: the check pattern of magenta and black that GSPR-MISS-001 of
  `client-gui-sprite.md` states.
- **Nominal size**: the width and the height of a background texture in GUI units. The rule of a
  screen states it, and the image can have another size in pixels (RPL-TEX-008, item 5).
- **Colormap**: an image from which the client takes the colour of grass or leaves.
- **Report**: the client writes a log line that names the file or the sprite, the pack and the
  defect. It writes the line one time for each load.

A pack filter hides files, as section 7 states. "Holds" does not include a hidden file.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". The artefact of a rule with the label
`source_suggested_black_box_confirmed` is an experiment of section 10, which the rule names.

### 0.3 Comparison of names

Each comparison of a name in this document is exact, and case is not ignored. A name is a path, a
translation key, a language code, a font id, a sprite name or a sound event.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `RPL-DEF` | the default rule, the list of the file kinds that combine, and the values of a JSON file |
| `RPL-LANG` | language files |
| `RPL-DEPR` | the deprecated translation keys |
| `RPL-FONT` | font definitions |
| `RPL-ATLAS` | atlas definitions |
| `RPL-META` | texture metadata |
| `RPL-FILT` | pack filters |
| `RPL-FMT` | the format fields of `pack.mcmeta` |
| `RPL-OTH` | the other file kinds that combine |
| `RPL-TEX` | textures: size, limits, missing texture, sky, GUI and colormaps |
| `RPL-EXP` | experiments |
| `RPL-DEV` | intentional deviations |

### 0.5 Scope

In scope:

- The files that the client uses, and the order in which it joins them.
- The effect of a content error in the file of one pack.
- The check of the format fields of `pack.mcmeta`, and the overlay directories inside one pack.
- The result of a texture that is defective, absent or of an unusual size.
- The JSON types, `null` and repeated keys in the files of a pack.

Out of scope:

- The choice and the order of the active packs.
- The placeholders of a template, and a change of a template at the load.
- The animation of an image of the sky.
- The animation of a GUI sprite. GSPR-META-003 of `client-gui-sprite.md` states it.

---

## 1. The default rule

### RPL-DEF-001: One file for a path

- **Inputs:** a path, and the active packs.
- **Behavior:**
  1. The client uses the winning file. It does not read the file of a lower pack.
  2. The client does not join a part of the winning file with a part of a lower file.
  3. When the winning file has a content error, the client does not use the file of a lower pack.
     The result is the same as with only the winning file.
  4. The same file name in two namespaces is two paths. A file in one namespace never replaces a
     file in another namespace.
  5. This rule applies to each file kind that RPL-DEF-002 does not list.
- **Example:** a pack above the base pack holds `textures/gui/icon.png` with a text that is not an
  image. The client shows the missing texture, not the image of the base pack.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-01 for items 1 and 2, RPL-EXP-05 for
item 3 with a texture); item 4 follows from the pack layout. Kind: semantic. Confidence: high.

### RPL-DEF-002: File kinds that combine

- **Behavior:** the client combines the files of several packs only for these kinds:

| Path | What combines | Rule |
|------|---------------|------|
| `lang/<code>.json` | the entries, also between namespaces | RPL-LANG-002 |
| `font/<path>.json` | the lists of providers | RPL-FONT-001 |
| `atlases/<path>.json` | the lists of sources | RPL-ATLAS-001 |
| `blockstates/<path>.json` | the states of the block | RPL-OTH-001 |
| `sounds.json` | the sound events | RPL-OTH-002 |
| `pack.mcmeta`, field `language` | the list of languages | RPL-OTH-003 |

- **Edge cases:** texture metadata does not combine, but its pack can differ from the pack of the
  texture (RPL-META-001).

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-02 to RPL-EXP-07 for the rows of the
table); `source_suggested` for the statement that no other kind combines. Kind: semantic.
Confidence: high.

### RPL-DEF-003: How the client reads the values of a JSON file

- **Inputs:** one of these files of a pack: a blockstate file, an item model file, an atlas
  definition, a font definition, a texture metadata file, or `pack.mcmeta`. A block model file
  (BMR-MODEL-001 of `block-model-resolution.md`) is also in scope, with the differences of item 9.
- **Behavior:**
  1. When an object has the same key two times or more, the last value applies.
  2. The client ignores a field that the rules of the file do not name. The value of that field
     can be any JSON value.
  3. In an optional field, `null` has the same result as an absent field.
  4. In each of these places, `null` is a content error:
     - a required field;
     - an element of a list;
     - a member of an object with free keys, for example `variants`, `textures` or `filter`;
     - a section of texture metadata, for example `"animation": null` or `"gui": null`.
  5. An integer place accepts a JSON number whose value is an integer in the range of the place.
     The form of the number has no effect: `16`, `16.0` and `1.6e1` are the same value. Another
     number is a content error (RPL-DEV-014).
  6. A float place accepts each JSON number.
  7. A value has one JSON type. A string is not a number or a boolean, a number is not a boolean,
     and a boolean is not a number. A value of another JSON type than its place is a content
     error. An array in the place of an object is also a content error.
  8. When a rule gives a value two or more forms, the client uses the first form of the rule that
     is valid. When no form is valid, the value is a content error.
  9. In a block model file, `null` in an optional field is a content error. The object form of a
     slot value is the exception, and item 3 applies to its fields.
- **Postconditions:** the rule of the file states the result of a content error.
- **Edge cases:** language files (RPL-LANG-005) and `sounds.json` are not in the scope of this rule.
  The result for a font definition that only a lenient JSON parser accepts, for example with a
  comment, is unspecified.
- **Example:**

| File | Value | Result |
|------|-------|--------|
| texture metadata | `{"animation": {"frametime": 2.0, "interpolate": null}}` | the time 2, no interpolation |
| texture metadata | `{"animation": null}` | content error |
| blockstate | `{"model": "a:b", "x": 90.0, "weight": null}` in an array | the rotation 90, the weight 1 |
| item model | `{"model": {...}, "_comment": "x"}` | the model |
| font definition | a provider with `"height": 8.0` | the height 8 |
| font definition | a provider with `"filter": null` | no filter |
| font definition | a provider with `"filter": {"jp": null}` | content error |
| block model | `{"parent": null}` | content error |

Provenance: `source_suggested`; `design` for the refused numbers of item 5, and for the block model
file in item 7. Kind: semantic; deviation for the `design` parts (RPL-DEV-014). Confidence: medium.
Experiment: RPL-EXP-09.

---

## 2. Language files

### RPL-LANG-001: The files of a language

- **Inputs:** a language code `<code>`.
- **Behavior:** the client reads `assets/<namespace>/lang/<code>.json` in each namespace that at
  least one active pack holds. In each namespace, it reads the full file stack.
- **Postconditions:** a pack can add translations in its own namespace. The translation keys have
  no namespace, so the entries of all namespaces go into one language table.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-02). Kind: semantic. Confidence: high.

### RPL-LANG-002: How the entries combine

- **Inputs:** the active packs, and the selected language.
- **Behavior:**
  1. The client adds the entries in this order:
     - first all files of `en_us`, then all files of the selected language (RPL-LANG-004);
     - in one language, one namespace after another namespace (RPL-LANG-003);
     - in one namespace, the file stack from the lowest to the highest pack.
  2. An entry replaces the entry with the same key that the client added before it.
  3. An entry that no later file replaces stays.
- **Postconditions:**
  - In one language and one namespace, the entry of the highest pack wins.
  - The selected language wins over `en_us`, also when the `en_us` entry is in a higher pack.
  - A key that the selected language does not have shows the `en_us` text.
- **Example:** the selected language is `de_de`.

| Pack | File | Entries |
|------|------|---------|
| base | `minecraft/lang/en_us.json` | `a` = `A0`, `b` = `B0` |
| base | `minecraft/lang/de_de.json` | `a` = `DE0` |
| above | `minecraft/lang/en_us.json` | `a` = `A1`, `c` = `C1` |

  The language table has `a` = `DE0`, `b` = `B0` and `c` = `C1`. With the selected language
  `en_us`, `a` is `A1`.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-02). Kind: semantic. Confidence: high.

### RPL-LANG-003: One key in two namespaces

- **Inputs:** one language, and a key that files of two namespaces hold.
- **Behavior:**
  1. The client adds the entries of the namespace `minecraft` before the entries of each other
     namespace.
  2. The order of the other namespaces is unspecified. It must be the same for each load with the
     same set of namespaces.
- **Postconditions:** an entry in another namespace replaces the entry in `minecraft`. This is
  also true when the pack of the other namespace is below the pack of the `minecraft` entry. The
  pack order decides only inside one namespace.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-02) for item 1; `design` for the bound
in item 2, because a player must not see a different text after a restart. Kind: semantic for item
1, unspecified for item 2. Confidence: high.

### RPL-LANG-004: The languages that the client reads

- **Inputs:** the selected language, and the list of languages (RPL-OTH-003).
- **Behavior:**
  1. The client always reads `en_us`.
  2. The client reads the selected language only when the list of languages holds its code. When
     the list does not hold the code, the language table has only the entries of `en_us`.
  3. A language that the client reads must have at least one file in some namespace. When it has
     no file, the client keeps the language table that it had before. At the start of the client,
     that table is the `en_us` file of the base pack, also when a filter hides that file.
  4. In the case of item 3, the client shows a screen. Its title is
     `options.language.load_translations_failed`. Its message is
     `options.language.empty_or_missing_translation` with the language code as the argument.
- **Postconditions:** a language with a file in only one namespace, which can be a namespace other
  than `minecraft`, is a language with a file. The other keys show the `en_us` text.

Provenance: `source_suggested_black_box_confirmed` for items 1 to 3 and the postcondition
(RPL-EXP-02); `source_suggested` for the screen of item 4 (section 12). Kind: semantic.
Confidence: high for items 1 to 3, medium for item 4.

### RPL-LANG-005: The content of a language file

- **Behavior:**
  1. A language file is a JSON object. Each member is one entry.
  2. The value of a member is a string. A number or a boolean gives its JSON text as the template,
     for example `1.50` gives `1.50`.
  3. Each of these is a content error of the file:
     - the file is empty, or it is not JSON;
     - the root is not an object;
     - a value is an array, an object or `null`.
- **Edge cases:** the result for text that only a lenient JSON parser accepts, for example a
  comment, is unspecified.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-03). Kind: semantic for items 1 to 3,
unspecified for the edge case. Confidence: high.

### RPL-LANG-006: A content error in the language file of one pack

- **Inputs:** a file stack in which one file has a content error (RPL-LANG-005).
- **Behavior:**
  1. The file with the content error gives no entry. This includes the valid members of the file.
  2. The client keeps the entries of each other file: of the lower packs, of the higher packs, of
     the other namespaces and of the other language.
  3. The client reports the error with the path of the file and the name of the pack.
- **Postconditions:** the player sees the translations of all packs, without those of the one
  file.
- **Example:** three packs hold `en_us` files, and the file of the middle pack is `[]`. The
  language table is the same as with only the lowest pack and the highest pack.

Provenance: `design` (RPL-DEV-001). Kind: deviation. Confidence: high.

### RPL-LANG-007: Keys that a pack cannot replace

- **Behavior:** the client ignores an entry when these two conditions are true:
  - the key starts with `menu.custom_options` or with `menu.custom_screen_info`;
  - the entry comes from a pack that the game does not ship.
- **Postconditions:** the texts that tell a player that a server made a screen (`dialog.md`) stay
  as the game ships them. The other entries of the file apply. An ignored entry is not a content
  error.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-02). Kind: semantic. Confidence: high.

---

## 3. Deprecated translation keys

### RPL-DEPR-001: The file of the deprecated keys

- **Behavior:**
  1. The file is `assets/minecraft/lang/deprecated.json` of the client jar. It is a JSON object
     with two required fields:

| Field | JSON type | Meaning |
|-------|-----------|---------|
| `removed` | array of strings | the keys that the language table must not hold |
| `renamed` | object of strings | each member maps an old key to a new key |

  2. The client reads only this one file. It ignores a file `lang/deprecated.json` of each other
     pack, in each namespace. Thus this file neither combines nor follows RPL-DEF-001.
- **Edge cases:** `deprecated` is not a language code of the game.

Provenance: `source_suggested_black_box_confirmed` (the client jar for the layout,
RPL-EXP-04 for item 2). Kind: semantic. Confidence: high.

### RPL-DEPR-002: When and how the client applies the file

- **Inputs:** the language table after RPL-LANG-002, with the entries of all packs, all namespaces
  and both languages.
- **Behavior:**
  1. The client applies the file one time, to the complete language table.
  2. First, it removes each key of `removed`. The pack that gave the entry has no effect.
  3. Then, for each member of `renamed`, the new key gets the template of the old key. The old key
     has no entry after that.
  4. The template of the old key replaces an entry that the new key had. When the old key has no
     entry, the new key has no entry after that.
  5. A member that maps a key to the same key changes nothing.
- **Postconditions:**
  - A pack changes the text of a new key through the old key. An entry for only the new key has no
    effect, because the base pack holds each old key.
  - A pack cannot bring back a key of `removed`.
- **Example:** `renamed` maps `attribute.name.nameplate_distance` to
  `attribute.name.name_tag_distance`. A pack that sets the first key changes the text that the
  game shows for the second key. A pack that sets only the second key changes nothing.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-04; the client jar holds each
old key in its `en_us` language file). Kind: semantic. Confidence: high.

---

## 4. Font definitions

### RPL-FONT-001: The files of one font

- **Inputs:** the file stack of `assets/<namespace>/font/<path>.json`.
- **Behavior:**
  1. The providers of all packs combine for one font id. FONT-DEF-001 of `client-font.md` states
     the files.
  2. For one code point, FONT-ORD-001 and FONT-ORD-002 state the choice: the packs from the
     highest to the lowest, and in one file the providers in file order. The first provider with a
     glyph gives the glyph.
  3. A `reference` stands for the combined font of its id (FONT-PROV-001), not for the file of one
     pack. Thus a file for `include/default` in a higher pack also changes `minecraft:default`.
  4. A definition with a content error gives no provider, also when its other providers are valid.
     A provider of an unknown type is a content error. A valid `ttf` provider is not
     (FONT-PROV-009). The definitions of the other packs stay (FONT-DEF-001, item 4).
  5. The **data file** of a provider is the texture of a `bitmap` provider, the archive of a
     `unihex` provider or the font file of a `ttf` provider. The **data pack** of the provider is
     the pack of the winning data file. When a pack filter hides the data file and no file remains,
     the data pack is the highest pack whose filter hides it. The client cannot read a data file
     that is absent or that breaks a rule of its provider.
  6. When the client cannot read the data file, and the data pack is above the pack of the
     definition, the definition loses only that provider. Its other providers stay, and the font
     loads. This also applies to a definition of the base pack.
  7. In each other case in which the client cannot read the data file, the definition is defective:
     - A definition of a pack above the base pack gives no provider. The definitions of the other
       packs stay, and the font loads.
     - A definition of the base pack stops the load of the font (FONT-DEF-001, item 5).
  8. A `reference` uses the glyph sources that the font of its id has after items 4 to 7. Thus a
     provider that items 4 to 7 remove is also absent from each font that references its font. A
     removed provider never stops the load of a font that references it.
  9. When a `reference` of a definition is not valid by FONT-PROV-001, item 4:
     - A definition of a pack above the base pack gives no provider.
     - A definition of the base pack loses only that `reference` when a filter hides the definition
       files of the named font.
     - In a cycle with a definition of a pack above the base pack, the definitions of the base pack
       keep their providers. At least one definition above the base pack gives no provider.
  10. For items 6, 7 and 9, the client reports the font id, the pack of the definition and the data
      file or the named font. For item 6, it also reports the data pack.
- **Example of the choice:** the numbers are the advances of `space` providers. The file of the base
  pack gives `A` = 10, `B` = 10 and `C` = 10. The file of a higher pack has two providers: `A` = 20,
  then `A` = 21 and `B` = 21. The font has `A` = 20, `B` = 21 and `C` = 10.
- **Example of the data:** `minecraft:default` of the base pack references `include/default`. That
  definition has three `bitmap` providers, and pack 1 and pack 2 are above the base pack.

| Definition | Defective data file | Result |
|------------|---------------------|--------|
| base pack | `textures/font/ascii.png` of pack 1 | `include/default` and `minecraft:default` load without the glyphs of `ascii.png`; the other glyphs stay |
| pack 1 | a texture of pack 2 | the definition of pack 1 loses only that provider |
| pack 1 | a texture of pack 1, or one that no pack holds | the definition of pack 1 gives no provider |
| base pack | a texture of the base pack | the font does not load |

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-06) for items 1 to 4; `design` for
items 5 to 10. Kind: client agreement for items 1 to 4, deviation for items 5 to 10 (RPL-DEV-002),
and unspecified for the choice of the definition in a cycle. Confidence: high.

---

## 5. Atlas definitions

### RPL-ATLAS-001: The files of one atlas

- **Inputs:** the file stack of `assets/<namespace>/atlases/<path>.json`.
- **Behavior:**
  1. The client joins the lists `sources` of all files into one list. The files go from the lowest
     to the highest pack. In one file, the sources stay in file order.
  2. The client applies the sources in the order of the joined list. A source adds its sprites. A
     sprite replaces the sprite with the same sprite name that an earlier source added.
  3. A source reads the winning file of a texture (RPL-DEF-001). The pack of the source has no
     effect on this. A source that lists a directory lists the files of all packs.
- **Postconditions:**
  - For one sprite name, the source of the highest pack wins. In one file, the last source wins.
  - A pack that only replaces a texture needs no atlas definition.
- **Edge cases:**
  - A source that names a texture that no pack holds adds no sprite. The sprite of an earlier
    source with the same sprite name stays.
  - A source that names a texture with a content error still replaces the earlier sprite. The
    sprite name then has no sprite.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-05). Kind: semantic. Confidence: high.

### RPL-ATLAS-002: The filter source

- **Inputs:** a source
  `{"type": "minecraft:filter", "pattern": {"namespace": <regex>, "path": <regex>}}`. Both fields
  of `pattern` are optional.
- **Behavior:**
  1. The filter removes each sprite that an earlier source of the joined list added and that the
     pattern matches. Thus a filter of a higher pack removes sprites of the lower packs.
  2. The filter does not act on a later source. A later source can add the same sprite name again.
     The later source can be in the same file or in a higher pack.
  3. The pattern matches when `namespace` matches the namespace of the sprite name and `path`
     matches its path. A field that is absent matches each value.
  4. A regular expression matches when it matches a part of the text. Its syntax is that of
     REG-PACK-004 of `registry.md`.
  5. The pattern tests the sprite name, not the path of the texture. For example, it tests
     `item/apple`, not `textures/item/apple.png`.
  6. A valid pattern can reach a limit of the client before it gives a result for a sprite name. The
     filter then does not remove that sprite. The pattern still applies to each other sprite name.
     The client reports the atlas, the pack and the pattern, one time for each filter source.
  7. Item 6 replaces the rule of REG-PACK-004 for a pattern that the client cannot evaluate. A
     pattern that is not valid stays a content error of the file (RPL-ATLAS-003).
- **Postconditions:** a sprite that the filter removes does not exist in the atlas. Its texture
  file stays available to each other use. A model that names the sprite follows RPL-TEX-005.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-05); `source_suggested` for the syntax
of the regular expression; `design` for item 6. Kind: semantic, and deviation for item 6
(RPL-DEV-011). Confidence: high.

### RPL-ATLAS-003: A content error in the atlas definition of one pack

- **Behavior:**
  1. Each of these is a content error of the file:
     - text that is not strict JSON;
     - a root that has no list `sources`;
     - a source without `type`, or with a type that RPL-ATLAS-004 does not list;
     - a source without a required field, or with a field value that RPL-ATLAS-002 or RPL-ATLAS-004
       does not permit.
  2. A file with a content error gives no source. This includes the valid sources of the file.
  3. The sources of the other packs stay. The client reports the error with the id of the atlas
     and the name of the pack.
  4. An empty list `sources` is valid. A field that these rules do not name has no effect. An
     optional field with the value `null` is an absent field.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-05). Kind: semantic. Confidence: high.

### RPL-ATLAS-004: The source types and their fields

- **Inputs:** one source of a list `sources`. The field `type` is an identifier. Without a
  namespace, it has the namespace `minecraft`. There are five types:

| Type | What it adds |
|------|--------------|
| `minecraft:single` | one texture |
| `minecraft:directory` | each texture of a directory |
| `minecraft:filter` | nothing; it removes sprites (RPL-ATLAS-002) |
| `minecraft:unstitch` | rectangles of one texture |
| `minecraft:paletted_permutations` | textures with other colours |

- **Fields:** "texture" is an identifier `<namespace>:<path>` that names the file
  `assets/<namespace>/textures/<path>.png`. "number" is a 64-bit floating point number.

| Type | Field | Value | Default |
|------|-------|-------|---------|
| `single` | `resource` | texture | required |
| `single` | `sprite` | identifier | the value of `resource` |
| `directory` | `source` | string | required |
| `directory` | `prefix` | string, can be empty | required |
| `filter` | `pattern` | object (RPL-ATLAS-002) | required |
| `unstitch` | `resource` | texture | required |
| `unstitch` | `divisor_x`, `divisor_y` | number | 1.0 |
| `unstitch` | `regions` | list of one or more regions | required |
| region | `sprite` | identifier | required |
| region | `x`, `y`, `width`, `height` | number | required |
| `paletted_permutations` | `textures` | list of textures, can be empty | required |
| `paletted_permutations` | `palette_key` | palette | required |
| `paletted_permutations` | `permutations` | object: a name to a palette, can be empty | required |
| `paletted_permutations` | `separator` | string | `_` |

  "palette" is an identifier `<namespace>:<path>` that names the file
  `assets/<namespace>/textures/palettes/<path>.png`.
- **Behavior of `single`:** the source adds the sprite name `sprite` with the texture `resource`.
- **Behavior of `directory`:** the source adds each file
  `assets/<namespace>/textures/<source>/<rest>.png` of each namespace. `<rest>` can hold a `/`.
  The sprite name is `<namespace>:<prefix><rest>`. The source adds no `/` after `prefix`.
- **Behavior of `unstitch`:** each region adds the sprite name `sprite`.
  1. `x` and `width` use the width of the image and `divisor_x`. `y` and `height` use the height of
     the image and `divisor_y`. The client computes each result with 64-bit floating point numbers,
     in this order:
     1. It divides the size of the image by the divisor.
     2. It multiplies the quotient by the value of the field.
     3. It rounds the product down to an integer.
  2. The four results are the rectangle of the image, in pixels, from the top left corner. Thus the
     default divisors give fractions of the image. The image width as `divisor_x` gives pixels.
  3. A rectangle that has no pixel, or that is not fully in the image, makes no image. The sprite
     name then shows the missing texture.
- **Behavior of `paletted_permutations`:** each pair of a texture and a member of `permutations`
  adds one sprite. The sprite name is the identifier of the texture, then `separator`, then the
  name of the member.
  1. The palette `palette_key` and the palette of the member must have the same number of pixels.
     The pixels go row by row, from the top left corner.
  2. The pixel `n` of the key maps to the pixel `n` of the palette of the member. A pixel of the
     key with alpha 0 maps nothing. When two pixels of the key have the same colour, the last one
     applies.
  3. A pixel of the texture takes the mapped colour when its red, green and blue are those of a
     pixel of the key. Its alpha has no effect on the choice.
  4. The alpha of the result is the alpha of the texture pixel multiplied by the alpha of the
     palette pixel, divided by 255 and rounded down to an integer.
  5. A pixel with alpha 0, and a pixel whose colour the key does not hold, do not change.
  6. When a palette is absent, is not an image, or has another number of pixels than the key, the
     sprite names of that member show the missing texture. The other members stay valid. When the
     palette `palette_key` is absent or is not an image, this applies to each member.
- **Edge cases:**
  - A texture that no pack holds adds no sprite, and the client writes a warning (RPL-ATLAS-001).
    An absent texture or palette is not a content error of the file.
  - A sprite name that shows the missing texture still replaces the sprite of an earlier source.
  - A sprite of `unstitch` and of `paletted_permutations` does not use the texture metadata.
  - Each of these is a content error of the file (RPL-DEV-004):
    - a `source` that is empty or that ends with `/`;
    - a `prefix`, a `separator` or a name in `permutations` with a character that the path of an
      identifier cannot have.
- **Example:** `{"type": "directory", "source": "block", "prefix": "block/"}` adds the file
  `textures/block/a/b.png` of the namespace `foo` as the sprite `foo:block/a/b`.
- **Example of `unstitch`:** an image is 16 pixels wide, and `divisor_x` is 49. A region with the
  `width` 49 has 15 columns, not 16. The quotient 16 / 49 has a rounding error, and the product is
  15.999999999999998.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-05); `source_suggested` for the
metadata and for the order in item 1 of `unstitch`; `design` for the content errors of the last edge
case. Kind: semantic, and deviation for those content errors. Confidence: high, and medium for that
order. Experiment: RPL-EXP-10 for that order.

---

## 6. Texture metadata

### RPL-META-001: The pack of the metadata

- **Inputs:** a texture, and the packs that hold its texture metadata.
- **Behavior:**
  1. Let `P` be the pack of the winning file of the texture.
  2. The client uses the texture metadata of the highest pack that holds it, when that pack is `P`
     or a pack above `P`.
  3. When only packs below `P` hold texture metadata, the texture has no metadata.
  4. The client uses one texture metadata file. It does not join the sections of two files.

| Texture | Metadata | Result |
|---------|----------|--------|
| pack 2 | pack 1 | no metadata |
| pack 1 | pack 2 | the metadata of pack 2 |
| pack 1 | pack 1 | the metadata of pack 1 |
| pack 1 | pack 1 and pack 2 | the metadata of pack 2, whole |
| pack 1 and pack 2 | pack 1 | the texture of pack 2, no metadata |

  Pack 2 is above pack 1.
- **Postconditions:** a pack that replaces an animated texture with a plain image, and holds no
  metadata, gets a plain image. A pack can also change only the metadata of a lower texture.
- **Edge cases:** the rule is the same for a texture that a source names and for a texture that a
  source finds in a directory.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-07). Kind: semantic. Confidence: high.

### RPL-META-002: Metadata with a content error

- **Behavior:** when the texture metadata that RPL-META-001 selects has a content error, the
  client does not use the metadata of a lower pack. The result is that of a texture whose metadata
  has a content error. For a GUI sprite, GSPR-META-002 of `client-gui-sprite.md` states it.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-07, a sprite of an atlas). Kind:
semantic. Confidence: high.

---

## 7. The file `pack.mcmeta`

### RPL-FILT-001: The effect of a pack filter on this document

- **Inputs:** the section `filter` in the `pack.mcmeta` of a pack `F`, with the list `block`.
- **Behavior:**
  1. REG-PACK-004 of `registry.md` states the match of a file, also for a resource pack. The path
     that it tests is the path inside the namespace, for example `lang/en_us.json`.
  2. A file that the filter matches in a pack below `F` is hidden. Each rule of sections 1 to 6,
     8 and 9 acts as if the lower pack does not hold that file.
  3. The filter does not hide a file of `F` or of a pack above `F`.
  4. The filter can hide the texture metadata and not the texture. The texture then has no
     metadata from the packs below `F`.
  5. The filter has no effect on the file of RPL-DEPR-001 and on `pack.mcmeta`.
- **Postconditions:** with a filter, a file kind that combines can act as a kind that replaces.
  For example, `F` blocks `^lang/` and holds `lang/en_us.json`. The language table then has no
  entry of a lower pack.
- **Edge cases:** when the filter hides each `en_us` file and no file remains, item 3 of
  RPL-LANG-004 applies.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-01); `source_suggested` for item 5.
Kind: semantic. Confidence: high.

### RPL-FMT-001: The format fields of a resource pack

- **Inputs:** the sections `pack` and `overlays` in the `pack.mcmeta` of a resource pack.
- **Relevant state:** the current resource pack format. Its major is `resource_major` and its minor
  is `resource_minor` of `assets/minecraft/version.json`.
- **Behavior:** REG-PACK-005 of `registry.md` states the check of both sections, also for a
  resource pack. Only these values are different:
  1. The last legacy format is 64.
  2. The current format is the resource pack format, not the data pack format.
  3. The files of an overlay are under `<directory>/assets/`, not under `<directory>/data/`.
- **Postconditions:** a pack whose `pack` section breaks a format rule stays available, and its
  compatibility is unknown. The client reads the files and the overlays of that pack as those of a
  compatible pack.
- **Edge cases:** a pack with only `"pack_format": 70` breaks the rules as a resource pack. As a
  data pack, it obeys the rules and is too old.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-08). Kind: semantic. Confidence: high.

---

## 8. Other file kinds that combine

### RPL-OTH-001: Blockstate files

- **Behavior:** each file of the file stack gives parts to the states that it matches
  (`block-model-resolution.md`).
  1. A state uses only the highest file that matches it. A state that a higher file does not match
     uses a lower file.
  2. A file without `multipart` matches the states that a key of its `variants` matches.
  3. A file with `multipart` matches each state of the block. This includes a state for which no
     element of `multipart` applies. That state draws nothing (BMR-BS-006), and the parts of the
     lower files do not apply.
  4. A file with a content error of the whole file (BMR-BS-001) matches no state, and the other
     files stay. An unknown property or an unknown value in a condition of `multipart` is such an
     error (BMR-BS-004, RPL-DEV-003).
- **Example:** the lower file gives a part to each state of a fence. The higher file has only
  `{"multipart": [{"when": {"north": "true"}, "apply": {"model": "m"}}]}`. A state with
  `north=true` draws `m`. A state with `north=false` draws nothing.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-07); `design` for the unknown property
and the unknown value of item 4. Kind: semantic, and deviation for that part. Confidence: high.

### RPL-OTH-002: Sound events

- **Behavior:** `assets/<namespace>/sounds.json` maps a sound event to its sounds.
  1. For each event, the sounds of a higher pack go after the sounds of the lower packs in one
     list.
  2. When the event of a higher pack has `"replace": true`, it discards the sounds and the
     subtitle of the lower packs.
  3. Without `replace`, the subtitle is that of the lowest pack that holds the event.
  4. A file with a content error gives no event, and the files of the other packs stay.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-07). Kind: semantic. Confidence: high.

### RPL-OTH-003: The list of languages

- **Behavior:** the field `language` of `pack.mcmeta` maps a language code to its name, its region
  and its text direction. The list of languages has the codes of all packs. For a code that two
  packs hold, the lowest pack wins. When the field of one pack has a content error, that pack adds
  no language, and the languages of the other packs stay.

Provenance: `source_suggested_black_box_confirmed` (RPL-EXP-02). Kind: semantic. Confidence: high.

---

## 9. Textures

### RPL-TEX-001: An image that the client cannot read

- **Inputs:** an image that a model, an entity, the sky or the GUI uses, and its winning file.
- **Behavior:**
  1. An image is **unreadable** when its winning file is not a valid PNG image, or when the image
     is larger than the graphics device permits. An image of a block or an item is not unreadable
     for its width or height (RPL-TEX-003, item 6). An image with more than 67108864 pixels
     (8192 × 8192) is also unreadable. The client reads the size before it decodes the pixels. The
     image of a sprite is also unreadable when its texture metadata has a content error
     (RPL-META-002).
  2. Each use of an unreadable image shows the missing texture. No other image changes.
  3. A use of an image that no pack holds shows the missing texture.
  4. The load of the resource packs continues, and each pack stays active. The client reports the
     path of an unreadable image and the pack of its winning file.
- **Edge cases:** these images have another result:

| Image | Rule |
|-------|------|
| the texture of a font provider | RPL-FONT-001, items 5 to 7 |
| a texture that a source names | RPL-ATLAS-001, edge cases |
| a palette | RPL-ATLAS-004 |
| the clouds | RPL-TEX-007 |
| a colormap | RPL-TEX-009 |

Provenance: `source_suggested`; `design` for item 4 and for the image that is too large. Kind:
semantic for items 1 to 3, deviation for item 4 (RPL-DEV-005) and for the image that is too large
(RPL-DEV-006). Confidence: medium.

### RPL-TEX-002: The size of a sprite and of its frames

- **Inputs:** the image of a sprite with `W` × `H` pixels, and the section `animation` of its
  texture metadata.
- **Behavior:**
  1. Without the section `animation`, the sprite is the whole image. `W` and `H` can be different,
     and they need no relation to 16.
  2. With the section `animation`, the sprite is one frame of `w` × `h` pixels at a time:

| Fields of `animation` | `w` | `h` |
|-----------------------|-----|-----|
| `width` and `height` | `width` | `height` |
| only `width` | `width` | `H` |
| only `height` | `W` | `height` |
| neither | the smaller of `W` and `H` | the smaller of `W` and `H` |

  3. `W` must be a multiple of `w`, and `H` must be a multiple of `h`. Otherwise the sprite shows
     the missing texture.
  4. The image has `(W / w) · (H / h)` frames. The frame 0 is at the top left. The frames go from
     left to right in a row, and the rows go from top to bottom.
  5. A sprite of `unstitch` is its whole rectangle, with any relation of width to height.
  6. The texture coordinates 0 to 16 of a model face cover the full width and the full height of
     the sprite. Thus a full face stretches a sprite that is not square over the square face.
  7. An item with the generated model stretches the sprite over 16 × 16 units. One pixel of a
     sprite of `w` × `h` pixels is `16 / w` units wide and `16 / h` units high.
- **Example:** the client can read each image.

| Image | `animation` | Sprite |
|-------|-------------|--------|
| 32 × 16 | absent | 32 × 16, one image |
| 16 × 32 | absent | 16 × 32, one image |
| 16 × 32 | `{}` | 16 × 16, two frames |
| 32 × 32 | `{"height": 16}` | 32 × 16, two frames |
| 32 × 24 | `{}` | the missing texture |

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### RPL-TEX-003: Limits of an animation and of the space for sprites

- **Behavior:**
  1. `width`, `height`, `frametime` and the `time` of a frame must be greater than 0. The `index`
     of a frame must not be less than 0. Another value is a content error of the texture metadata.
     The sprite then shows the missing texture (RPL-META-002).
  2. A frame that is wider or higher than the image breaks RPL-TEX-002, item 3. The sprite then
     shows the missing texture.
  3. A frame of the list `frames` whose `index` the image does not have is not part of the
     animation. The client writes a warning. The other frames stay.
  4. When fewer than two frames stay, the sprite shows the frame 0 with no animation.
  5. The **length** of an animation is the sum of the times of its frames, divided by the greatest
     common divisor of these times. A sprite with a length greater than 2048 shows the missing
     texture.
  6. The client selects the resolutions of the block and item sprites from the image sizes of all
     packs, before it draws a sprite. When the client does not keep the resolution of a sprite, it
     draws the sprite at the next higher resolution that it keeps. When there is no higher
     resolution, it draws the sprite at the highest one.
  7. The block and item sprites have at most 268435456 pixels together. When the packs have more,
     the client divides the highest resolution by two until the sprites fit. The highest
     resolution is at most 4096 pixels, and at most the limit of the graphics device.
  8. When the client has no space for a sprite, that sprite shows the missing texture. The sprites
     that have space do not change. The missing texture always has space.
  9. When the GUI images and the font pages do not fit in the largest texture of the graphics
     device, the largest image has no space. A glyph of a font page with no space shows the missing
     glyph.
  10. For items 1, 2, 5, 8 and 9, the client reports the name of the sprite and the reason. The
      load continues, and each pack stays active.
- **Edge cases:** which block and item sprites have no space in item 8 is unspecified. It can depend
  on the order in which the client uses the textures.
- **Example:** an animation with the times 2, 6 and 2 has the length 10 / 2 = 5. An animation with
  the times 1 and 4000 has the length 4001, so its sprite shows the missing texture.

Provenance: `source_suggested` for items 1 to 4; `design` for items 5 to 10 and the edge case.
Kind: semantic for items 1 to 4, deviation for items 5 to 9 (RPL-DEV-006). Confidence: medium.

### RPL-TEX-004: No pack changes the missing texture

- **Behavior:**
  1. The missing texture is always the image of GSPR-MISS-001 of `client-gui-sprite.md`. This
     applies to blocks, items, entities, the sky and the GUI.
  2. A file `assets/minecraft/textures/missingno.png` has no effect on the missing texture.
  3. A source that adds the sprite name `minecraft:missingno` does not add that sprite. The other
     sprites of the source stay. The client reports the atlas and the pack.
  4. A filter that matches `minecraft:missingno` does not remove the missing texture.
- **Postconditions:** a model that names the texture `minecraft:missingno` shows the missing
  texture, with each set of packs.
- **Edge cases:** a source can add the file `textures/missingno.png` with another sprite name. That
  sprite shows the image of the file.

Provenance: `source_suggested`; `design` for item 3. Kind: semantic, and deviation for item 3
(RPL-DEV-007). Confidence: medium.

### RPL-TEX-005: A texture that no atlas adds

- **Inputs:** a sprite name `<namespace>:<path>` that a block model or an item model names.
- **Behavior:**
  1. The client takes the sprite of the atlas `minecraft:items`. When that atlas does not have the
     sprite, it takes the sprite of the atlas `minecraft:blocks`.
  2. When neither atlas has the sprite, but a source of one of them adds the sprite name, the model
     shows the missing texture. This occurs when a filter removed the sprite, and when the image of
     the sprite is defective.
  3. When no source of the two atlases adds the sprite, the model shows the winning file of
     `assets/<namespace>/textures/<path>.png`, with its texture metadata.
  4. When item 3 applies and no pack holds the file, the model shows the missing texture.
  5. An atlas definition has no effect on the texture of a block entity. The client uses the
     winning file of the texture (RPL-DEV-012).

Provenance: `source_suggested` for items 1, 2 and 4; `design` for items 3 and 5. Kind: semantic
for items 1, 2 and 4, deviation for item 3 (RPL-DEV-008) and item 5 (RPL-DEV-012). Confidence:
medium.

### RPL-TEX-006: The sun, the moon and the End sky

- **Inputs:** the images `sun.png` and `end_flash.png`, and the image `moon/<phase>.png` of each
  moon phase, all in `assets/minecraft/textures/environment/celestial/`. Also the image
  `assets/minecraft/textures/environment/end_sky.png`.
- **Behavior:**
  1. The sun, the End flash and each moon phase show their whole image on a square in the sky. The
     size of the image does not change the size of the square.
  2. The images can have different sizes. An image that is not square stretches over the square.
  3. When one image is unreadable or absent, only its object shows the missing texture. For the
     moon, this is only the phase of that image.
  4. When the image of the End sky is unreadable or absent, the End sky shows the missing texture.
- **Postconditions:** an image of this rule never changes the sky colour, the stars, the clouds or
  another object of the sky.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### RPL-TEX-007: The clouds texture

- **Inputs:** the image `assets/minecraft/textures/environment/clouds.png` with `W` × `H` pixels.
- **Behavior:**
  1. One pixel is one cloud cell of 12 × 12 blocks. The column of the pixel goes along the x axis,
     and the row goes along the z axis.
  2. A pixel with an alpha less than 10 has no cloud.
  3. The pattern repeats after `W` cells along the x axis and after `H` cells along the z axis.
     `W` and `H` can be different, and they need not be a power of two.
  4. Two cells with cloud that touch have no side face between them. A cell at one edge of the image
     touches the cell at the opposite edge of the same row or column.
  5. When the image is unreadable or absent, the client draws no clouds and reports the error. The
     other parts of the sky do not change.
- **Example:** with an image of 100 × 30 pixels, the pattern repeats after 1200 blocks along x and
  after 360 blocks along z.

Provenance: `source_suggested`. Kind: semantic, and deviation for item 4 with an image that is not
square (RPL-DEV-009). Confidence: medium.

### RPL-TEX-008: The textures of the GUI

- **Behavior:**
  1. The GUI sprites come from the atlas definition `minecraft:gui` (RPL-ATLAS-001 to
     RPL-ATLAS-004). A sprite name that the atlas does not hold shows the missing texture.
  2. When the image or the metadata of a GUI sprite is defective, only that sprite shows the
     missing texture (GSPR-META-002, GSPR-MISS-001).
  3. When the background texture of a container is unreadable or absent, the missing texture covers
     the area of that background. The slots, the items, the texts and the other screens do not
     change. The size of the squares of the check pattern is unspecified.
  4. When the glint texture is unreadable or absent, the glint samples the missing texture with the
     nearest filter, and the texture repeats (GSPR-GLINT-001). The items stay visible, and an item
     without the glint does not change.
  5. The source rectangle of a background texture is a part of its nominal size. The client
     divides the horizontal values of the rectangle by the nominal width, and the vertical values by
     the nominal height. The results are fractions of the width and of the height of the image. Thus
     the size and the shape of the image do not change the destination.
     - The nominal size is 256 × 256 for CCS-LAY-002 of `client-container-screen.md`, CINV-LAY-001
       of `client-inventory.md` and CCI-LAY-001 of `client-creative-inventory.md`.
     - The nominal size is 128 × 128 for CGMS-LAY-001 of `client-game-mode-switcher.md`.
- **Example:** the nominal size is 256 × 256, and the image has 512 × 256 pixels. The source
  rectangle (0, 126, 176, 96) is the rectangle (0, 126, 352, 96) of the image, in pixels.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: RPL-EXP-10 for
item 5.

### RPL-TEX-009: The colormaps

- **Inputs:** one colormap of the table; a temperature `t` and a downfall `d`, each limited to the
  range from 0 to 1. A biome or an item tint gives `t` and `d`.

| Colormap | Default colour |
|----------|----------------|
| `assets/minecraft/textures/colormap/grass.png` | `FFFF00FF` |
| `assets/minecraft/textures/colormap/foliage.png` | `FF48B518` |
| `assets/minecraft/textures/colormap/dry_foliage.png` | `FF5C3C32` |

- **Behavior:**
  1. A colormap is a list of colours. The pixels go row by row, from the top left corner. The first
     pixel has the index 0.
  2. The index of the colour is `256 · floor((1 − d · t) · 255) + floor((1 − t) · 255)`.
  3. When the list has no pixel with that index, the colour is the default colour of the colormap.
  4. Items 1 to 3 apply to an image of each size. An image of 256 × 256 pixels has a pixel for each
     index.
  5. When a colormap is unreadable or absent, each colour from it is its default colour. The client
     reports the error.
  6. A colormap has an effect only on the colours that come from it. Each other colormap, each other
     tint, each item and each block stays.
- **Edge cases:** a biome with a fixed colour does not use the colormap for that colour.
- **Example:** `t` = 0.8 and `d` = 0.4 give the index 256 · 173 + 50 = 44338. In an image of
  512 × 512 pixels, this is the pixel in the column 306 of the row 86. An image of 16 × 16 pixels
  has 256 colours, so the result is the default colour.

Provenance: `source_suggested`; `design` for item 5. Kind: semantic, and deviation for item 5
(RPL-DEV-010). Confidence: medium.

### RPL-TEX-010: The fields of the section `animation`

- **Inputs:** the section `animation` of a texture metadata file. It is a JSON object.
- **Behavior:**
  1. The section has these fields. Each field is optional.

| Field | Type | Default |
|-------|------|---------|
| `frametime` | integer | `1` |
| `interpolate` | boolean | `false` |
| `width` | integer | none (RPL-TEX-002) |
| `height` | integer | none (RPL-TEX-002) |
| `frames` | list of frames | each frame of the image one time, in the order of RPL-TEX-002, item 4 |

  2. A frame of the list `frames` has one of two forms. The client tries them in this order:
     - an integer: the index of the frame. The time of the frame is `frametime`;
     - an object with the required integer `index` and the optional integer `time`. The default of
       `time` is `frametime`.
  3. A time is a number of ticks.
- **Postconditions:** RPL-TEX-003 states the ranges of the integers. RPL-DEF-003 states the result
  of `null` and of a whole number with a fraction part.
- **Example:** `{"frametime": 3, "frames": [0, {"index": 1}, {"index": 2, "time": 5}]}` shows the
  frames 0, 1 and 2 for 3, 3 and 5 ticks.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: RPL-EXP-09.

---

## 10. Experiments

Each experiment except RPL-EXP-10 calls the game with the class path of `tools/vanilla-oracle`, with
no server and no client window. Each pack is a directory with only the files that the step names.
Pack `L` is the lowest pack, and it counts as a pack that the game ships. Pack `H` is above `L`.

### RPL-EXP-01: Default rule and filter

1. Put the same text file in `L` and in `H`, with different texts. Read the path. The result is
   the text of `H`.
2. Give a pack `F` above `L` the filter entries (`a`, `x`) and (`b`, `y`) for (`namespace`,
   `path`). Read `x.txt` and `y.txt` of the namespaces `a` and `b`. The files of `L` are hidden,
   also `a:y.txt` and `b:x.txt`. The file `b:y.txt` of `F` stays.
3. Add a pack with `a:x.txt` above `F`. The file of that pack is the result.
4. Give `F` the pattern `[`, which is not valid. No file is hidden.
5. Give `F` the filter `^lang/` and its own `en_us` file. The language table has only the entries
   of `F`. Repeat with `^atlases/` and an atlas definition. The atlas has only the sprites of `F`.

### RPL-EXP-02: Language files

1. Load the packs of the example of RPL-LANG-002, with `en_us` and then with `de_de`. The results
   are those of the example.
2. Put a pack between `L` and `H`. It has only the entry `a` in `assets/foo/lang/en_us.json`. The
   entry wins, although `H` has `a` in `minecraft`. Repeat with eight other namespaces, `realms`
   and `aaa` included. The result is the same.
3. Put twenty namespaces in one pack. The entries of `minecraft` are the first ones.
4. Give `H` the keys `menu.custom_options.title` and `menu.custom_options_x`. The first key keeps
   the text of `L`. The second key has no entry.
5. Give a language a file only in the namespace `foo`. The language loads, and the keys that it
   does not hold have the `en_us` text.
6. Give two packs the language `xx_xx` in `pack.mcmeta` with different names, and a third pack a
   field that is not valid. The list has the name of the lower pack. The codes of both packs are
   in the list.
7. Select a language that no `pack.mcmeta` lists, while its file exists. The language table has
   only the `en_us` entries.
8. Load a language table. Then select a language that `H` lists in `pack.mcmeta` and that has no
   file. The language table does not change.

### RPL-EXP-03: Content errors of a language file

1. Give `H` each of these `en_us` files in turn: an empty file, `nonsense`, `{"a":`, `[]`, and an
   object with a value that is an array, an object or `null`. Each file is a content error
   (RPL-DEV-001).
2. Give `H` the file `{"a": 1.50, "b": 1e3, "c": true}`. The templates are `1.50`, `1e3` and
   `true`.

### RPL-EXP-04: Deprecated keys

1. Give `L` the keys `block.minecraft.grass`, `attribute.name.nameplate_distance` and
   `attribute.name.name_tag_distance`. The first two keys have no entry. The third key has the
   template of the second key.
2. Give `H` a different template for the third key only. The result does not change.
3. Give `H` a different template for the second key only. The third key has that template.
4. Load only a pack that holds the third key and not the second key. The third key has no entry.
5. Give `H` the files `lang/deprecated.json` in `minecraft` and in `foo`, with keys that `L`
   holds. The result does not change.

### RPL-EXP-05: Atlas definitions

1. Give `L` and `H` a source for the same sprite name with textures of different colours. The
   sprite has the texture of `H`. Reverse the packs. The sprite has the texture of `L`.
2. Give `H` a source for the directory `dir`. The atlas has the textures of `dir` from both packs.
3. Give `H` these sources in order: a source for `keepf`, the filter `{"path": "eep"}`, a source
   for `keep`. `L` holds `keep`, `keep2` and `s`. The atlas has `keep` and `s`.
4. Put the same file below `L`. The atlas has `keep`, `keep2` and `s`.
5. Give `H` a filter for another namespace, and then the filter `{"path": "textures/lo"}`. No
   sprite goes away.
6. Put a pack between `L` and `H`. Give it each of these definitions in turn. The atlas is the same
   as without that pack.
   - an empty file;
   - `[]`;
   - a file with a comma after the last source;
   - a file with one valid source and one source of an unknown type.
7. Give `H` a source with a texture that does not exist. The sprite of `L` stays. Repeat with a
   texture file that is not an image. The sprite name has no sprite.
8. Give `H` only the texture that a source of `L` names. The sprite has the texture of `H`. Repeat
   with a file that is not an image. The sprite name has no sprite.
9. Give `H` one source of each type of RPL-ATLAS-004, first with only the required fields and then
   with all fields. Add a field that no rule names. Each source adds its sprites.
10. Remove each required field in turn, and give each field a value of another JSON type. The atlas
    has only the sprites of `L`. Repeat with an empty list `regions` and with a source without
    `type`.
11. Give `H` a source `unstitch` for an image of 4 × 2 pixels, with `divisor_x` 4 and `divisor_y`
    2. The region `x` 1.9, `y` 1, `width` 1, `height` 1 gives the second pixel of the second row.
    Repeat with the default divisors and `width` 2. The sprite name of the region has no sprite of
    its own.
12. Give `H` a source `paletted_permutations` for a texture with a pixel of alpha 128 and a colour
    of the key, whose palette pixel has alpha 128. The alpha of the result is 64. Repeat with a
    texture colour that the key does not hold. The pixel does not change.
13. Give one palette of step 12 another number of pixels. Repeat with a palette that does not exist.
    Only the sprite of that palette is absent.
14. Give `H` a `directory` with the `source` `d/`, and then with the `prefix` `A`. Repeat with the
    `separator` `A` (RPL-DEV-004).

### RPL-EXP-06: Font definitions

1. Load the packs of the example of RPL-FONT-001. The advances are those of the example.
2. Add a `reference` to the font `inc` as the first provider of the file of `L`. Add a pack above
   `H` with a file for `inc` that gives `C` = 30. The font of `L` then has `C` = 30, and `A` stays
   20.
3. Put a pack between `L` and `H`, with each of these files in turn: an empty file, `{`, `[]`, and
   a file with one valid provider and one provider of an unknown type. The result is that of step
   1.
4. Give `H` a `reference` to a font that does not exist. The font does not load, so the providers
   of `L` give no glyph (FONT-DEF-001, item 5). Repeat with a `bitmap` provider with a texture
   that does not exist. The result is the same.
5. Replace the provider of an unknown type in step 3 with a `ttf` provider that has only `file`. The
   file gives both providers. Repeat with each optional field of FONT-PROV-009.
6. Give the `ttf` provider of step 5 no `file`, a `shift` of one number, a `shift` with the number
   513, a `size` that is a string, and a `skip` that is a number, in turn. The file gives no provider.
7. Load a `ttf` provider of a TrueType font at the default values. Repeat with `size` 8 and
   `oversample` 4, and then with `shift` `[1, 2]`. The advance of each glyph is a multiple of 0.25.
   The shift moves the box right by 1 and down by 2, and it does not change the advance.
8. Load a `ttf` provider for a file that does not exist, for a text file, and for an OpenType font
   with CFF outlines. The load fails each time.

### RPL-EXP-07: Texture metadata, blockstates and sounds

1. Load each row of the table of RPL-META-001 with a `texture` section. The results are those of
   the table.
2. Give a pack metadata with a `texture` section, and a pack above it metadata with an `animation`
   section. The texture has no `texture` section.
3. Put metadata that is not JSON above the pack of a sprite with valid metadata. The sprite does
   not load.
4. Give `L` parts for each `axis` of `oak_log`, and `H` a part for only `axis=x`. The state
   `axis=x` has the part of `H`, and the other states have the parts of `L`.
5. Give `H` the blockstate file `[]`. Each state has the part of `L`. Repeat with an empty
   `multipart`.
6. Give `L` and `H` the sound event `e` with one sound and one subtitle each. The event has the
   sound of `L`, then the sound of `H`, and the subtitle of `L`.
7. Add `"replace": true` to the event of `H`. The event has only the sound and the subtitle of
   `H`.
8. Give `L` a part for each state of `oak_fence`. Give `H` a `multipart` with one element for
   `north=true`. The states with `north=true` have the part of `H`, and the other states have no
   part. Repeat with a condition that no state matches. No state has a part.
9. Give `H` in step 8 only the variant `north=true`. The other states have the part of `L`. Add a
   `multipart` with one element for `west=true`. The states with `north=false` and `west=false` have
   no part.
10. Give the `multipart` of `H` an unknown property, and then an unknown value (RPL-DEV-003).

### RPL-EXP-08: Format fields

`R` is `resource_major`. Each pack has a `description`, and the same text file with a different text
in `assets/` and in `o/assets/`. Read the compatibility of the pack and the text of the file.

1. Give the pack `"pack_format": 64`. The pack is too old. Repeat with 65, 70 and `R`. The pack is
   available, its compatibility is unknown, and the client reads its file.
2. Give the pack `"pack_format": 15` and `"supported_formats": [15, 64]`. The pack is too old.
   Repeat with `[15, 65]`. The compatibility is unknown.
3. Give the pack `min_format` 65 and `max_format` `R`. The pack is compatible. Add
   `"supported_formats": [65, R]`. The compatibility is unknown.
4. Give the pack `min_format` 64 and `max_format` `R`. The compatibility is unknown. Add
   `"supported_formats": [64, 64]` and `"pack_format": 64`. The pack is compatible.
5. Give the pack only `min_format`, then a `min_format` above `max_format`, then no format field.
   The pack is available each time, and its compatibility is unknown.
6. Remove `description`. The pack is not available. Repeat without the section `pack`, and with a
   file that is not JSON.
7. Give a compatible pack an overlay `o` for the format `R`. The text is that of the overlay. Give
   the section `pack` only `min_format`. The text does not change.
8. Give the overlay only `"formats": [15, 64]`. The text is that of `assets/`. Repeat with
   `[15, 65]`. The pack is not available.
9. Put an entry with only `directory` before the overlay of step 7. The text is that of the overlay.
   Give that entry a `directory` that is not a valid name. The pack is not available.
10. Put a second overlay `q` for the format `R` after the overlay of step 7. The text is that of `q`.
11. Give the pack `min_format` 60, `max_format` `R` and `"pack_format": 60`. Add `supported_formats`
    `[60, 64]` and then `[60, R]`. The pack is compatible. Repeat with `[60, 63]`, `[60, 66]` and
    `[61, 64]`. The compatibility is unknown.
12. Use `[60, 64]` in step 11, with `pack_format` `R`. The pack is compatible. Repeat with
    `pack_format` 20, and without it. The compatibility is unknown.
13. Give the pack `min_format` 14, `max_format` `R`, `"supported_formats": [14, 64]` and
    `"pack_format": 15`. The pack is compatible. Change `pack_format` to 14. The compatibility is
    unknown. Give the pack only `"pack_format": 14`. The pack is too old.
14. Give the pack only `"supported_formats": [14, 20]` and `"pack_format": 15`. The pack is too old.
    Repeat with `pack_format` 14 and 21. The compatibility is unknown.
15. Give a compatible pack an overlay `q` with `"formats": [15, 64]` and an overlay `o` with
    `min_format` 65 and `max_format` `R`. The pack is not available in each order of the entries.
16. Add `"formats": [65, R]` to `o` in step 15. The text is that of `o`. Repeat with `[66, R]` and
    `[65, 66]`. The pack is not available.
17. Remove `q` in step 16, or replace it with an entry that has only `directory`. The pack is not
    available, because `formats` is present and no range is legacy.
18. Give the pack of step 7 a second overlay with `min_format` 66 and `max_format` 65. The pack is
    not available. Repeat with an overlay that has only `min_format`. The result is the same.
19. Give a compatible pack `"pack_format": null` and `"supported_formats": null`. The pack is
    compatible. Give the overlay of step 7 `"formats": null`. The text is that of the overlay. Give
    `max_format` of the pack `null`. The compatibility is unknown. Give `max_format` of the overlay
    `null`. The pack is not available.
20. Give the overlay of step 7 the `directory` `""`, and then `null`. The pack is not available.
    Repeat with the `directory` `.`. The text is that of `assets/`.
21. Give the overlay of step 7 the `directory` `..`. Put the text file also in the directory that
    holds the pack. Read the text for a directory pack and for a `.zip` pack (REG-DEV-001 of
    `registry.md`).
22. Give a compatible pack `"features": null`, and then `{}` and `{"enabled": null}`. The pack is not
    available. Give it `"filter": null`, and then `{}`, `{"block": null}` and `{"block": [null]}`.
    The pack is compatible, and it hides no file of a lower pack. Give it the filter
    `{"block": [{"path": null}]}`. It hides each file of the lower pack.
23. Repeat steps 1 to 22 for a data pack. Use 81 for 64, `data_major` for `R` and `data/` for
    `assets/`. Move the numbers from 60 to 66 by the same difference. Each result is the same, except
    for 70 in step 1. That data pack is too old.

### RPL-EXP-09: Values of a JSON file

1. Give `H` each file of the table of RPL-DEF-003 in turn. Read the value that the game decodes, or
   the error.
2. For each file kind of RPL-DEF-003, repeat with these changes of a valid file, one at a time:
   - an unknown field with the value `null`;
   - an optional field with the value `null`;
   - a required field with the value `null`;
   - an integer with the fraction part `.0`;
   - a string in the place of a number, and `1` in the place of a boolean;
   - a key that is in one object two times, with two different values;
   - an array in the place of an object.
3. Give a texture metadata the `animation` of the example of RPL-TEX-010. Read the time of each
   frame. Remove `frametime`, and read the times again.

This experiment has no run. The rules RPL-DEF-003 and RPL-TEX-010 state the expected results.

### RPL-EXP-10: The nominal size of a background and the order of `unstitch`

A person does this experiment in the window of `tools/vanilla-client`. The launcher selects no pack
and no GUI scale, and it writes `options.txt` again at each start. Thus the person does this setup
for each start of the client:

- Put `H` in the directory `resourcepacks/` of the game directory, before the start.
- Give the launcher an `INPUT_FILE` with only the line `go 0`. The input agent then presses no key.
- Give the launcher a `MAX_FPS` of 60. The window then stays open.
- In the menu "Options...", open "Resource Packs..." and select `H`.
- In "Video Settings...", set "GUI Scale" to 2. When the option does not offer 2, make the window
  larger first.
- After each change of a file of `H`, press F3 + T. The client then loads the packs again.

The person opens the screens and takes the screenshots.

1. Give `H` the texture `minecraft:textures/gui/container/generic_54.png` with 512 × 512 pixels. The
   pixels with a column below 176 and a row below 222 are red. Each other pixel is blue.
2. Open a chest with three rows, and take a screenshot. The red area starts at the top left corner of
   the window area, and it has 88 × 71 GUI units. The rest of the background is blue.
3. Give that texture 512 × 256 pixels, with the same two areas. Take a screenshot again. The left
   88 GUI units of the background are red from the top to the bottom. The right 88 GUI units are
   blue.
4. Give `H` the texture `minecraft:textures/gui/container/gamemode_switcher.png` with 256 × 256
   pixels. The pixels with a column below 125 and a row below 75 are red. Each other pixel is blue.
5. Open the game mode switcher, and take a screenshot. The red area starts at the top left corner of
   the background, and it has 125 × 75 window pixels.
6. Give `H` the texture `minecraft:textures/gui/sheet.png` with 16 × 16 pixels. The last column is
   green. Each other pixel is red.
7. Give `H` this file `assets/minecraft/atlases/gui.json`:

```json
{ "sources": [ { "type": "unstitch", "resource": "gui/sheet", "divisor_x": 49, "divisor_y": 1,
  "regions": [ { "sprite": "hud/hotbar", "x": 0, "y": 0, "width": 49, "height": 1 } ] } ] }
```

8. Join a world, and take a screenshot of the hotbar. Its background is red, with no green strip at
   the right edge.
9. Change `divisor_x` and `width` to 16. The background of the hotbar has a green strip at the right
   edge.

This experiment has no run. RPL-TEX-008, item 5, and RPL-ATLAS-004 state the expected results.

---

## 11. Intentional deviations

### RPL-DEV-001: A content error in the language file of one pack

- **Rule:** RPL-LANG-006.
- **Reference:** one language file with a content error stops the load of the whole language
  table. No pack gives an entry, and the client keeps the table that it had before. At the start
  of the client, that table is the `en_us` file of the client jar. The selected language, the
  translations of each other pack and the texts of the other namespaces are then absent. In a
  reload, the texts before the reload stay. RPL-EXP-03 shows this for each content error of
  RPL-LANG-005.
- **Reason:** a defect in one pack must not remove the texts of another pack. A definition with a
  content error of a font, an atlas, a blockstate or `sounds.json` also affects only its own file.
- **Visible to the client:** yes. With the reference, the player sees English texts and raw
  translation keys. With mcrs, the player sees all texts, without those of the one file.
- **Bug reference:** none.
- **Test:** a differential test does not compare a language file with a content error.

### RPL-DEV-002: A font provider whose data the client cannot read

- **Rule:** RPL-FONT-001, items 5 to 10.
- **Reference:** the font does not load for all packs, and each font that references it does not
  load. The pack of the data file has no effect. When `minecraft:default` does not load, the
  reference deactivates each pack above the base pack, loads again, and shows a message. A
  `reference` that is not valid has the same result.
- **Reason:** a defect in one file of a pack must not remove the glyphs of the other files or
  deactivate the packs. A definition of the base pack is not defective when a higher pack breaks its
  texture.
- **Visible to the client:** yes. With mcrs, the player keeps each glyph that the defective file
  does not give.
- **Bug reference:** none.
- **Test:** a differential test does not compare a font with such a provider.

### RPL-DEV-003: An unknown property in the `multipart` of one pack

- **Rule:** RPL-OTH-001, item 4.
- **Reference:** an unknown property or an unknown value in a condition of `multipart` removes the
  blockstate files of all packs for the block. Each state of the block draws the missing model. The
  position of the pack in the stack has no effect. RPL-EXP-07, step 10, shows this.
- **Reason:** a defect in one pack must not remove the states of another pack. Each other content
  error of a blockstate file affects only its own file.
- **Visible to the client:** yes. With mcrs, the player sees the block of the other packs.
- **Bug reference:** none.
- **Test:** a differential test does not compare a block with such a file in a stack of two or more
  files.

### RPL-DEV-004: A source that makes a sprite name that is not valid

- **Rule:** RPL-ATLAS-004, the content errors of the last edge case.
- **Reference:** the file is valid. The load of the whole atlas fails when the client applies the
  source, so no pack gives a sprite. A `prefix`, a `separator` or a name in `permutations` has this
  effect only when a texture exists for the source. RPL-EXP-05, step 14, shows this.
- **Reason:** a defect in one pack must not remove the sprites of another pack. A check at the read
  of the file gives one result, with and without a texture.
- **Visible to the client:** yes. With mcrs, the player sees the sprites of the other packs.
- **Bug reference:** none.
- **Test:** a differential test does not compare an atlas with such a source.

### RPL-DEV-005: An unreadable image in a reload

- **Rule:** RPL-TEX-001, item 4.
- **Reference:** at the first use of an image, the result is that of the rule. In a reload, an
  unreadable image that is already in use and that is not a sprite stops the load of all resource
  packs. The reference then deactivates each pack above the base pack and shows a message.
- **Reason:** a defect in one image must not deactivate the packs. The result must not depend on
  the time of the first use.
- **Visible to the client:** yes. With mcrs, the player keeps the packs and sees the missing
  texture.
- **Bug reference:** none.
- **Test:** a differential test does not compare a reload with an unreadable image.

### RPL-DEV-006: Limits of the space for sprites

- **Rule:** RPL-TEX-001, item 1, for the image that is too large; RPL-TEX-003, items 5
  to 9.
- **Reference:** an animation has no limit of its length. When the sprites of one atlas do not fit
  in the largest texture of the graphics device, the load of all resource packs fails. An image
  that is larger than the device permits can stop the load or the client. The reference has no
  limit of 67108864 pixels.
- **Reason:** a limit must remove one sprite, not the whole atlas. The limit of 2048 is greater
  than the length of each vanilla animation.
- **Visible to the client:** yes, only with a pack that is over a limit. With mcrs, the player sees
  the missing texture for the sprites that have no space, and some sprites with fewer details.
- **Bug reference:** none.
- **Test:** a differential test does not compare a pack that is over a limit.

### RPL-DEV-007: A source that adds `minecraft:missingno`

- **Rule:** RPL-TEX-004, item 3.
- **Reference:** the atlas has two sprites with the name `minecraft:missingno`. The place of the
  sprites in the atlas decides which image a use of the name shows. That image can then be the
  missing texture of the full atlas.
- **Reason:** the result is an accident of the packing. The missing texture tells the player about
  a defect, so a pack must not hide it.
- **Visible to the client:** yes, only with a pack that has such a source.
- **Bug reference:** none.
- **Test:** a differential test does not compare an atlas with such a source.

### RPL-DEV-008: A model texture that no atlas adds

- **Rule:** RPL-TEX-005, item 3.
- **Reference:** the model shows the missing texture, and the client writes a warning.
- **Reason:** the pack holds the texture that the model names. The image is the result that the
  author of the pack expects.
- **Visible to the client:** yes, only for a texture outside the directories of the atlas
  definitions. With mcrs, the player sees the image of the file.
- **Bug reference:** none.
- **Test:** a differential test does not compare a model with such a texture.

### RPL-DEV-009: Side faces of clouds with an image that is not square

- **Rule:** RPL-TEX-007, item 4.
- **Reference:** the search for the neighbour along the x axis uses the height of the image as its
  width. When the image is wider than it is high, some side faces are absent and some are too many.
  When the image is higher than it is wide, the load of all resource packs can fail.
- **Reason:** the reference has a defect. The rest of its cloud pattern supports an image that is
  not square.
- **Visible to the client:** yes, only with a clouds texture that is not square.
- **Bug reference:** none.
- **Test:** a differential test does not compare clouds with such an image.

### RPL-DEV-010: An unreadable colormap

- **Rule:** RPL-TEX-009, item 5.
- **Reference:** the load of all resource packs fails. The reference deactivates each pack above
  the base pack, loads again, and shows a message.
- **Reason:** a defect in one colormap must not remove the other files of the packs.
- **Visible to the client:** yes. With mcrs, the player keeps the packs and sees the default colour
  on each block and each item that uses the colormap.
- **Bug reference:** none.
- **Test:** a differential test does not compare an unreadable colormap.

### RPL-DEV-011: A filter pattern that the client cannot evaluate for one name

- **Rule:** RPL-ATLAS-002, item 6.
- **Reference:** the evaluation of a pattern has no limit of its steps. A pattern with many
  backtracks can stop the load for a long time, and it then gives an exact result.
- **Reason:** one pattern must not stop the client, and it must not remove a sprite without a
  match.
- **Visible to the client:** yes, only with such a pattern. With mcrs, a sprite that the reference
  removes can stay.
- **Bug reference:** none.
- **Test:** a differential test does not compare an atlas with such a pattern.

### RPL-DEV-012: Images that do not use their atlas definition

- **Rule:** RPL-TEX-005, item 5; RPL-TEX-006.
- **Reference:** the sun, the moon and the End flash come from the atlas `minecraft:celestials`. A
  block entity such as a chest, a shulker box or a banner uses its own atlas. A source of a pack
  can add, rename or remove these sprites. A name that the atlas does not have shows the missing
  texture.
- **Reason:** mcrs finds these images by their path. The vanilla atlas definitions take the images
  from the same paths, so a pack that only replaces images has the same result.
- **Visible to the client:** yes, only with a pack that changes one of these atlas definitions.
  With mcrs, the sources and the filters of these definitions have no effect.
- **Bug reference:** none.
- **Test:** a differential test does not compare a pack that changes one of these definitions.

### RPL-DEV-014: Numbers and types that the reference converts

- **Rule:** RPL-DEF-003, items 5 and 7.
- **Reference:** an integer place drops the fraction of a number, and it keeps the low 32 bits of a
  number out of the range. Thus `1.5` gives 1. A block model file also accepts a number or a boolean
  in the place of a string, and a string in the place of a number or a boolean.
- **Reason:** such a value is a fault of the pack. A silent change of the value hides the fault from
  the author of the pack. REG-FLD-007 of `registry-fields.md` has the same decision for a data pack.
- **Visible to the client:** yes, only with a pack that has such a value. With mcrs, the file has a
  content error.
- **Bug reference:** none.
- **Test:** a differential test does not compare a file with such a value.

---

## 12. Unresolved

1. RPL-LANG-004, item 4: no experiment shows the screen. To close this point:
   1. Give a pack a language in `pack.mcmeta`, and no language file for it.
   2. Start the vanilla client with the pack, and select the language.
   3. Read the screen.
