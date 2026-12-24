#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
release=$1 commands=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
out=$(mkdir -p "$3" && cd "$3" && pwd)
actions=${4:-}
case "$actions" in '' | --*) actions= ;; *) actions=$(cd "$(dirname "$actions")" && pwd)/$(basename "$actions") ;; esac
flags=
for a in "$@"; do case "$a" in --known-packs | --no-accept | --no-loaded | --confirm=*) flags="$flags $a" ;; esac; done
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
case "$release" in 1.21.4) protocol=769 ;; 1.21.5) protocol=770 ;; 1.21.6) protocol=771 ;; 1.21.7 | 1.21.8) protocol=772 ;; 1.21.9 | 1.21.10) protocol=773 ;; 1.21.11) protocol=774 ;; 26.1 | 26.1.1 | 26.1.2) protocol=775 ;; 26.2) protocol=776 ;; 26.3) protocol=777 ;; 26.4) protocol=778 ;; *) echo "release 1.21.4 to 1.21.11, 26.1, 26.1.1, 26.1.2, 26.2, 26.3 or 26.4" >&2; exit 2 ;; esac
port=${BOT_PORT:-25630}
name=${VANILLA_CLIENT_NAME:-Recorder}
jar=$(VANILLA_RELEASE=$release "$root/tools/vanilla-server/run.sh" fetch)
work="$out/server"
rm -rf "$work"; mkdir -p "$work"; cp "$jar" "$work/"
if [ -n "${DATAPACK:-}" ]; then mkdir -p "$work/world/datapacks"; cp -R "$DATAPACK" "$work/world/datapacks/"; fi
cd "$work"
if [ -n "${PLAYERDATA:-}" ]; then mkdir -p world/playerdata; cp "$PLAYERDATA" "world/playerdata/${PLAYERDATA_UUID:-bb19ef2f-2f95-39a8-8bad-bda3ed373847}.dat"; fi
if [ -n "${COC:-}" ]; then mkdir -p codeofconduct; cp "$COC" codeofconduct/en_us.txt; fi
echo eula=true >eula.txt
cat >server.properties <<P
online-mode=false
white-list=false
network-compression-threshold=${COMPRESSION:--1}
server-ip=127.0.0.1
server-port=$port
level-seed=42
level-type=minecraft\:flat
generate-structures=false
spawn-monsters=false
gamemode=creative
view-distance=4
simulation-distance=4
spawn-protection=0
enforce-secure-profile=false
P
if [ -n "${PROPERTIES:-}" ]; then cat "$PROPERTIES" >>server.properties; fi
mkfifo in
sleep 100000 >in & holder=$!
java -Xmx2G -jar server.jar nogui <in >server.log 2>&1 & server=$!
trap 'kill $server $holder ${bot:-} ${tee:-} ${observer:-} ${injector:-} 2>/dev/null || true' EXIT
until grep -q "Done (" server.log; do sleep 1; done
if [ -n "${OBSERVER:-}" ]; then
    python3 -I "$here/bot.py" "$port" "$protocol" "$root/assets/mcrs/protocol_translation/$protocol/packets.json" \
        "$out/observer.cap" Obs "$OBSERVER" >"$out/observer.out" 2>&1 & observer=$!
    until grep -q "Obs joined the game" server.log; do sleep 0.5; done
fi
joined= status=0
while IFS= read -r c || [ -n "$c" ]; do
    case "$c" in
        JOIN)
            if [ -n "${CLIENT_INPUT:-}" ]; then
                upstream=$port
                if [ -n "${INJECT:-}" ]; then
                    upstream=${INJECT_PORT:-25633}
                    python3 -I "${INJECTOR:-$here/inject.py}" "$upstream" "$port" \
                        "$root/assets/mcrs/protocol_translation/$protocol/packets.json" "$INJECT" ${REPLACE:+"$REPLACE"} >"$out/inject.out" 2>&1 & injector=$!
                    until grep -q "^connect the client" "$out/inject.out"; do sleep 0.5; done
                fi
                if [ -n "${NO_TEE:-}" ]; then
                    VANILLA_RELEASE=$release "$root/tools/vanilla-client/run.sh" "localhost:$upstream" \
                        "$CLIENT_INPUT" >"$out/client.out" 2>&1 & bot=$!
                    joined=1; continue
                fi
                "${RECORDER:-$root/target/release/mcrs_minecraft_client_recorder}" tee \
                    "127.0.0.1:${TEE_PORT:-25632}" "127.0.0.1:$upstream" "$out/session.cap" >"$out/tee.out" 2>&1 & tee=$!
                until grep -q "^connect the client" "$out/tee.out"; do sleep 0.5; done
                VANILLA_RELEASE=$release "$root/tools/vanilla-client/run.sh" "localhost:${TEE_PORT:-25632}" \
                    "$CLIENT_INPUT" >"$out/client.out" 2>&1 & bot=$!
                until grep -q "$name joined the game" server.log; do
                    kill -0 $bot 2>/dev/null || { echo "the client stopped before the join" >&2; exit 4; }; sleep 0.5
                done
                joined=1; continue
            fi
            python3 -I "$here/bot.py" "$port" "$protocol" "$root/assets/mcrs/protocol_translation/$protocol/packets.json" \
                "$out/session.cap" Bot "${BOT_SECONDS:-40}" $actions $flags >"$out/bot.out" 2>&1 & bot=$!
            until grep -q "Bot joined the game" server.log; do kill -0 $bot 2>/dev/null || break; sleep 0.5; done
            joined=1; sleep 2 ;;
        WAIT*) sleep "${c#WAIT }" ;;
        '' | '#'*) ;;
        *) echo "$c" >in; sleep 0.1 ;;
    esac
done <"$commands"
if [ -n "$joined" ] && [ -n "${NO_TEE:-}" ]; then
    ( sleep "${CLIENT_SECONDS:-120}"; kill $injector 2>/dev/null ) & watchdog=$!
    wait $injector || true
    kill $watchdog $bot 2>/dev/null || true
elif [ -n "$joined" ] && [ -n "${tee:-}" ]; then
    ( sleep "${CLIENT_SECONDS:-120}"; kill $tee 2>/dev/null ) & watchdog=$!
    wait $tee || true
    kill $watchdog $bot 2>/dev/null || true
elif [ -n "$joined" ]; then
    wait $bot || { status=$?; cat "$out/bot.out" >&2; }
fi
echo stop >in
wait $server || true
exit $status
