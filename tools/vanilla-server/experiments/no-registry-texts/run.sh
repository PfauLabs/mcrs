#!/usr/bin/env bash
set -euo pipefail
[ $# -eq 4 ] || { echo "usage: [PORT=25571] $0 RELEASE PROTOCOL CASE OUT_DIR" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
client_root=${VANILLA_ROOT:-$root}
release=$1 protocol=$2 name=$3 out=$4 port=${PORT:-25571}
mkdir -p "$out"
printf 'auto 1000000\n' >"$out/input.txt"
python3 -I "$here/serve.py" "$port" "$protocol" \
    "$root/assets/mcrs/protocol_translation/$protocol/packets.json" "$name" 20 >"$out/$release-$name.server" &
server=$!
VANILLA_RELEASE=$release VANILLA_CLIENT_HIDDEN=true "$client_root/tools/vanilla-client/run.sh" \
    "127.0.0.1:$port" "$out/input.txt" >"$out/$release-$name.client" 2>&1 &
client=$!
trap 'kill "$client" "$server" 2>/dev/null || true' EXIT
wait "$server" || true
cat "$out/$release-$name.server"
if kill -0 "$client" 2>/dev/null; then echo "$name: the client runs"; else echo "$name: the client ended"; fi
