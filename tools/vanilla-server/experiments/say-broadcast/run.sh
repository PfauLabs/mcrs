#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
inputs=$(cd "${INPUTS:-$here}" && pwd)
root=$(cd "$here/../../../.." && pwd)
out=$(mkdir -p "$1" && cd "$1" && pwd)
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
base=${PORT_BASE:-25741}
sport=$base rport=$((base + 1)) wport=$((base + 2))
tee_bin="$root/target/release/mcrs_minecraft_client_recorder"
[ -x "$tee_bin" ] || (cd "$root" && cargo build --release -p mcrs_minecraft_client_recorder)
jar=$("$root/tools/vanilla-server/run.sh" fetch)
client_dir="$root/target/vanilla-client/$(basename "$(dirname "$jar")")"
work="$out/server"
rm -rf "$work"; mkdir -p "$work"; cp "$jar" "$work/"
cd "$work"
echo eula=true >eula.txt
cat >server.properties <<P
online-mode=false
white-list=false
network-compression-threshold=256
server-ip=127.0.0.1
server-port=$sport
level-type=minecraft\:flat
generate-structures=false
view-distance=2
simulation-distance=2
spawn-protection=0
enforce-secure-profile=false
enable-command-block=true
P
mkfifo in
sleep 100000 >in & holder=$!
java -Xmx2G -jar server.jar nogui <in >server.log 2>&1 & server=$!
trap 'kill $server $holder ${rtee:-} ${wtee:-} ${recorder:-} ${watcher:-} 2>/dev/null || true' EXIT
await_log() {
    until grep -q "$1" server.log; do
        kill -0 "$2" 2>/dev/null || { echo "the process stopped before: $1" >&2; exit 1; }
        sleep 1
    done
}
await_log "Done (" $server

"$tee_bin" tee 127.0.0.1:$wport 127.0.0.1:$sport "$out/watcher.cap" >"$out/watcher-tee.out" 2>&1 & wtee=$!
until grep -q "^connect the client" "$out/watcher-tee.out"; do sleep 1; done
(cd "$root" && VANILLA_CLIENT_NAME=Watcher tools/vanilla-client/run.sh localhost:$wport "$inputs/watcher.txt" \
    >"$out/watcher-client.out" 2>&1) & watcher=$!
await_log "Watcher joined" $watcher

"$tee_bin" tee 127.0.0.1:$rport 127.0.0.1:$sport "$out/recorder.cap" >"$out/recorder-tee.out" 2>&1 & rtee=$!
until grep -q "^connect the client" "$out/recorder-tee.out"; do sleep 1; done
(cd "$root" && VANILLA_CLIENT_NAME=Recorder tools/vanilla-client/run.sh localhost:$rport "$inputs/recorder.txt" \
    >"$out/recorder-client.out" 2>&1) & recorder=$!
await_log "Recorder joined" $recorder
sleep 3

while IFS= read -r c; do
    case "$c" in WAIT*) sleep "${c#WAIT }" ;; *) echo "$c" >in; sleep 1 ;; esac
done <"$inputs/commands.txt"

await_log "Recorder left the game" $recorder
wait $rtee || true
echo "kick Watcher" >in
wait $wtee || true
sleep 2
kill $recorder $watcher 2>/dev/null || true
echo stop >in; sleep 5
cp server.log "$out/server.log"
cp "$client_dir/game/logs/latest.log" "$out/recorder-client.log" || echo "no client log of Recorder" >&2
cp "$client_dir/game-Watcher/logs/latest.log" "$out/watcher-client.log" || echo "no client log of Watcher" >&2
for who in recorder watcher; do
    python3 -I "$here/decode.py" "$out/$who.cap" "$root/assets/mcrs/reports/packets.json" >"$out/$who.jsonl"
done
