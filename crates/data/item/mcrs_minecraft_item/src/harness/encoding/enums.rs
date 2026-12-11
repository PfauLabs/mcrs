use crate::DyeColor;
use crate::component::{
    AxolotlVariant, FoxVariant, HorseVariant, LlamaVariant, MapPostProcessing, MooshroomVariant,
    ParrotVariant, RabbitVariant, Rarity, SalmonSize, SwingAnimation, SwingAnimationKind,
    TropicalFishPattern,
};
use crate::harness::Sample;
use mcrs_minecraft_codec::{Bounded, is_default};
use mcrs_minecraft_nbt::{COMPOUND_ID, INT_ID, STRING_ID};

impl Sample for SwingAnimation {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if !is_default(&self.kind) {
            tags.push(("type", STRING_ID));
        }
        if !is_default(&self.duration) {
            tags.push(("duration", INT_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            SwingAnimation::default(),
            SwingAnimation {
                kind: SwingAnimationKind::Stab,
                duration: Bounded(10),
            },
            SwingAnimation {
                kind: SwingAnimationKind::None,
                duration: Bounded(0),
            },
        ]
    }
}

macro_rules! enum_samples {
    ($($ty:ident),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                vec![("", STRING_ID)]
            }

            fn samples() -> Vec<Self> {
                Self::ALL.to_vec()
            }
        }
    )*};
}

enum_samples!(
    Rarity,
    MapPostProcessing,
    SwingAnimationKind,
    FoxVariant,
    AxolotlVariant,
    SalmonSize,
    ParrotVariant,
    MooshroomVariant,
    LlamaVariant,
    HorseVariant,
    DyeColor,
    RabbitVariant,
    TropicalFishPattern
);
