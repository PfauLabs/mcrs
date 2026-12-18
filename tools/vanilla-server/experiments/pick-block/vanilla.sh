#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
out=$(mkdir -p "$1" && cd "$1" && pwd)
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
sport=${PICK_BLOCK_PORT:-25921} tport=$((${PICK_BLOCK_PORT:-25921} + 1))
tee_bin="$root/target/release/mcrs_minecraft_client_recorder"
[ -x "$tee_bin" ] || (cd "$root" && cargo build --release -p mcrs_minecraft_client_recorder)
jar=$("$root/tools/vanilla-server/run.sh" fetch)
work="$out/server"
rm -rf "$work"; mkdir -p "$work"; cp "$jar" "$work/"
cd "$work"
echo eula=true >eula.txt
cat >server.properties <<P
online-mode=false
white-list=false
network-compression-threshold=-1
server-ip=127.0.0.1
server-port=$sport
level-type=minecraft\:flat
generate-structures=false
view-distance=2
simulation-distance=2
spawn-protection=0
P
python3 -I - PickProbe >ops.json <<'PY'
import hashlib, json, sys, uuid
digest = hashlib.md5(('OfflinePlayer:' + sys.argv[1]).encode()).digest()
print(json.dumps([{'uuid': str(uuid.UUID(bytes=digest, version=3)), 'name': sys.argv[1], 'level': 4,
                   'bypassesPlayerLimit': False}]))
PY
mkfifo in
sleep 100000 >in & holder=$!
java -Xmx2G -jar server.jar nogui <in >server.log 2>&1 & server=$!
trap 'kill $server $holder ${tee:-} ${client:-} 2>/dev/null || true' EXIT
await_log() {
    until grep -q "$1" server.log; do
        kill -0 "$2" 2>/dev/null || { echo "the process stopped before: $1" >&2; exit 1; }
        sleep 1
    done
}
await_log "Done (" $server
for c in "difficulty peaceful" "gamerule advance_time false" "time set noon"; do echo "$c" >in; done
"$tee_bin" tee 127.0.0.1:$tport 127.0.0.1:$sport "$out/probe.cap" >"$out/tee.out" 2>&1 & tee=$!
until grep -q "^connect the client" "$out/tee.out"; do sleep 1; done
(cd "$root" && VANILLA_CLIENT_NAME=PickProbe tools/vanilla-client/run.sh localhost:$tport "$here/vanilla.txt" \
    >"$out/client.out" 2>&1) & client=$!
await_log "PickProbe joined" $client
await_log "PickProbe left the game" $client
wait $tee || true
kill $client 2>/dev/null || true
echo stop >in; sleep 5
cp server.log "$out/server.log"
python3 -I "$here/decode.py" "$out/probe.cap" "$root/assets/mcrs/reports/packets.json" >"$out/probe.jsonl"
