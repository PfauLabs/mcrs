use core::error::Error;
use core::fmt;

use crate::font::Span;
use mcrs_minecraft_datapack::VANILLA_PACK;
use mcrs_minecraft_lang::{
    DEPRECATED_LANGUAGE, DeprecatedKeys, EN_US, FormatError, Language, Piece, template_pieces,
};
use mcrs_minecraft_resource_pack::{PackError, PackFiles, StackFile};
use mcrs_minecraft_text::{Text, TextTypes};
use mcrs_minecraft_text_flatten::TextHost;

const LANGUAGE_CODE: &str = "en_us";
const GAME_NAMESPACE: &str = "minecraft";
const PROTECTED_KEYS: [&str; 2] = ["menu.custom_options", "menu.custom_screen_info"];

#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientLanguage(Language);

#[derive(Debug, PartialEq, Eq)]
pub struct LoadedLanguage {
    pub language: ClientLanguage,
    pub skipped: Vec<LanguageError>,
}

fn is_protected(key: &str) -> bool {
    PROTECTED_KEYS.iter().any(|prefix| key.starts_with(prefix))
}

impl ClientLanguage {
    pub fn load(pack: &PackFiles) -> Result<LoadedLanguage, PackError> {
        let mut stacks: Vec<(String, &[StackFile])> = pack
            .stacks("lang", "json")
            .filter_map(|(id, stack)| {
                let (namespace, code) = id.split_once(':')?;
                (code == LANGUAGE_CODE).then(|| (namespace.to_owned(), stack))
            })
            .collect();
        stacks.sort_by(|(left, _), (right, _)| {
            (left != GAME_NAMESPACE, left).cmp(&(right != GAME_NAMESPACE, right))
        });
        let mut language = Language::default();
        let mut skipped = Vec::new();
        if stacks.is_empty() {
            let base = pack.unfiltered(EN_US).ok_or_else(|| PackError::Missing {
                path: EN_US.to_owned(),
            })?;
            match Language::from_json(base) {
                Ok(entries) => language = entries,
                Err(error) => skipped.push(LanguageError {
                    file: EN_US.to_owned(),
                    pack: VANILLA_PACK.to_owned(),
                    reason: error.to_string(),
                }),
            }
        }
        for (namespace, stack) in stacks {
            for file in stack {
                match Language::from_json(&file.bytes) {
                    Ok(mut entries) => {
                        if !file.is_base() {
                            entries.retain_keys(|key| !is_protected(key));
                        }
                        language.extend(entries);
                    }
                    Err(error) => skipped.push(LanguageError {
                        file: format!("{namespace}/lang/{LANGUAGE_CODE}.json"),
                        pack: pack.pack_id(file).to_owned(),
                        reason: error.to_string(),
                    }),
                }
            }
        }
        match pack
            .unfiltered(DEPRECATED_LANGUAGE)
            .map(DeprecatedKeys::from_json)
        {
            Some(Ok(deprecated)) => language.retire(&deprecated),
            Some(Err(error)) => skipped.push(LanguageError {
                file: DEPRECATED_LANGUAGE.to_owned(),
                pack: VANILLA_PACK.to_owned(),
                reason: error.to_string(),
            }),
            None => {}
        }
        Ok(LoadedLanguage {
            language: Self(language),
            skipped,
        })
    }

    pub fn contains(&self, key: &str) -> bool {
        self.0.contains(key)
    }

    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.0.get(key)
    }

    pub fn plain_text<I: TextTypes>(&self, text: &Text<I>) -> String {
        mcrs_minecraft_text_flatten::plain_text(self, text)
    }

    pub fn translate(&self, key: &str, color: u32, args: &[Vec<Span>]) -> Vec<Span> {
        let mut spans = Vec::new();
        let mut literal = String::new();
        let template = self.get(key);
        let pieces = match template_pieces(template, args.len()) {
            Ok(pieces) => pieces,
            Err(FormatError) => return vec![Span::new(template.to_owned(), color)],
        };
        for piece in pieces {
            match piece {
                Piece::Literal(text) => literal.push_str(text),
                Piece::Argument(index) => {
                    if !literal.is_empty() {
                        spans.push(Span::new(std::mem::take(&mut literal), color));
                    }
                    if let Some(arg) = args.get(index) {
                        spans.extend(arg.iter().cloned());
                    }
                }
            }
        }
        if !literal.is_empty() {
            spans.push(Span::new(literal, color));
        }
        spans
    }
}

enum KeyLabel {
    Translation(&'static str),
    Literal(&'static str),
}

const DEFAULT_KEY_BINDINGS: &[(&str, KeyLabel)] = &[
    ("key.advancements", KeyLabel::Literal("L")),
    ("key.attack", KeyLabel::Translation("key.mouse.left")),
    ("key.back", KeyLabel::Literal("S")),
    ("key.chat", KeyLabel::Literal("T")),
    ("key.command", KeyLabel::Translation("key.keyboard.slash")),
    ("key.debug.clearChat", KeyLabel::Literal("D")),
    ("key.debug.copyLocation", KeyLabel::Literal("C")),
    ("key.debug.copyRecreateCommand", KeyLabel::Literal("I")),
    ("key.debug.crash", KeyLabel::Literal("C")),
    (
        "key.debug.debugOptions",
        KeyLabel::Translation("key.keyboard.f6"),
    ),
    ("key.debug.dumpDynamicTextures", KeyLabel::Literal("S")),
    ("key.debug.dumpVersion", KeyLabel::Literal("V")),
    ("key.debug.focusPause", KeyLabel::Literal("P")),
    ("key.debug.fpsCharts", KeyLabel::Literal("2")),
    ("key.debug.improvedTransparency", KeyLabel::Literal("X")),
    ("key.debug.lightmapTexture", KeyLabel::Literal("4")),
    (
        "key.debug.modifier",
        KeyLabel::Translation("key.keyboard.f3"),
    ),
    ("key.debug.networkCharts", KeyLabel::Literal("3")),
    (
        "key.debug.overlay",
        KeyLabel::Translation("key.keyboard.f3"),
    ),
    ("key.debug.profiling", KeyLabel::Literal("L")),
    ("key.debug.profilingChart", KeyLabel::Literal("1")),
    ("key.debug.reloadChunk", KeyLabel::Literal("A")),
    ("key.debug.reloadResourcePacks", KeyLabel::Literal("T")),
    ("key.debug.showAdvancedTooltips", KeyLabel::Literal("H")),
    ("key.debug.showChunkBorders", KeyLabel::Literal("G")),
    ("key.debug.showHitboxes", KeyLabel::Literal("B")),
    ("key.debug.spectate", KeyLabel::Literal("N")),
    (
        "key.debug.switchGameMode",
        KeyLabel::Translation("key.keyboard.f4"),
    ),
    ("key.drop", KeyLabel::Literal("Q")),
    ("key.forward", KeyLabel::Literal("W")),
    ("key.friends", KeyLabel::Literal("O")),
    ("key.fullscreen", KeyLabel::Translation("key.keyboard.f11")),
    ("key.hotbar.1", KeyLabel::Literal("1")),
    ("key.hotbar.2", KeyLabel::Literal("2")),
    ("key.hotbar.3", KeyLabel::Literal("3")),
    ("key.hotbar.4", KeyLabel::Literal("4")),
    ("key.hotbar.5", KeyLabel::Literal("5")),
    ("key.hotbar.6", KeyLabel::Literal("6")),
    ("key.hotbar.7", KeyLabel::Literal("7")),
    ("key.hotbar.8", KeyLabel::Literal("8")),
    ("key.hotbar.9", KeyLabel::Literal("9")),
    ("key.inventory", KeyLabel::Literal("E")),
    ("key.jump", KeyLabel::Translation("key.keyboard.space")),
    ("key.left", KeyLabel::Literal("A")),
    ("key.loadToolbarActivator", KeyLabel::Literal("X")),
    ("key.otherPlayers", KeyLabel::Literal("P")),
    ("key.pickItem", KeyLabel::Translation("key.mouse.middle")),
    ("key.playerlist", KeyLabel::Translation("key.keyboard.tab")),
    ("key.quickActions", KeyLabel::Literal("G")),
    ("key.repeatRecipeOrTrade", KeyLabel::Literal("R")),
    ("key.right", KeyLabel::Literal("D")),
    ("key.saveToolbarActivator", KeyLabel::Literal("C")),
    ("key.screenshot", KeyLabel::Translation("key.keyboard.f2")),
    (
        "key.smoothCamera",
        KeyLabel::Translation("key.keyboard.unknown"),
    ),
    (
        "key.sneak",
        KeyLabel::Translation("key.keyboard.left.shift"),
    ),
    (
        "key.spectatorHotbar",
        KeyLabel::Translation("key.mouse.middle"),
    ),
    (
        "key.spectatorOutlines",
        KeyLabel::Translation("key.keyboard.unknown"),
    ),
    (
        "key.sprint",
        KeyLabel::Translation("key.keyboard.left.control"),
    ),
    ("key.swapOffhand", KeyLabel::Literal("F")),
    ("key.toggleGui", KeyLabel::Translation("key.keyboard.f1")),
    (
        "key.togglePerspective",
        KeyLabel::Translation("key.keyboard.f5"),
    ),
    (
        "key.toggleSpectatorShaderEffects",
        KeyLabel::Translation("key.keyboard.f4"),
    ),
    ("key.use", KeyLabel::Translation("key.mouse.right")),
];

impl TextHost for ClientLanguage {
    fn translation<'a>(&'a self, key: &'a str) -> Option<&'a str> {
        self.0.translation(key)
    }

    fn keybind_label<'a>(&'a self, name: &'a str) -> Option<&'a str> {
        let index = DEFAULT_KEY_BINDINGS
            .binary_search_by_key(&name, |&(mapping, _)| mapping)
            .ok()?;
        match DEFAULT_KEY_BINDINGS.get(index)?.1 {
            KeyLabel::Translation(key) => Some(self.0.get(key)),
            KeyLabel::Literal(label) => Some(label),
        }
    }

    fn translates_keybind_name(&self) -> bool {
        true
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageError {
    pub file: String,
    pub pack: String,
    pub reason: String,
}

impl fmt::Display for LanguageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { file, pack, reason } = self;
        write!(formatter, "{file} of the pack {pack} is ignored: {reason}")
    }
}

impl Error for LanguageError {}

#[cfg(test)]
impl ClientLanguage {
    pub(crate) fn from_json(bytes: &[u8]) -> Self {
        Self(Language::from_json(bytes).unwrap())
    }

    pub(crate) fn corpus() -> &'static ClientLanguage {
        use mcrs_minecraft_resource_set::resource_set::ResourceSet;

        static LANGUAGE: std::sync::LazyLock<ClientLanguage> = std::sync::LazyLock::new(|| {
            ClientLanguage::load(ResourceSet::corpus().unwrap().files())
                .unwrap()
                .language
        });
        &LANGUAGE
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use mcrs_minecraft_resource_pack::{PackContents, StackedFiles};

    use super::*;

    const WHITE: u32 = 0xFFFF_FFFF;
    const AQUA: u32 = 0xFF55_FFFF;

    mod jar {
        use super::*;

        #[test]
        fn a_placeholder_takes_the_argument_spans() {
            let key = vec![Span::new("F4", AQUA)];
            assert_eq!(
                ClientLanguage::corpus().translate("debug.gamemodes.select_next", WHITE, &[key]),
                [Span::new("F4", AQUA), Span::new(" Next", WHITE)]
            );
        }

        #[test]
        fn txt_dsp_008_keybind_text_resolves_bound_and_unbound_keys() {
            let language = ClientLanguage::corpus();
            let cases = [
                (r#"{"keybind":"key.jump"}"#, "Space"),
                (r#"{"keybind":"key.sneak"}"#, "Left Shift"),
                (r#"{"keybind":"key.attack"}"#, "Left Button"),
                (r#"{"keybind":"key.spectatorOutlines"}"#, "Not Bound"),
                (r#"{"keybind":"key.smoothCamera"}"#, "Not Bound"),
                (r#"{"keybind":"key.forward"}"#, "W"),
                (r#"{"keybind":"key.hotbar.1"}"#, "1"),
                (r#"{"keybind":"key.command"}"#, "/"),
                (r#"{"keybind":"key.keyboard.a"}"#, "key.keyboard.a"),
                (r#"{"keybind":"key.nonexistent"}"#, "key.nonexistent"),
                (r#"{"keybind":"gui.yes"}"#, "Yes"),
                (r#"{"keybind":""}"#, ""),
                (r#"{"keybind":"KEY.JUMP"}"#, "KEY.JUMP"),
                (r#"{"keybind":"%s"}"#, "%s"),
            ];
            for (json, expected) in cases {
                let text: Text = serde_json::from_str(json).expect("valid text JSON");
                assert_eq!(language.plain_text(&text), expected, "{json}");
            }
            let styled: mcrs_minecraft_item::Text<mcrs_minecraft_registries::Named> =
                serde_json::from_str(r#"{"keybind":"key.jump","color":"red","extra":["!"]}"#)
                    .expect("valid text JSON");
            let spans = crate::text::text_spans(&styled, language, WHITE);
            assert_eq!(
                spans,
                [Span::new("Space", 0xFFFF_5555), Span::new("!", 0xFFFF_5555),]
            );
        }
    }

    #[test]
    fn default_key_bindings_are_sorted_and_unique() {
        assert!(DEFAULT_KEY_BINDINGS.windows(2).all(|pair| {
            let (Some(left), Some(right)) = (pair.first(), pair.get(1)) else {
                return false;
            };
            left.0 < right.0
        }));
        let empty = ClientLanguage::from_json(br"{}");
        assert_eq!(empty.keybind_label("key.jump"), Some("key.keyboard.space"));
        assert_eq!(empty.keybind_label("key.forward"), Some("W"));
        assert_eq!(empty.keybind_label("key.missing"), None);
    }

    #[test]
    fn positional_and_escaped_placeholders() {
        let language = ClientLanguage(
            Language::from_json(br#"{"k":"%2$s then %1$s at 100%%"}"#).expect("valid JSON"),
        );
        assert_eq!(
            language.translate(
                "k",
                WHITE,
                &[vec![Span::new("a", AQUA)], vec![Span::new("b", AQUA)]]
            ),
            [
                Span::new("b", AQUA),
                Span::new(" then ", WHITE),
                Span::new("a", AQUA),
                Span::new(" at 100%", WHITE),
            ]
        );
        assert_eq!(language.get("missing.key"), "missing.key");
    }

    fn pack(id: &str, files: &[(&str, &str)]) -> PackContents {
        PackContents {
            id: id.to_owned(),
            files: files
                .iter()
                .map(|(path, text)| (format!("assets/{path}"), text.as_bytes().to_vec()))
                .collect(),
        }
    }

    const FOO: &str = "foo/lang/en_us.json";
    const A_B: &str = "a-b/lang/en_us.json";
    const A: &str = "a/lang/en_us.json";
    struct Case {
        packs: &'static [&'static [(&'static str, &'static str)]],
        entries: &'static [(&'static str, &'static str)],
        skipped: &'static [(&'static str, &'static str)],
    }

    fn stacked(packs: &[&[(&str, &str)]]) -> PackFiles {
        let mut packs = packs
            .iter()
            .enumerate()
            .map(|(index, files)| pack(&format!("pack{index}"), files));
        let base = packs.next().unwrap().files;
        let StackedFiles { files, diagnostics } = PackFiles::from_packs(base, packs.collect());
        assert_eq!(diagnostics, []);
        files
    }

    fn language(entries: &[(&str, &str)]) -> ClientLanguage {
        let entries: BTreeMap<&str, &str> = entries.iter().copied().collect();
        ClientLanguage::from_json(&serde_json::to_vec(&entries).unwrap())
    }

    #[test]
    fn the_language_files_of_packs_and_namespaces_combine() {
        let cases = [
            Case {
                packs: &[
                    &[(EN_US, r#"{"a":"A0","b":"B0"}"#)],
                    &[(EN_US, r#"{"a":"A1","c":"C1"}"#)],
                ],
                entries: &[("a", "A1"), ("b", "B0"), ("c", "C1")],
                skipped: &[],
            },
            Case {
                packs: &[
                    &[(EN_US, r#"{"a":"base"}"#), (FOO, r#"{"a":"foo"}"#)],
                    &[(EN_US, r#"{"a":"above"}"#)],
                ],
                entries: &[("a", "foo")],
                skipped: &[],
            },
            Case {
                packs: &[&[(A_B, r#"{"a":"a-b"}"#), (A, r#"{"a":"a"}"#)]],
                entries: &[("a", "a-b")],
                skipped: &[],
            },
            Case {
                packs: &[
                    &[(EN_US, r#"{"a":"A0","b":"B0"}"#)],
                    &[(EN_US, r#"{"a":"A1","b":null}"#)],
                    &[(EN_US, r#"{"b":"B2"}"#)],
                ],
                entries: &[("a", "A0"), ("b", "B2")],
                skipped: &[(EN_US, "pack1")],
            },
            Case {
                packs: &[
                    &[(EN_US, r#"{"a":"A0"}"#)],
                    &[(FOO, "")],
                    &[(EN_US, "[]")],
                    &[(EN_US, r#"{"a":{}}"#)],
                    &[(EN_US, r#"{"a":[]}"#)],
                ],
                entries: &[("a", "A0")],
                skipped: &[
                    (EN_US, "pack2"),
                    (EN_US, "pack3"),
                    (EN_US, "pack4"),
                    (FOO, "pack1"),
                ],
            },
            Case {
                packs: &[&[(EN_US, r#"{"a": 1.50 ,"b":-1e2,"c":true,"d":"\u0041\n"}"#)]],
                entries: &[("a", "1.50"), ("b", "-1e2"), ("c", "true"), ("d", "A\n")],
                skipped: &[],
            },
            Case {
                packs: &[
                    &[(EN_US, r#"{"menu.custom_options":"O","menu.custom":"C"}"#)],
                    &[(
                        EN_US,
                        r#"{"menu.custom_options":"X","menu.custom_screen_info.title":"X","menu.custom":"D"}"#,
                    )],
                ],
                entries: &[("menu.custom_options", "O"), ("menu.custom", "D")],
                skipped: &[],
            },
            Case {
                packs: &[
                    &[
                        (EN_US, r#"{"old":"0","new":"n","gone":"g","same":"s"}"#),
                        (
                            DEPRECATED_LANGUAGE,
                            r#"{"removed":["gone"],"renamed":{"old":"new","same":"same","absent":"dropped"}}"#,
                        ),
                    ],
                    &[
                        (EN_US, r#"{"old":"1","new":"n1","gone":"g1","dropped":"d"}"#),
                        (DEPRECATED_LANGUAGE, r#"{"removed":["same"],"renamed":{}}"#),
                    ],
                ],
                entries: &[("new", "1"), ("same", "s")],
                skipped: &[],
            },
            Case {
                packs: &[&[(EN_US, r#"{"a":"A0"}"#), (DEPRECATED_LANGUAGE, "{}")]],
                entries: &[("a", "A0")],
                skipped: &[(DEPRECATED_LANGUAGE, VANILLA_PACK)],
            },
        ];
        for (number, case) in cases.into_iter().enumerate() {
            let loaded = ClientLanguage::load(&stacked(case.packs)).unwrap();
            assert_eq!(loaded.language, language(case.entries), "case {number}");
            let skipped: Vec<(&str, &str)> = loaded
                .skipped
                .iter()
                .map(|error| (error.file.as_str(), error.pack.as_str()))
                .collect();
            assert_eq!(skipped, case.skipped, "case {number}");
        }
    }

    #[test]
    fn a_pack_that_hides_every_language_file_leaves_the_base_language() {
        let major = mcrs_minecraft_core::VERSION.pack_version.resource_major;
        let filter = format!(
            r#"{{"pack":{{"description":"x","min_format":{major},"max_format":{major}}},"filter":{{"block":[{{"path":"^lang/"}}]}}}}"#
        );
        let mut above = pack("above", &[]);
        above
            .files
            .push(("pack.mcmeta".to_owned(), filter.into_bytes()));
        let base = pack(
            "base",
            &[
                (EN_US, r#"{"old":"0","gone":"g"}"#),
                (
                    DEPRECATED_LANGUAGE,
                    r#"{"removed":["gone"],"renamed":{"old":"new"}}"#,
                ),
            ],
        );
        let StackedFiles { files, diagnostics } = PackFiles::from_packs(base.files, vec![above]);
        assert_eq!(diagnostics, []);
        assert_eq!(files.stack(EN_US), []);
        let loaded = ClientLanguage::load(&files).unwrap();
        assert_eq!(loaded.skipped, []);
        assert_eq!(loaded.language, language(&[("new", "0")]));
    }

    #[test]
    fn packs_without_a_language_file_have_no_language() {
        assert_eq!(
            ClientLanguage::load(&PackFiles::default()).unwrap_err(),
            PackError::Missing {
                path: EN_US.to_owned()
            }
        );
    }
}
