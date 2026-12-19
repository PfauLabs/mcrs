#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
commands=${1:-$here/queries.commands}
port="${VANILLA_PORT:-25567}"

if [ "${MINECRAFT_EULA:-}" != true ]; then
    echo "The Minecraft EULA is not accepted in this environment." >&2
    echo "Read https://aka.ms/MinecraftEULA; setting MINECRAFT_EULA=true states the acceptance." >&2
    exit 3
fi

jar=$("$root/tools/vanilla-server/run.sh" fetch)
work="$(dirname "$jar")/item-console"
rm -rf "$work"
mkdir -p "$work/world/datapacks"
cp -R "$here/pack" "$work/world/datapacks/itemprobe"
echo "eula=true" >"$work/eula.txt"
cat >"$work/server.properties" <<EOF
online-mode=false
server-ip=127.0.0.1
server-port=$port
level-seed=42
level-type=minecraft\:flat
generate-structures=false
spawn-monsters=false
spawn-animals=false
pause-when-empty-seconds=-1
enable-rcon=false
enable-query=false
EOF

fifo="$work/console"
mkfifo "$fifo"
log="$work/server.log"
(cd "$work" && exec java -Xmx2G -jar "$jar" nogui <"$fifo" >"$log" 2>&1) &
server=$!
exec 3>"$fifo"
trap 'kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true' EXIT

for _ in $(seq 1 300); do
    grep -q 'Done (' "$log" 2>/dev/null && break
    kill -0 "$server" 2>/dev/null || { echo "server exited early, see $log" >&2; exit 2; }
    sleep 1
done
grep -q 'Done (' "$log" || { echo "server did not start, see $log" >&2; exit 2; }

pause() {
    sleep "$1"
    kill -0 "$server" 2>/dev/null || { echo "server exited early, see $log" >&2; exit 2; }
}

start=$(wc -l <"$log")
while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in
        "") continue ;;
        "wait "*) pause "${line#wait }" ;;
        *)
            echo "> $line"
            echo "$line" >&3
            pause 0.3
            ;;
    esac
done <"$commands"
pause 1
echo stop >&3
for _ in $(seq 1 60); do
    kill -0 "$server" 2>/dev/null || break
    sleep 1
done
kill -0 "$server" 2>/dev/null && { echo "server did not stop in 60 s, see $log" >&2; exit 2; }
wait "$server" || true
tail -n "+$((start + 1))" "$log" | grep 'Server thread/INFO\|WARN\|ERROR' || true
