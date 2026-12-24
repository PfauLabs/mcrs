use bevy_app::{App, Plugin};
use bevy_asset::{Asset, AssetApp, AssetLoader, AssetServer, Handle, LoadContext, io::Reader};
use bevy_reflect::TypePath;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_feature::template::{Template, TemplateFileError, decode_template};
use thiserror::Error;

pub(crate) struct WorldgenAssetsPlugin;

impl Plugin for WorldgenAssetsPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<TemplateAsset>()
            .register_asset_loader(TemplateLoader);
    }
}

#[derive(Asset, TypePath, Debug, Clone)]
pub(crate) struct TemplateAsset {
    pub template: Template,
}

#[derive(Debug, Error)]
pub enum TemplateLoaderError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("{path}: {source}")]
    Template {
        path: String,
        source: TemplateFileError,
    },
}

#[derive(Default, TypePath)]
pub(crate) struct TemplateLoader;

impl AssetLoader for TemplateLoader {
    type Asset = TemplateAsset;
    type Settings = ();
    type Error = TemplateLoaderError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let template = decode_template(&bytes).map_err(|source| TemplateLoaderError::Template {
            path: load_context.path().to_string(),
            source,
        })?;
        Ok(TemplateAsset { template })
    }

    fn extensions(&self) -> &[&str] {
        &["nbt"]
    }
}

pub(crate) fn template_handle(
    asset_server: &AssetServer,
    id: &ResourceLocationBuf,
) -> Option<Handle<TemplateAsset>> {
    asset_server.get_handle(template_path(id))
}

pub fn template_path(id: &ResourceLocationBuf) -> String {
    format!("{}/structure/{}.nbt", id.namespace(), id.path())
}
