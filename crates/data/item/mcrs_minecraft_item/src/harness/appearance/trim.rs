use crate::Text;
use crate::component::{ProvidesTrimMaterial, Trim, TrimMaterial, TrimMaterialRef, TrimPattern};
use crate::harness::{Sample, entry};
use mcrs_minecraft_registries::{Ref, Resolved};
use mcrs_minecraft_resource::rl;
use std::sync::Arc;

impl Sample for Trim {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        use mcrs_minecraft_nbt::{BYTE_ID, COMPOUND_ID, STRING_ID};
        let mut tags = vec![("", COMPOUND_ID)];
        tags.push(match self.material {
            Ref::Id(_) => ("material", STRING_ID),
            Ref::Inline(_) => ("material", COMPOUND_ID),
        });
        match self.pattern {
            Ref::Id(_) => tags.push(("pattern", STRING_ID)),
            Ref::Inline(_) => tags.extend([("pattern", COMPOUND_ID), ("pattern.decal", BYTE_ID)]),
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            Trim {
                material: amethyst(),
                pattern: Ref::Id(entry("coast")),
            },
            Trim {
                material: pal(),
                pattern: Ref::Inline(Arc::new(TrimPattern {
                    asset_id: rl!("mcrs:pat").to_buf(),
                    description: Text::translate("trim.mcrs.pat", Vec::new()),
                    decal: true,
                })),
            },
            Trim {
                material: amethyst(),
                pattern: Ref::Inline(Arc::new(TrimPattern {
                    asset_id: rl!("mcrs:pat").to_buf(),
                    description: Text::text("Pat"),
                    decal: false,
                })),
            },
        ]
    }
}

impl Sample for ProvidesTrimMaterial {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        use mcrs_minecraft_nbt::{COMPOUND_ID, STRING_ID};
        match self.0 {
            Ref::Id(_) => vec![("", STRING_ID)],
            Ref::Inline(_) => vec![("", COMPOUND_ID), ("palette_id", STRING_ID)],
        }
    }

    fn samples() -> Vec<Self> {
        vec![
            ProvidesTrimMaterial(amethyst()),
            ProvidesTrimMaterial(pal()),
        ]
    }
}

fn amethyst() -> TrimMaterialRef<Resolved> {
    Ref::Id(entry("amethyst"))
}

fn pal() -> TrimMaterialRef<Resolved> {
    Ref::Inline(Arc::new(TrimMaterial {
        palette_id: rl!("mcrs:pal").to_buf(),
        description: Text::text("Pal"),
    }))
}
