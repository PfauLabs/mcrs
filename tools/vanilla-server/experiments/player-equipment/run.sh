#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
[ -n "${1:-}" ] || { echo "usage: run.sh <output directory>" >&2; exit 2; }
out=$(mkdir -p "$1" && cd "$1" && pwd)
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
port=${BOT_PORT:-25893}
java=${JAVA_HOME:+$JAVA_HOME/bin/}java
if nc -z 127.0.0.1 "$port" 2>/dev/null; then echo "port $port is already in use" >&2; exit 2; fi
jar=$(VANILLA_RELEASE=26.4 "$root/tools/vanilla-server/run.sh" fetch)
work="$out/server"
rm -rf "$work"; mkdir -p "$work"; cp "$jar" "$work/"
cd "$work"
echo eula=true >eula.txt
cat >server.properties <<P
online-mode=false
white-list=false
network-compression-threshold=-1
server-ip=127.0.0.1
server-port=$port
level-type=minecraft\:flat
generate-structures=false
view-distance=4
simulation-distance=4
spawn-protection=0
gamemode=creative
enforce-secure-profile=false
P
rm -f in; mkfifo in
sleep 100000 >in & holder=$!
"$java" -Xmx2G -jar server.jar nogui <in >server.log 2>&1 & server=$!
trap 'kill $server $holder 2>/dev/null || true; wait $server 2>/dev/null || true' EXIT
for _ in $(seq 480); do
    grep -q "Done (" server.log && break
    kill -0 $server 2>/dev/null || { echo "the server exited, see $work/server.log" >&2; exit 4; }
    sleep 0.5
done
python3 -I "$here/steps.py" "$port" "$root/assets/mcrs/protocol_translation/778/packets.json" in "$out"
