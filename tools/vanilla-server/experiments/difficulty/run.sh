#!/usr/bin/env bash
# usage: MINECRAFT_EULA=true run.sh OUT
# Three starts of the 26.4 server with the scripted clients "Obs" and "Bot" of
# ../translation-776/bot.py. Start 1 has no difficulty setting: Obs, who is not an operator, and
# the operator Bot send change_difficulty and lock_difficulty, and the console runs the
# difficulty command. Start 2 uses the same world. Start 3 makes a new hardcore world.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
bot="$here/../translation-776/bot.py"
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
    until grep -q "Done (" "server-$1.log"; do kill -0 $server || exit 4; sleep 1; done
}
console() { for c in "$@"; do echo "$c" >in; sleep 0.5; done; }
halt() {
    console stop
    for _ in $(seq 120); do kill -0 $server 2>/dev/null || break; sleep 0.5; done
    kill $holder 2>/dev/null || true
    wait ${obs:-} ${op:-} 2>/dev/null || true
}
trap 'kill ${server:-} ${holder:-} ${obs:-} ${op:-} 2>/dev/null || true' EXIT

properties
start 1
python3 -I "$bot" "$port" 778 "$packets" "$out/obs-1.cap" Obs 36 "$here/actions-obs.txt" >"$out/obs-1.out" 2>&1 & obs=$!
until grep -q "Obs joined the game" server-1.log; do sleep 0.5; done
python3 -I "$bot" "$port" 778 "$packets" "$out/bot-1.cap" Bot 36 "$here/actions-bot.txt" >"$out/bot-1.out" 2>&1 & op=$!
until grep -q "Bot joined the game" server-1.log; do sleep 0.5; done
console "op Bot" "scoreboard objectives add d dummy" "execute store result score #query d run difficulty" \
    "scoreboard players get #query d"
sleep 16
console "difficulty" "difficulty hard" "difficulty hard" \
    "execute store result score #set d store success score #ok d run difficulty peaceful" \
    "scoreboard players get #set d" "scoreboard players get #ok d"
sleep 12
halt

start 2
python3 -I "$bot" "$port" 778 "$packets" "$out/bot-2.cap" Bot 6 >"$out/bot-2.out" 2>&1 & op=$!
until grep -q "Bot joined the game" server-2.log; do sleep 0.5; done
console "difficulty"
sleep 2
halt

rm -rf world
properties "difficulty=peaceful" "hardcore=true"
start 3
python3 -I "$bot" "$port" 778 "$packets" "$out/bot-3.cap" Bot 8 >"$out/bot-3.out" 2>&1 & op=$!
until grep -q "Bot joined the game" server-3.log; do sleep 0.5; done
console "difficulty" "difficulty easy" "difficulty"
sleep 2
halt
