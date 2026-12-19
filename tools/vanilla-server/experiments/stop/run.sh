#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
bot="$here/../translation-776/bot.py"
[ -n "${1:-}" ] || { echo "usage: run.sh <output directory> console|player" >&2; exit 2; }
who=${2:-}
case "$who" in console | player) ;; *) echo "the second argument is console or player" >&2; exit 2 ;; esac
out=$(mkdir -p "$1" && cd "$1" && pwd)
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
port=${BOT_PORT:-25871}
packets="$root/assets/mcrs/protocol_translation/778/packets.json"
jar=$(VANILLA_RELEASE=26.4 "$root/tools/vanilla-server/run.sh" fetch)
work="$out/server"
rm -rf "$work"; mkdir -p "$work"; cp "$jar" "$work/"
cd "$work"
echo eula=true >eula.txt
cat >server.properties <<P
online-mode=false
white-list=false
network-compression-threshold=-1
server-ip=127.0.0.1
server-port=$port
level-type=minecraft\:flat
generate-structures=false
view-distance=4
simulation-distance=4
spawn-protection=0
enforce-secure-profile=false
P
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
trap 'kill ${server:-} ${holder:-} ${obs:-} ${op:-} 2>/dev/null || true' EXIT
start 1
python3 -I "$bot" "$port" 778 "$packets" "$out/observer.cap" Obs 40 >"$out/observer.out" 2>&1 & obs=$!
await_log server-1.log "Obs joined the game" $obs
actions=()
if [ "$who" = player ]; then actions=("$here/actions-stop.txt"); fi
python3 -I "$bot" "$port" 778 "$packets" "$out/session.cap" Bot 40 ${actions[@]+"${actions[@]}"} >"$out/bot.out" 2>&1 & op=$!
await_log server-1.log "Bot joined the game" $op
for c in "op Bot" "setblock 5 -60 5 minecraft:gold_block" "tp Bot 5 -59 7" "tp Obs 3 -59 3"; do
    echo "$c" >in; pause 0.5
done
pause 2
echo "data get entity Bot Pos" >in
pause 1
if [ "$who" = console ]; then echo stop >in; fi
await_exit
wait $obs $op 2>/dev/null || true
start 2
python3 -I "$bot" "$port" 778 "$packets" "$out/rejoin.cap" Bot 6 >"$out/rejoin.out" 2>&1 & op=$!
await_log server-2.log "Bot joined the game" $op
echo "data get entity Bot Pos" >in; pause 0.5
echo "execute if block 5 -60 5 minecraft:gold_block" >in; pause 1
echo stop >in
await_exit
wait $op 2>/dev/null || true
