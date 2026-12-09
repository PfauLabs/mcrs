use crate::Text;
use crate::component::{
    BundleContents, ChargedProjectiles, Container, CustomName, Damage, MaxStackSize,
    PotDecorations, SulfurCubeContent, Unbreakable, UseRemainder,
};
use crate::harness::{Sample, entry};
use crate::patch::ComponentPatch;
use crate::stack::Template;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_nbt::{COMPOUND_ID, INT_ID, LIST_ID, STRING_ID};

impl Sample for UseRemainder {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        template_tags(&self.0)
    }

    fn samples() -> Vec<Self> {
        templates().into_iter().map(UseRemainder).collect()
    }
}

impl Sample for SulfurCubeContent {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        template_tags(&self.0)
    }

    fn samples() -> Vec<Self> {
        templates().into_iter().map(SulfurCubeContent).collect()
    }
}

impl Sample for ChargedProjectiles {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", LIST_ID)]
    }

    fn samples() -> Vec<Self> {
        vec![
            ChargedProjectiles::default(),
            ChargedProjectiles::new(vec![plain("apple", 1)]).unwrap(),
            ChargedProjectiles::new(templates()).unwrap(),
        ]
    }
}

impl Sample for BundleContents {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", LIST_ID)]
    }

    fn samples() -> Vec<Self> {
        let mut inner = ComponentPatch::EMPTY;
        inner.set(BundleContents(vec![plain("stone", 1)]));
        let nested = Template::new(entry("bundle"), 1, inner).unwrap();
        vec![
            BundleContents::default(),
            BundleContents(vec![plain("stone", 64), nested, plain("apple", 99)]),
            BundleContents(templates()),
        ]
    }
}

impl Sample for PotDecorations {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        for (name, side) in [
            ("back", &self.back),
            ("left", &self.left),
            ("right", &self.right),
            ("front", &self.front),
        ] {
            if side.is_some() {
                tags.push((name, COMPOUND_ID));
            }
        }
        if self.front.as_deref().is_some_and(|t| t.0.count.0 != 1) {
            tags.push(("front.count", INT_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            PotDecorations::default(),
            PotDecorations {
                back: Some(Box::new(plain("stone", 1))),
                right: Some(Box::new(patched_sword())),
                ..Default::default()
            },
            PotDecorations {
                back: Some(Box::new(plain("stone", 1))),
                left: Some(Box::new(plain("stone", 1))),
                right: Some(Box::new(plain("stone", 1))),
                front: Some(Box::new(plain("apple", 2))),
            },
        ]
    }
}

impl Sample for Container {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", LIST_ID)]
    }

    fn samples() -> Vec<Self> {
        vec![
            Container::default(),
            Container::new(vec![Some(plain("stone", 1))]).unwrap(),
            Container::new(vec![
                Some(plain("stone", 64)),
                None,
                None,
                Some(patched_sword()),
            ])
            .unwrap(),
        ]
    }
}

fn plain(path: &str, count: i32) -> Template {
    Template::new(entry(path), count, ComponentPatch::EMPTY).unwrap()
}

fn patched_sword() -> Template {
    let mut patch = ComponentPatch::EMPTY;
    patch.set(MaxStackSize(mcrs_minecraft_codec::Bounded(16)));
    patch.set(Damage(mcrs_minecraft_codec::Bounded(7)));
    patch.set(CustomName(Text::text("named")));
    patch.set(Unbreakable);
    patch.remove(DataComponentType::RepairCost);
    Template::new(entry("diamond_sword"), 3, patch).unwrap()
}

fn template_tags(template: &Template) -> Vec<(&'static str, u8)> {
    let mut tags = vec![("", COMPOUND_ID), ("id", STRING_ID)];
    if template.0.count.0 != 1 {
        tags.push(("count", INT_ID));
    }
    if !template.0.components.is_empty() {
        tags.push(("components", COMPOUND_ID));
    }
    tags
}

fn templates() -> Vec<Template> {
    vec![plain("stone", 1), plain("apple", 99), patched_sword()]
}
