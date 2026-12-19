#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
release=$1 out=$(mkdir -p "$2" && cd "$2" && pwd)
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
jar=$(VANILLA_RELEASE=$release "$root/tools/vanilla-server/run.sh" fetch)
rm -rf "$out/server"; mkdir -p "$out/server/world/datapacks"; cd "$out/server"
cp "$jar" .
echo eula=true >eula.txt
printf 'online-mode=false\nserver-ip=127.0.0.1\nserver-port=%s\nlevel-type=minecraft\\:flat\n' "${BOT_PORT:-25630}" >server.properties
python3 -I "$here/forms.py" world/datapacks all "$release"
java -Xmx2G -jar server.jar nogui </dev/null >server.log 2>&1 & server=$!
trap 'kill $server 2>/dev/null || true' EXIT
until grep -q "Done (" server.log || ! kill -0 $server 2>/dev/null; do sleep 1; done
for f in world/datapacks/forms773/data/spec/*/*.json world/datapacks/forms773/data/spec/worldgen/biome/*.json; do
    kind=$(basename "$(dirname "$f")") name=$(basename "$f" .json)
    if grep -q "Errors in element spec:$name:" server.log; then
        echo "$kind $name rejected: $(grep -A40 "Errors in element spec:$name:" server.log | grep -m1 '^Caused by' | cut -c1-120)"
    else
        echo "$kind $name loaded"
    fi
done
