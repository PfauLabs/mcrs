#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
out=$(mkdir -p "$1" && cd "$1" && pwd)
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
sport=${CHAT_CHECKS_PORT:-25871} tport=$((${CHAT_CHECKS_PORT:-25871} + 1))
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
network-compression-threshold=-1
server-ip=127.0.0.1
server-port=$sport
level-type=minecraft\:flat
generate-structures=false
view-distance=2
simulation-distance=2
spawn-protection=0
P
python3 -I - ChatChecker chatcrafter chatrespawner >ops.json <<'PY'
import hashlib, json, sys, uuid
ops = []
for name in sys.argv[1:]:
    digest = hashlib.md5(('OfflinePlayer:' + name).encode()).digest()
    ops.append({'uuid': str(uuid.UUID(bytes=digest, version=3)), 'name': name, 'level': 4,
                'bypassesPlayerLimit': False})
print(json.dumps(ops))
PY
mkfifo in
sleep 100000 >in & holder=$!
java -Xmx2G -jar server.jar nogui <in >server.log 2>&1 & server=$!
trap 'kill $server $holder ${tee_pid:-} ${client:-} 2>/dev/null || true' EXIT
await_log() {
    until grep -q "$1" server.log; do
        kill -0 "$2" 2>/dev/null || { echo "the process stopped before: $1" >&2; exit 1; }
        sleep 1
    done
}
await_log "Done (" $server
echo "difficulty peaceful" >in

"$tee_bin" tee 127.0.0.1:$tport 127.0.0.1:$sport "$out/vanilla.cap" >"$out/tee.out" 2>&1 & tee_pid=$!
until grep -q "^connect the client" "$out/tee.out"; do sleep 1; done
(cd "$root" && VANILLA_CLIENT_NAME=ChatChecker tools/vanilla-client/run.sh localhost:$tport "$here/vanilla.txt" \
    >"$out/vanilla-client.out" 2>&1) & client=$!
await_log "ChatChecker joined" $client
sleep 30

python3 -I "$here/client.py" 127.0.0.1 $sport chatcrafter checks >"$out/checks.jsonl"
python3 -I "$here/client.py" 127.0.0.1 $sport chatrespawner respawn >"$out/respawn.jsonl"

await_log "ChatChecker left the game" $client
wait $tee_pid || true
kill $client 2>/dev/null || true
echo stop >in; sleep 5
cp server.log "$out/server.log"
cp "$client_dir/game-ChatChecker/logs/latest.log" "$out/vanilla-client.log" || echo "no client log of ChatChecker" >&2
python3 -I "$here/../say-broadcast/decode.py" "$out/vanilla.cap" "$root/assets/mcrs/reports/packets.json" \
    >"$out/vanilla.jsonl"
python3 -I "$here/serverbound.py" "$out/vanilla.cap" "$root/assets/mcrs/reports/packets.json" \
    >"$out/vanilla-serverbound.jsonl"
