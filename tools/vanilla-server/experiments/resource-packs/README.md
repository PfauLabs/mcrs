# Resource packs

The experiments of `docs/spec/resource-pack-offer.md`, section 6. Run them from this directory with
Java 25 and `MINECRAFT_EULA=true`. Each run uses the three ports from `BOT_PORT` (default 25893) on
127.0.0.1: the server, the proxy and the server of the pack files.

## The answers of a vanilla client

    ./run.sh OUT client accept
    ./run.sh OUT client refuse

The vanilla server 26.4 offers one pack in CONFIGURATION. The vanilla client 26.4 of
`tools/vanilla-client` joins through `client.py`, which sends a list of pushes and pops to it in PLAY
and keeps its answers from the server. `servers_dat.py` writes the server list of the client, which
holds the choice of the player: take each pack of this server, or refuse it. The client has the name
`PackProbe` and its own game directory. The window is minimised and takes no focus. `run.sh` stops the client at its end.

`OUT/client.jsonl` has one line for each step. An event is the time in milliseconds after the start of
the step and a text: a packet that the script sent, or an answer. The number is the pack id, and
`server` is the pack of the vanilla server.

## The packets of a vanilla server

    ./run.sh OUT server 1.21.4 769

The arguments are the release and its protocol, from 769 to 778. The server requires a pack. The
scripted client `Decline` refuses it. `Take` takes it and then sends one answer with each result in
PLAY. `Control` does the same with a byte too many in each answer of PLAY. `OUT/server.jsonl` has the
packets of each client, and states if the server closed the connection. The server closes the
connection of `Take` at the result `declined`, because it requires a pack.

## The records

`record/client-accept.jsonl`, `record/client-refuse.jsonl` and `record/server.jsonl` are the output of
the runs of 2026-12-24. `record/server.jsonl` joins the runs of the ten protocols.
