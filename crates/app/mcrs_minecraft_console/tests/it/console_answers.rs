use crate::embedded_server::EmbeddedServer;
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_probe_trace::Target;

#[test]
fn a_console_line_returns_its_feedback_and_its_parse_error_in_english() {
    let server = EmbeddedServer::start(&Target::default(), BanList::default());

    let feedback = server
        .console(&["kill @e[type=!player]".to_owned()])
        .unwrap();
    let handed_off = server
        .console_until(
            &["execute in minecraft:the_nether run kill @e[type=!player]".to_owned()],
            "execute in minecraft:the_nether run say console-end",
        )
        .unwrap();
    let parse_error = server.console(&["kill @e[limit=0]".to_owned()]).unwrap();
    server.stop();

    assert_eq!(feedback, ["No entity was found"]);
    assert_eq!(handed_off, ["No entity was found"]);
    assert_eq!(parse_error.len(), 2, "{parse_error:?}");
    assert_eq!(parse_error[0], "Limit must be at least 1");
    assert!(
        parse_error[1].ends_with("@e[limit=0]<--[HERE]"),
        "{parse_error:?}"
    );
}
