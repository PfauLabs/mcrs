use std::fmt;

use bevy_ecs::resource::Resource;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{Autosave, StartDimension, StartDimensions};
use mcrs_minecraft_world_preset::dimension::DimensionEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipeSource {
    DimensionFile,
    ServerList,
    WorldSettings,
}

impl fmt::Display for RecipeSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::DimensionFile => "a dimension file of a data pack",
            Self::ServerList => "the dimension list of the server",
            Self::WorldSettings => "the settings of the world",
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListedRecipe {
    pub source: RecipeSource,
    pub entry: DimensionEntry,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StartRow {
    pub key: ResourceKeyBuf<Dimension>,
    pub recipe: Option<ListedRecipe>,
    pub autosave: Autosave,
}

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct StartList(Vec<StartRow>);

impl StartList {
    #[must_use]
    pub fn new(
        listed: impl IntoIterator<Item = (ResourceKeyBuf<Dimension>, ListedRecipe)>,
        mut saved: StartDimensions,
    ) -> Self {
        let mut rows: Vec<StartRow> = listed
            .into_iter()
            .map(|(key, recipe)| StartRow {
                autosave: saved.remove(&key).unwrap_or_default().autosave,
                key,
                recipe: Some(recipe),
            })
            .collect();
        rows.extend(
            saved
                .into_iter()
                .map(|(key, StartDimension { autosave })| StartRow {
                    key,
                    recipe: None,
                    autosave,
                }),
        );
        Self(rows)
    }

    pub fn iter(&self) -> impl Iterator<Item = &StartRow> {
        self.0.iter()
    }

    #[must_use]
    pub fn find(&self, key: &ResourceKeyBuf<Dimension>) -> Option<&StartRow> {
        self.iter().find(|row| row.key == *key)
    }

    #[must_use]
    pub fn world_spawn(
        &self,
        saved: Option<&ResourceKeyBuf<Dimension>>,
    ) -> Option<&ResourceKeyBuf<Dimension>> {
        saved
            .and_then(|saved| self.find(saved))
            .or_else(|| self.find(&OVERWORLD.into()))
            .or_else(|| self.0.first())
            .map(|row| &row.key)
    }
}
