use bevy::app::{App, Plugin, PreUpdate};
use bevy::asset::AssetServer;
use bevy::asset::io::AssetSourceId;
use bevy::prelude::*;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{IoTaskPool, Task};
use mcrs_minecraft_assets::asset::{CorpusReadError, load_json_corpus};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_light_color::colors::{CORPUS_DIRECTORY, LightColors, LightType};
use mcrs_minecraft_registries::CurrentRegistries;

#[derive(Resource)]
struct PendingLightColors(Task<Option<(LightColors, usize)>>);

pub struct LightColorPlugin;

impl Plugin for LightColorPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreUpdate,
            (
                start_light_colors.run_if(resource_exists_and_changed::<CurrentRegistries>),
                poll_light_colors.run_if(resource_exists::<PendingLightColors>),
            )
                .chain(),
        );
    }
}

async fn read_corpus(
    asset_server: AssetServer,
    directory: &'static str,
) -> Option<Vec<(String, Vec<u8>)>> {
    let Ok(source) = asset_server.get_source(AssetSourceId::Default) else {
        bevy::log::error!(directory, "the default asset source is missing");
        return None;
    };
    match load_json_corpus(source.reader(), directory).await {
        Ok(files) => Some(files),
        Err(CorpusReadError::ListDirectory { directory, source }) => {
            bevy::log::error!(%source, directory, "the corpus directory does not list");
            None
        }
        Err(CorpusReadError::Read { path, source }) => {
            bevy::log::error!(%source, path, "the corpus file does not read");
            None
        }
    }
}

fn start_light_colors(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    blocks: Res<Blocks>,
    registries: Res<CurrentRegistries>,
) {
    let Some(tags) = registries.tags::<Block>() else {
        commands.remove_resource::<PendingLightColors>();
        bevy::log::error!(
            "the registries declare no block registry with its tags; light colours stay as they were"
        );
        return;
    };
    let asset_server = asset_server.clone();
    let blocks = blocks.clone();
    commands.insert_resource(PendingLightColors(IoTaskPool::get().spawn(async move {
        let files = read_corpus(asset_server, CORPUS_DIRECTORY).await?;
        let colors = match LightColors::from_files(files, &blocks, &tags) {
            Ok(colors) => colors,
            Err(error) => {
                bevy::log::error!(%error, "the light colours do not load; they stay as they were");
                return None;
            }
        };
        let coloured_states = (0..blocks.state_count())
            .filter(|&id| colors.light_type(VoxelId(id as u16)) != LightType::DEFAULT)
            .count();
        Some((colors, coloured_states))
    })));
}

fn poll_light_colors(mut commands: Commands, mut pending: ResMut<PendingLightColors>) {
    if let Some(result) = check_ready(&mut pending.0) {
        commands.remove_resource::<PendingLightColors>();
        if let Some((colors, coloured_states)) = result {
            bevy::log::info!(
                colours = colors.type_count() - 1,
                coloured_states,
                "loaded light colours"
            );
            commands.insert_resource(colors);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::app::TaskPoolPlugin;
    use bevy::asset::AssetPlugin;
    use mcrs_minecraft_registries::{
        Coverage, Declaration, Entry, RegistriesBuilder, RegistryInput,
    };

    struct EmptyInput;

    impl<'s> RegistryInput<'s> for EmptyInput {
        const COVERAGE: Coverage = Coverage::Synced;

        fn entries(&mut self, _declaration: &Declaration) -> Vec<Entry<'s>> {
            Vec::new()
        }
    }

    #[test]
    fn registries_without_block_tags_remove_pending_light_colors() {
        let (empty, _) = RegistriesBuilder::new(Vec::new())
            .unwrap()
            .build(EmptyInput)
            .unwrap();
        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin {
                watch_for_changes_override: Some(false),
                ..Default::default()
            },
        ));
        let (blocks, _) = mcrs_minecraft_registry_fixtures::test_corpus();
        app.insert_resource(blocks.clone());
        app.insert_resource(PendingLightColors(
            IoTaskPool::get().spawn(std::future::pending()),
        ));
        app.insert_resource(CurrentRegistries::new(empty));
        app.add_systems(
            PreUpdate,
            start_light_colors.run_if(resource_exists_and_changed::<CurrentRegistries>),
        );
        app.update();
        assert!(!app.world().contains_resource::<PendingLightColors>());
    }
}
