use crate::Text;
use crate::component::common::{BoundedString, Filterable};
use crate::component::{WritableBookContent, WrittenBookContent};
use crate::harness::Sample;
use mcrs_minecraft_core::Bounded;
use mcrs_minecraft_core::codec;
use mcrs_minecraft_nbt::{BYTE_ID, COMPOUND_ID, INT_ID, LIST_ID, STRING_ID};
use mcrs_minecraft_text::IntoText;

impl Sample for WritableBookContent {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if !self.pages.0.is_empty() {
            tags.push(("pages", LIST_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            WritableBookContent::default(),
            WritableBookContent {
                pages: Bounded(vec![
                    Filterable::pass_through(BoundedString("hello".into())),
                    Filterable {
                        raw: BoundedString("raw".into()),
                        filtered: Some(BoundedString("filtered".into())),
                    },
                ]),
            },
        ]
    }
}

impl Sample for WrittenBookContent {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![
            ("", COMPOUND_ID),
            ("title", COMPOUND_ID),
            ("title.raw", STRING_ID),
            ("author", STRING_ID),
        ];
        if !self.pages.is_empty() {
            tags.extend([
                ("generation", INT_ID),
                ("pages", LIST_ID),
                ("resolved", BYTE_ID),
            ]);
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            WrittenBookContent {
                title: Filterable::pass_through(BoundedString("T".into())),
                author: "me".into(),
                generation: codec::Bounded(0),
                pages: Vec::new(),
                resolved: false,
            },
            WrittenBookContent {
                title: Filterable {
                    raw: BoundedString("Title".into()),
                    filtered: Some(BoundedString("Filt".into())),
                },
                author: "author".into(),
                generation: codec::Bounded(2),
                pages: vec![
                    Filterable::pass_through(Text::text("page")),
                    Filterable {
                        raw: "a".bold(),
                        filtered: Some(Text::text("b")),
                    },
                ],
                resolved: true,
            },
        ]
    }
}
