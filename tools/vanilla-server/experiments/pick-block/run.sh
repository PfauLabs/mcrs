#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
out=$(mkdir -p "$1" && cd "$1" && pwd)
shift
modes=("${@:-cases}")
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
sport=${PICK_BLOCK_PORT:-25911}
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
view-distance=4
simulation-distance=4
spawn-protection=0
enable-command-block=true
P
python3 -I - "${PICK_BLOCK_OP_LEVEL:-4}" Picker Target >ops.json <<'PY'
import hashlib, json, sys, uuid
ops = []
for name in sys.argv[2:]:
    digest = hashlib.md5(('OfflinePlayer:' + name).encode()).digest()
    ops.append({'uuid': str(uuid.UUID(bytes=digest, version=3)), 'name': name,
                'level': int(sys.argv[1]) if name == 'Picker' else 4,
                'bypassesPlayerLimit': False})
print(json.dumps(ops))
PY
mkfifo in
sleep 100000 >in & holder=$!
java -Xmx2G -jar server.jar nogui <in >server.log 2>&1 & server=$!
trap 'kill $server $holder 2>/dev/null || true' EXIT
until grep -q "Done (" server.log; do
    kill -0 $server 2>/dev/null || { echo "the server stopped before the start" >&2; exit 1; }
    sleep 1
done
for c in "difficulty peaceful" "gamerule spawn_mobs false" "gamerule advance_time false" \
    "gamerule advance_weather false" "time set noon"; do echo "$c" >in; done
for mode in "${modes[@]}"; do
    python3 -I "$here/client.py" 127.0.0.1 "$sport" "$work/in" "$work/server.log" \
        "$root/assets/mcrs/reports/registries.json" "$mode" >"$out/$mode.jsonl"
    sleep 2
done
echo stop >in; sleep 5
cp server.log "$out/server.log"
