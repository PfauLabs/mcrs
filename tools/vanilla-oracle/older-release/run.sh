#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
oracle=$(cd "$here/.." && pwd)
release=$1 golden=$2
input=$(cd "$(dirname "$3")" && pwd)/$(basename "$3")
out=$(mkdir -p "$4" && cd "$4" && pwd)
case $release in
    26.1.2 | 26.2) layer=worldgen-layer ;;
    26.3) layer=world-layer ;;
    *) echo "unknown release $release" >&2; exit 2 ;;
esac
work=${TMPDIR:-/tmp}/vanilla-oracle-$release
rm -rf "$work"; mkdir -p "$work/src/data/java/mcrs/data" "$work/src/main/java"
cp -R "$oracle/gradle" "$oracle/gradlew" "$oracle/gradle.properties" "$work/"
sed "s|^def game = .*|def game = [id: '$release']|" "$oracle/build.gradle" >"$work/build.gradle"
grep -v "^include 'client-capture'" "$oracle/settings.gradle" >"$work/settings.gradle"
for f in CodecGoldens ItemGoldens NbtGoldens; do
    cp "$oracle/src/data/java/mcrs/data/$f.java" "$work/src/data/java/mcrs/data/"
done
cp "$here/BlockFacts.java" "$here/GoldenTable.java" "$here/RegistryBodies.java" "$here/$layer/VanillaWorld.java" \
    "$work/src/data/java/mcrs/data/"
(cd "$work" && ./gradlew --console=plain --no-daemon -q dumpGolden -Pgolden="$golden" \
    -PgoldenIn="$input" -PgoldenOut="$out")
