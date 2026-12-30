use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::{
    Local, ParamBuilder, Query, QueryParamBuilder, Res, SystemParam, SystemParamBuilder,
};
use bevy_ecs::world::FilteredEntityRef;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::{EntryChange, EntryKinds, EntryTable, read_entries_of};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_registries::registry_names::ListedNames;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol_field::entity_data_index::POSE;
use mcrs_minecraft_replication::{EntryBytes, ReportedEntry};

#[derive(SystemParam)]
#[system_param(builder)]
pub(crate) struct PlayerEntries<'w, 's> {
    players: Query<'w, 's, FilteredEntityRef<'static, 'static>, With<Player>>,
    table: Res<'w, EntryTable>,
    listed: ListedNames<'w>,
    text: Local<'s, Vec<u8>>,
    bytes: Local<'s, Vec<u8>>,
    own: Local<'s, Vec<u8>>,
}

pub(crate) struct ChangedEntries {
    pub(crate) for_viewers: EntryBytes,
    pub(crate) for_own_client: EntryBytes,
}

impl PlayerEntries<'_, '_> {
    pub(crate) fn builder() -> impl SystemParamBuilder<Self> {
        PlayerEntriesBuilder {
            players: QueryParamBuilder::new(read_entries_of(EntryKinds::Only(EntityType::Player))),
            table: ParamBuilder,
            listed: ParamBuilder,
            text: ParamBuilder,
            bytes: ParamBuilder,
            own: ParamBuilder,
        }
    }

    pub(crate) fn held_by_viewers(&mut self, player: Entity) -> Option<EntryBytes> {
        self.held(player, |reported| !reported.at_default)
    }

    pub(crate) fn held_by_own_client(&mut self, player: Entity) -> Option<EntryBytes> {
        self.held(player, own_client_reads)
    }

    pub(crate) fn changed(
        &mut self,
        player: Entity,
        changes: &[EntryChange],
    ) -> Option<ChangedEntries> {
        let entity = self.players.get(player).ok()?;
        let names = self.listed.get();
        self.bytes.clear();
        self.own.clear();
        for reported in
            self.table
                .changed_entries(EntityType::Player, &entity, changes, &names, &mut self.text)
        {
            append(&mut self.bytes, &reported);
            if own_client_reads(&reported) {
                append(&mut self.own, &reported);
            }
        }
        Some(ChangedEntries {
            for_viewers: EntryBytes::copy_of(self.bytes.as_slice()),
            for_own_client: EntryBytes::copy_of(self.own.as_slice()),
        })
    }

    fn held(&mut self, player: Entity, keep: fn(&ReportedEntry) -> bool) -> Option<EntryBytes> {
        let entity = self.players.get(player).ok()?;
        let names = self.listed.get();
        self.bytes.clear();
        for reported in self
            .table
            .held_entries(EntityType::Player, &entity, &names, &mut self.text)
            .filter(keep)
        {
            append(&mut self.bytes, &reported);
        }
        Some(EntryBytes::copy_of(self.bytes.as_slice()))
    }
}

fn own_client_reads(reported: &ReportedEntry) -> bool {
    reported.entry.index != POSE
}

fn append(bytes: &mut Vec<u8>, reported: &ReportedEntry) {
    let start = bytes.len();
    if let Err(error) = reported.entry.encode(&mut *bytes) {
        bytes.truncate(start);
        tracing::warn!(
            index = reported.entry.index,
            "an entity value of a player did not encode: {error}"
        );
    }
}
