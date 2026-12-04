use crate::component::enums::DyeColor;
use crate::component::{BannerLayer, BannerPatterns};
use crate::harness::{Sample, entry};
use mcrs_minecraft_banner_pattern::BannerPattern;
use mcrs_minecraft_registries::Ref;
use mcrs_minecraft_resource::rl;
use std::sync::Arc;

impl Sample for BannerPatterns {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", mcrs_minecraft_nbt::LIST_ID)]
    }

    fn samples() -> Vec<Self> {
        vec![
            BannerPatterns::default(),
            BannerPatterns(vec![
                BannerLayer {
                    pattern: Ref::Id(entry("creeper")),
                    color: DyeColor::Red,
                },
                BannerLayer {
                    pattern: Ref::Inline(Arc::new(BannerPattern {
                        asset_id: rl!("mcrs:x").to_buf(),
                        translation_key: "block.mcrs.banner.x".into(),
                    })),
                    color: DyeColor::LightBlue,
                },
            ]),
        ]
    }
}
