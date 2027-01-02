use mcrs_minecraft_item_model::item_model_bake::{BakedItems, BakedNode, ItemModels, bake_all};
use mcrs_minecraft_item_model::item_model_error::ItemProblemCause;
use mcrs_minecraft_model_file::content_error::{ContentError, ContentErrorKind};
use mcrs_minecraft_resource_fixtures::resource_set;
use mcrs_minecraft_resource_set::atlas::SpriteRegistry;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use mcrs_minecraft_resource_set::sprite_atlas::MISSING_SPRITE;

#[derive(Debug, PartialEq)]
enum Drawn {
    NotLoaded,
    Textures(Vec<&'static str>),
}

#[derive(Debug, PartialEq)]
enum Reported {
    Nothing,
    InvalidId,
    File,
    Texture,
}

const STICK: &str = "minecraft:item/stick";
const APPLE: &str = "minecraft:item/apple";

fn drawn_by(models: &ItemModels, id_of: &mut impl FnMut(&str) -> u16, id: &str) -> Drawn {
    match models.by_id.iter().find(|(key, _)| key.as_str() == id) {
        None => Drawn::NotLoaded,
        Some((_, BakedNode::Model { model, .. })) => {
            let mut used: Vec<u16> = models
                .model(*model)
                .unwrap()
                .quads
                .iter()
                .map(|quad| quad.sprite)
                .collect();
            used.dedup();
            let known = [MISSING_SPRITE, STICK, APPLE];
            Drawn::Textures(
                used.iter()
                    .filter_map(|sprite| known.into_iter().find(|name| id_of(name) == *sprite))
                    .collect(),
            )
        }
        Some((_, other)) => panic!("{id} is {other:?}"),
    }
}

#[test]
fn each_item_bakes_on_its_own() {
    let corpus = resource_set();
    let copied = [
        "minecraft/textures/item/stick.png",
        "minecraft/textures/item/apple.png",
    ]
    .map(|path| (path.to_owned(), corpus.get(path).unwrap().to_vec()));
    let item = |model: &str| {
        format!(r#"{{"model": {{"type": "minecraft:model", "model": "t:{model}"}}}}"#)
    };
    let model = |first: &str| {
        format!(
            r#"{{"parent": "minecraft:builtin/generated", "textures": {{"layer0": "{first}", "layer1": "{APPLE}"}}}}"#
        )
    };
    let written = [
        ("t/models/whole.json", model(STICK)),
        ("t/models/lacking.json", model("t:item/absent")),
        ("t/items/broken.json", "{".to_owned()),
        ("t/items/no_model.json", item("nowhere")),
        ("t/items/Invalid.json", item("whole")),
        ("t/items/lacking.json", item("lacking")),
        ("t/items/lacking_again.json", item("lacking")),
        ("t/items/whole.json", item("whole")),
    ]
    .map(|(path, text)| (path.to_owned(), text.into_bytes()));
    let pack = ResourceSet::from_files(copied.into_iter().chain(written)).unwrap();
    let mut sprites = SpriteRegistry::default();
    let BakedItems {
        models,
        problems,
        content_errors,
        colormap_errors,
    } = bake_all(&pack, &mut sprites).unwrap();
    assert_eq!(
        colormap_errors.len(),
        1,
        "the pack has no grass colormap, and each item still bakes"
    );
    assert_eq!(
        content_errors,
        [ContentError {
            path: "t/models/nowhere.json".to_owned(),
            pack: None,
            kind: ContentErrorKind::NoModel,
        }]
    );
    let mut id_of = |texture: &str| sprites.intern(&pack, texture).unwrap();

    let cases: [(&str, Drawn, Reported); 6] = [
        (
            "t:no_model",
            Drawn::Textures(vec![MISSING_SPRITE]),
            Reported::Nothing,
        ),
        ("t:broken", Drawn::NotLoaded, Reported::File),
        ("t:Invalid", Drawn::NotLoaded, Reported::InvalidId),
        (
            "t:lacking",
            Drawn::Textures(vec![MISSING_SPRITE, APPLE]),
            Reported::Texture,
        ),
        (
            "t:lacking_again",
            Drawn::Textures(vec![MISSING_SPRITE, APPLE]),
            Reported::Texture,
        ),
        (
            "t:whole",
            Drawn::Textures(vec![STICK, APPLE]),
            Reported::Nothing,
        ),
    ];
    for (id, drawn, reported) in cases {
        assert_eq!(drawn_by(&models, &mut id_of, id), drawn, "{id}");
        let causes: Vec<Reported> = problems
            .iter()
            .filter(|problem| problem.id == id)
            .map(|problem| match problem.cause {
                ItemProblemCause::InvalidId(_) => Reported::InvalidId,
                ItemProblemCause::File(_) => Reported::File,
                ItemProblemCause::Texture(_) => Reported::Texture,
                _ => panic!("{problem}"),
            })
            .collect();
        let expected: Vec<Reported> = Some(reported)
            .filter(|reported| *reported != Reported::Nothing)
            .into_iter()
            .collect();
        assert_eq!(causes, expected, "{id}");
    }
}
