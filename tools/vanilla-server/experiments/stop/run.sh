#!/usr/bin/env bash
# usage: MINECRAFT_EULA=true run.sh OUT console|player
# Starts the 26.4 server with two scripted clients, "Obs" and the operator "Bot". The console or
# Bot runs `stop`. The script then starts the server again on the same world and lets Bot join,
# to read the saved block and the saved position.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
bot="$here/../translation-776/bot.py"
out=$(mkdir -p "$1" && cd "$1" && pwd)
who=$2
case "$who" in console | player) ;; *) echo "the second argument is console or player" >&2; exit 2 ;; esac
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
    until grep -q "Done (" "server-$1.log"; do kill -0 $server || exit 4; sleep 1; done
}
trap 'kill ${server:-} ${holder:-} ${obs:-} ${op:-} 2>/dev/null || true' EXIT
start 1
python3 -I "$bot" "$port" 778 "$packets" "$out/observer.cap" Obs 40 >"$out/observer.out" 2>&1 & obs=$!
until grep -q "Obs joined the game" server-1.log; do sleep 0.5; done
actions=
if [ "$who" = player ]; then actions="$here/actions-stop.txt"; fi
python3 -I "$bot" "$port" 778 "$packets" "$out/session.cap" Bot 40 $actions >"$out/bot.out" 2>&1 & op=$!
until grep -q "Bot joined the game" server-1.log; do sleep 0.5; done
for c in "op Bot" "setblock 5 -60 5 minecraft:gold_block" "tp Bot 5 -59 7" "tp Obs 3 -59 3"; do
    echo "$c" >in; sleep 0.5
done
sleep 2
echo "data get entity Bot Pos" >in
sleep 1
if [ "$who" = console ]; then echo stop >in; fi
for _ in $(seq 120); do kill -0 $server 2>/dev/null || break; sleep 0.5; done
kill $holder 2>/dev/null || true
wait $obs $op 2>/dev/null || true
start 2
python3 -I "$bot" "$port" 778 "$packets" "$out/rejoin.cap" Bot 6 >"$out/rejoin.out" 2>&1 & op=$!
until grep -q "Bot joined the game" server-2.log; do sleep 0.5; done
echo "data get entity Bot Pos" >in; sleep 0.5
echo "execute if block 5 -60 5 minecraft:gold_block" >in; sleep 1
echo stop >in
wait $server || true
