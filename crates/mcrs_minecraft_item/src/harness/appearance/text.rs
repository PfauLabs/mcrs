use crate::Text;
use crate::component::enums::DyeColor;
use crate::component::{
    CustomName, ItemModel, ItemName, Lore, NoteBlockSound, SignText, SignTextBack, SignTextFront,
    TooltipStyle,
};
use crate::harness::Sample;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_text::IntoText;

impl Sample for Lore {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", mcrs_minecraft_nbt::LIST_ID)]
    }

    fn samples() -> Vec<Self> {
        vec![
            Lore::new(Vec::new()),
            Lore::new(vec![Text::text("one")]),
            Lore::new(vec![Text::text("plain"), "bold".bold()]),
        ]
    }
}

impl Sample for SignText {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        use mcrs_minecraft_nbt::{BYTE_ID, COMPOUND_ID, LIST_ID, STRING_ID};
        let mut tags = vec![
            ("", COMPOUND_ID),
            ("messages", LIST_ID),
            ("color", STRING_ID),
            ("has_glowing_text", BYTE_ID),
        ];
        if self.filtered_messages.is_some() {
            tags.push(("filtered_messages", LIST_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        let lines = |b: Text| [Text::text("a"), b, Text::text("c"), Text::text("d")];
        vec![
            SignText::default(),
            SignText::new(lines(Text::text("b")), None, DyeColor::Black, false),
            SignText::new(
                lines("b".bold()),
                Some(lines(Text::text("x"))),
                DyeColor::Red,
                true,
            ),
        ]
    }
}

macro_rules! text_newtype_samples {
    ($($ty:ident),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                use mcrs_minecraft_nbt::{BYTE_ID, COMPOUND_ID, STRING_ID};
                match &self.0.content {
                    mcrs_minecraft_text::TextContent::Text { .. } if self.0.style.italic.is_none() => {
                        vec![("", STRING_ID)]
                    }
                    mcrs_minecraft_text::TextContent::Text { .. } => vec![
                        ("", COMPOUND_ID),
                        ("text", STRING_ID),
                        ("italic", BYTE_ID),
                        ("color", STRING_ID),
                    ],
                    _ => vec![("", COMPOUND_ID), ("translate", STRING_ID)],
                }
            }

            fn samples() -> Vec<Self> {
                vec![
                    $ty(Text::text("plain")),
                    $ty("styled".italic().color(mcrs_minecraft_text::Color::RED)),
                    $ty(Text::translate("item.minecraft.stone", Vec::new())),
                ]
            }
        }
    )*};
}

text_newtype_samples!(CustomName, ItemName);

macro_rules! location_newtype_samples {
    ($($ty:ident),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                vec![("", mcrs_minecraft_nbt::STRING_ID)]
            }

            fn samples() -> Vec<Self> {
                vec![
                    $ty(rl!("minecraft:stone").to_buf()),
                    $ty(rl!("custom:style/dir").to_buf()),
                ]
            }
        }
    )*};
}

location_newtype_samples!(ItemModel, TooltipStyle, NoteBlockSound);

macro_rules! sign_newtype_samples {
    ($($ty:ident),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                self.0.nbt_tags()
            }

            fn samples() -> Vec<Self> {
                SignText::samples().into_iter().map($ty).collect()
            }
        }
    )*};
}

sign_newtype_samples!(SignTextFront, SignTextBack);
