use alloc::vec::Vec;

use mcrs_minecraft_protocol::configuration::{
    ClientboundRegistryData, ClientboundSelectKnownPacks, ClientboundUpdateTags, KnownPack,
    ServerboundSelectKnownPacks,
};
use mcrs_minecraft_protocol::wire::decode_whole;
use mcrs_minecraft_protocol::{ConnectionState, Packet, PacketSide};
use mcrs_minecraft_protocol_translation_core::{
    CorePack, Direction, MALFORMED, Phase, Plan, Schema, SessionState, TranslateError, put_record,
};
use mcrs_minecraft_wire::Encode;

const MAX_ANSWERED: usize = 64;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PacketIds {
    pub(crate) registry_data: i32,
    pub(crate) update_tags: i32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct KnownPacks {
    client: Schema,
    offer: i32,
    answer: i32,
    pub(crate) registry_data: i32,
    update_tags: i32,
}

impl KnownPacks {
    pub(crate) fn new(client: Schema) -> Option<Self> {
        let id = |side, id| {
            Plan::new(
                Schema::native(),
                client,
                ConnectionState::Configuration,
                side,
            )
            .ok()?
            .renumber(id)
            .ok()
        };
        Some(Self {
            client,
            offer: id(PacketSide::Clientbound, ClientboundSelectKnownPacks::ID)?,
            answer: id(PacketSide::Serverbound, ServerboundSelectKnownPacks::ID)?,
            registry_data: id(PacketSide::Clientbound, ClientboundRegistryData::ID)?,
            update_tags: id(PacketSide::Clientbound, ClientboundUpdateTags::ID)?,
        })
    }

    pub(crate) fn client_protocol(&self) -> i32 {
        self.client.protocol()
    }

    pub(crate) fn packet_ids(&self) -> PacketIds {
        PacketIds {
            registry_data: self.registry_data,
            update_tags: self.update_tags,
        }
    }

    pub(crate) fn takes(&self, direction: Direction, phase: Phase, id: i32) -> bool {
        let taken = match direction {
            Direction::Down => ClientboundSelectKnownPacks::ID,
            Direction::Up => self.answer,
        };
        phase == Phase::Configuration && id == taken
    }

    pub(crate) fn offer(
        &self,
        session: &SessionState,
        body: &[u8],
        out: &mut Vec<u8>,
    ) -> Result<(), TranslateError> {
        let ClientboundSelectKnownPacks { known_packs } = decode_whole(body)?;
        let (native, client) = (Schema::native().releases(), self.client.releases());
        let known_packs = match session.settings.core_pack {
            CorePack::Refused => known_packs,
            CorePack::OfClient => rename_core(known_packs, native, client),
        };
        put_packet(
            out,
            self.offer,
            &ClientboundSelectKnownPacks { known_packs },
        )
    }

    pub(crate) fn answer(
        &self,
        session: &mut SessionState,
        body: &[u8],
        out: &mut Vec<u8>,
    ) -> Result<(), TranslateError> {
        let ServerboundSelectKnownPacks { known_packs } = decode_whole(body)?;
        let answered = known_packs.len();
        if answered > MAX_ANSWERED {
            return Err(MALFORMED);
        }
        let (native, client) = (Schema::native().releases(), self.client.releases());
        let known_packs = match session.settings.core_pack {
            CorePack::Refused => Vec::new(),
            CorePack::OfClient => rename_core(known_packs, client, native),
        };
        let removed = answered.saturating_sub(known_packs.len());
        session.count_pruned(u64::try_from(removed).unwrap_or(u64::MAX));
        put_packet(
            out,
            ServerboundSelectKnownPacks::ID,
            &ServerboundSelectKnownPacks { known_packs },
        )
    }
}

pub(crate) fn put_packet(
    out: &mut Vec<u8>,
    id: i32,
    packet: &impl Encode,
) -> Result<(), TranslateError> {
    let mut body = Vec::new();
    packet
        .encode(&mut body)
        .map_err(|_| TranslateError::Internal)?;
    put_record(out, id, &body)
}

fn rename_core<'p>(
    packs: Vec<KnownPack<'p>>,
    from: &[&str],
    to: &[&'static str],
) -> Vec<KnownPack<'p>> {
    let mut renamed = Vec::with_capacity(packs.len().saturating_add(to.len()));
    let mut names = Some(to);
    for pack in packs {
        if pack != KnownPack::core(pack.version) {
            renamed.push(pack);
        } else if from.contains(&pack.version) {
            let names = names.take().unwrap_or_default();
            renamed.extend(names.iter().copied().map(KnownPack::core));
        }
    }
    renamed
}
