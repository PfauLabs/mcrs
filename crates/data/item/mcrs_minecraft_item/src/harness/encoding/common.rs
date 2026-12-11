use crate::DyeColor;
use crate::component::{
    AttackAnimation, BaseColor, CatCollar, CreativeSlotLock, CushionColor, Dye, Glider,
    IntangibleProjectile, InteractAnimation, SheepColor, ShulkerColor, SwingAnimation,
    TropicalFishBaseColor, TropicalFishPatternColor, Unbreakable, Waxed, WolfCollar,
};
use crate::harness::Sample;

macro_rules! transparent_newtype_samples {
    ($($ty:ident($inner:ty)),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                self.0.nbt_tags()
            }

            fn samples() -> Vec<Self> {
                <$inner>::samples().into_iter().map($ty).collect()
            }
        }
    )*};
}

transparent_newtype_samples! {
    AttackAnimation(SwingAnimation),
    InteractAnimation(SwingAnimation),
    Dye(DyeColor),
    BaseColor(DyeColor),
    WolfCollar(DyeColor),
    TropicalFishBaseColor(DyeColor),
    TropicalFishPatternColor(DyeColor),
    CatCollar(DyeColor),
    SheepColor(DyeColor),
    ShulkerColor(DyeColor),
    CushionColor(DyeColor),
}

macro_rules! unit_component_samples {
    ($($ty:ident),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                vec![("", mcrs_minecraft_nbt::COMPOUND_ID)]
            }

            fn samples() -> Vec<Self> {
                vec![$ty]
            }
        }
    )*};
}

unit_component_samples!(
    Unbreakable,
    CreativeSlotLock,
    IntangibleProjectile,
    Glider,
    Waxed
);
