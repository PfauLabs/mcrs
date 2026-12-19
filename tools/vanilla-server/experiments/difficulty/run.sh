#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
bot="$here/../translation-776/bot.py"
[ -n "${1:-}" ] || { echo "usage: run.sh <output directory>" >&2; exit 2; }
out=$(mkdir -p "$1" && cd "$1" && pwd)
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
port=${BOT_PORT:-25881}
packets="$root/assets/mcrs/protocol_translation/778/packets.json"
jar=$(VANILLA_RELEASE=26.4 "$root/tools/vanilla-server/run.sh" fetch)
work="$out/server"
rm -rf "$work"; mkdir -p "$work"; cp "$jar" "$work/"
cd "$work"
echo eula=true >eula.txt
properties() {
    cat >server.properties <<P
online-mode=false
white-list=false
network-compression-threshold=-1
server-ip=127.0.0.1
server-port=$port
level-type=minecraft\:flat
generate-structures=false
view-distance=2
simulation-distance=2
spawn-protection=0
enforce-secure-profile=false
P
    printf '%s\n' "$@" >>server.properties
}
start() {
    rm -f in; mkfifo in
    sleep 100000 >in & holder=$!
    java -Xmx2G -jar server.jar nogui <in >"server-$1.log" 2>&1 & server=$!
    await_log "server-$1.log" "Done ("
}
await_log() {
    local log=$1 pattern=$2 client=${3:-}
    for _ in $(seq 240); do
        grep -q "$pattern" "$log" && return 0
        kill -0 $server 2>/dev/null || { echo "the server exited before: $pattern" >&2; tail -20 "$log" >&2; exit 4; }
        if [ -n "$client" ] && ! kill -0 $client 2>/dev/null; then
            echo "the client exited before: $pattern" >&2; exit 5
        fi
        sleep 0.5
    done
    echo "no '$pattern' in $log after 120 s" >&2; exit 6
}
await_exit() {
    for _ in $(seq 120); do kill -0 $server 2>/dev/null || break; sleep 0.5; done
    if kill -0 $server 2>/dev/null; then echo "the server did not exit in 60 s" >&2; exit 7; fi
    wait $server || true
    kill $holder 2>/dev/null || true
    wait $holder 2>/dev/null || true
}
pause() {
    sleep "$1"
    kill -0 $server 2>/dev/null || { echo "the server exited early" >&2; exit 4; }
}
console() { for c in "$@"; do echo "$c" >in; pause 0.5; done; }
stop_server() {
    echo stop >in
    await_exit
    wait ${obs:-} ${op:-} 2>/dev/null || true
}
trap 'kill ${server:-} ${holder:-} ${obs:-} ${op:-} 2>/dev/null || true' EXIT

properties
start 1
python3 -I "$bot" "$port" 778 "$packets" "$out/obs-1.cap" Obs 36 "$here/actions-obs.txt" >"$out/obs-1.out" 2>&1 & obs=$!
await_log server-1.log "Obs joined the game" $obs
python3 -I "$bot" "$port" 778 "$packets" "$out/bot-1.cap" Bot 36 "$here/actions-bot.txt" >"$out/bot-1.out" 2>&1 & op=$!
await_log server-1.log "Bot joined the game" $op
console "op Bot" "scoreboard objectives add d dummy" "execute store result score #query d run difficulty" \
    "scoreboard players get #query d"
pause 16
console "difficulty" "difficulty hard" "difficulty hard" \
    "execute store result score #set d store success score #ok d run difficulty peaceful" \
    "scoreboard players get #set d" "scoreboard players get #ok d"
pause 12
stop_server

start 2
python3 -I "$bot" "$port" 778 "$packets" "$out/bot-2.cap" Bot 6 >"$out/bot-2.out" 2>&1 & op=$!
await_log server-2.log "Bot joined the game" $op
console "difficulty"
pause 2
stop_server

rm -rf world
properties "difficulty=peaceful" "hardcore=true"
start 3
python3 -I "$bot" "$port" 778 "$packets" "$out/bot-3.cap" Bot 8 >"$out/bot-3.out" 2>&1 & op=$!
await_log server-3.log "Bot joined the game" $op
console "difficulty" "difficulty easy" "difficulty"
pause 2
stop_server
