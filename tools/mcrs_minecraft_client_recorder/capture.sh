#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
[ $# -eq 2 ] || { echo "usage: MINECRAFT_EULA=true $0 RELEASE OUT_FILE" >&2; exit 2; }
release=$1 out=$2
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true to state the acceptance" >&2; exit 3; }

server_port=25566
tee_port=25565
work="$root/target/capture/$release"
mkdir -p "$work" "$(dirname "$out")"
out=$(cd "$(dirname "$out")" && pwd)/$(basename "$out")
cat >"$work/input.txt" <<'INPUT'
auto 100
0 none 0 0
10 none 90 10
30 none 180 -10
50 none 270 10
70 none 0 0
80 inventory
100 click:36
120 close
140 leave
INPUT

cd "$root"
cargo build --release -p mcrs_minecraft_client_recorder
tee_bin="$root/target/release/mcrs_minecraft_client_recorder"

if nc -z 127.0.0.1 "$server_port" 2>/dev/null; then
    echo "port $server_port is already in use" >&2
    exit 2
fi
VANILLA_RELEASE=$release VANILLA_PORT=$server_port VANILLA_COMPRESSION=${VANILLA_COMPRESSION:-256} \
    tools/vanilla-server/run.sh serve >"$work/server.out" 2>&1 &
server=$!
tee_pid=
client=
trap 'kill $server $tee_pid $client 2>/dev/null || true' EXIT
until nc -z 127.0.0.1 "$server_port" 2>/dev/null; do
    kill -0 $server 2>/dev/null || { echo "server exited early, see $work/server.out" >&2; exit 2; }
    sleep 1
done

"$tee_bin" tee 127.0.0.1:$tee_port 127.0.0.1:$server_port "$out" >"$work/tee.out" 2>&1 &
tee_pid=$!
ready_by=$((SECONDS + 60))
until grep -q "^connect the client" "$work/tee.out"; do
    kill -0 $tee_pid 2>/dev/null || { echo "tee exited early, see $work/tee.out" >&2; exit 2; }
    ((SECONDS < ready_by)) || { echo "tee is not ready after 60 s, see $work/tee.out" >&2; exit 2; }
    sleep 1
done

VANILLA_RELEASE=$release tools/vanilla-client/run.sh localhost:$tee_port "$work/input.txt" \
    ${MAX_FPS:+"$MAX_FPS"} >"$work/client.out" 2>&1 &
client=$!

( sleep "${CAPTURE_SECONDS:-240}"; kill $tee_pid 2>/dev/null ) &
watchdog=$!
tee_status=0
wait $tee_pid || tee_status=$?
kill $watchdog 2>/dev/null || true
"$tee_bin" tee dump "$out"
exit $tee_status
