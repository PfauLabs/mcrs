use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetHeldSlot;
use mcrs_minecraft_wire::VarInt;

use crate::menu_content::SyncedMenu;
use crate::menu_content::menu_content;
use crate::menu_sync::MenuSync;
use crate::sent_selected::SentSelected;
use crate::wire_names::WireNames;
use mcrs_minecraft_inventory_server::ContainerId;
use mcrs_minecraft_inventory_server::MenuSlots;
use mcrs_minecraft_player_holders::PlayerHolders;

#[derive(Resource, Debug, Default)]
pub(crate) struct FullSends(pub(crate) Vec<Entity>);

pub(crate) fn any_full_send(sends: Res<FullSends>) -> bool {
    !sends.0.is_empty()
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the slot list of a full content send moves into the outbound packet, and the packet owns its stack frames, so a patched stack whose frame does not fit inline is copied once out of the reused buffer"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(3))]
pub(crate) fn send_full_state(
    mut sends: ResMut<FullSends>,
    players: Query<(&Owner, &Selected, &Menus, Option<&PlayerHolders>)>,
    holders: Query<&Slots>,
    mut menus: Query<(&MenuLayout, &MenuParts, &ContainerId, &mut MenuSync)>,
    mut stacks: Stacks,
    wire_names: WireNames,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut bytes: Local<Vec<u8>>,
    mut commands: Commands,
) {
    let names = wire_names.names();
    for player in sends.0.drain(..) {
        let Ok((&Owner(session), selected, player_menus, player_holders)) = players.get(player)
        else {
            continue;
        };
        let Some(first) = player_menus.iter().next() else {
            continue;
        };
        let Ok((layout, parts, &container_id, mut sync)) = menus.get_mut(first) else {
            continue;
        };
        let content = menu_content(
            SyncedMenu {
                container_id,
                sync: &mut sync,
            },
            MenuSlots { layout, parts },
            player_holders.map(PlayerHolders::cursor_slot),
            &holders,
            &mut stacks,
            &names,
            &mut bytes,
        );
        packets.write(to(
            session,
            PacketPayload::SetHeldSlot(ClientboundSetHeldSlot {
                slot: VarInt(i32::from(selected.0)),
            }),
        ));
        packets.write(to(session, PacketPayload::ContainerSetContent(content)));
        commands.entity(player).insert(SentSelected(selected.0));
    }
}
