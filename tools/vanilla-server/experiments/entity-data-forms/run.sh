#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
out=$(mkdir -p "$1" && cd "$1" && pwd)
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
sport=25596 tport=25595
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
network-compression-threshold=256
server-ip=127.0.0.1
server-port=$sport
level-seed=42
gamemode=creative
view-distance=6
simulation-distance=6
spawn-protection=0
enforce-secure-profile=false
P
mkfifo in
sleep 100000 >in & holder=$!
java -Xmx2G -jar server.jar nogui <in >server.log 2>&1 & server=$!
trap 'kill $server $holder ${tee:-} ${client:-} 2>/dev/null || true' EXIT
until grep -q "Done (" server.log; do sleep 1; done
"$tee_bin" tee 127.0.0.1:$tport 127.0.0.1:$sport "$out/session.cap" >"$out/tee.out" 2>&1 & tee=$!
until grep -q "^connect the client" "$out/tee.out"; do sleep 1; done
(cd "$root" && tools/vanilla-client/run.sh localhost:$tport "$here/input.txt" >"$out/client.out" 2>&1) & client=$!
until grep -q "Recorder joined" server.log; do sleep 1; done
sleep 5
while IFS= read -r c; do
    case "$c" in WAIT*) sleep "${c#WAIT }" ;; *) echo "$c" >in; sleep 0.2 ;; esac
done <"$here/commands.txt"
( sleep 120; kill $tee 2>/dev/null ) & wd=$!
wait $tee || true
kill $wd 2>/dev/null || true
echo stop >in; sleep 5
cp server.log "$out/server.log"
