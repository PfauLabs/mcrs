use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundContainerClick;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundContainerClose;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCreativeModeSlot;

#[derive(Clone, Debug)]
pub(crate) enum Outgoing {
    Click(ServerboundContainerClick),
    Close(ServerboundContainerClose),
    Action(ServerboundPlayerAction),
    CreativeSlot(ServerboundSetCreativeModeSlot),
}
