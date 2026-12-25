#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
[ $# -ge 1 ] || { echo "usage: $0 OUT_DIR [MODE]..." >&2; exit 2; }
out=$(mkdir -p "$1" && cd "$1" && pwd)
shift
modes=("${@:-combat}")
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
port=${ENCHANTMENT_COMBAT_PORT:-25931}
jar=$("$root/tools/vanilla-server/run.sh" fetch)
work="$out/server"
rm -rf "$work"; mkdir -p "$work/world/datapacks"; cp "$jar" "$work/"
python3 -I "$here/make_pack.py" "$jar" "$work/world/datapacks/example"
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
view-distance=2
simulation-distance=2
spawn-protection=0
initial-enabled-packs=vanilla,file/example
P
mkfifo in
sleep 100000 >in & holder=$!
java -Xmx2G -jar server.jar nogui <in >server.log 2>&1 & server=$!
trap 'kill $server $holder 2>/dev/null || true' EXIT
until grep -q "Done (" server.log; do
    kill -0 $server 2>/dev/null || { echo "the server stopped before the start" >&2; exit 1; }
    sleep 1
done
status=0
for mode in "${modes[@]}"; do
    python3 -I "$here/$mode.py" 127.0.0.1 "$port" "$work/in" "$work/server.log" \
        "$root/assets/mcrs/reports/registries.json" >"$out/$mode.jsonl" || status=1
done
echo stop >in
wait $server || true
exit $status
