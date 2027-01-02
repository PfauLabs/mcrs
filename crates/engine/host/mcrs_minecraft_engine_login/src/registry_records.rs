use std::mem;
use std::task::Poll;

use bevy_ecs::prelude::Resource;
use mcrs_minecraft_engine_connection::{TickWake, WakingTask};
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::frame::{PreparedPart, TransformFault};
use mcrs_minecraft_protocol::{CompressionThreshold, EncodedBody};
use mcrs_minecraft_protocol_translation::{
    Hop, Installed, PreparedConfiguration, PreparedConfigurationBuilder, PreparedVersion,
    Transform, UpdateTags,
};
use mcrs_minecraft_registries::{ClientPacks, NetworkSnapshot, Registries};
use mcrs_minecraft_wire::Decode;
use tracing::{error, warn};

struct Preparing {
    packs: ClientPacks,
    hop: Hop,
    work: WakingTask<PreparedVersion>,
}

#[derive(Resource)]
pub(crate) struct RegistryRecords {
    full: PreparedConfiguration,
    by_reference: PreparedConfiguration,
    preparing: Vec<Preparing>,
}

impl RegistryRecords {
    pub(crate) fn new(
        registries: &Registries,
        threshold: CompressionThreshold,
        update_tags: &UpdateTags,
    ) -> Result<Self, String> {
        let network = NetworkSnapshot::new(registries).map_err(|error| error.to_string())?;
        warn_of_unknown_tags(&network, update_tags)?;
        let full = configuration(&network, ClientPacks::Unknown, threshold, update_tags)
            .map_err(|error| format!("with all data: {error}"))?;
        let by_reference = configuration(&network, ClientPacks::Known, threshold, update_tags)
            .map_err(|error| format!("with the known packs by reference: {error}"))?;
        Ok(Self {
            full,
            by_reference,
            preparing: Vec::new(),
        })
    }

    fn of(&mut self, packs: ClientPacks) -> &mut PreparedConfiguration {
        match packs {
            ClientPacks::Known => &mut self.by_reference,
            ClientPacks::Unknown => &mut self.full,
        }
    }

    pub(crate) fn finish_prepared(&mut self) {
        for mut preparing in mem::take(&mut self.preparing) {
            match preparing.work.poll() {
                Poll::Ready(version) => {
                    let version = version.unwrap_or_else(|| {
                        error!(
                            "the registries for the clients of {:?} are not prepared: the task panicked",
                            preparing.hop
                        );
                        PreparedVersion::failed(preparing.hop)
                    });
                    self.of(preparing.packs).finish(version);
                }
                Poll::Pending => self.preparing.push(preparing),
            }
        }
    }

    pub(crate) fn install(
        &mut self,
        transform: &mut Transform,
        threshold: CompressionThreshold,
        packs: ClientPacks,
        wake: &TickWake,
    ) -> Result<Option<Vec<PreparedPart>>, TransformFault> {
        let job = match self.of(packs).install(transform, threshold)? {
            Installed::Parts(parts) => return Ok(Some(parts)),
            Installed::Running => return Ok(None),
            Installed::Start(job) => job,
        };
        let hop = job.hop();
        match WakingTask::spawn(wake.pre_game_waker(), move || job.run()) {
            Ok(work) => {
                self.preparing.push(Preparing { packs, hop, work });
                Ok(None)
            }
            Err(job) => {
                self.of(packs).finish(job());
                self.install(transform, threshold, packs, wake)
            }
        }
    }
}

fn warn_of_unknown_tags(network: &NetworkSnapshot, update_tags: &UpdateTags) -> Result<(), String> {
    let UpdateTags::Short { keep } = update_tags else {
        return Ok(());
    };
    let packet = ClientboundUpdateTags::decode(&mut network.tags())
        .map_err(|error| format!("tags: {error}"))?;
    let names = || packet.registries.iter().flat_map(|registry| &registry.tags);
    for tag in keep {
        if !names().any(|known| known.name == tag.as_str()) {
            warn!("no registry has the tag {tag} of the tags that the short packet keeps");
        }
    }
    Ok(())
}

fn configuration(
    network: &NetworkSnapshot,
    packs: ClientPacks,
    threshold: CompressionThreshold,
    update_tags: &UpdateTags,
) -> Result<PreparedConfiguration, String> {
    let mut configuration =
        PreparedConfigurationBuilder::new(threshold).with_update_tags(update_tags.clone());
    let registries = network.registry_data(ClientPacks::Unknown);
    for ((registry, full), (_, sent)) in registries.zip(network.registry_data(packs)) {
        let full = EncodedBody::<ClientboundRegistryData>::new(full);
        match packs {
            ClientPacks::Unknown => configuration.push(&full),
            ClientPacks::Known => configuration.push_by_reference(&EncodedBody::new(sent), &full),
        }
        .map_err(|error| format!("registry {registry}: {error}"))?;
    }
    configuration
        .push_update_tags(&EncodedBody::<ClientboundUpdateTags>::new(network.tags()))
        .map_err(|error| format!("tags: {error}"))?;
    Ok(configuration.build())
}
