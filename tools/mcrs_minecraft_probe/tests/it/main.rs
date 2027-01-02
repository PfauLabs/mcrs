use mcrs_minecraft_probe::redact_decode_error;
use mcrs_minecraft_text::Text;

#[test]
fn a_decode_error_disconnect_names_no_class() {
    let cases = [
        (
            "Internal Exception: org.example.FrameError: org.example.io.ReadError: Packet play/serverbound/minecraft:punch (PunchFrame) was larger than I expected, found 1 bytes extra",
            "Internal Exception: <decode error>: Packet play/serverbound/minecraft:punch was larger than I expected, found 1 bytes extra",
        ),
        (
            "Internal Exception: org.example.FrameError: the frame is too long",
            "Internal Exception: <decode error>: the frame is too long",
        ),
        (
            "Internal Exception: Packet play/serverbound/minecraft:punch (PunchFrame) was larger",
            "Internal Exception: Packet play/serverbound/minecraft:punch (PunchFrame) was larger",
        ),
        ("Timed out: see the log.", "Timed out: see the log."),
    ];
    for (received, recorded) in cases {
        let reason = Text::translate("disconnect.genericReason", [Text::plain(received)]);
        assert_eq!(
            redact_decode_error(reason),
            Text::translate("disconnect.genericReason", [Text::plain(recorded)]),
            "{received}"
        );
    }
}
