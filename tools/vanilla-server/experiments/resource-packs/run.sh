#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
usage="usage: run.sh <output directory> server <release> <protocol> | client accept|refuse"
[ $# -ge 3 ] || { echo "$usage" >&2; exit 2; }
mode=$2
case "$mode" in
    server) release=$3 protocol=${4:?$usage} required=true ;;
    client)
        release=26.4 protocol=778 required=false
        case "$3" in accept) policy=1 ;; refuse) policy=0 ;; *) echo "$usage" >&2; exit 2 ;; esac
        ;;
    *) echo "$usage" >&2; exit 2 ;;
esac
out=$(mkdir -p "$1" && cd "$1" && pwd)
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
port=${BOT_PORT:-25893}
listen=$((port + 1))
files=$((port + 2))
java=${JAVA_HOME:+$JAVA_HOME/bin/}java
for used in "$port" "$listen" "$files"; do
    if nc -z 127.0.0.1 "$used" 2>/dev/null; then echo "port $used is already in use" >&2; exit 2; fi
done
packets="$root/assets/mcrs/protocol_translation/$protocol/packets.json"
jar=$(VANILLA_RELEASE=$release "$root/tools/vanilla-server/run.sh" fetch)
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
resource-pack=http\://127.0.0.1\:$files/hash
resource-pack-id=00000000-0000-0000-0000-0000000000ff
resource-pack-prompt={"text"\:"Take the pack"}
require-resource-pack=$required
P
pids=()
"$java" -Xmx2G -jar server.jar nogui >server.log 2>&1 </dev/null & pids+=($!)
trap 'for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done; wait "${pids[@]}" 2>/dev/null || true' EXIT
for _ in $(seq 480); do
    grep -q "Done (" server.log && break
    kill -0 "${pids[0]}" 2>/dev/null || { echo "the server exited, see $work/server.log" >&2; exit 4; }
    sleep 0.5
done
if [ "$mode" = server ]; then
    python3 -I "$here/server.py" "$port" "$protocol" "$packets" "$out"
    exit
fi
name=PackProbe
game="$root/target/vanilla-client/26.4/game-$name"
mkdir -p "$game"
python3 -I "$here/servers_dat.py" "$game/servers.dat" "127.0.0.1:$listen" "$policy"
echo "auto 1000000" >"$out/input.txt"
python3 -I "$here/client.py" "$listen" "$port" "$packets" "$files" "$out" & script=$!
pids+=("$script")
VANILLA_RELEASE=26.4 VANILLA_CLIENT_NAME=$name "$root/tools/vanilla-client/run.sh" "127.0.0.1:$listen" \
    "$out/input.txt" >"$out/client.log" 2>&1 & pids+=($!)
wait "$script"
