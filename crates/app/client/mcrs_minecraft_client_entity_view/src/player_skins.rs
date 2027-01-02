use std::collections::HashMap;

use bevy::prelude::*;
use mcrs_minecraft_client_connection::ConnectionEnded;
use mcrs_minecraft_client_player::LocalPlayerAvatar;
use mcrs_minecraft_client_session::{SessionSet, session_boundary};
use mcrs_minecraft_engine_entity_visual::HostEntity;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_view::{PlayerModel, PlayerSkin};
use mcrs_minecraft_entity_visual::ClientEntity;
use mcrs_minecraft_gui_figure::InventoryFigure;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_profile::PlayerModelType;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundPlayerInfoRemove, ClientboundPlayerInfoUpdate,
};
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_skin_textures::SkinTextures;

#[cfg(not(target_family = "wasm"))]
use crate::skin_download::{SkinDownload, finish_downloads, trusted};

pub struct PlayerSkinsPlugin;

impl Plugin for PlayerSkinsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ConnectionEnded>()
            .init_resource::<ProfileSkins>()
            .add_observer(on_player_info_update)
            .add_observer(on_player_info_remove)
            .add_systems(
                Update,
                (
                    clear_profile_skins
                        .in_set(SessionSet::Clear)
                        .run_if(session_boundary),
                    dress_players.after(SessionSet::Clear).run_if(dress_due),
                ),
            );
        #[cfg(not(target_family = "wasm"))]
        app.add_systems(Update, finish_downloads.after(dress_players));
    }
}

#[derive(Resource, Default)]
pub struct ProfileSkins {
    by_player: HashMap<u128, SkinTextures>,
    names: HashMap<u128, Text<Named>>,
    updated: Vec<u128>,
}

impl ProfileSkins {
    #[must_use]
    pub fn name(&self, uuid: u128) -> Option<&Text<Named>> {
        self.names.get(&uuid)
    }
}

fn clear_profile_skins(mut skins: ResMut<ProfileSkins>) {
    skins.by_player.clear();
    skins.names.clear();
    skins.updated.clear();
}

fn on_player_info_update(
    event: On<Received<ClientboundPlayerInfoUpdate<'static>>>,
    mut skins: ResMut<ProfileSkins>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if !packet.actions.add_player() {
        return;
    }
    for entry in packet.entries.iter() {
        let uuid = entry.player_uuid.as_u128();
        skins
            .names
            .insert(uuid, Text::plain(entry.username.to_owned()));
        match SkinTextures::of(&entry.properties) {
            Some(textures) => skins.by_player.insert(uuid, textures),
            None => skins.by_player.remove(&uuid),
        };
        skins.updated.push(uuid);
    }
}

fn on_player_info_remove(
    event: On<Received<ClientboundPlayerInfoRemove>>,
    mut skins: ResMut<ProfileSkins>,
) {
    if let Some(packet) = event.packet() {
        for uuid in &packet.players {
            skins.by_player.remove(&uuid.as_u128());
            skins.names.remove(&uuid.as_u128());
        }
    }
}

type Dressed = Or<(
    Without<HostEntity>,
    With<InventoryFigure>,
    With<LocalPlayerAvatar>,
)>;

fn dress_due(skins: Res<ProfileSkins>, added: Query<(), (Added<ClientEntity>, Dressed)>) -> bool {
    !skins.updated.is_empty() || !added.is_empty()
}

fn dress_players(
    mut commands: Commands,
    mut skins: ResMut<ProfileSkins>,
    added: Query<(Entity, &ClientEntity, &EntityType), (Added<ClientEntity>, Dressed)>,
    all: Query<(Entity, &ClientEntity, &EntityType), Dressed>,
    mut models: Query<&mut PlayerModel>,
) {
    let updated = std::mem::take(&mut skins.updated);
    let again = (!updated.is_empty())
        .then(|| {
            all.iter().filter(|(entity, client, _)| {
                !added.contains(*entity) && updated.contains(&client.uuid.as_u128())
            })
        })
        .into_iter()
        .flatten();
    for (entity, client, &kind) in added.iter().chain(again) {
        if kind != EntityType::Player {
            continue;
        }
        let textures = skins.by_player.get(&client.uuid.as_u128());
        let model = match textures.map_or(PlayerModelType::Wide, |textures| textures.model) {
            PlayerModelType::Wide => PlayerModel::Wide,
            PlayerModelType::Slim => PlayerModel::Slim,
        };
        #[cfg(not(target_family = "wasm"))]
        let fetch = textures.and_then(|textures| trusted(&textures.url));
        #[cfg(target_family = "wasm")]
        let fetch: Option<String> = None;
        let mut player = commands.entity(entity);
        match models.get_mut(entity) {
            Ok(mut worn) => {
                worn.set_if_neq(model);
            }
            Err(_) => {
                player.insert(model);
            }
        }
        if fetch.is_none() {
            player.remove::<PlayerSkin>();
        }
        #[cfg(not(target_family = "wasm"))]
        {
            player.remove::<SkinDownload>();
            if let Some(url) = fetch {
                player.insert(SkinDownload::start(url));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce as _;
    use mcrs_minecraft_engine_entity_visual::host_living_entity;
    use mcrs_minecraft_entity_library::SkinImage;
    use mcrs_minecraft_motion_state::Transform as PhysicsTransform;

    use super::*;
    use mcrs_minecraft_protocol::uuid::Uuid;

    #[test]
    fn host_player_keeps_skin_and_server_player_takes_profile() {
        let mut world = World::new();
        world.init_resource::<ProfileSkins>();
        let skin = PlayerSkin(SkinImage::from_rgba(64, 64, vec![255; 64 * 64 * 4]).unwrap());
        let model = PlayerModel::Slim;
        let mut spawn = || {
            let player = host_living_entity(
                EntityType::Player,
                Uuid::default(),
                PhysicsTransform::default(),
            );
            world.spawn((player.unwrap(), model, skin.clone())).id()
        };
        let host = spawn();
        let server = spawn();
        let figure = spawn();
        world.entity_mut(server).remove::<HostEntity>();
        world.entity_mut(figure).insert(InventoryFigure);
        world.run_system_once(dress_players).unwrap();
        assert_eq!(world.get::<PlayerModel>(host), Some(&model));
        assert_eq!(world.get::<PlayerSkin>(host), Some(&skin));
        assert_eq!(world.get::<PlayerModel>(server), Some(&PlayerModel::Wide));
        assert_eq!(world.get::<PlayerSkin>(server), None);
        assert_eq!(
            world.get::<PlayerModel>(figure),
            Some(&PlayerModel::Wide),
            "the inventory figure takes the profile of the local player"
        );
    }
}
