use bevy_ecs::query::With;
use bevy_ecs::system::Query;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_collision_query::{BodyView, EntityCollider, GridRow};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};

pub(crate) type PlayerBodies<'w, 's> = Query<
    'w,
    's,
    (
        &'static EntityUuid,
        &'static Transform,
        &'static PlayerGameMode,
        PlayerBody,
    ),
    With<Player>,
>;

pub(crate) struct Blockers<'a, 'w, 's> {
    pub(crate) players: &'a PlayerBodies<'w, 's>,
    pub(crate) mobs: Option<&'a BodyGrid>,
}

impl BodyView for Blockers<'_, '_, '_> {
    fn colliders(&self, query: Aabb, mover: EntityUuid, out: &mut Vec<EntityCollider>) {
        if let Some(mobs) = self.mobs {
            mobs.colliders(query, mover, out);
        }
    }

    fn neighbours(&self, of: &GridRow, out: &mut Vec<GridRow>) {
        if let Some(mobs) = self.mobs {
            mobs.neighbours(of, out);
        }
    }

    fn occupants(&self, query: Aabb, except: EntityUuid, out: &mut Vec<Aabb>) {
        let players = self
            .players
            .iter()
            .filter(|(uuid, _, mode, _)| **uuid != except && mode.0 != GameMode::Spectator)
            .map(|(_, transform, _, body)| {
                let dimensions = body.dimensions();
                Aabb::of_body(transform.translation, dimensions.width, dimensions.height)
            })
            .filter(|bounds| bounds.intersects(&query));
        out.extend(players);
        if let Some(mobs) = self.mobs {
            mobs.occupants(query, except, out);
        }
    }
}
