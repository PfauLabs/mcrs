#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
source "$root/tools/vanilla-server/run.sh"

if [ "${MINECRAFT_EULA:-}" != true ]; then
    echo "The Minecraft EULA is not accepted in this environment." >&2
    echo "Read https://aka.ms/MinecraftEULA; setting MINECRAFT_EULA=true states the acceptance." >&2
    exit 3
fi
[ $# -ge 2 ] || { echo "usage: [VANILLA_RELEASE=ID] $0 SERVER INPUT_FILE [MAX_FPS]" >&2; exit 2; }
server=$1 input=$2 max_fps=${3:-260} minimize=$([ $# -ge 3 ] && echo false || echo true)
name=${VANILLA_CLIENT_NAME:-Recorder}
hidden=${VANILLA_CLIENT_HIDDEN:-false}
[ "$hidden" = false ] || minimize=false
[[ $name =~ ^[A-Za-z0-9_]{3,16}$ ]] || { echo "VANILLA_CLIENT_NAME must be 3 to 16 letters, digits or _" >&2; exit 2; }

resolve_release || exit 2
id=$release_id
work="$root/target/vanilla-client/$id"
libraries="$root/target/vanilla-client/libraries"
assets="$root/target/vanilla-client/assets"
mkdir -p "$work" "$libraries" "$assets/indexes" "$assets/objects" \
    "$work/natives/lwjgl" "$work/natives/jna" "$work/natives/netty"

package="$work/$id.json"
fetch_verified "$package" "$package_url" "$package_sha1" || exit 2
fetch_verified "$work/client.jar" \
    "$(jq -r '.downloads.client.url' "$package")" \
    "$(jq -r '.downloads.client.sha1' "$package")" \
    "$(jq -r '.downloads.client.size' "$package")" || exit 2

classpath=
while IFS=$'\t' read -r path url sha1 size; do
    mkdir -p "$(dirname "$libraries/$path")"
    fetch_verified "$libraries/$path" "$url" "$sha1" "$size" || exit 2
    classpath="$classpath$libraries/$path:"
done < <(jq -r '.libraries[]
    | select(.rules == null or any(.rules[]; .action == "allow" and .os.name == "osx"))
    | .downloads.artifact | [.path, .url, .sha1, (.size | tostring)] | @tsv' "$package")
classpath="$classpath$work/client.jar"

index_id=$(jq -r '.assetIndex.id' "$package")
index="$assets/indexes/$index_id.json"
fetch_verified "$index" "$(jq -r '.assetIndex.url' "$package")" "$(jq -r '.assetIndex.sha1' "$package")" || exit 2
jq -r '.objects[] | .hash' "$index" | sort -u | while read -r hash; do
    object="$assets/objects/${hash:0:2}/$hash"
    [ -f "$object" ] || echo "$hash"
done | xargs -P 16 -n 1 sh -c '
    hash=$1 dir="$0/objects/$(echo "$1" | cut -c1-2)"
    mkdir -p "$dir"
    curl -fsSL --retry 3 -o "$dir/$hash" "https://resources.download.minecraft.net/${dir##*/}/$hash" &&
        [ "$(shasum -a 1 "$dir/$hash" | cut -d" " -f1)" = "$hash" ] ||
        { rm -f "$dir/$hash"; echo "bad asset $hash" >&2; exit 255; }
' "$assets"

mappings=
if jq -e '.downloads.client_mappings' "$package" >/dev/null; then
    [ "$hidden" = false ] || { echo "VANILLA_CLIENT_HIDDEN needs a release without client_mappings" >&2; exit 2; }
    mappings="$work/client_mappings.txt"
    fetch_verified "$mappings" \
        "$(jq -r '.downloads.client_mappings.url' "$package")" \
        "$(jq -r '.downloads.client_mappings.sha1' "$package")" \
        "$(jq -r '.downloads.client_mappings.size' "$package")" || exit 2
    agent_source="$here/agent-mapped"
    agent_classpath=
else
    agent_source="$here/agent"
    agent_classpath=$classpath
fi
game="$work/game"
[ "$name" = Recorder ] || game="$work/game-$name"
agent="$game/input-agent.jar"
classes="$game/agent-classes"
rm -rf "$classes"
mkdir -p "$classes"
javac --release 25 ${agent_classpath:+-cp "$agent_classpath"} -d "$classes" "$agent_source"/mcrs/input/*.java "$here"/agent-common/mcrs/input/*.java
printf 'Premain-Class: mcrs.input.Agent\n' >"$classes/manifest.txt"
jar --create --file "$agent" --manifest "$classes/manifest.txt" -C "$classes" mcrs
data_version=$(unzip -p "$work/client.jar" version.json | jq -r '.world_version')

mkdir -p "$game"
cat >"$game/options.txt" <<EOF
version:$data_version
onboardAccessibility:false
skipMultiplayerWarning:true
joinedFirstServer:true
pauseOnLostFocus:false
tutorialStep:none
narrator:0
enableVsync:false
maxFps:$max_fps
inactivityFpsLimit:minimized
renderDistance:2
simulationDistance:5
soundCategory_master:0.0
fullscreen:false
EOF

case "$server" in
    singleplayer:*) quick_play=(--quickPlaySingleplayer "${server#singleplayer:}") ;;
    *) quick_play=(--quickPlayMultiplayer "$server") ;;
esac
cd "$game"
SDL_MAC_BACKGROUND_APP=1 SDL_WINDOW_ACTIVATE_WHEN_SHOWN=0 exec java \
    -XstartOnFirstThread -Xmx2G -XX:+UseZGC \
    --enable-native-access=ALL-UNNAMED --add-exports java.base/jdk.internal.misc=ALL-UNNAMED \
    -Dorg.lwjgl.system.SharedLibraryExtractPath="$game/natives/lwjgl" \
    -Djna.tmpdir="$game/natives/jna" -Dio.netty.native.workdir="$game/natives/netty" \
    -Dmcrs.minimize="$minimize" -Dmcrs.hidden="$hidden" -Dmcrs.mappings="$mappings" -javaagent:"$agent"="$input" \
    -cp "$classpath" "$(jq -r '.mainClass' "$package")" \
    --username "$name" --version "$id" --gameDir "$game" --assetsDir "$assets" \
    --assetIndex "$index_id" --uuid 00000000-0000-3000-8000-000000000000 --accessToken 0 \
    --clientId 0 --xuid 0 --versionType snapshot --width 427 --height 240 \
    "${quick_play[@]}"
