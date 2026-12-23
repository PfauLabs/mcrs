use std::path::Path;

use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_access::{BanEntry, BanList};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_profile::offline_player_uuid;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_text::IntoText;
use mcrs_minecraft_vanilla_access::AccessPlugin;

use crate::host_app::PlayServer;
use crate::support::{ADMIN, GAMEMASTER, access_server, failed, replies, reply, temp_file};

const ONLINE_BAN: Uuid = Uuid::from_u128(9);

fn start(bans: BanList) -> PlayServer {
    access_server(AccessPlugin {
        banlist: bans,
        ..Default::default()
    })
}

fn default_reason() -> Text<Named> {
    reply("multiplayer.disconnect.banned.reason.default")
}

fn banned(name: &str, reason: Text<Named>) -> Text<Named> {
    Text::translate(
        "commands.ban.success",
        vec![name.to_owned().into_text(), reason],
    )
}

fn unbanned(name: &str) -> Text<Named> {
    Text::translate("commands.pardon.success", vec![name.to_owned().into_text()])
}

fn line(target: &str, source: &str, reason: Text<Named>) -> Text<Named> {
    Text::translate(
        "commands.banlist.entry",
        vec![
            target.to_owned().into_text(),
            source.to_owned().into_text(),
            reason,
        ],
    )
}

fn entry(name: &str) -> BanEntry {
    BanEntry::new(
        offline_player_uuid(name),
        name.to_owned(),
        "tester".to_owned(),
        None,
    )
}

#[test]
fn ban_and_pardon_reply_for_each_state_and_require_admins() {
    let online = BanEntry::new(ONLINE_BAN, "Other".to_owned(), "tester".to_owned(), None);
    let mut server = start(BanList::new([
        entry("blbanned"),
        entry("blpardoned"),
        online,
    ]));
    let (admin, _) = server.join(ADMIN, "Admin");
    let (gamemaster, _) = server.join(GAMEMASTER, "Gamemaster");
    gamemaster_is_refused(&mut server, gamemaster);
    admin_hears_each_state(&mut server, admin);
}

fn gamemaster_is_refused(server: &mut PlayServer, gamemaster: Entity) {
    for command in [
        "ban blother",
        "pardon blbanned",
        "banlist",
        "banlist players",
    ] {
        let unknown = replies(server, gamemaster, command);
        assert_eq!(
            unknown.first(),
            Some(&failed("command.unknown.command")),
            "{command}: {unknown:?}"
        );
    }

    server.ticks(gamemaster, 1);
    let bans = server.app.world().resource::<BanList>();
    assert_eq!(bans.entries().count(), 3);
    assert!(bans.get(&offline_player_uuid("blbanned")).is_some());
    assert!(bans.get(&offline_player_uuid("blpardoned")).is_some());
}

fn admin_hears_each_state(server: &mut PlayServer, admin: Entity) {
    assert_eq!(
        replies(server, admin, "ban blonline"),
        [banned("blonline", default_reason())]
    );
    server.ticks(admin, 1);
    assert_eq!(
        replies(server, admin, "ban blonline"),
        [failed("commands.ban.failed")]
    );

    assert_eq!(
        replies(server, admin, "pardon blpardoned"),
        [unbanned("blpardoned")]
    );
    server.ticks(admin, 1);
    assert_eq!(
        replies(server, admin, "pardon blpardoned"),
        [failed("commands.pardon.failed")]
    );

    assert_eq!(
        replies(server, admin, "pardon oTHER"),
        [unbanned("Other")],
        "a pardon finds a ban by its name in any case"
    );
    server.ticks(admin, 1);
    let bans = server.app.world().resource::<BanList>();
    assert!(bans.get(&ONLINE_BAN).is_none());
}

#[test]
fn ban_and_pardon_write_the_file_and_take_the_identity_of_the_player() {
    let path = temp_file("mcrs-ban-it", "ban_and_pardon");
    let id = offline_player_uuid("blpardon");
    std::fs::write(
        &path,
        format!(r#"[{{"uuid": "{id}", "name": "blpardon"}}]"#),
    )
    .unwrap();
    let mut server = start(BanList::read(&path));
    let (admin, _) = server.join(ADMIN, "Admin");

    a_command_that_changes_nothing_does_not_write(&mut server, admin, &path);
    a_ban_with_a_reason_is_written(&mut server, admin, &path);
    a_pardon_is_written(&mut server, admin, &path);
    offline_names_keep_their_case(&mut server, admin);
    an_online_player_is_banned_by_profile(&mut server, admin);
}

fn a_command_that_changes_nothing_does_not_write(
    server: &mut PlayServer,
    admin: Entity,
    path: &Path,
) {
    std::fs::write(path, "kept").unwrap();

    replies(server, admin, "pardon blnothing");
    server.ticks(admin, 1);

    assert_eq!(std::fs::read_to_string(path).unwrap(), "kept");
}

fn a_ban_with_a_reason_is_written(server: &mut PlayServer, admin: Entity, path: &Path) {
    assert_eq!(
        replies(server, admin, "ban blreason griefing the spawn"),
        [banned(
            "blreason",
            "griefing the spawn".to_owned().into_text()
        )]
    );
    server.ticks(admin, 1);

    let id = offline_player_uuid("blreason");
    let bans = server.app.world().resource::<BanList>();
    assert_eq!(
        bans.get(&id).unwrap().reason.as_deref(),
        Some("griefing the spawn")
    );
    let read = BanList::read(path);
    let entry = read.get(&id).unwrap();
    assert_eq!(entry.name, "blreason");
    assert_eq!(entry.source, "Admin");
    assert_eq!(entry.reason.as_deref(), Some("griefing the spawn"));
}

fn a_pardon_is_written(server: &mut PlayServer, admin: Entity, path: &Path) {
    replies(server, admin, "pardon blpardon");
    server.ticks(admin, 1);

    let read = BanList::read(path);
    assert!(read.get(&offline_player_uuid("blpardon")).is_none());
    assert_eq!(read.entries().count(), 1);
}

fn offline_names_keep_their_case(server: &mut PlayServer, admin: Entity) {
    let upper = offline_player_uuid("BlCaseOne");
    let lower = offline_player_uuid("blcaseone");

    assert_eq!(
        replies(server, admin, "ban BlCaseOne"),
        [banned("BlCaseOne", default_reason())]
    );
    server.ticks(admin, 1);
    let bans = server.app.world().resource::<BanList>();
    assert!(bans.get(&upper).is_some());
    assert!(bans.get(&lower).is_none());

    assert_eq!(
        replies(server, admin, "ban blcaseone"),
        [banned("blcaseone", default_reason())]
    );
    server.ticks(admin, 1);
    assert_eq!(
        replies(server, admin, "pardon blcaseone"),
        [unbanned("blcaseone")]
    );
    server.ticks(admin, 1);
    let bans = server.app.world().resource::<BanList>();
    assert!(bans.get(&upper).is_some());
    assert!(bans.get(&lower).is_none());

    let list = replies(server, admin, "banlist");
    assert!(
        list.contains(&line("BlCaseOne", "Admin", default_reason())),
        "the copy of the dimension has the ban: {list:?}"
    );
}

fn an_online_player_is_banned_by_profile(server: &mut PlayServer, admin: Entity) {
    let (upper, lower) = (Uuid::from_u128(11), Uuid::from_u128(12));
    server.join(GAMEMASTER, "Watcher");
    server.join(upper, "Wa");
    server.join(lower, "wa");

    assert_eq!(
        replies(server, admin, "ban wATCHER"),
        [banned("Watcher", default_reason())]
    );
    server.ticks(admin, 1);
    let bans = server.app.world().resource::<BanList>();
    assert_eq!(bans.get(&GAMEMASTER).unwrap().name, "Watcher");

    replies(server, admin, "ban wa");
    server.ticks(admin, 1);
    let bans = server.app.world().resource::<BanList>();
    assert!(bans.get(&lower).is_some(), "the exact case goes first");
    assert!(bans.get(&upper).is_none(), "the exact case goes first");
}

#[test]
fn an_expired_ban_is_pardoned_and_replaced_in_the_list_and_the_file() {
    let path = temp_file("mcrs-ban-it", "expired");
    let expired = ["blexpired", "blpardoned"].map(|name| {
        let id = offline_player_uuid(name);
        format!(
            r#"{{"uuid": "{id}", "name": "{name}", "expires": "2021-01-01 00:00:00 +0000", "reason": "old"}}"#
        )
    });
    std::fs::write(&path, format!("[{}]", expired.join(", "))).unwrap();
    let mut server = start(BanList::read(&path));
    let (admin, _) = server.join(ADMIN, "Admin");

    assert_eq!(
        replies(&mut server, admin, "pardon blpardoned"),
        [unbanned("blpardoned")]
    );
    server.ticks(admin, 1);
    let bans = server.app.world().resource::<BanList>();
    assert!(bans.get(&offline_player_uuid("blpardoned")).is_none());
    assert_eq!(bans.entries().count(), 1);
    assert!(
        !std::fs::read_to_string(&path)
            .unwrap()
            .contains("blpardoned")
    );

    assert_eq!(
        replies(&mut server, admin, "ban blexpired fresh"),
        [banned("blexpired", "fresh".to_owned().into_text())]
    );
    server.ticks(admin, 1);
    let id = offline_player_uuid("blexpired");
    let bans = server.app.world().resource::<BanList>();
    assert_eq!(bans.active(&id).unwrap().reason.as_deref(), Some("fresh"));
    let file = std::fs::read_to_string(&path).unwrap();
    assert!(file.contains(r#""reason": "fresh""#), "{file}");
    assert!(file.contains(r#""expires": "forever""#), "{file}");
    assert!(!file.contains("2021"), "{file}");
}
