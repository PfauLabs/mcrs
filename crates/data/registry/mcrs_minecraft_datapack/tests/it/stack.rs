use std::collections::BTreeSet;
use std::fs;

use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_datapack::{
    AvailablePack, Features, KnownPack, Level, PackDiagnostic, PackFiles, PackSelection, PackType,
    SelectedStack, StackMode, pack_stack,
};

use mcrs_minecraft_client_jar::vanilla_dir;

use crate::{META, rl};

fn features(world: Option<&[&str]>) -> Features {
    Features {
        known: vec![rl("vanilla"), rl("trade_rebalance"), rl("t:extra")],
        vanilla: vec![rl("vanilla")],
        world: world.map(|w| w.iter().map(|f| rl(f)).collect()),
    }
}

fn selection(enabled: &[&str], disabled: &[&str]) -> PackSelection {
    PackSelection {
        enabled: enabled
            .iter()
            .map(std::string::ToString::to_string)
            .collect(),
        disabled: disabled
            .iter()
            .map(std::string::ToString::to_string)
            .collect(),
    }
}

const EXTRA: &str = r#"{"pack":{"description":"x","min_format":122,"max_format":122},"features":{"enabled":["t:extra"]}}"#;

struct Case {
    name: &'static str,
    selection: PackSelection,
    available: Vec<AvailablePack>,
    world_features: Option<&'static [&'static str]>,
    mode: StackMode,
    stack: &'static [&'static str],
    diagnostics: Vec<(PackDiagnostic, Level)>,
}

fn assert_stacks(cases: Vec<Case>) {
    for case in cases {
        let SelectedStack { stack, diagnostics } = pack_stack(
            PackType::Data,
            &case.selection,
            &case.available,
            &features(case.world_features),
            case.mode,
        );
        let ids: Vec<&str> = stack
            .packs()
            .iter()
            .map(mcrs_minecraft_datapack::StackedPack::id)
            .collect();
        assert_eq!(ids, case.stack, "{}", case.name);
        let found: Vec<(PackDiagnostic, Level)> =
            diagnostics.iter().map(|d| (d.clone(), d.level())).collect();
        assert_eq!(found, case.diagnostics, "{}", case.name);
    }
}

#[test]
fn stack_is_built_from_the_selection_then_new_packs_in_id_order() {
    assert_stacks(vec![
        Case {
            name: "a new directory is appended above the selection",
            selection: selection(&["vanilla", "file/b"], &[]),
            available: vec![
                AvailablePack::vanilla(),
                AvailablePack::directory("b", META),
                AvailablePack::directory("a", META),
            ],
            world_features: Some(&["vanilla"]),
            mode: StackMode::Normal,
            stack: &["vanilla", "file/b", "file/a"],
            diagnostics: vec![(
                PackDiagnostic::PackFound {
                    pack: "file/a".into(),
                },
                Level::Info,
            )],
        },
        Case {
            name: "new packs append in ascending id with the zip name kept whole",
            selection: selection(&["vanilla"], &[]),
            available: vec![
                AvailablePack::vanilla(),
                AvailablePack::directory("b", META),
                AvailablePack::zip("a.zip", Some(META.into())),
            ],
            world_features: None,
            mode: StackMode::Normal,
            stack: &["vanilla", "file/a.zip", "file/b"],
            diagnostics: vec![
                (
                    PackDiagnostic::PackFound {
                        pack: "file/a.zip".into(),
                    },
                    Level::Info,
                ),
                (
                    PackDiagnostic::PackFound {
                        pack: "file/b".into(),
                    },
                    Level::Info,
                ),
            ],
        },
        Case {
            name: "an unavailable selected pack is dropped as missing",
            selection: selection(&["vanilla", "file/gone"], &[]),
            available: vec![AvailablePack::vanilla()],
            world_features: None,
            mode: StackMode::Normal,
            stack: &["vanilla"],
            diagnostics: vec![(
                PackDiagnostic::MissingPack {
                    pack: "file/gone".into(),
                },
                Level::Warning,
            )],
        },
        Case {
            name: "safe mode keeps only the built-in pack",
            selection: selection(&["vanilla", "file/a"], &[]),
            available: vec![
                AvailablePack::vanilla(),
                AvailablePack::directory("a", META),
            ],
            world_features: None,
            mode: StackMode::Safe,
            stack: &["vanilla"],
            diagnostics: vec![],
        },
        Case {
            name: "an empty stack falls back to the built-in pack",
            selection: selection(&[], &["vanilla", "file/a"]),
            available: vec![
                AvailablePack::vanilla(),
                AvailablePack::directory("a", META),
            ],
            world_features: None,
            mode: StackMode::Normal,
            stack: &["vanilla"],
            diagnostics: vec![(PackDiagnostic::EmptyStack, Level::Info)],
        },
    ]);
}

#[test]
fn world_features_gate_which_packs_join_the_stack() {
    assert_stacks(vec![
        Case {
            name: "packs requesting a feature the world lacks are removed or not appended",
            selection: selection(&["vanilla", "file/sel"], &[]),
            available: vec![
                AvailablePack::vanilla(),
                AvailablePack::directory("sel", EXTRA),
                AvailablePack::directory("new", EXTRA),
            ],
            world_features: Some(&["vanilla"]),
            mode: StackMode::Normal,
            stack: &["vanilla"],
            diagnostics: vec![
                (
                    PackDiagnostic::PackFeaturesDisabled {
                        pack: "file/sel".into(),
                        features: vec![rl("t:extra")],
                    },
                    Level::Warning,
                ),
                (
                    PackDiagnostic::PackNotAppended {
                        pack: "file/new".into(),
                        features: vec![rl("t:extra")],
                    },
                    Level::Info,
                ),
            ],
        },
        Case {
            name: "a pack listed as disabled skips the feature check",
            selection: selection(&["vanilla", "file/sel"], &["file/sel"]),
            available: vec![
                AvailablePack::vanilla(),
                AvailablePack::directory("sel", EXTRA),
            ],
            world_features: Some(&["vanilla"]),
            mode: StackMode::Normal,
            stack: &["vanilla", "file/sel"],
            diagnostics: vec![],
        },
    ]);
}

#[test]
fn feature_packs_join_only_for_a_world_feature_no_pack_provides() {
    let trade = fs::read(
        vanilla_dir()
            .expect("the vanilla data pack is installed")
            .join("datapacks/trade_rebalance/pack.mcmeta"),
    )
    .unwrap();
    assert_stacks(vec![
        Case {
            name: "a world feature no selected pack provides appends its feature pack",
            selection: selection(&["vanilla"], &[]),
            available: vec![
                AvailablePack::vanilla(),
                AvailablePack::feature("trade_rebalance", trade.clone()),
                AvailablePack::feature("t_extra", EXTRA),
            ],
            world_features: Some(&["vanilla", "trade_rebalance"]),
            mode: StackMode::Normal,
            stack: &["vanilla", "trade_rebalance"],
            diagnostics: vec![(
                PackDiagnostic::FeaturePackAppended {
                    pack: "trade_rebalance".into(),
                },
                Level::Info,
            )],
        },
        Case {
            name: "a selected feature pack is not appended twice",
            selection: selection(&["vanilla", "trade_rebalance"], &[]),
            available: vec![
                AvailablePack::vanilla(),
                AvailablePack::feature("trade_rebalance", trade.clone()),
                AvailablePack::feature("t_extra", EXTRA),
            ],
            world_features: Some(&["vanilla", "trade_rebalance", "t:extra"]),
            mode: StackMode::Normal,
            stack: &["vanilla", "trade_rebalance", "t_extra"],
            diagnostics: vec![(
                PackDiagnostic::FeaturePackAppended {
                    pack: "t_extra".into(),
                },
                Level::Info,
            )],
        },
        Case {
            name: "feature packs are not appended while every world feature is provided",
            selection: selection(&["vanilla", "file/sel"], &[]),
            available: vec![
                AvailablePack::vanilla(),
                AvailablePack::directory("sel", EXTRA),
                AvailablePack::feature("t_extra", EXTRA),
            ],
            world_features: Some(&["vanilla", "t:extra"]),
            mode: StackMode::Normal,
            stack: &["vanilla", "file/sel"],
            diagnostics: vec![],
        },
        Case {
            name: "a feature pack is never appended as a new pack",
            selection: selection(&["vanilla"], &[]),
            available: vec![
                AvailablePack::vanilla(),
                AvailablePack::feature("trade_rebalance", trade.clone()),
            ],
            world_features: None,
            mode: StackMode::Normal,
            stack: &["vanilla"],
            diagnostics: vec![],
        },
    ]);
}

#[test]
fn enabled_features_are_the_union_of_the_stack_and_the_world() {
    let cases: [(Option<&[&str]>, &[&str]); 2] = [
        (None, &["t:extra", "vanilla"]),
        (
            Some(&["vanilla", "t:extra", "trade_rebalance"]),
            &["t:extra", "trade_rebalance", "vanilla"],
        ),
    ];
    for (world, expected) in cases {
        let SelectedStack { stack, .. } = pack_stack(
            PackType::Data,
            &selection(&["vanilla", "file/a"], &[]),
            &[
                AvailablePack::vanilla(),
                AvailablePack::directory("a", EXTRA),
            ],
            &features(world),
            StackMode::Normal,
        );
        assert_eq!(stack.packs()[1].features(), [rl("t:extra")]);
        let enabled: BTreeSet<_> = stack.enabled_features().iter().cloned().collect();
        let expected: BTreeSet<_> = expected.iter().map(|f| rl(f)).collect();
        assert_eq!(enabled, expected, "{world:?}");
    }
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Available,
    AvailableWithWarning,
    OverlaySkipped,
    FilterIgnored,
    Unavailable,
}

fn assert_metadata_outcomes(pack_type: PackType, cases: &[(&str, Option<&str>, Outcome)]) {
    for &(name, meta, ref outcome) in cases {
        let pack = AvailablePack::zip("p.zip", meta.map(|m| m.as_bytes().to_vec()));
        let SelectedStack { stack, diagnostics } = pack_stack(
            pack_type,
            &selection(&["vanilla", "file/p.zip"], &[]),
            &[AvailablePack::vanilla(), pack],
            &features(None),
            StackMode::Normal,
        );
        let available = stack.packs().iter().any(|pack| pack.id() == "file/p.zip");
        let about_pack: Vec<&PackDiagnostic> = diagnostics
            .iter()
            .filter(|d| {
                matches!(d,
                    PackDiagnostic::UnknownCompatibility { pack, .. }
                    | PackDiagnostic::UnavailablePack { pack, .. }
                    | PackDiagnostic::OverlaySkipped { pack, .. }
                    | PackDiagnostic::FilterIgnored { pack, .. } if pack == "file/p.zip")
            })
            .collect();
        let observed = match (available, about_pack.as_slice()) {
            (true, []) => Outcome::Available,
            (true, [PackDiagnostic::UnknownCompatibility { .. }]) => Outcome::AvailableWithWarning,
            (true, [PackDiagnostic::OverlaySkipped { .. }]) => Outcome::OverlaySkipped,
            (true, [PackDiagnostic::FilterIgnored { .. }]) => Outcome::FilterIgnored,
            (false, [PackDiagnostic::UnavailablePack { .. }]) => Outcome::Unavailable,
            other => panic!("{name}: unexpected {other:?}"),
        };
        let level = match outcome {
            Outcome::FilterIgnored => Level::Error,
            _ => Level::Warning,
        };
        assert!(
            about_pack.iter().all(|d| d.level() == level),
            "{name}: {about_pack:?}"
        );
        assert_eq!(&observed, outcome, "{pack_type:?}: {name}");
    }
}

#[test]
fn pack_metadata_shape_decides_availability() {
    assert_metadata_outcomes(
        PackType::Data,
        &[
            (
                "an unknown feature makes the pack unavailable",
                Some(
                    r#"{"pack":{"description":"x","min_format":122,"max_format":122},"features":{"enabled":["t:none"]}}"#,
                ),
                Outcome::Unavailable,
            ),
            ("invalid JSON", Some("{"), Outcome::Unavailable),
            (
                "a root that is not an object",
                Some("[]"),
                Outcome::Unavailable,
            ),
            (
                "no pack section",
                Some(r#"{"filter":{"block":[]}}"#),
                Outcome::Unavailable,
            ),
            (
                "an invalid description",
                Some(r#"{"pack":{"description":null,"min_format":122,"max_format":122}}"#),
                Outcome::Unavailable,
            ),
            ("a zip without metadata", None, Outcome::Unavailable),
            (
                "unknown fields are ignored",
                Some(
                    r#"{"pack":{"description":"x","min_format":122,"max_format":122,"zzz":1},"zzz":{}}"#,
                ),
                Outcome::Available,
            ),
            (
                "the last value of a repeated key counts",
                Some(r#"{"pack":3,"pack":{"description":"x","min_format":122,"max_format":122}}"#),
                Outcome::Available,
            ),
            (
                "an earlier value of a repeated key does not count",
                Some(r#"{"pack":{"description":"x","min_format":122,"max_format":122},"pack":3}"#),
                Outcome::Unavailable,
            ),
            (
                "a features section that is not a list",
                Some(
                    r#"{"pack":{"description":"x","min_format":122,"max_format":122},"features":{"enabled":3}}"#,
                ),
                Outcome::Unavailable,
            ),
            (
                "an overlay directory with a slash",
                Some(
                    r#"{"pack":{"description":"x","min_format":122,"max_format":122},"overlays":{"entries":[{"directory":"a/b","min_format":122,"max_format":122}]}}"#,
                ),
                Outcome::Unavailable,
            ),
            (
                "an overlay without a format is skipped",
                Some(
                    r#"{"pack":{"description":"x","min_format":122,"max_format":122},"overlays":{"entries":[{"directory":"o"}]}}"#,
                ),
                Outcome::OverlaySkipped,
            ),
            (
                "an overlay with only formats above the last legacy format",
                Some(
                    r#"{"pack":{"description":"x","min_format":122,"max_format":122},"overlays":{"entries":[{"directory":"o","formats":122}]}}"#,
                ),
                Outcome::Unavailable,
            ),
        ],
    );
}

#[test]
fn pack_format_range_decides_compatibility_warning() {
    assert_metadata_outcomes(
        PackType::Data,
        &[
            (
                "an out of range pack is still available",
                Some(r#"{"pack":{"description":"x","min_format":[100],"max_format":[110]}}"#),
                Outcome::Available,
            ),
            (
                "a minimum without a maximum warns",
                Some(r#"{"pack":{"description":"x","min_format":[122,1]}}"#),
                Outcome::AvailableWithWarning,
            ),
            (
                "a legacy range above 81 warns",
                Some(
                    r#"{"pack":{"description":"x","min_format":122,"max_format":122,"supported_formats":[1,200]}}"#,
                ),
                Outcome::AvailableWithWarning,
            ),
            (
                "a minimum above the maximum warns",
                Some(r#"{"pack":{"description":"x","min_format":122,"max_format":100}}"#),
                Outcome::AvailableWithWarning,
            ),
            (
                "a legacy format alone is available",
                Some(r#"{"pack":{"description":"x","pack_format":15}}"#),
                Outcome::Available,
            ),
            (
                "a format above 81 alone warns",
                Some(r#"{"pack":{"description":"x","pack_format":100}}"#),
                Outcome::AvailableWithWarning,
            ),
            (
                "a range reaching 81 without legacy fields warns",
                Some(r#"{"pack":{"description":"x","min_format":80,"max_format":122}}"#),
                Outcome::AvailableWithWarning,
            ),
            (
                "a range reaching 81 with legacy fields is available",
                Some(
                    r#"{"pack":{"description":"x","min_format":80,"max_format":122,"pack_format":90,"supported_formats":[80,122]}}"#,
                ),
                Outcome::Available,
            ),
            (
                "a pack format outside the range warns",
                Some(
                    r#"{"pack":{"description":"x","min_format":100,"max_format":110,"pack_format":120}}"#,
                ),
                Outcome::AvailableWithWarning,
            ),
        ],
    );
}

const SHARED_FORMAT_ROWS: [(&str, Option<&str>, Outcome); 34] = [
    (
        "no format field",
        Some(r#"{"pack":{"description":"x","zzz":1}}"#),
        Outcome::AvailableWithWarning,
    ),
    (
        "a format field of a wrong type",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100,"pack_format":"100"}}"#,
        ),
        Outcome::AvailableWithWarning,
    ),
    (
        "supported formats in reverse order",
        Some(r#"{"pack":{"description":"x","pack_format":20,"supported_formats":[30,20]}}"#),
        Outcome::AvailableWithWarning,
    ),
    (
        "supported formats with a pack format",
        Some(
            r#"{"pack":{"description":"x","pack_format":20,"supported_formats":{"min_inclusive":15,"max_inclusive":30}}}"#,
        ),
        Outcome::Available,
    ),
    (
        "supported formats without a pack format",
        Some(r#"{"pack":{"description":"x","supported_formats":[15,30]}}"#),
        Outcome::AvailableWithWarning,
    ),
    (
        "supported formats that do not start at the minimum",
        Some(
            r#"{"pack":{"description":"x","min_format":20,"max_format":100,"pack_format":30,"supported_formats":[21,100]}}"#,
        ),
        Outcome::AvailableWithWarning,
    ),
    (
        "supported formats that end below the maximum",
        Some(
            r#"{"pack":{"description":"x","min_format":20,"max_format":100,"pack_format":30,"supported_formats":[20,40]}}"#,
        ),
        Outcome::AvailableWithWarning,
    ),
    (
        "a pack format below 15 beside a range",
        Some(
            r#"{"pack":{"description":"x","min_format":10,"max_format":100,"pack_format":14,"supported_formats":[10,100]}}"#,
        ),
        Outcome::AvailableWithWarning,
    ),
    (
        "a range below 15 with a pack format of 15",
        Some(
            r#"{"pack":{"description":"x","min_format":10,"max_format":100,"pack_format":15,"supported_formats":[10,100]}}"#,
        ),
        Outcome::Available,
    ),
    (
        "a pack format below 15 alone",
        Some(r#"{"pack":{"description":"x","pack_format":14}}"#),
        Outcome::Available,
    ),
    (
        "an overlay that breaks a rule outside the current format",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[{"directory":"o","min_format":100}]}}"#,
        ),
        Outcome::Unavailable,
    ),
    (
        "an overlay with formats that no overlay needs",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[{"directory":"o","min_format":100,"max_format":100,"formats":100}]}}"#,
        ),
        Outcome::Unavailable,
    ),
    (
        "an overlay without formats beside a legacy one",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[{"directory":"q","formats":[15,30]},{"directory":"o","min_format":100,"max_format":100}]}}"#,
        ),
        Outcome::Unavailable,
    ),
    (
        "each overlay has formats beside a legacy one",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[{"directory":"q","formats":[15,30]},{"directory":"o","min_format":100,"max_format":100,"formats":100}]}}"#,
        ),
        Outcome::Available,
    ),
    (
        "an overlay without a format field beside a legacy one",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[{"directory":"q","formats":[15,30]},{"directory":"o","pack_format":1}]}}"#,
        ),
        Outcome::OverlaySkipped,
    ),
    (
        "an overlay without a directory",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[{"min_format":100,"max_format":100}]}}"#,
        ),
        Outcome::Unavailable,
    ),
    (
        "an invalid directory without a format field",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[{"directory":"a/b"}]}}"#,
        ),
        Outcome::Unavailable,
    ),
    (
        "an overlays section without entries",
        Some(r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{}}"#),
        Outcome::Unavailable,
    ),
    (
        "an overlay that is not an object",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[1]}}"#,
        ),
        Outcome::Unavailable,
    ),
    (
        "an overlay with an empty directory",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[{"directory":"","min_format":100,"max_format":100}]}}"#,
        ),
        Outcome::Unavailable,
    ),
    (
        "an overlay in the parent directory",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[{"directory":"..","min_format":100,"max_format":100}]}}"#,
        ),
        Outcome::Unavailable,
    ),
    (
        "an overlay in the pack directory itself",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[{"directory":".","min_format":100,"max_format":100}]}}"#,
        ),
        Outcome::Available,
    ),
    (
        "a null overlays section",
        Some(r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":null}"#),
        Outcome::Unavailable,
    ),
    (
        "a null features section",
        Some(r#"{"pack":{"description":"x","min_format":100,"max_format":100},"features":null}"#),
        Outcome::Unavailable,
    ),
    (
        "a features section without enabled",
        Some(r#"{"pack":{"description":"x","min_format":100,"max_format":100},"features":{}}"#),
        Outcome::Unavailable,
    ),
    (
        "a null list of features",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"features":{"enabled":null}}"#,
        ),
        Outcome::Unavailable,
    ),
    (
        "a null filter section",
        Some(r#"{"pack":{"description":"x","min_format":100,"max_format":100},"filter":null}"#),
        Outcome::FilterIgnored,
    ),
    (
        "a filter section without block",
        Some(r#"{"pack":{"description":"x","min_format":100,"max_format":100},"filter":{}}"#),
        Outcome::FilterIgnored,
    ),
    (
        "a null list of filter patterns",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"filter":{"block":null}}"#,
        ),
        Outcome::FilterIgnored,
    ),
    (
        "a null filter pattern",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"filter":{"block":[null]}}"#,
        ),
        Outcome::FilterIgnored,
    ),
    (
        "null fields of a filter pattern",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"filter":{"block":[{"namespace":null,"path":null}]}}"#,
        ),
        Outcome::Available,
    ),
    (
        "null format fields beside a range",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100,"pack_format":null,"supported_formats":null}}"#,
        ),
        Outcome::Available,
    ),
    (
        "a null inside a format array",
        Some(r#"{"pack":{"description":"x","min_format":[100,null],"max_format":100}}"#),
        Outcome::AvailableWithWarning,
    ),
    (
        "a broken pack section beside a broken overlay",
        Some(
            r#"{"pack":{"description":"x","zzz":1},"overlays":{"entries":[{"directory":"o","min_format":100}]}}"#,
        ),
        Outcome::Unavailable,
    ),
];

const ARRAY_ROWS: [(&str, Option<&str>, Outcome); 7] = [
    (
        "an array in place of the root",
        Some(r#"[{"description":"x","min_format":100,"max_format":100}]"#),
        Outcome::Unavailable,
    ),
    (
        "an array in place of the pack section",
        Some(r#"{"pack":["x",null,null,100,100]}"#),
        Outcome::Unavailable,
    ),
    (
        "an array in place of the features section",
        Some(r#"{"pack":{"description":"x","min_format":100,"max_format":100},"features":[[]]}"#),
        Outcome::Unavailable,
    ),
    (
        "an array in place of the overlays section",
        Some(r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":[[]]}"#),
        Outcome::Unavailable,
    ),
    (
        "an array in place of an overlay entry",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[["o",null,100,100]]}}"#,
        ),
        Outcome::Unavailable,
    ),
    (
        "an array in place of the filter section",
        Some(r#"{"pack":{"description":"x","min_format":100,"max_format":100},"filter":[[]]}"#),
        Outcome::FilterIgnored,
    ),
    (
        "an array in place of a filter pattern",
        Some(
            r#"{"pack":{"description":"x","min_format":100,"max_format":100},"filter":{"block":[["foo","a"]]}}"#,
        ),
        Outcome::FilterIgnored,
    ),
];

#[test]
fn an_array_in_place_of_an_object_is_malformed() {
    assert_metadata_outcomes(PackType::Data, &ARRAY_ROWS);
}

#[test]
fn format_rules_decide_the_outcome_for_both_pack_types() {
    assert_metadata_outcomes(PackType::Data, &SHARED_FORMAT_ROWS);
    assert_metadata_outcomes(PackType::Resource, &SHARED_FORMAT_ROWS);
    assert_metadata_outcomes(
        PackType::Data,
        &[
            (
                "a pack format of 70 alone",
                Some(r#"{"pack":{"description":"x","pack_format":70}}"#),
                Outcome::Available,
            ),
            (
                "a range from 70 without legacy fields",
                Some(r#"{"pack":{"description":"x","min_format":70,"max_format":100}}"#),
                Outcome::AvailableWithWarning,
            ),
            (
                "supported formats above a range from 70",
                Some(
                    r#"{"pack":{"description":"x","min_format":70,"max_format":100,"pack_format":70,"supported_formats":[70,100]}}"#,
                ),
                Outcome::Available,
            ),
            (
                "supported formats that end at 81",
                Some(
                    r#"{"pack":{"description":"x","min_format":20,"max_format":100,"pack_format":30,"supported_formats":[20,81]}}"#,
                ),
                Outcome::Available,
            ),
            (
                "supported formats that end at 64",
                Some(
                    r#"{"pack":{"description":"x","min_format":20,"max_format":100,"pack_format":30,"supported_formats":[20,64]}}"#,
                ),
                Outcome::AvailableWithWarning,
            ),
            (
                "an overlay with formats up to 81",
                Some(
                    r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[{"directory":"o","formats":[15,81]}]}}"#,
                ),
                Outcome::Available,
            ),
        ],
    );
    assert_metadata_outcomes(
        PackType::Resource,
        &[
            (
                "a pack format of 70 alone",
                Some(r#"{"pack":{"description":"x","pack_format":70}}"#),
                Outcome::AvailableWithWarning,
            ),
            (
                "a range from 70 without legacy fields",
                Some(r#"{"pack":{"description":"x","min_format":70,"max_format":100}}"#),
                Outcome::Available,
            ),
            (
                "supported formats above a range from 70",
                Some(
                    r#"{"pack":{"description":"x","min_format":70,"max_format":100,"pack_format":70,"supported_formats":[70,100]}}"#,
                ),
                Outcome::AvailableWithWarning,
            ),
            (
                "supported formats that end at 81",
                Some(
                    r#"{"pack":{"description":"x","min_format":20,"max_format":100,"pack_format":30,"supported_formats":[20,81]}}"#,
                ),
                Outcome::AvailableWithWarning,
            ),
            (
                "supported formats that end at 64",
                Some(
                    r#"{"pack":{"description":"x","min_format":20,"max_format":100,"pack_format":30,"supported_formats":[20,64]}}"#,
                ),
                Outcome::Available,
            ),
            (
                "an overlay with formats up to 81",
                Some(
                    r#"{"pack":{"description":"x","min_format":100,"max_format":100},"overlays":{"entries":[{"directory":"o","formats":[15,81]}]}}"#,
                ),
                Outcome::Unavailable,
            ),
        ],
    );
}

#[test]
fn known_packs_are_offered_in_stack_order_for_built_in_packs_only() {
    let trade = fs::read(
        vanilla_dir()
            .expect("the vanilla data pack is installed")
            .join("datapacks/trade_rebalance/pack.mcmeta"),
    )
    .unwrap();
    let SelectedStack { stack, .. } = pack_stack(
        PackType::Data,
        &selection(&["vanilla", "file/x", "trade_rebalance"], &[]),
        &[
            AvailablePack::vanilla(),
            AvailablePack::directory("x", META),
            AvailablePack::feature("trade_rebalance", trade),
        ],
        &features(None),
        StackMode::Normal,
    );
    let offered: Vec<&KnownPack> = stack.known_packs().collect();
    let expected = [
        KnownPack {
            namespace: "minecraft".into(),
            id: "core".into(),
            version: VERSION.id.to_owned(),
        },
        KnownPack {
            namespace: "minecraft".into(),
            id: "trade_rebalance".into(),
            version: VERSION.id.to_owned(),
        },
    ];
    assert_eq!(offered, expected.iter().collect::<Vec<_>>());
}

#[test]
fn a_resource_pack_stack_reads_the_assets_root_and_the_resource_format() {
    const FORMAT: &str = r#""min_format":FMT,"max_format":FMT"#;
    let of_format = |text: &str, major: u32| {
        text.replace("FORMAT", &FORMAT.replace("FMT", &major.to_string()))
            .into_bytes()
    };
    let resource = VERSION.pack_version.resource_major;
    let data = VERSION.pack_version.data_major;
    assert_ne!(resource, data);
    let overlay =
        r#"{"pack":{"description":"x",FORMAT},"overlays":{"entries":[{"directory":"o",FORMAT}]}}"#;
    let filter = r#"{"pack":{"description":"x",FORMAT},"filter":{"block":[{"path":"^lang/"}]}}"#;
    let cases: [(&str, Option<Vec<u8>>, &[&str]); 5] = [
        (
            "no metadata",
            None,
            &[
                "vanilla assets/minecraft/lang/a.json",
                "vanilla assets/minecraft/textures/a.png",
                "above assets/minecraft/lang/a.json",
            ],
        ),
        (
            "an overlay of the resource format",
            Some(of_format(overlay, resource)),
            &[
                "vanilla assets/minecraft/lang/a.json",
                "vanilla assets/minecraft/textures/a.png",
                "above o/assets/minecraft/lang/a.json",
            ],
        ),
        (
            "an overlay of the data format",
            Some(of_format(overlay, data)),
            &[
                "vanilla assets/minecraft/lang/a.json",
                "vanilla assets/minecraft/textures/a.png",
                "above assets/minecraft/lang/a.json",
            ],
        ),
        (
            "a filter hides the file of the base pack",
            Some(of_format(filter, resource)),
            &[
                "vanilla assets/minecraft/textures/a.png",
                "above assets/minecraft/lang/a.json",
            ],
        ),
        (
            "invalid metadata",
            Some(b"{".to_vec()),
            &[
                "vanilla assets/minecraft/lang/a.json",
                "vanilla assets/minecraft/textures/a.png",
            ],
        ),
    ];
    for (name, metadata, expected) in cases {
        let SelectedStack { stack, .. } = pack_stack(
            PackType::Resource,
            &selection(&["vanilla", "above"], &[]),
            &[
                AvailablePack::vanilla(),
                AvailablePack::embedded("above", metadata),
            ],
            &Features::vanilla(),
            StackMode::Normal,
        );
        let mut files = PackFiles::default();
        for (pack, path) in [
            ("vanilla", "assets/minecraft/lang/a.json"),
            ("vanilla", "assets/minecraft/textures/a.png"),
            ("vanilla", "data/minecraft/recipe/a.json"),
            ("above", "assets/minecraft/lang/a.json"),
            ("above", "o/assets/minecraft/lang/a.json"),
            ("above", "data/minecraft/recipe/a.json"),
        ] {
            files.insert(pack, path, Vec::new());
        }
        let listing = stack.files(&mut files);
        let visible: Vec<String> = listing
            .visible
            .iter()
            .map(|file| {
                let pack = stack.get(file.pack).map_or("", |pack| pack.id());
                format!("{pack} {}", file.path)
            })
            .collect();
        assert_eq!(visible, expected, "{name}");
    }
}
