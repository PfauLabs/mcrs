use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::Local;
use bevy_ecs::system::Populated;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_collision_query::NoBodies;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::BlockContacts;
use mcrs_minecraft_engine_entity_motion::BlockPass;
use mcrs_minecraft_engine_entity_motion::BlockSource;
use mcrs_minecraft_engine_entity_motion::ContactBody;
use mcrs_minecraft_engine_player_state::AcceptedPath;
use mcrs_minecraft_engine_player_state::ClientOnGround;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_tick::BlockAction;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::block_effects::Toucher;
use mcrs_minecraft_entity_tick::block_effects::touch_blocks;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_motion_state::FluidContact;

use crate::entity_motion_plugin::ServerBlocks;

type TouchingPlayers<'w, 's> = Populated<
    'w,
    's,
    (
        Entity,
        &'static EntityUuid,
        &'static Transform,
        PlayerBody,
        &'static PlayerGameMode,
        &'static ClientOnGround,
        &'static mut AcceptedPath,
    ),
    With<Player>,
>;

pub(crate) fn touch_player_blocks(
    source: ServerBlocks,
    mut players: TouchingPlayers,
    mut contacts: ResMut<BlockContacts>,
    mut actions: Local<Vec<BlockAction>>,
) {
    ServerBlocks::lend(
        &source,
        PlayerContactPass {
            players: &mut players,
            contacts: &mut contacts,
            actions: &mut actions,
        },
    );
}

struct PlayerContactPass<'a, 'qw, 'qs> {
    players: &'a mut TouchingPlayers<'qw, 'qs>,
    contacts: &'a mut BlockContacts,
    actions: &'a mut Vec<BlockAction>,
}

impl BlockPass for PlayerContactPass<'_, '_, '_> {
    fn run<W: CollisionWorld + Sync>(self, blocks: &W, tables: &Tables) {
        let view = View::new(blocks, &NoBodies, tables);
        for (entity, &key, transform, body, mode, on_ground, mut accepted) in
            self.players.iter_mut()
        {
            let end = transform.translation;
            let start = accepted.take_start(end);
            if mode.0 == GameMode::Spectator {
                continue;
            }
            let toucher = Toucher {
                key,
                dimensions: body.dimensions(),
                path: MovePath { start, end },
                on_ground: on_ground.0,
            };
            self.actions.clear();
            let fluid = touch_blocks(view, &toucher, self.actions);
            if self.actions.is_empty() && fluid == FluidContact::default() {
                continue;
            }
            let body = ContactBody {
                entity,
                key,
                path: toucher.path,
                fluid,
            };
            self.contacts.record(blocks, body, self.actions);
        }
    }
}
