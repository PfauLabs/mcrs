use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{
    HopContext, MALFORMED, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::entity_type;

use mcrs_minecraft_protocol_translation_core::registry_ids::v773::entity_type as older;
use mcrs_minecraft_protocol_translation_core::registry_ids::v774::entity_type as newer;

const HORSE_FAMILY: [u32; 8] = [
    older::HORSE,
    older::DONKEY,
    older::MULE,
    older::LLAMA,
    older::TRADER_LLAMA,
    older::SKELETON_HORSE,
    older::ZOMBIE_HORSE,
    older::CAMEL,
];

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    match id {
        source::OPEN_SCREEN => {
            session.hidden_mount_screen = None;
            Ok(false)
        }
        source::MOUNT_SCREEN_OPEN => {
            session.hidden_mount_screen = None;
            let container = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
            VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
            let entity = i32::decode(&mut input).map_err(|_| MALFORMED)?;
            let mount = entity_type(hop, session, entity, newer::PLAYER)?
                .and_then(|kind| hop.down.entity_type.get(kind));
            if mount.is_none_or(|mount| HORSE_FAMILY.contains(&mount)) {
                out.copy(target::HORSE_SCREEN_OPEN, body)?;
                return Ok(true);
            }
            session.hidden_mount_screen = Some(container);
            session.count_drop();
            Ok(true)
        }
        source::CONTAINER_CLOSE
        | source::CONTAINER_SET_CONTENT
        | source::CONTAINER_SET_DATA
        | source::CONTAINER_SET_SLOT => {
            let container = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
            if session.hidden_mount_screen != Some(container) {
                return Ok(false);
            }
            if id == source::CONTAINER_CLOSE {
                session.hidden_mount_screen = None;
            }
            session.count_drop();
            Ok(true)
        }
        _ => Ok(false),
    }
}
