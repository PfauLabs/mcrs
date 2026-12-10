use mcrs_minecraft_lang::Language;

use crate::command::commands::{OPERATOR, command, start};
use crate::support::chats;

#[test]
fn environment_attribute_get_lists_the_base_value_and_each_layer() {
    let mut server = start();
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 1);
    let mut lines = |line: &str| -> Vec<String> {
        let packets = command(&mut server, operator, line);
        chats(&packets)
            .iter()
            .map(|message| mcrs_minecraft_text_flatten::plain_text(&Language::default(), message))
            .collect()
    };

    assert_eq!(
        lines("environmentattribute minecraft:gameplay/can_start_raid get"),
        ["minecraft:gameplay/can_start_raid = true"]
    );

    lines("time set 3000");
    let villagers = [
        "minecraft:gameplay/villager_activity = work",
        "  Base value -> idle",
        "  0. Timeline override(work) -> work",
    ];
    for line in [
        "environmentattribute minecraft:gameplay/villager_activity get",
        "environmentattribute minecraft:gameplay/villager_activity get 10 64 10",
    ] {
        assert_eq!(lines(line), villagers, "{line}");
    }
}
