# Texts and dialogs with no registries

The inputs of the experiment "no registry texts" of `docs/spec/login.md`, LOGIN-OTH-006, and of
`docs/spec/dialog.md`, DLG-WIRE-002. A scripted server sends one text or one dialog of `cases.json`
to a real client with a hidden window.

    MINECRAFT_EULA=true PORT=25571 ./run.sh RELEASE PROTOCOL CASE OUT

An example of RELEASE and PROTOCOL is `26.1.2 775` or `26.4 778`. `VANILLA_ROOT` names another
checkout that already has the files of the client.

| Case | State | Sent value |
|------|-------|------------|
| `login-plain` | LOGIN | a reason with the hover of an item with no components |
| `login-enchanted` | LOGIN | the same reason, with an enchantment in the hover |
| `configuration-plain` | CONFIGURATION | a reason with the hover of an item with no components |
| `configuration-enchanted` | CONFIGURATION | the same reason, with an enchantment in the hover |
| `dialog-text` | CONFIGURATION | an inline dialog with a text |
| `dialog-item` | CONFIGURATION | an inline dialog with an item with no components |
| `dialog-key` | CONFIGURATION | an inline dialog with a `show_dialog` action that names a dialog id |

`OUT/RELEASE-CASE.server` says whether the client closed the connection. The log of the client is
`OUT/RELEASE-CASE.client`; it has the decode error. The last line of the output says whether the
client process still runs.
