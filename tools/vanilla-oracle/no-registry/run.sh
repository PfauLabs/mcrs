#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
oracle=$(cd "$here/.." && pwd)
release=$1
cases=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
out=$(mkdir -p "$(dirname "$3")" && cd "$(dirname "$3")" && pwd)/$(basename "$3")
source=${4:-$here/NoRegistryTexts.java}
program=$(basename "$source" .java)
work=${TMPDIR:-/tmp}/$program-$release
rm -rf "$work"; mkdir -p "$work/src/main/java/mcrs/noregistry"
cp -R "$oracle/gradle" "$oracle/gradlew" "$oracle/gradle.properties" "$work/"
grep -v "^include 'client-capture'" "$oracle/settings.gradle" >"$work/settings.gradle"
cp "$here/build.gradle" "$work/"
cp "$source" "$work/src/main/java/mcrs/noregistry/"
if [[ $release == 1.* ]]; then
    sed -i.bak "s/'net.fabricmc.fabric-loom'/'net.fabricmc.fabric-loom-remap'/
s/^\(.*\)minecraft \"com.mojang.*/&\n\1mappings loom.officialMojangMappings()/" "$work/build.gradle"
fi
(cd "$work" && ./gradlew --console=plain --no-daemon -q texts -Prelease="$release" -Pprogram="$program" -Pcases="$cases" -Pout="$out")
