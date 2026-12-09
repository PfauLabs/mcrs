use bevy_ecs::prelude::{Commands, On, Query, Res};
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_engine_access::{BanEntry, BanList, Whitelist};
use mcrs_minecraft_engine_server::login::{AwaitingAdmission, LoginGate, LoginRefusal};
use mcrs_minecraft_engine_shared::OpList;
use mcrs_minecraft_protocol::uuid;
use mcrs_minecraft_text::Text;

#[derive(SystemParam)]
pub(crate) struct JoinCheck<'w> {
    bans: Res<'w, BanList>,
    whitelist: Res<'w, Whitelist>,
    ops: Res<'w, OpList>,
}

impl JoinCheck<'_> {
    fn allows(&self, id: &uuid::Uuid) -> bool {
        self.whitelist.allows(id) || self.ops.get(id).is_some()
    }

    fn ban(&self, id: &uuid::Uuid) -> Option<&BanEntry> {
        self.bans.active(id)
    }
}

fn banned_reason(entry: &BanEntry) -> Text {
    let reason = match &entry.reason {
        Some(reason) => Text::text(reason.clone()),
        None => Text::translate("multiplayer.disconnect.banned.reason.default", Vec::new()),
    };
    let mut text = Text::translate("multiplayer.disconnect.banned.reason", vec![reason]);
    if let Some(expiration) = entry.expiration_text() {
        text.extra.push(Text::translate(
            "multiplayer.disconnect.banned.expiration",
            vec![Text::text(expiration)],
        ));
    }
    text
}

pub(crate) fn not_whitelisted_reason() -> Text {
    Text::translate("multiplayer.disconnect.not_whitelisted", Vec::new())
}

pub(crate) fn check_access_lists(
    gate: On<LoginGate>,
    awaiting: Query<&AwaitingAdmission>,
    join_check: JoinCheck,
    mut commands: Commands,
) {
    let Ok(AwaitingAdmission(profile)) = awaiting.get(gate.connection) else {
        return;
    };
    let reason = if let Some(ban) = join_check.ban(&profile.id) {
        tracing::info!(name = %profile.username, "login refused: banned");
        banned_reason(ban)
    } else if !join_check.allows(&profile.id) {
        tracing::info!(name = %profile.username, "login refused: not whitelisted");
        not_whitelisted_reason()
    } else {
        return;
    };
    commands
        .entity(gate.connection)
        .insert(LoginRefusal(reason));
}
