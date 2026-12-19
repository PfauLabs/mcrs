#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
[ -n "${1:-}" ] || { echo "usage: integrated.sh <output directory>" >&2; exit 2; }
out=$(mkdir -p "$1" && cd "$1" && pwd)
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
port=${BOT_PORT:-25893}
name=Owner
id=$(jq -r .id "$root/assets/minecraft/version.json")
saves="$root/target/vanilla-client/$id/game-$name/saves"
jar=$("$root/tools/vanilla-server/run.sh" fetch)
work="$out/server"
rm -rf "$work"; mkdir -p "$work"
cd "$work"
echo eula=true >eula.txt
cat >server.properties <<P
online-mode=false
server-ip=127.0.0.1
server-port=$port
level-name=E2
level-type=minecraft\:flat
generate-structures=false
difficulty=hard
view-distance=2
P
mkfifo in
sleep 100000 >in & holder=$!
java -Xmx2G -jar "$jar" nogui <in >server.log 2>&1 & server=$!
client=
trap 'kill ${server:-} ${holder:-} ${client:-} 2>/dev/null || true' EXIT
for _ in $(seq 240); do
    grep -q 'Done (' server.log && break
    kill -0 $server 2>/dev/null || { echo "the server exited early" >&2; exit 4; }
    sleep 0.5
done
grep -q 'Done (' server.log || { echo "the server did not start" >&2; exit 4; }
echo stop >in
for _ in $(seq 120); do kill -0 $server 2>/dev/null || break; sleep 0.5; done
kill -0 $server 2>/dev/null && { echo "the server did not stop" >&2; exit 4; }
kill $holder 2>/dev/null || true
python3 -I "$here/level.py" E2/level.dat allow_commands
rm -rf "$saves/E2"; mkdir -p "$saves"; cp -R E2 "$saves/E2"
session() {
    local input=$1 log=$2
    MINECRAFT_EULA=true VANILLA_CLIENT_NAME=$name "$root/tools/vanilla-client/run.sh" singleplayer:E2 "$input" \
        >"$log" 2>&1 & client=$!
    for _ in $(seq 600); do
        grep -q 'input: leave' "$log" && break
        kill -0 $client 2>/dev/null || { echo "the client exited early, see $log" >&2; exit 5; }
        sleep 0.5
    done
    grep -q 'input: leave' "$log" || { echo "no leave in $log" >&2; exit 5; }
    for _ in $(seq 120); do
        grep -q 'Saving chunks for level .*the_nether' "$log" && break
        kill -0 $client 2>/dev/null || { echo "the client exited early, see $log" >&2; exit 5; }
        sleep 0.5
    done
    sleep 3
    kill $client 2>/dev/null || true
    wait $client 2>/dev/null || true
    client=
    grep -o '\[CHAT\] .*' "$log" || true
    python3 -I "$here/level.py" "$saves/E2/level.dat"
}
session "$here/integrated-1.txt" "$out/client-1.log"
session "$here/integrated-2.txt" "$out/client-2.log"
