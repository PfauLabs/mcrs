use bevy_ecs::prelude::Resource;
use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::frame::TransformFault;
use mcrs_minecraft_protocol::{
    CompressionThreshold, Encode, EncodedBody, Packet, PacketEncoder, PacketError,
    RECORD_LENGTH_BYTES, write_record,
};
use mcrs_minecraft_protocol_translation::{PreparedConfiguration, Transform};
use mcrs_minecraft_registries::{ClientPacks, NetworkSnapshot, Registries};

#[derive(Resource)]
pub(crate) struct RegistryRecords {
    full: PreparedConfiguration,
    by_reference: PreparedConfiguration,
}

impl RegistryRecords {
    pub(crate) fn new(
        registries: &Registries,
        threshold: CompressionThreshold,
    ) -> Result<Self, String> {
        let network = NetworkSnapshot::new(registries).map_err(|error| error.to_string())?;
        let full = records(&network, ClientPacks::Unknown, threshold)
            .map_err(|error| format!("with all data: {error}"))?;
        let by_reference = records(&network, ClientPacks::Known, threshold)
            .map_err(|error| format!("with the known packs by reference: {error}"))?;
        Ok(Self {
            full: PreparedConfiguration::new(full),
            by_reference: PreparedConfiguration::new(by_reference),
        })
    }

    pub(crate) fn install(
        &mut self,
        transform: &mut Transform,
        packs: ClientPacks,
    ) -> Result<Bytes, TransformFault> {
        let configuration = match packs {
            ClientPacks::Known => &mut self.by_reference,
            ClientPacks::Unknown => &mut self.full,
        };
        configuration.install(transform)
    }
}

fn records(
    network: &NetworkSnapshot,
    packs: ClientPacks,
    threshold: CompressionThreshold,
) -> Result<Bytes, String> {
    let mut records = BytesMut::new();
    let mut framing = PacketEncoder::new();
    for (registry, body) in network.registry_data(packs) {
        let packet = EncodedBody::<ClientboundRegistryData>::new(body);
        append(&mut records, &packet, &mut framing, threshold)
            .map_err(|error| format!("registry {registry}: {error}"))?;
    }
    let tags = EncodedBody::<ClientboundUpdateTags>::new(network.tags());
    append(&mut records, &tags, &mut framing, threshold)
        .map_err(|error| format!("tags: {error}"))?;
    Ok(Bytes::copy_from_slice(&records))
}

fn append<P: Packet + Encode>(
    records: &mut BytesMut,
    packet: &P,
    framing: &mut PacketEncoder,
    threshold: CompressionThreshold,
) -> Result<(), PacketError> {
    let start = records.len() + RECORD_LENGTH_BYTES;
    write_record(records, packet)?;
    framing.append_encoded(records.get(start..).unwrap_or_default(), threshold)?;
    framing.clear();
    Ok(())
}
