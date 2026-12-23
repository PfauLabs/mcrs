use std::path::Path;

use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_access::{Whitelist, WhitelistEntry};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_vanilla_access::AccessPlugin;

use crate::host_app::PlayServer;
use crate::support::{ADMIN, GAMEMASTER, access_server, failed, named, replies, reply, temp_file};

fn start(whitelist: Whitelist) -> PlayServer {
    access_server(AccessPlugin {
        whitelist,
        ..Default::default()
    })
}

fn none() -> Text<Named> {
    Text::translate("commands.whitelist.none", Vec::<Text<Named>>::new())
}

fn has(server: &PlayServer, id: &Uuid) -> bool {
    server.app.world().resource::<Whitelist>().contains(id)
}

fn enabled(server: &PlayServer) -> bool {
    server.app.world().resource::<Whitelist>().is_enabled()
}

fn in_one_pass(server: &mut PlayServer, anchor: Entity, lines: [&str; 2]) {
    for line in lines {
        server.queue(
            anchor,
            &ServerboundChatCommand {
                command: Bounded(line),
            },
        );
    }
    server.ticks(anchor, 2);
}

#[test]
fn whitelist_commands_keep_the_list_the_file_and_the_identity_of_players() {
    let path = temp_file("mcrs-whitelist-it", "commands");
    let mut server = start(Whitelist::read(&path));
    let (admin, _) = server.join(ADMIN, "Admin");
    let (gamemaster, _) = server.join(GAMEMASTER, "Gamemaster");

    assert_ne!(
        replies(&mut server, gamemaster, "whitelist list"),
        [none()],
        "the command requires the level of admins"
    );
    assert_eq!(replies(&mut server, admin, "whitelist list"), [none()]);
    switches_and_failures_leave_the_file(&mut server, admin, &path);
    add_writes_the_file(&mut server, admin, &path);
    reload_reads_the_file(&mut server, admin, &path);
    remove_compares_the_id(&mut server, admin, &path);
    add_of_an_online_player_takes_its_profile(&mut server, admin);
    a_command_reads_the_edit_before_it_in_the_pass(&mut server, admin);
    an_online_name_takes_the_exact_case_first(&mut server, admin);
}

fn switches_and_failures_leave_the_file(server: &mut PlayServer, admin: Entity, path: &Path) {
    std::fs::write(path, "kept").unwrap();

    assert_eq!(
        replies(server, admin, "whitelist off"),
        [failed("commands.whitelist.alreadyOff")]
    );
    assert_eq!(
        replies(server, admin, "whitelist on"),
        [reply("commands.whitelist.enabled")]
    );
    server.ticks(admin, 1);
    assert!(enabled(server));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "kept", "on");
    assert_eq!(
        replies(server, admin, "whitelist on"),
        [failed("commands.whitelist.alreadyOn")]
    );
    assert_eq!(
        replies(server, admin, "whitelist off"),
        [reply("commands.whitelist.disabled")]
    );
    server.ticks(admin, 1);
    assert!(!enabled(server));

    std::fs::write(path, "kept").unwrap();
    assert_eq!(
        replies(server, admin, "whitelist remove Wa"),
        [failed("commands.whitelist.remove.failed")]
    );
    server.ticks(admin, 1);
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        "kept",
        "a failed remove"
    );
}

fn add_writes_the_file(server: &mut PlayServer, admin: Entity, path: &Path) {
    assert_eq!(
        replies(server, admin, "whitelist add Wa"),
        [named("commands.whitelist.add.success", "Wa")]
    );
    server.ticks(admin, 1);
    let id = WhitelistEntry::offline("Wa").uuid;
    assert!(has(server, &id));
    assert!(Whitelist::read(path).contains(&id));
    assert_eq!(
        replies(server, admin, "whitelist add Wa"),
        [failed("commands.whitelist.add.failed")],
        "the add reaches the copy of the dimension"
    );
}

fn reload_reads_the_file(server: &mut PlayServer, admin: Entity, path: &Path) {
    let id = WhitelistEntry::offline("wn").uuid;
    std::fs::write(path, format!(r#"[{{"uuid": "{id}", "name": "wn"}}]"#)).unwrap();
    server.ticks(admin, 1);
    assert!(!has(server, &id));

    assert_eq!(
        replies(server, admin, "whitelist reload"),
        [reply("commands.whitelist.reloaded")]
    );
    server.ticks(admin, 1);
    assert!(has(server, &id));
    assert_eq!(
        replies(server, admin, "whitelist list"),
        [Text::translate_args(
            "commands.whitelist.list",
            vec![1.into(), "wn".to_owned().into()],
        )]
    );

    std::fs::remove_file(path).unwrap();
    assert_eq!(
        replies(server, admin, "whitelist reload"),
        [reply("commands.whitelist.reloaded")],
        "without a file"
    );
    server.ticks(admin, 1);
    assert!(has(server, &id));
    assert!(!path.exists());
}

fn remove_compares_the_id(server: &mut PlayServer, admin: Entity, path: &Path) {
    let wf = WhitelistEntry::offline("Wf").uuid;
    std::fs::write(path, format!(r#"[{{"uuid": "{wf}", "name": "Other"}}]"#)).unwrap();
    replies(server, admin, "whitelist reload");
    server.ticks(admin, 1);

    assert_eq!(
        replies(server, admin, "whitelist remove Other"),
        [failed("commands.whitelist.remove.failed")]
    );
    assert_eq!(
        replies(server, admin, "whitelist remove Wf"),
        [named("commands.whitelist.remove.success", "Wf")]
    );
    server.ticks(admin, 1);
    assert_eq!(std::fs::read_to_string(path).unwrap(), "[]");
}

fn add_of_an_online_player_takes_its_profile(server: &mut PlayServer, admin: Entity) {
    assert_eq!(
        replies(server, admin, "whitelist add aDMIN"),
        [named("commands.whitelist.add.success", "Admin")]
    );
    server.ticks(admin, 1);
    assert!(has(server, &ADMIN));
}

fn a_command_reads_the_edit_before_it_in_the_pass(server: &mut PlayServer, admin: Entity) {
    in_one_pass(server, admin, ["whitelist add Wp", "whitelist remove Wp"]);
    assert!(!has(server, &WhitelistEntry::offline("Wp").uuid));

    in_one_pass(server, admin, ["whitelist on", "whitelist off"]);
    assert!(!enabled(server));
}

fn an_online_name_takes_the_exact_case_first(server: &mut PlayServer, admin: Entity) {
    let (upper, lower) = (Uuid::from_u128(11), Uuid::from_u128(12));
    server.join(upper, "Wa");
    server.join(lower, "wa");

    replies(server, admin, "whitelist add wa");
    server.ticks(admin, 1);

    assert!(has(server, &lower));
    assert!(!has(server, &upper));
}
