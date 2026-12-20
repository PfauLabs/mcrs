#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
release=$1 out=$(mkdir -p "$2" && cd "$2" && pwd)
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
jar=$(VANILLA_RELEASE=$release "$root/tools/vanilla-server/run.sh" fetch)
rm -rf "$out/server"; mkdir -p "$out/server/world/datapacks"; cd "$out/server"
cp "$jar" .
inner=$(unzip -l server.jar | awk '/META-INF\/versions\/.*\.jar/{print $4}')
unzip -p server.jar "$inner" >inner.jar
unzip -p inner.jar data/minecraft/dimension_type/overworld.json >overworld.json
read -r major minor < <(unzip -p inner.jar version.json | python3 -I -c \
    'import json,sys; v=json.load(sys.stdin)["pack_version"]; print(v["data_major"], v["data_minor"])')
python3 -I "$here/ranges.py" world/datapacks "${RANGES:-all}" overworld.json "$major" "$minor"
echo eula=true >eula.txt
printf 'online-mode=false\nserver-ip=127.0.0.1\nserver-port=%s\nlevel-type=minecraft\\:flat\n' "${BOT_PORT:-25631}" >server.properties
java -Xmx2G -jar server.jar nogui </dev/null >server.log 2>&1 & server=$!
trap 'kill $server 2>/dev/null || true' EXIT
until grep -q "Done (" server.log || ! kill -0 $server 2>/dev/null; do sleep 1; done
for f in world/datapacks/ranges773/data/spec/dimension_type/*.json; do
    name=$(basename "$f" .json)
    if grep -q "Errors in element spec:$name:" server.log; then
        echo "$name rejected: $(grep -A40 "Errors in element spec:$name:" server.log | grep -m1 '^Caused by' | cut -c1-160)"
    else
        echo "$name loaded"
    fi
done
